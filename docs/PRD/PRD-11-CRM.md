# PRD-11 — Customer Relationship Management

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-crm (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; HRMS, FATMS. **Objective:** Mengelola marketing, sales pipeline, lead, customer service dan cost/commission integration.

## 2. Personas & authorization
Marketing Officer, Sales Executive, Sales Manager, Customer Service, CRM Auditor. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: leads, contacts, opportunities, activities, campaigns, sales pipeline, support cases. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| CRM-01 | P0 | Lead management | Lead capture/import, source, dedup, consent attributes and assignment. |
| CRM-02 | P0 | Customer/contact | Shared customer master, CRM contacts, interactions and segmentation. |
| CRM-03 | P0 | Pipeline | Stage, probability, estimated value, expected close and activity log. |
| CRM-04 | P0 | Task/follow-up | Owner assignment, due date, notifications and visibility scope. |
| CRM-05 | P0 | Campaign | Campaign goal, channel, spend request, budget and attribution baseline. |
| CRM-06 | P0 | Quotation | Versioned quotation, products/services from shared core, approval and conversion optional ERP/POS. |
| CRM-07 | P0 | Customer support | Case status, priority, owner, SLA and resolution. |
| CRM-08 | P0 | Sales commission | Draft commission rule version, approval and FATMS expense/ payable request; no payout auto by draft. |
| CRM-09 | P0 | Financial integration | Campaign spend and approved commission reconcile against FATMS posting. |
| CRM-10 | P0 | Analytics | Funnel, conversion, pipeline and campaign metrics with definitions; no fake attribution. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: Lead captured → qualified → opportunity → quote → won; optional ERP order handoff, expense/commission integration.

## 6. Integration contract
Illustrative service prefix /api/v1/crm. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- crm.lead.converted.v1
- crm.opportunity.won.v1
- crm.campaign.expense.approved.v1
- crm.commission.approved.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- Marketing automation
- Omnichannel connectors
- AI lead scoring
- Advanced attribution & territory planning

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- Unauthorized user cannot read unrelated assigned pipeline; lack of ERP/POS does not break CRM; opt-out/consent state enforced for configured outbound workflows.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
