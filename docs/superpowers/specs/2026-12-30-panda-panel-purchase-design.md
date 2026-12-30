# Pembelian lisensi Panda Panel (tahap 2)

Tanggal: 2026-12-30. Status: disetujui 2026-12-30.

Lanjutan dari [desain lisensi](2026-12-30-panda-panel-license-design.md). Harga, varian, aturan penguncian, dan dasar hukum di sana tetap berlaku dan tidak diulang di sini.

## Maksud

`/superadmin/panda-licenses/{id}` adalah halaman penjual. Developer yang memakai Panda Panel membutuhkan pasangannya: tempat membeli key, membayar tagihan, memperpanjang, dan mengurus key-nya sendiri tanpa menghubungi penjual.

Berhasil bila:

1. Developer yang belum punya tenant bisa membeli key, dari memilih varian sampai menyalin baris `.env`, tanpa campur tangan penjual.
2. Uang yang masuk selalu berujung pada lisensi yang benar, atau pada daftar yang harus ditinjau superadmin. Tidak pernah hilang diam-diam, dan tidak pernah memberi lebih dari yang dibayar.
3. Pembeli menyetujui syarat yang jelas sebelum membayar, dan bisa mengunduh salinannya kapan saja.
4. Lisensi yang sudah dibuat superadmin muncul di akun pemegangnya.

## Keputusan pemilik (2026-12-30)

| Hal | Keputusan |
|---|---|
| Naik dari Single ke SaaS | Bayar selisih untuk sisa hari. Langsung aktif setelah dibayar; key dan tanggal habis tidak berubah |
| Refund | Diajukan pembeli di halaman lisensi, dikembalikan oleh superadmin, key dicabut saat ditandai selesai |
| Ganti domain | Pembeli sendiri, sekali per 14 hari setelah key dipakai di domain itu. Superadmin kapan saja |
| Identitas penjual | Diisi di `.env`. Penjualan dengan uang sungguhan tertutup sampai lengkap |

## Pendekatan

| Cara | Untung | Rugi |
|---|---|---|
| **A (dipilih)**: halaman dan tabel pesanan sendiri di area pengguna, memakai ulang sambungan Midtrans | Tidak perlu tenant; satu akun bisa punya banyak key; aturan tagihan tenant tidak tersentuh | Ada tabel tagihan kedua |
| B: menumpang di `/t/{tenant}/billing` | Memakai tabel yang ada | Pembeli dipaksa membuat tenant, dan databasenya ikut dibuat; satu langganan per tenant |
| C: aplikasi toko terpisah | Terpisah penuh | Login, pembayaran, dan email dibangun ulang |

## Halaman

Semua di area masuk dengan email terverifikasi, memakai `ConsoleLayout` tanpa tenant. Menu **Panda Panel** muncul di sidebar saat tidak ada tenant yang dibuka, bersama "Semua tenant" dan "Akun saya". Hanya halaman syarat yang bisa dibuka tanpa masuk.

| Alamat | Isi |
|---|---|
| `/panda-panel` | Daftar lisensi milik akun, tagihan yang belum dibayar, tombol beli |
| `/panda-panel/orders/create` | Formulir beli: varian, domain, periode, nama pemegang, persetujuan syarat |
| `/panda-panel/orders/{nomor}` | Rincian tagihan, bayar, cek status, unduh kontrak |
| `/panda-panel/licenses/{id}` | Pasangan dari halaman superadmin |
| `/panda-panel/terms` | Syarat dan ketentuan yang berlaku sekarang, termasuk harga |

Lisensi dan tagihan milik akun lain dijawab 404, bukan 403.

```
Panda Panel · tokomaju.id                                     ● Berlaku
Single · sampai 12 Mar 2027 (72 hari lagi)            [Perpanjang]

┌ Pasang di .env ─────────────────────────────────────────────┐
│ PANDA_PANEL_LICENSE_KEY=panda_••••••••x7Qa  [Tampilkan key] │
│ Terakhir dicek 2 jam lalu dari admin.tokomaju.id, v1.0.0    │
└─────────────────────────────────────────────────────────────┘
Domain    tokomaju.id dan semua subdomainnya       [Ganti domain]
Varian    Single                          [Naik ke SaaS · Rp 4.800.000]
Key       Bocor atau hilang?                          [Ganti key]

Tagihan   PANDA-20261230-…  Pembelian · 3 bulan  Rp 3.000.000  Lunas
Refund    Bisa diajukan tanpa alasan sampai 13 Jan 2027   [Ajukan refund]
```

