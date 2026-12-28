# Tagihan dari Dalam Aplikasi (Tahap 1: SSO-AUTH) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** SSO-AUTH menyediakan kuota kredit, aturan "owner tetap bisa membayar", API tagihan untuk aplikasi, dan pendapatan per aplikasi.

**Architecture:** Aturan tetap di `actions/billing.rs` dan `actions/tenants.rs`; handler API hanya memeriksa pemanggil lalu memanggilnya. Semua perubahan akses hanya berlaku untuk klien bertanda `billing_page`.

**Tech Stack:** Laravel for Rust (baca dokumen versi terpasang lewat skill `writing-laravel-rust-apps` sebelum memakai API yang belum dipakai berkas tetangga), Inertia + React + shadcn, PostgreSQL.

**Spec:** `docs/superpowers/specs/2026-12-17-ai-tools-sso-billing-design.md` (tahap 1). Tahap 2–4 mendapat rencana sendiri setelah tahap ini selesai.

## Global Constraints

- Semua perintah dijalankan di `SSO-AUTH/`. Folder ini tanpa git: tidak ada langkah commit; catat kemajuan di ledger.
- Kode masa tenggang tetap `GRACE_DAYS = 7`, periode `[1, 3, 6, 12]`.
- Teks untuk pengguna berbahasa Indonesia. Kesalahan API berbentuk `{ "error": "<kode>", "message": "..." }` seperti `app-access`.
- Kunci Midtrans tidak boleh muncul di jawaban atau log.
- Tanpa dependensi baru. Migrasi hanya maju.
- Jalankan hanya tes yang terkait, bukan seluruh suite. Sesudah tiap jalan, pastikan tidak ada database atau role tes tersisa: `psql -d postgres -Atc "select datname from pg_database where datname like 'esastest%' or datname ~ '^lararust_' union all select rolname from pg_roles where rolname like 'esastest%'"` harus kosong. Jangan sentuh database `lararust`.
- Sesi lain mungkin sedang bekerja di `HRMS/`: periksa waktu ubah berkas sebelum menulis, dan jangan ubah apa pun di sana.

## Review Focus

1. Notifikasi Midtrans yang datang dua kali: periode dan kuota hanya tercatat sekali (tes di Task 3).
2. Langganan yang mulai tanggal 31: tidak ada jendela kuota kembar atau kosong (Task 3).
3. `actor_token` anggota biasa atau milik klien lain: ditolak (Task 5).
4. Nomor tagihan organisasi lain, atau tagihan gabungan beberapa aplikasi: 404 (Task 6).
5. `return_url` berhost mirip (`http://localhost:4001.jahat.example`): ditolak (Task 6).

## Berkas

| Berkas | Isi |
|---|---|
| `database/migrations/2026_12_17_000000_add_in_app_billing.rs` | Kolom dan tabel baru |
| `src/models/{billing,oauth}.rs` | `SubscriptionPeriod` dan kolom baru |
| `src/actions/billing.rs` | Kuota, status, tagihan perpanjangan |
| `src/actions/tenants.rs`, `src/actions/{applications,oauth}.rs`, `src/http/handlers/oauth_userinfo.rs` | Akses per klien |
| `src/http/handlers/app_billing.rs` (baru), `app_invoices.rs`, `app_invoice_payments.rs`, `app_invoice_status_checks.rs` (baru), `src/routes/api.rs` | API |
| `src/console/{billing,sso}.rs`, `src/http/handlers/superadmin/{clients,application_prices,applications,billing}.rs` | Pengaturan dan laporan |
| `resources/js/pages/superadmin/{Clients,Client,Applications,Billing}.tsx` | UI |
| `tests/in_app_billing.rs` (baru) | Semua tes tahap ini |

---

### Task 1: Klien bertanda dan harga berkuota

**Files:** migrasi, `src/models/{billing,oauth}.rs`, `src/actions/{billing,oauth}.rs`, `src/console/{billing,sso}.rs`, `tests/in_app_billing.rs`

**Interfaces — Produces:**
- Kolom: `oauth_clients.billing_page: bool` (bawaan `false`), `app_prices.monthly_credits: Option<i64>`, `invoice_lines.monthly_credits: Option<i64>`, `invoices.return_url: Option<String>` (1024), `subscriptions.anchored_at: Option<Timestamp>`.
- Tabel `subscription_periods { tenant_id (cascade), app_code (16), starts_at, ends_at, monthly_credits nullable, timestamps }`, model `SubscriptionPeriod`.
- `billing::set_terms(code: &str, monthly_amount: i64, monthly_credits: Option<i64>) -> laravel::Result<()>`; `None` mempertahankan angka lama. `billing::set_price(code, amount)` tetap ada dan memanggilnya dengan `None`.
- `oauth::set_billing_page(client: OauthClient, on: bool) -> laravel::Result<OauthClient>`
- Konsol: `billing:price <app> <amount> [--credits N]`, `sso:client ... --billing-page` (butuh `--app`, tidak boleh `--public`).

