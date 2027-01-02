# Akses database dukungan, fase S1 (jalur baca): rencana kerja

> **Untuk pelaksana:** kerjakan tugas berurutan T1 → T8, satu tugas per agen, dengan TDD (tes dulu, lihat gagal, baru kode). Langkah dicentang saat selesai. Baca juga `AGENTS.md` SSO-AUTH dan skill di `.agents/skills/`; jangan menebak API framework.

**Tujuan:** operator dukungan dapat membuka sesi baca-saja pada database satu tenant (tiket dan alasan wajib), menjalankan `SELECT` yang dijaga, dengan kolom sensitif bermasker, dan setiap aksi tercatat tak bisa diubah di platform dan di database tenant.

**Arsitektur:** proses web hanya menulis permintaan dan membaca hasil; eksekusi nyata ada di job antrean `support` pada worker yang memegang `TENANCY_SUPPORT_URL` (role `<prefix>_support_executor`, bukan provisioner), yang `SET ROLE` ke `<prefix>_t<hex>_support_ro` atau `_support_pii` di dalam transaksi `READ ONLY`. Tidak ada kredensial yang diterbitkan ke manusia. Hak role pada database adalah batas keamanan utama; penjaga pernyataan hanya lapis kedua.

**Tech Stack:** Rust (Laravel for Rust), PostgreSQL, Inertia + React + TypeScript, crate `sqlparser` untuk penjaga.

**Spec:** `docs/superpowers/specs/2026-12-31-support-database-access-design.md` (bagian 5.1, 5.3 alur baca, 5.4, 5.7, 7).

## Global Constraints

- Sesi baca berlaku **60 menit**; `statement_timeout` **15 detik**; `lock_timeout` **5 detik**; hasil paling banyak **1.000 baris**, dipotong dengan tanda `truncated`.
- Nama role: `<prefix>_t<hex>_support_ro`, `_support_pii`, `_support_rw` (dibuat di S1 tanpa hak apa pun untuk `_rw`); eksekutor: `<prefix>_support_executor`. Semua nama lewat `tenancy::identifier` (≤ 63 karakter, `[a-z0-9_]`).
- Role dukungan: `NOLOGIN`, bukan pemilik tabel, bukan superuser, tanpa `CREATEROLE` atau `CREATEDB`. Eksekutor: `LOGIN`, hanya `CONNECT` ke database tenant dan anggota role dukungan.
- Kolom yang belum diklasifikasikan **tidak diberi hak apa pun** (gagal tertutup). Tabel audit tidak pernah bisa dibaca atau diubah role dukungan di S1.
- Hasil baca **tidak disimpan di database platform**: hanya di cache dengan TTL 10 menit, hanya terbaca oleh operator sesi itu. Log menyimpan metadata (jumlah baris, kolom diminta, durasi), bukan nilai.
- Peran dukungan butuh 2FA aktif. Pemohon dan penyetuju orang berbeda (dipakai di S2).
- Teks UI berbahasa Indonesia. Tidak ada rahasia atau nama variabel kredensial di respons, log, atau pesan galat.
- Aturan `AGENTS.md` SSO-AUTH berlaku: handler ramping, resource CRUD, tes `#[laravel::test]`, tanpa folder baru yang tidak perlu.
- Mesin 8 GB: proses berat sebagai `caffeinate -i nice -n 10 <perintah>`, satu per satu, setelah `pgrep -x rustc` kosong.

## Review Focus

- Pernyataan ganda dengan titik koma di dalam literal string atau di balik komentar (`SELECT 1; DROP ...`, `SELECT ';'`): ditolak bila ada lebih dari satu pernyataan sungguhan, diterima bila titik koma hanya ada di literal.
- Kata terlarang disembunyikan dengan huruf besar-kecil, komentar `/* */`, atau identifier berkutip (`"audit_events"`, `SeLeCt`): penjaga dan hak role menahannya.
- Fungsi berbahaya di dalam `SELECT`: `pg_sleep`, `pg_read_file`, `lo_import`, `set_config`, `dblink`, `pg_terminate_backend`: ditolak.
- `SELECT *` pada tabel dengan kolom sensitif: kolom sensitif tidak muncul, atau galat hak yang jelas; bukan topeng palsu.
- Batas waktu sesi tepat di detik kedaluwarsa, dan sesi yang ditutup operator saat pernyataan masih berjalan.
- Satu operator mencoba membaca hasil atau sesi operator lain, atau sesi tenant lain.

