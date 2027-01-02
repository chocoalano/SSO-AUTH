# Mengoperasikan database tenant

Setiap tenant punya database PostgreSQL sendiri, `<TENANCY_PREFIX>_tenant_<id>`. Database pusat hanya menyimpan akun, tenant, keanggotaan, aktivasi, audit, dan nama role tiap tenant, tanpa kata sandi. Rancangan database-per-tenant ada di `HRMS/docs/01_PRD/PRD_Enterprise_HRMS_Lengkap.md` bagian 4.3 dan, untuk akses dukungan, di `docs/superpowers/specs/2026-12-31-support-database-access-design.md`; model keamanan dan risikonya di [akses dukungan](support-access.md) dan [matriks keamanannya](support-access-security.md).

## Konfigurasi

| Variabel | Isi |
|---|---|
| `TENANCY_ADMIN_URL` | User PostgreSQL dengan `CREATEDB` dan `CREATEROLE`. Wajib di production; di luar itu memakai `DATABASE_URL`. |
| `TENANCY_PREFIX` | Awalan nama database dan role. Beda untuk tiap lingkungan yang berbagi satu server PostgreSQL. Jangan diubah setelah ada tenant. |
| `TENANCY_SHARED_PASSWORD` | Wajib. Kata sandi runtime yang sama untuk semua role tenant, 24 karakter atau lebih (huruf, angka, `-`, `_`). Aplikasi seperti HRMS memakai nilai yang sama. |
| `TENANCY_BACKUP_PATH` | Folder cadangan terenkripsi. |
| `TENANCY_SUPPORT_RO_URL`, `TENANCY_SUPPORT_PII_URL` | Alamat login dukungan per mode (`<prefix>_support_ro_login`, `_pii_login`), masing-masing dengan kata sandi 24 karakter atau lebih (huruf, angka, `-`, `_`). Dipegang worker `support` dan proses yang menjalankan `tenants:provision` atau `tenants:support-provision`; **bukan** proses web. Lihat [akses dukungan](support-access.md). |
| `TENANCY_SUPPORT_RW_URL` | Alamat login tulis dukungan (`<prefix>_support_rw_login`), kata sandi 24 karakter atau lebih. Dipegang worker `support` dan proses yang menjalankan `tenants:support-provision`; **bukan** proses web. Kosong: login tetap tidak bisa masuk dan usul perubahan gagal (`tanpa_login_tulis`). Hak tulisnya hanya atas `WRITABLE`; lihat [akses dukungan](support-access.md). |

`APP_KEY` yang hilang berarti berkas cadangan tidak bisa dibuka lagi. Simpan salinannya terpisah.

## Migrasi tenant

Migrasi skema tenant berformat bawaan Laravel for Rust dan ikut dikompilasi ke dalam platform: `database/tenant/core/` untuk skema `core`, `../HRMS/database/tenant/` untuk `hrms` (daftarnya di `src/tenancy/migrator.rs`). Setelah menambah berkas, bangun ulang platform lalu jalankan `tenants:migrate`: platform hanya menerapkan berkas yang ada di disk saat ia dibangun, jadi tanpa membangun ulang tidak ada yang diterapkan. Bila yang menambah berkas adalah HRMS (`../HRMS/database/tenant/`), pasang platform hasil bangun dari komit HRMS itu lebih dulu, jalankan `tenants:migrate`, baru pasang HRMS; HRMS yang lebih baru dari skema tenantnya menjawab `503 tenant_not_ready`. Yang sudah dijalankan dicatat di tabel `migrations` tiap skema; tidak ada checksum, jadi jangan mengubah berkas yang sudah dijalankan.

## Proses yang harus jalan

- Worker antrean untuk `provisioning`: `queue:work --queue=provisioning,default` (sudah termasuk di `npm run dev`).
- Worker antrean untuk `support`: `queue:work --queue=support`, satu-satunya proses (selain terminal operator) yang memegang `TENANCY_SUPPORT_*_URL`. Tanpanya pernyataan di konsol dukungan menunggu di antrean.
- Scheduler: penyiapan diperiksa ulang dan akses yang langganannya habis ditutup tiap jam, cadangan dibuat tiap hari.

Saat ada insiden (akun dibajak, secret atau kunci bocor, database rusak), ikuti [penanganan insiden](sso-incidents.md).

## Perintah

