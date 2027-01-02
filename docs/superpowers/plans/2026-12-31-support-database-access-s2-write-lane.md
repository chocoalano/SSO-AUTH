# Akses database dukungan, fase S2 (jalur tulis): rencana kerja

> **Untuk pelaksana:** kerjakan T1 → T9 berurutan, satu tugas per agen, TDD sungguhan (tes dulu, JALANKAN, lihat gagal, simpan keluaran merah, baru kode). Centang langkah segera setelah terbukti. Baca `AGENTS.md` SSO-AUTH, spec, dan "Catatan pelaksanaan S1a/S1b" di akhir spec.

**Tujuan:** operator dukungan dapat mengusulkan perubahan data pada database tenant lewat konsol; orang kedua menyetujui setelah melihat pratinjau; platform menjalankannya dengan pemeriksaan yang memastikan hasilnya sama dengan pratinjau; semuanya tercatat tak bisa diubah di platform dan di tenant.

**Arsitektur:** usul → uji coba → persetujuan → eksekusi, semuanya lewat antrean `support` pada login `esas_support_rw_login` (anggota hanya `_support_rw`). Uji coba dan eksekusi dijalankan dalam transaksi singkat (tidak ada transaksi yang ditahan terbuka lintas permintaan). Persetujuan terikat pada **hash pratinjau**; bila hasil eksekusi berbeda, transaksi di-rollback.

**Tech Stack:** Rust (Laravel for Rust), PostgreSQL, `sqlparser 0.64` (sudah ada), Inertia + React + TypeScript.

**Spec:** `docs/superpowers/specs/2026-12-31-support-database-access-design.md` (5.1, 5.3 alur tulis, 5.4, 5.5, 7, 8). **Bergantung pada S1** (selesai): `guard::accept`, `session::*`, `executor`, `provision`, `classification::registry`, model `SupportSession`/`SupportStatement`/`SupportEvent`, peran `SupportRole`.

## Global Constraints

- Pemohon dan penyetuju **orang berbeda**; penyetuju berperan `Approver` atau `Admin`; perubahan > **1.000 baris** hanya bisa disetujui `Admin`; perubahan > **100 baris** memunculkan peringatan ke `support_admin`. **[keputusan saya]** Batas keras **10.000 baris**: lebih dari itu ditolak walau disetujui admin.
- Usul berlaku **4 jam** sejak dibuat; setelah itu `Expired` dan tidak bisa disetujui. Sesi dukungan induk harus masih terbuka saat usul dibuat dan saat disetujui.
- `statement_timeout` 15 detik, `lock_timeout` 5 detik, `idle_in_transaction_session_timeout` 10 detik pada eksekusi tulis.
- **Pratinjau (cuplikan sebelum dan sesudah) hanya di cache, TTL 4 jam**, terbaca oleh pemohon dan calon penyetuju; basis data platform hanya menyimpan jumlah baris, tabel, jenis, dan `preview_hash`. Kolom sensitif dalam cuplikan diganti hash.
- Role `_support_rw` tidak pernah punya hak atas tabel audit, outbox, inbox, `migrations`, `tenant_identity`, skema `tenancy`, atau kolom sensitif; hak tulis per **kolom** hanya untuk tabel dan kolom di daftar `WRITABLE` (gagal tertutup).
- Hanya satu pernyataan per usul; hanya `INSERT ... VALUES`, `UPDATE ... WHERE`, `DELETE ... WHERE` pada **satu tabel**, tanpa `JOIN`, subquery, CTE, atau fungsi di luar daftar putih; kunci baris adalah kolom `id`.
- Tanpa kredensial di respons, log, atau galat. Teks UI berbahasa Indonesia. Gerbang proses seperti S1: tes serial `--test-threads=1`, `timeout`, `caffeinate -i nice -n 10`, satu proses berat sekali jalan.

## Review Focus

