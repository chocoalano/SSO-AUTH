# Runbook akses dukungan

Untuk pengelola server dan `support_admin`. Rancangan dan cara kerjanya ada di [akses dukungan](support-access.md); matriks keamanan dan temuan di [support-access-security.md](support-access-security.md); konfigurasi server di [mengoperasikan database tenant](tenancy-operations.md). Insiden umum platform (akun dibajak, kunci bocor) ada di [penanganan insiden](sso-incidents.md).

**Aturan pemakaian dokumen ini.** Setiap perintah `laravel ...` di bawah adalah perintah yang terdaftar di kode (`src/console/`); dijalankan dari terminal server platform (`cargo run -- <perintah>` bila CLI `laravel` tidak terpasang). Setiap bagian bertanda **SQL manual** adalah pernyataan PostgreSQL yang dijalankan orang yang memegang akses administrator basis data; itu bukan perintah aplikasi dan bukan bagian dari fitur. Bagian yang tidak punya perintah tertulis begitu apa adanya.

## 0. Siapa berbuat apa

| Peran | Siapa | Bisa |
|---|---|---|
| Pengelola server | Orang yang memegang terminal server dan `.env` | Memberi dan mencabut peran dukungan, mengisi URL login, menjalankan `tenants:*`, membaca tabel log langsung |
| `support_admin` | Anggota tim dukungan | Melihat antrean, menyetujui perubahan di atas 1.000 baris, menerima peringatan; **tidak** bisa memberi peran |
| `support_approver` | Anggota tim dukungan | Menyetujui usul (bukan usulannya sendiri) |
| `support_operator` | Anggota tim dukungan | Membuka sesi, mengusulkan, menjalankan operasi bernama |
| Pemilik tenant | Peran `owner` tenant | Hanya diberi tahu (surel) |

Peran dukungan hanya diberikan dari terminal (`support:grant`); tidak ada halaman untuk itu.

## 1. Onboarding petugas dukungan

1. Pastikan orangnya punya akun platform dengan **email terverifikasi**. `support:grant` menolak email yang belum terverifikasi.
2. Beri peran (pilih satu: `operator`, `approver`, `admin`):
   ```
   laravel support:grant orang@perusahaan.id operator
   ```
   Perintah mencatat `support_role_granted` di `audit_events` dan mengirim surel pemberitahuan keamanan ke orang itu. Memberi peran lain kepada orang yang sama mengganti perannya.
3. Minta orangnya mengaktifkan **verifikasi 2 langkah** dari halaman akun. Tanpa itu peran tidak berlaku: sesi, usul, dan operasi ditolak (`current_operator` membaca ulang 2FA dari database tiap kali).
4. Minta orangnya masuk ke `/superadmin/support-sessions` dan membuka satu sesi baca-saja pada tenant uji, supaya alurnya dikenal sebelum ada kasus sungguhan.
5. Aturan dua orang: pastikan tim punya sedikitnya dua orang yang dapat menjadi pemohon dan penyetuju, dan satu `admin`. Pemohon tidak pernah bisa menyetujui usulannya sendiri, juga bila ia admin.

Yang dicatat: `audit_events` (`support_role_granted`), tabel log dukungan mulai dari sesi pertamanya.

## 2. Offboarding petugas dukungan

Lakukan **pada hari orang itu tidak lagi bertugas**, secepatnya, dan urutannya penting.

1. Cabut peran dan tutup semua sesinya yang terbuka:
   ```
   laravel support:revoke orang@perusahaan.id
   ```
   Perintah mencatat `support_role_revoked` dan menutup sesi terbuka orang itu (`ClosedBy::Admin`), menulis `closed` di log platform dan di `core.support_events` tenant. Usul perubahan dan permintaan persetujuan yang masih menunggu tidak lagi bisa dijalankan atau disetujui oleh orang itu karena peran dibaca ulang dari database (`a_role_revoked_after_the_click_stops_the_execution`).
