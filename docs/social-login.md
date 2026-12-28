# Mengaktifkan login sosial

Tiap provider baru aktif setelah Anda mendaftarkan aplikasi di konsol developernya dan mengisi `.env`. Di luar production, tombol bertanda "Atur" membuka halaman berisi variabel dan alamat callback yang dibutuhkan. Tombolnya menyala setelah server memuat `.env` yang baru.

Alamat callback dibentuk dari `APP_URL`, jadi `APP_URL` harus sama persis dengan alamat yang Anda buka di browser dan yang Anda daftarkan di provider.

| Provider | Callback yang didaftarkan | Bisa dicoba di localhost? | Email dari provider |
|---|---|---|---|
| Google | `<APP_URL>/auth/google/callback` | ya | terverifikasi |
| Facebook | `<APP_URL>/auth/facebook/callback` | ya, saat mode development | tidak dijamin |
| Apple | `<APP_URL>/api/auth/apple/callback` | tidak, perlu domain HTTPS | terverifikasi |
| Instagram | `<APP_URL>/auth/instagram/callback` | perlu HTTPS | tidak ada |
| TikTok | `<APP_URL>/auth/tiktok/callback` | perlu HTTPS | tidak ada |

Bila email tidak ada atau tidak dijamin, pengguna diminta mengisinya lalu memverifikasi lewat email.

## Google

[console.cloud.google.com/apis/credentials](https://console.cloud.google.com/apis/credentials) → buat **OAuth client ID** jenis **Web application**.

```ini
GOOGLE_CLIENT_ID=
GOOGLE_CLIENT_SECRET=
```

## Facebook

[developers.facebook.com](https://developers.facebook.com) → buat aplikasi dengan produk **Facebook Login**. Sebelum dipakai orang lain, aplikasi harus berstatus Live dengan izin `email`.

```ini
FACEBOOK_CLIENT_ID=
FACEBOOK_CLIENT_SECRET=
```

## Apple

Perlu keanggotaan Apple Developer Program (berbayar). Buat **Services ID** (menjadi client ID), lalu **Key** dengan Sign in with Apple dan unduh berkas `.p8`. Berkas itu rahasia: simpan di luar repositori.

```ini
APPLE_CLIENT_ID=
APPLE_TEAM_ID=
APPLE_KEY_ID=
APPLE_PRIVATE_KEY_PATH=/path/ke/AuthKey_XXXXXXXXXX.p8
```

Client secret dibuat otomatis dari kunci itu, jadi tidak ada yang perlu diperbarui tiap beberapa bulan.

## Instagram

[developers.facebook.com](https://developers.facebook.com) → produk **Instagram API with Instagram Login**.

```ini
INSTAGRAM_CLIENT_ID=
INSTAGRAM_CLIENT_SECRET=
```

Batasannya:

- Hanya akun profesional (Business atau Creator). Akun pribadi tidak bisa.
- Untuk akun di luar yang Anda kelola, Meta mewajibkan App Review. API ini dibuat untuk mengelola akun bisnis, jadi pengajuan yang hanya memakainya untuk login bisa saja ditolak.

## TikTok

[developers.tiktok.com](https://developers.tiktok.com) → produk **Login Kit**, scope `user.info.basic`. Isi **Client key** sebagai client ID. Aplikasi ditinjau TikTok sebelum bisa dipakai umum.

```ini
TIKTOK_CLIENT_ID=
TIKTOK_CLIENT_SECRET=
```

## Setelah memperbarui kode

```sh
cargo run -- migrate
```