---

### Task 1: Tabel log, model, dan peran dukungan pada pengguna

**Files:**
- Create: `database/migrations/2026_12_31_000000_create_support_access.rs`, `src/models/support_session.rs`, `src/models/support_statement.rs`, `src/models/support_event.rs`
- Modify: `src/models/mod.rs`, `src/models/user.rs`
- Test: `tests/support_tables.rs`

**Interfaces:**
- Produces: `enum SupportRole { Operator, Approver, Admin }` dan `User::support_role: Option<SupportRole>`, `User::is_support(&self) -> bool`; `SupportSession { id, tenant_id, operator_id, ticket: String, reason: String, mode: SupportMode (Ro|Pii), opened_at, expires_at, closed_at: Option, closed_by: Option<ClosedBy> }`; `SupportStatement { id, session_id, sql: String, status: StatementStatus (Queued|Running|Done|Error|Refused), refusal: Option<String>, row_count: Option<i32>, truncated: bool, columns: Option<Vec<String>>, duration_ms: Option<i32>, error: Option<String>, created_at, finished_at }`; `SupportEvent { id, session_id, kind (opened|closed|expired|unmasked), detail: Option<String>, created_at }`.

- [x] **Step 1: Tes gagal**: `support_statements_and_events_cannot_be_updated_or_deleted` (UPDATE dan DELETE lewat SQL mentah melempar galat trigger), `a_session_can_only_be_closed_once_and_never_deleted`, `a_user_has_no_support_role_by_default`.
- [x] **Step 2: Jalankan, harus gagal** (`cargo test support_tables`).
- [x] **Step 3: Migrasi dan model.** Trigger `BEFORE UPDATE OR DELETE` menolak pada `support_statements` dan `support_events`; pada `support_sessions` DELETE ditolak dan UPDATE hanya boleh mengisi `closed_at`/`closed_by` sekali. Kolom `users.support_role` string nullable.
- [x] **Step 4: Tes hijau.**

### Task 2: Pemberian peran dan gerbang akses

**Files:**
- Create: `src/console/support.rs`, `src/http/middleware/support_access.rs`
- Modify: `src/console/mod.rs`, `src/http/middleware/mod.rs`
- Test: `tests/support_access.rs`

**Interfaces:**
- Consumes: `SupportRole`, `User::is_support` (T1).
- Produces: perintah `support:grant {email} {role}` dan `support:revoke {email}`; middleware `ensure_support_role(min: SupportRole)` (butuh pengguna masuk, 2FA aktif, dan peran ≥ `min`; urutan `Operator < Approver < Admin`); aksi audit platform `support_role_granted`/`support_role_revoked` lewat `AuditEvent::record_admin`-setara.

- [x] **Step 1: Tes gagal**: `grant_sets_the_role_and_is_audited`, `a_support_user_without_two_factor_is_refused`, `a_superadmin_is_not_a_support_operator_by_that_alone`, `an_operator_cannot_reach_an_admin_route`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** perintah dan middleware mengikuti pola `ensure_admins_have_two_factor`.
- [x] **Step 4: Tes hijau.**

### Task 3: Registri klasifikasi kolom HRMS

**Files:**
- Create: `src/tenancy/support/mod.rs`, `src/tenancy/support/classification.rs`
- Modify: `src/tenancy/mod.rs` (`pub mod support;`)
- Test: `tests/support_classification.rs`

**Interfaces:**
- Produces: `pub struct TableSpec { pub table: &'static str, pub open: &'static [&'static str], pub sensitive: &'static [&'static str] }`; `pub fn registry(schema: &str) -> &'static [TableSpec]` (S1: hanya `"hrms"`, tabel lain di `"hrms"` tidak ada di daftar berarti tak terbaca); `pub const HIDDEN: &[&str]` (tabel yang sengaja tak pernah terbaca: `audit_events`, `audit_corrections`, `audit_legal_holds`, `idempotency_keys`, `migrations`, `outbox_events`, `inbox_events`, `webhook_deliveries`).