2. Bila ia juga superadmin: `laravel admins:revoke orang@perusahaan.id` (perintah terpisah; cek `laravel admins:list`).
3. Bila akunnya harus diblokir seluruhnya (mis. diberhentikan dengan sengketa): `laravel users:suspend orang@perusahaan.id` (memutus semua token OAuth dan menutup aksesnya ke semua aplikasi).
4. Periksa tidak ada yang tersisa: lihat bagian 4 untuk `support_sessions` dengan `closed_at IS NULL` milik orang itu (harus kosong), dan yang ia buat dan masih terbuka: `support_change_requests` berstatus `proposed`, `previewing`, `previewed`, atau `approved` (status lengkapnya `proposed`, `previewing`, `previewed`, `approved`, `rejected`, `executing`, `executed`, `failed`, `expired`, `cancelled`) dan `support_operation_approvals` berstatus `pending` atau `approved` (yang lain: `rejected`, `cancelled`, `expired`, `used`). Biarkan kedaluwarsa sendiri, paling lama 4 jam, atau batalkan.
5. **Yang tidak dicabut oleh langkah di atas**: token operasi yang sudah ditandatangani (umur paling lama 5 menit) dan pernyataan yang sedang berjalan (paling lama 15 detik). Bila perlu memutus seketika, lihat bagian 5.

## 3. Rotasi kata sandi login eksekutor

Ada tiga login server `<TENANCY_PREFIX>_support_ro_login`, `_pii_login`, `_rw_login`, satu kata sandi per mode, **berlaku untuk semua tenant di server itu**. Kata sandinya ada hanya di `TENANCY_SUPPORT_RO_URL`, `TENANCY_SUPPORT_PII_URL`, `TENANCY_SUPPORT_RW_URL` pada proses worker `support` dan proses yang menjalankan `tenants:provision`/`tenants:support-provision`; **bukan** di proses web. Rotasi kata sandi bersama runtime (`tenants:rotate-shared-password`) adalah hal lain dan tidak menyentuh login dukungan.

Kapan: terjadwal (mis. tiap 90 hari), saat seseorang yang pernah memegang `.env` keluar, atau saat dicurigai bocor.

1. Buat kata sandi baru per mode, 24 karakter atau lebih, hanya huruf, angka, `-`, `_` (mis. `openssl rand -hex 24`). Kata sandi lain ditolak oleh kode (`WrongSupportLogin`).
2. Pilih waktu sepi dan pastikan tidak ada sesi aktif (bagian 4, `closed_at IS NULL`). Selama jendela di antara langkah 4 dan 5, pernyataan yang dijalankan worker lama gagal sebagai galat "Koneksi dukungan ke database tenant tidak tersedia" (tercatat, tanpa kata sandi).
3. Ganti nilai ketiga URL di lingkungan **proses terminal** yang akan menjalankan provision. Nama pengguna dalam URL harus nama login persis.
4. Terapkan ke server: `laravel tenants:support-provision` (semua tenant) atau `laravel tenants:support-provision <slug>`. Perintah idempoten; ia menjalankan `ALTER ROLE ... LOGIN PASSWORD` dengan verifier SCRAM dari kata sandi di URL (kata sandi tidak pernah tertulis di pernyataan), untuk ketiga login. Ada satu login per mode untuk seluruh server, jadi satu kali jalan sudah cukup.
5. Ganti URL yang sama di lingkungan worker `support` lalu mulai ulang worker: `laravel queue:work --queue=support`.
6. Verifikasi: `laravel tenants:audit-privileges` harus lulus dengan tiga `Pengecualian: ...` (tiga login), lalu buka satu sesi baca-saja uji dan jalankan `SELECT 1`.
7. Hapus kata sandi lama dari tempat penyimpanan rahasia. Tidak ada tempat lain yang menyimpannya di platform.

Bila URL tidak diisi pada proses yang menjalankan `tenants:support-provision`, login dibiarkan seperti adanya (tidak ditutup, tidak diganti). Untuk **menutup** login sama sekali: `laravel tenants:suspend <slug>` per tenant menutup `CONNECT` ke database tenant itu (bagian 5).

## 4. Membaca log dua sisi

Tiap aksi dukungan menulis di dua tempat yang tidak bisa diubah: **platform** (database akun) dan **tenant** (`core.support_events`, plus jejak aplikasi seperti `hrms.audit_events`). Yang mengambil bukti membaca keduanya dan mencocokkan `session_id`.

### Di platform

Antarmuka: `/superadmin/support-sessions` (sesi sendiri), `/superadmin/support-changes` (usul), `/superadmin/support-operation-approvals` (persetujuan operasi), tab **Dukungan** di halaman tenant (20 operasi dan permintaan terakhir), dan `/superadmin/audit` (jejak audit platform: `admin_support_session_opened`/`_closed`, `admin_support_change_proposed`/`_approved`/`_rejected`, `admin_support_operation_approval_*`, `admin_support_operation_run`, `support_role_granted`/`_revoked`, `support_off_hours`, `support_many_sessions`, `support_large_change`, `support_repeated_refusals`, `support_high_risk_operation`, `support_notice_failed`). Halaman hanya menampilkan sesi milik pemakai; **untuk melihat semua, baca tabel** dengan akses administrator basis data.

