# sso-sas-nuxt Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Modul Nuxt `sso-sas-nuxt` yang memberi aplikasi Nuxt perilaku SSO yang sama dengan paket Rust `sso-sas`.

**Architecture:** Inti TypeScript tanpa impor Nuxt (konfigurasi, penyimpanan, masuk, cek akses, pemberitahuan) yang bekerja dengan nomor sesi, bukan cookie. Adaptor Nuxt tipis di atasnya menangani cookie, CSRF, rute, composable, dan middleware. Platform tiruan berupa server HTTP sungguhan menguji keduanya.

**Tech Stack:** Nuxt `^4.7.0`, `@nuxt/kit`, `@nuxt/module-builder` `^1.0.4`, TypeScript `^5.9.3`, `jose` `^6`, `ioredis` `^5` (opsional), Vitest `^5`, `@nuxt/test-utils` `^4.5`, `playwright-core`.

**Spec:** `docs/superpowers/specs/2026-12-17-sso-sas-nuxt-design.md`. Acuan perilaku: `packages/sso-sas/` dan `docs/sso-integration.md`.

## Global Constraints

- Semua jalur berkas relatif terhadap `SSO-AUTH/packages/sso-sas-nuxt/`, kecuali ditulis lain.
- `SSO-AUTH` bukan repositori git. Jangan `git init`. Langkah "Checkpoint" menggantikan commit: jalankan tes tugas itu dan `npx tsc --noEmit`.
- Sebelum menulis, periksa bahwa tidak ada sesi lain yang sedang mengubah berkas yang sama (proses dan waktu ubah berkas).
- Jalankan hanya berkas tes yang relevan, jangan seluruh suite repo.
- Data tes (kunci Redis, basis data, role) dihapus sesudahnya, dan dibuktikan sudah bersih.
- Node `^22.18 || ^24.11 || >=26`. Paket `private: true`.
- `src/runtime/core/` tidak mengimpor Nuxt, Nitro, h3, atau Vue.
- Nama pengaturan, nama rute, dan nama fungsi publik persis seperti di spec.
- Token dan client secret tidak pernah masuk respons ke browser, log, atau `runtimeConfig.public`.
- Pesan galat untuk developer dalam bahasa Inggris; README dan panel dalam bahasa Indonesia.

## Review Focus

1. Aplikasi di bawah subjalur (`SSO_SAS_APP_URL=https://x.test/app`): `redirect_uri`, `returnTo`, dan tujuan keluar tetap membawa `/app`. (Tugas 1, 4)
2. Platform diam atau menjawab 200 berisi HTML: 503 dalam batas waktu, sesi tidak dihapus, kunci dilepas. (Tugas 5)
3. Redis mati: permintaan dijawab 503, orang tidak pernah diloloskan. (Tugas 5)
4. `SSO_SAS_SECRET` diganti saat sesi masih hidup: diminta masuk lagi, bukan galat 500. (Tugas 5)
5. Dua tab memulai masuk, atau halaman callback dimuat ulang: kedua tab bisa selesai; muat ulang ditolak tanpa merusak sesi yang sudah ada. (Tugas 4)

## Struktur berkas

| Berkas | Tanggung jawab |
|---|---|
| `src/module.ts` | Daftarkan rute, auto-import, middleware, plugin, `runtimeConfig.ssoSas` |
| `src/runtime/core/{types,config,origin}.ts` | Tipe publik, pengaturan, pemeriksaan asal dan `returnTo` |
| `src/runtime/core/store/{types,memory,redis}.ts` | Penyimpanan |
| `src/runtime/core/{crypto,platform,grants,lock}.ts` | Enkripsi, panggilan HTTP ke platform, data sesi dan penanda, kunci |
| `src/runtime/core/{sso,sign-in,standing}.ts` | `createSso`, masuk dan keluar, cek akses |
| `src/runtime/core/{jwt,notices}.ts` | Verifikasi token dan pemberitahuan |
| `src/runtime/testing/index.ts` | `FakePlatform`, diekspor sebagai `sso-sas-nuxt/testing` |
| `src/runtime/server/{utils,plugins,routes}/` | Adaptor Nitro |
| `src/runtime/app/{composables,middleware,plugins}/` | Adaptor halaman |
| `playground/`, `test/` | Aplikasi contoh dan tes |

Spec menggambar `src/core` dan `src/testing`; keduanya diletakkan di bawah `src/runtime/` karena module-builder hanya membangun `module.ts` dan `runtime/`.

---

### Task 1: Kerangka paket, tipe, pengaturan, dan pemeriksaan asal

**Files:**
- Create: `package.json`, `tsconfig.json`, `.gitignore`, `vitest.config.ts`, `src/module.ts` (kosong dulu), `src/runtime/core/{types,config,origin}.ts`
- Test: `test/config.test.ts`, `test/origin.test.ts`

