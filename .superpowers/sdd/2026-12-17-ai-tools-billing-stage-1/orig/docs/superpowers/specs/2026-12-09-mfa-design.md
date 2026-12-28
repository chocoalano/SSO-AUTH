# Desain: Verifikasi Dua Langkah (MFA)

Tanggal: 9 Desember 2026 · Status: **disetujui (pilihan A) dan dibangun**

## Tujuan

Password yang bocor tidak boleh cukup untuk mengambil alih akun, karena satu akun ESAS membuka semua aplikasi. Ini juga memenuhi PRD-02 ID-11 (P0): MFA untuk pelaku berhak istimewa, dengan pemulihan yang diaudit.

Langkah keduanya kode 6 angka dari aplikasi authenticator (Google Authenticator, Microsoft Authenticator, 1Password, dan sejenisnya).

## Sasaran

- Semua pengguna dengan email terverifikasi bisa mengaktifkannya sendiri.
- Berlaku untuk semua cara masuk: password maupun Google, Apple, Facebook, Instagram, TikTok.
- Pemilik dan admin tenant bisa diwajibkan.
- Kehilangan ponsel tetap punya jalan pulang.

## Bukan sasaran

Passkey (tahap berikutnya), SMS atau kode lewat email, "percayai perangkat ini", kewajiban per tenant yang diatur sendiri, dan memberi tahu aplikasi klien bahwa MFA dipakai (butuh ID token OIDC).

## Dianggap gagal bila

- Ada satu jalur masuk yang melewati kode.
- Reset password mematikan MFA.
- Admin satu tenant bisa mematikan MFA milik akun yang juga dipakai tenant lain.

## Pendekatan

| Pendekatan | Untung rugi | Hasil |
|---|---|---|
| Login ditahan sampai kode benar: pengguna tetap dianggap tamu | Semua halaman berpagar login otomatis terlindungi, termasuk `/oauth/authorize` | **Dipilih** |
| Login dulu, lalu middleware memblokir sampai kode benar | Satu rute yang terlewat berarti MFA tembus | Ditolak |
| Kode dikirim lewat email | Reset password juga lewat email, jadi satu inbox bocor menembus keduanya | Ditolak |

## Alur

### Masuk

1. Password atau penyedia sosial benar.
2. Jika MFA aktif: **belum** login. Simpan di sesi `{user_id, remember, waktu}`, berlaku 10 menit, lalu ke `/login/code`.
3. Kode benar (atau kode cadangan): login, lanjut ke halaman yang tadinya dituju. Akun yang ditangguhkan sementara itu tetap ditolak.

```
┌ Verifikasi dua langkah ───────────────┐
│ Buka aplikasi authenticator Anda.     │
│ Kode 6 angka  [ ______ ]              │
│ [ Verifikasi ]                        │
│ Pakai kode cadangan · Masuk ulang     │
└───────────────────────────────────────┘
```

Password dan penyedia sosial memakai satu fungsi yang sama untuk memutuskan "login sekarang atau minta kode". Pendaftaran akun baru tidak berubah.

### Mengaktifkan (halaman akun)

1. Tekan **Aktifkan**.
2. Tampil QR dan kunci teks. Pengguna memasukkan kode pertama; akun berpassword sekaligus mengetik passwordnya (di langkah ini, bukan saat menekan Aktifkan, supaya perangkat lain bisa dikeluarkan pada saat MFA benar-benar aktif).
3. Baru setelah itu MFA aktif. Tampil 8 kode cadangan, **sekali saja**.
4. Token semua aplikasi dicabut. Untuk akun berpassword, perangkat lain juga dikeluarkan.

### Mematikan, ganti ponsel, kode cadangan baru

Semuanya meminta kode yang sedang berlaku atau kode cadangan. Ganti ponsel = matikan lalu aktifkan lagi.

### Kehilangan ponsel dan kode cadangan

Operator menjalankan `users:reset-mfa <email>` setelah memastikan identitas orangnya. Token dicabut, kejadian dicatat, pengguna dikirimi email. Admin tenant tidak bisa melakukan ini.

## Kewajiban untuk pemilik dan admin

