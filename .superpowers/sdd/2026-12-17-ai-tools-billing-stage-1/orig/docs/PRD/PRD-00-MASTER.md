# PRD-00 — Enterprise Architecture & Master Requirements

**Produk:** ESAS Enterprise Application Ecosystem  
**Versi:** 1.0 · 8 Desember 2026  
**Status:** Proposed baseline — siap untuk refinement dan estimasi, belum merupakan persetujuan pengoperasian produksi.

## 1. Visi dan tujuan
Membangun ekosistem SaaS enterprise dengan satu Global Tenant Owner Console dan sembilan aplikasi bisnis yang terpisah secara source code, UI, runtime, dan deployment. Tenant membeli dan mengaktifkan kombinasi aplikasi menurut dependency. Satu tenant dapat mencakup lebih dari satu badan usaha serta cabang, dengan isolasi fisik database antar-tenant dan otorisasi company di dalam tenant.

### Sasaran produk
- Onboarding tenant tanpa membuat deployment Nuxt baru.
- Single sign-on lintas aplikasi; satu identitas global dan satu master employee HRMS per hubungan kepegawaian.
- Satu financial posting authority FATMS; sistem lain tidak menulis jurnal secara langsung.
- Setiap aplikasi dapat dirilis secara independen selama kontrak tetap kompatibel.
- Provisioning, lisensi, scope akses dan lifecycle aplikasi dikelola terpusat.

### Non-goals
Tidak membangun satu Nuxt monolith, tidak menduplikasi employee master, tidak memberi akses database lintas tenant kepada browser, tidak mengharuskan seluruh aplikasi aktif. Tidak mendesain seluruh varian industri, perpajakan dan payroll secara lengkap dalam MVP; aturan domain dan regulasi yang berlaku memerlukan validasi terpisah sebelum fitur produksi.

## 2. Peta produk dan dependency
| PRD | Project Nuxt / artefak | Dependency bisnis wajib |
|---|---|---|
| 00 | Master PRD | — |
| 01 | esas-console | — |
| 02 | esas-identity (service) | Platform |
| 03 | esas-tenancy (service) | Platform, identity |
| 04 | esas-sdk, esas-contracts, esas-ui (packages) | Identity, tenancy |
| 05 | esas-hrms | Platform core |
| 06 | esas-fatms | HRMS |
| 07 | esas-gams | HRMS, FATMS |
| 08 | esas-itms | HRMS, FATMS |
| 09 | esas-mtcms | HRMS, FATMS |
| 10 | esas-erp | HRMS, FATMS |
| 11 | esas-crm | HRMS, FATMS |
| 12 | esas-invms | HRMS, FATMS |
| 13 | esas-pos | HRMS, FATMS |

Platform core = PRD-01–04. HRMS dan FATMS wajib aktif sebelum tujuh aplikasi bisnis lainnya. ERP, INVMS, CRM dan POS satu sama lain opsional. Integrasi opsional tidak boleh mengubah dependency wajib tanpa ADR dan persetujuan produk.

## 3. System architecture
```mermaid
flowchart TD
    C["Console Nuxt"] --> P["Central Control Plane"]
    W["9 Independent Nuxt Apps"] --> G["API Gateway"]
    P --> ID["Central Identity & Entitlement"]
    G --> ID
    G --> D["Application Domain Services"]
    P --> R["Tenant Registry & Provisioning"]
    R --> DB["Isolated Tenant Databases"]
    D --> DB
    D <--> I["Integration Bus / Outbox"]
    P --> CD["Central Database"]
```

Keputusan: 10 project Nuxt; 9 domain service (boleh backend Nitro pada project terkait atau backend terpisah); control-plane API, identity provider dan provisioning worker ialah kapabilitas platform. Satu database central dan satu PostgreSQL database per tenant (schema per domain, role per service/tenant). Satu deployment aplikasi melayani banyak tenant. Database central menyimpan control-plane metadata, bukan transaksi bisnis. Domain/hostname contoh: console.esas.id, auth.esas.id, hrms.esas.id, fatms.esas.id dan seterusnya; bukan domain yang telah diverifikasi. Tenant context eksplisit melalui route /t/{slug} atau pilihan workspace tervalidasi; bukan database name dari browser.

## 4. Actor dan governance
- Platform Administrator: mengoperasikan platform, tidak otomatis membaca data bisnis tenant.
- Global Tenant Owner: mengelola tenant miliknya, install aplikasi, company, delegasi admin dan entitlement. Tidak otomatis memiliki privilege posting jurnal/payroll atau persona karyawan.
- Company Administrator: ruang lingkup perusahaan yang ditugaskan.
- Application Administrator: konfigurasi aplikasi dan assignment yang diizinkan.
- Employee Persona: profil fungsi dalam aplikasi, terikat employee aktif, company dan role/scope. Satu user dapat memiliki banyak employee relationship dan persona.
- Auditor: akses baca yang terikat scope; audit perubahan tidak dapat diedit oleh actor bisnis.
- Service Principal: integrasi machine-to-machine, identitas dan scope terbatas, tanpa menyamar sebagai pengguna manusia.

## 5. Data ownership
| Data | Authority | Consumer |
|---|---|---|
| User identity, tenant, entitlement | Platform | semua |
| Company, branch, business-unit | Tenant Core | semua |
| Person-to-employee, department, job, status | HRMS | semua |
| Persona, assignment, role scope | Tenant Identity Core | semua |
| Customer, supplier, product/SKU, UOM dasar | Shared Business Core | domain yang perlu |
| Leads/opportunities/campaign | CRM | reporting |
| Stock ledger, reservation, valuation core* | Shared Stock Capability | INVMS, ERP, POS, MTCMS |
| Purchase/production orders | ERP | FATMS, inventory |
| General assets/facility | GAMS | FATMS |
| IT assets/tickets | ITMS | FATMS |
| Equipment/work orders | MTCMS | FATMS |
| POS sales/refunds/shifts | POS | FATMS, inventory |
| CoA, journal, AR/AP, financial periods | FATMS | semua yang relevan |

