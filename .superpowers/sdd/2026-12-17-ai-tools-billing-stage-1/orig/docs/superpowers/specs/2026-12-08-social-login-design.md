# Login sosial: Google, Apple, Facebook, Instagram, TikTok

## Jalur per provider

| Provider | Jalur | Alasan | Email terverifikasi |
|---|---|---|---|
| Google | bawaan `laravel::auth::social` | standar | ya |
| Facebook | driver untuk modul bawaan | standar, profil lewat Graph API | tidak diklaim |
| Apple | alur sendiri | callback `form_post`, client secret berupa JWT ES256 | ya |
| Instagram | alur sendiri | token dibungkus array `data` | tidak ada email |
| TikTok | alur sendiri | memakai `client_key`, bukan `client_id` | tidak ada email |

Callback Apple adalah POST lintas situs, sehingga cookie sesi tidak ikut. `POST /api/auth/apple/callback` tidak menyentuh sesi dan hanya meneruskannya sebagai GET ke `/auth/apple/callback`.

## Aturan akun

1. Identitas dikenali dari pasangan provider dan ID di provider, disimpan di `social_accounts`. Satu pengguna boleh punya satu akun per provider.
2. Email terverifikasi dari provider: tautkan ke akun dengan email itu, atau buat akun baru yang sudah terverifikasi.
3. Tanpa email terverifikasi: minta nama dan email, buat akun belum terverifikasi, kirim tautan verifikasi. Email yang sudah terdaftar ditolak; pemiliknya masuk dulu lalu menghubungkan dari halaman akun.
4. `users.password` boleh kosong.
5. Akun yang emailnya belum terverifikasi bisa dibuat orang lain memakai email Anda. Saat kepemilikan email terbukti (login provider terverifikasi, atau reset password), semua tautan sosial lama dicabut. Pada login provider, password lama juga dihapus.
6. Cara masuk terakhir tidak bisa diputus.

## Tombol

Production hanya menampilkan provider yang kredensialnya terisi. Di lingkungan lain semua tampil; yang belum diisi membuka halaman petunjuk pengaturan.
