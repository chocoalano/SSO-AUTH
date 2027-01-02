# Akses dukungan ke database tenant (fase S1 membaca, fase S2 menulis, fase S3 operasi bernama, fase S3b persetujuan operasi)

Tim dukungan membaca database satu tenant lewat konsol di platform, tanpa pernah memegang kredensial. Rancangannya ada di `docs/superpowers/specs/2026-12-31-support-database-access-design.md`. Fase S1 **membaca**; fase S2 menambah **mengubah data** lewat usul yang diuji coba, disetujui orang kedua, lalu dijalankan (bagian "Mengubah data" di bawah).

Dokumen pendamping (fase S4): [matriks keamanan, temuan, dan batas yang diketahui](support-access-security.md), [runbook operasional](support-access-runbook.md) (onboarding, rotasi kata sandi login, pencabutan sesi, dugaan penyalahgunaan, tinjauan bulanan), dan [daftar periksa uji tembus](support-access-pentest-checklist.md).

## Cara kerjanya

- Peran dukungan (`operator`, `approver`, `admin`) diberikan dari terminal dan terpisah dari superadmin. Wajib verifikasi 2 langkah.
- Operator membuka **sesi** untuk satu tenant dengan nomor tiket dan alasan. Sesi berlaku 60 menit, hanya membaca, dan hanya milik operator itu.
- Dua mode: **baca biasa** (kolom sensitif tertutup) dan **baca dengan data sensitif** (butuh alasan tambahan 20 karakter atau lebih; tiap pernyataannya dicatat di database tenant sebelum dijalankan).
- Proses web hanya menulis permintaan dan membaca hasil. Yang menjalankan adalah **worker antrean `support`**, sebagai login server `<prefix>_support_<mode>_login`, di dalam transaksi `READ ONLY`, bertindak sebagai role `<prefix>_t<id>_support_<mode>`.
- **Hak role di PostgreSQL adalah batas keamanannya.** Penjaga pernyataan (parser SQL) hanya lapis kedua. Kolom yang belum diklasifikasikan tidak diberi hak apa pun.

## Menyiapkan di server

1. Buat kata sandi untuk tiap login (24 karakter atau lebih; huruf, angka, `-`, `_`), misalnya `openssl rand -hex 24`. Satu kata sandi berbeda per mode (`ro`, `pii`, `rw`). Tanpa `TENANCY_SUPPORT_RW_URL`, login `rw` tetap `NOLOGIN` dan usul perubahan gagal dengan alasan `tanpa_login_tulis` (membaca tetap jalan).
2. Isi di lingkungan **worker `support`** dan proses yang menjalankan `tenants:provision` / `tenants:support-provision` (**bukan** proses web):
   ```
   TENANCY_SUPPORT_RO_URL=postgres://<prefix>_support_ro_login:<sandi-ro>@host:5432/postgres
   TENANCY_SUPPORT_PII_URL=postgres://<prefix>_support_pii_login:<sandi-pii>@host:5432/postgres
   TENANCY_SUPPORT_RW_URL=postgres://<prefix>_support_rw_login:<sandi-rw>@host:5432/postgres
   ```
   Nama pengguna dalam URL harus nama login persis; sistem menolak yang lain. Tanpa URL, login tetap `NOLOGIN`.
3. Pastikan `TENANCY_PREFIX` paling panjang 17 karakter (nama role terpanjang harus muat 63 karakter).
4. Cache bawaan harus **redis** (`CACHE_STORE=redis`) dan dipakai bersama oleh proses web dan worker. Hasil bacaan hanya disimpan di cache selama 10 menit; bila cache bawaan berupa tabel di database platform, hasil ditolak untuk disimpan.
5. Jalankan `laravel tenants:migrate` (migrasi core baru `allow_change_events` melebarkan jenis catatan tenant) lalu `laravel tenants:support-provision` (semua tenant) atau `laravel tenants:support-provision <slug>`. Perintah ini idempoten: membuat tiga role dukungan, tiga login, hak baca per kolom sesuai klasifikasi, dan `core.support_events`, serta melucuti login tunggal rancangan lama bila masih ada. Ulangi setiap kali HRMS menambah kolom atau tabel.
6. Jalankan `laravel tenants:audit-privileges`. Hasil yang benar menyebut tiga login sebagai satu-satunya pengecualian (`Pengecualian: ...`) dan lulus tanpa pelanggaran; hak tulis role `_support_rw` diperiksa terhadap daftar `WRITABLE`, kolom demi kolom.
7. Jalankan worker: `laravel queue:work --queue=support` (di dev sudah termasuk di `npm run dev`). Scheduler menutup sesi yang habis waktunya dan menandai usul yang kedaluwarsa lewat `support:expire-sessions` tiap menit, dan mengirim ringkasan harian sesi baca-saja ke pemilik tenant lewat `support:digest`.