`MFA_REQUIRED_FOR_ADMINS=true` membuat pemilik dan admin tenant yang belum mengaktifkan MFA diarahkan ke halaman akun saat membuka halaman `/t/{tenant}`, dengan penjelasan alasannya. Anggota biasa dan login ke aplikasi klien tidak terpengaruh.

Bawaannya **mati**, supaya bisa diumumkan dulu. Nyalakan sebelum produksi.

Mematikan MFA tidak diblokir. Admin yang mematikannya akan diminta mengaktifkan lagi saat membuka console.

## Aturan keamanan

- TOTP RFC 6238: SHA-1, 6 angka, 30 detik, toleransi satu langkah sebelum dan sesudah. Diuji dengan vektor uji RFC.
- Satu kode hanya bisa dipakai sekali: simpan langkah waktu terakhir, perbarui secara atomik.
- Salah kode dibatasi per akun: 5 per menit **dan** 20 per jam. Tanpa batas per jam, peluang menebak sekitar 2% per hari.
- Rahasia TOTP disimpan terenkripsi (`Encrypted<String>`). Kode cadangan disimpan sebagai hash dan hangus setelah dipakai.
- Reset password dan penautan akun sosial tidak menyentuh MFA.
- MFA hanya bisa aktif pada email terverifikasi, sehingga orang yang mendaftarkan email orang lain tidak bisa menguncinya.
- Dicatat di `audit_events`: aktif, mati, kode salah, kode cadangan dipakai, kode cadangan dibuat ulang, reset operator.
- Email ke pengguna: MFA aktif, MFA mati, kode cadangan dipakai, direset operator, dan batas salah kode tercapai (tanda passwordnya sudah diketahui orang).

## Batasan

- Framework tidak menyediakan MFA, jadi TOTP ditulis di aplikasi memakai `ring` yang sudah menjadi dependency. Tidak ada program tambahan di mesin.
- QR digambar di browser dengan satu paket npm baru, `qrcode.react`.
- Rahasia terikat pada `APP_KEY`. Kehilangan kunci itu membuat semua pengguna MFA terkunci; rotasi kunci memakai `APP_PREVIOUS_KEYS`.
- Kode TOTP masih bisa dicuri halaman login tiruan. Itu baru tertutup oleh passkey.
- Akun tanpa password (hanya sosial) bisa mengaktifkan MFA tanpa konfirmasi tambahan, dan sesi lain yang sudah terbuka tidak ikut dikeluarkan. Email pemberitahuan menjadi pengamannya.

## Bentuk kode

| Bagian | Isi |
|---|---|
| Migrasi | Kolom di `users`: rahasia, waktu aktif, hash kode cadangan, langkah waktu terakhir |
| Handler | `two_factor_challenges` (`/login/code`), `two_factors`, `two_factor_confirmations`, `recovery_codes` |
| Logika | `src/actions/two_factor.rs`; perhitungan TOTP di `src/support/` |
| Middleware | Pagar admin pada grup `/t/{tenant}` |
| Konsol | `users:reset-mfa` |
| Halaman | `auth/TwoFactorChallenge`, kartu baru di `Account` (komponen shadcn, Indonesia, terang dan gelap) |

Diserahkan ke pembangun: nama kolom, format kode cadangan, dan tata letak kartu. Halaman yang memuat rahasia tidak boleh tersimpan di riwayat browser tanpa enkripsi.

## Selesai bila

1. Aktifkan MFA, keluar, masuk lagi: kode diminta, lewat password maupun penyedia sosial.
2. Sebelum kode benar, `/oauth/authorize`, `/account`, dan `/t/...` menolak.
3. Kode yang sama tidak bisa dipakai dua kali; kode cadangan hanya sekali.
4. Tebakan beruntun diblokir, juga bila alamat IP berganti.
5. Reset password tidak mematikan MFA.
6. Dengan kewajiban dinyalakan, admin tanpa MFA diarahkan; anggota biasa tidak.
7. `users:reset-mfa` memulihkan akses dan tercatat.
8. `cargo test`, `cargo clippy --all-targets`, `npm run types:check`, dan `npm run check` lolos; alur aktivasi dicoba di browser, dan pemindaian QR dengan ponsel dicek oleh pemilik produk.