**SQL manual** (database akun, hanya baca):

```sql
-- Sesi satu tenant atau satu orang, terbaru dulu
SELECT s.id, s.tenant_id, u.email, s.ticket, s.mode, s.opened_at, s.expires_at, s.closed_at, s.closed_by, s.reason
FROM support_sessions s JOIN users u ON u.id = s.operator_id
WHERE s.tenant_id = :tenant OR u.email = :email ORDER BY s.id DESC;

-- Pernyataan satu sesi, termasuk yang ditolak penjaga dan yang galat
SELECT id, status, sql, refusal, error, row_count, truncated, duration_ms, created_at, finished_at
FROM support_statements WHERE session_id = :sesi ORDER BY id;

-- Peristiwa sesi dan perubahan
SELECT * FROM support_events WHERE session_id = :sesi ORDER BY id;

-- Usul perubahan: siapa mengusulkan, siapa menyetujui, hash, jumlah baris, hasil
SELECT id, session_id, proposer_id, approver_id, kind, table_name, rows_planned, preview_hash,
       status, failure, decision_note, created_at, decided_at, executed_at, sql
FROM support_change_requests ORDER BY id DESC;

-- Operasi bernama dan persetujuannya
SELECT id, tenant_id, operator_id, approver_id, approval_id, operation, params, ticket, reason, risk,
       status, http_status, outcome_code, outcome_message, jti, created_at, finished_at
FROM support_operations ORDER BY id DESC;
SELECT * FROM support_operation_approvals ORDER BY id DESC;

-- Jejak audit platform tentang dukungan
SELECT * FROM audit_events WHERE action LIKE 'admin_support%' OR action LIKE 'support_%' ORDER BY id DESC LIMIT 200;
```

### Di tenant

**SQL manual**, disambung ke database tenant (`tenants.database_name`) sebagai administrator:

```sql
-- Catatan tenant: siapa yang menulis (recorded_by = login yang sebenarnya, tidak bisa dipalsukan pemanggil)
SELECT id, session_id, kind, detail, recorded_by, created_at FROM core.support_events ORDER BY id;

-- Apa yang berubah di aplikasi oleh operasi bernama nomor :run (hrms)
SELECT * FROM hrms.audit_events WHERE meta->'support'->>'run' = :run OR correlation_id = 'sup-' || :run;
SELECT * FROM hrms.support_calls ORDER BY id DESC;
```

`kind` bernilai `opened`, `closed`, `expired`, `unmasked` (data sensitif dibaca; memuat teks pernyataannya, terpotong 500 karakter), `change_committed`, `change_failed`. `recorded_by` harus salah satu dari tiga nama login; nilai lain berarti catatan tidak ditulis lewat jalur yang ditetapkan, perlakukan sebagai insiden (bagian 6).

**Mencocokkan dua sisi**: `support_sessions.id` (platform) = `core.support_events.session_id` (tenant, dalam bentuk teks); `support_operations.id` = `hrms.audit_events.meta.support.run`; satu pernyataan tulis yang di-commit punya `change_committed` di tenant dan baris `executed` di `support_change_requests`. Selisih (di satu sisi ada, sisi lain tidak) adalah temuan.

## 5. Mencabut sesi terbuka, dari yang paling sempit

Hanya operator pemilik sesi yang bisa menutupnya dari halaman (`DELETE /superadmin/support-sessions/{id}`; orang lain mendapat 404). Bagi pengelola, urutan dari yang paling sempit:

