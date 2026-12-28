# Rancangan: `sso-sas-nuxt`

Tanggal: 2026-12-17. Status: disetujui 2026-12-17.

## Tujuan

`packages/sso-sas` membuat aplikasi Laravel for Rust bisa masuk lewat platform SSO ini dengan sedikit kode. `sso-sas-nuxt` memberi hal yang sama untuk aplikasi **Nuxt**, sebagai dukungan TypeScript tahap awal. Kerangka TypeScript lain menyusul.

Ukuran keberhasilan: developer Nuxt menambahkan modul, mengisi `.env`, menulis satu fungsi `sync`, lalu mendapat masuk, keluar, cek akses ulang, tenant dan izin, serta reaksi terhadap kabar dari platform, tanpa menulis kode protokol sendiri.

Perilaku `packages/sso-sas` adalah acuannya. Bila dokumen ini diam soal suatu perilaku, ikuti paket Rust. Protokol platform ada di `docs/sso-integration.md`.

## Sasaran

- Modul Nuxt 4 dengan server Nitro yang berjalan (preset Node). Halaman boleh SSR atau `ssr: false`.
- Perilaku setara `sso-sas`, termasuk platform tiruan untuk pengujian.
- Aman untuk lebih dari satu instance (dengan Redis).
- Panduan pemakaian: README paket, dan bagian Nuxt di halaman "Paket" panel superadmin.

## Bukan sasaran

- Express, NestJS, Next.js, atau kerangka lain (tetapi inti dibuat siap dipakai mereka).
- SPA tanpa server, `nuxt generate`, dan klien publik tanpa secret.
- Runtime edge (Cloudflare Workers dan sejenisnya).
- Terbit ke registri npm. Paket `private`, dipasang lewat path (seperti HRMS memasang `sso-sas`), atau dari hasil `npm pack` bila aplikasi dibangun di luar folder ini, misalnya di Docker. Pasang langsung dari git tidak didukung: npm tidak bisa memasang subfolder repositori.
- API akses aplikasi (`/api/tenants/{tenant}/app-access`). Paket Rust juga tidak punya.
- Perubahan protokol atau backend platform, dan paket Rust. (Halaman panel superadmin memang ditambah bagian Nuxt.)

## Gagal, walaupun "jalan"

- Cookie lama masih membuka sesuatu setelah keluar.
- Access token, refresh token, atau client secret sampai ke browser.
- Orang tetap diizinkan atas dasar kepercayaan saat platform tidak bisa dihubungi dan waktunya memeriksa.
- Refresh token yang sama dipakai dua kali karena permintaan bersamaan (platform mencabut semua token orang itu untuk aplikasi tersebut).

## Pendekatan

| | Pendekatan | Untung | Rugi |
|---|---|---|---|
| **A (dipilih)** | Modul Nuxt sendiri, inti terpisah dari adaptor | Perilaku setara paket Rust, sesi dan kunci dikendalikan sendiri, inti bisa dipakai kerangka lain | Kode paling banyak |
| B | Di atas `nuxt-auth-utils` | Akrab bagi developer Nuxt | Sedikit yang dihemat; sesinya cookie tersegel, sisanya tetap ditulis sendiri |
| C | Di atas `nuxt-oidc-auth` | Login cepat jadi | Masih beta, tidak menerima back-channel logout, pembaruan token hanya dijaga dalam satu proses |

A dipilih pengguna. (Penilaian B dan C berdasarkan `nuxt-auth-utils` 0.6.5 dan `nuxt-oidc-auth` 1.0.0-beta.13.)

## Susunan

```
packages/sso-sas-nuxt/
  src/core/      TypeScript murni, tanpa impor Nuxt/Nitro/h3
                 config, store (memori, Redis), token platform, sesi, cek akses, pemberitahuan
  src/runtime/   adaptor Nuxt: rute server, utilitas server, composable, middleware halaman
  src/testing/   platform tiruan
  src/module.ts
  playground/    aplikasi Nuxt kecil untuk mencoba dan menguji
  tests/
```

Dibangun dengan `@nuxt/module-builder`, diuji dengan Vitest dan `@nuxt/test-utils`. Token platform diperiksa dengan `jose`. Redis memakai `ioredis` sebagai dependensi opsional. Node `^22.18 || ^24.11 || >=26`, sama dengan repo ini.

## Yang dilihat developer

