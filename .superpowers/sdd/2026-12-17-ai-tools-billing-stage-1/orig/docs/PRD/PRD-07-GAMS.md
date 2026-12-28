# PRD-07 — General Affairs Management System

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-gams (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; HRMS, FATMS. **Objective:** Mengelola fasilitas, aset umum dan layanan internal.

## 2. Personas & authorization
Requester, GA Officer, Facility Officer, Asset Custodian, GA Manager. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: general assets, facilities, service requests, bookings, expense requests, vendor references. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| GAMS-01 | P0 | Service request | Employee membuat permintaan GA; tipe, prioritas, attachment, lokasi, status. |
| GAMS-02 | P0 | Assignment & SLA | Assign petugas GA, target response/resolve dan escalation dashboard. |
| GAMS-03 | P0 | Facility registry | Daftar ruang, gedung, fasilitas, kapasitas dan kondisi. |
| GAMS-04 | P0 | Booking | Reservasi ruang/fasilitas; mencegah bentrok dan cancellation audit. |
| GAMS-05 | P0 | General assets | Register aset, custody, handover, transfer dan condition history; nilai finansial via FATMS. |
| GAMS-06 | P0 | Maintenance request | Basic facility service tracking; external handoff ke MTCMS opsional. |
| GAMS-07 | P0 | Purchase/expense request | Budget reference, approval, attachment; submit financial posting hanya setelah trigger bisnis valid. |
| GAMS-08 | P0 | Vendor & contract reference | Supplier berasal shared core; catat service agreement sederhana. |
| GAMS-09 | P0 | Employee persona | Requester self-scope; GA officers assigned location, manager approves within company. |
| GAMS-10 | P0 | Dashboard | Request SLA, assets, booking utilization, expense pending/posted dan drill-down scope. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: Employee meminta perbaikan fasilitas → assign → complete → expense approve → FATMS posting status.

## 6. Integration contract
Illustrative service prefix /api/v1/gams. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- gams.request.approved.v1
- gams.asset.acquired.v1
- gams.expense.approved.v1
- gams.request.completed.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- Fleet & travel
- Security/visitor management
- Advanced facilities contracts
- ERP procurement optional

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- Booking overlap ditolak; asset handover dilacak; duplicate financial post tidak terjadi; ERP/MTCMS tidak aktif bukan blocker.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