- `UPDATE`/`DELETE` tanpa `WHERE`, atau `WHERE` yang selalu benar (`1=1`): ditolak penjaga; bila lolos, batas baris menolak.
- Baris yang cocok berubah antara uji coba dan eksekusi (pihak lain mengubah data): hash berbeda, transaksi dibatalkan, usul `Failed` dengan alasan jelas.
- Persetujuan ganda (klik dua kali, dua penyetuju serentak): tepat satu eksekusi (perbandingan-dan-tukar pada status).
- Penyetuju sama dengan pemohon; penyetuju yang perannya dicabut sesudah mengklik; sesi induk ditutup atau kedaluwarsa sebelum eksekusi.
- `UPDATE` yang menyentuh kolom sensitif atau kolom di luar `WRITABLE`; `RETURNING` yang membocorkan kolom sensitif ke pratinjau.
- Usul tenant A yang dieksekusi terhadap database tenant B (id sesi dan tenant tidak boleh disilangkan).
- Trigger tabel yang menolak perubahan (mis. audit): eksekusi gagal dengan galat jelas, tanpa efek sebagian.

---

### Task 1: Tabel, model, dan mesin status usul

**Files:** Create `database/migrations/2026_12_31_100000_create_support_changes.rs`, `src/models/support_change_request.rs`; Modify `src/models/mod.rs`; Test `tests/support_changes_tables.rs`

**Interfaces:**
- Produces: `enum ChangeKind { Insert, Update, Delete }`; `enum ChangeStatus { Proposed, Previewing, Previewed, Approved, Rejected, Executing, Executed, Failed, Expired, Cancelled }`; `SupportChangeRequest { id, session_id, proposer_id, approver_id: Option<u64>, sql: String, kind: ChangeKind, table_name: String, rows_planned: Option<i32>, preview_hash: Option<String>, needs_admin: bool, status, failure: Option<String>, expires_at, decided_at: Option, executed_at: Option, created_at }`; `SupportChangeRequest::advance(&mut self, from: ChangeStatus, to: ChangeStatus) -> laravel::Result<bool>` (perbandingan-dan-tukar atomik; mengembalikan `false` bila status bukan `from`).

- [x] **Step 1: Tes gagal**: `a_request_cannot_be_deleted_and_its_sql_never_changes`, `advance_moves_only_along_allowed_edges`, `two_concurrent_advances_from_previewed_to_approved_only_one_wins`, `an_approver_cannot_be_the_proposer_by_a_database_check`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** migrasi dengan trigger (DELETE ditolak; UPDATE hanya mengubah `status`, `approver_id`, `rows_planned`, `preview_hash`, `needs_admin`, `failure`, `decided_at`, `executed_at`, sepanjang tepi status yang diizinkan; `CHECK (approver_id IS DISTINCT FROM proposer_id)`).
- [x] **Step 4: Hijau.**

### Task 2: Hak tulis per kolom untuk `_support_rw`

**Files:** Modify `src/tenancy/support/classification.rs`, `src/tenancy/support/provision.rs`; Test `tests/support_provision.rs`

**Interfaces:**
- Produces: `pub const WRITABLE: &[WritableSpec]` dengan `WritableSpec { table: &'static str, insert: bool, delete: bool, update_columns: &'static [&'static str] }`; `provision` memberi `_support_rw` `SELECT` (kolom terbuka) serta `INSERT`/`DELETE`/`UPDATE(kolom)` sesuai `WRITABLE`. **[keputusan saya, untuk ditinjau pemilik]** Awal sempit: tabel akses dan izin (`employee_access`, `model_has_roles`, `model_has_permissions`, `roles`), `employees` (hanya kolom terbuka non-identitas), dan struktur organisasi (`departments`, `positions`, `reporting_lines`). Tidak ada gaji, absensi, cuti, rekrutmen, atau kinerja.

