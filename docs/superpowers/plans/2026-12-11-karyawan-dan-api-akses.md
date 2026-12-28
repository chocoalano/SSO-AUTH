# Peran Karyawan dan API Akses (SSO-AUTH, tahap 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** SSO-AUTH bisa menerima permintaan aman dari aplikasi untuk mengundang karyawan tanpa akses console, yang mengaktifkan akunnya lewat satu tautan.

**Architecture:** Peran keanggotaan baru `employee` ditolak oleh semua halaman console. Akses yang diminta aplikasi dicatat di tabel `app_access_grants`, yang sekaligus menjadi antrean akses, dasar kuota, bahan ringkasan, dan jejak pembersihan. Dua endpoint API berautentikasi client mengisi tabel itu.

**Tech Stack:** Laravel for Rust 0.1.5, PostgreSQL, Inertia + React + TypeScript + shadcn.

**Spec:** `../../../../HRMS/docs/superpowers/specs/2026-12-11-akses-login-karyawan-design.md` (bagian 3, 5, 7)

## Global Constraints

- SSO-AUTH **bukan repo git**. Tidak ada commit; Task 0 menyalin keadaan awal.
- Jangan menebak API Laravel for Rust: pakai skill `writing-laravel-rust-apps` dan skill lain di `.agents/skills/`.
- Tanpa dependensi baru. Teks UI dan pesan berbahasa Indonesia; nama produk dari `APP_NAME`, tidak ditulis langsung.
- Handler tipis dan berbentuk resource; logika di `src/actions/`.
- Nilai: tautan aktivasi **7 hari**; kirim ulang paling cepat **10 menit**; **100** orang per permintaan; **60** permintaan beri dan **300** cabut per menit per client; **500** orang per organisasi per 24 jam (`APP_ACCESS_DAILY_LIMIT`).
- Kode aplikasi selalu dari client, tidak pernah dari isi permintaan. API tidak pernah membuat atau mengubah admin, mengubah peran, atau memulihkan anggota yang ditangguhkan.
- Setiap tugas: tes ditulis dulu, dilihat gagal, lalu lulus. Akhir tugas: `cargo test` penuh hijau.

## Review Focus

1. Permintaan yang sama diulang setelah timeout: satu keanggotaan, satu email (Task 5).
2. Email berhuruf besar atau berspasi untuk orang yang sudah anggota: dikenali sebagai orang yang sama (Task 5).
3. Saklar dimatikan antara undangan dan aktivasi: akun jadi, akses tidak (Task 4).
4. Tautan aktivasi dibuka lagi setelah dipakai: pesan, bukan akun kedua atau password baru (Task 4).
5. Cabut lalu undang berulang: kuota tidak kembali (Task 6).

## Berkas

| Berkas | Tanggung jawab |
|---|---|
| `src/models/tenant.rs` | `Role::Employee`, kebijakan console |
| `src/models/app_access.rs` (baru) | `AppAccessGrant`, `GrantKind` |
| `database/migrations/2026_12_11_000000_add_app_access_grants.rs` (baru) | Tabel catatan dan kolom saklar |
| `src/actions/app_grants.rs` (baru) | Beri, terapkan, cabut, ringkas, bersihkan |
| `src/actions/oauth.rs` | `authenticate_client` dan `token_owner` dipindah ke sini |
| `src/http/handlers/app_access.rs`, `app_access_revocations.rs` (baru) | API |
| `src/http/handlers/app_access_managements.rs` (baru) | Saklar di console |
| `src/http/handlers/employee_activations.rs` (baru) | Halaman aktivasi |
| `src/console/app_access.rs` (baru) | Perintah ringkasan dan pembersihan |
| `resources/js/pages/auth/Activate.tsx` (baru), `Account.tsx`, `console/Members.tsx`, `console/Applications.tsx`, `console/Overview.tsx` | UI |

---

### Task 0: Salinan awal dan garis dasar

- [ ] **Step 1:** Salin proyek tanpa hasil build.

Run: `rsync -a --exclude target --exclude node_modules ./ ../_backup-SSO-AUTH-2026-12-11/` (dari folder SSO-AUTH)
Expected: folder `ERP-PLATFORM/_backup-SSO-AUTH-2026-12-11/` berisi `src/`, `resources/`, `tests/`.

