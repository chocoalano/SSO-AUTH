# AI-TOOLS memakai login dan tagihan SSO-AUTH

Tanggal: 2026-12-17. Status: disetujui 2026-12-17.

## Maksud

AI-TOOLS berhenti mengelola login dan uang sendiri. Orang masuk lewat SSO-AUTH, dan semua tagihan dicatat di SSO-AUTH supaya pendapatan platform terkumpul di satu tempat. Pelanggan tetap bisa melihat dan membayar tagihannya dari dalam aplikasi.

Berhasil bila:

1. Owner organisasi mengaktifkan AI Tools di console SSO-AUTH, membayar, lalu masuk ke AI-TOOLS tanpa membuat akun baru.
2. Dari halaman tagihan di AI-TOOLS, owner atau admin bisa memperpanjang dan membayar.
3. Pemakaian AI dibatasi kuota kredit bulanan yang angkanya ditetapkan di SSO-AUTH.
4. Setelah masa tenggang, hanya owner dan admin yang bisa masuk: untuk membayar, melihat dan mengunduh data, serta menghapus kontak.
5. Laporan superadmin menampilkan pendapatan per aplikasi per bulan.

## Kondisi sekarang

- SSO-AUTH: harga tetap per aplikasi per bulan, bayar di muka 1/3/6/12 bulan lewat Midtrans, masa tenggang 7 hari, lalu `tenants::granting` menolak semua orang. Belum ada API tagihan untuk aplikasi. Langganan pertama lewat aktivasi aplikasi di console.
- AI-TOOLS: login sendiri (kata sandi, MFA, Google/Facebook/Apple/TikTok, undangan), sesi di tabel `sessions`, sekitar 499 rute dijaga fungsi di `server/utils/auth.ts`, `tenant.ts`, `entitlements.ts`. Billing sendiri: paket, trial, kredit, top-up, kursi, modul, Midtrans. Belum dipakai pelanggan; hanya berjalan lokal. Tidak ada git.
- `sso-sas-nuxt` 0.1.0: belum ada di npm. Belum pernah diuji di Bun.

## Pendekatan

| Pendekatan | Untung | Rugi |
|---|---|---|
| **A (dipilih)**: uang di SSO-AUTH, kuota kredit bulanan dihitung di AI-TOOLS | Satu tempat tagihan; biaya AI tetap terbatas; ledger kredit AI-TOOLS dipakai lagi | SSO-AUTH perlu menyimpan angka kuota |
| B: persis SSO-AUTH, AI tanpa batas | Paling sederhana | Biaya AI bisa melebihi harga langganan |
| C: kredit dan top-up pindah ke SSO-AUTH | Semua terpusat, top-up tetap ada | Ledger dan pemakaian lintas sistem; jauh lebih besar |

Saat langganan habis, dipilih: **owner dan admin tetap bisa masuk untuk membayar** (dan mengurus datanya, baca-saja). Alternatifnya (semua ditolak, bayar lewat console) ditolak karena pembayaran harus bisa dilakukan dari aplikasi.

## Urutan kerja

Empat tahap, masing-masing punya rencana dan tes sendiri.

1. SSO-AUTH: kuota pada harga, aturan akses, API tagihan, laporan pendapatan.
2. `sso-sas-nuxt` 0.2.0: klien API tagihan, `FakePlatform` menirunya, dipastikan jalan di Bun.
3. AI-TOOLS: login.
4. AI-TOOLS: tagihan dan kuota.

## Tahap 1: SSO-AUTH

### Penanda klien "punya halaman tagihan"

Kolom baru pada klien OAuth, diatur lewat `sso:client --billing-page` dan form klien di superadmin. Bawaannya mati. Hanya klien bertanda ini yang terkena perubahan di bawah; aplikasi lain tidak berubah.

### Izin dan akses

Untuk klien bertanda, `userinfo` (dan semua yang memakai `tenants::granting`: otorisasi, penukaran token, `sso:close-access`, pemberitahuan `access-changed`):

| Keadaan tenant | Owner/admin yang punya akses aplikasi | Anggota lain |
|---|---|---|
| Aktif atau masa tenggang | `<kode>.access`, `<kode>.billing` (plus `<kode>.manage` seperti sekarang) | Seperti sekarang |
| Lewat masa tenggang | hanya `<kode>.billing` | ditolak |

"Owner/admin" adalah peran organisasi di console, sama dengan yang boleh membayar di console. API akses aplikasi (`app-access`) tetap menolak tenant yang lewat masa tenggang.