- [ ] **Step 1: Tulis tes yang gagal.** Buat `tests/in_app_billing.rs` dengan helper berikut (pola `charging()` dan `midtrans_says`/`notify` disalin dari `tests/billing.rs`):

```rust
const CALLBACK: &str = "http://localhost:4001/callback";

struct Aitools { tenant: Tenant, owner: User, client: OauthClient, basic: String }

/// AITOOLS in the catalogue, switched on by a tenant, with a confidential client that has a billing page.
async fn aitools() -> laravel::Result<Aitools> {
    catalog::add("AITOOLS", catalog::Details {
        area: "AI Tools".into(), summary: "Asisten AI".into(),
        group: Group::Operasional, requires: Vec::new(),
    }).await?;
    let owner = User::factory().create().await?;
    let tenant = tenants::create(&owner, "PT Maju Jaya", "maju-jaya").await?;
    tenants::activate(&tenant, "AITOOLS").await?;
    let (client, secret) = oauth::register_client("AI Tools", &[CALLBACK.to_owned()], None, true).await?;
    let client = oauth::link_to_application(client, "AITOOLS", None).await?;
    let client = oauth::set_billing_page(client, true).await?;
    let basic = format!("Basic {}", STANDARD.encode(format!("{}:{}", client.client_id, secret.unwrap())));

    Ok(Aitools { tenant, owner, client, basic })
}
```

```rust
#[laravel::test(app = charging)]
async fn a_price_for_an_app_with_a_billing_page_needs_a_quota(app: Application) -> laravel::Result<()> {
    aitools().await?;
    assert!(billing::set_terms("AITOOLS", 150_000, None).await.is_err());
    billing::set_terms("AITOOLS", 150_000, Some(10_000)).await?;
    billing::set_terms("AITOOLS", 175_000, None).await?; // keeps the quota
    app.assert_database_has("app_prices", json!({ "app_code": "AITOOLS", "monthly_amount": 175_000, "monthly_credits": 10_000 })).await;
    Ok(())
}
```

Tambah juga `a_billing_page_cannot_be_marked_on_a_client_that_cannot_hold_one`: `set_billing_page(.., true)` gagal untuk klien publik, klien tanpa `app_code`, dan klien aplikasi yang sudah berharga tanpa kuota; `sso:client` biasa menghasilkan `billing_page = false`.

- [ ] **Step 2:** `cargo test --test in_app_billing` → gagal kompilasi karena `set_terms` belum ada.
- [ ] **Step 3:** Implementasikan migrasi, model, `set_terms`, `set_billing_page`, dan opsi konsol. Kuota kosong untuk aplikasi berklien bertanda ditolak dengan `invalid!(monthly_credits => "Isi kuota kredit bulanan.")`.
- [ ] **Step 4:** `cargo test --test in_app_billing --test billing --test console_sso` → semua lolos.

### Task 2: Akses saat lewat masa tenggang, dan `two_factor`

**Files:** `src/actions/{tenants,applications,oauth}.rs`, `src/http/handlers/oauth_userinfo.rs`, `tests/in_app_billing.rs`

**Interfaces — Produces:**
- `tenants::Granting { tenant: Tenant, role: Role, level: Level, permissions: Vec<String> }`
- `tenants::granting_to(client: &OauthClient, user_id: u64) -> laravel::Result<Vec<Granting>>`; dipakai `userinfo`, `oauth::is_open_to`, `applications::{access_of, close_lost_access}`.
- `tenants::granting(user_id, code)` tidak berubah (dipakai `app_access`).
- `userinfo` menambah `two_factor: bool` (`user.has_two_factor()`).

Aturan `granting_to` untuk klien bertanda: peran `Owner`/`Admin` yang punya `<kode>.access` mendapat tambahan `<kode>.billing`; bila lewat tenggang, izinnya **hanya** `<kode>.billing`. `level` dihitung dari izin asli, sehingga admin yang menunggak tetap `admin`. Klien tidak bertanda persis seperti `granting`.

