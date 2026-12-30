# Lisensi Panda Panel

Tanggal: 2026-12-30. Status: disetujui 2026-12-30.

## Maksud

Panda Panel (`chocoalano/panel`, package Laravel) dijadikan package premium. Pembeli berlangganan, mendapat license key, dan memasangnya di `.env` aplikasi Laravel mereka sebagai `PANDA_PANEL_LICENSE_KEY`. SSO-AUTH menerbitkan key, menerima pembayarannya, dan menjawab apakah sebuah key masih berlaku.

Berhasil bila:

1. Superadmin melihat semua key di `/superadmin`, dan bisa membuat, memperpanjang, mengganti, serta mencabutnya.
2. Pembeli bisa membeli dan memperpanjang sendiri, dengan syarat dan ketentuan yang jelas.
3. Panel di production terkunci tanpa key yang berlaku.
4. Gangguan di sisi penjual sampai 14 hari tidak mengunci pembeli yang sah. Apabila pembeli tidak memperpanjang, Panda Panel mengunci panelnya dengan peringatan tegas bahwa panel harus memakai key aktif.

## Kondisi sekarang

- Panda Panel belum punya pengecekan lisensi. Versi v0.5.13 publik di GitHub dan Packagist, berlisensi MIT. Versi yang sudah terbit tetap gratis; hanya versi berikutnya yang bisa premium.
- Composer tidak membaca `.env`. Key di `.env` hanya bisa diperiksa saat aplikasi berjalan.
- Tagihan di SSO-AUTH (`Invoice`) wajib punya tenant, dan langganan dicatat per tenant per aplikasi. Pembeli package belum tentu punya tenant dan bisa punya beberapa key.
- SSO-AUTH sudah bisa menandatangani JWT RS256 (`oidc::sign`), tetapi kunci lamanya dihapus sehari setelah diganti.

## Keputusan pemilik

| Hal | Keputusan |
|---|---|
| Yang dikunci | Pemakaian (key di `.env`) dan unduhan (repo Composer privat) |
| Key tidak valid | Panel production langsung terkunci, dengan mekanisme dan syarat yang jelas dan sesuai hukum |
| Cakupan | Satu key untuk satu domain production; lokal dan staging gratis |
| Masa berlaku | Langganan penuh: habis masa berarti terkunci, juga untuk versi yang sudah terpasang |
| Periode | 1, 3, 6, atau 12 bulan |
| Penerbitan | Pembeli membeli sendiri |
| Cara cek | Izin bertanda tangan |
| Refund | Penuh dalam 14 hari sejak pembelian pertama tanpa alasan, lalu key dicabut. Setelah itu hanya bila cacat atau tidak sesuai |
| Urutan | Superadmin, pembelian, package, repo |

## Pendekatan

| Cara cek | Untung | Rugi |
|---|---|---|
| **A (dipilih)**: package mengambil izin bertanda tangan sekali sehari | Tahan gangguan server; pencabutan berlaku dalam 24 jam bila situsnya bisa menghubungi server; tidak bisa dipalsukan | Package perlu menyimpan dan memeriksa izin |
| B: bertanya ke server setiap beberapa menit | Pencabutan hampir seketika | Semua pembeli bergantung pada server penjual |
| C: masa berlaku tertanam di key | Tanpa server | Tidak bisa dicabut; `.env` diganti setiap perpanjangan |

Lisensi dicatat di tabel sendiri, tidak dijadikan aplikasi katalog. Menjadikannya aplikasi katalog memaksa pembeli membuat tenant dan membatasi satu langganan per tenant.

## Varian dan harga

Diputuskan pemilik 2026-12-30. Setiap lisensi punya satu varian:

| Varian | Untuk | Per bulan | 3 bulan | 6 bulan | 12 bulan |
|---|---|---|---|---|---|
| **Single** (`single`) | Aplikasi satu usaha, tanpa panel yang dibagi per tenant | Rp 1.000.000 | Rp 3.000.000 | Rp 6.000.000 | Rp 12.000.000 |
| **SaaS** (`saas`) | Aplikasi dengan panel yang dibagi per tenant (`$panel->tenant(...)`) | Rp 3.000.000 | Rp 9.000.000 | Rp 18.000.000 | Rp 36.000.000 |