Peringatan di bagian atas halaman, bila ada: domain belum diisi, key dipakai di domain lain (dengan saran mengganti key), masa berlaku tinggal 14 hari atau kurang, sudah habis, dicabut, atau refund sedang diproses.

## Tindakan pembeli

| Tindakan | Aturan |
|---|---|
| Beli | Domain boleh dikosongkan dan diisi nanti. Ditolak bila akun itu sudah punya lisensi berjalan untuk domain yang sama, supaya tidak membayar dua kali. Diperiksa lagi saat uangnya masuk |
| Perpanjang | Lisensi berjalan: varian tetap, bulan ditambahkan di akhir masa. Sudah habis: varian boleh dipilih lagi, dihitung sejak dibayar |
| Naik ke SaaS | Hanya untuk Single yang berjalan dengan sisa paling sedikit 2 hari. Kurang dari itu, pembeli memilih SaaS saat memperpanjang setelah habis |
| Tampilkan key | Meminta password akun setiap kali, lewat pola yang sudah ada (`accounts::confirm_password`) |
| Ganti key | Meminta password. Key lama berhenti dikenal, dengan peringatan bahwa situs terkunci sampai `.env` diganti |
| Ganti domain | Lihat "Domain" |
| Ajukan refund | Lihat "Refund" |

Lisensi yang dicabut hanya bisa dilihat dan diajukan refund-nya; tindakan lain tertutup dan kontak penjual ditampilkan. Turun dari SaaS ke Single di tengah masa tidak ditawarkan.

Key lengkap mengikuti aturan tahap 1: tidak di props, log, email, atau jejak audit; dititipkan ke sesi dalam bentuk terenkripsi dan dikirim sekali sebagai flash.

## Kepemilikan lisensi

- Lisensi mendapat kolom pemilik akun yang boleh kosong. Pembelian mengisinya dengan akun pembeli.
- Lisensi tanpa pemilik menjadi milik akun yang email **terverifikasinya** sama dengan email pemegang (tanpa membedakan huruf besar), saat orang itu membuka halaman Panda Panel. Begitulah lisensi buatan superadmin, termasuk yang sudah ada, sampai ke pemegangnya.
- Bila superadmin mengganti email pemegang, pemiliknya dilepas dan aturan di atas berlaku untuk email baru. Tagihan yang belum dibayar pemilik lama ditutup, dan selama ada refund terbuka emailnya tidak bisa diganti. Mengubah data lain tidak memindahkan pemilik.
- Akun yang dihapus melepas lisensinya; lisensi tetap berjalan sampai habis. Selama ada refund yang belum selesai, akun tidak bisa dihapus. Halaman hapus akun menyebut jumlah lisensi berjalan yang akan kehilangan pengelola, dan bahwa catatan pembelian yang sudah dibayar (nama dan email pembeli) disimpan sebagai bukti transaksi. Tagihan yang tidak pernah dibayar ditutup, lalu dibuang setelah 7 hari.

## Tagihan

Satu baris per tagihan, dengan nomor `PANDA-{tanggal}-{acak}` yang juga menjadi order ID Midtrans. Isinya: akun, lisensi, jenis (pembelian, perpanjangan, naik varian), status, varian, domain, jumlah bulan, harga, nama dan email pembeli, versi syarat yang disetujui, penanda uji coba, alamat halaman bayar, cara bayar, dan waktu dibayar. Status memakai daftar yang sama dengan tagihan tenant.

