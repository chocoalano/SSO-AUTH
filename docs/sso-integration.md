# Menyambungkan Aplikasi ke SSO ESAS

Protokol: OpenID Connect (authorization code dengan PKCE `S256`), di atas OAuth 2.0. Aplikasi yang memakai pustaka OIDC cukup diberi tiga hal:

| Isian | Nilai |
|---|---|
| Issuer / discovery | `{ESAS}` (dokumennya di `{ESAS}/.well-known/openid-configuration`) |
| `client_id`, `client_secret` | dari langkah 1 |
| Scope | `openid profile email` |

`{ESAS}` adalah `APP_URL`, tanpa garis miring di akhir. Bagian di bawah menjelaskan alurnya untuk yang menulis sendiri.

## 1. Daftarkan aplikasi

Dijalankan oleh pengelola ESAS:

```sh
cargo run -- sso:client "HRMS" \
  --redirect https://hrms.example.com/callback \
  --logout-redirect https://hrms.example.com/
```

Hasilnya `client_id` dan `client_secret`. Secret hanya ditampilkan sekali. Simpan di server, jangan di browser. Untuk aplikasi yang tidak bisa menyimpan secret (SPA, mobile), tambahkan `--public`.

Mengganti secret tanpa memutus layanan: `cargo run -- sso:rotate-secret {client_id}` mencetak yang baru, dan yang lama masih diterima 24 jam. Bila secret bocor, tambahkan `--revoke-old`: yang lama mati saat itu juga, dan semua token aplikasi itu dicabut. `cargo run -- sso:clients` menampilkan aplikasi terdaftar dan sejak kapan secret-nya dipakai.

Redirect URI harus `https` (`http` hanya untuk `localhost`) dan dicocokkan sama persis.

### Mengikat ke katalog aplikasi

```sh
cargo run -- sso:client "HRMS" \
  --redirect https://hrms.example.com/callback \
  --app hrms \
  --launch-url https://hrms.example.com/
```

- `--app KODE`: hanya anggota aktif yang diberi akses ke aplikasi itu, di tenant yang mengaktifkannya, yang bisa masuk. Tanpa opsi ini, semua pengguna terverifikasi bisa masuk.
- `--launch-url`: alamat yang dibuka dari launcher di console.

Pengguna tanpa akses dikembalikan ke `redirect_uri?error=access_denied&state=...`.

## 2. Masuk

Buat `state` dan `code_verifier` acak, simpan di sesi aplikasi, lalu arahkan browser ke:

```
GET {ESAS}/oauth/authorize
    ?response_type=code
    &client_id={client_id}
    &redirect_uri={redirect_uri}
    &state={state}
    &code_challenge={base64url(sha256(code_verifier))}
    &code_challenge_method=S256
    &scope=openid%20profile%20email
    &nonce={nonce}
```

`state` wajib. Pengguna kembali ke `redirect_uri?code=...&iss=...&state=...`. **Tolak jika `state` tidak sama atau `iss` bukan ESAS.**

| Parameter pilihan | Fungsi |
|---|---|
| `scope` | `openid` untuk menerima ID token; `profile` untuk nama; `email` untuk email. Tanpa `scope`, `userinfo` mengirim semuanya. |
| `nonce` | Diulang di ID token. Cocokkan dengan yang Anda kirim. |
| `prompt=none` | Cek tanpa tampilan. Jawabannya `code`, atau `error=login_required` / `interaction_required`. |
| `prompt=login` | Minta pengguna membuktikan diri lagi. |
| `max_age=300` | Sama, bila sudah lebih dari 300 detik sejak ia masuk. Periksa `auth_time`. |

## 3. Tukar kode

Dari server aplikasi, dalam 60 detik:

```
POST {ESAS}/api/oauth/token
grant_type=authorization_code
client_id, client_secret, redirect_uri, code, code_verifier
```

Secret boleh juga dikirim lewat HTTP Basic. Jawaban:

```json
{ "access_token": "...", "refresh_token": "...", "token_type": "Bearer", "expires_in": 900,
  "scope": "openid profile email", "id_token": "..." }
```

### Memeriksa ID token

Tanda tangannya RS256. Ambil kunci publik dari `{ESAS}/.well-known/jwks.json`, pilih yang `kid`-nya sama, lalu periksa: tanda tangan, `iss` = ESAS, `aud` = `client_id` Anda, `exp` belum lewat, dan `nonce` sama.

