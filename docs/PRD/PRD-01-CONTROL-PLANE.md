# PRD-01 — Global Tenant Owner & Control Plane

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Objective dan scope
Project: esas-console (Nuxt); central control-plane API. Memberi owner satu portal untuk mengelola lifecycle tenant, aplikasi, company dan akses administratif tanpa menjalankan transaksi bisnis aplikasi. Platform Administrator bekerja pada panel terpisah/route dengan privilege platform. Dependency: PRD-00; menggunakan kontrak identity/tenancy/SDK PRD-02–04.

## 2. Personas
Platform admin, tenant owner, delegated tenant admin, billing admin, application admin, auditor. Company/branch scope jika sesuai. Tidak ada automatic impersonation.

## 3. Modules dan functional requirements
| ID | P | Requirement dan acceptance |
|---|---|---|
| CP-01 | P0 | Tenant onboarding: input slug unik, nama organisasi, owner invitation; create job dan progress persisted. |
| CP-02 | P0 | Workspace switch: tampilkan tenant yang authorized, context tervalidasi ulang ketika membuka aplikasi. |
| CP-03 | P0 | Application catalog menampilkan manifest, dependency, entitlement, status, version, install action. |
| CP-04 | P0 | Install plan menampilkan prerequisites dan biaya jika ada; owner konfirmasi; tidak bypass subscription. |
| CP-05 | P0 | Provisioning status per app, step, retry, error yang disanitasi. Active hanya setelah seluruh gate lulus. |
| CP-06 | P0 | Disable tidak drop data dan ditolak jika masih ada active dependent app atau transaksi outstanding yang menghalangi. |
| CP-07 | P0 | Dashboard company/branch management dengan company identifier immutable, status dan assignment scope. |
| CP-08 | P0 | Invite, suspend, revoke membership; audit dan last-owner protection. |
| CP-09 | P0 | App launcher hanya menampilkan app active dan authorized; direct URL tetap diverifikasi app. |
| CP-10 | P0 | Entitlement mengontrol aplikasi, fitur, kuota; license expired menjalankan policy grace/read-only/suspend yang dikonfigurasi. |
| CP-11 | P0 | Audit perubahan owner, entitlement, provisioning, access grant dan konfigurasi dengan actor/target/reason. |
| CP-12 | P1 | Billing dashboard, invoice subscription dan usage meter; jangan campur dengan jurnal bisnis FATMS. |
| CP-13 | P1 | Tenant-level health, integration failures, release/version dashboard dan scoped enterprise KPI. |

## 4. Pages and journey
/tenants: list/create; /t/{slug}/overview; /apps; /apps/{app}/install-plan; /provisioning/{job}; /companies; /members; /roles; /billing; /audit; /health. Owner login → select tenant → install plan → approve plan → observe progress → open app via SSO. Owner dapat meminta retry tanpa membuat tenant atau data ganda.

## 5. Data / interfaces
Central: tenants, tenant_memberships, tenant_owners, applications, application_versions, application_dependencies, tenant_applications, tenant_entitlements, subscriptions, provisioning_jobs, audit_events. Company records disimpan oleh tenant core; console mengakses API.
Illustrative endpoints: GET /v1/tenants; POST /v1/tenants; GET /v1/tenants/{id}/apps; POST /v1/tenants/{id}/install-plans; POST /v1/install-plans/{id}/confirm; GET /v1/jobs/{id}. Idempotency key untuk create/confirm. Entitlement changed, installation requested/activated/disabled dipublikasikan sebagai event.

## 6. MVP / later
MVP: CP-01–11, manual/internal entitlement configuration. Later: automated payment gateway, metering, portfolio analytics. Tidak termasuk HR employee operations atau financial posting.

## 7. Acceptance & gates
- Tenant A owner tidak dapat melihat tenant B via URL/API; platform operator tanpa data access tidak dapat melihat payroll.
- Install GAMS tenant kosong preview HRMS → FATMS → GAMS, confirmation dan failures visible.
- Clicking retry twice menghasilkan satu operation yang valid.
- Disable dependency ditolak dengan daftar blocker; billing expiry policy tidak menghapus data.
- UI dan API state konsisten setelah refresh/restart; audit tidak dapat diedit.
