# Akses database dukungan, fase S3 (jalur 1: operasi dukungan bernama): rencana kerja

> **Untuk pelaksana:** kerjakan tugas berurutan T1 → T12, satu tugas per agen, dengan TDD (tes dulu, lihat gagal, baru kode). Langkah dicentang saat selesai. Tugas T1 sampai T4, T9 sampai T12 ada di **SSO-AUTH** (`/Users/ict/Documents/MyProjects/LARARUST/ERP-PLATFORM/SSO-AUTH`); T5 sampai T8 ada di **HRMS** (`.../ERP-PLATFORM/HRMS`). Baca `AGENTS.md` kedua proyek dan skill di `.agents/skills/`; jangan menebak API framework (baca dokumen versi terpasang untuk `context`, `#[middleware]` dengan argumen, penolakan kunci tak dikenal pada input, dan jam tes). Tanpa perintah git kecuali pemilik meminta.

**Tujuan:** operator dukungan menjalankan operasi bernama (tambah/cabut role dan izin karyawan, kirim ulang undangan akses, cabut akses) pada satu tenant HRMS lewat token bertanda tangan platform yang berlaku paling lama 5 menit dan sekali pakai; HRMS menjalankannya lewat use case yang sudah ada dengan aktor `support` dan izin tersurat per operasi, dan keduanya mencatat di log yang tak bisa diubah.

**Arsitektur:** platform memvalidasi operasi terhadap katalog (parameter bertipe, risiko, perlu persetujuan atau tidak), menulis satu baris `support_operations`, menandatangani token `support+jwt` dengan kunci `signing_keys` yang sama dengan token lain, lalu memanggil `POST /api/v1/hrms/support/operations/{operation}` di HRMS dari proses web (tanpa kredensial database: jalur ini tidak menyentuh database tenant). HRMS memverifikasi tanda tangan lewat `sso-sas`, menghabiskan `jti` di tabel tenant, lalu menjalankan use case di dalam `tenancy::run` dengan penanda "dukungan platform" yang otomatis masuk ke setiap entri audit selama panggilan itu.

**Tech Stack:** Rust (Laravel for Rust), PostgreSQL, `ring` (RS256, sudah dipakai `sso-sas`), Inertia + React + TypeScript (platform).

**Spec:** `docs/superpowers/specs/2026-12-31-support-database-access-design.md` (bagian 2, 3, 5.1, 5.2, 5.4, 5.5, 5.6, 6 S3, 7, 8, 9 dan "Catatan pelaksanaan S1a"). Rencana S1: `docs/superpowers/plans/2026-12-31-support-database-access-s1-read-lane.md`.

## Global Constraints

- Token dukungan: `typ` = `support+jwt`, RS256, **paling lama 300 detik** (`exp - iat <= 300`), `jti` **sekali pakai**, `aud` = `client_id` klien HRMS, `iss` = `oidc::issuer()`. Klaim: `sub` (public_id operator), `name`, `tenant` (public_id tenant), `operation`, `ticket`, `reason`, `params_sha256`, `approval` (id atau `null`), `run` (id baris `support_operations`), `jti`. `params_sha256`, `run`, dan `name` ditambahkan di luar daftar spec 5.2 (mengikat token ke parameternya, menghubungkan log dua sisi, menamai aktor); spec 5.2 hanya menyebut tenant, aktor, tiket, alasan, operasi, id persetujuan, `jti`.
- Izin tersurat per operasi: string `support.operate:<operation>` (contoh `support.operate:employees.role.add`). Izin ini **tidak** ada di `permission::ALL`, tidak diberikan lewat role, dan tidak lewat `Workspace::can`; ia hanya ada pada `SupportCall` yang tokennya menamai operasi yang sama dengan rute.
- Tiket 1 sampai 120 karakter, alasan **20 sampai 1.000** karakter (batas atas sama dengan `session::open`; 20 meniru alasan tambahan sesi `Pii`). Parameter di luar skema ditolak (`422`), bukan diabaikan.
- Pemohon dan penyetuju orang berbeda; penyetuju berperan `Approver` atau `Admin`. Operasi yang butuh persetujuan **ditolak dengan pesan jelas** bila tidak ada persetujuan sah (termasuk selama S2 belum ada).
- Log platform `support_operations` tanpa foreign key, tanpa token, tanpa rahasia; hanya maju satu arah (`issued` → satu status akhir). Log tenant adalah `audit_events` HRMS dengan `meta.support` = `{via: "dukungan platform", operation, ticket, reason (dipotong 500), approval, run, jti}`; `correlation_id` = `sup-<run>`.
- Peran dukungan butuh 2FA aktif dan dicek ulang dari database pada setiap panggilan (`session::current_operator`). Perubahan dari panel butuh kode autentikator seperti rute S1 (`code`). Teks UI berbahasa Indonesia. Tidak ada token, kunci, atau nama variabel kredensial di respons, log, atau pesan galat.
- HRMS: berkas baru hanya di tempat yang diizinkan `src/testing/architecture_tests.rs` (domain `employees` dan `shared/auth`, `shared/audit` yang sudah ada; tanpa `mod.rs` baru, tanpa domain ke-17, tanpa impor lintas domain, `shared` tidak mengimpor domain). Dokumen arsitektur dan `AGENTS.md` HRMS diubah **dulu** (T5). Migrasi tenant baru berkas baru (`database/tenant/`), tanpa foreign key ke tabel pusat, dengan `tenant_id`; `NEWEST_MIGRATION` di `src/shared/tenancy/runtime.rs` diperbarui. Rute API baru wajib ada di `docs/03_API_Specifications/openapi_hrms_core.yaml` dan di `src/testing/routes_tests.rs`.
- Mesin 8 GB: setiap proses berat sebagai `caffeinate -i nice -n 10 <perintah>`, satu per satu, setelah `pgrep -x rustc` kosong. SSO-AUTH: tes dengan `-- --test-threads=1` (server tes jauh, lihat "Catatan pelaksanaan S1a"). **HRMS: hanya tes terarah (filter modul); `cargo test` penuh dilarang untuk pelaksana.**

## Ketergantungan pada S1 dan S2