**Menyimpan kunci:** paling lama 5 menit (`Cache-Control: max-age=300` yang ESAS kirim), dan ambil ulang segera jika `kid` tidak dikenal. Jangan menyimpannya tanpa batas: kunci yang bocor lalu ditarik ESAS akan tetap diterima aplikasi Anda, termasuk token palsu yang ditandatanganinya.

**Selisih jam:** sinkronkan jam server (NTP), dan beri toleransi paling banyak 60 detik saat memeriksa `exp` dan `iat`. Berlaku juga untuk `logout_token`, yang hanya sah 2 menit.

## 4. Ambil identitas

```
GET {ESAS}/api/oauth/userinfo
Authorization: Bearer {access_token}
```

```json
{ "sub": "uuid-tetap", "aud": "client_id-Anda", "name": "...", "email": "...", "email_verified": true }
```

Simpan relasi akun memakai `sub`, bukan email: email bisa diganti pemiliknya. Bila API Anda menerima access token dari aplikasi lain, tolak yang `aud`-nya bukan client yang Anda percaya.

Klien yang diikat dengan `--app` juga menerima daftar tenant yang memberi akses:

```json
{
  "sub": "...",
  "tenants": [
    {
      "id": "7f9c2a1e-...",
      "slug": "maju-jaya",
      "name": "PT Maju Jaya",
      "role": "member",
      "app_role": "user",
      "permissions": ["hrms.access"]
    }
  ]
}
```