- [x] **Step 1: Tes gagal** (database sungguhan): `rw_can_update_an_allowed_column`, `rw_cannot_update_a_sensitive_column`, `rw_cannot_update_a_column_outside_writable`, `rw_cannot_write_audit_outbox_inbox_migrations_or_tenant_identity`, `rw_cannot_truncate_or_alter_or_disable_triggers`, `an_audit_row_stays_append_only_even_for_rw`, `the_rw_login_cannot_raise_its_role_to_pii`, `every_writable_table_and_column_exists_and_is_open_in_the_registry`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** hak per kolom, tanpa `ALTER DEFAULT PRIVILEGES`; `tenants:support-provision` idempoten mencabut hak lama yang tidak lagi di `WRITABLE`.
- [x] **Step 4: Hijau.**

### Task 3: Penjaga tulis dan rencana perubahan

**Files:** Modify `src/tenancy/support/guard.rs`; Test `tests/support_guard.rs`

**Interfaces:**
- Produces: `pub struct WritePlan { pub kind: ChangeKind, pub table: String, pub run_sql: String, pub before_sql: Option<String> }`; `pub fn accept_write(sql: &str) -> Result<WritePlan, Refusal>` (`run_sql` memakai `RETURNING id` dan kolom terbuka; `before_sql` adalah `SELECT` dengan tabel dan `WHERE` yang sama); `Refusal` bertambah `NotAWrite`, `NoWhere`, `MoreThanOneTable`, `ColumnNotWritable`, `TableNotWritable` (kalimat tetap Indonesia tanpa mengutip SQL).

- [x] **Step 1: Tes gagal** (tabel kasus): diterima `update_with_where_on_an_allowed_column`, `delete_with_where_on_a_writable_table`, `insert_values_with_explicit_columns`; ditolak `update_without_where`, `where_one_equals_one_is_left_to_the_row_cap_not_the_guard` (diterima guard, ditolak batas baris), `update_with_subquery_join_or_cte`, `set_to_a_function_not_on_the_list`, `update_of_a_sensitive_or_unlisted_column`, `write_to_audit_or_outbox_table`, `two_statements`, `select_is_not_a_write`, `quoted_and_mixed_case_identifiers`.
- [x] **Step 2: Jalankan, harus gagal.**
- [x] **Step 3: Implementasi** dengan `sqlparser`, meneruskan hasil tulis ulang pohon yang sudah dinilai seperti `accept`.
- [x] **Step 4: Hijau.**

### Task 4: Usul dan uji coba

**Files:** Create `src/tenancy/support/changes.rs`, `src/jobs/dry_run_change.rs`; Modify `src/jobs/mod.rs`, `src/tenancy/mod.rs` (`support_connection` mendukung mode `Rw`); Test `tests/support_changes.rs`

**Interfaces:**
- Produces: `changes::propose(session: &SupportSession, operator: &User, sql: &str) -> laravel::Result<SupportChangeRequest>` (periksa `support_role`, sesi terbuka dan milik operator, `accept_write`; status `Proposed` lalu antre `DryRunChange`); job `DryRunChange { request_id }` (antrean `support`; login `rw`; transaksi `BEGIN` → `before_sql` → `run_sql` dengan `RETURNING` → hitung baris dan `preview_hash` = SHA-256 kanonik dari (tabel, jenis, daftar id terurut, cuplikan sesudah) → **ROLLBACK**; simpan cuplikan di cache `support:preview:<id>` TTL 4 jam; status `Previewed`, `needs_admin` bila > 1.000 baris; tolak bila > 10.000); `changes::preview(request_id: u64, user: &User) -> Option<Preview>` (hanya pemohon dan penyetuju berperan).

- [x] **Step 1: Tes gagal**: `a_proposal_is_dry_run_and_rolled_back_so_nothing_changes`, `the_preview_hash_is_stable_for_the_same_rows_and_differs_when_a_row_differs`, `a_dry_run_that_matches_more_than_10000_rows_is_refused`, `more_than_1000_rows_needs_an_admin`, `sensitive_columns_in_the_preview_are_hashed`, `the_preview_is_not_stored_in_the_platform_database`, `a_proposal_on_a_closed_or_expired_session_is_refused`, `an_operator_cannot_propose_on_another_operators_session`, `a_statement_that_hits_a_trigger_fails_cleanly_with_no_partial_effect`, `the_proposal_and_the_dry_run_are_both_logged`.
- [x] **Step 2 sampai 4:** merah, implementasi, hijau.

