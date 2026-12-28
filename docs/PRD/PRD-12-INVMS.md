# PRD-12 — Inventory Management System

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-invms (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; HRMS, FATMS. **Objective:** Warehouse operating UI and extended inventory workflows over one shared stock ledger.

## 2. Personas & authorization
Warehouse Officer, Stock Controller, Picker, Receiver, Warehouse Manager, Auditor. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: warehouse/bin configuration, counts, transfers, picking and receiving workflows; stock ledger owned by shared stock capability. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| INVMS-01 | P0 | Warehouse master | Company, warehouse, location/bin and access scope. |
| INVMS-02 | P0 | Item inventory | Shared product/SKU/UOM; lot/serial policy configurable. |
| INVMS-03 | P0 | Receiving | Inbound reference, quantities, conditions, batch and discrepancies. |
| INVMS-04 | P0 | Reservation & issue | Atomic reservation/issue, idempotent references, available quantity check. |
| INVMS-05 | P0 | Transfer | Source/destination warehouse, transit and receiving, no double-count. |
| INVMS-06 | P0 | Stock count | Cycle count/freeze policy, expected/actual variance, adjustment approval. |
| INVMS-07 | P0 | Ledger view | Immutable movements from shared stock service; reversal not mutation. |
| INVMS-08 | P0 | Valuation | Versioned cost policy configured with FATMS; consistent valuation, no competing ledgers. |
| INVMS-09 | P0 | Financial integration | Approved adjustment/cost movement posting requests reconciled with FATMS. |
| INVMS-10 | P0 | Reporting | Stock on hand, available/reserved, movement history, low stock and aging. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: Receive → reserve → issue → stock count → approved adjustment → FATMS posting.

## 6. Integration contract
Illustrative service prefix /api/v1/invms. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- invms.receipt.completed.v1
- invms.transfer.completed.v1
- invms.stock.adjustment.approved.v1
- invms.stock.count.closed.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- WMS wave picking
- Barcode/mobile integrations
- Advanced replenishment
- Multi-echelon inventory planning

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- Concurrent issue cannot oversell under negative-stock-denied policy; duplicate receipt no duplicate movement; direct cross-company transfer rejected unless intercompany workflow.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
