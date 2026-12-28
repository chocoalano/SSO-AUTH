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

- Refund dan chargeback hanya ditandai di tagihan dan jejak audit. Masa langganannya tidak dicabut otomatis.
- Tidak ada PPN, faktur pajak, prorata, atau email pengingat.