### Task 5: Persetujuan dan penolakan

**Files:** Modify `src/tenancy/support/changes.rs`; Test `tests/support_changes.rs`

**Interfaces:**
- Produces: `changes::approve(request_id: u64, approver: &User, seen_hash: &str) -> laravel::Result<Result<SupportChangeRequest, ChangeRefusal>>`; `changes::reject(request_id: u64, approver: &User, reason: &str)`; `changes::cancel(request_id: u64, proposer: &User)`; `enum ChangeRefusal { NotAnApprover, SameAsProposer, NeedsAdmin, Expired, SessionNotOpen, HashChanged, NotPreviewed, AlreadyDecided }`. Persetujuan memakai `advance(Previewed → Approved)` (satu pemenang) dan mengantre `ExecuteChange`.

- [x] **Step 1: Tes gagal**: `the_proposer_cannot_approve_their_own_change`, `an_operator_who_is_not_an_approver_cannot_approve`, `more_than_1000_rows_cannot_be_approved_by_a_plain_approver`, `approval_binds_to_the_hash_the_approver_saw`, `an_approval_after_expiry_or_session_close_is_refused`, `a_role_revoked_after_the_click_stops_the_execution`, `double_approval_runs_exactly_one_execution`, `a_rejection_needs_a_reason_and_is_final`.
- [x] **Step 2 sampai 4:** merah, implementasi, hijau.

### Task 6: Eksekusi dengan pemeriksaan hash

**Files:** Create `src/jobs/execute_change.rs`; Modify `src/tenancy/support/changes.rs`; Test `tests/support_changes.rs`

**Interfaces:**
- Produces: job `ExecuteChange { request_id }`: `advance(Approved → Executing)`; transaksi `BEGIN` → `before_sql` → `run_sql` → hitung `preview_hash` yang sama → **bila hash dan jumlah baris sama, COMMIT; bila beda, ROLLBACK** dan status `Failed` dengan `failure = "hasil_berbeda"`; periksa ulang peran penyetuju, sesi, dan kedaluwarsa tepat sebelum commit; tulis `core.support_events` (jenis `change_committed` atau `change_failed`, detail: hash pernyataan, tabel, jumlah baris) lewat `session::record_in_tenant`; catat di `support_statements` (jenis tulis).

- [x] **Step 1: Tes gagal**: `a_matching_hash_commits_and_the_rows_are_changed`, `a_row_changed_by_someone_else_after_the_preview_aborts_with_no_effect`, `a_timeout_or_lock_wait_rolls_back_and_marks_failed`, `the_tenant_gets_a_committed_event_and_a_failed_event_on_failure`, `execution_uses_the_rw_login_only`, `a_second_execute_job_for_the_same_request_does_nothing`, `no_credential_or_connection_string_appears_anywhere`.
- [x] **Step 2 sampai 4:** merah, implementasi, hijau.

### Task 7: Peringatan dan pemberitahuan pemilik tenant

**Files:** Create `src/tenancy/support/alerts.rs`, `src/mail/support_change_notice.rs`; Modify `src/jobs/execute_change.rs`; Test `tests/support_alerts.rs`

**Interfaces:**
- Produces: `alerts::after_commit(request: &SupportChangeRequest)` dan `alerts::after_session_event(...)` menulis `AuditEvent::record_system` dan memberi tahu `support_admin` untuk: perubahan > 100 baris; akses di luar jam dukungan **[keputusan saya]** 07:00 sampai 19:00 WIB Senin sampai Jumat (platform tidak tahu jam kerja tenant; dapat diatur kemudian); lebih dari 3 sesi satu operator pada satu tenant dalam 24 jam; penolakan penjaga berulang (5 dalam 10 menit). Surel ke pemilik tenant saat commit tulis dan saat kolom sensitif dibuka (`SupportEventKind::Unmasked`); ringkasan harian untuk sesi baca-saja; surel hanya memuat tenant, waktu, jumlah baris, tabel, nomor tiket, dan nama operator, **tanpa** nilai data.

