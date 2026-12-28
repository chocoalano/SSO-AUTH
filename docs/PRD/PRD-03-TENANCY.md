# PRD-03 — Multi-Database Tenancy, Database Routing & Provisioning

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Objective
Central tenant registry + provisioning service + server-side tenant runtime library. Satu PostgreSQL central dan satu database per tenant, domain schema/DB role per service; shared schema core. Nuxt project tidak memiliki connection string publik. Dependency: PRD-00–02.

## 2. Requirements
| ID | P | Requirement dan acceptance |
|---|---|---|
| TN-01 | P0 | Registry resolves immutable tenant ID yang authenticated menjadi authorized database profile; secret reference bukan password plaintext. |
| TN-02 | P0 | Database provisioning buat database, role, extension yang dibutuhkan, grants, core migration, seed dan healthcheck; status persisted. |
| TN-03 | P0 | Install dependency DAG dengan cycle detection, version compatibility, entitlement, topological order. |
| TN-04 | P0 | Migration registry per tenant/app/version, distributed provisioning lock, sequential execution, retry aman. Checksum tidak dipakai sejak 2026-12-13: migrasi tenant memakai migrator bawaan framework. |
| TN-05 | P0 | Least privilege: setiap runtime service role hanya memiliki domain yang dimiliki; migration role terpisah; no shared superuser runtime. |
| TN-06 | P0 | Tenant context per request/job; pool dibatasi per DB/role, context stateless atau direset saat checkout; tidak gunakan mutable global tenant. |
| TN-07 | P0 | Queue, cache, object path, websocket, export, search index memiliki tenant namespace & authorization. |
| TN-08 | P0 | Deactivate/suspend preserve data; pending operations ditangani; uninstall destructive di luar MVP dan memerlukan prosedur approval/export/retention. |
| TN-09 | P0 | Backup & restore per tenant dengan encryption, retention, drill, reconciliation/outbox handling. Restore ke target aman dulu. |
| TN-10 | P0 | Failed provision tidak menjadi active; resume checkpoint, recover/retry dan status diagnosa. |
| TN-11 | P0 | Tenant routing rejects disabled app/wrong tenant/nonmembership; background service principal juga mengikuti allowed scope. |
| TN-12 | P1 | Database placement/relocation, pool monitoring, quotas, maintenance windows, scheduled upgrades, drift report. |

## 3. Physical design
central: tenant_registry, db_profiles, app catalog, entitlement, provisioning metadata. tenant_<stable-id>: core, hrms, fatms, gams, itms, mtcms, erp, crm, invms, pos; schema dibuat hanya ketika capability dipasang. Shared stock dan business master dimiliki tenant core. Company data scope pada setiap business record yang relevan. DB permissions adalah pertahanan tambahan, bukan pengganti authorization app. Cross-schema direct writes dilarang; cross-domain FK tidak menjadi default karena dapat mengikat migrations.

## 4. State machine
Tenant: requested → provisioning → active | failed; active ↔ suspended; archival mengikuti retention. App: available → provisioning → active | failed; active → upgrading → active | degraded/failed; active → disabling → disabled. Retry diverifikasi terhadap state dan lock. Upgrade memakai expand/contract, backup dan compatibility validation; jangan rollback destructive secara otomatis.

## 5. Provisioning contract
POST /internal/v1/provisioning/tenants; POST /internal/v1/provisioning/applications; GET /internal/v1/jobs/{id}. Request tenant_id, app_id, target_version, operation_id, actor, correlation_id. Response job_id, status, current_step. Provisioning uses privileged isolated worker; normal application runtime does not create databases. App activation central entitlement dikonfirmasi setelah completion. Reconciliation job memperbaiki discrepancy status.

## 6. MVP / acceptance
TN-01–11. Test provisioning concurrent/replay, migration failure halfway, stale secret, missing extension, dependency cycle, cross-tenant connection/pool reuse, cache collision, restore isolated tenant, and unconfigured tenant fails closed. Test restart during provisioning. Pilot backup target mengikuti master PRD, dibuktikan melalui drill. Later TN-12 and automated tenant migration across clusters.
