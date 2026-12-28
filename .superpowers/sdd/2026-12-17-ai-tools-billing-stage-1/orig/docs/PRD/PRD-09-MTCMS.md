# PRD-09 — Maintenance & Technician Management System

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-mtcms (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; HRMS, FATMS. **Objective:** Mengelola equipment reliability, work order dan maintenance costs.

## 2. Personas & authorization
Requester, Technician, Maintenance Planner, Engineering Manager, Safety Reviewer. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: equipment, preventive schedules, inspections, work orders, labor, materials, downtime. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| MTCMS-01 | P0 | Equipment register | Unique equipment ID, location, criticality, status dan service history. |
| MTCMS-02 | P0 | Maintenance plan | Preventive schedule berbasis tanggal atau counter yang dikonfigurasi, due date dan generation idempotent. |
| MTCMS-03 | P0 | Corrective request | Report issue, priority, safety flags dan assignment. |
| MTCMS-04 | P0 | Work order | Draft/approved/in progress/complete/verified with checklist and timestamps. |
| MTCMS-05 | P0 | Technician assignment | Validate active employee persona, qualification/availability sesuai policy. |
| MTCMS-06 | P0 | Labor and downtime | Record time, reason, downtime and verification. |
| MTCMS-07 | P0 | Material consumption | Use shared stock capability jika tersedia; jika tidak, manual cost/material reference, tidak membuat ledger stok alternatif. |
| MTCMS-08 | P0 | Safety checklist | Required evidence/checklist before close; hazardous work manual gate sesuai organizational SOP. |
| MTCMS-09 | P0 | Cost integration | Approved labor/material/external cost submit to FATMS, track posting/ref). |
| MTCMS-10 | P0 | Dashboard | PM compliance, downtime, backlog, MTTR/MTBF dengan definisi dan data completeness. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: Preventive schedule → work order → technician → checklist/material → verified close → FATMS posting.

## 6. Integration contract
Illustrative service prefix /api/v1/mtcms. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- mtcms.work-order.completed.v1
- mtcms.equipment.status.changed.v1
- mtcms.maintenance.cost.approved.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- Predictive maintenance
- IoT integration
- Advanced reliability analytics
- Calibration and permit-to-work extensions

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- Unqualified/inactive technician rejected; required checklist missing blocks close; duplicate schedule run does not duplicate WO; INVMS optional.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
