# sso-sas-nuxt

Masuk lewat platform SSO ini dari aplikasi **Nuxt**. Perilakunya sama dengan paket `sso-sas` untuk Laravel for Rust: masuk dan keluar (OpenID Connect, PKCE), akses diperiksa ulang paling lama tiap 60 detik, tenant dan izin siap dipakai, serta logout serentak dan perubahan akun dari platform.

Syarat: Nuxt 4.7 ke atas dengan server yang berjalan (bukan `nuxt generate`), dan Node `^22.18`, `^24.11`, atau `>=26`.

## 1. Daftarkan aplikasi

Di panel superadmin, **Klien SSO**, pilih **Daftarkan klien** (atau `cargo run -- sso:client`). Ganti `aplikasi-anda.id` dengan alamat aplikasi:

| Isian | Nilai |
|---|---|
| Alamat kembali | `https://aplikasi-anda.id/auth/sso-sas/callback` |
| Alamat setelah keluar | `https://aplikasi-anda.id/` |
| Alamat logout back-channel | `https://aplikasi-anda.id/api/sso-sas/backchannel-logout` |
| Alamat pemberitahuan akun | `https://aplikasi-anda.id/api/sso-sas/events` |

Kaitkan ke aplikasi katalog agar tenant dan perannya ikut terkirim. Secret hanya tampil sekali.

## 2. Pasang

```sh
npm install sso-sas-nuxt
```

```ts
// nuxt.config.ts
export default defineNuxtConfig({
    modules: ['sso-sas-nuxt'],
})
```

## 3. Pengaturan

```sh
SSO_SAS_URL=https://sso.example.com
SSO_SAS_CLIENT_ID=<Client ID dari platform>
SSO_SAS_CLIENT_SECRET=<Client secret dari platform>
SSO_SAS_APP_URL=https://aplikasi-anda.id
SSO_SAS_SECRET=<teks acak, minimal 32 karakter: openssl rand -base64 32>
```

| Nama | Bawaan | Keterangan |
|---|---|---|
| `SSO_SAS_URL` | wajib | Alamat platform, persis `APP_URL`-nya. `https`, atau `http` hanya untuk `localhost`/`127.0.0.1` |
| `SSO_SAS_CLIENT_ID` | wajib | |
| `SSO_SAS_CLIENT_SECRET` | wajib | |
| `SSO_SAS_APP_URL` | wajib | Alamat publik aplikasi ini, termasuk subjalur bila ada. Untuk subjalur, atur juga `app.baseURL` di `nuxt.config.ts` dengan jalur yang sama |
| `SSO_SAS_SECRET` | wajib | Mengenkripsi token yang disimpan. Sama di semua instance |
| `SSO_SAS_REDIS_URL` | kosong | Kosong berarti sesi disimpan di memori |
| `SSO_SAS_CHECK_SECONDS` | 60 | 1 sampai 60 |
| `SSO_SAS_SESSION_MINUTES` | 120 | Sesi berakhir bila diam selama ini (minimal 2) |
| `SSO_SAS_HOME` | `/` | Tujuan setelah masuk bila tidak ada halaman yang ditunggu |
| `SSO_SAS_LOGOUT_REDIRECT` | `/` | Tujuan setelah keluar. Daftarkan juga di platform, dan jangan lindungi halamannya |

Dibaca saat server berjalan. `runtimeConfig.ssoSas` atau `NUXT_SSO_SAS_*` boleh menimpanya. Server berhenti saat mulai bila ada pengaturan wajib yang hilang.

Server hasil build **tidak membaca `.env`** (hanya `nuxt dev` dan `nuxt preview` yang membacanya). Di produksi, isi variabel lingkungan lewat server, Docker, atau `node --env-file=.env .output/server/index.mjs`.

Bila `SSO_SAS_APP_URL` memakai `https`, cookie diberi awalan `__Host-` dan `Secure`, sehingga subdomain lain tidak bisa menanamnya.

## 4. Hubungkan data pengguna

```ts
// server/plugins/sso.ts
export default defineNitroPlugin(() => {
    defineSsoAccount({
        // Wajib. Dipanggil tiap kali orang masuk, dan saat platform mengabarkan akunnya berubah.
        async sync(identity) {
            const user = await upsertUser(identity.sub, identity.name, identity.email) // kode Anda
            return { userId: user.id }
        },
        // Opsional.
        async suspended(sub, suspended) {},
        async deleted(sub) {},
    })
})
```