- [x] **Step 1: Tes gagal** `every_column_of_the_hrms_schema_is_open_sensitive_or_hidden`: menerapkan migrasi HRMS yang di-compile (`Migrations::bundled()`, kapabilitas `hrms`) ke database uji, membaca `information_schema.columns` skema `hrms`, dan gagal dengan daftar `tabel.kolom` yang tak terklasifikasi. Tambahan `sensitive_columns_include_salary_identity_bank_biometric_and_candidate_data` yang memeriksa kolom yang jelas sensitif (gaji, NIK, NPWP, rekening, wajah, kandidat) tidak masuk `open`.
- [x] **Step 2: Jalankan, harus gagal** (daftar kolom kosong).
- [x] **Step 3: Isi registri** dari hasil tes (cetak usulan baris saat gagal). Awal **[keputusan]**: identitas dan nama karyawan, status, tanggal catatan, kode, id, dan kunci asing → `open`; gaji, pajak, nomor identitas, rekening, alamat, telepon, email pribadi, tanggal lahir, alasan cuti, biometrik, kandidat → `sensitive`. Tinjauan manusia atas hasilnya wajib sebelum T4.
- [x] **Step 4: Tes hijau.**

### Task 4: Penyediaan role dukungan dan log di tenant

**Files:**
- Create: `src/tenancy/support/provision.rs`, `database/tenant/core/2026_12_31_000000_create_support_events.rs`
- Modify: `src/tenancy/provisioner.rs` (panggil `provision` pada `reconcile`), `src/console/tenants.rs` (`tenants:support-provision [slug]`), `src/tenancy/audit.rs` (pengecualian eksekutor), `src/config/tenancy.rs` (`support_url: Option<String>` dari `TENANCY_SUPPORT_URL`)
- Test: `tests/support_provision.rs`

**Interfaces:**
- Consumes: `registry`, `HIDDEN` (T3); `tenancy::identifier`, `role_name`, `admin` (ada).
- Produces: `pub async fn support::provision(tenant: &Tenant) -> laravel::Result<()>` (idempoten): membuat tiga role `NOLOGIN`, memberi `SELECT` per kolom `open` ke `_ro` dan `open`+`sensitive` ke `_pii`, `USAGE` skema yang perlu, tabel `core.support_events` (append-only, trigger) beserta fungsi `core.record_support_event(session text, kind text, detail text) returns void` `SECURITY DEFINER` milik `_owner` yang hanya bisa di-`EXECUTE` role dukungan; eksekutor `<prefix>_support_executor` dibuat sekali di tingkat server dan dijadikan anggota ketiga role itu.

- [x] **Step 1: Tes gagal** (database sungguhan): `support_ro_cannot_select_a_sensitive_column`, `support_ro_cannot_select_a_table_that_is_not_classified`, `support_pii_can_select_a_sensitive_column`, `no_support_role_can_insert_update_or_delete_anywhere_in_s1`, `support_roles_cannot_read_audit_tables`, `support_events_are_append_only_and_only_the_function_can_write_them`, `the_executor_is_not_superuser_cannot_create_roles_or_databases`, `provision_twice_changes_nothing`, `privilege_audit_passes_and_names_the_executor_as_the_only_exception`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** `provision` lewat `schema_owner`/`admin`; hak per kolom dari registri; `ALTER DEFAULT PRIVILEGES` **tidak** dipakai (gagal tertutup untuk tabel baru).
- [x] **Step 4: Tes hijau.**

### Task 4b: Satu login eksekutor per mode (perubahan dari temuan S1a)

**Files:**
- Modify: `src/tenancy/support/provision.rs`, `src/tenancy/audit.rs`, `src/config/tenancy.rs`, `src/testing.rs`, `src/tenancy/credentials.rs` bila perlu
- Test: `tests/support_provision.rs`

**Interfaces:**
- Produces: tiga login server-level `<prefix>_support_ro_login`, `_pii_login`, `_rw_login` (`LOGIN`, `NOSUPERUSER NOCREATEDB NOCREATEROLE NOINHERIT NOREPLICATION NOBYPASSRLS`), tiap login anggota **hanya** role dukungan tenant dengan mode yang sama; `Tenancy::support_url(mode: SupportMode) -> Option<&str>` dari `TENANCY_SUPPORT_RO_URL` dan `TENANCY_SUPPORT_PII_URL` (`_RW_` disiapkan namun kosong sampai S2); `tenants:audit-privileges` mengizinkan tepat ketiga login itu dan memeriksa keanggotaan masing-masing.