| Kebutuhan | Perintah | Efek |
|---|---|---|
| Semua sesi satu orang, dan peran dicabut | `laravel support:revoke email` | Sesi tertutup (log dua sisi), peran hilang |
| Satu orang diblokir tanpa mengubah peran dulu | `laravel users:suspend email` | Pernyataan, usul, dan operasi orang itu langsung ditolak (status akun dibaca ulang tiap kali) dan token OAuth dicabut. Sesi baru tertutup oleh sapuan saat habis waktu |
| Satu tenant sekaligus | `laravel tenants:suspend <slug>` | `CONNECT` ketiga login ke database tenant itu dicabut dan sesi server yang sedang berjalan diakhiri (`support::close`). Tenant ditutup juga bagi anggotanya; buka lagi dengan `laravel tenants:resume <slug>` |
| Semua aksi dukungan, seluruh platform | Hentikan worker `queue:work --queue=support` dan kosongkan `TENANCY_SUPPORT_RO_URL`, `TENANCY_SUPPORT_PII_URL`, `TENANCY_SUPPORT_RW_URL` di lingkungannya | Pernyataan menunggu di antrean (`queued`); tanpa URL tidak ada sambungan. Login server tetap ada; tutup dengan `tenants:suspend` per tenant bila perlu memutus sambungan yang sudah terbuka |
| Sapuan waktu habis segera | `laravel support:expire-sessions` | Menutup sesi yang sudah lewat waktu, menandai usul dan permintaan persetujuan yang kedaluwarsa (berjalan tiap menit oleh scheduler) |

Penting: **token operasi yang sudah ditandatangani tidak dapat dicabut** sebelum 5 menit habis (batas yang tercatat di [akses dukungan](support-access.md)); satu-satunya penahan adalah mematikan aplikasi tenant atau menunggu. Dan pernyataan yang sedang berjalan saat sesi ditutup tidak dibatalkan di server; hasilnya dibuang dan batasnya 15 detik.

## 6. Dugaan penyalahgunaan

**Pemicu**: peringatan ke `support_admin` (`support_off_hours`, `support_many_sessions`, `support_large_change`, `support_repeated_refusals`, `support_high_risk_operation`, `support_many_operations`, `support_repeated_operation_refusals`); laporan pemilik tenant setelah menerima surel "kolom sensitif dibuka" atau "perubahan dikomit" yang tidak dikenal; selisih antara dua sisi log; catatan tenant dengan `recorded_by` bukan salah satu dari tiga login.

| Langkah | Siapa | Tindakan |
|---|---|---|
| 1. Hentikan | Pengelola server | Bagian 5: `support:revoke` orang yang dicurigai (menutup sesi dan mencabut peran); bila tidak jelas siapa atau tenantnya, `tenants:suspend <slug>`. Jangan menghapus apa pun; tabel log memang tidak bisa dihapus |
| 2. Amankan bukti | Pengelola server, disaksikan `support_admin` | Ekspor baca-saja seluruh baris bagian 4 untuk orang, tenant, dan rentang waktu itu, dari **kedua sisi**, dan simpan di luar server yang sama. Jalankan `laravel tenants:backup <slug>` (satu tenant). **Awas**: `laravel tenants:backup` tanpa slug mencadangkan database akun **dan semua tenant**, bukan hanya akun (`console/tenants.rs`, `create_backup`); itu lama dan berat di server besar, jadi pilih dengan sengaja. Untuk mengawetkan keadaan saat itu secukupnya, cadangkan tenant yang terdampak dan, bila perlu, seluruhnya di jam sepi (tujuh berkas terakhir saja disimpan; salin keluar) |
| 3. Tentukan cakupan | `support_admin` | Semua sesi, usul, operasi orang itu pada periode yang diduga: pernyataan (`support_statements.sql`), usul (`support_change_requests.sql`, `preview_hash`, `rows_planned`, penyetuju), operasi (`support_operations.params`), catatan tenant (`kind = 'unmasked'` menyebut pernyataan yang membaca data sensitif). Cocokkan dua sisi; catat selisihnya |
| 4. Periksa penyetuju | `support_admin` | Setiap komit bermuatan butuh orang kedua. Periksa pemohon dan penyetuju: apakah keduanya terkait (tiket sama, waktu berdekatan, alasan salinan)? Penyalahgunaan dengan persetujuan orang kedua adalah risiko yang diterima di spec (§8); di sini bukti paling penting |
| 5. Periksa integritas | Pengelola server | `laravel tenants:audit-privileges` (harus lulus; juga memeriksa trigger, bagian 10). Bila gagal atau trigger mati, naikkan ke insiden keamanan di [penanganan insiden](sso-incidents.md) |
| 6. Pulihkan data bila perlu | Pengelola server dengan pemilik tenant | Perubahan dukungan tidak punya operasi "urungkan" otomatis. Pemulihan berarti usul perubahan baru (dengan dua orang) atau `laravel tenants:restore <berkas>` ke database **baru** untuk dibandingkan (database aktif tidak disentuh) |
| 7. Beri tahu | Pemilik bisnis dan `support_admin` | Pemilik tenant dihubungi dengan isi catatan tenant (waktu, tiket, tabel, jumlah baris); surel otomatis tidak memuat nilai data |
| 8. Tindak lanjut | `support_admin` | Putar kata sandi login (bagian 3) bila ada dugaan kebocoran; `support:revoke`/`users:suspend` sesuai hasil; tambahkan aturan atau peringatan bila ada pola baru |