- Harga periode adalah kelipatan penuh, tanpa diskon.
- Varian disimpan di lisensi dan ikut di izin bertanda tangan. Bentuk key kedua varian sama, sehingga pindah varian tidak mengganti key dan pembeli tidak mengubah `.env`.
- Batasnya ditegakkan package lewat `Panel::hasTenancy()`: dengan key Single, panel yang dibagi per tenant terkunci dan peringatannya menyebut varian yang dibutuhkan. Panel lain di aplikasi itu tetap terbuka.
- Key SaaS terikat ke satu domain utama aplikasi, dan mencakup semua subdomain serta domain sendiri milik tenant di aplikasi yang sama. Karena itu package bertanya dengan domain utama aplikasi, bukan dengan host yang sedang dibuka tenant. Batas yang diterima: domain utama itu diisi oleh aplikasi pembeli, jadi key SaaS yang dipasang di aplikasi lain dengan domain utama yang sama tidak terlihat dari server.
- Di tahap 1 superadmin memilih varian saat membuat key dan bisa mengubahnya. Harga dan selisih bayar saat naik varian dihitung di tahap 2.

## Tahapan

Setiap tahap punya rencana dan tes sendiri. Tahap 2 sampai 4 mendapat desain sendiri sebelum dikerjakan; bagian di bawah hanya mengikat arahnya.

1. **SSO-AUTH: data lisensi, menu superadmin, API pengecekan** (dirinci di dokumen ini).
2. **SSO-AUTH: pembelian.** Harga per varian, naik varian, pesanan milik akun pengguna (terpisah dari tagihan tenant), Midtrans, halaman key milik pembeli, syarat dan ketentuan, refund, email pengingat 14, 7, dan 1 hari sebelum habis.
3. **Package Panda Panel: pengunci.** Membaca `PANDA_PANEL_LICENSE_KEY`, mengambil dan menyimpan izin, halaman terkunci, perintah artisan untuk memeriksa.
4. **Repo Composer privat** untuk versi premium. Repo baru; repo GitHub lama tetap publik karena Packagist mengunduh v0.5.x dari sana.

Pengunci (tahap 3) tidak dirilis sebelum tahap 2 selesai.

## Aturan penguncian (berlaku untuk semua tahap)

| Keadaan | Panel production |
|---|---|
| Key berlaku, domain cocok | Terbuka |
| Key kosong, tidak dikenal, dicabut, habis masa, atau domain tidak cocok | Terkunci |
| Key Single, panel dibagi per tenant | Panel itu terkunci |
| Server lisensi mati, galat, atau jawabannya tidak bertanda tangan sah | Terbuka sampai izin terakhir habis (paling lama 14 hari, tidak melewati akhir langganan) |
| Lokal dan staging | Selalu terbuka, tanpa bertanya ke server |

- Dari sisi server, hanya jawaban **bertanda tangan** yang boleh mengunci. Halaman galat, proxy, atau server yang salah tidak bisa mengunci siapa pun. Dua hal diputuskan package sendiri tanpa server: key kosong, dan izin terakhir yang sudah habis.
- Batas yang diterima: situs yang sengaja memblokir server tetap terbuka sampai izinnya habis, paling lama 14 hari. Sebaliknya, gangguan server lebih dari 14 hari, atau yang terjadi tepat setelah perpanjangan sampai melewati tanggal habis yang lama, bisa mengunci pembeli yang sah.
- Yang tertutup hanya halaman panel. Data, perintah artisan, dan bagian lain aplikasi pembeli tidak disentuh. Diputuskan 2026-12-30: bukan seluruh aplikasi, supaya situs untuk pelanggan pembeli tetap berjalan.
- Halaman terkunci menampilkan peringatan tegas bahwa panel harus memakai key aktif, menyebut alasannya, dan cara membukanya.
- Tidak ada masa tenggang. Karena itu tanggal habis ditampilkan sejak awal dan pengingat dikirim sebelumnya.

### Dasar hukum yang membentuk aturan ini

Dibaca dari teks resmi di peraturan.go.id. Perubahan setelahnya belum diperiksa. Syarat dan ketentuan perlu ditinjau ahli hukum sebelum penjualan dimulai.

- UU 28/2014 Pasal 52: sarana kontrol teknologi pelindung ciptaan dilarang dirusak.
- UU 8/1999 Pasal 18: klausul tidak boleh menolak semua pengembalian uang, dan pembeli tidak boleh ditundukkan pada aturan baru sepihak di tengah langganan. Versi syarat yang disetujui disimpan bersama pesanan.
- PP 80/2019 Pasal 53, 55, 56: kontrak berbahasa Indonesia, bisa diunduh, memuat identitas para pihak, spesifikasi, nilai, pembayaran, pengembalian, pembatalan, dan penyelesaian sengketa.
- PP 80/2019 Pasal 57: kerugian akibat kesalahan sistem ditanggung pelaku usaha.
- PP 80/2019 Pasal 69: paling sedikit 2 hari kerja untuk pembatalan bila tidak sesuai atau cacat.

## Tahap 1 secara rinci

### Data lisensi

Satu baris per lisensi:

