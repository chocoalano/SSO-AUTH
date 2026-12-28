# PRD-13 — Point of Sale

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-pos (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; HRMS, FATMS. **Objective:** Retail and service sale capture, cashier sessions, refund and financial integration.

## 2. Personas & authorization
Cashier, Store Supervisor, Store Manager, Finance Auditor. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: terminals, cashier shifts, sales, tender lines, receipts, returns/refunds, cash movements. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| POS-01 | P0 | Store and terminal | Company/site from core, terminal registration and cashier assignment. |
| POS-02 | P0 | Cashier shift | Opening float, active session guard, closing count and reconciliation. |
| POS-03 | P0 | Catalog and pricing | Shared SKU/service master, scoped price list, effective promotion and tax settings. |
| POS-04 | P0 | Cart and sales | Quantity/price/tax/discount validation server-side, immutable completed sales. |
| POS-05 | P0 | Payments | Cash/noncash tender records with external payment reference if applicable; idempotent completion. |
| POS-06 | P0 | Inventory integration | Physical goods reserve/commit shared stock; service sale does not require inventory. |
| POS-07 | P0 | Receipts | Unique receipt number per configured series; print/export with access validation. |
| POS-08 | P0 | Returns/refunds | Reference original sale, qty/value caps, approval and compensating stock/financial movements. |
| POS-09 | P0 | Financial integration | Sale completed and refund approved posting requests; tender, revenue, tax and COGS mapping as applicable. |
| POS-10 | P0 | Cash reports | Shift/terminal sales, cash over-short, refunds and pending/posted reconciliation. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: Cashier opens shift → sells physical SKU or service → completes payment → receipt → FATMS posting → end-of-shift reconciliation.

## 6. Integration contract
Illustrative service prefix /api/v1/pos. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- pos.sale.completed.v1
- pos.refund.approved.v1
- pos.shift.closed.v1
- pos.payment.recorded.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- Offline-first with conflict resolution
- Integrated payment terminal providers
- Loyalty and complex promotion rules
- Multi-store advanced pricing

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- No false paid status on provider failure; concurrent/replayed sale does not double debit stock/ledger; refund above original remaining amount rejected; CRM and INVMS optional.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