- Harga per varian ditulis di satu tempat di kode. Tagihan menyimpan harganya sendiri, jadi perubahan harga tidak mengubah tagihan yang sudah dibuat.
- Berlaku 24 jam sejak dibuat. Midtrans menghitung 24 jam sejak pembeli memilih cara bayar, jadi batas ini dikirim eksplisit (`expiry.start_time` dan `page_expiry`) berisi sisa waktu tagihannya.
- Meminta tagihan yang sama persis mengembalikan tagihan yang belum dibayar itu. Untuk lisensi yang sama, tagihan yang berbeda **menggantikan** yang belum dibayar: yang lama ditutup, sesi halaman bayarnya dibatalkan di Midtrans, dan bila pembeli sudah memilih cara bayar, transaksinya dikedaluwarsakan. Pembelian baru untuk domain yang sama menggantikan dengan cara yang sama.
- Pembayaran hanya dipercaya setelah ditanyakan ke Midtrans, dengan pemeriksaan jumlah dan merchant yang sudah ada. Bagian itu dipisah dari `billing::sync` supaya dipakai bersama, bukan disalin.
- Webhook Midtrans yang sama melayani kedua jenis tagihan.
- Webhook bisa hilang. Perintah terjadwal setiap jam menanyakan semua tagihan 3 hari terakhir yang halaman bayarnya pernah dibuka tetapi belum lunas, termasuk yang sudah ditutup.

### Hitungan naik varian

Selisih per bulan Rp 2.000.000, dikali sisa masa:

> bulan utuh yang tersisa + (sisa hari dibulatkan ke atas, paling banyak 30) ÷ 30

lalu dibulatkan ke atas ke rupiah. Sisa 15 hari berarti Rp 1.000.000; sisa tepat 12 bulan berarti Rp 24.000.000, sama dengan selisih harga setahun. Bulan dihitung menurut kalender, sehingga 365 hari tidak ditagih sebagai 12,17 bulan.

### Saat uang masuk

Diterapkan satu kali saja, dalam satu transaksi database dengan tagihan dan lisensi terkunci:

| Jenis | Diterapkan bila | Akibat |
|---|---|---|
| Pembelian | Akun belum punya lisensi berjalan untuk domain itu | Lisensi baru terbit atas nama akun, mulai saat itu |
| Perpanjangan | Varian sama dengan lisensi, atau lisensinya sudah habis | Bulan ditambahkan; varian mengikuti tagihan |
| Naik varian | Lisensi masih Single, masih berjalan, dan tanggal habisnya sama seperti saat tagihan dibuat | Varian menjadi SaaS |

Selain itu, atau bila lisensinya dicabut atau refund-nya sedang diproses, tagihan tetap tercatat lunas tetapi masuk **perlu ditinjau** dan tidak mengubah lisensi. Ini menutup dua celah: membuat tagihan naik varian saat sisa sehari, memperpanjang Single setahun, lalu membayar tagihan murah itu; dan membayar perpanjangan berharga Single setelah naik ke SaaS.

Pembayaran yang datang setelah tagihannya ditutup atau kedaluwarsa tetap diproses dengan aturan yang sama, karena uangnya nyata.

Pembayaran yang jumlah atau merchant-nya tidak cocok tidak diterapkan, tetapi masuk perlu ditinjau. Kalau hanya dicatat di log, satu setelan `MIDTRANS_MERCHANT` yang salah menyembunyikan semua pembayaran.

Bila Midtrans melaporkan pembayaran yang sudah lunas dibalik (refund, chargeback, atau kartu yang dibatalkan setelah diotorisasi), tagihan menjadi "dikembalikan" dan masuk perlu ditinjau. Selama tagihan itu dihitung dalam refund yang sedang diproses superadmin, tandanya disembunyikan; ia muncul lagi bila refund itu ditolak atau dikembalikan ke pembeli. Pengembalian sebagian tidak mengubah status tagihan, hanya masuk perlu ditinjau, dan jumlahnya mengurangi yang masih bisa di-refund. Mencabut lisensinya tetap keputusan superadmin.

## Domain

