# Lisensi Panda Panel (Tahap 1: SSO-AUTH) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Superadmin menerbitkan dan mengelola license key Panda Panel, dan sebuah API menjawab dengan token bertanda tangan apakah sebuah key berlaku.

**Architecture:** Aturan lisensi ada di `actions/panda_licenses.rs`, kunci tanda tangannya di `actions/panda_signing.rs`. Handler hanya menerima masukan lalu memanggilnya. Kode RSA dan JWS yang sekarang di dalam `actions/oidc.rs` dipindah ke `support/jws.rs` supaya dipakai bersama.

**Tech Stack:** Laravel for Rust 0.1.5, Inertia + React + shadcn, PostgreSQL.

**Spec:** `docs/superpowers/specs/2026-12-30-panda-panel-license-design.md` (tahap 1).

## Global Constraints

- Tanpa dependensi baru. Migrasi hanya maju. Teks pengguna berbahasa Indonesia.
- Periode hanya 1, 3, 6, 12 bulan (`billing::PERIODS`). Bentuk key: `panda_` + 40 karakter acak.
- Key lengkap tidak pernah ada di log, jejak audit, props halaman biasa, atau sesi tanpa enkripsi.
- Izin `active`: `exp` 14 hari dan tidak melewati `ends_at`; `refresh_after` 24 jam. Penolakan: `exp` 24 jam; `refresh_after` 5 menit.
- Jalankan hanya tes yang terkait. Tidak ada commit kecuali diminta pemilik.

## Review Focus

1. Domain ditempel apa adanya dari peramban (`https://WWW.Toko.id:8443/admin`): tersimpan `toko.id` (Task 2).
2. Host mirip (`palsutoko.id`, `toko.id.jahat.com`): ditolak (Task 2).
3. Key dengan spasi atau baris baru saat disalin: tetap dikenali (Task 3).
4. Perpanjangan dua kali beruntun: bulannya terjumlah, tidak hilang (Task 2).
5. Kode authenticator yang sama dipakai dua kali untuk menampilkan key: yang kedua ditolak (Task 4).

## Berkas

| Berkas | Isi |
|---|---|
| `src/support/jws.rs` (baru), `src/actions/oidc.rs` | Kunci RSA dan JWS RS256 |
| `database/migrations/2026_12_30_000000_create_panda_license_tables.rs`, `src/models/panda_license.rs` | `panda_licenses`, `panda_signing_keys` |
| `src/actions/panda_signing.rs`, `src/console/panda.rs` | Kunci aktif dan cadangan |
| `src/actions/panda_licenses.rs` | Penerbitan, domain, status, pengecekan |
| `src/http/handlers/panda_license_checks.rs`, `src/routes/api.rs` | API |
| `src/http/handlers/superadmin/panda_license{s,_extensions,_keys,_key_reveals,_revocations}.rs`, `src/routes/web.rs` | Menu superadmin |
| `resources/js/pages/superadmin/PandaLicense{s,}.tsx`, `resources/js/components/superadmin/{panda-license.tsx,change.tsx,labels.ts,search.tsx}`, `resources/js/layouts/SuperadminLayout.tsx` | UI |
| `tests/panda_licenses.rs`, `tests/superadmin_panda_licenses.rs` | Tes |

---

### Task 1: Kunci tanda tangan aktif dan cadangan