- [ ] **Step 1: Tulis tes yang gagal.** Token diterbitkan sesudah `app.travel`, karena access token hidup 15 menit.

```rust
async fn userinfo(app: &Application, a: &Aitools, user: &User) -> TestResponse {
    let token = oauth::issue_tokens(a.client.id, user.id).await.unwrap().access_token;
    app.get("/api/oauth/userinfo").header("authorization", format!("Bearer {token}")).await
}
```

- `paid_up_owners_may_pay_and_members_may_not`: owner → `tenants.0.permissions` = `["aitools.access","aitools.billing","aitools.manage"]`; anggota yang diberi akses (`access::set(tenant.id, user.id, "AITOOLS", Level::User)`) → `["aitools.access"]`.
- `after_the_grace_period_only_an_owner_gets_in_and_only_to_pay`: `set_terms("AITOOLS", 150_000, Some(10_000))`, `app.travel(8.days())` → owner: `tenants.0.permissions` = `["aitools.billing"]`, `tenants.0.app_role` = `"admin"`; anggota: 401 `invalid_token`.
- `an_app_without_a_billing_page_closes_to_everyone`: klien kedua untuk `AITOOLS` tanpa tanda, keadaan lewat tenggang → `oauth::is_open_to` bernilai `false` untuk owner.
- `the_scheduled_close_keeps_the_owner_signed_in`: owner dan anggota punya token, lewat tenggang, `applications::close_lost_access()` → token anggota dicabut, token owner tidak.
- `userinfo_says_whether_the_account_has_two_step_verification`: `two_factor` `false`, lalu `true` setelah `two_factor_confirmed_at` diisi.

- [ ] **Step 2:** `cargo test --test in_app_billing` → gagal.
- [ ] **Step 3:** Implementasikan.
- [ ] **Step 4:** `cargo test --test in_app_billing --test oauth --test oidc --test access_notices --test app_notices --test app_access_api` → semua lolos.

### Task 3: Periode, jendela kuota, dan status

**Files:** `src/actions/billing.rs`, `tests/in_app_billing.rs`

**Interfaces — Consumes:** Task 1. **Produces:**

```rust
pub enum Standing { Free, Active, Grace, Lapsed }            // serde snake_case
pub struct Quota { pub credits: i64, pub starts_at: Timestamp, pub ends_at: Timestamp }
pub struct Status {
    pub status: Standing,
    pub ends_at: Option<Timestamp>,
    pub grace_ends_at: Option<Timestamp>,
    pub monthly_amount: Option<i64>,
    pub quota: Option<Quota>,
}
pub async fn status(tenant_id: u64, app: &BusinessApp) -> laravel::Result<Status>
pub async fn renewal_invoice(tenant: &Tenant, actor: &User, code: &str, months: i64) -> laravel::Result<Invoice>
```

- `renewal_invoice` menagih aplikasi itu (dan prasyarat berharganya) walau masih lunas; `invoices.app_code` kosong; tagihan tertunda yang sama dikembalikan, bukan dibuat dua kali.
- Saat tagihan dibuat, `invoice_lines.monthly_credits` disalin dari harga.
- Saat lunas, tiap baris menulis satu `SubscriptionPeriod`. `anchored_at` diisi ulang bila langganan sebelumnya kosong atau sudah habis; selain itu dipertahankan.
- Jendela ke-n mulai di `anchored_at + n bulan` (dihitung dari jangkar, tidak berantai) dan berakhir di `min(anchored_at + (n+1) bulan, ends_at)`. Acuannya `min(now, ends_at - 1)`, sehingga masa tenggang memakai jendela terakhir. Kreditnya dari periode yang memuat awal jendela.
- `quota` kosong bila `Free`, `Lapsed`, atau belum pernah dibayar. Langganan lama tanpa periode memakai angka pada harga sekarang.

- [ ] **Step 1: Tulis tes yang gagal** (helper `paid(app, &a, months)` = `renewal_invoice` + `midtrans_says(.., "settlement")` + `notify`):

