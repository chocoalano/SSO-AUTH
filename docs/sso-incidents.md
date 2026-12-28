# Penanganan insiden SSO ESAS

Untuk pengelola ESAS. Jalankan perintah di server ESAS dengan `cargo run -- <perintah>`.

Cari kejadiannya, ikuti urutannya, lalu catat jam, tindakan, dan siapa yang terdampak.

| Gejala | Bagian |
|---|---|
| Akun seseorang dipakai orang lain | [Akun dibajak](#akun-dibajak) |
| `client_secret` tersebar, atau server aplikasi diretas | [Secret atau aplikasi bocor](#secret-atau-aplikasi-bocor) |
| Kunci tanda tangan token tersebar | [Kunci tanda tangan bocor](#kunci-tanda-tangan-bocor) |
| Satu perusahaan pelanggan disalahgunakan | [Menutup satu tenant](#menutup-satu-tenant) |
| Salinan database atau `APP_KEY` tersebar | [Database atau APP_KEY bocor](#database-atau-app_key-bocor) |
| Orang tidak bisa masuk | [ESAS tidak bisa dipakai](#esas-tidak-bisa-dipakai) |
| Email atau pemberitahuan tidak sampai | [Antrean macet](#antrean-macet) |

## Akun dibajak

1. **Tutup dulu**, sebelum memeriksa apa pun:
   ```sh
   cargo run -- users:suspend korban@perusahaan.id
   ```
   Sesi ESAS berakhir pada permintaan berikutnya, semua token aplikasi dicabut, dan aplikasi yang memasang penerima diberi tahu.
2. **Pastikan siapa yang menghubungi Anda** lewat jalur di luar email akun itu (telepon, atasan, HR).
3. **Singkirkan semua jalan masuk** yang mungkin ditambahkan penyerang:
   ```sh
   cargo run -- users:secure korban@perusahaan.id
   # Jika emailnya sudah diganti penyerang, kembalikan sekalian:
   cargo run -- users:secure email-penyerang@contoh.com --email korban@perusahaan.id
   ```
   Password, passkey, login sosial, verifikasi dua langkah, dan permintaan ganti email dihapus. Pemilik menerima email pemberitahuan.
4. **Buka kembali**, lalu minta pemilik memakai "Lupa password", mengaktifkan lagi verifikasi dua langkah, dan memeriksa tab Aktivitas di halaman akun:
   ```sh
   cargo run -- users:unsuspend korban@perusahaan.id
   ```
5. Jika kotak email pemilik juga diambil alih, selesaikan itu dulu atau pakai `--email` ke alamat lain. Siapa pun yang menguasai email bisa mereset password.
6. Jika akun itu pemilik atau admin tenant, periksa menu **Jejak audit** di console: anggota yang diundang atau akses yang diubah selama dibajak.

## Secret atau aplikasi bocor

1. Cari `client_id`-nya: `cargo run -- sso:clients`.
2. Ganti secret dan cabut semua token aplikasi itu:
   ```sh
   cargo run -- sso:rotate-secret {client_id} --revoke-old
   ```
3. Serahkan secret baru **setelah** penyebab kebocoran dibereskan. Selama belum diserahkan, aplikasi itu tidak bisa menukar kode atau memperbarui token.
4. Jika server aplikasinya diretas, hentikan juga pemberitahuan ke sana: `cargo run -- sso:listen {client_id}` (tanpa opsi). Pasang lagi setelah bersih.
5. Jika aplikasinya mengelola akses karyawan, tarik yang diberikannya sejak kebocoran: `cargo run -- app-access:revoke {client_id} --since {waktu RFC 3339} --dry-run`, periksa hasilnya, lalu jalankan tanpa `--dry-run`. Rinciannya di [panduan integrasi](sso-integration.md#api-akses-aplikasi).

Batasan: aplikasi publik (tanpa secret) belum bisa dimatikan lewat perintah. Untuk aplikasi yang didaftarkan dengan `--app`, admin tenant bisa menonaktifkannya dari console.

Rotasi rutin, tanpa insiden, jalankan tanpa `--revoke-old`: secret lama masih berlaku 24 jam.

## Kunci tanda tangan bocor

Pemegang kunci bisa membuat ID token dan pemberitahuan palsu.

1. `cargo run -- sso:rotate-key --revoke-old`
2. Minta pemilik setiap aplikasi mengosongkan simpanan kunci (JWKS) atau me-restart. Aplikasi yang mengikuti panduan akan mengambil kunci baru paling lambat 5 menit.
3. Cari tahu bagaimana kunci itu keluar. Kunci tersimpan terenkripsi di database, jadi kemungkinan database **dan** `APP_KEY` sama-sama bocor: lanjutkan ke bagian di bawah.

## Menutup satu tenant

```sh
cargo run -- tenants:suspend nama-tenant
cargo run -- tenants:resume nama-tenant   # setelah aman
```

Anggota tidak bisa membuka console tenant itu, login database tenant ditutup, dan aplikasi diberi tahu. Datanya tidak dihapus. Akun orang-orangnya tetap hidup untuk tenant lain.

## Database atau APP_KEY bocor

**Isi database pusat:** password dalam bentuk hash; token, kode, `client_secret`, dan kode cadangan sebagai sidik jari (tidak bisa dibalik); passkey hanya kunci publiknya. Rahasia authenticator, kunci tanda tangan, dan password database tenant terenkripsi dengan `APP_KEY`. Nama, email, dan jejak audit **terbaca**.

Bila hanya database yang bocor:

1. Tutup jalan keluarnya, ganti password database.
2. Beri tahu orang yang datanya terdampak. UU PDP (pasal 46) meminta pemberitahuan tertulis kepada mereka dan lembaga berwenang paling lambat 3×24 jam. Pastikan kewajiban Anda dengan penasihat hukum.
3. Minta pengguna mengganti password, terutama yang lemah atau dipakai di tempat lain.

Bila `APP_KEY` **juga** bocor, anggap semua yang terenkripsi sudah terbaca:

1. Salin kunci lama ke `APP_PREVIOUS_KEYS` (agar data masih bisa dibuka), **lalu** buat yang baru: `cargo run -- key:generate --force`. Restart server dan worker.
2. Selama kunci lama masih terdaftar, cookie yang dibuat dengannya tetap diterima. Keluarkan semua orang dengan mengosongkan tabel `sessions` (`TRUNCATE sessions;`).
3. `cargo run -- sso:rotate-key --revoke-old`.
4. Pengguna dengan verifikasi dua langkah harus mendaftarkan authenticator baru (`users:reset-mfa <email>`).
5. Belum ada perintah untuk menulis ulang data terenkripsi dengan kunci baru, mengganti password database tenant, atau membatalkan cookie "ingat saya" sekaligus. Selama itu belum dikerjakan, `APP_PREVIOUS_KEYS` tidak bisa dikosongkan. Libatkan pengembang.

## ESAS tidak bisa dipakai

1. `GET /up` harus menjawab 200. Jika tidak, periksa proses server, log, dan PostgreSQL.
2. **Semua orang kena "terlalu banyak percobaan":** kemungkinan `TRUSTED_PROXIES` belum diisi, sehingga semua pengunjung terbaca satu IP.
3. **Satu orang tidak bisa masuk padahal password benar:** mungkin ada yang menebak password-nya berulang kali. "Lupa password" membukanya kembali.
4. **Database rusak:** pulihkan cadangan terbaru ke database baru, periksa, lalu arahkan `DATABASE_URL` ke sana. Perlu `APP_KEY` yang dipakai saat cadangan dibuat.
   ```sh
   cargo run -- tenants:restore path/ke/berkas.dump.enc
   ```
   Setelah pemulihan, token dan sesi kembali ke keadaan saat cadangan dibuat. Akun yang ditangguhkan atau dihapus sesudahnya harus ditangguhkan atau dihapus lagi.

Selama ESAS mati, aplikasi tidak bisa memeriksa sesi. Sepakati lebih dulu dengan pemilik aplikasi berapa lama sesi yang sudah ada boleh bertahan.

## Antrean macet

Email dan pemberitahuan ke aplikasi dikirim lewat antrean.

1. Pastikan worker jalan: `queue:work --queue=provisioning,default`.
2. `cargo run -- queue:failed` menampilkan yang gagal.
3. Setelah penyebabnya dibereskan: `cargo run -- queue:retry all`.

Aman mengirim ulang `access-changed`: isinya dibaca saat dikirim.

## Yang harus selalu jalan

- Worker antrean (di atas).
- Scheduler, lewat cron tiap menit: `schedule:run`. Ia membersihkan token, menutup akses yang langganannya habis, dan membuat cadangan harian.
- Salinan `APP_KEY` yang disimpan terpisah dari server dan cadangan.