**Interfaces — Produces:**
- `jws::generate_key() -> laravel::Result<String>` (PKCS#8 DER Base64), `jws::sign(private_key: &str, kid: &str, kind: &str, claims: &Value) -> laravel::Result<String>`, `jws::public_parts(private_key: &str) -> laravel::Result<RsaPublicKeyComponents<Vec<u8>>>`, `jws::public_pem(private_key: &str) -> laravel::Result<String>`.
- Model `PandaSigningKey { kid, private_key: Encrypted<String>, role: Option<KeyRole> }`, `KeyRole::{Active, Standby}`. Kolom `role` unik, sehingga tidak mungkin ada dua kunci aktif.
- `panda_signing::keys() -> laravel::Result<Vec<PandaSigningKey>>` (membuat pasangan pertama bila belum ada, aktif lebih dulu), `panda_signing::sign(claims: &Value) -> laravel::Result<String>` (`typ` = `panda-license+jwt`), `panda_signing::rotate() -> laravel::Result<PandaSigningKey>`.
- Konsol `panda:public-keys` dan `panda:rotate-key`.

- [x] Tes: `the_first_keys_are_an_active_one_and_a_standby`, `rotating_promotes_the_standby_the_package_already_trusts` (kid aktif baru = kid cadangan lama; cadangan baru berbeda; kunci lama tetap tersimpan dengan `role` kosong), `the_public_keys_are_printed_for_the_package` (keluaran memuat `BEGIN PUBLIC KEY` dan kedua kid, tanpa `PRIVATE`).
- [x] Implementasi, lalu `cargo test --test panda_licenses` dan `cargo test --test oidc` lulus.

### Task 2: Lisensi dan domain

**Interfaces — Produces:**
- Model `PandaLicense` dengan `standing() -> Standing::{Active, Expired, Revoked}` dan `covers(host: &str) -> bool`.
- `panda_licenses::domain_of(input: &str) -> Option<String>`; `Holder { name, email, domain: Option<String> }`.
- `issue(holder, months) -> Result<(PandaLicense, String)>`, `change(license, holder)`, `extend(license, months)`, `replace_key(license) -> Result<String>`, `revoke(license)`, `restore(license)`.

- [x] Tes `a_domain_is_kept_as_its_bare_name`: `https://WWW.Toko.id:8443/admin` → `toko.id`; `Admin.Toko.id.` → `admin.toko.id`; kosong untuk `127.0.0.1`, `localhost`, `toko.test`, `*.toko.id`, `a@toko.id`, `toko`.
- [x] Tes `a_license_covers_its_domain_and_what_is_under_it`: `toko.id`, `www.toko.id`, `a.b.toko.id` ya; `palsutoko.id`, `toko.id.jahat.com` tidak; lisensi `admin.toko.id` tidak mencakup `toko.id`.
- [x] Tes `extending_adds_to_what_is_left_or_starts_today`: 1 bulan + 3 + 1 berurutan dari `ends_at`; setelah habis, dari sekarang.
- [x] Tes `the_key_is_stored_encrypted`: kolom `key` di database tidak memuat key.
- [x] Implementasi; tes lulus.

### Task 3: API pengecekan

**Interfaces — Consumes:** Task 1 dan 2. **Produces:** `panda_licenses::check(key: &str, host: &str, version: Option<&str>) -> laravel::Result<String>`; `POST /api/panda-panel/license-checks` → `{ "token" }`, `cache-control: no-store`.

Urutan status: `unknown`, `revoked`, `expired`, `domain_missing`, `domain_mismatch`, `active`. Host yang tidak tercakup dicatat di `mismatched_*`, selain itu di `last_checked_*`, apa pun statusnya.

- [x] Tes: `an_active_key_is_answered_with_a_signed_permit` (tanda tangan sah menurut kunci publik aktif; semua klaim), `a_permit_never_outlives_the_subscription` (sisa 3 hari), `each_refusal_is_signed_too` (lima status, `exp` 24 jam, `refresh_after` 5 menit), `a_wrong_domain_does_not_learn_the_right_one`, `a_mistyped_key_is_unknown_and_a_missing_one_is_not_judged` (422 tanpa `token`), `where_a_key_is_used_is_remembered`, `a_key_pasted_with_spaces_still_counts`.
- [x] Implementasi; batas laju 120/menit per IP di rute, 30/menit per key di handler. Tes lulus.

### Task 4: Menu superadmin (server)

Rute di bawah `/superadmin/panda-licenses`: `GET /`, `POST /`, `GET|PUT /{panda_license}`, `POST …/extension`, `POST …/key`, `POST|DELETE …/revocation`, semuanya di grup `platform`. `POST …/key-reveal` di grup sendiri tanpa `confirm_superadmin_changes`; handlernya memanggil `two_factor::check` setiap kali. Key dititipkan ke sesi (`panda_license_key`) dengan `crypt::encrypt_string`.

Audit: `admin_panda_license_{issued,changed,extended,key_replaced,key_revealed,revoked,restored}`, target `{pemegang} · #{id}`.

- [x] Tes: penerbitan menampilkan key sekali dan terenkripsi di sesi; validasi (`holder_name`, `holder_email`, `domain`, `months`, `reason`); daftar dengan filter dan hitungan; ubah, perpanjang, ganti key, cabut, pulihkan beserta auditnya; `props` halaman tidak memuat key; `showing_a_key_always_asks_for_a_new_code`; bukan superadmin mendapat 404 di semua rute.
- [x] Implementasi; tes lulus, termasuk `superadmin_access`.

### Task 5: Menu superadmin (UI)

- [x] `ChangeDialog` mendapat `everyTime?: boolean`: isian kode selalu tampil walaupun `admin.confirmed`.
- [x] Halaman `PandaLicenses` dan `PandaLicense` sesuai sketsa spec, menu **Panda Panel Key** di grup Integrasi dan ⌘K, label audit.
- [x] `npm run types:check`, `npm run check`, `npm run build` bersih; halaman dilihat di peramban, terang dan gelap, lebar dan sempit. (`npm run check` bersih untuk berkas perubahan ini; 34 berkas lain di repo sudah lebih dulu tidak sesuai format dan tidak disentuh.)

### Task 6: Pemeriksaan akhir

- [x] `cargo fmt --check`, `cargo clippy --all-targets`, tes terkait, tidak ada database tes tersisa, lalu satu peninjau membaca seluruh perubahan.

### Task 7: Varian lisensi (diminta 2026-12-30, setelah Task 6)

Spec bagian "Varian dan harga". Kolom `edition` masuk ke migrasi yang sama karena migrasi itu belum pernah dijalankan.

- [x] `Edition::{Single, Saas}` di model; `Details { edition, name, email, domain }` menggantikan `Holder`; klaim `edition` hanya di izin `active`.
- [x] Tes: `a_license_moves_to_the_other_edition_with_the_same_key`; varian kosong atau tidak dikenal ditolak; varian ikut tersimpan, tampil, dan bisa diubah.
- [x] Pilihan varian di form (wajib dipilih, tanpa bawaan), kolom Varian di daftar, dan varian di rincian.