- [x] **Step 1: Tes gagal**: `a_commit_of_more_than_100_rows_alerts_support_admins`, `an_off_hours_session_alerts`, `repeated_refusals_alert_once_per_window`, `the_tenant_owner_is_mailed_on_a_write_commit_and_on_unmasking`, `the_mail_carries_no_data_values`, `mail_failure_does_not_undo_a_commit_but_is_logged`.
- [x] **Step 2 sampai 4:** merah, implementasi (`mail::fake`), hijau.

### Task 8: Handler, rute, dan halaman

**Files:** Create `src/http/handlers/superadmin/support_changes.rs`, `src/http/handlers/superadmin/support_change_decisions.rs`, `resources/js/pages/superadmin/SupportChanges.tsx`; Modify `src/routes/web.rs`, `resources/js/pages/superadmin/Support.tsx`; Test `tests/support_changes_console.rs`

**Interfaces:**
- Produces: `POST /superadmin/support-sessions/{session}/changes` (usul), `GET /superadmin/support-changes/{change}` (status dan pratinjau), `POST /superadmin/support-changes/{change}/decision` (`approve` dengan `seen_hash`, atau `reject` dengan alasan), `DELETE /superadmin/support-changes/{change}` (batalkan), `GET /superadmin/support-changes` (antrean penyetuju). Rute di luar grup superadmin, dengan `ensure_support_role` seperti S1 (404 bagi non-dukungan).

- [x] **Step 1: Tes gagal**: `only_support_operators_can_propose`, `only_approvers_see_the_queue_and_never_their_own_proposals`, `the_decision_must_carry_the_hash_that_was_shown`, `a_stale_hash_is_refused_with_a_clear_message`, `an_operator_cannot_read_another_tenants_preview`, `the_page_shows_row_count_table_and_hashed_sensitive_values`.
- [x] **Step 2 sampai 4:** merah, implementasi, hijau; `npm run types:check`, `npm run check` (berkas baru bersih; 35 berkas lama di luar pekerjaan ini boleh tetap gagal dan dicatat).

### Task 9: Dokumentasi dan gerbang akhir

**Files:** Modify `docs/support-access.md`, `docs/tenancy-operations.md`, `.env.example`; spec "Catatan pelaksanaan S2"

- [x] **Step 1:** Runbook jalur tulis: menyalakan login `rw` (`TENANCY_SUPPORT_RW_URL`), alur usul sampai commit, apa yang tercatat, daftar `WRITABLE` untuk ditinjau pemilik, batas yang diketahui.
- [x] **Step 2: Gerbang akhir** serial: `cargo fmt --check`, `cargo clippy --all-targets`, semua tes support (`support_tables`, `access`, `classification`, `guard`, `console`, `executor`, `provision`, `changes`, `changes_console`, `alerts`), regresi `console_tenants` dan `tenancy`, `npm run types:check`, `npm run build`.
- [x] **Step 3:** **Jangan** menjalankan `tenants:support-provision` pada server jauh; itu hanya setelah pemilik menegaskan server itu server pengembangan (lihat spec). Bukti hak `rw` cukup dari tes database dan sonde psql lokal.

## Cakupan terhadap spec (self-review)
5.3 alur tulis → T3 sampai T6; role `rw` dan hak per kolom → T2; ambang dan persetujuan admin → T4, T5; 5.4 log → T4, T6; 5.5 peringatan dan pemberitahuan → T7; 5.6 UI → T8; 7 tes keamanan → T1 sampai T8. Operasi bernama (jalur 1) tetap S3; "ekspor sensitif lewat konsol" tidak termasuk.
