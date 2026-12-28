# sso-sas-nuxt 0.2.0: Billing Client — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Aplikasi Nuxt bisa membaca langganan, menampilkan dan membayar tagihannya lewat paket, serta tahu apakah akun memakai verifikasi dua langkah.

**Architecture:** Inti tanpa framework mendapat `sso.billing` yang memanggil lima endpoint tahap 1; token orang yang masuk tidak pernah keluar dari inti. Adaptor Nuxt menambah dua util server di atasnya. `FakePlatform` meniru API itu sehingga aplikasi bisa diuji tanpa platform sungguhan.

**Tech Stack:** TypeScript, Nuxt 4.7, Nitro (preset `node` dan `bun`), Vitest 5, `@nuxt/test-utils`.

**Spec:** [2026-12-17-ai-tools-sso-billing-design.md](../specs/2026-12-17-ai-tools-sso-billing-design.md), bagian "Tahap 2". Kontrak API: [sso-integration.md](../../sso-integration.md), bagian "API tagihan".

## Global Constraints

- Semua perintah dijalankan di `SSO-AUTH/packages/sso-sas-nuxt`. Folder ini tanpa git: tidak ada langkah commit. Sebelum Task 1, salin `src test playground package.json README.md tsconfig.json` ke `<ledger>/orig/` untuk diff dan rollback.
- Tidak ada dependensi baru. Versi paket menjadi `0.2.0`. Tidak dipublikasikan ke npm.
- Tidak boleh ada `any` di berkas `.d.ts` yang dibangun (dijaga `test/package.test.ts`).
- Token akses dan client secret tidak pernah sampai ke browser atau log.
- Waktu dalam detik Unix, jumlah dalam rupiah. Nama isian TypeScript camelCase; di kabel snake_case.
- Hanya jalankan berkas tes yang terkait. `test/store.test.ts`, `two-instances`, dan `redis-down` tidak disentuh.
- Komentar kode berbahasa Inggris dan jarang (mengikuti paket); README berbahasa Indonesia.

## Review Focus

1. Nomor tenant dari URL yang bukan milik orang yang masuk: `useSsoBilling(...).subscription` menjawab 404 tanpa bertanya ke platform. Secret klien bisa membaca tenant mana pun, jadi paket yang harus menolak (Task 4).
2. Tenant atau nomor tagihan berisi `/` atau `..`: tidak ada permintaan yang keluar (Task 2 dan 3).
3. `POST` dari situs lain dengan cookie korban untuk membuat tagihan atau membuka pembayaran: 403 (Task 4).
4. Access token sudah habis saat owner menekan "Bayar": diperbarui dulu, bukan 401 (Task 3).
5. Platform mati, atau proxy menjawab 403/404 sendiri: 503. Tidak pernah dibaca sebagai `free` atau `lapsed`, dan sesi tidak berakhir (Task 2 dan 3).

## Berkas

| Berkas | Isi |
|---|---|
| `src/runtime/core/billing.ts` (baru) | Tipe, panggilan API, pemetaan jawaban |
| `src/runtime/core/{types,platform,standing,sso,index}.ts` | `twoFactor`, `SsoError.code`, `sso.billing` |
| `src/runtime/server/utils/billing.ts` (baru), `server/utils/sso.ts`, `src/module.ts` | Util Nuxt |
| `src/runtime/testing/index.ts` | API tagihan tiruan, `twoFactor` |
| `playground/server/api/…` | Rute contoh untuk tes e2e |
| `test/billing.test.ts`, `test/e2e/{billing,bun}.test.ts` (baru) | Tes |

---

### Task 1: `twoFactor`

**Files:** `src/runtime/core/{types,platform,standing}.ts`, `src/runtime/testing/index.ts`, `test/checks.test.ts`, `test/sign-in.test.ts`

**Interfaces — Produces:** `Identity.twoFactor: boolean`, `Session.twoFactor: boolean` (ikut ke `SsoContext`), `Claims.twoFactor: boolean`, `FakePlatform.twoFactor(sub: string, enabled = true): this`.