- `a_free_or_unbilled_app_has_no_quota`: tanpa harga → `Free`, `quota` `None`.
- `pricing_an_app_in_use_starts_an_unpaid_grace`: → `Grace`, `quota` `None`; `travel(8.days())` → `Lapsed`.
- `paying_opens_a_window_that_moves_each_month`: bayar 3 bulan → `Active`, `quota.credits == 10_000`, `quota.starts_at == now`; `travel(32.days())` → `starts_at` maju satu bulan.
- `a_later_price_keeps_what_was_bought`: bayar 3 bulan, `set_terms(.., Some(5_000))` → tetap 10.000; bayar 1 bulan lagi, maju ke bulan ke-4 → 5.000.
- `grace_keeps_the_last_window`: bayar 1 bulan, `travel(33.days())` → `Grace`, `quota.starts_at` sama dengan sebelum habis.
- `a_repeated_notification_records_one_period`: `notify` dua kali → `assert_database_count("subscription_periods", 1)` dan `ends_at` maju sekali.
- `month_end_anchors_neither_repeat_nor_skip_a_window`: waktu dipatok ke 31 Januari, bayar 3 bulan; periksa status pada tiap hari selama 90 hari: `starts_at` tidak pernah mundur, hanya punya tiga nilai berbeda, dan selalu `starts_at <= now < ends_at`.

- [ ] **Step 2:** jalankan → gagal. **Step 3:** implementasikan (pisahkan pembuatan tagihan yang sekarang ada di `billing::invoice` supaya `renewal_invoice` memakainya, jangan menyalin). **Step 4:** `cargo test --test in_app_billing --test billing` → lolos.

### Task 4: API status langganan

**Files:** `src/http/handlers/app_billing.rs`, `src/routes/api.rs`, `tests/in_app_billing.rs`

**Interfaces — Produces:** `GET /api/tenants/{tenant}/subscription` → `Status` sebagai JSON, `cache-control: no-store`, batas 600/menit per klien. Di `app_billing.rs`, dipakai Task 5 dan 6:

```rust
pub async fn caller(tenant: &str, authorization: Option<&str>) -> laravel::Result<Result<(OauthClient, Tenant, BusinessApp), Response>>
pub async fn actor(client: &OauthClient, tenant: &Tenant, token: Option<&str>) -> laravel::Result<Result<User, Response>>
```

`caller`: kredensial salah, klien publik, tanpa aplikasi, atau tanpa tanda → 401 `invalid_client`; organisasi tak dikenal atau tidak aktif, atau aplikasinya belum diaktifkan/dinonaktifkan → 403 `application_unavailable` (tidak disyaratkan lunas). `actor`: token kosong, kedaluwarsa, atau milik klien lain → 401 `invalid_actor`; `granting_to` tidak memberi `<kode>.billing` di organisasi itu → 403 `actor_not_allowed`. Pakai ulang `app_access::{application_client, invalid_client}`.

- [ ] **Step 1: Tes:** `an_app_reads_its_subscription` (setelah bayar: `status` `"active"`, `monthly_amount` 150000, `quota.credits` 10000); `only_a_client_with_a_billing_page_may_ask` (401 untuk klien tanpa tanda dan secret salah); `another_organisation_is_not_readable` (organisasi tanpa aplikasi itu → 403 `application_unavailable`).
- [ ] **Step 2–4:** gagal (404), implementasikan, `cargo test --test in_app_billing --test app_access_api` → lolos.

### Task 5: API daftar dan buat tagihan

**Files:** `src/http/handlers/app_invoices.rs`, `src/actions/billing.rs`, `src/routes/api.rs`, `tests/in_app_billing.rs`

**Interfaces — Consumes:** `app_billing::{caller, actor}`, `billing::renewal_invoice`. **Produces:**
- `POST /api/tenants/{tenant}/invoices/list` `{actor_token}` → `{ "invoices": [Invoice] }`, 24 terbaru, hanya yang semua barisnya aplikasi ini.
- `POST /api/tenants/{tenant}/invoices` `{actor_token, months}` → `Invoice`, status 201. Batas 60/menit per klien.
- `Invoice` JSON: `{ number, status, months, amount, created_at, paid_at, lines: [{ app, monthly_amount }] }`.

- [ ] **Step 1: Tes:** `an_owner_renews_from_the_application` (201, `amount` 450000 untuk 3 bulan, lalu muncul di `list`); `asking_twice_gives_the_same_invoice`; `a_member_or_another_clients_token_is_refused` (403 `actor_not_allowed`, 401 `invalid_actor`, `assert_database_count("invoices", 0)`); `a_lapsed_owner_can_still_be_billed`; `months_outside_the_choices_are_refused` (422); `a_combined_invoice_is_not_listed` (tagihan "perpanjang semua" dengan HRMS berharga tidak muncul).
- [ ] **Step 2–4:** gagal, implementasikan, `cargo test --test in_app_billing --test billing` → lolos.

### Task 6: API bayar dan cek status

