# PRD-06 — Finance, Accounting & Tax Management System

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Product scope
**Project:** esas-fatms (independent Nuxt), own domain service / Nitro server if chosen. **Required dependencies:** Platform PRD-01–04; HRMS. **Objective:** Financial authority untuk semua transaksi yang mempunyai dampak finansial; sumber CoA, ledger, journal dan financial period.

## 2. Personas & authorization
Finance Officer, Accountant, Tax Officer, Treasurer, Finance Approver, CFO, Auditor. Employee personas use HRMS-linked employee ID, application-scoped role, company/resource scope and status. Owner can configure application but operational permissions require explicit grants. All server operations check entitlement, tenant, company, persona/administrative principal and policy. Audit all sensitive state transitions.

## 3. Data ownership
Authoritative domain data: chart of accounts, journals, general ledger, AR/AP, receipts/payments, budgets, financial periods, posting mappings, tax records. Never duplicate global identity or HRMS employee master. Financial journals owned by FATMS. Cross-domain data from contracts/shared capabilities, minimal snapshots when audit evidence requires them.

## 4. Functional requirements / MVP
| ID | Priority | Module | Requirement & acceptance expectation |
|---|---|---|---|
| FATMS-01 | P0 | Chart of accounts | CoA per company, account status dan class, approved mapping version. |
| FATMS-02 | P0 | Financial period | Open/close/lock, valid posting date, reopen melalui authorized workflow dan audit. |
| FATMS-03 | P0 | Journal engine | Draft/approve/post/reverse, balanced debit/credit, immutable posted journal, reversal linked. |
| FATMS-04 | P0 | Posting API | Source application, source transaction ID, idempotency key, mapping validation; duplicate returns original result. |
| FATMS-05 | P0 | Receivables & payables | Invoice/bill, outstanding balance, payment allocation, aging report. |
| FATMS-06 | P0 | Cash and bank | Cash/bank accounts, receipt/disbursement dan reconciliation dasar; approval terpisah. |
| FATMS-07 | P0 | Budget/expense | Budget allocation, availability query, approval dan commitment policy configurable. |
| FATMS-08 | P0 | Tax data | Tax code/rate effective date, tax register dan report draft; policy lokal divalidasi spesialis sebelum produksi. |
| FATMS-09 | P0 | Financial reports | Trial balance, P&L, balance sheet, cash report; scope company, ledger reconciliation. |
| FATMS-10 | P0 | Posting reconciliation | Track pending/failed/posted/reversed per source, retry serta audit without duplicate journal. |

## 5. UX and workflows
Standard shell: application switcher, workspace/company selector, notification, permission-aware navigation, dashboard, list/detail/form, validation states, audit timeline and settings. Required modules above each include relevant CRUD or state transitions, filters, pagination, empty/error view. Transactional records use explicit business commands rather than unrestricted update/delete. Sensitive actions show confirmation and reason where appropriate.

Main journey: GAMS approved expense → FATMS posting request → validated balanced journal → source status updated; same request ID tidak menambah jurnal.

## 6. Integration contract
Illustrative service prefix /api/v1/fatms. All requests validate tenant/company context and effective permissions. For state-changing integration, use idempotency key, correlation identifier and versioned event/schema. Publish minimum required events:
- fatms.journal.posted.v1
- fatms.journal.reversed.v1
- fatms.posting.failed.v1
- fatms.budget.approved.v1
- fatms.payment.completed.v1

Consume employee changes/termination and application entitlement updates. When financial posting applies, use FATMS posting-request contract; domain status and financial status separate. HRMS payroll integration is optional until FATMS installed. No cross-app database writes. Optional integrations must not block application launch; missing integration shows capability limitation or uses shared core. Events and exact required fields refined in API/event contract before implementation.

## 7. MVP exclusions / roadmap
- Full Indonesia tax filing/e-invoicing
- Consolidation & eliminations
- Fixed asset depreciation advanced
- Multi-currency revaluation and treasury

## 8. Acceptance criteria and test gates
- Each P0 requirement has at least one happy-path and one relevant invalid or unauthorized path. UI state matches persisted backend state.
- Request without permission, expired persona, invalid company, tenant ID tamper and disabled app denied on server.
- Period closed, missing mapping, unbalanced line, company mismatch dan actor self-approval ditolak. Accounting policy dan tax review untuk produksi wajib sesuai scope.
- Verify main journey end-to-end with real persistence, audit and required dependencies.
- Verify idempotency/retry for integration, and explicit pending/failure status rather than fabricated success.
- Independent build/deployment, domain schema migration/upgrade, and API contract tests with required dependency services.
- Pilot scope only; advanced modules and applicable business/regulatory policies need domain validation before production.