- [ ] **Step 1: Tulis tes yang gagal**
  - sign-in: `tells the application whether the account has two-step verification` → `sync` menerima `twoFactor: false`; setelah `platform.twoFactor('sub-sari')` dan masuk lagi, `true`.
  - checks: `picks up two-step verification turned off since sign-in` → masuk dengan `true`, `platform.twoFactor('sub-sari', false)`, `travel(60)` → `check(...)` memberi `twoFactor: false`.
  - checks: `reads a session stored by the previous version as not verified` → hapus `twoFactor` dari grant tersimpan (`grantKey`) → `check(...)` memberi `twoFactor === false`, bukan `undefined`.
- [ ] **Step 2:** `npx vitest run test/sign-in.test.ts test/checks.test.ts` → gagal (`twoFactor` belum ada).
- [ ] **Step 3:** `userinfo` membaca `body.two_factor === true`; `ask` ikut menyimpan isiannya; `sessionOf` memberi `grant.twoFactor === true`. Fake mengirim `two_factor` per orang, bawaan `false`.
- [ ] **Step 4:** perintah yang sama → lolos.

### Task 2: `sso.billing.subscription`

**Files:** `src/runtime/core/billing.ts` (baru), `core/{types,sso,index}.ts`, `testing/index.ts`, `test/billing.test.ts` (baru)

**Interfaces — Produces:**

```ts
export interface Quota { credits: number; startsAt: number; endsAt: number }
export interface Subscription {
    status: 'free' | 'active' | 'grace' | 'lapsed';
    endsAt: number | null;
    graceEndsAt: number | null;
    monthlyAmount: number | null;
    quota: Quota | null;
}
export interface SsoBilling {
    /** Asked with the client's own credentials: the caller decides who may see it. */
    subscription(tenant: string): Promise<Subscription>;
}
// Sso.billing: SsoBilling
export class SsoError { constructor(status: number, message: string, code?: string | null, fields?: Record<string, string[]> | null) }
// FakePlatform
subscribe(tenant: string, subscription?: Partial<Subscription>): this; // bawaan: active, 30 hari, 150000, kuota 10000
readonly billingRequests: { method: string; path: string; body: Record<string, unknown> | null }[];
```

Aturan jawaban (dipakai semua panggilan tagihan):

| Jawaban platform | Hasil |
|---|---|
| 200/201 dengan bentuk yang terbaca | nilainya |
| 401 `invalid_client` | 503, `logger.warn` menyebut `SSO_SAS_CLIENT_ID` |
| 401 `invalid_actor` | 401, `code: 'invalid_actor'` |
| 403 dengan `error` berupa teks | 403, `code` = isinya |
| 404 `not_found` | 404, `code: 'not_found'` |
| 422 dengan `errors` | 422, `message` dari platform, `fields` = `errors` |
| 429 | 429 |
| selain itu, termasuk `status` langganan yang tidak dikenal | 503 |

`tenant` dan nomor tagihan harus cocok `^[A-Za-z0-9_-]{1,64}$`; selain itu `SsoError` 404 sebelum ada permintaan.

Fake: endpoint `GET /api/tenants/{tenant}/subscription` memakai HTTP Basic. Tenant yang di-`subscribe` dikembalikan apa adanya (untuk `free`, isian lain `null`); tenant yang hanya ada di `grant` seseorang → `free`; tak dikenal → 403 `application_unavailable`. `goDown()` berlaku.

- [ ] **Step 1: Tes** (`test/billing.test.ts`, memakai `world()`):
  - `reads a subscription with nobody signed in` → `toEqual` objek camelCase penuh, termasuk `quota`.
  - `gives a free application no dates and no quota`.
  - `refuses an organisation the application is not switched on for` → `{ status: 403, code: 'application_unavailable' }`.
  - `sends nothing for an id that is not one` → `subscription('a/b')` dan `subscription('..')` → 404, `billingRequests` kosong.
  - `answers 503 when it cannot tell` → `it.each`: platform mati; client secret salah; `fetch` tiruan menjawab 403 tanpa `error`; `status: "paused"`.
- [ ] **Step 2:** `npx vitest run test/billing.test.ts` → gagal.
- [ ] **Step 3:** Implementasikan `billing.ts` sebagai `billingClient(context, { fetch, timeoutMs, logger }): SsoBilling`.
- [ ] **Step 4:** `npx vitest run test/billing.test.ts test/fake-platform.test.ts` → lolos.

### Task 3: Tagihan dan pembayaran

**Files:** `core/{billing,index}.ts`, `testing/index.ts`, `test/billing.test.ts`