## 7. Sesi atau operasi macet

| Gejala | Penyebab umum | Yang dilakukan |
|---|---|---|
| Pernyataan `queued` lama | Worker `support` mati atau URL login tidak diisi di worker | Jalankan `laravel queue:work --queue=support` dengan URL terisi; periksa `laravel queue:failed`. Pernyataan tidak dijalankan ulang sendiri bila status sudah `running` |
| Pernyataan `running` tidak berakhir | Proses worker mati di tengah | Tidak ada perintah. Pernyataan berbatas 15 detik di server, jadi pekerjaan di basis data selesai sendiri; baris platform tertinggal `running`. **SQL manual** yang diizinkan trigger (satu arah, `running` ke `error`): `UPDATE support_statements SET status = 'error', error = 'Ditutup manual oleh pengelola: worker mati.', finished_at = now() WHERE id = :id AND status = 'running';` dan catat di tiket |
| Sesi tidak tertutup walau sudah lewat waktu | Scheduler tidak jalan (`platform:heartbeat`) | `laravel support:expire-sessions`; periksa `laravel schedule:list` memuat `support:expire-sessions` dan `support:digest` |
| Sesi langsung tertutup saat dibuka | `RecordSupportEvent` gagal **dipasang ke antrean** (`session.rs`, `open`: hanya bila `dispatch` gagal, mis. antrean sinkron atau penyimpanan antrean mati) | Periksa antrean dan koneksinya, lalu buka sesi lagi |
| Sesi terbuka, tetapi tiap pernyataan gagal "Gagal menulis catatan sesi di database tenant; pernyataan tidak dijalankan." | Dengan antrean database atau redis, `dispatch` berhasil lalu pekerjaan `RecordSupportEvent` **gagal kemudian di worker** (`run_support_statement.rs`): sesi tetap terbuka sampai 60 menit (tidak menutup diri) dan setiap pernyataan mencoba menulis catatan `opened` lagi dan gagal (`executor.rs`) | Periksa berurutan: (1) worker `support` hidup (`queue:work --queue=support`); (2) `TENANCY_SUPPORT_*_URL` terisi dan benar di worker; (3) `laravel tenants:migrate` (tabel `core.support_events` ada); (4) `laravel tenants:support-provision <slug>` (fungsi dan hak tulisnya); (5) `laravel queue:failed` memuat `RecordSupportEvent` gagal. Bila tak segera beres, tutup sesinya dari halaman sesi atau `laravel support:revoke` |
| Usul `executing` terus | Platform gagal menulis status akhir **setelah** commit | Jangan mengusulkan ulang. Baca `core.support_events` tenant untuk `change_committed` dengan `session_id`-nya (bagian 4). Bila ada, perubahan sudah terjadi. Status tidak bisa dimundurkan; catat di tiket |
| Operasi `issued` terus | Proses mati setelah memanggil aplikasi (kode `error.code` yang panjang tidak lagi menjadi sebab: dipotong 64 karakter, temuan S4-F2 diperbaiki) | Baca `hrms.audit_events` tenant dengan `meta.support.run` = id operasi. Bila ada entrinya, operasi terjadi. **Jangan menjalankan ulang** sebelum tahu. Baris tidak punya perintah penutup; **SQL manual** `UPDATE support_operations SET status = 'unknown', outcome_code = 'ditutup_manual', outcome_message = 'Ditutup manual: hasil diperiksa di audit HRMS.', finished_at = now() WHERE id = :id AND status = 'issued';` |
| Operasi `unknown` | Batas waktu 20 detik, sambungan putus, jawaban `502`/`503`/`504` yang bukan buatan HRMS (proxy menyerah), atau jawaban `200` yang bukan bentuk jawaban HRMS atas perintah itu; tidak diulang dan pemilik tenant tidak dikirimi surel "dijalankan" | Periksa audit HRMS sebelum memerintahkan lagi (teks baris sudah mengatakannya) |
| Permintaan persetujuan habis | 4 jam sejak dibuat | Ajukan ulang; tidak ada perpanjangan |