## Memakainya

1. Beri peran: `laravel support:grant orang@perusahaan.id operator` (email harus sudah terverifikasi; orangnya mengaktifkan verifikasi 2 langkah dari halaman akun).
2. Buka `/superadmin/support-sessions` (atau tab **Dukungan** di halaman tenant, bagi yang berperan dukungan), pilih tenant, isi tiket dan alasan, masukkan kode authenticator bila diminta. Untuk mode data sensitif, alasan tambahan paling sedikit 20 karakter; alasan sesi dan alasan tambahan digabung (beserta kalimat penyambungnya) paling banyak 1.000 karakter, dan galatnya tampil di kolom alasan tambahan.
3. Tulis satu pernyataan `SELECT`, `WITH ... SELECT`, `VALUES`, atau `EXPLAIN` (tanpa `ANALYZE`). `WITH RECURSIVE` ditolak karena bisa membuat baris tanpa henti. Paling banyak 1.000 baris (dipotong dengan tanda), tiap sel paling banyak 4.096 karakter (dipotong di server sebelum dikirim), 15 detik, tunggu kunci 5 detik. Waktu pada hasil memakai UTC. Nama tabel dituliskan dengan skema, misalnya `hrms.employees`.
4. Tutup sesi bila selesai, atau biarkan berakhir sendiri. Mencabut peran (`laravel support:revoke email`) menutup semua sesi terbuka orang itu.

## Yang tercatat

| Di mana | Apa |
|---|---|
| Platform, `support_sessions` | siapa, tenant, tiket, alasan, mode, mulai, berakhir, cara berakhir (tidak bisa dihapus; hanya bisa ditutup sekali) |
| Platform, `support_statements` | teks lengkap tiap pernyataan, termasuk yang ditolak penjaga dan yang galat; status, jumlah baris, kolom yang diminta, durasi, pesan galat (tanpa nilai data) |
| Platform, `support_events` | dibuka, ditutup, kedaluwarsa, data sensitif dibuka, dan (`preview_seen`) tiap kali orang selain pengusul membaca pratinjau sebuah usul perubahan (hanya di platform, tidak di tenant) |
| Platform, `audit_events` | `admin_support_session_opened` / `_closed`, `support_role_granted` / `_revoked`, dan `admin_support_operation_approval_viewed` tiap kali orang selain pemohon membuka halaman permintaan persetujuan operasi (tabel ini tidak dijaga trigger append-only) |
| Tenant, `core.support_events` | dibuka, ditutup, kedaluwarsa, dan tiap pernyataan di sesi data sensitif; ditulis lewat fungsi `core.record_support_event` yang mencatat login yang sebenarnya; tidak bisa diubah atau dihapus oleh role dukungan maupun aplikasi; pemilik tabel (atau superuser) masih dapat `ALTER TABLE ... DISABLE TRIGGER`, yang tidak dicegah PostgreSQL tetapi terdeteksi `tenants:audit-privileges` |

**Tidak tercatat di database platform:** nilai hasil bacaan. Hasil hanya ada di cache 10 menit dan hanya terbaca oleh operator sesi itu (dan dibuang saat sesi ditutup).

## Batas yang diketahui

