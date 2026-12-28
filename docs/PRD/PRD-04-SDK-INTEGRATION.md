# PRD-04 — Shared Nuxt SDK, Enterprise Core & Cross-Application Integration

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Objective
Shared packages @esas/nuxt-sdk, @esas/ui, @esas/contracts dan server-side @esas/tenancy-runtime (nama konseptual). Bukan satu frontend monolith. Shared services untuk org, approval, notifications, documents, business master, stock ledger bila dibutuhkan. Dependency: PRD-00–03.

## 2. Requirements
| ID | P | Requirement dan acceptance |
|---|---|---|
| SDK-01 | P0 | Nuxt module menyediakan auth, tenant/company/app context, persona, permission display dan SSR-safe API client. |
| SDK-02 | P0 | Standard login/unauthorized/disabled/dependency outage views; application switcher dengan allowlisted destinations. |
| SDK-03 | P0 | Per app manifest app ID, semver, runtime dependencies, optional integrations, migration versions, permissions, persona capabilities. |
| SDK-04 | P0 | API versioning, OpenAPI/type contracts, standard pagination/errors, request/correlation ID. |
| SDK-05 | P0 | Backend authorization independent dari UI. Token validation dan service-to-service scopes pada setiap service. |
| SDK-06 | P0 | Event envelope versioned; transactional outbox, inbox dedup, retry/backoff, DLQ, reconciliation and observability. |
| SDK-07 | P0 | Shared company/branch, supplier/customer/product/UOM master minimal dapat dipakai tanpa CRM/ERP/INVMS. |
| SDK-08 | P0 | Shared stock capability jika barang fisik; single ledger/reservation/valuation contract. INVMS hanya enrich. |
| SDK-09 | P0 | Workflow engine minimal request/submit/approve/reject/cancel dan audit; no self-approval jika policy melarang. |
| SDK-10 | P0 | Financial posting request typed contract; source app/transaction/event immutable IDs, amount/currency/company, policy mapping reference. |
| SDK-11 | P0 | Domain upgrades compatible; consumer contract tests, additive migrations, package pinning dan deprecation policy. |
| SDK-12 | P1 | Shared notification inbox, document ACL, accessible design tokens, dashboard read model, global-search scope. |

## 3. Interfaces
API examples: GET /v1/core/companies; GET /v1/core/customers; GET /v1/hrms/employees/{id}; POST /v1/fatms/posting-requests; POST /v1/stock/reservations. Paths illustrate contracts, not implemented endpoints. All require tenant/company context derived and checked server-side.
Event envelope fields: event_id, type, version, tenant_id, company_id, producer, entity_id, occurred_at, correlation_id, causation_id, schema_version, payload. Sensitive fields minimized. Delivery at-least-once with idempotent consumer; ordering per entity where necessary; retry/DLQ not silent failure. Never use event payload alone as proof of permission.

## 4. Integration behavior
Synchronous queries for current validation; asynchronous event for lifecycle/status propagation. Financial state pending/posted/failed/reversed tracked separately from domain state. Stock reservation and commit idempotent; reversal compensating transaction. For optional app absent, shared capability provides minimum or feature is hidden with explanation. For required dependency outage, block critical write or use explicit pending workflow; do not fake success.

## 5. MVP / acceptance
SDK-01–11; minimum notification/audit as required for approval. Contract tests with HRMS/FATMS/GAMS; two independent Nuxt builds consume same versioned SDK; no runtime cross-app source imports; replays don't duplicate postings/stock movements; stale schema handled; SSR requests don't leak user context. Later advanced dashboards and communications.