- Varian: `single` atau `saas`.
- Key: disimpan terenkripsi supaya bisa disalin ulang, ditambah sidik SHA-256 yang unik untuk pencarian, dan 4 karakter terakhir untuk ditampilkan.
- Nama (paling banyak 200 karakter, supaya muat di jejak audit bersama nomor lisensi) dan email pemegang.
- Domain production. Boleh kosong saat dibuat; selama kosong, pengecekan ditolak dengan alasan domain belum didaftarkan.
- Mulai, berakhir, dan waktu dicabut.
- Pengecekan terakhir: waktu, host, versi package. Penolakan terakhir karena domain tidak cocok: waktu dan host, supaya key yang bocor terlihat. Catatan penolakan ini dihapus saat key diganti, dan saat domain lisensi diubah sehingga mencakup host itu; kalau tidak, peringatannya menyuruh mengganti key yang sudah benar.

Bentuk key: awalan `panda_` diikuti 40 karakter acak.

Status dihitung, tidak disimpan. Urutannya: dicabut, habis masa, berlaku. Lisensi tidak bisa dihapus, hanya dicabut.

### Domain

- Dinormalkan: huruf kecil, tanpa skema, port, path, dan awalan `www.`. Host yang ditanyakan package dinormalkan dengan cara yang sama sebelum dicocokkan.
- Mencakup domain itu dan semua subdomainnya, karena Panda Panel mendukung tenant per subdomain. `contoh.com` mencakup `admin.contoh.com`; `admin.contoh.com` tidak mencakup `contoh.com`.
- Domain sendiri milik tenant pembeli hanya tercakup oleh varian SaaS; lihat "Varian dan harga".
- Ditolak: alamat IP, nama tanpa titik, dan akhiran lokal (`.test`, `.example`, `.invalid`, `.localhost`, `.local`).
- Penolakan akhiran publik seperti `co.id` atau `vercel.app` masuk tahap 2, saat pembeli mengisi domainnya sendiri. Di tahap 1 hanya superadmin yang mengisi.

### Menu superadmin

Menu **Panda Panel Key** di grup Integrasi, juga muncul di pencarian ⌘K.

```
Panda Panel Key                                        [+ Buat key]
[Berlaku 12] [Habis ≤ 14 hari 2] [Habis 3] [Dicabut 1]
Cari…            Status: Semua ▾
Pemegang            Domain        Key      Status   Sampai      Dicek
Toko Maju           tokomaju.id   …x7Qa    Berlaku  12 Mar 27   2 jam lalu
budi@contoh.com
```

Halaman rincian memuat pemegang, domain, masa berlaku, pengecekan terakhir, peringatan bila key dipakai di domain lain, riwayat, dan baris siap salin:

```ini
PANDA_PANEL_LICENSE_KEY=panda_••••••••x7Qa
```

| Tindakan | Akibat |
|---|---|
| Buat key | Pilih varian, isi pemegang, email, domain, dan periode 1/3/6/12 bulan. Mulai saat itu juga. Key langsung ditampilkan sekali |
| Tampilkan key | Key lengkap muncul sekali, dan dicatat. **Selalu** meminta kode authenticator baru |
| Ubah | Varian, pemegang, email, domain |
| Perpanjang | Menambah 1/3/6/12 bulan dari akhir masa berlaku, atau dari hari ini bila sudah habis |
| Ganti key | Key baru untuk lisensi yang sama; key lama langsung tidak dikenal, dan situs yang memakainya terkunci pada pengecekan berikutnya (paling lambat 24 jam; 14 hari bila tidak bisa menghubungi server) |
| Cabut / Pulihkan | Menghentikan atau mengaktifkan lagi. Tidak mengubah masa berlaku |

Semua tindakan memakai penjagaan yang sudah ada: alasan wajib, kode authenticator sekali per 15 menit, dan jejak audit.

"Tampilkan key" lebih ketat. Penjagaan yang ada melewatkan kode selama 15 menit setelah masuk atau setelah kode terakhir, sehingga sesi yang dicuri pada saat itu bisa membaca semua key. Karena itu tindakan ini memeriksa kodenya sendiri setiap kali, dan dialognya selalu menampilkan isian kode.

Key lengkap tidak pernah ikut di halaman biasa. Saat dititipkan ke sesi untuk ditampilkan sekali, isinya dienkripsi, karena sesi bisa disimpan di database tanpa enkripsi. Ke peramban, key dikirim sebagai data sekali pakai (flash), bukan props: props tersimpan di riwayat peramban, sehingga tombol Kembali akan memunculkannya lagi tanpa kode.

### API pengecekan

`POST /api/panda-panel/license-checks`, tanpa login; key itulah buktinya.

```json
{ "key": "panda_…", "domain": "admin.tokomaju.id", "version": "1.0.0" }
```