**Interfaces — Produces:**

```ts
// types.ts
interface Tenant { id: string; slug: string|null; name: string|null; role: string; appRole: string|null; permissions: string[] }
interface Identity { sub: string; name: string|null; email: string|null; emailVerified: boolean; tenants: Tenant[] }
interface SsoAccount {
  sync(identity: Identity): Promise<{ userId: string }>
  suspended?(sub: string, suspended: boolean): Promise<void>
  deleted?(sub: string): Promise<void>
}
interface Session { sub: string; userId: string; name: string|null; email: string|null; emailVerified: boolean; tenants: Tenant[]; signedInAt: number /* detik */ }
class SsoError extends Error { constructor(public status: number, message: string) }

// config.ts
interface SsoConfig { url: string; clientId: string; clientSecret: string; appUrl: string; secret: string; redisUrl: string|null; checkSeconds: number; sessionMinutes: number; home: string; logoutRedirect: string }
function loadConfig(env: Record<string, string|undefined>, overrides?: Record<string, unknown>): SsoConfig
function appLink(config: SsoConfig, path: string): string   // URL absolut; URL yang sudah absolut dibiarkan

// origin.ts
function safeReturnTo(value: unknown): string|null
function isAllowedOrigin(method: string, headers: { origin?: string; secFetchSite?: string }, appUrl: string): boolean
```

`url` dan `appUrl` disimpan tanpa garis miring akhir. Kunci `overrides` adalah nama properti `SsoConfig`; nilai kosong diabaikan, nilai lain diubah dengan `String()` (env `NUXT_*` bisa berupa angka).

- [ ] **Step 1:** Buat `package.json`: `name: "sso-sas-nuxt"`, `private: true`, `type: "module"`, `exports` `.` → `dist/module.mjs` dan `./testing` → `dist/runtime/testing/index.js`, `files: ["dist"]`, script `build` (`nuxt-module-build build`), `prepack`, `test` (`vitest run`), `typecheck` (`tsc --noEmit`). `ioredis` sebagai `peerDependencies` opsional. Jalankan `npm install`.
- [ ] **Step 2:** Tulis tes yang gagal.

```ts
const env = { SSO_SAS_URL: 'https://sso.test/', SSO_SAS_CLIENT_ID: 'c', SSO_SAS_CLIENT_SECRET: 's', SSO_SAS_APP_URL: 'https://x.test/app/', SSO_SAS_SECRET: 'k'.repeat(32) }

it('has the defaults of the spec', () => expect(loadConfig(env)).toMatchObject({ url: 'https://sso.test', appUrl: 'https://x.test/app', redisUrl: null, checkSeconds: 60, sessionMinutes: 120, home: '/', logoutRedirect: '/' }))
it.each(['SSO_SAS_URL','SSO_SAS_CLIENT_ID','SSO_SAS_CLIENT_SECRET','SSO_SAS_APP_URL','SSO_SAS_SECRET'])('names the missing %s', (k) => expect(() => loadConfig({ ...env, [k]: undefined })).toThrow(k))
it('refuses plain http except localhost', () => {
  expect(() => loadConfig({ ...env, SSO_SAS_URL: 'http://sso.test' })).toThrow('https')
  expect(() => loadConfig({ ...env, SSO_SAS_URL: 'http://localhost.evil.test' })).toThrow('https')
  expect(loadConfig({ ...env, SSO_SAS_URL: 'http://127.0.0.1:8000' }).url).toBe('http://127.0.0.1:8000')
})
it('refuses a secret shorter than 32 characters', ...)        // throws SSO_SAS_SECRET
it('clamps the check interval to 1..60', ...)                  // '0' → 1, '600' → 60
it('refuses a session shorter than 2 minutes', ...)            // '1' throws SSO_SAS_SESSION_MINUTES
it('lets overrides win, numbers included', () => expect(loadConfig(env, { clientSecret: 12345 }).clientSecret).toBe('12345'))
it('keeps the sub-path in links', () => expect(appLink(loadConfig(env), '/auth/sso-sas/callback')).toBe('https://x.test/app/auth/sso-sas/callback'))

// origin.test.ts
it.each(['//evil.test', '/\\evil.test', 'https://evil.test', '/a\tb', '/a\nb', 'dashboard', '', 5])('refuses returnTo %j', (v) => expect(safeReturnTo(v)).toBeNull())
it('keeps a path with a query', () => expect(safeReturnTo('/a?b=1#c')).toBe('/a?b=1#c'))
it('allows safe methods from anywhere', ...)                                   // GET, HEAD, OPTIONS → true
it('allows an unsafe method only from this application', () => {
  expect(isAllowedOrigin('POST', { secFetchSite: 'same-origin' }, 'https://x.test/app')).toBe(true)
  expect(isAllowedOrigin('POST', { origin: 'https://x.test' }, 'https://x.test/app')).toBe(true)
  expect(isAllowedOrigin('POST', { origin: 'https://other.x.test', secFetchSite: 'same-site' }, 'https://x.test')).toBe(false)
  expect(isAllowedOrigin('DELETE', {}, 'https://x.test')).toBe(false)
})
```

