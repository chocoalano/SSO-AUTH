# PRD-08 — Information Technology Management System

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-itms (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; HRMS, FATMS. **Objective:** Mengelola IT service desk, perangkat, software dan pengeluaran IT.

## 2. Personas & authorization
Requester, Helpdesk, IT Support, IT Asset Officer, IT Manager, Security Auditor. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: tickets, device inventory, software license records, access requests, IT changes. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| ITMS-01 | P0 | Service desk | Ticket, category, priority, incident/request, attachment dan requester. |
| ITMS-02 | P0 | SLA and escalation | Assign agent, response/resolve timestamps, queue dan escalation. |
| ITMS-03 | P0 | IT asset register | Device, serial, ownership, location dan employee assignment history. |
| ITMS-04 | P0 | Software license | Seat count, assign/revoke, expiry dan renewal reminder. |
| ITMS-05 | P0 | Access request | System access onboarding/offboarding request, approval, immutable activity log; tidak otomatis grant tanpa connector authorized. |
| ITMS-06 | P0 | Change management | Draft risk, approver, scheduled window, implementation/rollback notes. |
| ITMS-07 | P0 | Knowledge base | Article version, visibility and basic search. |
| ITMS-08 | P0 | IT expense | Budget check, expense approval, procurement optional integration dan FATMS posting. |
| ITMS-09 | P0 | Employee termination | Generate revocation/return tasks dari HRMS event; status completion tracked. |
| ITMS-10 | P0 | Dashboard | Ticket SLA, devices, license usage, changes dan cost posting status. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: Employee incident → helpdesk assignment → resolution; termination → device return & access review task.

## 6. Integration contract
Illustrative service prefix /api/v1/itms. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- itms.ticket.resolved.v1
- itms.asset.assigned.v1
- itms.expense.approved.v1
- itms.access.revocation.requested.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- CMDB topology
- Automated discovery
- Security operations / SIEM
- Advanced monitoring integrations

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- Requester tidak melihat ticket privat orang lain; duplicate device serial ditangani sesuai company rule; expired license tidak diberikan seat baru; no dependency pada ERP.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