Bila fungsinya ditulis terpisah, tipenya bisa diimpor: `import type { Identity, SsoAccount, SsoContext, Tenant } from 'sso-sas-nuxt'`. `SsoAccount` adalah isi `defineSsoAccount`, dan `SsoContext` adalah hasil `requireSso`.

Cari pengguna menurut `identity.sub`, bukan email: email bisa berubah. `userId` harus teks yang tidak kosong. `suspended` dan `deleted` **harus aman dijalankan lebih dari sekali**, karena platform mengirim ulang pemberitahuan yang gagal.

## 5. Lindungi server

**Yang melindungi data adalah `requireSso` di handler server.** Middleware halaman hanya kenyamanan.

```ts
// server/api/tenants/[tenant]/reports.get.ts
export default defineEventHandler(async (event) => {
    const sso = await requireSso(event) // 401 bila tidak berhak
    const tenant = getRouterParam(event, 'tenant')!
    if (!sso.isMember(tenant)) throw createError({ statusCode: 404 })
    if (!sso.can(tenant, 'hrms.access')) throw createError({ statusCode: 403 })
    // ambil data menurut tenant dan sso.userId
})
```

| | |
|---|---|
| `requireSso(event)` | `sub`, `userId`, `name`, `email`, `emailVerified`, `tenants`, `tenant(id)`, `isMember(id)`, `isAdmin(id)`, `can(id, izin)` |
| `getSso(event)` | Sama, tetapi `null` alih-alih menolak. Masih melempar **503** bila platform (atau Redis) tidak bisa ditanya |
| `getSsoAccessToken(event)` | Token untuk memanggil platform, diperbarui lebih dulu bila hampir habis. **Jangan dikirim ke browser** |

`role` pada tenant (`owner`, `admin`, `member`) adalah peran di console platform, bukan hak di aplikasi Anda. Untuk itu pakai `isAdmin` dan `can`.

**CSRF.** Untuk `POST`, `PUT`, `PATCH`, dan `DELETE`, `requireSso` menjawab 403 kecuali permintaan datang dari aplikasi ini sendiri. Handler yang memang harus menerima asal lain menulis `requireSso(event, { crossOrigin: true })`. Handler yang tidak memakai fungsi-fungsi di atas tidak dilindungi.

## 6. Halaman

```vue
<script setup lang="ts">
definePageMeta({ middleware: 'sso' }) // tamu dikirim ke platform, lalu kembali ke sini

const { user, tenants, logout } = useSso()
</script>

<template>
    <p>{{ user?.name }}</p>
    <button @click="logout()">Keluar</button>
</template>
```

`useSso()` memberi `loggedIn`, `user`, `tenants`, `loaded`, `error`, `login(returnTo?)`, `logout()`, dan `refresh()`. `returnTo` adalah jalur di dalam aplikasi **tanpa** `app.baseURL`: untuk halaman di `/portal/laporan`, tulis `login('/laporan')`. Bila platform menolak (misalnya orang itu belum diberi akses), ia kembali ke `SSO_SAS_LOGOUT_REDIRECT?sso_error=<kode>`, terbaca di `error`.

## Rute yang ditambahkan

| Metode | Alamat |
|---|---|
| GET | `/auth/sso-sas/redirect` (menerima `?returnTo=`) |
| GET | `/auth/sso-sas/callback` |
| GET | `/auth/sso-sas/home` |
| GET | `/auth/sso-sas/session` |
| POST | `/auth/sso-sas/logout` |
| POST | `/api/sso-sas/backchannel-logout` |
| POST | `/api/sso-sas/events` |

## Lebih dari satu instance: Redis

Sesi, penanda pencabutan, dan kunci pembaruan token harus terlihat oleh semua instance.

```sh
npm install ioredis
SSO_SAS_REDIS_URL=redis://user:password@host:6379/0
```

Semua instance memakai `SSO_SAS_SECRET` yang sama. Tanpa Redis, restart server membuat semua orang harus masuk lagi. Bila `ioredis` tidak dipasang, build mencetak peringatan `"ioredis" ... could not be resolved`; itu tidak apa-apa selama Redis tidak dipakai.

## Menguji aplikasi Anda

`FakePlatform` adalah platform tiruan: server sungguhan di `127.0.0.1`.