- [ ] **Step 3:** Run `npx vitest run test/config.test.ts test/origin.test.ts`. Expected: FAIL.
- [ ] **Step 4:** Implementasikan. Pesan https: `SSO_SAS_URL must be an https address.`; host lokal dicocokkan lewat `new URL().hostname`, bukan awalan teks.
- [ ] **Step 5:** Run perintah yang sama. Expected: PASS. Checkpoint.

---

### Task 2: Penyimpanan

**Files:**
- Create: `src/runtime/core/store/{types,memory,redis}.ts`
- Test: `test/store.test.ts`

**Interfaces — Produces:**

```ts
interface SsoStore {
  get(key: string): Promise<string|null>
  set(key: string, value: string, ttlSeconds: number): Promise<void>
  add(key: string, value: string, ttlSeconds: number): Promise<boolean>   // atomik, hanya bila belum ada
  delete(key: string): Promise<void>
  deleteIf(key: string, value: string): Promise<void>
  close(): Promise<void>
}
function memoryStore(options?: { now?: () => number /* ms */ }): SsoStore
function redisStore(url: string, prefix: string): SsoStore
```

Redis: `add` = `SET NX EX`, `deleteIf` = skrip Lua, `maxRetriesPerRequest: 1` dan `commandTimeout: 2000` agar Redis mati cepat jadi galat. Kegagalan Redis dilempar sebagai `SsoError(503, ...)`. `ioredis` diimpor hanya bila `redisStore` dipakai.

- [ ] **Step 1:** Tulis satu rangkaian tes yang dijalankan untuk kedua pelaksana (Redis: `redis://127.0.0.1:6379/15`, awalan acak `sso_sas_test:<uuid>:`).

```ts
it('returns what was set and nothing for an unknown key', ...)
it('adds only once', async () => { expect(await s.add('k','1',60)).toBe(true); expect(await s.add('k','2',60)).toBe(false); expect(await s.get('k')).toBe('1') })
it('forgets after the ttl', ...)          // memory: jam dimajukan 61 s; redis: ttl 1, tunggu 1100 ms
it('deletes only the matching value', ...) // deleteIf salah → tetap ada; benar → null
it('lets one of twenty concurrent adds win', ...)
// redis saja:
it('reports an unreachable server as 503', async () => await expect(redisStore('redis://127.0.0.1:1', 'x:').get('k')).rejects.toMatchObject({ status: 503 }))
```

`afterAll` menghapus semua kunci berawalan itu.

- [ ] **Step 2:** Run `npx vitest run test/store.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implementasikan kedua pelaksana.
- [ ] **Step 4:** Run tes. Expected: PASS. Lalu `redis-cli -n 15 --scan --pattern 'sso_sas_test:*'` tidak mengeluarkan apa pun. Checkpoint.

---

### Task 3: Platform tiruan

**Files:**
- Create: `src/runtime/testing/index.ts`
- Test: `test/fake-platform.test.ts`
- Rujukan: `packages/sso-sas/src/testing.rs`

**Interfaces — Consumes:** `Tenant`. **Produces:**

```ts
class FakePlatform {
  static start(options?: { now?: () => number /* ms */ }): Promise<FakePlatform>
  readonly url: string                      // http://127.0.0.1:<port>
  readonly clientId: 'client-under-test'
  readonly clientSecret: 'secret-under-test'
  env(appUrl?: string): Record<string, string>   // lima pengaturan wajib; bawaan appUrl http://localhost:3000
  person(sub: string, name: string, email: string): this
  grant(sub: string, tenants: Tenant[]): this    // dikirim sebagai app_role di kawat
  rename(sub: string, name: string): this
  suspend(sub: string): this
  authorize(sub: string): string
  expireAccessTokens(): void
  refuseRefreshTokens(): void
  goDown(): void
  logoutToken(sub: string): Promise<string>
  eventToken(sub: string, event: string, details?: object): Promise<string>   // urn:sas:event:<event>
  sign(claims: object): Promise<string>                                        // kid 'test-key'
  signWith(header: object, claims: object): Promise<string>                    // selalu tanda tangan RSA
  userinfoCalls: number
  refreshCalls: number
  tokenRequests: URLSearchParams[]
  stop(): Promise<void>
}
```

Endpoint: `POST /api/oauth/token`, `GET /api/oauth/userinfo`, `GET /.well-known/jwks.json`. Perilaku (kode sekali pakai, refresh token sekali pakai, 503 saat `goDown`, 401 untuk yang ditangguhkan, `expires_in` 900) sama dengan `testing.rs`. Kunci RSA dibuat saat `start`.

- [ ] **Step 1:** Tes yang gagal: `it('hands out tokens for a code once')` (kedua kalinya 400 `invalid_grant`), `it('rotates the refresh token')`, `it('answers userinfo with tenants as the platform names them')` (`app_role`), `it('signs logout tokens that verify against its jwks')` (verifikasi dengan `jose.createRemoteJWKSet` + `jwtVerify`), `it('answers 503 once it is down')`.
- [ ] **Step 2:** Run `npx vitest run test/fake-platform.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implementasikan dengan `node:http` dan `node:crypto`; tanpa impor Nuxt.
- [ ] **Step 4:** Run tes. Expected: PASS. Checkpoint.