- [x] **Step 1: Tes gagal**: `the_ro_login_cannot_raise_its_role_to_pii_or_rw_with_set_config_or_set_role`, `the_pii_login_cannot_reach_ro_only_or_rw_privileges_by_set_role`, `each_login_is_a_member_of_exactly_one_support_role`, `no_login_is_superuser_or_can_create_roles_or_databases`, `the_privilege_audit_names_the_three_logins_and_nothing_else`, `provision_twice_changes_nothing`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** mengganti eksekutor tunggal; migrasi data tenant yang sudah diprovisi lewat `tenants:support-provision` (idempoten, mencabut keanggotaan lama).
- [x] **Step 4: Tes hijau** (dengan `--test-threads=1`, lihat catatan lingkungan di spec "Catatan pelaksanaan S1a").

### Task 5: Penjaga pernyataan

**Files:**
- Create: `src/tenancy/support/guard.rs`
- Modify: `Cargo.toml` (tambah `sqlparser`)
- Test: `tests/support_guard.rs`

**Interfaces:**
- Produces: `pub enum Refusal { Empty, MoreThanOne, NotARead, Forbidden(&'static str), TooLong }` (dengan `message(&self) -> &'static str`, kalimat Indonesia tetap tanpa mengutip SQL); `pub fn check(sql: &str) -> Result<(), Refusal>` (hanya `SELECT`, `WITH ... SELECT`, `EXPLAIN` tanpa `ANALYZE`; panjang ≤ 8.000 karakter).

- [x] **Step 1: Tes gagal** (tabel kasus; semua nama tes menyebut kasusnya): diterima: `select_with_a_semicolon_inside_a_string`, `select_from_a_cte`, `lowercase_and_uppercase_select`, `explain_without_analyze`; ditolak: `two_statements`, `a_trailing_second_statement_after_a_comment`, `insert_update_delete`, `ddl_create_alter_drop_truncate`, `grant_revoke`, `copy_and_do_and_call`, `set_role_reset_and_set_session_authorization`, `lock_and_select_for_update`, `explain_analyze`, `pg_sleep_pg_read_file_lo_import_set_config_dblink_pg_terminate_backend`, `forbidden_word_in_a_block_comment_does_not_hide_a_real_one`, `quoted_identifier_audit_events_is_left_to_the_database_privileges` (diterima oleh penjaga, ditolak oleh hak role; tes ini ada di T6), `empty_and_whitespace_only`, `over_8000_characters`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** dengan parser SQL sungguhan (`sqlparser`, dialek PostgreSQL), bukan regex; daftar fungsi terlarang di satu konstanta.
- [x] **Step 4: Tes hijau.**

### Task 6: Sesi dan eksekutor (worker)

**Files:**
- Create: `src/tenancy/support/session.rs`, `src/tenancy/support/executor.rs`, `src/jobs/run_support_statement.rs`
- Modify: `src/jobs/mod.rs`, `src/app.rs` (jadwal `support:expire-sessions` tiap menit)
- Test: `tests/support_executor.rs`

**Interfaces:**
- Consumes: `check` (T5), `provision`/role (T4), model (T1).
- Produces: `session::open(operator: &User, tenant: &Tenant, ticket: &str, reason: &str, mode: SupportMode) -> laravel::Result<SupportSession>` (menolak tiket atau alasan kosong, memerlukan `provision` sudah dijalankan, menulis `SupportEvent::opened` dan memanggil `core.record_support_event`); `session::close(session, by: ClosedBy)`; `session::expire_due()`; `executor::submit(session: &SupportSession, operator: &User, sql: &str) -> laravel::Result<SupportStatement>` (status `Queued`, atau `Refused` bila `check` menolak, dan pada kedua kasus tercatat); job `RunSupportStatement { statement_id }` antrean `support` yang menjalankan dalam transaksi `READ ONLY`: `SET LOCAL ROLE <ro|pii>`, `SET LOCAL statement_timeout='15s'`, `SET LOCAL lock_timeout='5s'`, mengambil ≤ 1.000 baris, menyimpan hasil di cache `support:result:<statement_id>` TTL 10 menit, mencatat metadata; `executor::result(statement_id, operator: &User) -> Option<ResultSet>` (hanya operator sesi).