Semua pernyataan SQL manual di atas tunduk pada trigger (`finish_once`): hanya maju satu arah, dan hanya kolom hasil.

## 8. Pencadangan dan retensi log

- **Yang ada**: `laravel tenants:backup` (harian oleh scheduler) membuat `pg_dump` format kustom **terenkripsi** dengan `APP_KEY`; tanpa slug juga mencadangkan database akun. Tujuh berkas terakhir saja disimpan (`KEPT = 7` di `src/tenancy/backup.rs`). Karena `pg_dump` mencakup seluruh database, log platform (`support_*`) dan log tenant (`core.support_events`) ikut. Pemulihan: `laravel tenants:restore <berkas>` ke database **baru**.
- **Yang tidak ada**: tidak ada perintah untuk mengeluarkan atau mengarsipkan log dukungan saja, dan **tidak ada penghapusan atau pemangkasan**: tabel log sengaja tidak bisa dihapus dan `sso:prune` tidak menyentuhnya, jadi log tumbuh selamanya. Cadangan harian juga belum memenuhi target kehilangan data 15 menit (lihat [tenancy-operations](tenancy-operations.md), bagian "Sebelum production").
- **Retensi yang dianjurkan**, keputusan pemilik (belum ditetapkan di spec): simpan log dukungan minimal selama jangka audit yang berlaku bagi perusahaan; salin bulanan ke penyimpanan tak-bisa-diubah di luar server (mis. `pg_dump --table` untuk tabel `support_*` dan `core.support_events`, **perintah PostgreSQL manual**, bukan fitur aplikasi); simpan `APP_KEY` terpisah, karena tanpanya berkas cadangan tidak bisa dibuka.
- **Uji pulih**: sedikitnya sekali per kuartal, `laravel tenants:restore` satu berkas ke database baru dan periksa bahwa `core.support_events` terisi dan triggernya ada (bagian 10), lalu hapus database baru itu sebagai administrator basis data.

## 9. Daftar periksa tinjauan bulanan

Dilakukan `support_admin` bersama pengelola server; hasilnya dicatat di tiket tinjauan.