- Setiap perubahan domain mencatat waktunya. Pembeli boleh menggantinya bila domain masih kosong, bila key belum pernah dicek dari domain itu sejak dipasang, atau bila perubahan terakhir sudah 14 hari lalu. Selain itu halaman menyebut tanggal paling awal untuk mengganti.
- Kembali ke domain yang pernah ditinggalkan baru bisa 28 hari setelah meninggalkannya, termasuk bila superadmin yang memindahkannya. Dengan 14 hari saja, dua domain yang digilir akan terbuka terus dengan satu key, karena izin masing-masing bertahan 14 hari. Setiap domain yang ditinggalkan dicatat, supaya singgah di domain ketiga tidak membuka jalan pulang. Pengecualiannya: domain terakhir tempat key dipakai selalu bisa dituju lagi selama key belum dipakai di domain yang baru, jadi salah ganti bisa dibatalkan.
- Akhiran publik (`co.id`, `my.id`, `vercel.app`, `github.io`) ditolak, juga untuk superadmin. Domain di bawahnya (`tokomaju.co.id`, `toko.vercel.app`) diterima. Daftarnya dari Public Suffix List lewat crate `psl`, yang ikut dikompilasi; ini satu-satunya dependensi baru.
- Pengecekan lisensi (API tahap 1) tidak berubah.

## Refund

1. Pembeli mengajukan dari halaman lisensi dengan rekening tujuan: bank, nomor, dan nama pemilik. Password diminta.
2. **Tanpa alasan** dalam 14 hari sejak tagihan pembelian lisensi itu dibayar, oleh akun yang membayarnya. Superadmin tidak bisa menolaknya.
3. **Dengan alasan** (cacat atau tidak sesuai) dalam semua keadaan lain, termasuk lisensi yang dibuat superadmin lalu diperpanjang sendiri. Superadmin mengisi jumlahnya, atau menolak dengan alasan yang dikirim ke pembeli.
4. Selama **diajukan**, key tetap berlaku, tagihan baru untuk lisensi itu ditolak, dan pembeli bisa membetulkan rekening atau menarik pengajuannya.
5. Superadmin menekan **Proses**. Jumlah dan tagihan yang dihitung dicatat saat itu, sehingga pembayaran yang masuk setelahnya tetap terlihat di daftar tinjauan. Baru saat itu juga rekening tujuan terlihat, dan pembeli tidak bisa lagi menarik atau mengubahnya. Tanpa kunci ini, pembeli bisa menarik pengajuan setelah uangnya dikirim dan tetap memegang key. Bila rekeningnya salah, superadmin mengembalikan pengajuan ke pembeli untuk dibetulkan; haknya tetap dihitung dari pengajuan pertama.
6. Superadmin mengembalikan uang di luar sistem, lalu menandai **selesai**. Dalam satu transaksi: lisensi dicabut, tagihannya menjadi "dikembalikan", jumlahnya dicatat, dan rekening tujuan dihapus.

- Jumlah refund tanpa alasan: semua yang dibayar akun itu untuk lisensi itu dan belum dikembalikan, termasuk perpanjangan dan naik varian. Yang dibayar pemegang sebelumnya tidak ikut. Tagihan uji coba hanya bisa di-refund selama Midtrans masih sandbox, sehingga pembayaran simulasi tidak pernah diganti uang sungguhan.
- Untuk pembayaran kartu dan dompet digital, superadmin melihat cara bayarnya dan bisa mengembalikan lewat dasbor Midtrans. Transfer bank harus dikirim sendiri karena Midtrans tidak mendukung refund-nya.
- Hak tanpa alasan berlaku satu kali per pembeli, dikenali dari akun atau emailnya, juga setelah akunnya dihapus dan dibuat lagi. Tanpa batas ini, orang bisa membeli dan mengembalikan setiap 13 hari. Batas yang diterima: pembeli dengan email lain tidak dikenali.
- Uang dikirim paling lama 7 hari kerja sejak diajukan. Halaman superadmin menampilkan umur pengajuan.
- Rekening tujuan disimpan terenkripsi dan tidak pernah masuk jejak audit.

## Syarat dan ketentuan