- Penjaga pernyataan bukan batas keamanan; hak role yang menentukan. Batas ruang sementara PostgreSQL (`temp_file_limit`) tidak dipasang pada role dukungan: parameter itu hanya dapat diatur superuser, sedangkan jalur provisioning memakai pengguna dengan `CREATEROLE` dan `CREATEDB` saja (dicoba di PostgreSQL 18: `permission denied to set parameter "temp_file_limit"`). Yang membatasi pemakaian sumber daya adalah `statement_timeout` 15 detik, 1.000 baris, dan penolakan `WITH RECURSIVE`, `generate_series`, `repeat`, dan sejenisnya. Pengelola server yang punya superuser dapat memasangnya sendiri: `ALTER ROLE "<prefix>_t<id>_support_ro" SET temp_file_limit = '256MB'` (dan `_pii`, `_rw`), tetapi `SET ROLE` di transaksi tidak memakai setelan role, jadi pasang juga pada tiga login server. Kesalahan hak role adalah risiko terbesar, karena itu ada tes hak terhadap database sungguhan dan `tenants:audit-privileges` memeriksa hak efektif tiap kolom terhadap klasifikasi.
- `TABLE x` dan beberapa bentuk kunci (`FOR NO KEY UPDATE`) tidak terbaca parser dan ditolak.
- Pernyataan yang sedang berjalan saat sesi ditutup tidak dibatalkan di server; hasilnya dibuang dan pernyataan dicatat galat (paling lama 15 detik).
- Nilai yang dikutip database dalam pesan galat tertentu tidak disimpan: hanya galat tentang pernyataan itu sendiri (kelas 42), batas waktu, dan kunci yang dikutip.
- Catatan di tenant ditulis oleh worker. Bila worker mati, pernyataan menunggu di antrean; bila catatan tenant gagal ditulis, pernyataan tidak dijalankan.
- Katalog sistem PostgreSQL (nama tabel dan role) tetap terbaca oleh role dukungan, seperti role runtime; isi data tidak.
- Klasifikasi kolom HRMS ikut dikompilasi: bila HRMS menambah kolom, tes `every_column_of_the_hrms_schema_is_open_sensitive_or_hidden` gagal sampai seseorang memutuskan kolom itu terbuka, sensitif, atau tersembunyi.
- Orang yang berniat jahat dan berperan dukungan tetap bisa membaca data yang terbuka baginya; dibatasi tiket, alasan, 2FA, batas waktu, log yang tak bisa diubah, dan (untuk data sensitif) catatan di tenant.
- Mengubah data lewat konsol hanya untuk tabel dan kolom di `WRITABLE` (di bawah). Mengubah peran dan izin hanya lewat operasi bernama (bagian "Operasi bernama").

## Mengubah data (fase S2)

Perubahan data tidak dijalankan langsung. Alurnya: **usul, uji coba, persetujuan orang kedua, eksekusi**. Tidak ada transaksi yang ditahan terbuka di antara langkah-langkahnya.

1. **Usul.** Di halaman sesi (sesi baca biasa atau sensitif sama saja), operator menulis satu pernyataan `INSERT ... VALUES`, `UPDATE ... WHERE`, atau `DELETE ... WHERE` pada **satu tabel**, tanpa `JOIN`, subkueri, CTE, alias, `RETURNING`, atau fungsi di luar daftar putih. Fungsi waktu (`now()`, `current_date`, dan sejenisnya) ditolak karena jawabannya berbeda tiap dijalankan; tulis tanggal dan jamnya langsung. Penjaga menulis ulang pernyataan dari pohon yang sudah dinilai dan menambahkan `RETURNING`. Usul berlaku **4 jam** dan hanya selama sesi induknya masih terbuka.
2. **Uji coba.** Worker `support` menjalankannya sebagai role `_support_rw` dalam transaksi `REPEATABLE READ` (`statement_timeout` 15 detik, `lock_timeout` 5 detik, `idle_in_transaction_session_timeout` 10 detik) lalu **membatalkannya (ROLLBACK)**. Hasilnya: jumlah baris, cuplikan sebelum dan sesudah, dan **hash pratinjau** (SHA-256 atas tabel, jenis, dan seluruh baris sebelum dan sesudah; untuk `INSERT` id tidak ikut karena uji coba memakai habis nomor urut). Tidak ada baris yang kena: ditolak. Lebih dari **10.000 baris**: ditolak walau disetujui admin. Lebih dari **1.000 baris**: hanya admin dukungan yang boleh menyetujui.
3. **Pratinjau** (cuplikan nilai) hanya ada di cache 4 jam (`support:preview:<id>`), terbaca oleh pengusul dan penyetuju; database platform hanya menyimpan jumlah baris, tabel, jenis, dan hash. Kolom sensitif **tidak ada** di pratinjau: role tulis tidak bisa membacanya, jadi hanya disebut namanya.
4. **Persetujuan.** Orang kedua (peran `approver` atau `admin`, **bukan** pengusul) membuka `/superadmin/support-changes`, melihat pratinjau, lalu menyetujui; persetujuan membawa hash yang dilihatnya. Hash berubah (uji coba ulang tidak terjadi; pratinjau baru berarti usul baru) atau usul kedaluwarsa atau sesi induk tertutup: ditolak. Pratinjau harus masih ada di cache saat menyetujui; bila sudah hilang (tergusur atau cache dimulai ulang), persetujuan ditolak dan pengusul diminta membuat ulang usulnya, supaya tak seorang pun menyetujui baris yang tidak pernah ia lihat. Tiap pembacaan pratinjau oleh orang selain pengusul ditulis ke `support_events` platform (`preview_seen`, dengan id pengguna); akses penyetuju tidak dibatasi. Dua orang menyetujui serentak: tepat satu berhasil. Menolak butuh alasan dan final. Pengusul bisa membatalkan sampai usul dijalankan.
5. **Eksekusi.** Job `ExecuteChange` memastikan sekali lagi (tepat sebelum commit, dalam transaksi yang sama) bahwa pengusul dan penyetuju masih berperan, sesi masih terbuka, dan usul belum kedaluwarsa. Ia menjalankan ulang, menghitung hash yang sama, dan **meng-COMMIT hanya bila hash dan jumlah baris sama dengan yang disetujui**; bila beda atau ada galat, ROLLBACK dan usul berstatus `failed` dengan alasan (`hasil_berbeda`, `kunci`, `waktu_habis`, `ditolak_database`, dan seterusnya). Catatan `change_committed` ditulis ke `core.support_events` tenant **di transaksi yang sama**, jadi perubahan tidak bisa tersimpan tanpa catatannya. Job yang terkirim dua kali menjalankan sekali.