| Isian | Nilai | Artinya |
|---|---|---|
| `app_role` | `user` atau `admin` | Tingkat akses ke aplikasi Anda di tenant itu |
| `permissions` | `<kode>.access`, ditambah `<kode>.manage` untuk `admin` | Hal yang sama dalam bentuk izin. Klien ber-halaman-tagihan juga bisa menerima [`<kode>.billing`](#halaman-tagihan) |
| `role` | `owner`, `admin`, `member` | Peran di console ESAS, **bukan** hak di dalam aplikasi Anda |

ESAS hanya menentukan **siapa boleh membuka aplikasi Anda**. Apa yang boleh dilakukan di dalamnya (misalnya menyetujui cuti atau memposting jurnal) ditentukan dan disimpan oleh aplikasi Anda sendiri, dengan `sub` dan `id` tenant sebagai kunci. Pakai `app_role: "admin"` untuk menentukan siapa yang boleh mengatur izin tersebut.

`userinfo` untuk klien yang diikat juga memuat `"two_factor": true` atau `false`: apakah akun itu memakai verifikasi dua langkah. Semua cara masuk di ESAS meminta kodenya bila aktif, jadi aplikasi yang mewajibkannya untuk tindakan tertentu cukup membaca klaim ini.

Admin tenant mengatur akses di console, menu **Anggota**. Saat aplikasi diaktifkan, para pemilik tenant otomatis menjadi admin aplikasi itu; anggota lain belum punya akses.

Pisahkan data per `id` tenant, yang tidak pernah berubah. Daftar `tenants` hanya memuat tenant yang memberi orang itu akses. Saat tidak ada lagi, `userinfo` menjawab `401` dan refresh ditolak. Perubahan akses berlaku pada panggilan `userinfo` berikutnya.

**Wajib:** panggil `userinfo` paling lama tiap 60 detik selama sesi aktif. [Pemberitahuan](#7-menerima-pemberitahuan) membuat aplikasi tahu lebih cepat, tetapi panggilan ini jaring pengaman bila pemberitahuan tidak sampai, dan satu-satunya cara bagi aplikasi yang tidak memasang penerima.

## 5. Perbarui token

Jika `userinfo` menjawab `401`:

```
POST {ESAS}/api/oauth/token
grant_type=refresh_token
client_id, client_secret, refresh_token
```

Setiap refresh token hanya sekali pakai. Simpan yang baru. Jangan memperbarui dua kali secara bersamaan, karena pemakaian ulang mencabut semua token pengguna itu untuk aplikasi Anda. Jika gagal, hapus sesi aplikasi dan ulangi dari langkah 2.

## 6. Keluar

Hapus sesi aplikasi, lalu arahkan browser ke:

```
GET {ESAS}/oauth/logout?id_token_hint={id_token}&post_logout_redirect_uri={alamat_terdaftar}&state={state}
```

`client_id={client_id}` boleh dipakai sebagai ganti `id_token_hint`.

Pengguna mengonfirmasi di ESAS. Semua aplikasi ikut kehilangan akses.

Untuk mencabut token aplikasi Anda saja tanpa mengeluarkan pengguna dari ESAS: `POST {ESAS}/api/oauth/revoke` dengan `client_id`, `client_secret`, `token`.

## 7. Menerima pemberitahuan

Agar tidak menunggu panggilan `userinfo` berikutnya, daftarkan alamat yang akan dikirimi ESAS (hanya `https`, atau `http` untuk `localhost`):

```sh
cargo run -- sso:listen {client_id} \
  --backchannel-logout https://hrms.example.com/backchannel-logout \
  --events-url https://hrms.example.com/esas-events
```

Bisa juga langsung saat mendaftar, dengan opsi yang sama pada `sso:client`.

**Logout** mengikuti OpenID Connect Back-Channel Logout: `POST` form berisi `logout_token`. Akhiri semua sesi milik `sub` itu.

**Perubahan akun** dikirim sebagai Security Event Token (RFC 8935): badan permintaan adalah JWT dengan `Content-Type: application/secevent+jwt`.

```json
{ "iss": "{ESAS}", "aud": "client_id", "sub": "uuid", "iat": 0, "jti": "unik",
  "events": { "urn:esas:event:account-updated": { "changed": ["email"] } } }
```

| Kejadian | Yang perlu dilakukan |
|---|---|
| `account-updated` | Ambil ulang `userinfo`. |
| `account-suspended` | Tutup akses akun itu. |
| `account-restored` | Buka kembali. |
| `account-deleted` | Hapus atau anonimkan data pribadinya. |
| `access-changed` | Pakai daftar `tenants` yang dikirim: itulah akses orang itu sekarang. Kosong berarti tutup sesinya. |

`access-changed` hanya untuk aplikasi yang didaftarkan dengan `--app`:

```json
{ "events": { "urn:esas:event:access-changed": {
    "tenants": [ { "id": "7f9c2a1e-...", "role": "member", "app_role": "user" } ] } } }
```

Untuk klien ber-[halaman-tagihan](#halaman-tagihan), tiap tenant di daftar itu juga membawa `permissions`. Pakai itu, bukan `app_role`: owner yang menunggak tetap terdaftar, dengan `<kode>.billing` saja. Lewatnya masa tenggang dan pembayaran tidak mengirim pemberitahuan tersendiri, jadi perubahannya diketahui lewat panggilan `userinfo` berkala.

Dikirim saat admin tenant mengeluarkan, menangguhkan, atau memulihkan anggota, mengubah peran atau akses aplikasinya, menonaktifkan aplikasi, atau saat pengelola ESAS menangguhkan tenant. Bila tidak ada lagi tenant yang memberi akses, ESAS juga mencabut token dan mengirim `logout_token`, sehingga pustaka OIDC biasa pun bereaksi. Langganan yang habis diperiksa tiap jam (`sso:close-access`, dijalankan scheduler).

Keduanya ditandatangani dengan kunci yang sama seperti ID token. Periksa tanda tangan, `iss`, `aud`, dan abaikan `jti` yang sudah pernah diproses. Jawab dengan status 2xx. Selain itu ESAS mencoba lagi setelah 10 detik, 1 menit, 5 menit, dan 30 menit, lalu mencatatnya di antrean gagal (`queue:failed`). Pengiriman butuh worker antrean yang jalan.

Tetap panggil `userinfo` seperti di langkah 4: itu jaring pengaman bila pemberitahuan tidak sampai.

## API akses aplikasi

Aplikasi seperti HRMS bisa memberi dan mencabut akses karyawan atas nama sebuah organisasi, tanpa orang itu dibuka aksesnya satu per satu di console.

### Syarat

- Client **punya secret** dan terikat pada satu aplikasi katalog. Kode aplikasi selalu diambil dari client, tidak pernah dari isi permintaan.
- Organisasinya aktif, aplikasinya aktif, dan langganannya tidak lewat.
- Pemilik atau Admin sudah menyalakan **Izinkan {kode} mengelola akses karyawan** di halaman Aplikasi. Bawaannya mati, dan ikut mati bila aplikasinya dinonaktifkan.

Autentikasi memakai HTTP Basic (`client_id:client_secret`). `{tenant}` adalah id publik organisasi, sama dengan klaim `tenants[].id` di `userinfo`.

### Beri akses

```http
POST /api/tenants/{tenant}/app-access
Authorization: Basic ...
Content-Type: application/json

{ "actor_token": "<access token orang yang menekan tombol>",
  "people": [{ "email": "budi@contoh.com", "name": "Budi Santoso" }] }
```

`actor_token` harus terbit untuk client yang sama dan masih berlaku (15 menit). Pemiliknya harus anggota aktif organisasi itu (bukan Karyawan) dan punya akses aplikasinya. Paling banyak 100 orang per permintaan.

```json
{ "results": [{ "email": "budi@contoh.com", "status": "invited" }] }
```

| `status` | Arti |
|---|---|
| `invited` | Diundang sebagai Karyawan, atau sudah diundang dan aksesnya menunggu undangan diterima |
| `active` | Sudah anggota aktif; `sub` berisi id publiknya. Admin tidak diturunkan |
| `refused` | Ditolak, alasannya di `message` (misalnya email tidak valid atau anggota ditangguhkan) |
| `limited` | Batas harian organisasi habis (`APP_ACCESS_DAILY_LIMIT`, bawaan 500 dalam 24 jam) |

Mengulang permintaan aman: tidak membuat keanggotaan kedua, dan email yang sama tidak dikirim lagi dalam 10 menit, juga bila undangannya sempat dicabut. Email undangan, termasuk kirim ulang, dibatasi sebanyak `APP_ACCESS_DAILY_LIMIT` per organisasi per hari; lebih dari itu dijawab `limited`.

### Cabut akses

```http
POST /api/tenants/{tenant}/app-access/revocations
Authorization: Basic ...
Content-Type: application/json

{ "sub": "<id publik orangnya>", "actor": "<id publik yang menekan tombol>" }
```

Sebutkan `sub` atau `email` (bila keduanya dikirim, `sub` yang dipakai). `actor` tidak dibuktikan, jadi audit mencatat pencabutan atas nama Sistem dan menyebut orang itu "menurut aplikasi". Tidak perlu token, sehingga bisa dijalankan dari antrean.

Jawabannya `{ "revoked": true }`, atau `false` bila tidak ada yang dicabut. Hanya akses aplikasi pemanggil yang ditutup. Undangan Karyawan yang belum diterima dibatalkan, kecuali masih membawa akses aplikasi lain.

### Kesalahan

Berbentuk `{ "error": "<kode>", "message": "..." }`.

| HTTP | `error` | Arti |
|---|---|---|
| 401 | `invalid_client` | Client atau secret salah, client publik, atau tidak terikat aplikasi |
| 401 | `invalid_actor` | `actor_token` kosong, kedaluwarsa, atau milik client lain |
| 403 | `application_unavailable` | Organisasi atau aplikasinya tidak bisa dipakai |
| 403 | `not_enabled` | Izin belum dinyalakan |
| 403 | `actor_not_allowed` | Pelaku tidak boleh memberi akses di organisasi itu |
| 422 | `protected` | Cabut akses pemilik, admin, atau admin aplikasi: lakukan di console |
| 422 | `missing_person` | Tanpa `sub` maupun `email` |
| 429 | | Lebih dari 60 permintaan beri atau 300 cabut per menit per client |

Daftar `people` yang kosong atau lebih dari 100 dijawab 422 dengan bentuk kesalahan validasi biasa.

### Bila secret atau server aplikasi dibobol

1. Hentikan secret lama beserta semua tokennya: `cargo run -- sso:rotate-secret <client_id> --revoke-old`.
2. Lihat dulu apa yang akan ditarik: `cargo run -- app-access:revoke <client_id> --since 2026-12-11T08:00:00+07:00 --dry-run`.
3. Jalankan lagi tanpa `--dry-run`. Undangan yang dibuat client itu dibatalkan, akses yang diberikannya ditutup, dan keanggotaan Karyawan yang dibuatnya dan tidak punya akses lain dihapus. Admin dilewati dan disebut di keluaran.

Pemilik dan Admin menerima ringkasan tiap jam bila aplikasi memberi atau mencabut akses (`app-access:report`, dijalankan penjadwal).

## API tagihan

Untuk aplikasi yang menampilkan tagihannya sendiri. Klien harus didaftarkan dengan `--billing-page` (atau ditandai di panel superadmin); klien lain tidak berubah perilakunya.

### Halaman tagihan

Peran `owner` dan `admin` organisasi yang punya akses aplikasinya menerima izin tambahan `<kode>.billing`. Tampilkan halaman tagihan hanya untuk yang memilikinya.

| Keadaan langganan | Owner dan admin | Anggota lain |
|---|---|---|
| Gratis, aktif, atau masa tenggang | `<kode>.access`, `<kode>.billing` (dan `<kode>.manage` bila admin aplikasi) | `<kode>.access` (dan `<kode>.manage`) |
| Lewat masa tenggang | **hanya** `<kode>.billing` | tidak bisa masuk |

Jadi **periksa `<kode>.access` sebelum membuka fitur apa pun**: orang yang hanya punya `<kode>.billing` hanya boleh ke halaman tagihan (dan hal lain yang memang tetap Anda izinkan saat menunggak, misalnya mengunduh datanya). `app_role` tidak turun saat menunggak, jadi jangan memakainya sebagai izin masuk.

### Endpoint

Autentikasi HTTP Basic (`client_id:client_secret`). `{tenant}` adalah `tenants[].id` dari `userinfo`. Semuanya di bawah `{ESAS}/api/tenants/{tenant}`. Waktu dalam detik Unix; jumlah dalam rupiah.

`GET /subscription` boleh dipanggil setiap klien ber-secret yang terikat ke aplikasi katalog, juga tanpa halaman tagihan (misalnya aplikasi dengan prasyarat, yang perlu tahu kapan harus hanya-baca). Endpoint `/invoices` tetap hanya untuk klien ber-halaman tagihan.

| Endpoint | Isi permintaan | Guna |
|---|---|---|
| `GET /subscription` | | Status, harga, masa berlaku, kuota bulan ini |
| `POST /invoices/list` | `actor_token` | 24 tagihan terbaru aplikasi ini |
| `POST /invoices` | `actor_token`, `months` (1, 3, 6, 12) | Tagihan perpanjangan, juga saat masih aktif. Dijawab 201 |
| `POST /invoices/{nomor}/payment` | `actor_token`, `return_url` | `{ "url": "..." }`, halaman bayar Midtrans |
| `POST /invoices/{nomor}/status` | `actor_token` | Periksa ulang ke Midtrans, kembalikan tagihannya |

`actor_token` adalah access token orang yang sedang memakai halaman itu: terbit untuk client yang sama, masih berlaku, dan pemiliknya punya `<kode>.billing` di organisasi itu.

```json
{ "status": "active", "ends_at": 1800000000, "grace_ends_at": 1800604800,
  "monthly_amount": 150000,
  "quota": { "credits": 10000, "starts_at": 1797321600, "ends_at": 1800000000 } }
```

| `status` | Arti |
|---|---|
| `free` | Tanpa harga atau billing mati. Semua isian lain `null` |
| `active` | Sudah dibayar sampai `ends_at` |
| `grace` | Belum dibayar, masih boleh dipakai sampai `grace_ends_at` |
| `lapsed` | Lewat masa tenggang |

`quota` adalah jatah untuk jendela bulan yang sedang berjalan. Saat `starts_at`-nya berganti, pemakaian mulai dari nol lagi. Selama masa tenggang jendela terakhir tetap dikembalikan, tanpa jatah baru. `quota` bernilai `null` bila `free`, `lapsed`, atau belum pernah dibayar. ESAS tidak menghitung pemakaian; itu tugas aplikasi Anda.

Sebuah tagihan:

```json
{ "number": "...", "status": "pending", "months": 1, "amount": 150000,
  "created_at": 1797321600, "paid_at": null,
  "lines": [{ "app": "AITOOLS", "monthly_amount": 150000 }] }
```

`status`: `pending`, `paid`, `failed`, `expired`, atau `refunded`. Tagihan gabungan beberapa aplikasi (dibuat di console) tidak muncul di sini.

`return_url` harus berada pada skema, host, dan port yang sama dengan salah satu redirect URI klien. Midtrans hanya menerima satu halaman per tagihan, jadi alamat kembali yang dipakai adalah yang dikirim saat halaman pertama kali dibuka. Kembalinya pelanggan bukan bukti bayar: panggil `/status`, lalu baca `/subscription`.

### Kesalahan API tagihan

| HTTP | `error` | Arti |
|---|---|---|
| 401 | `invalid_client` | Client atau secret salah, client publik, tanpa aplikasi katalog, atau (untuk `/invoices`) tanpa halaman tagihan |
| 401 | `invalid_actor` | `actor_token` kosong, kedaluwarsa, atau milik client lain |
| 403 | `actor_not_allowed` | Orang itu tidak boleh mengurus tagihan organisasi ini |
| 403 | `application_unavailable` | Organisasi tidak aktif, atau aplikasinya belum diaktifkan |
| 404 | `not_found` | Nomor tagihan bukan milik organisasi dan aplikasi ini |
| 422 | | Bentuk kesalahan validasi biasa: `months`, `return_url`, atau `billing` (tidak ada yang perlu dibayar, tagihan sudah tidak bisa dibayar, Midtrans belum siap) |
| 429 | | Lebih dari 600 baca langganan atau 60 permintaan lain per menit per client |
| 502 | | Midtrans tidak bisa ditanya saat `/status` |

## Kunci tanda tangan

Dibuat otomatis saat pertama dipakai dan disimpan terenkripsi dengan `APP_KEY`.

- `cargo run -- sso:rotate-key` mengganti kunci. Kunci lama tetap diumumkan sehari, sehingga token yang sudah terbit tetap sah.
- `cargo run -- sso:rotate-key --revoke-old` bila kunci lama bocor.

Bila terjadi sesuatu (akun dibajak, secret atau kunci bocor, ESAS tidak bisa diakses), ikuti [penanganan insiden](sso-incidents.md).

## Verifikasi dua langkah

Aplikasi Anda tidak perlu berubah. Kode diminta di halaman masuk ESAS, sebelum pengguna sampai ke `/oauth/authorize`.

Untuk pengelola ESAS:

- `MFA_REQUIRED_FOR_ADMINS=true` mewajibkannya bagi pemilik dan admin tenant, untuk console maupun masuk ke aplikasi. Bawaannya mati.
- Passkey terikat pada alamat di `APP_URL`. Mengganti domain membuat semua passkey yang ada tidak bisa dipakai. Di lokal, buka lewat `localhost`, bukan `127.0.0.1`.
- `cargo run -- users:reset-mfa <email>` untuk pengguna yang kehilangan authenticator **dan** kode cadangannya. Pastikan dulu identitas orangnya; token semua aplikasinya ikut dicabut.
- Rahasia authenticator dienkripsi dengan `APP_KEY`. Saat merotasi kunci, simpan yang lama di `APP_PREVIOUS_KEYS`.

## Aplikasi contoh

`examples/sso-client/server.mjs` menjalankan alur di atas tanpa paket npm: PKCE, pemeriksaan ID token, `userinfo` dan refresh, keluar, serta penerima `/backchannel-logout` dan `/events`. Daftarkan dua klien (port 4001 dan 4002), tiap-tiapnya dengan `--redirect http://localhost:4001/callback --logout-redirect http://localhost:4001/ --backchannel-logout http://localhost:4001/backchannel-logout --events-url http://localhost:4001/events` (ganti portnya), lalu:

```sh
CLIENT_ID=... CLIENT_SECRET=... PORT=4001 APP_NAME="Aplikasi A" node examples/sso-client/server.mjs
CLIENT_ID=... CLIENT_SECRET=... PORT=4002 APP_NAME="Aplikasi B" node examples/sso-client/server.mjs
```

## Peristiwa uji dan klien nonaktif

- Operator dapat mengirim peristiwa `ping` ke alamat pemberitahuan sebuah klien dari panel superadmin. Peristiwa ini tidak membawa perubahan apa pun (`{}`); aplikasi cukup menjawab 2xx. Hasil setiap pengiriman (berhasil atau gagal) tercatat dan terlihat di halaman klien.
- Klien yang dinonaktifkan operator ditolak di semua titik: otorisasi, penukaran token, userinfo, dan logout. Semua tokennya dicabut saat dinonaktifkan.