**Dari S1 (harus sudah ada, dibaca apa adanya karena T7 S1 mungkin masih berubah):** `users.support_role`, `SupportRole` (`Operator < Approver < Admin`), `User::is_support`, `ensure_support_role` (T1, T2); `session::current_operator` dan konstanta batas tiket/alasan (`session.rs`); pola tabel log append-only dengan trigger (`database/migrations/2026_12_31_000000_create_support_access.rs`, fungsi `refuse_support_log_change`, `guard_support_statement_change`); `AuditEvent::record_system` dan `actions::accounts::notify` (peringatan dan pemberitahuan); halaman `Tenant.tsx` dengan tab "Dukungan" dan cara T7 memasang rute `support-sessions` (404 untuk bukan peran dukungan, `code` wajib). **Tidak dibutuhkan dari S1:** sesi, eksekutor, penjaga pernyataan, klasifikasi kolom (kecuali satu baris `HIDDEN` untuk tabel baru HRMS, T5), login eksekutor (jalur ini tidak menyentuh database tenant dari platform).

**Dari S2 (opsional):** alur usul dan persetujuan. S3 hanya mendefinisikan kaitnya: `operation_token::Approval { id, approver_id, operation, tenant_id, params_sha256 }` dan `operation_token::approval_for(operator, tenant, spec, params_sha256) -> laravel::Result<Option<Approval>>`, yang di S3 **selalu `None`**; S2 mengganti badan fungsi itu. Selama `None`, operasi dengan `approval: true` ditolak dengan "Operasi ini butuh persetujuan orang kedua. Alur persetujuan belum tersedia, jadi operasi tidak dijalankan." Aturan penyetuju (bukan pemohon, berperan cukup, untuk tenant dan parameter yang sama, sekali pakai) sudah dipaksa di `issue_with` dan dites dengan `Approval` buatan tes. Peringatan di luar jam kerja, ambang baris, dan batas harian S2 tidak termasuk S3.

## Struktur berkas

SSO-AUTH: `database/migrations/2026_12_31_000001_create_support_operations.rs`; `src/models/support_operation.rs`; `src/tenancy/support/{operation_catalog,operation_token,operation_runner}.rs`; `src/http/handlers/superadmin/support_operations.rs`; `resources/js/components/superadmin/support-operations.tsx`; `packages/sso-sas/src/jwt.rs` (verifier ketat); ubah `src/http/handlers/app_access.rs`, `src/http/handlers/superadmin/tenants.rs`, `resources/js/pages/superadmin/Tenant.tsx`, `src/routes/web.rs`, `src/tenancy/support/classification.rs`; tes `tests/support_operations_table.rs`, `support_operation_catalog.rs`, `support_operation_token.rs`, `support_operation_runner.rs`, `support_operations_console.rs`, `support_app_access.rs`, `packages/sso-sas/tests/support_token.rs`.

HRMS: `src/shared/auth/support.rs`; `src/shared/audit/mod.rs` (penanda); `database/tenant/2026_12_31_100000_create_support_calls.rs`; di domain `employees`: `domain/support.rs`, `application/services/support/{catalog,add_role,remove_role,grant_permission,revoke_permission,resend_invitation,revoke_access}.rs`, tambahan pada `application/commands.rs`, `application/services/manage_permissions.rs`, `delivery/http/{handlers,requests}.rs`, `mod.rs`; rute di `src/routes/api.rs`; tes `src/shared/auth/tests/support_token_tests.rs`, `src/shared/audit/tests/support_marker_tests.rs`, `src/domains/employees/tests/{support_operation_tests,support_contract_tests}.rs`.

## Review Focus

- Token untuk parameter A dipakai dengan badan berparameter B, atau untuk operasi A dipakai di rute operasi B: ditolak, tidak ada yang berubah (T5, T7).
- Orang dukungan berubah menjadi anggota tenant, terhubung ke karyawan lewat email, atau tampil sebagai pemegang izin setelah operasinya (T5).
- Token yang `jti`-nya sudah habis terpakai walau operasinya ditolak bisnis; tenant yang belum siap (`503`) tidak menghabiskan `jti` dan tidak menulis apa pun (T5).
- Hasil tak jelas (batas waktu ke HRMS): dicatat `unknown`, tidak diulang otomatis, operator diberi tahu memeriksa jejak HRMS (T10).
- Katalog platform dan HRMS tidak sama (nama operasi): operasi tak dikenal ditolak `404` di HRMS dan tidak pernah dilewati; dua tes dengan daftar nama yang identik menjaga keselarasan (T3, T7).

---

### Task 1: Verifier ketat di `sso-sas`

**Files:**
- Modify: `packages/sso-sas/src/jwt.rs`, `packages/sso-sas/src/lib.rs`
- Test: `packages/sso-sas/tests/support_token.rs`

**Interfaces:**
- Produces: `pub struct Expect { pub typ: &'static str, pub longest_life_seconds: i64 }` dan `pub async fn verify_signed(token: &str, config: &SsoConfig, expect: &Expect) -> laravel::Result<Option<Value>>`, diekspor di `lib.rs`. Aturan: RS256 saja, `kid` terbit di JWKS, `header.typ == expect.typ`, `aud` = `config.client_id` (klien perusahaan, bukan kandidat), `iss` = `config.base()`, `exp` **wajib** dan `exp > now` tanpa kelonggaran, `exp - iat <= longest_life_seconds`, `iat <= now + 30`. `verify` yang ada tidak berubah (ia tidak memeriksa `typ` dan menerima `exp` kosong, jadi tidak boleh dipakai untuk token dukungan).

- [x] **Step 1: Tes gagal** (pakai `FakePlatform::sign_with`): `a_fresh_token_of_the_expected_type_is_returned`, `an_expired_token_is_refused`, `a_token_without_exp_is_refused`, `a_token_living_longer_than_allowed_is_refused`, `a_token_of_another_type_is_refused` (typ `JWT` dan `logout+jwt`), `a_token_for_another_audience_or_issuer_is_refused`, `a_forged_signature_alg_none_or_unknown_kid_is_refused`, `a_token_issued_in_the_future_is_refused`.
- [x] **Step 2: Jalankan, harus gagal:** `cd packages/sso-sas && caffeinate -i nice -n 10 cargo test --test support_token` (galat kompilasi: `verify_signed` belum ada).
- [x] **Step 3: Implementasi.** Ekstrak langkah tanda tangan dan `key(kid)` yang sudah ada agar dipakai bersama; pemeriksaan klaim baru di fungsi terpisah dari `is_for_us`.
- [x] **Step 4: Tes hijau** dan `cargo test` seluruh paket `sso-sas` (regresi `verify`).

### Task 2: Tabel log operasi dan model

**Files:**
- Create: `database/migrations/2026_12_31_000001_create_support_operations.rs`, `src/models/support_operation.rs`
- Modify: `src/models/mod.rs`
- Test: `tests/support_operations_table.rs`