### Yang boleh diubah (`WRITABLE`)

Daftar ini ada di `src/tenancy/support/classification.rs` dan menjadi hak kolom role `_support_rw` (`tenants:support-provision` memberi dan mencabutnya; `tenants:audit-privileges` memeriksanya). Mulai dari yang paling sempit; yang diragukan tidak ada di sini.

| Tabel | `INSERT` kolom | `DELETE` | `UPDATE` kolom |
|---|---|---|---|
| `departments` | `tenant_id`, `code`, `name`, `created_at`, `updated_at` | tidak | `name`, `archived_at`, `updated_at` |
| `positions` | `tenant_id`, `code`, `title`, `level`, `quota`, `created_at`, `updated_at` | tidak | `title`, `quota`, `archived_at`, `updated_at` |
| `employees` | (tidak ada) | tidak | `full_name`, `hire_date`, `updated_at` |

Kolom baris baru adalah daftar `insert_columns` yang eksplisit, bukan "semua kolom terbuka". Sengaja tidak ada di daftar itu: `departments.head_employee_id` dan `parent_id`, dan `positions.department_id`. Di HRMS kolom itu menentukan siapa yang menyetujui dan siapa audiens analitik (kepala departemen dicari lewat nama departemen aktif pertama), jadi usul "arsipkan Finance" disusul "sisipkan Finance dengan `head_employee_id` = X" akan mengalihkan persetujuan. Baris baru yang menyebut kolom itu ditolak penjaga (`ColumnNotWritable`) dan, bila penjaga dilewati, ditolak PostgreSQL (`permission denied`). Departemen atau jabatan yang butuh kepala, induk, atau departemen diatur lewat layar HRMS, bukan konsol.

**Batas yang diketahui**: `UPDATE name` bersama `archived_at` pada departemen tetap dapat memengaruhi pencarian kepala departemen (`head_of`), karena `name` adalah kunci bisnis aplikasi. Yang menahannya adalah persetujuan orang kedua, pratinjau yang menunjukkan baris sebelum dan sesudah, peringatan ke pemilik tenant, dan log permanen; bukan hak kolom.

Role `_support_rw` juga membaca kolom **terbuka** dari tiga tabel itu (untuk `WHERE` dan `RETURNING`), tidak lebih. Sengaja tidak ada: peran dan izin (`roles`, `model_has_*`, `permissions`), `employee_access`, `employees.status`/`user_id`/`employee_number`/`department`/`position`/`deleted_at`, `reporting_lines`, dan semua gaji, absensi, cuti, rekrutmen, dan kinerja; tabel audit, outbox, inbox, `migrations`, `tenant_identity`, skema `tenancy`, dan kolom sensitif tidak pernah. Tidak ada `DELETE` di mana pun, dan tidak ada karyawan baru.

### Peringatan dan pemberitahuan

- Ke **support_admin** (surel `SupportAlert` dan baris `audit_events` bertanda tenant): perubahan lebih dari 100 baris (`support_large_change`); sesi di luar 07.00 sampai 19.00 WIB Senin sampai Jumat (`support_off_hours`; jam tenant tidak diketahui platform, jadi satu jam untuk semua); sesi ke-4 oleh satu orang pada satu tenant dalam 24 jam (`support_many_sessions`); lima penolakan penjaga dalam 10 menit, sekali per jendela (`support_repeated_refusals`).
- Ke **pemilik tenant** (peran `owner` aktif; hanya diberi tahu, tidak diminta menyetujui): saat perubahan dikomit, saat kolom sensitif dibuka (sekali per sesi), dan ringkasan harian sesi baca-saja. Surel hanya memuat tenant, waktu, tabel, jumlah baris, nomor tiket, dan nama operator, **tanpa** nilai data.
- Surel yang gagal terkirim tidak membatalkan apa pun: dicatat sebagai `support_notice_failed`.