Selama permintaannya lengkap, jawabannya selalu HTTP 200 dengan satu token bertanda tangan, termasuk saat menolak:

```json
{ "token": "eyJ…" }
```

| Isi token | Arti |
|---|---|
| `iss` | Alamat SSO-AUTH |
| `sub` | Sidik SHA-256 key yang ditanyakan, sehingga izin untuk key lain tidak bisa dipakai |
| `status` | `active`, `expired`, `revoked`, `unknown`, `domain_missing`, `domain_mismatch` |
| `edition` | `single` atau `saas`, hanya bila `active` |
| `domain` | Domain terdaftar bila `active`, selain itu host yang ditanyakan |
| `iat`, `exp` | `exp` untuk `active`: 14 hari, tidak melewati akhir langganan. Untuk penolakan: 24 jam |
| `refresh_after` | Kapan package bertanya lagi: 24 jam untuk `active`, 5 menit untuk penolakan |
| `ends_at` | Akhir langganan, bila key dikenal |

- Domain terdaftar tidak pernah dibocorkan kepada penanya dengan domain yang salah.
- Key apa pun yang tidak kosong, termasuk yang salah ketik atau salah bentuk, mendapat jawaban `unknown` yang bertanda tangan.
- Hanya permintaan yang isiannya kurang dijawab 422 biasa. Pembatasan laju dijawab 429. Keduanya tidak bertanda tangan, jadi tidak bisa mengunci.
- Batas laju per alamat IP dan per key.
- Key tidak pernah ditulis ke log.

### Kunci tanda tangan

- Terpisah dari kunci OpenID, karena masa pakainya berbeda dan kunci publiknya ditanam di package. Bila package mengambil kunci publik dari server, siapa pun bisa mengarahkannya ke server palsu.
- RS256, supaya cukup dengan OpenSSL yang memang disyaratkan Laravel.
- Sejak awal ada dua kunci: **aktif** dan **cadangan**. Kunci publik keduanya ditanam di package versi pertama. Tanpa cadangan, mengganti kunci akan mengunci semua pembeli yang belum memperbarui package dalam 14 hari.
- Private key terenkripsi di database dan tidak pernah dihapus otomatis.
- Dua perintah konsol: satu mencetak semua kunci publik untuk ditanam di package, satu beralih ke cadangan dan membuat cadangan baru. Peralihan meminta konfirmasi bahwa semua versi package yang masih dipakai sudah memuat kunci cadangan, karena beralih dua kali tanpa rilis di antaranya akan mengunci semua pembeli.
- Bila kunci aktif bocor: beralih ke cadangan, lalu rilis package yang tidak lagi mempercayai kunci bocor itu dan memuat cadangan baru.

### Tes

Aturan status dan domain, perpanjangan sebelum dan sesudah habis, setiap `status` beserta tanda tangannya, `exp` yang tidak melewati akhir langganan, key salah bentuk yang tetap dijawab `unknown`, peralihan ke kunci cadangan, key lengkap yang tidak muncul di halaman biasa, "Tampilkan key" yang ditolak tanpa kode walaupun baru saja masuk, akses bukan superadmin, dan pencatatan audit.

## Di luar lingkup tahap 1

Pembayaran, harga, halaman pembeli, email, syarat dan ketentuan, perubahan di package, repo Composer, dan grafik pemakaian.

## Yang harus tidak terjadi

- Pembeli yang sudah membayar terkunci karena gangguan singkat di server penjual.
- Key lengkap terbaca di log, jejak audit, atau halaman yang dibuka tanpa kode.
- Pengguna v0.5.x terganggu.

## Batasan

Mengikuti `AGENTS.md`: handler per sumber daya, migrasi hanya maju, tes fitur, komponen shadcn yang sudah dipakai, dan teks berbahasa Indonesia.

## Diserahkan ke pelaksana

Nama tabel, kolom, rute superadmin, dan nama tindakan audit; angka batas laju; tata letak rinci; serta apakah kode tanda tangan `oidc` dipakai bersama atau dipisah.

## Dibutuhkan sebelum tahap 2 dan 3

- Identitas penjual untuk syarat dan ketentuan: perorangan atau badan usaha, nama, alamat, dan kontak.
- Alamat production SSO-AUTH yang akan ditanam di package.

## Diputuskan di desain tahap 3

- Pengecekan pertama gagal padahal belum ada izin tersimpan. Tetap terbuka berarti memblokir server melewati lisensi; terkunci berarti gangguan server menahan pembeli baru.
- Aplikasi Single dengan beberapa domain utama lewat `Panel::domain()`: beberapa key di `.env`, atau tidak didukung. Satu key Single tetap untuk satu domain.
- Dari mana package membaca domain utama aplikasi SaaS (`APP_URL` atau setelan sendiri).