**Interfaces:**
- Consumes: pola trigger dari migrasi S1.
- Produces: `SupportOperation { id, tenant_id, operator_id, operation: String, params: Json<Value>, params_sha256: String, ticket, reason, risk: OperationRisk, approval_id: Option<u64>, approver_id: Option<u64>, jti: String, expires_at, status: OperationStatus, http_status: Option<i32>, outcome_code: Option<String>, outcome_message: Option<String>, created_at, finished_at: Option }`; `enum OperationRisk { Low, Medium, High }`; `enum OperationStatus { Issued, Succeeded, Refused, Failed, Unknown }`; `SupportOperation::is_finished()`. `jti` unik; indeks unik parsial pada `approval_id` yang tidak kosong (satu persetujuan, satu operasi); tanpa foreign key (alasan sama dengan catatan S1a nomor 5).

- [x] **Step 1: Tes gagal:** `an_operation_row_cannot_be_deleted_or_truncated`, `identity_columns_never_change` (tenant, operator, operasi, parameter, tiket, alasan, jti, waktu), `an_operation_finishes_once_and_is_then_frozen` (`issued` hanya maju ke satu status akhir dengan `finished_at`; tidak mundur, tidak berpindah antar status akhir), `the_jti_is_unique`, `an_approval_can_back_only_one_operation`.
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test --test support_operations_table -- --test-threads=1`.
- [x] **Step 3: Migrasi dan model.** Trigger mengikuti `support_statements` (mesin status satu arah, DELETE dan TRUNCATE ditolak).
- [x] **Step 4: Tes hijau.**

### Task 3: Katalog operasi, parameter bertipe, dan hash parameter

**Files:**
- Create: `src/tenancy/support/operation_catalog.rs`
- Modify: `src/tenancy/support/mod.rs`
- Test: `tests/support_operation_catalog.rs`

**Interfaces:**
- Consumes: `OperationRisk` (T2).
- Produces: `struct OperationSpec { name, label, app: &'static str, params: &'static [ParamSpec], risk: OperationRisk, approval: bool }`; `struct ParamSpec { name, label, kind: ParamKind }`; `enum ParamKind { EmployeeNumber, OneOf(&'static [&'static str]), Slug }`; `catalog() -> &'static [OperationSpec]`; `find(name) -> Option<&'static OperationSpec>`; `validate(spec, &Value) -> Result<Value, Vec<(String, String)>>` (nilai kanonik, pesan Indonesia per kolom); `params_sha256(&Value) -> String` (SHA-256 heksa dari JSON kanonik: kunci objek terurut, tanpa spasi). Katalog v1, semua `app: "hrms"`:

| nama | parameter | risiko | persetujuan |
|---|---|---|---|
| `employees.role.add` | `employee_number`, `role` (`employee`, `hr_officer`, `hr_manager`) | High | ya |
| `employees.role.remove` | `employee_number`, `role` | Medium | tidak |
| `employees.permission.grant` | `employee_number`, `permission` (Slug) | High | ya |
| `employees.permission.revoke` | `employee_number`, `permission` (Slug) | Medium | tidak |
| `employees.access.invite` | `employee_number` | Low | tidak |
| `employees.access.revoke` | `employee_number` | Medium | tidak |

  `employee_number` 1 sampai 64 karakter tanpa spasi di ujung. Alasan pencabutan akses adalah alasan panggilan (20 sampai 1.000 karakter), bukan parameter. Daftar izin sebenarnya dijaga HRMS (Slug hanya bentuk `[a-z_]+(\.[a-z_]+)*`).

- [x] **Step 1: Tes gagal** (tanpa database): `every_operation_has_a_label_typed_params_a_risk_and_an_approval_rule`, `the_catalog_names_are_exactly_the_ones_hrms_serves` (larik literal enam nama, sama persis dengan T7), `unknown_keys_are_refused`, `a_missing_or_mistyped_param_is_refused`, `an_employee_number_with_edge_spaces_or_over_64_characters_is_refused`, `a_role_outside_the_list_is_refused`, `params_sha256_ignores_key_order_and_matches_the_shared_vector` (objek tetap `{"employee_number":"E-001","role":"hr_manager"}` → hash literal yang sama dengan tes T5), `risky_operations_need_approval` (`role.add` dan `permission.grant`).
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test --test support_operation_catalog -- --test-threads=1`.
- [x] **Step 3: Implementasi** sebagai data statis dan fungsi murni.
- [x] **Step 4: Tes hijau.**

### Task 4: Penerbit token dan aturan persetujuan

**Files:**
- Create: `src/tenancy/support/operation_token.rs`
- Modify: `src/tenancy/support/mod.rs`
- Test: `tests/support_operation_token.rs`

**Interfaces:**
- Consumes: `catalog`, `validate`, `params_sha256` (T3); `SupportOperation` (T2); `oidc::sign("support+jwt", ..)`, `oidc::read_own`, `oidc::issuer`; `session::current_operator`.
- Produces: `struct OperationRequest { operation: String, ticket: String, reason: String, params: Value }`; `struct Approval { id, approver_id, operation: String, tenant_id, params_sha256: String }`; `enum Refusal { NeedsApproval, ApprovalUnavailable, ApproverIsRequester, ApproverNotAllowed, ApprovalMismatch, ApprovalAlreadyUsed, TenantNotReady, NoApplicationAddress }` dengan `message(&self) -> &'static str` (Indonesia); `struct Issued { pub run: SupportOperation, pub token: String }`; `async fn issue(operator: &User, tenant: &Tenant, request: &OperationRequest) -> laravel::Result<Result<Issued, Refusal>>` (memanggil `approval_for` lalu `issue_with`); `async fn issue_with(operator, tenant, request, approval: Option<Approval>) -> laravel::Result<Result<Issued, Refusal>>`; `async fn approval_for(operator, tenant, spec, params_sha256) -> laravel::Result<Option<Approval>>` (S3: `Ok(None)`); `async fn hrms_client() -> laravel::Result<Option<OauthClient>>`, pencari klien `app_code = "hrms"`, rahasia terpasang, tidak dinonaktifkan, `events_uri` terisi (alamat HRMS = asal `events_uri`; tanpa kolom baru). Masalah isian (tiket, alasan, operasi tak dikenal, parameter) memakai `invalid!` seperti `session::open`; peran dicek ulang (`or_abort(403)`); tenant harus `Active`, ber-`database_name`, dan punya `TenantApplication` hrms `Active` tidak dinonaktifkan.