### Yang tercatat tambahan

`support_change_requests` (platform, tidak bisa dihapus; hanya bergerak maju lewat tepi status yang diizinkan trigger; `sql`, pemohon, dan pratinjau yang sudah dibuat tidak bisa diganti; `CHECK` pemohon bukan penyetuju), `support_events` jenis `change_*` dengan `change_request_id`, `support_statements` untuk eksekusi (dengan `change_request_id`), `audit_events` `admin_support_change_proposed/approved/rejected`, dan `core.support_events` tenant jenis `change_committed` / `change_failed`.

### Batas yang diketahui (S2)

- Hash melindungi dari **perubahan di kolom terbuka** antara uji coba dan eksekusi; perubahan di kolom sensitif baris yang sama tidak terlihat oleh role tulis dan tidak ikut hash (perubahannya tidak berpengaruh pada apa yang disetujui).
- `tenant_id` pada `INSERT` ditulis operator; platform tidak tahu id lokal HRMS, jadi penjaga tidak memeriksanya (ia hanya salah satu kolom di `insert_columns`). Penyetuju melihatnya di pratinjau; baris dengan `tenant_id` lain tidak terlihat oleh HRMS yang menyaring menurut tenant aktif.
- Hanya satu uji coba per usul. Pratinjau yang lewat 4 jam (atau hilang dari cache) berarti usul baru, dan usul itu tidak bisa disetujui lagi.
- Bila platform gagal menulis status akhir **setelah** commit, usul tertinggal `executing` (job ulang tidak menjalankan lagi; perubahan sudah tercatat di tenant). Periksa `core.support_events` tenant sebelum mengusulkan ulang.
- Penjaga bukan batas keamanan: yang menentukan hak kolom role `_support_rw`, trigger tabel audit, dan hash.
- Ketiga tabel di `WRITABLE` tidak punya trigger audit HRMS; perubahan lewat konsol **tidak** menulis `audit_events` HRMS atau outbox, hanya catatan dukungan di atas. Itu alasan peran/izin dan tabel dengan aturan bisnis ditinggalkan untuk operasi bernama (S3).

## Operasi bernama (fase S3, jalur 1)

Untuk yang rutin dan yang punya aturan bisnis (peran, izin, akses karyawan) platform tidak menyentuh database tenant sama sekali: ia memerintahkan aplikasi tenant menjalankan **satu operasi bernama**, lewat use case yang dipakai layar biasa. Konsol SQL (S1 dan S2) tidak punya hak pada tabel peran dan izin, jadi operasi ini satu-satunya jalur mengubah peran.

### Alur

1. Operator dukungan membuka tab **Dukungan** pada halaman tenant, kartu **Operasi dukungan**: memilih operasi, mengisi tiket dan parameter (nomor karyawan, peran atau izin), lalu **Jalankan operasi**, menulis alasan (20 sampai 1.000 karakter) dan kode authenticator (seperti perubahan lain di panel).
2. Platform memeriksa peran dan 2FA operator dari database, memvalidasi parameter terhadap katalog (kunci di luar skema ditolak), memeriksa tenant (aktif, berdatabase, HRMS aktif) dan klien HRMS (tepat satu, aktif, berahasia, beralamat peristiwa), menulis satu baris `support_operations`, dan menandatangani token `support+jwt` (RS256, dengan kunci `signing_keys` yang sama; paling lama 5 menit, sekali pakai).
3. Platform memanggil `POST <asal events_uri HRMS>/api/v1/hrms/support/operations/<operasi>` dari proses web (tanpa kredensial database), 20 detik, tanpa pengalihan dan **tanpa percobaan ulang otomatis**.
4. HRMS memeriksa tanda tangan (lewat `sso-sas`), mencocokkan operasi, tenant, dan hash parameter, menghabiskan `jti` di tabel `support_calls` tenant, lalu menjalankan use case dengan aktor dukungan. Setiap entri audit tenant yang ditulis membawa `meta.support` (via "dukungan platform", operasi, tiket, alasan, persetujuan, `run`, `jti`) dan `correlation_id` `sup-<run>`.
5. Baris `support_operations` ditutup sekali dengan status akhir (`succeeded`, `refused`, `failed`, `unknown`).

### Katalog v1

| Operasi | Parameter | Risiko | Persetujuan |
|---|---|---|---|
| `employees.role.add` | `employee_number`, `role` | tinggi | ya |
| `employees.role.remove` | `employee_number`, `role` | sedang | tidak |
| `employees.permission.grant` | `employee_number`, `permission` | tinggi | ya |
| `employees.permission.revoke` | `employee_number`, `permission` | sedang | tidak |
| `employees.access.revoke` | `employee_number` | sedang | tidak |