---

### Task 4: Masuk dan keluar

**Files:**
- Create: `src/runtime/core/{crypto,platform,grants,lock,sso,sign-in}.ts`, `test/helpers.ts`
- Test: `test/sign-in.test.ts`
- Rujukan: `packages/sso-sas/src/{sign_in,state}.rs`, `tests/sign_in.rs`

**Interfaces — Consumes:** Task 1–3. **Produces:**

```ts
function createSso(options: {
  config: SsoConfig; store: SsoStore; account: () => SsoAccount|undefined
  now?: () => number; fetch?: typeof fetch; timeoutMs?: number /* 5000 */; logger?: Pick<Console, 'warn'>
}): Sso

interface Sso {
  beginSignIn(returnTo?: unknown, browserId?: string): Promise<{ browserId: string; url: string }>
  completeSignIn(browserId: string|undefined, query: Record<string, string|undefined>): Promise<{ sessionId: string|null; redirectTo: string }>
  check(sessionId: string|undefined): Promise<Session|null>                  // Task 5
  accessToken(sessionId: string|undefined): Promise<string|null>             // Task 5
  signOut(sessionId: string|undefined): Promise<string /* URL keluar platform */>
  backchannelLogout(token: string|undefined): Promise<NoticeResult>          // Task 6
  event(token: string|undefined): Promise<NoticeResult>                      // Task 6
}
type NoticeResult = { status: 200|202 } | { status: 400; body: { err: 'invalid_request'; description: string } }

// lock.ts — TTL 20 s, ditunggu 10 s, gagal → SsoError(503)
function withLock<T>(store: SsoStore, key: string, run: () => Promise<T>): Promise<T>

// test/helpers.ts
function world(env?: Record<string,string>): Promise<{
  platform: FakePlatform; sso: Sso; store: SsoStore; users: Map<string, Identity>; hooks: string[]
  travel(seconds: number): void; signIn(sub?: string): Promise<string>; stop(): Promise<void>
}>
```

Kunci penyimpanan: `login:{browserId}:{state}` (600 s), `grant:{sessionId}`, `revoked:{sub}`, `changed:{sub}`, `seen:{jti}`, `lock:{sessionId}`. `browserId` yang sudah ada dipakai ulang, sehingga dua tab sama-sama bisa selesai. Nomor acak: 32 byte, base64url. Token disegel AES-256-GCM dengan kunci `scrypt`/`HKDF` dari `secret`.

`world()` memakai satu jam untuk inti, penyimpanan, dan platform tiruan; pengguna awalnya `sub-sari` (Sari Wijaya, `sari@example.test`, tenant `toko-sari` berperan `owner`, izin `demo.access`), seperti `tests/common/mod.rs`.

Penolakan callback mengembalikan `sessionId: null` dan `appLink(logoutRedirect)` + `sso_error`: kode dari platform bila cocok `/^[a-z_]{1,64}$/` (selain itu `error`), `invalid_state`, `invalid_issuer`, atau `invalid_grant`. Parameter `error` diperiksa sebelum `state`. Platform 5xx atau tak terjangkau: `SsoError(503)`.

- [ ] **Step 1:** Tes yang gagal. Padankan `tests/sign_in.rs`, lalu:

```ts
it('sends people to the platform with PKCE and state')        // path /oauth/authorize; response_type=code; S256; scope memuat openid; redirect_uri berakhiran /auth/sso-sas/callback
it('exchanges the code with the matching verifier and secret') // sha256(tokenRequests[0].code_verifier) === code_challenge
it('signs in, syncs the account and returns to the page')     // redirectTo === 'http://localhost:3000/dashboard'; users.has('sub-sari')
it('goes to SSO_SAS_HOME when returnTo is unsafe')            // '//evil.test'
it('refuses a wrong state, a used state and a wrong issuer')  // sso_error=invalid_state / invalid_issuer; sessionId null; tokenRequests tidak bertambah
it('passes on the reason when the platform refuses')          // sso_error=access_denied
it('lets both of two tabs finish')
it('leaves the first session alone when the callback is loaded again')  // store masih punya grant pertama
it('does not sign in when sync throws')                       // melempar; tidak ada kunci grant:*
it('fails with 500 and says how when no account is registered') // pesan memuat 'defineSsoAccount'
it('gives a new session id on every sign-in')
it('ends the session and goes through the platform on sign-out') // /oauth/logout, client_id, post_logout_redirect_uri absolut; grant hilang
it('keeps the sub-path of the application in every address')  // SSO_SAS_APP_URL=https://x.test/app
```

- [ ] **Step 2:** Run `npx vitest run test/sign-in.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implementasikan. `signOut` menghapus grant di dalam `withLock('lock:{sessionId}')`.
- [ ] **Step 4:** Run tes. Expected: PASS. Checkpoint.

---

### Task 5: Cek akses dan access token

**Files:**
- Create: `src/runtime/core/standing.ts`
- Modify: `src/runtime/core/sso.ts`, `src/runtime/core/types.ts` (tambah `contextOf`)
- Test: `test/checks.test.ts`, `test/access-token.test.ts`, `test/two-instances.test.ts`
- Rujukan: `packages/sso-sas/src/verify.rs`, `tests/{checks,access_token}.rs`

**Interfaces — Produces:**

```ts
interface SsoContext extends Session {
  tenant(id: string): Tenant|undefined; isMember(id: string): boolean
  isAdmin(id: string): boolean; can(id: string, permission: string): boolean
}
function contextOf(session: Session): SsoContext
```

`check`: `null` berarti sesi berakhir (grant sudah dihapus); `SsoError(503)` berarti tidak bisa dipastikan (grant disimpan). Urutannya persis "Cek akses" di spec. Grant disimpan dengan TTL `sessionMinutes * 60`. `accessToken` menjalankan `check` dulu, lalu di bawah kunci memperbarui bila sisa ≤ 60 s. Setiap panggilan HTTP memakai `AbortSignal.timeout(timeoutMs)`.

- [ ] **Step 1:** Tes yang gagal. Padankan semua tes di `checks.rs` dan `access_token.rs` (nama dan asersi yang sama, `travel` menggantikan `app.travel`, `null` menggantikan redirect, 503 sebagai `status`). Tambahan:

```ts
it('gives up after the timeout when the platform hangs', ...)    // fetch yang tak pernah selesai, timeoutMs 50 → 503; setelah fetch normal, check berhasil (sesi utuh, kunci lepas)
it('treats a 200 that is not JSON as unreachable', ...)          // userinfo dan token mengembalikan '<html>' → 503
it('asks for a new sign-in after the secret changed', ...)       // createSso kedua, secret lain, store sama, lewati 870 s → check null, bukan throw
it('never lets anyone in when the store is down', ...)           // store.get melempar SsoError(503) → check reject 503
it('ends a session that was idle longer than SSO_SAS_SESSION_MINUTES', ...)  // travel(121*60) → null
it('does not hand out a token to someone signed out everywhere', ...)        // penanda revoked → accessToken null
it('knows tenants, admins and permissions')                      // contextOf

// two-instances.test.ts — dua createSso, dua redisStore berawalan sama
it('renews once when two instances check at the same moment', ...)  // Promise.all → refreshCalls === 1, keduanya berhasil
it('does not bring back a session signed out during a check', ...)  // check di A ditahan di userinfo, signOut di B → check berikutnya null
```

- [ ] **Step 2:** Run `npx vitest run test/checks.test.ts test/access-token.test.ts test/two-instances.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implementasikan. Token baru disimpan segera setelah diterima, sebelum `userinfo`.
- [ ] **Step 4:** Run tes. Expected: PASS, dan Redis bersih seperti Task 2. Checkpoint.

---

### Task 6: Pemberitahuan dari platform

**Files:**
- Create: `src/runtime/core/{jwt,notices}.ts`
- Modify: `src/runtime/core/sso.ts`
- Test: `test/notices.test.ts`
- Rujukan: `packages/sso-sas/src/{jwt,notices}.rs`, `tests/notices.rs`

**Interfaces — Produces:** `Sso.backchannelLogout`, `Sso.event` (tanda tangan di Task 4).