- [ ] **Step 2:** Jalankan garis dasar.

Run: `cargo test` dan `npm run types:check && npm run check`
Expected: semua lulus. Catat jumlah tes. Bila sudah ada yang gagal, laporkan dan jangan lanjut sebelum dipahami.

---

### Task 1: Peran Karyawan, console tertutup

**Files:** Modify `src/models/tenant.rs`, `src/http/handlers/{members,tenants,invitations}.rs`, `resources/js/components/console/types.*`, `resources/js/pages/console/{Members,Overview}.tsx`. Test `tests/employee_role.rs`.

**Interfaces — Produces:**
- `Role::Employee` (tersimpan `"employee"`, label "Karyawan"), `Role::uses_console(self) -> bool`.
- `TenantPolicy::view|manage|manage_owners` menjawab `Access::deny("Akun karyawan tidak punya akses console.")` untuk Karyawan.
- Props halaman Anggota: `members` tanpa Karyawan; `employees` berbentuk sama, hanya ada bila `canManage`.
- Props Ringkasan: `employees: usize`; `members`, `invited`, `team` tidak memuat Karyawan.

- [ ] **Step 1: Tes gagal** (`tests/employee_role.rs`, helper `owner_with_tenant`/`member` seperti `tests/console_tenants.rs`)

```rust
#[laravel::test]
async fn an_employee_cannot_open_any_console_page(app: Application) -> laravel::Result<()> {
    owner_with_tenant().await?;
    let (employee, _) = member(&tenant, Role::Employee).await?;
    for path in ["", "/apps", "/companies", "/members", "/audit", "/billing"] {
        app.get(format!("/t/maju-jaya{path}")).acting_as(&employee).await.assert_forbidden();
    }
}
// an_employee_only_account_lands_on_the_account_page
//   GET /tenants → assert_redirect_to("/account"); setelah ia juga menjadi Member di tenant lain → 200
// the_organization_switcher_leaves_out_tenants_where_one_is_an_employee
//   GET /tenants sebagai orang dengan dua keanggotaan → console.tenants berisi 1
// an_employee_accepting_an_invitation_lands_on_the_account_page
//   PUT /invitations/{id} → assert_redirect_to("/account")
// only_managers_see_employees_in_the_member_list
//   owner: props employees has_count 1, members has_count 2; Member biasa: employees tidak ada, members has_count 2
// the_console_neither_invites_nor_demotes_anyone_to_employee
//   POST /members {role: employee} dan PUT /members/{id} {role: employee} → errors "role", peran tetap
// a_manager_can_raise_an_employee_to_member
//   PUT /members/{id} {role: member} → role member
// the_overview_counts_employees_apart
//   members == 2, employees == 1
```

- [ ] **Step 2:** Run `cargo test employee_role` — Expected: gagal (`Role::Employee` belum ada).
- [ ] **Step 3:** Tambah varian dan lengkapi semua `match` yang diwajibkan kompilator. `shell()` membuang keanggotaan Karyawan; `tenants::index` mengalihkan akun yang **semua** keanggotaan aktifnya Karyawan dan tidak punya undangan (kembalian menjadi `laravel::Result<Response>`); `sizes()` tidak menghitung Karyawan. Di UI: tab "Anggota" dan "Karyawan" (komponen `Tabs` yang sudah ada), pilihan peran di tab Karyawan hanya Karyawan, Anggota, Admin; dialog undang tidak menawarkan Karyawan.
- [ ] **Step 4:** Run `cargo test` — Expected: PASS semua.

---

### Task 2: Catatan akses dan akses yang menunggu

**Files:** Create `database/migrations/2026_12_11_000000_add_app_access_grants.rs`, `src/models/app_access.rs`, `src/actions/app_grants.rs`. Modify `src/models/mod.rs`, `src/actions/{mod,tenants}.rs`. Test `tests/app_grants.rs`.

