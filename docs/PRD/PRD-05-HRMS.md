# PRD-05 — Human Resource Management System

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-hrms (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; Tidak ada aplikasi bisnis wajib. **Objective:** HRMS adalah sumber kebenaran employee dan hubungan kerja, bukan penyimpan identitas login global.

## 2. Personas & authorization
Employee, HR Officer, HR Manager, Payroll Officer, Attendance Supervisor, Recruiter. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: employee, employment, departments, positions, shift, attendance, leave, payroll draft dan history. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| HRMS-01 | P0 | Employee registry | Kelola employee ID, profil, company, status hubungan kerja, identity linkage; data sensitif terbatas. |
| HRMS-02 | P0 | Organization | Department, position, reporting line dan employee assignment; company/branch berasal core. |
| HRMS-03 | P0 | Joiner lifecycle | Onboarding, invitation user melalui identity service dan persona HRMS assignment. |
| HRMS-04 | P0 | Attendance | Jadwal shift, check-in/out, timesheet/exception, koreksi dengan approval. |
| HRMS-05 | P0 | Leave | Leave type, quota/balance, leave request, approval dan histori. |
| HRMS-06 | P0 | Employee self-service | Employee hanya melihat data dirinya dan mengajukan request yang diizinkan. |
| HRMS-07 | P0 | Payroll baseline | Periode, component, calculation draft dan approval; output terverifikasi, bukan klaim payroll regulasi lengkap. |
| HRMS-08 | P0 | Offboarding | Termination event, revoke persona terkait, simpan histori dan effective date. |
| HRMS-09 | P0 | Employee API | Expose summary employee aktif dengan scope dan data minimization, jangan expose gaji ke app lain. |
| HRMS-10 | P0 | FATMS optional integration | Jika FATMS aktif, payroll approved dapat mengirim posting request; HRMS saja tetap dapat mengelola payroll tanpa posting otomatis. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: Employee onboarding → invitation → persona HRMS/GAMS → leave approval → termination revoke access. HRMS-only tenant tetap dapat beroperasi.

## 6. Integration contract
Illustrative service prefix /api/v1/hrms. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- hrms.employee.created.v1
- hrms.employee.updated.v1
- hrms.employee.terminated.v1
- hrms.payroll.approved.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- Recruitment/ATS
- Performance & KPI
- Training, talent, benefits
- Payroll/tax localization lengkap

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- HRMS tidak dapat di-disable saat FATMS/app dependent active. Karyawan dari tenant lain ditolak; perubahan payroll tidak terlihat oleh requester yang tidak berwenang.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