**Interfaces — Consumes:** `accessToken(context, sessionId)` dari `standing.ts`; tabel jawaban Task 2.
**Produces:**

```ts
export type BillingMonths = 1 | 3 | 6 | 12;
export interface Invoice {
    number: string;
    status: 'pending' | 'paid' | 'failed' | 'expired' | 'refunded';
    months: number;
    amount: number;
    createdAt: number;
    paidAt: number | null;
    lines: { app: string; monthlyAmount: number }[];
}
// ditambahkan ke SsoBilling
invoices(sessionId: string | undefined, tenant: string): Promise<Invoice[]>;
createInvoice(sessionId: string | undefined, tenant: string, months: BillingMonths): Promise<Invoice>;
pay(sessionId: string | undefined, tenant: string, number: string, returnTo: string): Promise<string>;
check(sessionId: string | undefined, tenant: string, number: string): Promise<Invoice>;
// FakePlatform
settle(number: string): this; // lunas, langganan menjadi active
comeBack(): this; // lawan goDown()
```

- Tanpa access token → `SsoError` 401, tanpa permintaan.
- `returnTo` berupa jalur di dalam aplikasi atau alamat penuh; dikirim sebagai `appLink(config, returnTo)`.
- `pay` dan `check` diteruskan platform ke Midtrans: batas waktunya `max(timeoutMs, 20_000)`.
- Fake: memeriksa Basic, `actor_token` (401 `invalid_actor`), dan izin berakhiran `.billing` pada tenant itu (403 `actor_not_allowed`); `months` di luar 1/3/6/12 → 422; nomor milik tenant lain → 404; `return_url` harus seasal dengan `appUrl` yang diberikan ke `env()` → 422; `pay` memberi `{url}/pay/{nomor}`, dan `GET` alamat itu melunasi lalu mengalihkan ke `return_url`.

- [ ] **Step 1: Tes:**
  - `raises a renewal and lists it` → `pending`, `months: 3`, `amount: 450000`, `lines[0].monthlyAmount: 150000`.
  - `opens a payment page that brings them back` → `pay(..., '/tagihan')` memberi URL; badan yang diterima berisi `return_url: 'http://localhost:3000/tagihan'`.
  - `sees the invoice paid and the subscription running` → `settle`, `check` → `paid`.
  - `refuses someone who may not pay` → 403 `actor_not_allowed`.
  - `asks nothing for someone who is not signed in` → 401, `billingRequests` kosong.
  - `renews an expired access token before paying` → `travel(900)` → `pay` berhasil, `refreshCalls === 1`.
  - `keeps the session when the platform is down` → `goDown()` → `check` 503; sesudah pulih, sesi masih sah. Tambahkan `FakePlatform.comeBack()`.
  - `passes on what the platform said about a field` → `return_url` berhost lain → `{ status: 422, fields: { return_url: [...] } }`.
  - `sends nothing for an invoice number with a path in it` → `check(session, tenant, '../payment')` → 404.
- [ ] **Step 2–4:** gagal, implementasikan, `npx vitest run test/billing.test.ts` → lolos.

### Task 4: Util Nuxt

**Files:** `src/runtime/server/utils/{billing.ts (baru),sso.ts}`, `src/module.ts`, `playground/server/api/…`, `test/e2e/billing.test.ts` (baru)

**Interfaces — Produces** (diimpor otomatis di server):

```ts
export interface SsoRequestBilling {
    subscription(tenant: string): Promise<Subscription>;
    invoices(tenant: string): Promise<Invoice[]>;
    createInvoice(tenant: string, months: BillingMonths): Promise<Invoice>;
    pay(tenant: string, number: string, returnTo: string): Promise<string>;
    check(tenant: string, number: string): Promise<Invoice>;
}
export function useSsoBilling(event: SsoEvent, options?: SsoRequestOptions): SsoRequestBilling;
/** For the application itself: jobs and widgets, where nobody is signed in. Checks no one. */
export function getSsoSubscription(tenant: string): Promise<Subscription>;
```

Tiap metode `useSsoBilling` lewat `requireSso` dulu (401, atau 403 asal lain). `subscription` menambah: `!isMember(tenant)` → 404. `httpError` meneruskan `code` dan `fields` sebagai `data` pada galat h3. Modul juga mengekspor tipe `Subscription`, `Quota`, `Invoice`, `BillingMonths`.