**Interfaces — Produces:**
- `tenant_applications.manages_access: bool` (default `false`).
- `AppAccessGrant { id, tenant_id, membership_id: Option<u64> (null_on_delete), email, name, app_code, oauth_client_id, actor_user_id: Option<u64>, kind: GrantKind, created_membership: bool, applied_at, withdrawn_at, notified_at, reported_at: Option<Timestamp>, created_at, updated_at }`, `GrantKind { Grant, Revoke }`.
- Indeks `(tenant_id, oauth_client_id, created_at)` dan `(membership_id)`.
- `app_grants::apply_pending(tenant: &Tenant, membership: &Membership) -> laravel::Result<()>`, dipanggil dari `tenants::accept`. Menerapkan baris `Grant` yang belum `applied_at`/`withdrawn_at` hanya bila aplikasinya masih diminta dan `manages_access`; memberi `Level::User` hanya bila levelnya `None`; lalu `applications::access_changed`.

- [ ] **Step 1: Tes gagal** — buat baris `Grant` menunggu dengan `create!`, lalu `tenants::accept`:

```rust
// accepting_an_invitation_applies_the_waiting_access
//   access::permissions(tenant, user, "hrms") == ["hrms.access"]; applied_at terisi
// a_waiting_grant_is_ignored_when_the_tenant_has_switched_it_off  → permissions kosong
// a_waiting_grant_is_ignored_when_the_application_was_disabled    → permissions kosong
// cancelling_the_invitation_keeps_the_record_without_a_membership
//   tenants::remove → baris masih ada, membership_id == None
```

- [ ] **Step 2:** Run `cargo test app_grants` — Expected: gagal (tabel/model belum ada).
- [ ] **Step 3:** Tulis migrasi, model, dan `apply_pending`.
- [ ] **Step 4:** Run `cargo test` — Expected: PASS.

---

### Task 3: Saklar izin di console

**Files:** Create `src/http/handlers/app_access_managements.rs`. Modify `src/routes/web.rs`, `src/http/handlers/{tenant_applications,mod}.rs`, `src/actions/tenants.rs` (`deactivate`), `resources/js/pages/console/Applications.tsx`, `resources/js/components/console/activity.tsx`. Test `tests/app_access_management.rs`.

**Interfaces — Produces:**
- `PUT /t/{slug}/apps/{app}/access-management` `{ enabled: bool }`, syarat `TenantPolicy::manage` dan aplikasinya sudah diminta.
- Audit `app_access_management_enabled` / `_disabled`.
- Props aplikasi: `managesAccess: Option<bool>`, ada hanya bila aplikasinya diminta dan punya client aktif ber-secret.

- [ ] **Step 1: Tes gagal**

```rust
// managing_access_is_off_until_an_owner_or_admin_turns_it_on  (default false; PUT → true; audit tercatat)
// a_member_cannot_turn_it_on                                   (assert_forbidden)
// it_cannot_be_turned_on_for_an_application_not_activated      (errors "application")
// deactivating_the_application_turns_it_off                    (aktifkan lagi → tetap false)
```

- [ ] **Step 2:** Run `cargo test app_access_management` — Expected: FAIL 404.
- [ ] **Step 3:** Handler `update`, reset di `deactivate`, dan `Switch`/tombol pada kartu aplikasi dengan teks "Izinkan {kode} mengelola akses karyawan" beserta satu kalimat penjelas.
- [ ] **Step 4:** Run `cargo test` — Expected: PASS.

---

### Task 4: Aktivasi satu tautan

**Files:** Create `src/http/handlers/employee_activations.rs`, `resources/js/pages/auth/Activate.tsx`, `resources/views/mail/employee-invitation.html`. Modify `src/mail/mod.rs`, `src/routes/web.rs`, `src/actions/app_grants.rs`. Test `tests/employee_activation.rs`.

**Interfaces:**
- Consumes: `tenants::accept` (menerapkan akses, Task 2).
- Produces: `EmployeeInvitation { app_name, tenant, application, name, url }`; `app_grants::send_invitation(tenant, membership, grant) -> laravel::Result<()>` — membuat `url::temporary_signed_route(employee_activations::show, 7.days(), membership.id)`, mengantrekan email, mengisi `notified_at`.
- `GET|POST /activate/{membership}` (tanpa `Authenticate`, POST dibatasi 6/menit). Tanda tangan diperiksa di handler dengan `has_valid_signature` supaya bisa menampilkan pesan, bukan 403 polos.
- Props `auth/Activate`: `state: "register" | "login" | "accept" | "wrong_account" | "expired"`, `email`, `name`, `tenant`, `application`.