Peran yang boleh: `employee`, `hr_officer`, `hr_manager`. `permissions.manage` dan `audit.manage` tidak pernah dapat diberi atau dicabut dukungan (HRMS menolak `not_for_support`). Operasi hanya menyentuh anggota tenant: karyawan tanpa akun yang pernah masuk ditolak `no_account`. **Tidak ada operasi koreksi data** (menunggu daftar 10 permintaan support yang paling sering) dan **tidak ada event outbox** (use case izin dan akses tidak menerbitkannya hari ini).

**`role.add` dan `permission.grant` butuh persetujuan orang kedua** dan tidak bisa dijalankan dari kartu biasa: tombolnya berubah menjadi **Ajukan persetujuan**, dan rute langsungnya menolak dengan pesan "Operasi ini butuh persetujuan orang kedua. Ajukan permintaan persetujuan lebih dulu; operasi baru berjalan setelah disetujui." Ketiga operasi yang mengurangi hak tidak pernah butuh persetujuan.

### Meminta dan menyetujui operasi (fase S3b)

1. **Meminta.** Operator memilih operasi yang butuh persetujuan di kartu Operasi dukungan, mengisi tiket dan parameter, lalu **Ajukan persetujuan** (alasan 20 sampai 1.000 karakter dan kode authenticator). Platform memeriksa permintaan seperti memeriksa perintah (peran dan 2FA dibaca dari database, tiket, alasan, parameter terhadap katalog, tenant siap, klien HRMS ada), menulis satu baris `support_operation_approvals` berstatus `pending` beserta parameter persis dan hash SHA-256-nya, dan mengirim surel ke semua penyetuju dan admin dukungan **selain pemohon** (surelnya tidak memuat parameter).
2. **Menyetujui.** Orang lain yang berperan `approver` atau `admin` membuka antrean `/superadmin/support-operation-approvals`, membaca parameter persisnya, lalu **Setujui** (atau **Tolak** dengan alasan, final). Persetujuan membawa hash yang dilihat penyetuju; hash berbeda, permintaan kedaluwarsa, atau sudah diputuskan: ditolak. Peran penyetuju, 2FA, dan akunnya dibaca ulang dari database pada saat klik. Dua orang menyetujui serentak: tepat satu berhasil. CHECK tabel juga menolak penyetuju yang sama dengan pemohon.
3. **Menjalankan.** Setelah disetujui, **pemohon sendiri** menekan **Jalankan** di halaman permintaannya (dengan kode authenticator bila perlu). Persetujuan tidak otomatis menjadi tindakan: pemohon mengonfirmasi terakhir kali bahwa parameternya benar dan ia masih bertugas. Saat itu platform membaca ulang peran pemohon **dan** penyetuju, memeriksa tenant dan klien, lalu menandatangani token biasa (paling lama 5 menit, sekali pakai) yang membawa klaim `approval` (id permintaan) dan `approver` (`public_id` penyetuju). Tenant dan parameter diambil dari baris permintaan, tidak dari masukan.
4. **Sekali pakai.** Persetujuan habis terpakai **saat token ditandatangani**, apa pun jawaban HRMS (berhasil, ditolak, gagal, atau tak ada jawaban). Bila penyetuju dicabut perannya, atau tenant tidak siap, **sebelum** token ditandatangani, permintaan tetap `approved` dan belum terpakai. Proses yang mati di antara penulisan baris `support_operations` dan penandaan `used` dirapikan pada klik berikutnya, tanpa token kedua. Dua klik serentak menghasilkan tepat satu token (indeks unik `approval_id`).
5. **Masa berlaku.** 4 jam sejak permintaan dibuat (menunggu dan menunggu dipakai sekaligus); sesudahnya `expired`, dan harus diajukan ulang. `support:expire-sessions` menandainya; penolakan kedaluwarsa tetap berlaku walau perintah terjadwal belum jalan. Pemohon boleh membatalkan selama belum dipakai.
6. **HRMS** menambah satu lapis: klaim `approver` wajib bila `approval` terisi (dan terlarang bila kosong), dan satu `approval` hanya bisa dipakai sekali per tenant di buku `support_calls` (`409 approval_used`). HRMS tidak dapat memeriksa bahwa persetujuan itu ada; ia mempercayai tanda tangan platform. `meta.support` di audit tenant memuat `approval` dan `approver`.