1. Daftar peran: siapa yang berperan `operator`/`approver`/`admin` sekarang (**SQL manual** `SELECT email, support_role FROM users WHERE support_role IS NOT NULL;`). Setiap nama harus masih bertugas; yang tidak, jalankan bagian 2.
2. Semua anggota berperan punya 2FA aktif (peran tanpa 2FA tidak berlaku, tetapi tetap rapikan).
3. Sesi terbuka yang lewat waktu: `SELECT id, operator_id, expires_at FROM support_sessions WHERE closed_at IS NULL AND expires_at < now();` harus kosong; bila tidak, scheduler bermasalah.
4. Sesi `pii` bulan ini: `SELECT id, operator_id, tenant_id, ticket, reason FROM support_sessions WHERE mode = 'pii' AND opened_at >= date_trunc('month', now()) - interval '1 month';`. Tiap sesi harus punya tiket yang dikenal dan alasan yang masuk akal; cocokkan dengan `kind = 'unmasked'` di tenant.
5. Komit tulis bulan ini: `SELECT id, proposer_id, approver_id, table_name, rows_planned, status FROM support_change_requests WHERE executed_at >= ...;`. Periksa yang lebih dari 100 baris (peringatan `support_large_change`) dan pasangan pemohon-penyetuju yang selalu sama.
6. Operasi berisiko tinggi (`risk = 'high'`) beserta persetujuannya: `SELECT id, operator_id, approver_id, operation, params, ticket FROM support_operations WHERE risk = 'high' AND created_at >= ...;`
7. Peringatan yang dikirim (`audit_events` dengan `action LIKE 'support_%'`) dan `support_notice_failed` (surel gagal: pemilik tenant mungkin tidak diberi tahu).
8. Penolakan penjaga berulang (`support_statements.status = 'refused'` dikelompokkan per sesi): pola percobaan terlarang.
9. Selisih dua sisi: jumlah `opened` di platform sama dengan jumlah `opened` di `core.support_events` tiap tenant (perbedaan kecil ada bila catatan di tenant gagal ditulis. Sesi itu menutup diri **hanya** bila pemasangan pekerjaan ke antrean gagal; dengan antrean database atau redis sesi tetap terbuka dan pernyataannya gagal satu per satu, bagian 7, baris "Sesi terbuka, tetapi tiap pernyataan gagal").
10. `laravel tenants:audit-privileges`: lulus, hanya tiga `Pengecualian` (perintah yang sama memeriksa trigger append-only, bagian 10). `laravel tenants:migration-status` tidak menunjukkan migrasi tertunda.
11. Setelah HRMS dirilis dengan kolom atau tabel baru, urutannya: (1) **bangun ulang dan pasang platform dari komit HRMS yang dirilis**, karena platform hanya menerapkan berkas migrasi HRMS yang ada di disk saat ia dibangun (`src/tenancy/migrator.rs`, `db::migrations!("../HRMS/database/tenant")`; `build.rs`; tes `every_column_of_the_hrms_schema_is_open_sensitive_or_hidden` menolak build yang menyisakan kolom tak terklasifikasi); bila ada migrasi pusat baru (mis. `2027_01_02_100000_link_operations_to_their_approvals.rs`, `2027_01_02_200000_allow_preview_seen_in_support_events.rs`), jalankan `laravel migrate` lebih dulu; (2) `laravel tenants:migrate` (atau tunggu `tenants:provision` per jam), lalu `laravel tenants:support-provision`; (3) baru pasang HRMS. Tanpa membangun ulang, `tenants:migrate` tidak menerapkan apa pun dan HRMS menjawab `503 tenant_not_ready` di semua rute. Aturan bangun ulang: [mengoperasikan database tenant](tenancy-operations.md#migrasi-tenant).
12. Rotasi kata sandi login: tanggal terakhir lebih baru dari 90 hari (bagian 3).
13. Cadangan: tujuh berkas terakhir ada, terenkripsi, dan satu uji pulih kuartal ini (bagian 8).
14. Queue: `laravel queue:failed` tidak memuat `RunSupportStatement`, `RecordSupportEvent`, `DryRunChange`, `ExecuteChange`.

## 10. Trigger append-only dicurigai dimatikan

**Pemeriksaan resmi: `laravel tenants:audit-privileges`.** Selain hak, perintah ini memeriksa (temuan S4-F4, diperbaiki) bahwa trigger append-only **ada dan aktif** (`pg_trigger.tgenabled = 'O'`) pada tabel log di dua tempat: di database akun, semua tabel `support_*` (`support_sessions`, `support_statements`, `support_events`, `support_change_requests`, `support_operations`, `support_operation_approvals`); dan di **tiap** database tenant, `core.support_events` serta tabel audit HRMS yang ada (`hrms.audit_events`, `hrms.audit_corrections`, `hrms.audit_legal_holds`). Perintah gagal (kode keluar 1) dan mencetak satu baris per temuan, misalnya:

```
platform: pemicu `public.support_sessions.support_sessions_no_delete` dimatikan (tgenabled = D), jadi `public.support_sessions` tidak lagi dijaga append-only
maju-jaya: pemicu `core.support_events.support_events_no_truncate` hilang, jadi `core.support_events` tidak lagi dijaga append-only
maju-jaya: pemicu `hrms.audit_events.audit_events_append_only` diubah sehingga tidak aktif seperti semula (tgenabled = R, seharusnya O)
maju-jaya: tabel log `core.support_events` tidak ada
```

Ada tiga macam temuan: **dimatikan** (`D`, `ALTER TABLE ... DISABLE TRIGGER`), **diubah** (`R` atau `A`, `ENABLE REPLICA` atau `ENABLE ALWAYS`, yang juga dianggap perubahan), dan **hilang** (`DROP TRIGGER`). Tabel log yang wajib (semua tabel platform dan `core.support_events`) yang tidak ada juga gagal. Tabel audit HRMS yang belum ada (HRMS belum dipasang atau belum dimigrasi di tenant itu) dilewati; yang ada, diperiksa. Perintah tidak mengubah apa pun dan aman dijalankan di produksi; jalankan pada tinjauan bulanan (bagian 9, butir 10), sesudah tiap `tenants:migrate`, dan bila ada dugaan. Yang **tidak** diperiksanya: isi fungsi yang dipanggil trigger (pemilik tabel dapat menggantinya), dan tabel audit HRMS yang dihapus seluruhnya. Untuk itu dan bila perintah sendiri dicurigai, pakai pemeriksaan silang SQL di bawah, hanya baca.

**Pemeriksaan silang (SQL manual, hanya baca).** Di database akun, semua trigger berikut harus berstatus `O` (aktif):

```sql
SELECT c.relname AS tabel, t.tgname, t.tgenabled
FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid
WHERE NOT t.tgisinternal AND c.relname LIKE 'support\_%'
ORDER BY c.relname, t.tgname;
```

Harus ada (nama dari migrasi): `support_sessions_no_delete`, `support_sessions_no_truncate`, `support_sessions_close_once`, `support_statements_no_delete`, `support_statements_no_truncate`, `support_statements_finish_once`, `support_events_append_only`, `support_events_no_truncate`, `support_change_requests` (`support_changes_start_as_proposals`, `support_changes_move_forward`, `support_changes_no_delete`, `support_changes_no_truncate`), `support_operations` (`support_operations_start_as_orders`, `support_operations_finish_once`, `support_operations_no_delete`, `support_operations_no_truncate`), `support_operation_approvals` (`support_approvals_start_pending`, `support_approvals_move_forward`, `support_approvals_no_delete`, `support_approvals_no_truncate`).

Di **tiap database tenant**, nilai `tgenabled` harus `O`:

```sql
SELECT n.nspname AS skema, c.relname AS tabel, t.tgname, t.tgenabled
FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace
WHERE NOT t.tgisinternal AND (
      (n.nspname = 'core' AND c.relname = 'support_events')
   OR (n.nspname = 'hrms' AND c.relname IN ('audit_events', 'audit_corrections', 'audit_legal_holds'))
) ORDER BY 1, 2, 3;
```

Harus ada `support_events_append_only` dan `support_events_no_truncate` di `core.support_events`, serta `audit_events_append_only`, `audit_events_no_truncate`, `audit_corrections_append_only`, `audit_corrections_no_truncate`, `audit_legal_holds_no_delete`, `audit_legal_holds_no_truncate`, `audit_legal_holds_release_only` di `hrms`. Nilai `D` (dimatikan), `R`, `A`, atau baris yang hilang berarti trigger diubah.

**Bila ada yang mati atau hilang:**

1. **Hentikan** aksi dukungan: bagian 5, baris "Semua aksi dukungan" dan `tenants:suspend` untuk tenant yang terdampak. Jangan menghidupkan trigger dulu; itu mengubah bukti.
2. **Amankan**: `laravel tenants:backup <slug>` dan `laravel tenants:backup`; catat keluaran pemeriksaan di atas, dan `SELECT rolname FROM pg_roles WHERE rolcanlogin;` serta pemilik tabel (`SELECT tableowner FROM pg_tables WHERE tablename = 'support_events';`). Catat juga log server PostgreSQL pada waktu yang diduga (pernyataan `ALTER TABLE ... DISABLE TRIGGER` ada di sana bila `log_statement` mencakup DDL).
3. **Tentukan pelaku**: hanya **pemilik tabel** atau superuser yang dapat mematikan trigger (role dukungan tidak bisa; `rw_cannot_truncate_or_alter_or_disable_triggers`). Di tenant, pemilik adalah role `<prefix>_t<id>_owner` (tidak bisa login; ia dipakai provisioner lewat `SET ROLE`), jadi pelakunya mengaku sebagai provisioner atau superuser. Di platform, pemiliknya pengguna basis data aplikasi.
4. **Bandingkan** log dua sisi untuk jendela waktu itu. Baris yang diubah atau dihapus tidak dapat dipulihkan dari tabel itu sendiri; bandingkan dengan cadangan terenkripsi (`tenants:restore` ke database baru) dan dengan sisi lainnya.
5. **Hidupkan kembali** hanya setelah bukti diamankan, oleh administrator basis data: `ALTER TABLE <tabel> ENABLE TRIGGER <nama>;` untuk tiap trigger yang mati (**SQL manual**, bukan perintah aplikasi). Bila trigger hilang (bukan mati), jalankan ulang migrasinya **tidak** aman (berkas yang sudah diterapkan tidak dijalankan lagi, dan tidak ada checksum); buat migrasi baru yang memulihkan trigger, atau pulihkan dari cadangan, lewat tinjauan.
6. **Naikkan** ke insiden keamanan ([penanganan insiden](sso-incidents.md)), putar kata sandi login (bagian 3) dan kata sandi bersama (`laravel tenants:rotate-shared-password`), dan beri tahu pemilik tenant terdampak.
7. **Verifikasi**: jalankan `laravel tenants:audit-privileges`; harus lulus tanpa satu pun baris pemicu. Jadikan perintah itu bagian tetap dari tinjauan bulanan (bagian 9, butir 10).