| `state` | Kapan |
|---|---|
| `expired` | tanda tangan salah/lewat, atau keanggotaan bukan undangan Karyawan lagi |
| `register` | tidak ada akun, atau akun belum terverifikasi |
| `login` | akun terverifikasi, belum masuk |
| `accept` | masuk sebagai pemilik email |
| `wrong_account` | masuk sebagai orang lain |

POST `register` `{ name, password, password_confirmation }`: buat akun terverifikasi, atau ambil alih yang belum terverifikasi persis seperti `password_resets::store` (ganti password, `social::forget_connections`, `oauth::revoke_all`); masukkan ke sesi; `accept`; ke `/account`. POST `accept`: `accept`; ke `/account`. State lain: 403.

- [ ] **Step 1: Tes gagal** (ambil URL dari email palsu `mail::fake()`)

```rust
// a_new_person_sets_a_password_once_and_has_access
//   GET url → state register; POST → redirect /account; user.email_verified_at terisi;
//   membership active; permissions == ["hrms.access"]; assert_authenticated
// an_unverified_account_is_taken_over_and_its_social_logins_dropped
//   password lama tidak berlaku, koneksi sosial 0
// a_verified_account_must_sign_in_first        (state login; POST → 403; setelah acting_as → accept)
// someone_else_signed_in_cannot_accept         (state wrong_account; POST → 403)
// an_expired_or_edited_link_says_so            (app.travel(8.days()) dan signature diubah → expired)
// a_used_link_cannot_set_the_password_again    (GET → expired; POST → 403; jumlah user tetap)
// switching_access_off_after_inviting_gives_an_account_without_access  (permissions kosong)
// a_cancelled_invitation_cannot_be_activated   (expired)
```

- [ ] **Step 2:** Run `cargo test employee_activation` — Expected: FAIL.
- [ ] **Step 3:** Implementasi. Halaman memakai `AuthLayout` dan field yang sama dengan `ResetPassword.tsx`.
- [ ] **Step 4:** Run `cargo test` — Expected: PASS.

---

### Task 5: API beri akses

**Files:** Create `src/http/handlers/app_access.rs`. Modify `src/actions/{oauth,app_grants}.rs`, `src/http/handlers/{oauth_tokens,oauth_userinfo}.rs`, `src/routes/api.rs`, `src/mail/mod.rs`, `resources/views/mail/access-granted.html` (baru), `src/config/` (kuota), `resources/js/components/console/activity.tsx`. Test `tests/app_access_api.rs`.

**Interfaces — Produces:**
- `oauth::authenticate_client(authorization: Option<&str>, client_id: &Option<String>, secret: &Option<String>)` dan `oauth::token_owner(token: Option<&str>)`, dipindah dari handler tanpa ubah perilaku.
- `app_grants::grant(tenant, client, actor: &User, email: &str, name: &str) -> laravel::Result<GrantOutcome>`; `enum GrantOutcome { Invited, Active { sub: String }, Refused(String), Limited }`. Berjalan dalam transaksi dengan `tenants::lock`.
- `POST /api/tenants/{public_id}/app-access` `{ actor_token, people: [{ email, name }] }` → `200 { "results": [{ "email", "status": "invited"|"active"|"refused"|"limited", "sub"?, "message"? }] }`.
- Kesalahan berbentuk `{ "error": kode, "message" }`: `401 invalid_client`, `401 invalid_actor`, `403 application_unavailable`, `403 not_enabled`, `403 actor_not_allowed`; `422` untuk daftar kosong atau lebih dari 100; `429`.
- Audit `app_access_granted_by_app` per orang yang diberi, atas nama actor.

Aturan: client harus ber-secret dan punya `app_code`; tenant `Active`, aplikasi `Active`, `billing::lapsed` kosong, `manages_access`. Token actor harus milik client itu dan masih berlaku; actor harus ada di `tenants::granting` untuk tenant ini dengan `role.uses_console()`. Hasil per orang mengikuti tabel spec 5.5; baris catatan baru hanya bila ada yang benar-benar diberikan, kirim ulang memakai baris yang menunggu. Undangan berperan lain (dari console) tetap menerima `TenantInvitation`. Batas laju berkunci `client_id`, setelah autentikasi (lihat `rate-limiting.md`).