```ts
import { fetch, setup } from '@nuxt/test-utils/e2e'
import { FakePlatform } from 'sso-sas-nuxt/testing'

const APP = 'http://localhost:3791'
const platform = await FakePlatform.start()
platform
    .person('sub-sari', 'Sari Wijaya', 'sari@example.test')
    .grant('sub-sari', [{ id: 'toko', slug: 'toko', name: 'Toko', role: 'owner', appRole: 'admin', permissions: ['hrms.access'] }])
    .approve('sub-sari') // halaman masuk tiruan langsung menyetujui

await setup({ server: true, port: 3791, env: platform.env(APP) })
```

| | |
|---|---|
| `person`, `grant`, `rename`, `suspend` | Atur orang di platform |
| `approve(sub \| null)` / `authorize(sub)` | Setujui lewat browser / ambil kode untuk callback |
| `expireAccessTokens()`, `refuseRefreshTokens()`, `goDown()` | Keadaan gagal |
| `logoutToken(sub)`, `eventToken(sub, nama, rincian)` | Kirim ke rute pemberitahuan |
| `sign`, `signWith` | Pesan yang tak akan dikirim platform |
| `userinfoCalls`, `refreshCalls`, `authorizeCalls`, `tokenRequests` | Apa yang diminta ke platform |

Dengan POST di tes, kirim header `origin: APP`, seperti browser.

## Keterbatasan yang diketahui

Platform mengulang pemberitahuan yang gagal sampai sekitar 36 menit. `account-suspended` yang gagal bisa tiba sesudah `account-restored`, sehingga aplikasi tetap menganggap akun itu ditangguhkan. Sama dengan paket Rust.

## Masalah umum

| Gejala | Jalan keluar |
|---|---|
| Orang kembali ke halaman galat di platform (`invalid_redirect_uri`) | Alamat kembali harus sama persis dengan `SSO_SAS_APP_URL` + `/auth/sso-sas/callback` |
| `sso_error=invalid_issuer`, atau pemberitahuan selalu 400 | `SSO_SAS_URL` harus sama persis dengan `APP_URL` platform. Untuk 400, periksa juga `SSO_SAS_CLIENT_ID` |
| `sso_error=invalid_state` | Halaman callback dimuat ulang, atau masuk dibiarkan lebih dari 10 menit. Coba masuk lagi. Pastikan `SSO_SAS_APP_URL` memakai nama host yang sama dengan yang dibuka orang |
| `POST` dijawab 403 | Permintaan bukan dari aplikasi ini, atau `SSO_SAS_APP_URL` tidak sama dengan alamat yang dibuka |
| Tenant kosong | Klien harus dikaitkan ke aplikasi katalog, dan tenant orang itu sudah mengaktifkannya dan memberinya akses |
| Logout di platform tidak mengakhiri sesi | Periksa alamat logout back-channel, dan pakai tombol uji pemberitahuan di halaman klien |
| Keluar sendiri, padahal akunnya baik | Beberapa instance tanpa Redis bersama, atau `SSO_SAS_SECRET` berbeda |
| Permintaan dijawab 503 | Platform (atau Redis) tidak bisa dihubungi. Orang tidak diloloskan atas dasar kepercayaan |
| 503 dan log menyebut `does not accept SSO_SAS_CLIENT_ID` | Client ID atau secret salah, atau secret sudah diganti di platform. Sesi tidak dihapus; perbaiki lalu mulai ulang |

## Server selain Nuxt

`sso-sas-nuxt/core` adalah intinya tanpa Nuxt, Nitro, atau h3: `createSso`, `loadConfig`, `memoryStore`, `redisStore`, dan pemeriksaan asal. Ia bekerja dengan nomor sesi; cookie dan rute ditulis oleh adaptor Anda. Ikuti `dist/runtime/server/` di dalam paket sebagai contoh: rute-rutenya sama, cookie tiap proses masuk diberi nama menurut `state`, dan `wasReplaced` diperiksa sebelum menghapus cookie sesi.

Server tanpa Nuxt cukup `npm install sso-sas-nuxt`: Nuxt tidak ikut terpasang.

## Mengembangkan paket ini

```sh
npm install
npx vitest run        # butuh Redis lokal (basis data 15) dan `npx playwright-core install chromium`
npm run typecheck
npm run build
```