```ts
// nuxt.config.ts
export default defineNuxtConfig({ modules: ['sso-sas-nuxt'] })

// server/plugins/sso.ts
export default defineNitroPlugin(() => {
    defineSsoAccount({
        async sync(identity) {          // wajib: cari atau buat pengguna menurut identity.sub
            return { userId: await upsertUser(identity) }
        },
        async suspended(sub, value) {}, // opsional
        async deleted(sub) {},          // opsional
    })
})

// server/api/tenants/[tenant]/reports.get.ts
export default defineEventHandler(async (event) => {
    const sso = await requireSso(event)   // 401 bila tidak berhak
    const tenant = getRouterParam(event, 'tenant')!
    if (!sso.can(tenant, 'hrms.access')) throw createError({ statusCode: 403 })
})
```

```vue
<script setup lang="ts">
definePageMeta({ middleware: 'sso' })
const { user, tenants, login, logout } = useSso()
</script>
```

| Nama | Tempat | Isi |
|---|---|---|
| `requireSso(event)` | server | Menjalankan cek akses, mengembalikan `sub`, `userId`, `name`, `email`, `tenants`, `tenant(id)`, `isMember`, `isAdmin`, `can` |
| `getSso(event)` | server | Sama, tetapi `null` alih-alih 401 |
| `getSsoAccessToken(event)` | server | Access token, diperbarui lebih dulu bila sisa kurang dari 60 detik; `null` bila harus masuk lagi |
| `defineSsoAccount(hooks)` | server | Menghubungkan ke data pengguna aplikasi |
| `useSso()` | halaman | `loggedIn`, `user`, `tenants`, `error`, `login(returnTo?)`, `logout()`, `refresh()` |
| middleware `sso` | halaman | Mengarahkan tamu ke masuk |

Middleware halaman hanya untuk kenyamanan. **Yang melindungi data adalah `requireSso` di handler server**, dan README harus mengatakannya terang-terangan.

Bila `sync` belum didaftarkan, masuk gagal dengan galat 500 yang menjelaskan caranya. Bila `sync` melempar galat, orang tidak dimasukkan.

## Pengaturan

Nama sama dengan paket Rust, dibaca di server **saat berjalan** (bukan dibekukan saat build). `runtimeConfig.ssoSas` (`NUXT_SSO_SAS_*`) boleh menimpanya.

| Nama | Bawaan | Keterangan |
|---|---|---|
| `SSO_SAS_URL` | wajib | Alamat platform, persis `APP_URL`-nya. `https`, atau `http` untuk `localhost`/`127.0.0.1` |
| `SSO_SAS_CLIENT_ID` | wajib | |
| `SSO_SAS_CLIENT_SECRET` | wajib | |
| `SSO_SAS_APP_URL` | wajib | Alamat publik aplikasi ini, untuk `redirect_uri`. Tidak ditebak dari header `Host` |
| `SSO_SAS_SECRET` | wajib | Minimal 32 karakter; mengenkripsi token yang disimpan. Sama di semua instance |
| `SSO_SAS_REDIS_URL` | kosong | Kosong berarti simpan di memori |
| `SSO_SAS_CHECK_SECONDS` | 60 | Dibatasi 1 sampai 60 |
| `SSO_SAS_SESSION_MINUTES` | 120 | Sesi berakhir bila diam selama ini |
| `SSO_SAS_HOME` | `/` | Tujuan setelah masuk bila tidak ada halaman yang ditunggu |
| `SSO_SAS_LOGOUT_REDIRECT` | `/` | Tujuan setelah keluar; daftarkan juga di platform |

Pengaturan wajib yang hilang atau alamat non-https menghentikan server saat mulai, dengan pesan yang menyebut namanya.

## Rute yang ditambahkan modul

Sama dengan paket Rust, sehingga tabel pendaftaran klien di panel tidak berubah.

| Metode | Alamat |
|---|---|
| GET | `/auth/sso-sas/redirect` (menerima `?returnTo=`) |
| GET | `/auth/sso-sas/callback` |
| GET | `/auth/sso-sas/home` |
| GET | `/auth/sso-sas/session` (dipakai `useSso`, tanpa token) |
| POST | `/auth/sso-sas/logout` |
| POST | `/api/sso-sas/backchannel-logout` |
| POST | `/api/sso-sas/events` |

## Perilaku

### Sesi

