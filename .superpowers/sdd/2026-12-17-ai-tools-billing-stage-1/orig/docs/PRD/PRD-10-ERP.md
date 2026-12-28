# PRD-10 — Enterprise Resource Planning

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-erp (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; HRMS, FATMS. **Objective:** Mengelola procurement, order fulfillment dan produksi; shared stock jika barang fisik.

## 2. Personas & authorization
Buyer, Procurement Approver, Production Planner, Operator, QC Officer, ERP Manager. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: requisitions, purchase orders, goods receipt references, BOM, routing, production orders, sales orders. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| ERP-01 | P0 | Procurement request | Purchase requisition, supplier, item/UOM, quantity, budget, approval. |
| ERP-02 | P0 | Purchase order | Approved PO lifecycle, commitments and cancellation control. |
| ERP-03 | P0 | Goods receipt | Receipt partial/full via shared stock capability; mismatch/returns auditable. |
| ERP-04 | P0 | BOM | Versioned bill of materials, effective revision and quantity/UOM. |
| ERP-05 | P0 | Planning | Production plan, proposed materials and scheduling baseline. |
| ERP-06 | P0 | Production order | Release, material reservation/issue, operation progress and completion. |
| ERP-07 | P0 | Quality checkpoint | Configurable inspection/release/hold baseline; no substitute for regulated quality system. |
| ERP-08 | P0 | Sales order | Customer shared master, order lines, fulfillment/stock release and billing trigger. |
| ERP-09 | P0 | Financial integration | PO/bill/production completed triggers mapping-driven FATMS posting requests; no duplicate journals. |
| ERP-10 | P0 | Traceability | Batch/lot references, material consumption vs output, variance and audit. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: PO approved → partial receipt → shared stock movement → vendor bill/FATMS; production consumes materials and records finished output.

## 6. Integration contract
Illustrative service prefix /api/v1/erp. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- erp.purchase-order.approved.v1
- erp.goods.received.v1
- erp.production.completed.v1
- erp.sales-order.fulfilled.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- Advanced MRP/APS
- Full quality/regulatory systems
- Manufacturing costing variants
- Supplier portal and demand forecasting

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- ERP without INVMS UI works via shared stock capability; without CRM uses basic customer registry. Cannot post unsupported accounting mapping; rejected QC blocks release when configured.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