Yang dicatat: tabel `support_operation_approvals` (tidak bisa dihapus; satu arah; parameter dan hash beku), `support_operations` (`approval_id`, `approver_id`), `audit_events` platform (`admin_support_operation_approval_requested`, `_approved`, `_rejected`, `_cancelled`, `admin_support_operation_run`, dan `support_operation_approval_expired`), dan audit tenant. Tab tenant menampilkan 20 permintaan terakhir tenant itu.

### Menambah operasi baru

Kerangkanya tidak perlu diubah; satu operasi baru adalah data dan satu berkas:

1. **Platform:** satu entri di `CATALOG` (`operation_catalog.rs`) dan ukuran larik statisnya; parameter memakai `ParamKind` yang ada (tipe baru berarti satu varian dan satu cabang `check`). `approval: true` cukup untuk memakai seluruh alur persetujuan, antrean, surel, dan audit tanpa kode lain. Operasi berpersetujuan tidak boleh berisiko `low` (dijaga tes).
2. **HRMS:** satu varian `Operation`, satu `Spec` (aksi audit, keputusan event, `approval`), satu berkas di `application/services/support/`, satu cabang `catalog::run` dan satu cabang `support_command`.
3. Dua tes bernama per operasi (`<nama>_is_audited_as_support`, `<nama>_refuses_another_tenants_employee`), dipaksa `every_operation_has_the_two_required_tests`.
4. Larik literal di kedua tes keselarasan (`the_catalog_flags_are_exactly_the_ones_hrms_serves` di platform, `the_approval_flags_are_exactly_the_ones_the_platform_catalog_lists` di HRMS) dan di `Operation::ALL`.
5. Kontrak OpenAPI HRMS (`openapi_hrms_core.yaml`).
6. Bila operasi menyentuh kolom baru di skema HRMS, jalankan `support_classification`: SSO-AUTH meng-compile migrasi HRMS, jadi kolom baru harus diklasifikasikan.

### Membaca log dua sisi

- Platform: tabel `support_operations` (tidak bisa dihapus; satu arah `issued` ke satu status akhir) memuat operator, tenant, operasi, parameter, hash, tiket, alasan, risiko, persetujuan, `jti`, status, kode HTTP, kode dan pesan hasil (pesan dipotong 255). Tidak memuat token. Halaman tenant menampilkan 20 terakhir; `GET /superadmin/support-operations/{id}` satu baris (milik sendiri, atau semua bagi admin dukungan).
- Tenant: `audit_events` dengan `meta.support.run` = `support_operations.id` dan `correlation_id` `sup-<run>`; `support_calls` (`jti`, operasi, aktor, tiket, status).
- Peringatan ke admin dukungan (sekali per jam per jenis, operator, dan tenant): operasi berisiko tinggi yang berhasil (`support_high_risk_operation`), lebih dari 3 operasi dalam 24 jam (`support_many_operations`), 3 atau lebih yang ditolak atau gagal dalam sejam (`support_repeated_operation_refusals`). Pemilik tenant diberi tahu (surel) setelah operasi berhasil, dengan nama operasi, tiket, dan alasan.

### Hasil tak jelas

Batas waktu atau sambungan putus dicatat `unknown` dan **tidak diulang**: operasi mungkin sudah berjalan. Hal yang sama berlaku untuk jawaban `502`, `503`, atau `504` yang bukan buatan HRMS (tanpa `error.code`, biasanya dari reverse proxy yang menyerah padahal HRMS mungkin sudah menjalankannya) dan untuk jawaban `200` yang isinya bukan jawaban HRMS atas perintah itu (`data.operation` harus sama dengan operasi yang dikirim dan `data.summary` harus teks): keduanya `unknown`, pesannya menyuruh memeriksa audit sebelum mengulang, dan pemilik tenant **tidak** dikirimi surel "dijalankan". Jawaban `503` buatan HRMS sendiri (mis. `tenant_not_ready`) tetap `failed`, karena HRMS mengatakan tidak menjalankannya. Periksa `audit_events` tenant (`meta.support.run`) sebelum memerintahkan lagi. Perintah yang sudah terbit tidak bisa dicabut bila peran dicabut dalam 5 menit itu; batasnya umur token.

### Batas yang diketahui (S3)