- Berbahasa Indonesia, dari satu templat dengan identitas penjual dari `.env`: `PANDA_SELLER_NAME`, `PANDA_SELLER_ADDRESS`, `PANDA_SELLER_EMAIL`, `PANDA_SELLER_PHONE`.
- Teks jadinya disimpan per versi. Teks yang berubah, termasuk identitas penjual, menjadi versi baru. Tagihan menunjuk versi yang disetujui, sehingga perubahan syarat hanya berlaku untuk pembelian berikutnya.
- Setiap tagihan, juga perpanjangan dan naik varian, meminta persetujuan dengan kotak centang yang awalnya kosong.
- Kontrak bisa diunduh dari halaman tagihan sebagai satu berkas HTML siap cetak: para pihak, rincian pesanan, dan syarat versi itu.
- Isi: para pihak; varian dan cakupan domain; harga dan pembayaran (jumlah yang tertera adalah yang dibayar); masa berlaku tanpa tenggang dan apa yang terkunci; pengingat; gangguan di pihak penjual; ganti domain; refund; larangan membagikan key dan merusak pengunci; data yang dikirim package; perubahan syarat; hukum Indonesia dan penyelesaian sengketa.
- Bila gangguan di pihak penjual sampai mengunci pembeli yang sah, masa berlakunya ditambah selama terkunci, atas laporan pembeli yang dinilai penjual. Server tidak bisa melihat situs yang terkunci, jadi superadmin mendapat perpanjangan per hari (1 sampai 90) di samping per bulan.
- Naskahnya draf sampai ditinjau ahli hukum. Status pajak penjual (PPN) juga perlu dipastikan sebelum menjual.

## Kapan pembelian terbuka

| Keadaan | Pembelian |
|---|---|
| Midtrans belum dikonfigurasi | Tertutup |
| Midtrans sandbox, `APP_ENV` bukan `production` | Terbuka, ditandai "Uji coba" |
| Midtrans sandbox, `APP_ENV=production` | Tertutup. Kalau tidak, siapa pun mendapat key asli dengan pembayaran simulasi |
| Midtrans production, `PANDA_SALES_OPEN` belum `true` atau identitas penjual belum lengkap | Tertutup |
| Midtrans production, `PANDA_SALES_OPEN=true`, identitas penjual lengkap | Terbuka |

- `PANDA_SALES_OPEN` bawaannya mati, supaya tidak ada yang membayar sebelum package pengunci (tahap 3) dan repo privat (tahap 4) ada: masa langganan dan 14 hari refund akan berjalan untuk key yang belum dibaca apa pun.
- `BILLING_PAYMENTS_ENABLED` tidak berpengaruh di sini. Setelan itu juga menagih tenant, jadi menjual Panda Panel tidak boleh mengharuskannya.

Saat tertutup, lisensi yang ada tetap bisa dilihat dan diurus. Lisensi hasil uji coba bertanda "Uji coba" di halaman superadmin supaya bisa dicabut sebelum berjualan.

## Email

| Email | Kapan | Kepada |
|---|---|---|
| Pembayaran diterima | Setelah diterapkan, dengan tautan ke lisensi | Pembeli |
| Pembayaran ditinjau | Uang masuk tetapi belum diterapkan | Pembeli |
| Pengingat | 14, 7, dan 1 hari sebelum habis | Email akun pemilik, atau email pemegang bila belum ada pemilik |
| Refund diajukan | Saat diajukan | Penjual, bila emailnya diisi |
| Refund selesai atau ditolak | Saat diputuskan | Pembeli |
| Key ditampilkan, key diganti, domain diganti | Saat terjadi, lewat pemberitahuan keamanan yang ada | Pemilik |

Pengingat dikirim perintah terjadwal harian pada pagi hari WIB, sekali per tahap, juga bila scheduler sempat mati: hanya tahap yang sedang berlaku yang dikirim, bukan semua yang terlewat. Perpanjangan memulai hitungan baru. Lisensi yang dicabut tidak diingatkan.

## Tambahan di superadmin

- Halaman lisensi: akun pemilik, daftar tagihan, dan kartu refund (proses, kembalikan ke pembeli, selesai, tolak).
- Tagihan yang perlu ditinjau menyebut alasannya dan ditutup dengan salah satu: "Sudah ditangani" setelah superadmin memperpanjang atau mengubah varian, atau "Uang dikembalikan". Pembelian yang belum punya lisensi ditinjau dari halaman daftar lisensi, dan "Sudah ditangani" meminta lisensi pembeli yang menerimanya, supaya hak refund-nya tidak hilang.
- Ringkasan superadmin menambahkan "refund menunggu" dan "pembayaran perlu ditinjau" ke daftar perhatian.
- "Perpanjang" menerima bulan atau hari.
- "Ubah" ditolak bila varian atau domain lisensi sudah berubah sejak formulirnya dibuka. Tanpa ini, formulir yang dibuka sebelum pembeli naik varian mengembalikannya ke Single.
- Semua tindakan memakai penjagaan yang ada: alasan, kode authenticator, jejak audit. Riwayat di halaman lisensi juga memuat tindakan pembeli.