Aturan verifikasi: header `alg` = `RS256` dan ada `kid`; kunci dari `createRemoteJWKSet` (`cacheMaxAge` 300000, `cooldownDuration` 10000); `iss` tanpa garis miring akhir = `url`; `aud` memuat `clientId`; `iat` antara `now-900` dan `now+60`; `exp` bila ada ≥ `now-60`; `typ` tidak diperiksa (sama dengan paket Rust). Jam diambil dari `now`. **Gagal mengambil JWKS adalah 503, bukan 400.** Penanda `revoked`/`changed` disimpan `max(7 hari, sessionMinutes)`.

- [ ] **Step 1:** Tes yang gagal. Padankan semua tes di `notices.rs` (logout semua sesi, satu orang saja, kiriman ulang token yang sama, delapan jenis token palsu → 400, suspend/restore, delete, updated langsung diambil ulang dan hanya sekali, access-changed, jenis tak dikenal → 202). Tambahan:

```ts
it('answers 503, not 400, when the keys cannot be fetched', ...)
it('calls suspended again for a second delivery with a new jti', ...)  // hooks memuat dua entri
it('works for an application without the optional hooks', ...)
```

- [ ] **Step 2:** Run `npx vitest run test/notices.test.ts`. Expected: FAIL.
- [ ] **Step 3:** Implementasikan. `seen:{jti}` memakai `add` (86400 s) sebelum menjalankan tindakan.
- [ ] **Step 4:** Run tes. Expected: PASS. Checkpoint.

---

### Task 7: Adaptor server Nuxt

**Files:**
- Modify: `src/module.ts`
- Create: `src/runtime/server/utils/sso.ts`, `src/runtime/server/plugins/boot.ts`, `src/runtime/server/routes/{redirect,callback,home,session,logout,backchannel-logout,events}.ts`
- Create: `playground/{nuxt.config.ts,app/app.vue,server/plugins/sso.ts,server/api/me.get.ts,server/api/items.post.ts,server/api/open.post.ts,server/api/token.get.ts}`
- Test: `test/e2e/server.test.ts`

**Interfaces — Consumes:** `createSso`, `contextOf`, `loadConfig`, store, `safeReturnTo`, `isAllowedOrigin`. **Produces** (auto-import di Nitro):

```ts
type SsoEvent = H3Event | import('nuxt/server').RequestEvent
function defineSsoAccount(hooks: SsoAccount): void
function requireSso(event: SsoEvent, options?: { crossOrigin?: boolean }): Promise<SsoContext>   // 401, 403, 503
function getSso(event: SsoEvent, options?: { crossOrigin?: boolean }): Promise<SsoContext|null>   // 503 tetap dilempar
function getSsoAccessToken(event: SsoEvent, options?: { crossOrigin?: boolean }): Promise<string|null>
// GET /auth/sso-sas/session
type SessionResponse = { loggedIn: boolean; user: { sub: string; userId: string; name: string|null; email: string|null }|null; tenants: Tenant[] }
```

- Adaptor memakai helper `h3` (bukan `nuxt/server`), karena itu bekerja dengan handler `defineEventHandler` maupun `defineHandler`.
- Cookie: `sso_sas_{8 karakter pertama clientId}` dan `..._login` (`Max-Age` 600); atribut seperti spec, `Secure` bila `appUrl` https. Nama per klien karena cookie `localhost` dibagi semua port.
- Satu instance `Sso` dibuat saat pertama dipakai; `redisUrl` menentukan store, awalan `sso_sas:{clientId}:`. Memori di produksi: `console.warn` sekali.
- `boot.ts` memanggil `loadConfig` saat server mulai, kecuali `import.meta.prerender`.
- `runtimeConfig.ssoSas` berisi kesepuluh properti `SsoConfig` dengan nilai `''`.
- Rute `session` dan `callback` memakai `Cache-Control: no-store`. `SsoError` diubah menjadi `createError` dengan status yang sama.
- `home` mengarahkan ke `appLink(config.home)`. `events` membaca badan mentah; `backchannel-logout` membaca form `logout_token`.

- [ ] **Step 1:** Tulis playground: `sync` menyimpan ke `Map` dan mengembalikan `{ userId: 'u-' + sub }`; `me.get` dan `items.post` memakai `requireSso`; `open.post` memakai `{ crossOrigin: true }` dan `defineHandler` dari `nuxt/server`; `token.get` mengembalikan `{ token: await getSsoAccessToken(event) }` (hanya untuk tes).
- [ ] **Step 2:** Tes yang gagal dengan `@nuxt/test-utils/e2e` (`setup({ rootDir: 'playground', server: true, port: 3791, env: platform.env('http://localhost:3791') })`, platform dimulai sebelum `setup`), `fetch` dengan `redirect: 'manual'` dan wadah cookie kecil.