### Kuota

- Harga mendapat isian `monthly_credits` (boleh kosong): `billing:price AITOOLS 150000 --credits 10000`, dan isian di halaman billing superadmin.
- Langganan mendapat `anchored_at`: diisi saat langganan mulai, atau mulai lagi setelah habis. Perpanjangan sebelum habis tidak mengubahnya.
- Jendela kuota dihitung maju dari `anchored_at` per satu bulan. Membayar 12 bulan memberi kuota tiap bulan, bukan sekaligus.
- Selama masa tenggang tidak ada jendela baru: jendela terakhir yang dikembalikan. Tenggang yang belum pernah dibayar (harga baru dipasang) memakai kuota `free`.
- Klien bertanda yang punya harga wajib punya `monthly_credits`; harga tanpa angka itu ditolak.
- Kuota mengikuti apa yang dibeli: `monthly_credits` dicatat di baris tagihan saat dibuat. Mengubah angkanya hanya berlaku untuk tagihan berikutnya, sama seperti harga.
- `AITOOLS` didaftarkan di katalog **tanpa prasyarat** (kebanyakan aplikasi lain mensyaratkan HRMS).

### API tagihan untuk aplikasi

Autentikasi HTTP Basic klien, hanya klien bertanda. Endpoint yang melibatkan orang juga meminta `actor_token` milik klien itu, dari owner atau admin organisasi tersebut. Organisasi harus aktif dan aplikasinya sudah diaktifkan (tidak disyaratkan lunas).

| Endpoint (di bawah `/api/tenants/{tenant}`) | Butuh orang | Guna |
|---|---|---|
| `GET /subscription` | tidak | Status, harga, masa berlaku, jendela kuota |
| `POST /invoices/list` | ya | Tagihan yang semua barisnya aplikasi ini |
| `POST /invoices` `{months}` | ya | Tagihan perpanjangan untuk aplikasi ini, juga saat masih aktif |
| `POST /invoices/{nomor}/payment` `{return_url}` | ya | Alamat halaman bayar Midtrans |
| `POST /invoices/{nomor}/status` | ya | Periksa ulang ke Midtrans, kembalikan status |

```json
{ "status": "active", "ends_at": 1800000000, "grace_ends_at": 1800604800,
  "monthly_amount": 150000,
  "quota": { "credits": 10000, "starts_at": 1797321600, "ends_at": 1800000000 } }
```

`status`: `free` (tanpa harga atau billing mati), `active`, `grace`, `lapsed`. Untuk `free`, `ends_at`, `monthly_amount`, dan `quota` kosong.

`return_url` harus seasal dengan salah satu alamat kembali klien. Midtrans hanya menerima satu halaman per tagihan, jadi alamat kembali ditentukan saat halaman pertama kali dibuka. Kunci Midtrans tidak pernah keluar dari SSO-AUTH.

### Status verifikasi dua langkah

`userinfo` menambah `two_factor: true|false`. Semua cara masuk di platform (kata sandi, sosial, passkey) sudah meminta kode bila akun mengaktifkannya.

### Laporan

Halaman billing superadmin menambah pendapatan per aplikasi per bulan, dari baris tagihan lunas.

## Tahap 2: sso-sas-nuxt 0.2.0

- `Identity` dan `SsoContext` mendapat `twoFactor`.
- Inti: `billing.subscription(tenant)`, `billing.invoices`, `billing.createInvoice`, `billing.pay`, `billing.check`.
- Nuxt: `useSsoBilling()` di server, mengambil token orang yang masuk sendiri.
- `FakePlatform` meniru API tagihan dan izin `<kode>.billing`.
- Dipastikan jalan pada preset Nitro `bun`.
- Selama belum ada di npm, AI-TOOLS memasangnya dari folder lokal.

## Tahap 3: login AI-TOOLS

Prinsipnya: **SSO-AUTH menentukan siapa boleh masuk, AI-TOOLS menentukan apa yang boleh dilakukan.**