*Capability shared stock diaktifkan jika ada aplikasi yang memerlukan stok (ERP/POS/INVMS), tanpa memaksa pembelian INVMS. INVMS menambah UI/proses warehouse lanjut; tidak membuat ledger kedua. Jika tenant POS hanya menjual jasa, stock capability boleh tidak dipakai. Shared services memiliki API, owner teknis, migration dan permission sendiri.

## 6. Universal product requirements
| ID | P | Requirement / acceptance criterion |
|---|---|---|
| M-01 | P0 | Tenant baru dapat dibuat via provisioning job; tidak ada deploy Nuxt tambahan. |
| M-02 | P0 | Aktivasi app tervalidasi entitlement dan dependency; deactivate dependency aktif ditolak. |
| M-03 | P0 | User yang memiliki dua tenant dapat berganti konteks tanpa melihat data silang; tenant palsu ditolak. |
| M-04 | P0 | SSO console ke tiap aplikasi; sesi aplikasi, logout, revocation dan role scope diuji. |
| M-05 | P0 | Setiap operasi server memvalidasi tenant, app, membership, permission dan company/resource scope. |
| M-06 | P0 | Semua aplikasi menyediakan persona employee; owner administratif tidak wajib employee. |
| M-07 | P0 | HRMS employee termination menonaktifkan persona terkait tanpa menghapus histori. |
| M-08 | P0 | FATMS menolak posting tidak seimbang, period terkunci dan duplicate source event. |
| M-09 | P0 | App service tidak menulis domain schema milik service lain. Shared data via API/service contract. |
| M-10 | P0 | Queue, cache, file, search, websocket dan audit berisolasi tenant; background job merekonstruksi context. |
| M-11 | P0 | Upgrade database memiliki migration registry, lock, status, recovery dan compatibility gate. |
| M-12 | P0 | Mandatory dependency outage tidak menghasilkan transaksi palsu; reject atau pending sesuai workflow. |
| M-13 | P1 | Console memiliki application switcher, audit dan dashboard cross-domain sesuai scope. |
| M-14 | P1 | Branding, locale, timezone IDR/Asia Jakarta default tetapi configurable, aksesibel dan responsif. |

## 7. Non-functional requirements & target pilot
Target usulan (bukan SLA terukur): API interaktif p95 <= 500 ms untuk operasi CRUD sederhana pada beban uji yang disepakati; halaman app utama p95 <= 3 detik pada perangkat/jaringan uji; availability bulanan 99,9% platform; RPO <= 15 menit dan RTO <= 4 jam pada tenant pilot. Benchmark harus menyebut concurrency, data volume, hardware dan environment; operasi batch dikecualikan dari target interaktif dengan status job. Enforce TLS, secret manager, least privilege, backup terenkripsi, rate limit, audit redaction, observability dengan tenant/app/correlation ID (tanpa PII sensitif). Data retention dan aturan compliance ialah konfigurasi yang divalidasi sesuai yurisdiksi dan kontrak.

## 8. Roadmap dan release gates
W0: ADR, contract registry, threat model dan test harness.
W1: Console + identity + tenancy + SDK, dua dummy tenant, smoke dan isolation tests.
W2: HRMS MVP dan employee persona lifecycle.
W3: FATMS ledger + posting API; accounting review untuk mapping produksi.
W4: GAMS/ITMS/MTCMS; dapat paralel setelah contract stable.
W5: ERP/INVMS dan shared stock capability.
W6: CRM/POS; POS menggunakan stock capability apabila dibutuhkan.
W7: advanced reporting, optimization dan enterprise expansion.
Setiap wave menunjukkan demo E2E, unit/integration/contract tests, migration drill, RBAC negative tests dan bukti no cross-tenant access. Production GO memerlukan persetujuan release owner dan domain/compliance review yang relevan; tidak menganggap draft sebagai approval.

## 9. Acceptance scenario lintas sistem
1. Owner membuat tenant A serta B; mengaktifkan GAMS A; resolver menampilkan HRMS dan FATMS sebagai prerequisites, owner konfirmasi entitlement, provisioning sukses berurutan.
2. HRMS membuat employee A, menghubungkan user invitation dan persona GAMS.
3. Employee login melalui SSO, mengajukan biaya GAMS; approver independen menyetujui.
4. FATMS memproses posting request dengan idempotency key, balance valid, mengembalikan journal ID. Audit dan causation ID dapat ditelusuri.
5. Replay event tidak menghasilkan jurnal kedua. Kegagalan sementara menjadi pending/retry; bukan status posted.
6. User A memalsukan tenant B/company di URL, cache, API dan job: seluruh operasi ditolak.
7. HRMS terminate employment; persona dicabut. Histori dan persetujuan tetap dapat diaudit.
8. Deactivate HRMS/FATMS ditolak selama GAMS aktif. Disable GAMS tidak menghapus histori.
9. Upgrade GAMS tidak membutuhkan rebuild HRMS/FATMS; contract compatibility dan migration lock telah diuji.

## 10. Governance keputusan
Baseline ini memilih per-tenant database + domain schemas, SSO dan service contracts, bukan database per aplikasi. Backend framework detail (Nuxt Nitro atau API terpisah), identity provider, event broker, dan ORM dipilih lewat ADR dengan bukti POC. Product owner harus memutuskan prioritas fitur di luar MVP, SLA komersial, paket harga, regulasi industri dan accounting policy. Tidak ada perubahan dependency atau data ownership tanpa change record.