Rute playground: `GET /api/billing/[tenant]` (`{ subscription, invoices }`), `POST /api/billing/[tenant]/invoices`, `POST /api/billing/[tenant]/invoices/[number]/pay` dan `/check`, `GET /api/subscription/[tenant]` (memakai `getSsoSubscription`, hanya untuk tes).

- [ ] **Step 1: Tes e2e** (port 3794, pola `server.test.ts`):
  - `lets an owner raise, pay and see an invoice paid` → buat, `pay`, buka URL fake (dialihkan ke `APP/tagihan`), `check` → `paid`.
  - `hides another organisation` → `GET /api/billing/toko-lain` → 404, tidak ada permintaan ke platform untuk `toko-lain`.
  - `refuses a payment sent from another site` → `origin: https://jahat.example` → 403, tanpa permintaan.
  - `asks a visitor to sign in` → 401.
  - `tells the page why someone may not pay` → anggota → 403 dengan `data.code === 'actor_not_allowed'`.
  - `reads a subscription for the application itself` → `/api/subscription/toko-sari` tanpa cookie → 200.
- [ ] **Step 2:** `npx vitest run test/e2e/billing.test.ts` → gagal.
- [ ] **Step 3:** Implementasikan.
- [ ] **Step 4:** `npx vitest run test/e2e/billing.test.ts test/e2e/server.test.ts` → lolos; `npm run typecheck` → bersih.

### Task 5: Preset Bun

**Files:** `test/e2e/bun.test.ts` (baru)

- [ ] **Step 1: Tes** `serves sign-in and billing when built for Bun`: build `playground` dengan `NITRO_PRESET=bun`, jalankan `bun playground/.output/server/index.mjs` (port 3793) dengan `platform.env(APP)`; masuk lewat callback, lalu `/api/me` 200 dan `GET /api/billing/toko-sari` 200 dengan `subscription.status === 'active'`. Server dimatikan di `afterAll`.
- [ ] **Step 2:** `npx vitest run test/e2e/bun.test.ts`. Tes ini boleh langsung lolos; bila begitu, buktikan ia bisa gagal dengan sekali menjalankannya memakai `SSO_SAS_CLIENT_SECRET` salah (billing → 503). Bila gagal karena Bun, perbaiki di paket.
- [ ] **Step 3: Coba pasang dari folder** (sekali, di scratchpad, bukan tes repo): `npm run build`; buat aplikasi Nuxt minimal; `bun add <path absolut paket>` dan `nuxt@4.7`; tambah modul dan plugin `defineSsoAccount`; `NITRO_PRESET=bun bun --bun nuxt build`; jalankan; `curl -i /auth/sso-sas/redirect`.
  Expected: `302` ke `SSO_SAS_URL/oauth/authorize`. Bila pemasangan folder gagal, catat sebagai Ruling dan pakai tarball `npm pack` (dipakai tahap 3).

### Task 6: Versi, dokumentasi, pemeriksaan akhir

**Files:** `package.json`, `package-lock.json`, `README.md`, `test/package.test.ts`

- [ ] **Step 1:** Tambah ke tes tipe di `package.test.ts`: `import type { Subscription, Invoice } from 'sso-sas-nuxt'`, dengan satu `@ts-expect-error` untuk `status` di luar daftar. Jalankan → gagal bila tipe belum diekspor.
- [ ] **Step 2:** Versi `0.2.0`. README: bagian **Tagihan** (dua util, contoh handler, `getSsoSubscription` tidak memeriksa siapa pun, simpan salinan dan jangan bertanya tiap permintaan karena batas 600/menit, pemakaian dari proses terpisah lewat `createSso(...).billing.subscription`), peringatan bahwa owner yang menunggak tetap `isMember` sehingga fitur dijaga dengan `can(tenant, '<kode>.access')`, `twoFactor`, preset `bun`, dan `FakePlatform` yang baru.
- [ ] **Step 3:** `npx vitest run test/package.test.ts test/billing.test.ts test/sign-in.test.ts test/checks.test.ts test/fake-platform.test.ts test/config.test.ts test/notices.test.ts test/e2e/server.test.ts test/e2e/billing.test.ts test/e2e/bun.test.ts test/e2e/pages.test.ts test/e2e/subpath.test.ts` → lolos; `npm run typecheck` dan `npm run build` → bersih; `redis-cli -n 15 dbsize` sama dengan sebelum mulai.