- Fungsi penjaga yang ada (`requireSession`, `requireTenantMembership`, dan turunannya) tetap bernama sama; isinya memakai `requireSso`. Rute hampir tidak berubah. `requireTenantMembership` memeriksa izin `aitools.access` dari sesi platform **dan** keanggotaan lokal, sehingga pencabutan berlaku dalam 60 detik.
- `users` mendapat `sso_sub` (unik) dan nama tampilan; `tenants` mendapat `platform_tenant_id` (unik). ID internal tidak berubah.
- Saat masuk dan saat akun berubah, `sync` membuat atau memperbarui pengguna, organisasi, dan keanggotaan.
- Peran: owner organisasi di platform menjadi `owner`; `app_role: admin` menjadi `admin`; lainnya mulai sebagai `viewer`. `owner` dan `admin` hanya ditentukan platform. `manager`, `editor`, `viewer`, dan izin sosial tetap diatur di AI-TOOLS.
- Data lokal lama: pengguna disambung lewat email yang sudah terverifikasi; organisasi lama tidak dipindahkan.
- Sesi disimpan di Redis bila diatur, memori untuk pengembangan lokal.
- Dibuang: daftar, masuk, lupa kata sandi, verifikasi email, MFA, login sosial, Firebase, undangan, buat workspace, alih kepemilikan, dan halaman keamanan. Penggantinya tautan ke SSO-AUTH.
- Pemeriksaan MFA pada tindakan operator dan keuangan **tetap ada**, memakai `twoFactor` dari platform. Yang dibuang hanya pendaftaran dan pengisian kode di AI-TOOLS.
- Tidak berubah: widget chat, penerima live, webhook integrasi, situs terbit, daftar operator lewat email.
- Tes e2e masuk lewat `FakePlatform`.

## Tahap 4: tagihan dan kuota AI-TOOLS

- Status langganan diambil dari `GET /subscription`, disimpan per organisasi, disegarkan bila lebih tua dari 5 menit dan saat halaman tagihan dibuka. Pekerja latar dan widget memakai salinan ini.
- SSO-AUTH tidak bisa dihubungi: salinan terakhir dipakai sampai `grace_ends_at`. Organisasi yang belum pernah terbaca ditolak.
- `active`, `grace`, `free`: semua modul yang sudah rilis terbuka.
- `lapsed` (yang masuk hanya pemegang `aitools.billing`): halaman tagihan, **melihat dan mengunduh data, serta menghapus kontak**. Membuat, mengubah, menerbitkan, dan memakai AI ditolak. Sama dengan mode baca-saja yang sudah ada di `server/core/billing/writable.ts`, ditambah penghapusan kontak.
- Kredit: saat jendela baru terlihat, ledger memberi kuota jendela itu sekali dan menghanguskan sisa jendela lama. Pencadangan, penyelesaian, pemakaian, dan peringatan biaya tetap seperti sekarang.
- Status `free`: kuota per bulan kalender dari `AI_DEFAULT_MONTHLY_CREDITS`.
- Batas akun sosial, batas harian, dan jumlah proses bersamaan menjadi pengaturan lingkungan. Batas kursi dan kelas model per paket hilang.
- Halaman tagihan: status, sisa kredit dan pemakaian; untuk yang punya `aitools.billing`, daftar tagihan dan tombol bayar.
- Dibuang: paket, trial, checkout, top-up, webhook pembayaran, Midtrans, draf invoice, sengketa, rekonsiliasi pembayaran, dan tugas perpanjangan. Tabel lama dibiarkan (migrasi hanya maju).
- Situs yang sudah terbit tetap online dan tetap menerima data saat langganan habis, seperti sekarang. Fitur AI dan jadwal terbit sosial berhenti.

## Di luar lingkup

Pencabutan masa langganan setelah refund atau chargeback (SSO-AUTH hanya menandainya, seperti sekarang: **celah yang diketahui**), top-up, trial, PPN, prorata, halaman tagihan di HRMS, pengiriman biaya AI ke SSO-AUTH (jadi laporan platform berisi pendapatan, bukan laba bersih), pemindahan data lama, dan publikasi npm.

## Batasan

- Aturan di `AI-TOOLS/CLAUDE.md` berlaku: Bun, PostgreSQL lokal, dependensi dipaku, tes di `tests/` berlabel Indonesia, hanya tes yang terkait, database tes dihapus.
- UI memakai komponen shadcn-vue.
- Langganan pertama tetap lewat console SSO-AUTH, karena sebelum itu belum ada yang bisa masuk.
- Sebelum tahap 3: `git init` dan satu commit awal di AI-TOOLS.

## Diserahkan ke pelaksana

Nama tabel dan kolom di luar yang disebut, bentuk kesalahan API (ikuti `app-access`), batas laju, tata letak halaman, dan urutan pembuangan kode lama.
