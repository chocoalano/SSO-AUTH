# Mengoperasikan database tenant

Setiap tenant punya database PostgreSQL sendiri, `<TENANCY_PREFIX>_tenant_<id>`. Database pusat hanya menyimpan akun, tenant, keanggotaan, aktivasi, audit, dan nama role tiap tenant, tanpa kata sandi. Rancangan, model keamanan, dan risikonya ada di `HRMS/docs/tenancy/`.

## Konfigurasi

| Variabel | Isi |
|---|---|
| `TENANCY_ADMIN_URL` | User PostgreSQL dengan `CREATEDB` dan `CREATEROLE`. Wajib di production; di luar itu memakai `DATABASE_URL`. |
| `TENANCY_PREFIX` | Awalan nama database dan role. Beda untuk tiap lingkungan yang berbagi satu server PostgreSQL. Jangan diubah setelah ada tenant. |
| `TENANCY_SHARED_PASSWORD` | Wajib. Kata sandi runtime yang sama untuk semua role tenant, 24 karakter atau lebih (huruf, angka, `-`, `_`). Aplikasi seperti HRMS memakai nilai yang sama. |
| `TENANCY_BACKUP_PATH` | Folder cadangan terenkripsi. |

`APP_KEY` yang hilang berarti berkas cadangan tidak bisa dibuka lagi. Simpan salinannya terpisah.

## Migrasi tenant

Migrasi skema tenant berformat bawaan Laravel for Rust dan ikut dikompilasi ke dalam platform: `database/tenant/core/` untuk skema `core`, `../HRMS/database/tenant/` untuk `hrms` (daftarnya di `src/tenancy/migrator.rs`). Setelah menambah berkas, bangun ulang platform lalu jalankan `tenants:migrate`. Yang sudah dijalankan dicatat di tabel `migrations` tiap skema; tidak ada checksum, jadi jangan mengubah berkas yang sudah dijalankan.

## Proses yang harus jalan

- Worker antrean untuk `provisioning`: `queue:work --queue=provisioning,default` (sudah termasuk di `npm run dev`).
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
| `tenants:audit-privileges` | Periksa di server bahwa tidak ada role yang menjangkau di luar tenant dan aplikasinya. |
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