- [x] **Step 1: Tes gagal** (database sungguhan): `a_read_runs_as_support_ro_and_returns_at_most_1000_rows_and_marks_truncated`, `a_sensitive_column_is_a_privilege_error_not_a_fake_mask_for_ro`, `a_quoted_audit_table_is_refused_by_the_database_privileges`, `a_refused_statement_is_logged_and_never_reaches_the_database`, `an_error_is_logged_with_its_message_and_no_values`, `an_expired_session_refuses_new_statements`, `a_statement_after_the_session_was_closed_is_refused`, `a_session_reaches_only_its_own_tenants_database`, `open_close_and_expiry_each_write_a_tenant_event`, `results_are_not_stored_in_the_platform_database`, `no_credential_or_connection_string_appears_in_results_logs_or_errors`, `a_long_query_is_cut_at_15_seconds_and_logged`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** eksekutor (koneksi dari `TENANCY_SUPPORT_URL` ke database tenant; tidak pernah memakai `admin()`); `unmasked` pada sesi `Pii` menulis `SupportEvent::unmasked` per pernyataan.
- [x] **Step 4: Tes hijau.**

### Task 7: Handler, rute, dan halaman

**Files:**
- Create: `src/http/handlers/superadmin/support_sessions.rs`, `src/http/handlers/superadmin/support_statements.rs`, `resources/js/pages/superadmin/Support.tsx`
- Modify: `src/http/handlers/superadmin/mod.rs`, `src/routes/web.rs`, `resources/js/pages/superadmin/Tenant.tsx` (tab "Dukungan")
- Test: `tests/support_console.rs`, `resources/js/pages/superadmin/Support.test.tsx` (bila pola tes frontend ada di proyek)

**Interfaces:**
- Consumes: `session`, `executor` (T6), `ensure_support_role` (T2).
- Produces: `POST /superadmin/tenants/{tenant}/support-sessions` (tiket, alasan, mode), `DELETE /superadmin/support-sessions/{session}`, `POST /superadmin/support-sessions/{session}/statements`, `GET /superadmin/support-statements/{statement}` (polling hasil). Mode `Pii` hanya bila alasan tambahan terisi (≥ 20 karakter).

- [x] **Step 1: Tes gagal**: `only_support_operators_can_open_a_session`, `ticket_and_reason_are_required_and_pii_needs_a_longer_reason`, `a_result_is_visible_only_to_the_operator_of_the_session`, `an_operator_cannot_use_another_operators_session`, `a_plain_tenant_owner_cannot_reach_the_console`, `the_page_shows_masked_columns_as_not_available`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** handler resource-style, halaman dengan formulir sesi, konsol baca, daftar sesi, dan polling; teks Indonesia.
- [x] **Step 4: Tes hijau**, lalu `npm run types:check` dan `npm run check`.

### Task 8: Dokumentasi operasional dan verifikasi

**Files:**
- Create: `docs/support-access.md`
- Modify: `docs/tenancy-operations.md` (tambah `tenants:support-provision`, antrean `support`, `TENANCY_SUPPORT_URL`, `support:grant`)

- [x] **Step 1:** Tulis runbook: menyiapkan role eksekutor di server, menyalakan worker `queue:work --queue=support`, memberi peran, membuka sesi, apa yang tercatat, dan batas yang diketahui (spec bagian 8).
- [x] **Step 2: Gerbang akhir** (satu per satu): `cargo fmt --check`, `cargo clippy --all-targets`, tes terarah `cargo test support`, tes konsol tenant yang ada (`cargo test console_tenants`), `npm run types:check`, `npm run check`, `npm run build` sekali.
- [x] **Step 3: Jalankan `tenants:support-provision` pada tenant dev** dan buktikan: tiga role ada, `core.support_events` ada, dan `tenants:audit-privileges` lulus.

## Cakupan terhadap spec (self-review)
5.1 peran → T1, T2; 5.3 role, penyamaran, penjaga, alur baca → T3 sampai T6; 5.4 log → T1, T4, T6; 5.7 worker → T4, T6; 7 tes keamanan → tersebar di T1 sampai T7 (alur tulis, persetujuan, ambang, pemberitahuan, jalur 1 sengaja untuk S2 dan S3). Tidak ada tugas untuk pemberitahuan pemilik dan peringatan karena S1 hanya baca.