**Files:** `src/http/handlers/app_invoice_payments.rs`, `app_invoice_status_checks.rs`, `src/actions/billing.rs`, `src/http/handlers/invoice_payments.rs`, `src/routes/api.rs`, `tests/in_app_billing.rs`

**Interfaces — Produces:**
- `billing::payment_page(tenant, payer, invoice, return_url: Option<&str>)`; `None` memakai alamat console seperti sekarang.
- `POST /api/tenants/{tenant}/invoices/{number}/payment` `{actor_token, return_url}` → `{ "url": "..." }`.
- `POST /api/tenants/{tenant}/invoices/{number}/status` `{actor_token}` → `Invoice` sesudah `billing::sync`.

`return_url` harus seasal (skema, host, port — diurai, bukan dibandingkan awalannya) dengan salah satu `redirect_uris` klien, selain itu 422. Halaman yang sudah pernah dibuka dikembalikan apa adanya. Nomor yang bukan milik organisasi itu, atau bukan khusus aplikasi itu → 404 `not_found`.

- [ ] **Step 1: Tes:** `paying_returns_the_customer_to_the_application` (palsukan `app.sandbox.midtrans.com/snap/v1/transactions`; periksa `callbacks.finish` yang dikirim = `return_url`, dan `url` di jawaban); `a_return_address_elsewhere_is_refused` untuk `https://jahat.example/`, `http://localhost:4001.jahat.example/`, `http://localhost:4002/` (422, tidak ada panggilan ke Midtrans); `checking_the_status_settles_a_paid_invoice` (`midtrans_says` settlement → `status` `"paid"`, lalu `subscription` `"active"`); `another_tenants_invoice_is_not_found` (404 untuk bayar dan status).
- [ ] **Step 2–4:** gagal, implementasikan, `cargo test --test in_app_billing --test billing` → lolos.

### Task 7: Superadmin — tanda klien, kuota, pendapatan per aplikasi

**Files:** `src/http/handlers/superadmin/{clients,application_prices,applications,billing}.rs`, `src/actions/oauth.rs` (`Settings.billing_page`), `resources/js/pages/superadmin/{Clients,Client,Applications,Billing}.tsx`, `tests/in_app_billing.rs`

**Interfaces — Produces:** `ClientForm.billing_page: Option<bool>`; `Price.monthly_credits: Option<i64>` (0 sampai 1_000_000_000); prop `billingPage` pada halaman klien, `credits` pada tiap aplikasi, dan `revenueByApp: [{ month, app, amount }]` pada halaman billing (`amount` = `monthly_amount * months` dari baris tagihan lunas, bulan menurut Jakarta, setahun terakhir).

Isian kuota berada di samping harga pada halaman Aplikasi, tempat harga diatur sekarang.

- [ ] **Step 1: Tes HTTP** (pola masuk superadmin dari `tests/superadmin_applications.rs`): `the_operator_marks_a_client_and_sets_its_quota` (PUT klien dengan `billing_page: true`, PUT harga dengan `monthly_credits`, lalu `assert_database_has`); `revenue_is_split_by_application` (satu tagihan 3 bulan lunas → `revenueByApp.0.app` `"AITOOLS"`, `amount` 450000).
- [ ] **Step 2:** `cargo test --test in_app_billing` → gagal.
- [ ] **Step 3:** Implementasikan handler, lalu UI dengan komponen shadcn yang sudah dipakai halaman itu: `Switch`/`Checkbox` "Punya halaman tagihan", `Input` "Kuota kredit per bulan", tabel pendapatan per aplikasi.
- [ ] **Step 4:** `cargo test --test in_app_billing --test superadmin_applications --test superadmin_overview` → lolos; `npm run types:check`, `npx vp check` pada berkas yang diubah, dan `npm run build` → bersih.

### Task 8: Dokumentasi dan pemeriksaan akhir

**Files:** `docs/billing.md`, `docs/sso-integration.md`

- [ ] **Step 1:** `docs/billing.md`: kuota (`--credits`), mendaftarkan `AITOOLS` di katalog tanpa prasyarat, `sso:client --billing-page`, dan celah refund yang diketahui. `docs/sso-integration.md`: izin `<kode>.billing`, keadaan lewat tenggang, `two_factor`, dan lima endpoint beserta kode kesalahannya.
- [ ] **Step 2:** `cargo clippy --all-targets` dan `cargo fmt --check` → bersih.
- [ ] **Step 3:** Jalankan sekali lagi semua berkas tes yang disebut di atas → lolos, lalu pastikan database dan role tes bersih.
