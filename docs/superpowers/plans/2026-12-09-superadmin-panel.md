# Panel Superadmin: Rancangan dan Rencana Pengerjaan

**Disetujui:** 9 Desember 2026, bagian A dari rancangan di percakapan. Paket `esas-sso` (bagian B) menyusul.

**Goal:** operator platform mengelola ESAS dan semua aplikasi yang memakai SSO-nya dari `/superadmin`, tanpa terminal untuk pekerjaan sehari-hari.

## Aturan yang berlaku di semua tugas

- Superadmin diangkat dan dicabut **hanya** lewat terminal (`admins:grant`, `admins:revoke`, `admins:list`).
- Pengguna lain yang sudah masuk mendapat `404`. Superadmin tanpa verifikasi dua langkah diarahkan ke `/account`.
- Setiap perubahan butuh `reason` (5–255 karakter) dan dicatat di `audit_events`.
- Perubahan butuh bukti baru dalam 15 menit: masuk dengan kode authenticator, atau mengetik kode di dialog tindakan. (Rancangan awal menyebut "kata sandi atau passkey"; kode authenticator dipakai karena semua superadmin wajib memilikinya dan akun sosial tidak punya kata sandi.)
- Tindakan merusak pada akun superadmin (termasuk diri sendiri) ditolak dari web.
- Tidak ada: menyamar sebagai pengguna, membaca data bisnis tenant, pemulihan database, mengubah `.env`.
- UI: hanya komponen shadcn, tanpa kontrol native, bahasa Indonesia, terang dan gelap.

## Data baru

| Migrasi | Isi |
|---|---|
| `…000007_create_business_apps_table` | `business_apps` (code, area, summary, category, requires, position, retired_at), diisi 9 aplikasi yang sekarang ada |
| `…000008_add_platform_administration` | `users.superadmin_at`, `audit_events.reason`, `oauth_clients.disabled_at`, tabel `notification_deliveries` |

## Tugas (tiap tugas: test dulu, lihat gagal, lalu kode)

- [x] 1. **Katalog di database.** `models/business_app.rs`, `support/catalog.rs` (`Catalog::load/find/plan_for`), perbarui tagihan, tenant, penyiapan, halaman depan, perintah konsol. Test: `tests/catalog.rs`; seluruh test lama tetap lulus.
- [x] 2. **Akses superadmin.** Migrasi 000008, `console/admins.rs`, middleware `superadmin`, grup rute. Test: `tests/superadmin_access.rs`.
- [x] 3. **Pengguna dan tenant.** Daftar, rincian, tangguhkan, pulihkan, amankan, reset 2FA, hapus; tenant tangguhkan, aktifkan, ulangi penyiapan. Test: `tests/superadmin_people.rs`.
- [x] 4. **Aplikasi dan klien SSO.** Tambah, ubah, pensiunkan aplikasi, harga; daftarkan, ubah, ganti secret, cabut token, nonaktifkan klien, pemberitahuan uji, riwayat pengiriman. Test: `tests/superadmin_applications.rs`.
- [x] 5. **Ringkasan, tagihan, keamanan, audit, pencarian.** Angka dan grafik, peringatan (antrean gagal, scheduler mati, pengiriman gagal), kunci tanda tangan. Test: `tests/superadmin_overview.rs`.
- [x] 6. **Antarmuka.** Komponen shadcn tambahan, kerangka bersama dengan console, 11 halaman, dialog tindakan dengan alasan dan kode, pencarian ⌘K.
- [x] 7. **Verifikasi** (selesai: 254 tes lulus, clippy 0 peringatan, fmt, types:check, check, build dan build:ssr lulus, uji browser terang/gelap/ponsel pada database sementara, `migrate` sudah dijalankan pada `lararust`). `cargo test`, `cargo clippy --all-targets`, `cargo fmt`, `npm run types:check`, `npm run check`, `npm run build:ssr`, uji browser (terang, gelap, ponsel) pada database sementara, lalu `migrate` pada `lararust`.

## Review Focus

1. Pengguna biasa atau pemilik tenant membuka alamat `/superadmin/...` atau mengirim `POST` langsung → `404`.
2. Sesi superadmin yang lama (lebih dari 15 menit) mencoba bertindak tanpa kode → ditolak, tidak ada yang berubah.
3. Klien yang dinonaktifkan masih memegang token, kode, atau secret → semuanya ditolak.
4. Aplikasi baru dengan kode yang bentrok dengan skema database (`core`, `platform`, `public`, `owner`) atau prasyarat melingkar → ditolak.
5. Aplikasi dipensiunkan saat tenant masih memakainya → tenant itu tetap bisa memakainya; tenant lain tidak bisa mengaktifkan.