- Kirim ulang undangan dan token dukungan sebagai aktor di API `app-access` (T9) ditunda: itu melebarkan API platform tanpa diperlukan oleh keempat operasi lain.
- HRMS yang belum dimigrasi (`support_calls`) menjawab `503 tenant_not_ready` untuk **semua** rutenya sampai `tenants:migrate` menerapkan migrasi terbarunya, karena `NEWEST_MIGRATION` dinaikkan. Fase S3b menaikkannya lagi (`add_approval_to_support_calls`). **Urutan rilis yang benar**: platform hanya menerapkan berkas migrasi HRMS yang **ada di disk saat biner platform dibangun** (`src/tenancy/migrator.rs` memakai `db::migrations!("../HRMS/database/tenant")`, dan `build.rs` memantau folder itu), jadi (1) bangun dan pasang platform dari komit HRMS yang akan dirilis, termasuk migrasi pusat baru `database/migrations/2027_01_02_100000_link_operations_to_their_approvals.rs` dan `2027_01_02_200000_allow_preview_seen_in_support_events.rs` (migrasi platform lebih dulu: `laravel migrate`); (2) jalankan `laravel tenants:migrate` untuk **semua** tenant (atau tunggu `tenants:provision` terjadwal per jam); (3) baru pasang HRMS. Tanpa membangun ulang platform, `tenants:migrate` tidak menerapkan apa pun dan HRMS menjawab `503 tenant_not_ready` di semua rute tenant yang belum bermigrasi. Aturan bangun ulang ada di [mengoperasikan database tenant](tenancy-operations.md#migrasi-tenant).
- `support_calls` ditandai `HIDDEN` di klasifikasi konsol SQL sampai pemilik meninjaunya.

### Batas yang diketahui (S3b)

- HRMS tidak dapat memeriksa bahwa persetujuan itu ada; pemegang kunci penandatangan platform dapat menulis klaim `approval` apa saja. Perlindungannya adalah kunci itu, bukan HRMS. Klaim `approver` dan buku sekali pakai hanya menutup pemakaian ulang dan memperjelas jejak.
- Token yang sudah terbit (paling lama 5 menit) tidak dapat dicabut bila pemohon atau penyetuju dicabut perannya sesudah penandatanganan.
- Persetujuan berlaku 4 jam sejak permintaan, bukan sejak disetujui. Tidak ada batas jumlah permintaan terbuka; peringatan S3 tetap satu-satunya pengawas. Aturan penyetuju satu tingkat (`approver` atau `admin`); belum ada operasi yang hanya boleh disetujui admin.
- Parameter tersimpan di baris log platform selamanya (nomor karyawan, nama peran atau izin).
- Persetujuan tidak bisa direkayasa di proses platform (S4-F5 dan S4-F7, diperbaiki): `Approval` hanya dibentuk oleh `Approval::of(&SupportOperationApproval)` dari baris berstatus `approved` dan belum terpakai (bidangnya privat), membawa `expires_at`, dan `issue_with` menolaknya bila sudah kedaluwarsa (`ApprovalExpired`) atau bila baris di database sekarang tidak lagi berisi persetujuan yang persis sama (`ApprovalNotGranted`: baris tidak ada, sudah ditolak, dibatalkan, ditandai kedaluwarsa, atau jam aplikasi mundur). `operation_runner::run_with` hanya terlihat di `tenancy::support` sehingga satu-satunya jalan ke operasi berpersetujuan adalah `operation_approvals::carry_out`. `issue_with` tetap `pub` karena tes integrasi di `tests/` (crate terpisah) perlu memanggilnya langsung untuk meniru proses yang mati setelah token ditandatangani dan persetujuan untuk operasi lain; yang dapat diberikan kepadanya hanyalah `Approval` dari baris nyata dan ia memeriksa ulang ke database. Kunci asing `support_operations.approval_id` ke `support_operation_approvals(id)` (migrasi `2027_01_02_100000_link_operations_to_their_approvals.rs`) menutup jalur terakhir: baris operasi yang menyebut persetujuan yang tidak ada ditolak basis data. Baris lama yang yatim (bila ada di server tertentu) membuat kunci itu tetap `NOT VALID` dengan peringatan saat migrasi; periksa lalu jalankan `ALTER TABLE support_operations VALIDATE CONSTRAINT support_operations_approval_exists`.
- `outcome_code` dari jawaban aplikasi dipotong 64 karakter (bukan byte) sebelum disimpan, sama seperti pesan dipotong 255 (S4-F2, diperbaiki), sehingga baris operasi selalu berakhir dengan status yang benar.
- Hasil bacaan konsol SQL tidak terbaca lagi begitu sesi lewat waktu, tanpa menunggu sapuan (S4-F3, diperbaiki): `executor::result` memakai `is_usable`, bukan `is_closed`. Pratinjau usul perubahan (`changes::preview`) sengaja tidak terikat sesi: ia milik usul, yang punya masa berlaku sendiri, dan penyetuju tidak punya sesi.
- `tenants:audit-privileges` kini juga memeriksa trigger append-only ada dan aktif (S4-F4, diperbaiki); lihat [runbook](support-access-runbook.md#10-trigger-append-only-dicurigai-dimatikan).