| Perintah | Fungsi |
|---|---|
| `tenants:provision [slug]` | Siapkan atau perbaiki database. Aman diulang. |
| `tenants:activate slug aplikasi` | Aktifkan aplikasi (beserta yang dibutuhkannya) untuk tenant. |
| `tenants:migrate [slug]` | Terapkan migrasi tenant yang tertunda. Kegagalan satu tenant tidak menghentikan yang lain. |
| `tenants:migration-status [slug]` | Migrasi yang sudah dan belum dijalankan tiap skema; dengan slug, semuanya disebut beserta batch. Gagal bila ada yang tertunda atau tidak terbaca. |
| `tenants:connections` | Anggaran koneksi: kebutuhan terburuk semua pool dibanding `max_connections`, dan yang terbuka sekarang per tenant. Opsi `--processes` (3), `--pool` (3, `TENANCY_POOL_MAX` aplikasi), `--pool-limit` (50, `TENANCY_POOL_LIMIT`). Database pusat tidak dihitung. Gagal bila kurang. |
| `tenants:adopt slug` | Tandai database tanpa penanda identitas sebagai milik tenant itu. Periksa isinya dulu. |
| `tenants:support-provision [slug]` | Siapkan akses dukungan: tiga role dukungan, tiga login server, hak baca per kolom sesuai klasifikasi, hak tulis per kolom sesuai `WRITABLE` untuk role `_support_rw`, dan `core.support_events`. Idempoten; mencabut sisa login tunggal rancangan lama. Jalankan setelah HRMS menambah kolom atau tabel. |
| `support:grant email peran` / `support:revoke email` | Beri (operator, approver, admin) atau cabut peran dukungan. Mencabut juga menutup semua sesi terbuka orang itu. |
| `support:expire-sessions` | Tutup sesi yang waktunya habis dan tandai usul perubahan yang kedaluwarsa. Dijadwalkan tiap menit. |
| `support:digest` | Kirim ringkasan sesi baca-saja sejak ringkasan terakhir ke pemilik tiap tenant. Dijadwalkan harian. |
| `tenants:audit-privileges` | Periksa di server bahwa tidak ada role yang menjangkau di luar tenant dan aplikasinya, dan bahwa trigger append-only tabel log akses dukungan (platform, `core.support_events`, tabel audit HRMS) ada dan aktif. Gagal dengan satu baris per temuan. |
| `tenants:rotate-shared-password` | Setelah `TENANCY_SHARED_PASSWORD` diganti: pasang ke semua role dan putuskan sesinya. |
| `tenants:suspend slug` | Tutup akses console, SSO, dan login database tenant. |
| `tenants:resume slug` | Buka kembali. |
| `tenants:backup [slug]` | Cadangkan sekarang. Tanpa slug, database pusat (akun, tenant, tagihan) ikut dicadangkan. Tujuh berkas terakhir disimpan. |
| `tenants:restore berkas` | Pulihkan ke database **baru**. Database lama tidak disentuh. |
| `users:delete email --yes` | Hapus akun (permintaan penghapusan data). Tidak bisa dibatalkan; cadangan lama masih memuatnya sampai tergantikan. |

Contoh: `cargo run -- tenants:provision maju-jaya`

## Setelah memperbarui kode

```sh
cargo run -- migrate
cargo run -- tenants:provision
```

Perintah kedua membuat database untuk tenant yang sudah ada dan memindahkan perusahaan serta cabangnya.

## Sebelum production

- Bila ada load balancer di depan aplikasi, isi `TRUSTED_PROXIES` dengan alamatnya. Tanpa itu semua pengunjung terbaca satu IP, sehingga batas percobaan masuk mengenai semua orang.

- Pisahkan user admin dari user runtime, dan jangan pakai superuser.
- Aktifkan autentikasi kata sandi di `pg_hba.conf`. Dengan `trust`, kata sandi role tidak diperiksa.
- Cadangan harian belum memenuhi target kehilangan data 15 menit. Itu perlu pengarsipan WAL.

## Panel superadmin

Operator platform bekerja dari `/superadmin`. Akun diangkat dan dicabut hanya dari terminal: `laravel admins:grant <email>`, `admins:revoke <email>`, `admins:list`. Superadmin wajib memakai verifikasi 2 langkah. Setiap perubahan meminta alasan (5–255 karakter) dan kode authenticator (sekali dalam 15 menit), dan dicatat di jejak audit. Peringatan "scheduler tidak berjalan" bergantung pada perintah `platform:heartbeat` yang dijadwalkan tiap menit.
