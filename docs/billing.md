# Mengoperasikan billing

Pelanggan membayar di muka, per aplikasi per bulan, lewat halaman bayar Midtrans.

## Konfigurasi

```ini
BILLING_PAYMENTS_ENABLED=true
PAYMENT_PROVIDER=midtrans
MIDTRANS_SERVER_KEY=
MIDTRANS_CLIENT_KEY=
MIDTRANS_IS_PRODUCTION=false
MIDTRANS_MERCHANT=
```

| Variabel | Keterangan |
|---|---|
| `BILLING_PAYMENTS_ENABLED` | Saklar utama. Selama `false`, tidak ada yang ditagih atau dibatasi. |
| `PAYMENT_PROVIDER` | Hanya `midtrans`. |
| `MIDTRANS_SERVER_KEY` | Dari dashboard Midtrans, Settings → Access Keys. Rahasia. |
| `MIDTRANS_CLIENT_KEY` | Belum dipakai: pelanggan diarahkan ke halaman Midtrans, bukan popup. |
| `MIDTRANS_IS_PRODUCTION` | `false` memakai sandbox. Kunci sandbox dan production berbeda. |
| `MIDTRANS_MERCHANT` | Merchant ID. Bila diisi, pembayaran ke merchant lain diabaikan. |

## Memasang harga

Tanpa harga, semua aplikasi gratis walaupun billing aktif.

```sh
cargo run -- billing:price HRMS 150000   # contoh angka, bukan harga resmi
cargo run -- billing:price HRMS 0        # gratis lagi
cargo run -- billing:prices
```

Harga baru berlaku untuk tagihan berikutnya. Tenant yang sudah memakai aplikasi itu saat harga pertama kali dipasang mendapat masa tenggang 7 hari.

## Kuota kredit bulanan

Untuk aplikasi yang menjatah pemakaian (AI-TOOLS), harga membawa kuota kredit per bulan:

```sh
cargo run -- billing:price AITOOLS 150000 --credits 10000   # contoh angka
```

Di panel superadmin: **Katalog aplikasi** → menu aplikasi → **Atur harga** → **Kuota kredit per bulan**.

- Tanpa `--credits`, kuota yang lama tetap dipakai. Aplikasi yang klien SSO-nya punya halaman tagihan wajib punya kuota.
- Kuota berlaku per bulan langganan, dihitung dari saat langganan mulai (atau mulai lagi setelah habis). Membayar 12 bulan memberi jatah tiap bulan, bukan sekaligus.
- Yang berlaku adalah angka saat tagihan dibuat. Angka baru hanya untuk tagihan berikutnya, sama seperti harga.
- ESAS hanya menyimpan jatahnya. Pemakaian dihitung dan dibatasi oleh aplikasinya sendiri.

## Aplikasi yang menampilkan tagihannya sendiri

Uang dan tagihan tetap di ESAS; aplikasi hanya menampilkan dan membuka pembayarannya lewat [API tagihan](sso-integration.md#api-tagihan). Contoh untuk AI-TOOLS:

1. Panel superadmin → **Katalog aplikasi** → **Tambah aplikasi**, kode `AITOOLS`, **tanpa prasyarat**.
2. Pasang harga beserta kuotanya.
3. Daftarkan klien dengan halaman tagihan:

```sh
cargo run -- sso:client "AI Tools" \
  --redirect https://aitools.example.com/api/sso/callback \
  --app AITOOLS --billing-page
```

Untuk klien yang sudah ada: panel superadmin → klien itu → **Ubah** → **Punya halaman tagihan**.

Halaman tagihan hanya bisa dinyalakan untuk klien yang punya secret, terikat pada aplikasi tanpa prasyarat, dan (bila berbayar) sudah punya kuota. Selama halaman tagihan menyala, aplikasinya tidak bisa diberi prasyarat. Mematikannya langsung mengeluarkan owner dan admin yang langganannya sudah lewat.

Pendapatan per aplikasi per bulan ada di panel superadmin, halaman **Tagihan**.

## Notifikasi pembayaran

Di dashboard Midtrans, Settings → Configuration → **Payment Notification URL**:

```
https://domain-anda/api/payments/midtrans/notification
```

Midtrans tidak bisa mengirim ke `localhost`. Saat mencoba di komputer sendiri, status diperiksa ketika pelanggan kembali dari halaman bayar, atau lewat tombol **Cek status**.

## Mencoba di sandbox

1. Isi `.env` dengan kunci sandbox, `MIDTRANS_IS_PRODUCTION=false`.
2. `cargo run -- migrate`, lalu pasang satu harga.
3. Di console: Aplikasi → Aktifkan → Lanjut ke pembayaran → Bayar dengan Midtrans.
4. Selesaikan pembayaran memakai [simulator sandbox Midtrans](https://simulator.sandbox.midtrans.com).

## Yang perlu dikerjakan operator

- Refund dan chargeback hanya ditandai di tagihan dan jejak audit. Masa langganan dan kuotanya tidak dicabut otomatis.
- Tidak ada PPN, faktur pajak, prorata, atau email pengingat.