```ts
it('walks a person through sign-in and serves their data')     // redirect → callback → /api/me 200 {sub:'sub-sari', userId:'u-sub-sari'}
it('answers 401 to a guest')
it('sets the session cookie HttpOnly, SameSite=Lax, Path=/, without Max-Age')
it('never sends a token or the secret in the session response') // teks respons tidak memuat 'access-', 'refresh-', 'secret-under-test'
it('refuses a cross-origin POST and accepts its own')          // Origin lain → 403; Origin sendiri → 200
it('lets a handler opt in to other origins')                   // open.post
it('logs out with a POST from its own origin only')            // lain → 403 dan sesi tetap; sendiri → 302 ke platform
it('does not open anything with the old cookie after logout')  // 401
it('ends the session on a back-channel logout')                // POST form logout_token → 200, lalu 401
it('accepts events as application/secevent+jwt')               // 202
it('keeps the token route behind the check')
```

- [ ] **Step 3:** Run `npx vitest run test/e2e/server.test.ts`. Expected: FAIL.
- [ ] **Step 4:** Implementasikan modul, utilitas, rute, dan plugin.
- [ ] **Step 5:** Run tes. Expected: PASS.
- [ ] **Step 6:** `npx nuxt build playground`, lalu jalankan `node playground/.output/server/index.mjs` tanpa env `SSO_SAS_*`. Expected: build berhasil; server berhenti saat mulai dengan pesan yang menyebut `SSO_SAS_URL`. Checkpoint.

---

### Task 8: Composable dan middleware halaman

**Files:**
- Create: `src/runtime/app/{composables/useSso.ts,middleware/sso.ts,plugins/sso.ts}`, `playground/app/pages/{index,protected}.vue`
- Modify: `src/module.ts`, `playground/app/app.vue`
- Test: `test/e2e/pages.test.ts`

**Interfaces — Consumes:** `SessionResponse`, `Tenant`. **Produces:**

```ts
function useSso(): {
  loggedIn: ComputedRef<boolean>; user: ComputedRef<SessionResponse['user']>; tenants: ComputedRef<Tenant[]>
  error: ComputedRef<string|null>                 // query sso_error
  login(returnTo?: string): Promise<void>         // navigasi eksternal, menghormati app.baseURL
  logout(): Promise<void>                         // kirim <form method="post"> sungguhan agar browser mengikuti redirect ke platform
  refresh(): Promise<void>                        // useRequestFetch, agar cookie ikut saat SSR
}
// middleware bernama 'sso'
```

Keadaan disimpan di `useState('sso-sas')`. Plugin memanggil `refresh()` sekali saat aplikasi mulai dan menelan galatnya, agar halaman publik tahu siapa yang masuk. Middleware memanggil `refresh()` setiap navigasi; tamu dikirim ke `redirect?returnTo=<to.fullPath>`; status 503 menampilkan galat 503, bukan menganggapnya tamu.

- [ ] **Step 1:** `npx playwright-core install chromium`.
- [ ] **Step 2:** Tes yang gagal (`browser: true`). Platform tiruan diberi rute `GET /oauth/authorize` yang langsung mengarahkan kembali dengan `code`, `state`, dan `iss` untuk orang yang ditentukan `platform.approve(sub)`, dan `GET /oauth/logout` yang mengarahkan ke `post_logout_redirect_uri`. Tambahkan keduanya di `src/runtime/testing/index.ts` berikut `approve(sub: string): this`.

```ts
it('sends a guest from a protected page to the platform and back to it')
it('renders the signed-in name on the server')                  // HTML dari fetch dengan cookie memuat 'Sari Wijaya'
it('redirects on client navigation once the session has ended') // push logout token, klik tautan
it('signs out through the platform')                            // kembali ke '/', tombol masuk terlihat
it('shows the reason when the platform refuses')                // ?sso_error=access_denied tampil
it('shows an error page, not a sign-in, when the platform is down')  // SSO_SAS_CHECK_SECONDS=1, goDown()
```

- [ ] **Step 3:** Run `npx vitest run test/e2e/pages.test.ts`. Expected: FAIL.
- [ ] **Step 4:** Implementasikan.
- [ ] **Step 5:** Run tes. Expected: PASS. Checkpoint.

---

### Task 9: Pemasangan dari luar folder dan README

**Files:**
- Create: `README.md`
- Modify: `package.json`

