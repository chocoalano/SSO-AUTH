# PRD-02 — Central Identity, SSO, RBAC & Employee Persona

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Objective
Identity provider dan tenant authorization service, digunakan semua Nuxt projects. SSO menggunakan OIDC authorization-code + PKCE, separate client dan application session. Identity global bukan employee master; HRMS mengelola employee record, Tenant Identity Core mengelola persona assignments. Dependency: PRD-00/01; kontrak dengan PRD-03/04/05.

## 2. Actors and distinctions
User global; tenant membership; employee relation per company; employee persona per app/employee/company; role; permission; scope; administrative principal non-employee; service principal. Owner mengelola konfigurasi namun tidak otomatis memperoleh hak posting/approval sensitif.

## 3. Functional requirements
| ID | P | Requirement dan acceptance |
|---|---|---|
| ID-01 | P0 | Satu stable user ID, email verification/invitation dan account recovery. |
| ID-02 | P0 | OIDC client registration per app, exact redirect allowlist, code + PKCE, issuer/audience/state/nonce checks. |
| ID-03 | P0 | Server-side application session; browser cookie scoped ke app, HttpOnly/Secure dan CSRF protection sesuai flow. Token tidak diteruskan lewat URL. |
| ID-04 | P0 | Membership per tenant, status dan allowed companies. Reject forged context. |
| ID-05 | P0 | Link employee HRMS menggunakan stable identity ID dan verified employment relation; no duplicate active link yang tidak valid. |
| ID-06 | P0 | Persona assignment per tenant/company/employee/application, type, status, validity, role dan scope. |
| ID-07 | P0 | RBAC permission namespace app.resource.action; policy resource scope + segregation of duties. Default deny. |
| ID-08 | P0 | Owner administrative role tidak dianggap payroll officer/cashier/accountant; explicit assignment dibutuhkan. |
| ID-09 | P0 | Termination dan suspension mencabut persona terkait, sesi/permission cache invalidated; historis dipertahankan. |
| ID-10 | P0 | Global logout/revoke, per-app logout semantics, session expiry dan revocation propagation; sensitive operations memeriksa current grants. |
| ID-11 | P0 | MFA untuk privileged actors; recovery dan role escalation diaudit. |
| ID-12 | P0 | Service credentials per service, audience + scopes + tenant authorization; rotate secrets, jangan gunakan employee credentials. |
| ID-13 | P1 | Delegation, temporary role, approval role change, configurable access reviews. |

## 4. Effective access
ALLOW hanya jika identity valid AND tenant membership valid AND app active/entitled AND permission AND scope AND policy. Untuk employee-only operations wajib employee and persona active. Administrative operations dapat memakai owner/admin grant independen. Historical references tidak ikut dihapus saat termination.

## 5. Data & contract
Central: users, identity_clients, memberships, sessions/revocation records (atau referensi identity provider). Tenant core: persona_assignments, roles, permissions, role_permissions, persona_roles, scoped_grants, administrative_grants, access_audit. HRMS: employee_id dan identity_id link. Gunakan ID referensi lintas database, bukan FK lintas DB.
Endpoints concept: GET /v1/me; GET /v1/context; GET /v1/tenants/{tenantId}/applications/{app}/access; POST /v1/personas; POST /v1/personas/{id}/revoke. Events: identity.membership.revoked, identity.persona.changed, hrms.employee.terminated (consumer). 

## 6. Scenarios
Budi satu user dengan HRMS Employee, GAMS Manager dan ITMS Requester; FATMS tidak ada persona → transaksi finansial ditolak. Company A grant tidak berlaku Company B. Owner tanpa employee bisa install app tetapi tidak bisa approve jurnal. User resign di company A tetap punya persona company B jika employment B masih valid. User disable global mencabut seluruh sessions.

## 7. MVP / release gates
ID-01–12. Later SAML/enterprise federation dan delegated timeboxed access. Test SSO direct navigation, expired/session revoked, wrong audience/issuer, manipulated tenant scope, role escalation, cross-company resource, disabled app, concurrent role revocation. Uji termination propagation dan fail closed pada high-risk action jika authority unavailable.