- [ ] **Step 1: Tes gagal** (helper: `hrms()` → tenant aktif dengan HRMS, client ber-secret, saklar menyala, token pemilik; header Basic)

```rust
// an_app_invites_an_employee_with_user_access
//   200, results.0.status == "invited"; membership role employee status invited;
//   EmployeeInvitation terkirim ke email itu; satu baris grant; audit tercatat
// an_active_member_gets_access_and_a_notice      (status active + sub; permissions hrms.access; AccessGranted)
// an_admin_of_the_app_is_not_downgraded          (level tetap Admin; tidak ada baris)
// a_suspended_member_is_refused                  (status refused; tetap suspended)
// repeating_a_request_sends_one_email            (dua kali → 1 membership, 1 email; app.travel(11.minutes()) → 2)
// an_email_is_matched_whatever_its_case          (" Budi@Contoh.com " = budi@contoh.com)
// a_bad_person_does_not_fail_the_others          (email rusak → refused, yang lain invited)
// the_secret_alone_cannot_invite                 (tanpa actor_token → 401 invalid_actor)
// another_clients_or_an_expired_token_is_refused (401 invalid_actor)
// an_employee_cannot_act                         (403 actor_not_allowed)
// a_wrong_secret_or_public_client_is_refused     (401 invalid_client)
// it_is_refused_until_the_tenant_switches_it_on  (403 not_enabled)
// it_is_refused_for_a_tenant_without_the_application (403 application_unavailable)
// more_than_a_hundred_people_are_refused         (422)
// new_people_stop_at_the_daily_limit             (APP_ACCESS_DAILY_LIMIT=2 → ke-3 "limited"; app.travel(25.hours()) → invited)
// the_application_code_comes_from_the_client     (client FATMS tidak bisa memberi akses HRMS)
```

- [ ] **Step 2:** Run `cargo test app_access_api` — Expected: FAIL 404.
- [ ] **Step 3:** Implementasi.
- [ ] **Step 4:** Run `cargo test` — Expected: PASS, termasuk `oauth` dan `oidc` setelah pemindahan fungsi.

---

### Task 6: API cabut akses

**Files:** Create `src/http/handlers/app_access_revocations.rs`. Modify `src/actions/app_grants.rs`, `src/routes/api.rs`, `activity.tsx`. Test `tests/app_access_api.rs`.

**Interfaces — Produces:**
- `POST /api/tenants/{public_id}/app-access/revocations` `{ sub?: String, email?: String, actor?: sub }` (salah satu `sub`/`email` wajib) → `200 { "revoked": bool }`; `422 protected` untuk Pemilik, Admin, atau admin aplikasi.
- `app_grants::revoke(tenant, client, actor: Option<&User>, who: Who) -> laravel::Result<RevokeOutcome>`; `enum Who { Sub(String), Email(String) }`; `enum RevokeOutcome { Revoked, Nothing, Protected }`.
- Syarat client dan tenant sama dengan Task 5 (tanpa token). Audit `app_access_revoked_by_app`.

Aturan: hanya aplikasi pemanggil; undangan Karyawan yang belum diterima dan tidak punya baris menunggu lain dihapus; selain itu level `User` menjadi `None` lalu `access_changed`; baris menunggu diisi `withdrawn_at`; baris `Revoke` hanya bila ada yang berubah.

- [ ] **Step 1: Tes gagal**

```rust
// revoking_closes_only_that_application      (permissions hrms kosong, fatms tetap; membership tetap)
// revoking_cancels_a_waiting_invitation      (membership hilang)
// owners_and_app_admins_are_protected        (422 protected; akses utuh)
// revoking_someone_unknown_succeeds          (revoked false)
// revoking_ends_the_applications_tokens      (userinfo dengan token orang itu → 401)
// revocation_needs_the_switch                (403 not_enabled)
// revoking_does_not_return_the_quota         (batas 2: undang, cabut, undang, cabut, undang → "limited")
```

- [ ] **Step 2:** Run `cargo test app_access_api` — Expected: tes baru FAIL 404.
- [ ] **Step 3:** Implementasi.
- [ ] **Step 4:** Run `cargo test` — Expected: PASS.

---

### Task 7: "Aplikasi Anda" di Akun saya

**Files:** Modify `src/http/handlers/{account,tenants}.rs`, `resources/js/pages/Account.tsx`. Test `tests/account.rs`.