- [x] **Step 1: Tes gagal** (database sungguhan): `the_token_is_signed_by_the_current_platform_key_and_typed_support_jwt`, `the_claims_are_the_ones_the_spec_names_plus_params_hash_run_and_name`, `the_token_lives_five_minutes_at_most`, `every_token_has_a_new_jti_and_a_row_with_the_same_jti`, `audience_is_the_hrms_client_id`, `params_in_the_row_and_hash_in_the_token_agree`, `a_person_without_the_role_a_suspended_one_or_one_without_two_factor_is_refused`, `a_tenant_that_is_not_active_or_has_no_hrms_or_no_database_is_refused`, `no_hrms_client_with_an_address_is_refused`, `ticket_reason_and_params_are_validated_before_anything_is_signed` (tidak ada baris, tidak ada token), `an_operation_that_needs_approval_is_refused_without_one`, `without_s2_a_risky_operation_is_refused_with_the_clear_message` (lewat `issue`), `the_approver_cannot_be_the_requester`, `the_approver_must_be_an_approver_or_admin`, `an_approval_for_another_tenant_operation_or_params_is_refused`, `an_approval_backs_one_operation_only`, `a_refused_issue_leaves_no_row`.
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test --test support_operation_token -- --test-threads=1`.
- [x] **Step 3: Implementasi.** Baris dan tanda tangan dibuat setelah semua pemeriksaan lulus; `exp = iat + 300`; `jti` dari `str::random(32)`; token tidak pernah disimpan.
- [x] **Step 4: Tes hijau.**

### Task 5: HRMS, verifikasi token, buku `jti`, dan aktor dukungan

**Files:**
- Modify (dokumen dulu): `docs/04_Architecture/Domain_Modular_Architecture.md` (§3.1.10 operasi dukungan: letak berkas, aturan, keputusan audit dan event), `AGENTS.md` (baris `src/routes/` menyebut antarmuka dukungan), `docs/03_API_Specifications/openapi_hrms_core.yaml` (jalur `/support/operations/{operation}`)
- Create: `src/shared/auth/support.rs`, `database/tenant/2026_12_31_100000_create_support_calls.rs`, `src/shared/auth/tests/support_token_tests.rs`
- Modify: `src/shared/auth/mod.rs` (modul dan tes), `src/shared/tenancy/runtime.rs` (`NEWEST_MIGRATION`), `src/testing/fixtures.rs` (pembuat token tes), `src/domains/employees/delivery/http/handlers.rs` (`api_support_operations::store` sementara: menjawab `200` dengan nama operasi setelah `call.permits`), `src/routes/api.rs` (kelompok `(api_errors, Throttle::per_minute(30).bucket("support"), verify_support_call)` dengan `POST /v1/hrms/support/operations/{operation}`), `src/testing/routes_tests.rs` (kelompok baru wajib `verify_support_call` dan `Throttle`)
- Modify (SSO-AUTH, sesudah migrasi HRMS ada): `src/tenancy/support/classification.rs` (`support_calls` ke `HIDDEN`)

**Interfaces:**
- Consumes: `sso_sas::verify_signed`, `Expect` (T1); `Tenant`, `tenancy::run`, `api_error`.
- Produces: tabel `support_calls (id, tenant_id, jti string(64), operation string(64), actor_sub, ticket string(120), run_id bigint, status started|done|refused|failed, http_status nullable, timestamps; unique(tenant_id, jti))`; `struct SupportCall { tenant: Tenant, actor: User, operation: String, ticket: String, reason: String, approval: Option<u64>, run: u64, jti: String, params_sha256: String, token: String }` (`Debug` tanpa `token`), `FromRequestParts` seperti `Workspace`; `SupportCall::permission(&self) -> String` (`support.operate:<operation>`), `SupportCall::permits(&self, operation: &str) -> bool`, `SupportCall::params_match(&self, params: &Value) -> bool`; `pub fn params_sha256(&Value) -> String`; `pub const OPERATE: &str = "support.operate"`; middleware `verify_support_call`. Urutan middleware: ambil bearer → `verify_signed(typ "support+jwt", 300)` → `401 support_token_invalid` (satu kode untuk semua sebab) → kunci wajib ada → `operation` klaim sama dengan `{operation}` rute (`403 operation_mismatch`) → `tenant` klaim sama dengan `tenant` di badan (`403 tenant_mismatch`) → tenant ada di tabel pusat (`404 tenant_unknown`) → `tenancy::run` (galat tenant: `503` seperti `resolve_bearer_workspace`, `jti` belum terpakai) → insert `support_calls` (pelanggaran unik: `409 token_used`) → aktor dukungan → `context::add("support_call", ..)` → `next.run` → status buku diperbarui dari status respons. Aktor: `User` pusat yang dicari menurut `sub`; bila belum ada dibuat dengan `name` klaim dan email `support-<sub>@dukungan.invalid`, tanpa `TenantUser`, tanpa `sync`, tanpa `link_by_email`; baris yang sudah ada tidak diubah.

- [x] **Step 1: Tes gagal** (token dibuat `FakePlatform::sign_with`, header `typ` `support+jwt`; rute nyata dengan handler sementara): `a_valid_token_reaches_the_handler_and_spends_its_jti`, `an_expired_token_is_refused_401`, `a_token_at_its_expiry_second_is_refused`, `a_token_signed_by_another_key_is_refused`, `alg_none_is_refused`, `a_token_for_another_application_is_refused`, `an_id_token_or_a_logout_token_is_not_a_support_token`, `a_token_living_more_than_five_minutes_is_refused`, `a_token_without_jti_ticket_reason_or_params_hash_is_refused`, `the_same_token_twice_is_refused_409_and_runs_once`, `a_refused_operation_still_spends_the_token`, `a_token_for_another_operation_than_the_route_is_refused`, `a_token_for_another_tenant_than_the_body_is_refused`, `a_token_of_an_unknown_tenant_is_refused`, `a_tenant_that_is_not_ready_is_503_and_the_token_stays_unspent`, `a_body_that_differs_from_the_params_hash_is_refused`, `an_ordinary_access_token_is_not_taken_here_and_a_support_token_is_not_taken_elsewhere` (token dukungan di `/api/v1/hrms/employees` → 401), `the_support_actor_is_not_a_member_of_the_tenant_nor_linked_to_an_employee_nor_a_permission_holder`, `an_existing_account_of_the_same_sub_is_reused_unchanged`, `support_operate_is_not_among_the_permissions_and_no_default_role_holds_it`, `params_sha256_matches_the_shared_vector` (hash literal yang sama dengan T3).
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test shared::auth::tests::support_token_tests -- --test-threads=1`.
- [x] **Step 3: Ubah dokumen dulu, lalu implementasi** sesuai urutan di atas; migrasi mengikuti `2026_12_14_100000_create_idempotency_keys_table.rs`; perbarui `NEWEST_MIGRATION`. Kemudian di SSO-AUTH tambahkan `support_calls` ke `HIDDEN` (gagal tertutup sampai pemilik meninjau).
- [x] **Step 4: Tes hijau:** perintah di atas, `cargo test shared::tenancy::tests::isolation_tests::readiness_asks_for_the_newest_migration`, `cargo test shared::auth::tests::bearer_tests`, `cargo test testing::routes_tests`, `cargo test testing::api_contract_tests`; lalu di SSO-AUTH `caffeinate -i nice -n 10 cargo test --test support_classification -- --test-threads=1` (membangun ulang karena SSO-AUTH meng-compile migrasi HRMS).

