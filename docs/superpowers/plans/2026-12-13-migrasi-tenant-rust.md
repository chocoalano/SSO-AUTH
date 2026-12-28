# Migrasi Tenant dengan Migration Bawaan Framework

Keputusan 2026-12-13: skema database tenant ditulis dan dijalankan dengan migration bawaan Laravel for Rust, bukan file `.sql` dengan runner sendiri.

## Yang dibangun

- `SSO-AUTH/database/tenant/core/*.rs` (skema `core`) dan `HRMS/database/tenant/*.rs` (skema `hrms`): `Migration` + schema builder.
- `SSO-AUTH/src/tenancy/migrator.rs`: `TenantMigrations`, daftar migration per skema yang dikompilasi dengan `laravel::db::migrations!`, dijalankan oleh `Migrator` framework sebagai role pemilik (`SET ROLE`, `search_path`, `lock_timeout` 10 detik).
- Catatan migration: tabel `migrations` di tiap skema. Role runtime hanya boleh `SELECT`.
- `TENANCY_APP_MIGRATIONS` dan tabel `platform.schema_migrations` dihapus.

## Akibat yang diterima

- Tidak ada checksum: file yang diubah setelah dijalankan tidak terdeteksi dan tidak dijalankan ulang.
- Menambah migration HRMS berarti membangun ulang SSO-AUTH, lalu `tenants:migrate`.
- `laravel_database` (crate `laravel-rust-database`) menjadi dependency langsung karena `Migrator` tidak diekspor oleh `laravel`. Syarat versinya `"0.1"` supaya cargo memakai salinan yang sama dengan framework.

## Database yang pernah menjalankan file SQL lama

Database seperti itu tidak punya tabel `migrations`, sehingga migrator akan mencoba membuat ulang tabelnya dan gagal. Isi dulu `core.migrations` dan `hrms.migrations` dengan nama file `.rs` yang setara (skema hasil keduanya sama), atau buat ulang database-nya bila datanya boleh hilang.

| File SQL lama | File `.rs` |
|---|---|
| `core/0001_create_companies.sql` | `2026_12_08_000000_create_companies_tables` |
| `hrms/0001_create_hrms_tables.sql` | `2026_12_09_100000_create_employees_table`, `…100001_create_audit_events_table`, `…100002_create_permission_tables` |
| `hrms/0002_create_employee_access.sql` | `2026_12_09_100003_create_employee_access_table` |
| `hrms/0003_add_sub_to_employee_access.sql` | `2026_12_10_100000_add_sub_to_employee_access_table` |
| `hrms/0004_outbox_and_correlation.sql` | `2026_12_11_100000_create_outbox_events_table`, `…100001_add_correlation_id_to_audit_events_table` |
| `hrms/0005_audit_append_only.sql` | `2026_12_12_100000_make_audit_events_append_only` |
| `hrms/0006_employee_identities.sql` | `2026_12_13_100000_create_employee_identities_table` |

## Belum dikerjakan

Migration pusat HRMS (`HRMS/database/migrations`) masih membuat tabel HR lalu menghapusnya lagi. Merapikannya memerlukan `migrate:fresh` pada database pusat `hrms` lokal.
