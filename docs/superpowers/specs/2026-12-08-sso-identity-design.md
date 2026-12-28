# Desain Tahap 1: SSO dan Identitas ESAS

Tanggal: 8 Desember 2026

## Tujuan

Satu akun ESAS untuk semua aplikasi. Repo ini menjadi `esas-identity` (PRD-02). Tahap 1 dari tiga: **SSO**, lalu landing page ala Firebase, lalu console (PRD-01).

## Keputusan

SSO dibuat di dalam aplikasi ini dengan fitur bawaan Laravel for Rust. Tidak ada program tambahan yang dipasang di mesin.

| Pendekatan | Hasil |
|---|---|
| Di dalam aplikasi ini | **Dipilih** |
| Ory Hydra | Ditolak: layanan tambahan |
| Keycloak atau Zitadel | Ditolak: layanan tambahan |

Protokolnya OAuth 2.0 authorization code + PKCE (S256), dengan token acak yang disimpan sebagai hash dan endpoint `userinfo`. Tambahan Cargo hanya `sha2` dan `base64`, yang sudah menjadi dependency framework.

## Penyimpangan dari PRD-02

- **ID-02:** belum ada ID token (OIDC), `nonce`, dan discovery. Itu memerlukan penandatanganan kunci publik. Aplikasi mengambil identitas dari `userinfo`. Bisa ditambahkan tanpa mengubah alur yang ada.
- **ID-10:** tidak ada back-channel logout. Aplikasi mengetahui logout dan penangguhan dengan memanggil `userinfo` paling lama tiap 60 detik.
- **Belum dibuat:** MFA (ID-11), kredensial antar-layanan (ID-12), tenant dan persona (ID-04 s.d. ID-08).

Karena ID-11 dan ID-12 berstatus P0, tahap ini belum siap produksi.

## Perilaku

- Daftar sendiri terbuka. Email wajib terverifikasi sebelum bisa masuk ke aplikasi lain.
- `sub` adalah UUID tetap (`users.public_id`).
- Redirect URI harus sama persis dengan yang didaftarkan. Jika klien atau URI salah, tidak ada redirect.
- Kode berlaku 60 detik dan sekali pakai. Access token 15 menit. Refresh token 30 hari dan diganti setiap dipakai.
- Pemakaian ulang kode atau refresh token mencabut semua token user itu untuk aplikasi tersebut.
- Logout, reset atau ubah password, dan penangguhan mencabut semua token user. Perangkat lain yang sesinya masih sah akan tersambung ulang tanpa password.
- Logout dari aplikasi meminta konfirmasi di halaman ESAS.
- Kejadian auth dicatat di `audit_events`, tanpa password atau token.
- Klien didaftarkan dan user ditangguhkan lewat perintah konsol.

## Selesai bila

1. Daftar, verifikasi email, masuk ke aplikasi contoh A.
2. Aplikasi contoh B langsung masuk tanpa password.
3. Logout membuat A dan B kehilangan akses.
4. Penangguhan memutus keduanya dan menolak login.
5. Redirect URI asing, permintaan tanpa PKCE, dan kode yang dipakai ulang ditolak.
6. `cargo test`, `cargo clippy --all-targets`, `npm run types:check`, dan `npm run check` lolos.