### Task 6: HRMS, penanda "dukungan platform" pada audit

**Files:**
- Modify: `src/shared/audit/mod.rs`
- Test: `src/shared/audit/tests/support_marker_tests.rs` (tambahkan ke blok tes di `mod.rs`)

**Interfaces:**
- Consumes: konteks `support_call` yang dipasang middleware T5.
- Produces: `pub const SUPPORT_CONTEXT: &str = "support_call"` dan `pub const VIA: &str = "dukungan platform"`; `append` menggabungkan `meta.support = {via, operation, ticket, reason (dipotong 500), approval, run, jti}` bila konteks ada. Berlaku untuk semua jalur tulis (`record`, `record_change`, `record_access`), jadi use case mana pun yang kelak dipanggil dukungan otomatis bertanda. Penanda hanya dari konteks yang dipasang middleware, tidak pernah dari masukan permintaan.

- [x] **Step 1: Tes gagal:** `an_entry_written_during_a_support_call_carries_the_marker`, `the_marker_is_added_to_an_empty_meta_and_to_one_with_keys`, `an_entry_outside_a_support_call_has_no_marker`, `a_request_cannot_set_the_marker_by_any_header_or_body_field`, `the_reason_is_cut_at_500_characters`, `the_context_is_gone_after_the_request`.
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test shared::audit::tests::support_marker_tests -- --test-threads=1`.
- [x] **Step 3: Implementasi** di `append` (satu tempat); periksa dokumen `context` bahwa nilai terbawa ke antrean tetapi hilang di akhir permintaan.
- [x] **Step 4: Tes hijau** dan `cargo test shared::audit::tests` (regresi jejak).

### Task 7: HRMS, antarmuka dukungan dan empat operasi izin

**Files:**
- Create: `src/domains/employees/domain/support.rs`, `src/domains/employees/application/services/support/{catalog,add_role,remove_role,grant_permission,revoke_permission}.rs`
- Modify: `src/domains/employees/mod.rs` (modul, `pub use`, tes), `application/commands.rs`, `application/services/manage_permissions.rs`, `delivery/http/{handlers,requests}.rs` (handler sementara dari T5 diganti), `docs/03_API_Specifications/openapi_hrms_core.yaml` (skema badan, daftar enam nama, kode galat)
- Test: `src/domains/employees/tests/support_operation_tests.rs`, `src/domains/employees/tests/support_contract_tests.rs`

**Interfaces:**
- Consumes: `SupportCall`, `params_sha256` (T5); penanda audit (T6); `manage_permissions`, `PermissionRepository::member`, `EmployeeRepository::by_numbers`.
- Produces: `enum Operation` (enam varian, `name()`, `from_name()`, `ALL`, `spec() -> &'static Spec`, `permission() -> String` = `support.operate:<name>`); `struct Spec { audit: &'static [AuditAction], event: EventDecision, approval: bool }`; `enum EventDecision { Publishes(EventName), NoneBecause(&'static str) }`; `enum SupportCommand { AddRole{employee_number, role}, RemoveRole{..}, GrantPermission{employee_number, permission}, RevokePermission{..}, ResendInvitation{employee_number}, RevokeAccess{employee_number} }`; `struct SupportOutcome { changed: bool, summary: &'static str }`; `enum SupportRefusal { UnknownEmployee, NoAccount, UnknownRole, UnknownPermission, NotForSupport, Permission(PermissionRefusal), NotInvitable, AccessNotRevocable }` dengan kode dan pesan Indonesia; `manage_permissions::adjust(ports, tenant, actor: &User, id: u64, change: &Adjustment) -> laravel::Result<Result<bool, PermissionRefusal>>` (mengambil giliran, membaca, menerapkan tambah/cabut, menulis, mengaudit dalam satu transaksi, memakai ulang badan `update` tanpa menggandakannya; `actor_is_admin` selalu `false`); `catalog::run(ports, tenant, actor, command, proof: Option<String>) -> laravel::Result<Result<SupportOutcome, SupportRefusal>>`; handler `api_support_operations::store` (rute dan middleware dari T5), badan `{tenant, params}`; respons `200 {"data": {"operation", "changed", "summary"}, "correlation_id"}`; kode galat `operation_unknown` (404), `params_invalid` (422, tanpa kunci tak dikenal), `params_mismatch` (403), `approval_required` (403, operasi `approval: true` tanpa klaim `approval`), `employee_not_found` (404), `no_account`, `not_for_support` (422). Izin `permissions.manage` dan `audit.manage` tidak pernah bisa diberi atau dicabut dukungan (`not_for_support`). Keputusan audit: `AuditAction::PermissionsUpdated` (`access.updated`); keputusan event: `NoneBecause("use case izin tidak menerbitkan event outbox hari ini")` untuk keempatnya. Operasi hanya menyentuh anggota tenant (akun yang pernah masuk); karyawan tanpa akun ditolak `no_account`.

- [x] **Step 1: Tulis tes gagal.** `snake` = nama operasi dengan titik menjadi garis bawah (`employees_role_add`). `support_operation_tests.rs`, untuk tiap dari empat operasi: `<snake>_is_audited_as_support` (perubahan terjadi dan entri `access.updated` dengan `meta.support` lengkap, `actor_sub` = sub dukungan, `correlation_id` = `sup-<run>`), `<snake>_refuses_another_tenants_employee` (nomor ada hanya di tenant lain: `404`, tenant lain tidak berubah), `<snake>_twice_is_a_no_op_and_not_an_error`; ditambah `a_role_or_permission_that_does_not_exist_is_refused`, `permissions_manage_and_audit_manage_cannot_be_given_or_taken_by_support`, `an_employee_without_an_account_is_refused`, `an_unknown_operation_is_404`, `unknown_params_are_422_and_change_nothing`, `an_operation_that_needs_approval_without_the_claim_is_refused_403`, `a_concurrent_ordinary_save_is_not_overwritten` (dua perubahan bergiliran lewat `take_turn`), `the_ordinary_permission_screen_is_unchanged` (regresi `update`). `support_contract_tests.rs`: `every_operation_declares_typed_params_a_permission_an_audit_action_and_an_event_decision`, `every_operation_has_the_two_required_tests` (membaca `support_operation_tests.rs` dan menuntut fungsi `<snake>_is_audited_as_support` dan `<snake>_refuses_another_tenants_employee` untuk setiap nama di `Operation::ALL`), `an_operation_that_declares_an_event_publishes_it_with_the_support_actor_and_one_that_declares_none_publishes_nothing`, `the_names_are_exactly_the_ones_the_platform_catalog_lists` (larik literal yang sama dengan T3), `every_operation_name_is_in_the_openapi_contract`.
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test domains::employees::tests::support_ -- --test-threads=1` dan `cargo test testing::architecture_tests`.
- [x] **Step 3: Implementasi** domain, empat berkas operasi (masing-masing: validasi nama, `adjust`, hasil), `catalog::run` (pencocokan menyeluruh atas `SupportCommand`), tipe masukan bertipe di `requests.rs` yang menolak kunci tak dikenal, handler ramping yang memanggil `call.permits(operation)`, `call.params_match(..)`, `ports()`, dan `catalog::run` di dalam `tenancy::run` yang sudah dibuka middleware; pengisian OpenAPI.
- [x] **Step 4: Tes hijau:** filter di atas, lalu `cargo test testing::architecture_tests`, `cargo test testing::api_contract_tests`, `cargo test testing::routes_tests`, `cargo test domains::employees::tests::permission_tests`.

### Task 8: HRMS, operasi akses: kirim ulang undangan dan cabut akses

**Files:**
- Create: `src/domains/employees/application/services/support/{resend_invitation,revoke_access}.rs`
- Modify: `application/services/support/catalog.rs`, `domain/support.rs`, `mod.rs`, `delivery/http/requests.rs`, `docs/03_API_Specifications/openapi_hrms_core.yaml`
- Test: tambahan di `support_operation_tests.rs`

**Interfaces:**
- Consumes: `manage_access::invite(ports, tenant, actor, Some(token), vec![employee])`, `manage_access::revoke`, `link_account::account_of`, `not_held_by_others`; `SupportCall::token` sebagai `actor_token` (use case tidak berubah; platform membedakan token dukungan di T9).
- Produces: `resend_invitation::run(ports, tenant, actor, employee_number, proof: String)` memanggil `invite` dan memetakan `Invitation` (`skipped > 0` → `not_invitable`; `problem` → `422` berpesan masalah platform); `revoke_access::run(ports, tenant, actor, employee_number)` memakai pemeriksaan yang sama dengan handler `api_employee_app_access_revocations` (tanpa email dan akun → `access_not_revocable`; dipegang karyawan lain → `access_not_revocable`) lalu `revoke` (menjadwalkan `RevokeAccess`). Audit: `AccessInvited` dan `AccessRevocationRequested`; event: `NoneBecause(..)` keduanya.

- [x] **Step 1: Tes gagal** (platform palsu `client::fake()` menjawab `api/tenants/*/app-access`): `employees_access_invite_is_audited_as_support`, `employees_access_invite_refuses_another_tenants_employee`, `employees_access_revoke_is_audited_as_support`, `employees_access_revoke_refuses_another_tenants_employee`, `the_invitation_call_carries_the_support_token_as_actor_token`, `an_employee_who_may_not_be_invited_is_refused_with_the_reason`, `the_platform_saying_no_is_reported_not_swallowed`, `a_revocation_is_queued_with_the_support_sub_as_actor` (`queue::fake`), `an_access_held_by_another_employee_is_not_revoked`.
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test domains::employees::tests::support_ -- --test-threads=1`.
- [x] **Step 3: Implementasi** (dua berkas operasi, varian `Operation`, pencocokan di `catalog::run`).
- [x] **Step 4: Tes hijau:** filter di atas, `cargo test testing::architecture_tests`, `cargo test domains::employees::tests::support_contract_tests`, `cargo test domains::employees::tests::api_tests` (regresi akses karyawan).

### Task 9: Platform, `app-access` menerima token dukungan sebagai aktor

> **DILEWATI (keputusan mengikat pemilik, 2026-12-31):** ditunda bersama operasi "kirim ulang undangan"; langkah di bawah tidak dikerjakan di S3 dan tetap tak tercentang.

**Files:**
- Modify: `src/http/handlers/app_access.rs` (dan `src/actions/app_grants.rs` bila perlu)
- Test: `tests/support_app_access.rs`

**Interfaces:**
- Consumes: `oidc::read_own`, `SupportOperation` (T2), `OperationStatus`.
- Produces: `app_access::actor` mencoba token akses OAuth dulu; bila tidak cocok dan token adalah `support+jwt` buatan platform, aktor = operator dukungan **hanya bila** `operation == "employees.access.invite"`, `tenant` klaim sama dengan tenant jalur, `aud` = klien pemanggil, baris `support_operations` ber-`jti` itu masih `Issued` dan belum kedaluwarsa, dan `people.len() == 1`. Pemeriksaan `may_act` (peran konsol tenant) dilewati hanya untuk jalur ini; `open_tenant` (termasuk `manages_access`) tetap berlaku, jadi izin pemilik tenant atas pengelolaan akses oleh aplikasi tetap dihormati.

- [ ] **Step 1: Tes gagal:** `a_support_token_for_access_invite_may_invite_one_person`, `a_support_token_for_another_operation_is_refused`, `a_support_token_of_another_tenant_is_refused`, `a_support_token_for_another_client_is_refused`, `an_expired_or_finished_run_is_refused`, `more_than_one_person_is_refused`, `the_tenant_owner_switch_manages_access_is_still_respected`, `an_ordinary_actor_token_still_works` (regresi).
- [ ] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test --test support_app_access -- --test-threads=1`.
- [ ] **Step 3: Implementasi** perubahan terkecil pada `actor` dan `store`.
- [ ] **Step 4: Tes hijau** dan `cargo test --test app_access_api -- --test-threads=1`.

### Task 10: Platform, pelaksana panggilan, peringatan, dan pemberitahuan pemilik

**Files:**
- Create: `src/tenancy/support/operation_runner.rs`
- Modify: `src/tenancy/support/mod.rs`
- Test: `tests/support_operation_runner.rs`

**Interfaces:**
- Consumes: `issue` (T4), `SupportOperation`/`OperationStatus` (T2), `notify`, `AuditEvent::record_system`, `Membership` (peran `Owner`, aktif).
- Produces: `async fn run(operator: &User, tenant: &Tenant, request: &OperationRequest) -> laravel::Result<Result<SupportOperation, Refusal>>`. Memanggil `POST <asal events_uri>/api/v1/hrms/support/operations/<operation>` dengan `Authorization: Bearer <token>`, `X-Correlation-Id: sup-<run id>`, badan `{tenant: <public_id>, params}`, tanpa pengalihan, batas waktu 20 detik, **tanpa percobaan ulang otomatis**. Pemetaan: `200` → `Succeeded` (pesan dari `data.summary`); `4xx` → `Refused` (`error.code`, `error.message` dipotong 255); `5xx` atau `429` → `Failed`; galat sambungan atau batas waktu → `Unknown`. Peringatan (satu per jenis, operator, tenant per jam lewat `cache::add`; dicatat `AuditEvent::record_system(.., "support_operation_alert", ..)` dan `notify` ke setiap `support_role = Admin`): operasi `High` yang berhasil; lebih dari 3 operasi oleh satu operator pada tenant yang sama dalam 24 jam; 3 atau lebih `Refused`/`Failed` oleh satu operator dalam 60 menit. Pemilik tenant (`Owner` aktif) diberi tahu lewat `notify` setelah operasi berhasil (nama operasi, tiket, alasan), tanpa diminta menyetujui.

- [x] **Step 1: Tes gagal** (`client::fake()`): `a_success_is_logged_and_the_owners_are_told`, `a_refusal_from_hrms_is_logged_with_its_code_and_nobody_is_told`, `a_server_error_is_logged_as_failed`, `a_timeout_is_logged_as_unknown_and_is_not_retried`, `the_call_goes_to_the_hrms_client_address_with_the_token_the_correlation_id_and_only_the_typed_params`, `the_token_appears_in_no_row_log_or_error_message`, `another_tenants_address_or_public_id_is_never_used`, `a_high_risk_success_alerts_every_support_admin`, `more_than_three_runs_in_a_day_by_one_operator_on_one_tenant_alerts`, `repeated_refusals_alert`, `an_alert_is_sent_once_an_hour`, `a_refused_issue_calls_nothing`.
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test --test support_operation_runner -- --test-threads=1`.
- [x] **Step 3: Implementasi.** Baris diperbarui satu kali ke status akhir; hasil HRMS tidak disimpan selain kode dan pesan.
- [x] **Step 4: Tes hijau.**

### Task 11: Platform, handler, rute, dan tab "Dukungan" pada `Tenant.tsx`

**Files:**
- Create: `src/http/handlers/superadmin/support_operations.rs`, `resources/js/components/superadmin/support-operations.tsx`
- Modify: `src/http/handlers/superadmin/mod.rs`, `src/http/handlers/superadmin/tenants.rs` (props `operations` dan `operationRuns` hanya untuk peran dukungan), `src/routes/web.rs`, `resources/js/pages/superadmin/Tenant.tsx`
- Test: `tests/support_operations_console.rs`

**Interfaces:**
- Consumes: `run` (T10), `catalog` (T3), `ensure_support_role(SupportRole::Operator)`.
- Produces: `POST /superadmin/tenants/{tenant:slug}/support-operations` (`operation`, `ticket`, `reason`, `params`, `code`), `GET /superadmin/support-operations/{operation}` (satu baris riwayat). Rute dipasang persis seperti `support-sessions` oleh T7 S1 (404 untuk selain peran dukungan, `code` wajib). Komponen `SupportOperations({ tenant, operations, runs })`: pilih operasi (label, tingkat risiko, tanda "butuh persetujuan"), kolom parameter dibuat dari metadata katalog (teks atau pilihan), tiket, alasan, tombol dibungkus `Confirm` seperti tombol tangguhkan; tabel riwayat 20 baris (waktu, operator, operasi, tiket, status, kode hasil, persetujuan). Untuk operasi yang butuh persetujuan, formulir menampilkan pesan dari `Refusal::message` bila ditolak. Teks Indonesia.

- [x] **Step 1: Tes gagal:** `only_support_operators_can_run_an_operation` (superadmin tanpa peran, pemilik tenant: 404), `an_operator_without_two_factor_goes_to_the_account_page`, `a_change_needs_the_authenticator_code`, `ticket_reason_operation_and_params_are_validated`, `an_operation_that_needs_approval_shows_the_clear_refusal`, `a_run_writes_one_row_and_redirects_to_the_tab_with_the_outcome`, `the_tab_props_list_operations_and_the_tenants_history_for_support_only`, `history_never_shows_another_tenants_runs`, `a_revoked_support_role_can_no_longer_run_an_operation` (setelah `support:revoke`), `no_token_or_credential_is_in_any_prop`.
- [x] **Step 2: Jalankan, harus gagal:** `caffeinate -i nice -n 10 cargo test --test support_operations_console -- --test-threads=1`.
- [x] **Step 3: Implementasi** handler resource-style, props, komponen, dan sambungan tab (kartu "Operasi dukungan" di bawah kartu konsol).
- [x] **Step 4: Tes hijau**, lalu `npm run types:check` dan `npm run check`.

### Task 12: Dokumentasi, catatan pelaksanaan, dan gerbang akhir kedua proyek

**Files:**
- Modify: `docs/support-access.md` (bagian "Operasi bernama": alur, katalog, cara membaca log dua sisi, batas), `docs/tenancy-operations.md` bila ada env baru (tidak ada yang diharapkan), spec `2026-12-31-support-database-access-design.md` (tambah "Catatan pelaksanaan S3": keputusan, temuan, bukti merah ke hijau, yang tidak teruji)

- [x] **Step 1: Tulis dokumen dan catatan.** Catatan wajib menyebut: tidak ada operasi koreksi data (menunggu daftar 10 permintaan), titik ekstensi, dan semua butir di "Butir terbuka".
- [x] **Step 2: Gerbang SSO-AUTH** (satu per satu, `pgrep -x rustc` kosong dulu, semuanya `caffeinate -i nice -n 10`): `cargo fmt --check`; `cargo clippy --all-targets`; `cargo test --test support_operations_table`, `--test support_operation_catalog`, `--test support_operation_token`, `--test support_operation_runner`, `--test support_operations_console`, `--test support_app_access` (masing-masing `-- --test-threads=1`); regresi `--test support_classification`, `--test support_console`, `--test support_access`, `--test app_access_api`, `--test console_tenants`; `cd packages/sso-sas && cargo test`; `npm run types:check`; `npm run check`; `npm run build` sekali.
- [x] **Step 3: Gerbang HRMS** (tes terarah saja): `cargo fmt --check`; `cargo test shared::auth::tests::support_token_tests`, `shared::audit::tests`, `domains::employees::tests::support_`, `domains::employees::tests::permission_tests`, `domains::employees::tests::api_tests`, `testing::architecture_tests`, `testing::api_contract_tests`, `testing::routes_tests`, `shared::tenancy::tests::isolation_tests::readiness_asks_for_the_newest_migration` (masing-masing `-- --test-threads=1`); `cargo clippy --all-targets` sekali di akhir.
- [ ] **Step 4 (TIDAK DIKERJAKAN: butuh dua aplikasi dev hidup dan `support:grant`; tidak otomatis): Uji asap manual, tidak otomatis** (dua aplikasi dev jalan, `support:grant` untuk satu akun): jalankan `employees.access.invite` pada karyawan uji dari tab "Dukungan". Harapan: baris `support_operations` berstatus `succeeded`; entri `employee.access_invited` di `audit_events` tenant dengan `meta.support.via = "dukungan platform"`, tiket dan alasan; token yang sama dikirim ulang dengan `curl` mendapat `409 token_used`.

## Cakupan terhadap spec (self-review)

5.1 peran dan 2FA → dipakai dari S1, dicek ulang di T4 dan T11; pemohon dan penyetuju berbeda → T4. 5.2 token (5 menit, sekali pakai, klaim) → T1, T4, T5; antarmuka HRMS, izin tersurat, aktor `support`, audit bertanda, event → T5 sampai T8; katalog awal → T3, T7, T8 (koreksi bidang: butir terbuka, dengan titik ekstensi). 5.4 log platform dan tenant → T2, T6, T10 (log tenant operasi = `audit_events` HRMS; `core.support_events` tidak dipakai). 5.5 pemberitahuan pemilik dan peringatan → T10 (sebagian; jam kerja dan ambang baris milik S2). 5.6 antarmuka → T11. 7 tes keamanan: kedaluwarsa, pakai ulang, tanda tangan salah, tenant tidak cocok, operasi tak dikenal, parameter di luar skema (T5, T7), aktor tanpa peran (T4, T11), penyetuju sama (T4), audit di dua sisi (T7, T8, T10), tenant lain tidak terpengaruh (T7, T8, T10). Kesesuaian nama: `Operation::ALL`, `catalog()`, dan klaim token sama di T3, T4, T5, T7.

## Butir terbuka (perlu keputusan pemilik)

1. **Daftar 10 permintaan support yang paling sering** (spec butir 1): operasi koreksi data **tidak dibuat** karena tidak ada use case HRMS yang menaunginya. Titik ekstensi: satu berkas per operasi di `application/services/support/`, satu baris di `OperationSpec` katalog platform, satu varian `Operation`, dan dua tes bernama yang dipaksa `support_contract_tests` (tambahkan juga tes tenant lain dan audit).
2. **Operasi mana yang butuh persetujuan.** Usul saya: `role.add` dan `permission.grant` (menaikkan hak). Selama S2 belum ada, keduanya ditolak; empat lainnya jalan.
3. **Event outbox.** Use case izin, undangan, dan pencabutan akses tidak menerbitkan event hari ini, jadi keputusan event keenam operasi adalah "tidak ada" (dites). Menambah event `hrms.access.*` berarti mengubah katalog event dan use case biasa, bukan hanya dukungan.
4. **Operasi di domain HRMS lain** (cuti, absensi, dst.) butuh keputusan komposisi: domain tidak boleh saling impor dan daftar domain di tes arsitektur tetap; usul saya registri operasi dirakit di `app.rs`, bukan domain ke-17.
5. **Peringatan di luar jam kerja tenant** ditunda ke S2: platform tidak tahu jam kerja tenant (zona waktu hanya ada di `tenant_settings` HRMS).
6. **Token yang sudah terbit tidak bisa dicabut** bila peran dukungan dicabut dalam 5 menit itu; batasnya umur token. Dicatat sebagai risiko di spec bagian 8.

## Keputusan produk atas butir terbuka (2026-12-31, usulan saya; pemilik boleh mengoreksi)

Pelaksana mengikuti keputusan ini; tiap butir mudah dibalik karena hanya mengubah satu entri katalog atau satu tugas.

1. **Event outbox (butir 2): tidak ada di v1.** Use case izin, undangan, dan cabut akses tidak menerbitkan event hari ini; operasi dukungan memakai use case yang sama, jadi keputusan event per operasi adalah "tidak ada" dan dites. Menambah event `hrms.access.*` adalah perubahan katalog event tersendiri, bukan bagian S3.
2. **Operasi yang butuh persetujuan orang kedua (butir 6):** `role.add` dan `permission.grant` (keduanya menambah hak, jadi menaikkan risiko). `role.remove`, `permission.revoke`, dan pencabutan akses tidak butuh persetujuan karena mengurangi hak. Tanpa S2, kedua operasi pertama ditolak dengan pesan jelas, bukan dilewati.
3. **Operasi dari domain lain (butir 7):** v1 hanya di domain `employees`. Operasi domain lain menunggu keputusan komposisi (registri di `app.rs`) pada fase berikutnya.
4. **T9 dan operasi "kirim ulang undangan" ditunda dari v1 (butir 5).** Itu melebarkan API platform `app-access` sehingga token dukungan bisa bertindak sebagai aktor, yaitu perubahan keamanan di platform yang tidak diperlukan untuk role, izin, dan pencabutan akses. **Pelaksana melewati T9 dan bagian "kirim ulang undangan" dari T8**, dan mengerjakan hanya operasi cabut akses di T8. Catat sebagai pekerjaan lanjutan.
5. **Aktor dukungan di HRMS:** `User` pusat pengganti `support-<sub>@dukungan.invalid` seperti diusulkan T-aktor di rencana, bukan anggota tenant, tanpa sinkronisasi dan tanpa `link_by_email`. Pelaksana memastikan pengguna ini tidak bisa masuk lewat SSO dan tidak muncul di daftar anggota tenant atau laporan.