- [ ] **Step 1:** `npm run build && npm pack`. Buat aplikasi Nuxt kosong di folder sementara di luar repo, pasang tarball, tambahkan modul dan `server/plugins/sso.ts`, lalu `npx nuxt build` dan `npx nuxi typecheck`. Expected: berhasil, `requireSso`, `useSso`, dan middleware `sso` bertipe; `node -e "import('sso-sas-nuxt/testing').then(m=>console.log(typeof m.FakePlatform))"` mencetak `function`.
- [ ] **Step 2:** Ulangi dengan pemasangan path (`npm install ../…/sso-sas-nuxt`). Bila gagal karena dependensi ganda, coba `--install-links`, dan tulis cara yang terbukti jalan di README.
- [ ] **Step 3:** Jalankan server hasil build itu dengan `platform.env()` dan lakukan sekali masuk dengan `curl`. Expected: `/auth/sso-sas/session` menjawab `loggedIn: true`.
- [ ] **Step 4:** Tulis README: daftarkan klien (tabel empat alamat seperti di panel), pasang, `.env` (tabel dari spec), `sync` (harus mengembalikan `userId`; `suspended`/`deleted` aman diulang), lindungi rute (**yang melindungi data adalah `requireSso`**), CSRF dan `crossOrigin`, pengujian dengan `FakePlatform`, Redis, keterbatasan urutan suspend/restore, masalah umum (padanan `problems` di `Package.tsx`, ditambah 403 pada POST). Jangan lakukan pemasangan dari git.
- [ ] **Step 5:** Hapus folder sementara dan tarball. Checkpoint.

---

### Task 10: Bagian Nuxt di panel superadmin

**Files (relatif `SSO-AUTH/`):**
- Modify: `resources/js/pages/superadmin/Package.tsx`
- Create: `resources/js/components/superadmin/nuxt-package.tsx`, `resources/js/components/superadmin/nuxt-guide.ts`
- Test: `tests/superadmin_package.rs` (tidak berubah)

**Interfaces — Consumes:** prop `platform` yang sudah ada; isi README Task 9.

- [ ] **Step 1:** Muat skill `inertia-frontend` di `.agents/skills/`.
- [ ] **Step 2:** Tambahkan pilihan "Rust" / "Nuxt" (`Tabs`) di atas panduan; isi Rust tidak berubah, "Rust" terpilih awal. Panel Nuxt memakai pola yang sama (`Step`, `CodeBlock`, `Notice`, tab Mulai cepat/Rujukan/Menguji/Cara kerja/Masalah umum) dan hanya komponen shadcn yang sudah ada. Subjudul tidak lagi menyebut hanya Rust.
- [ ] **Step 3:** Cocokkan setiap potongan kode di `nuxt-guide.ts` dengan `playground/` dan README.
- [ ] **Step 4:** Run dari `SSO-AUTH/`: `npm run types:check`, `npx vp check resources/js/pages/superadmin/Package.tsx resources/js/components/superadmin/nuxt-package.tsx resources/js/components/superadmin/nuxt-guide.ts`, `npm run build`, `cargo test --test superadmin_package`. Expected: semua lulus.
- [ ] **Step 5:** Buka halaman di browser, periksa kedua pilihan pada lebar desktop dan ponsel. Hapus basis data tes bila ada yang tertinggal.

---

### Task 11: Uji sekali terhadap platform sungguhan

**Files:** tidak ada yang diubah, kecuali perbaikan bila ada temuan (dengan tes yang gagal lebih dulu).

Basis data kerja di `.env` (`lararust`) **tidak boleh disentuh**.

- [ ] **Step 1:** Catat keadaan awal: `psql -d postgres -Atc 'select datname from pg_database order by 1' > before-db.txt` dan hal yang sama untuk `pg_roles` (simpan di folder sementara).
- [ ] **Step 2:** `createdb sso_nuxt_smoke`. Dari `SSO-AUTH/`, dengan `DATABASE_URL` basis data itu dan `APP_URL=http://localhost:8010`: migrasi, jalankan server di port 8010 (lihat `cargo run -- help serve`) dan `queue:work`.
- [ ] **Step 3:** Daftarkan klien: `cargo run -- sso:client "Nuxt smoke" --redirect http://localhost:3791/auth/sso-sas/callback --logout-redirect http://localhost:3791/ --backchannel-logout http://localhost:3791/api/sso-sas/backchannel-logout --events-url http://localhost:3791/api/sso-sas/events --app hrms --launch-url http://localhost:3791/`.
- [ ] **Step 4:** Jalankan playground di port 3791. Di browser: daftar akun, verifikasi email, buat organisasi, aktifkan HRMS. Lalu periksa: masuk (tenant tampil), ubah akses anggota (terlihat ≤ 60 s), tangguhkan atau hapus akun (hook terpanggil), keluar (platform dan aplikasi sama-sama keluar). Catat hasil tiap butir.
- [ ] **Step 5:** Hentikan proses yang Anda jalankan, hapus `sso_nuxt_smoke` dan setiap basis data serta role yang muncul karenanya. Bandingkan lagi dengan catatan Step 1. Expected: tidak ada selisih.
- [ ] **Step 6:** Run semua tes paket ini sekali lagi (`npx vitest run`) dan `npm run typecheck`. Expected: PASS. Laporkan yang gagal atau dilewati apa adanya.