## Tes

Hitungan naik varian pada 15 hari, tepat 12 bulan, 31 hari, dan sisa 2 hari; setiap baris "Saat uang masuk" termasuk kedua celah; webhook ganda yang hanya menerapkan sekali; jumlah atau merchant yang salah; pembayaran setelah tagihan ditutup; lisensi dan tagihan orang lain dijawab 404; klaim lewat email terverifikasi, dan email yang belum terverifikasi yang tidak bisa mengklaim; key yang tidak muncul tanpa password; batas 14 hari ganti domain; akhiran publik; refund di hari ke-14 dan ke-15, dan yang kedua dari akun atau email yang sama; penarikan yang ditolak setelah diproses; penghapusan rekening tujuan; pembayaran yang tidak cocok; webhook yang hilang; kartu yang dibatalkan setelah lunas; dua pembelian untuk domain yang sama; formulir superadmin yang basi; dua domain yang digilir; setiap baris "Kapan pembelian terbuka"; versi syarat yang tidak berubah di tagihan lama; dan pengingat yang terkirim sekali. Tes tagihan tenant yang ada tetap lulus tanpa diubah.

## Di luar lingkup

Diskon dan kupon, perpanjangan otomatis dari kartu, faktur pajak, memindahkan lisensi antar akun oleh pembeli, beberapa orang mengelola satu lisensi, halaman penjualan publik, pendapatan Panda Panel di grafik superadmin, perubahan di package, dan repo Composer.

## Yang harus tidak terjadi

- Pembeli membayar lalu tidak melihat apa pun di halamannya.
- Lisensi SaaS didapat dengan harga Single.
- Key asli didapat dengan pembayaran simulasi di server production.
- Tagihan tenant berubah perilakunya.

## Diserahkan ke pelaksana

Nama tabel, kolom, dan tindakan audit; pembagian handler (satu folder `panda` di `src/http/handlers/`, mengikuti pola `superadmin`); angka batas laju; tata letak rinci; dan jam tepat pengingat.

## Dibutuhkan dari pemilik sebelum menjual

- Tahap 3 dan 4 selesai, lalu `PANDA_SALES_OPEN=true`.
- Empat isian identitas penjual di `.env`.
- Tinjauan ahli hukum atas syarat, dan kepastian status PPN.
- Midtrans production, `APP_URL` publik, dan pengirim email sungguhan (`MAIL_MAILER` sekarang `log`).

## Diubah setelah disetujui

Pemeriksaan independen pada 2026-12-30 menemukan celah di desain yang disetujui. Yang ditambahkan untuk menutupnya, tanpa mengubah keputusan pemilik: saklar `PANDA_SALES_OPEN`; tahap "Proses" pada refund; 28 hari untuk kembali ke domain sebelumnya; pembayaran yang tidak cocok dan kartu yang dibatalkan masuk peninjauan; pemeriksaan pembayaran setiap jam; batas 24 jam yang dikirim eksplisit ke Midtrans dan pembatalan halaman bayar lama; penolakan formulir superadmin yang basi; perpanjangan per hari; dan aturan saat akun dihapus.

Pemeriksaan kedua, atas kodenya, menghasilkan lima perubahan perilaku: refund mencatat tagihan mana yang dihitungnya; semua domain yang ditinggalkan diingat, bukan hanya yang terakhir; pengembalian sebagian mengurangi jumlah refund; "Sudah ditangani" pada pembayaran tanpa lisensi meminta lisensinya; dan mengganti pemegang ditolak selama ada refund terbuka. Tabelnya ada di migrasi kedua, `2026_12_30_000002_track_panda_returns.rs`.