Cookie hanya berisi nomor sesi acak (256 bit), `HttpOnly`, `SameSite=Lax`, `Secure` pada https, `Path=/`, tanpa `Max-Age`. Semua data ada di server: `sub`, `userId`, nama, email, tenant, waktu masuk, waktu cek terakhir, dan token terenkripsi (AES-256-GCM, kunci diturunkan dari `SSO_SAS_SECRET`). Masa berlaku diperpanjang tiap cek akses, sehingga sesi habis setelah diam `SSO_SAS_SESSION_MINUTES`. Karena cek terjadi paling sering sekali per selang, ketelitiannya sebesar selang itu.

### Masuk

1. `redirect` membuat `state` dan `code_verifier` (PKCE `S256`), menyimpannya di server selama 10 menit, terikat pada cookie sementara browser itu. Scope `openid profile email`.
2. `callback` menolak bila `state` tidak cocok atau sudah dipakai, atau `iss` bukan platform.
3. Kode ditukar dengan token (secret dikirim dari server), identitas diambil dari `userinfo`, `sync` dipanggil.
4. Nomor sesi **baru** dibuat, lalu orang dikirim ke `returnTo` atau `SSO_SAS_HOME`.

`returnTo` hanya diterima bila berupa jalur di aplikasi ini (diawali satu `/`, bukan `//` atau `/\`). Penolakan dari platform (`access_denied` dan lainnya) mengirim orang ke `SSO_SAS_LOGOUT_REDIRECT?sso_error=<kode>`, yang dibaca `useSso().error`. Halaman tujuan itu tidak boleh dilindungi, agar tidak berputar.

### Cek akses (dijalankan `requireSso`, `getSso`, rute `session`, dan `getSsoAccessToken`)

1. Sesi tidak ada, atau orang itu dicabut pada atau setelah waktu masuknya: akhiri.
2. Belum waktunya (kurang dari selang, dan tidak ada tanda berubah dari platform): pakai data tersimpan.
3. Waktunya: ambil kunci per sesi (berlaku 20 detik, ditunggu paling lama 10 detik), baca ulang, lalu:
   - perbarui token bila habis dalam 5 detik;
   - panggil `userinfo`; bila 401/403, perbarui token sekali dan coba lagi;
   - `sub` harus sama; simpan tenant, nama, email;
   - bila platform menandai akun berubah, panggil `sync`.
4. Refresh token ditolak, atau `userinfo` tetap menolak: akhiri sesi.
5. Platform tidak bisa dihubungi atau menjawab 5xx, atau kunci tidak didapat: jawab **503**, sesi tidak dihapus.

Token baru disimpan segera, sebelum dipakai. "Akhiri" berarti hapus data sesi dan cookie; `requireSso` menjawab 401, dan middleware halaman mengarahkan ke `redirect` (navigasi eksternal). Saat SSR, cookie dari permintaan browser harus ikut diteruskan ke rute `session`.

### Perlindungan CSRF

Di Rust, kerangka sudah menolak permintaan lintas situs. Nitro tidak, jadi modul melakukannya: untuk `POST`, `PUT`, `PATCH`, dan `DELETE`, `requireSso` menjawab **403** (dan `getSso` serta `getSsoAccessToken` mengembalikan `null`) kecuali permintaan membawa `Sec-Fetch-Site: same-origin` atau `Origin` yang sama dengan `SSO_SAS_APP_URL`. Handler yang memang harus menerima asal lain menulis `requireSso(event, { crossOrigin: true })`. `SameSite=Lax` saja tidak cukup, karena subdomain lain di domain yang sama masih dianggap satu situs. Handler yang tidak memakai fungsi-fungsi ini tidak dilindungi modul.

### Keluar

`POST /auth/sso-sas/logout` memakai pemeriksaan asal yang sama, mengambil kunci sesi yang sama (agar cek yang sedang berjalan tidak menghidupkan lagi sesinya), menghapus sesi, lalu mengirim orang ke `{platform}/oauth/logout` dengan `client_id` dan `post_logout_redirect_uri`.

### Pemberitahuan

Pemeriksaan token sama dengan paket Rust: hanya RS256, `kid` dari `/.well-known/jwks.json` (disimpan 5 menit, `kid` tak dikenal diambil ulang paling sering sekali per 10 detik), `iss` = platform, `aud` = client, `iat` tidak lebih tua dari 15 menit, selisih jam 60 detik. Harus punya `sub`, `jti`, `events`. Yang ditolak dijawab 400 `{"err":"invalid_request","description":"..."}`. Logout diterima dijawab 200, event dijawab 202.

| Kejadian | Tindakan |
|---|---|
| back-channel logout | cabut semua sesi `sub` |
| `account-updated` | tandai berubah |
| `account-suspended` | cabut sesi, `suspended(sub, true)` |
| `account-restored` | `suspended(sub, false)` |
| `account-deleted` | cabut sesi, `deleted(sub)` |
| `access-changed` | `tenants` kosong: cabut sesi; selain itu tandai berubah |
| `ping` dan yang tak dikenal | terima, abaikan |

Jenis dibaca dari akhiran `:event:<jenis>`. `jti` yang sudah diproses diabaikan selama 1 hari. Penanda cabut dan berubah disimpan 7 hari (lebih lama dari sesi diam mana pun dengan bawaan; bila `SSO_SAS_SESSION_MINUTES` lebih panjang, penanda ikut sepanjang itu).

Platform membuat `jti` baru pada setiap percobaan kirim, jadi kiriman ulang diproses lagi: `suspended` dan `deleted` **harus aman dijalankan berulang**, dan README mengatakannya.

**Keterbatasan yang diketahui, sama dengan `sso-sas`:** platform mencoba ulang sampai sekitar 36 menit. `account-suspended` yang gagal terkirim bisa tiba sesudah `account-restored`, sehingga aplikasi tetap menganggap akun itu ditangguhkan. Memperbaikinya berarti mengubah platform, di luar lingkup ini.

### Penyimpanan

Satu antarmuka kecil: `get`, `set` (dengan masa berlaku), `add` (hanya bila belum ada, atomik), `delete`, `deleteIf` (hapus bila nilainya cocok, untuk melepas kunci). Dua pelaksana:

- **Memori:** satu proses saja. Restart membuat semua orang harus masuk lagi. Saat produksi, server menulis peringatan.
- **Redis:** untuk lebih dari satu instance. Kunci diberi awalan `sso_sas:{client_id}:`.

## Sengaja berbeda dari `sso-sas`

- `iss` pada callback diperiksa, seperti diminta `docs/sso-integration.md`.
- `getSsoAccessToken` menjalankan cek akses dulu.
- Keluar memakai kunci sesi.
- Sesi dikelola paket sendiri, karena Nuxt tidak punya sesi dan guard bawaan. `sync` mengembalikan `userId`, bukan model pengguna.

## Pengujian

`sso-sas-nuxt/testing` mengekspor `FakePlatform`: server HTTP sungguhan di `127.0.0.1` (port acak) yang menjawab token, `userinfo`, dan kunci. Kemampuannya sama dengan yang di Rust: `person`, `grant`, `rename`, `suspend`, `authorize`, `expireAccessTokens`, `refuseRefreshTokens`, `goDown`, `logoutToken`, `eventToken`, `sign`, `signWith`, `userinfoCalls`, `refreshCalls`, serta `env()` dan `stop()`.

- Tes inti (cepat, penyimpanan memori, jam yang bisa dimajukan): padankan setiap tes di `packages/sso-sas/tests/`, ditambah `iss`, keluar saat cek berjalan, dan penolakan CSRF.
- Tes penyimpanan Redis terhadap Redis sungguhan, termasuk dua permintaan bersamaan dari dua instance yang hanya memperbarui token sekali. Data tes dihapus sesudahnya.
- Tes ujung ke ujung pada `playground`: masuk, halaman terlindung saat SSR dan navigasi klien, keluar, logout dari platform.
- Sekali uji terhadap platform sungguhan secara lokal (`SSO-AUTH`): daftarkan klien untuk `playground`, masuk, ubah akses, keluar. Klien dan basis data uji dihapus sesudahnya.

## Selesai bila

- Semua tes di atas lulus, dan `tsc` tanpa galat.
- Paket bisa dipasang lewat path ke aplikasi Nuxt baru di luar folder paket, lalu build produksinya jalan.
- README dan bagian Nuxt di panel superadmin (pola dan komponen yang sama dengan halaman sekarang) menjelaskan pendaftaran klien, pemasangan, `.env`, `sync`, perlindungan rute, pengujian, Redis, dan masalah umum.

## Diserahkan ke pembangun

Nama berkas dan fungsi di dalam, bentuk antarmuka internal, API server Nitro/h3 mana yang dipakai (ikuti yang dianjurkan versi Nuxt terpasang), cara membuat `dist` tersedia bagi pemasangan lewat path, dan tata letak bagian panduan di panel.