**Interfaces — Produces:** `tenants::launcher(tenant: &Tenant, user: &User) -> laravel::Result<Vec<Value>>` (dipindah dari `tenants::show`); props akun `workspaces: [{ name, apps: [{ code, area, url }] }]`, hanya tenant `Active` dengan minimal satu aplikasi yang boleh dibuka.

- [ ] **Step 1: Tes gagal**

```rust
// the_account_page_offers_what_one_may_open_before_ever_signing_in_to_it
//   Karyawan dengan akses hrms: workspaces.0.apps has_count 1, url == launch_url client
// applications_without_access_are_not_offered   (workspaces kosong)
```

- [ ] **Step 2:** Run `cargo test account` — Expected: FAIL (prop `workspaces` tidak ada).
- [ ] **Step 3:** Implementasi; bagian "Aplikasi Anda" di atas profil, kartu dengan tombol **Buka**. Bagian "Aplikasi" lama (yang sudah pernah masuk) tidak berubah.
- [ ] **Step 4:** Run `cargo test` — Expected: PASS.

---

### Task 8: Ringkasan tiap jam dan pembersihan

**Files:** Create `src/console/app_access.rs`, `resources/views/mail/app-access-digest.html`, `tests/app_access_report.rs`. Modify `src/console/mod.rs`, `src/actions/app_grants.rs`, `src/mail/mod.rs`.

**Interfaces — Produces:**
- Perintah `app-access:report`, dijadwalkan `.hourly()`: per tenant dan aplikasi, kirim `AppAccessDigest { app_name, tenant, application, granted: u64, revoked: u64, url }` ke Pemilik dan Admin aktif untuk baris tanpa `reported_at`, lalu isi `reported_at`.
- Perintah `app-access:revoke <client_id> --since <waktu RFC 3339> [--dry-run]`.
- `app_grants::withdraw_since(client: &OauthClient, since: Timestamp, dry_run: bool) -> laravel::Result<Vec<String>>` (satu baris keterangan per orang).

Aturan pembersihan: tidak memeriksa saklar. Baris `Grant` milik client sejak `since`: undangan yang dibuat client itu dihapus; level `User` yang diberikan menjadi `None`; keanggotaan Karyawan yang dibuat client itu dan tidak punya akses lain dihapus; yang kini admin dilewati dan disebut di keluaran.

- [ ] **Step 1: Tes gagal**

```rust
// managers_hear_once_about_what_an_app_did   (2 diberi → 1 email per manajer, granted 2; jalankan lagi → tidak ada)
// nothing_to_report_sends_nothing
// cleaning_up_withdraws_only_what_was_granted_since   (sebelum `since` utuh; sesudahnya hilang)
// cleaning_up_keeps_access_the_console_gave
// a_dry_run_changes_nothing                    (keluaran menyebut email, data utuh)
// an_unknown_client_is_an_error                (app.command(..).assert_failed())
```

- [ ] **Step 2:** Run `cargo test app_access_report` — Expected: FAIL (perintah tidak ada).
- [ ] **Step 3:** Implementasi; pola perintah seperti `src/console/sso.rs`.
- [ ] **Step 4:** Run `cargo test` — Expected: PASS.

---

### Task 9: Pemeriksaan akhir

- [ ] **Step 1:** Run `cargo fmt && cargo clippy --all-targets && cargo test` — Expected: tanpa peringatan, semua lulus.
- [ ] **Step 2:** Run `npm run types:check && npm run check && npm run build` — Expected: lulus.
- [ ] **Step 3:** Lihat di browser (terang, gelap, layar ponsel): halaman aktivasi (lima `state`), tab Karyawan, saklar di Aplikasi, "Aplikasi Anda". Expected: tanpa galat konsol dan tanpa gulir mendatar.
- [ ] **Step 4:** Tambah bagian "API akses aplikasi" di `docs/sso-integration.md`: kontrak Task 5 dan 6, syarat saklar, dan langkah saat client bocor (`sso:rotate-secret --revoke-old` lalu `app-access:revoke`).
- [ ] **Step 5:** Run `diff -rq . ../_backup-SSO-AUTH-2026-12-11 -x target -x node_modules` — Expected: hanya berkas yang disebut rencana ini (dan hasil build `public/`).
