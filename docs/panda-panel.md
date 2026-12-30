# Mengoperasikan lisensi Panda Panel

Developer membeli dan mengurus lisensi package Panda Panel di `/panda-panel`. Superadmin mengelolanya di **Panda Panel Key** (`/superadmin/panda-licenses`).

## Konfigurasi

```ini
PAYMENT_PROVIDER=midtrans
MIDTRANS_SERVER_KEY=
MIDTRANS_IS_PRODUCTION=false
PANDA_SALES_OPEN=false
PANDA_SELLER_NAME=
PANDA_SELLER_ADDRESS=
PANDA_SELLER_EMAIL=
PANDA_SELLER_PHONE=
```

| Variabel | Keterangan |
|---|---|
| `PANDA_SALES_OPEN` | Membuka penjualan dengan uang sungguhan. Tidak diperlukan di sandbox. |
| `PANDA_SELLER_*` | Identitas penjual di syarat dan kontrak. Permintaan refund dikirim ke `PANDA_SELLER_EMAIL`. |
| `MIDTRANS_*` | Sama dengan yang dipakai [billing](billing.md). `BILLING_PAYMENTS_ENABLED` tidak berpengaruh di sini. |

Kapan pembelian terbuka:

| Midtrans | Syarat lain | Pembelian |
|---|---|---|
| Belum dikonfigurasi | | Tertutup |
| Sandbox | `APP_ENV` bukan `production` | Terbuka, bertanda "Uji coba" |
| Sandbox | `APP_ENV=production` | Tertutup, karena pembayaran simulasi akan menghasilkan key asli |
| Production | `PANDA_SALES_OPEN=true` dan keempat `PANDA_SELLER_*` terisi | Terbuka |
| Production | Selain itu | Tertutup |

Saat tertutup, lisensi yang ada tetap bisa dibuka dan diurus pemiliknya, kecuali diperpanjang atau dinaikkan.

## Sebelum mulai menjual

1. Package Panda Panel sudah memeriksa lisensi, dan repo privatnya sudah siap.
2. Isi keempat `PANDA_SELLER_*`. Baca hasilnya di `/panda-panel/terms`.
3. Minta ahli hukum meninjau syarat itu, dan pastikan status PPN Anda. Naskahnya ada di `resources/views/panda/terms.html`.
4. Pakai kunci production Midtrans, `APP_URL` publik, dan pengirim email sungguhan (`MAIL_MAILER`).
5. Daftarkan alamat notifikasi Midtrans seperti di [billing](billing.md).
6. Pastikan scheduler dan worker antrean berjalan.
7. Cabut lisensi bertanda "Uji coba" di daftar Panda Panel Key.
8. Isi `PANDA_SALES_OPEN=true`, lalu mulai ulang server.

## Harga dan syarat

- Harga per varian ada di fungsi `price` di `src/actions/panda_orders.rs`. Tagihan yang sudah dibuat memakai harga lamanya.
- Syarat yang teksnya berubah, termasuk identitas penjual atau harga, otomatis menjadi versi baru. Setiap tagihan menyimpan versi yang disetujui pembelinya.

## Perintah

| Perintah | Jadwal | Guna |
|---|---|---|
| `panda:sync-orders` | Setiap jam | Menanyakan ke Midtrans pembayaran yang notifikasinya tidak sampai |
| `panda:remind` | Setiap hari 08.00 WIB | Mengingatkan pemegang 14, 7, dan 1 hari sebelum lisensinya habis |
| `panda:public-keys` | Manual | Menampilkan kunci publik yang harus ditanam di package |
| `panda:rotate-key` | Manual | Mengganti kunci penanda tangan izin |

## Refund

Pembeli mengajukannya dari halaman lisensi. Uangnya dikirim di luar sistem, paling lama 7 hari kerja sejak diajukan.

1. Buka lisensinya dari pemberitahuan di Ringkasan atau Panda Panel Key.
2. Tekan **Proses**. Rekening tujuan terlihat, dan pembeli tidak bisa lagi menarik pengajuannya.
3. Kirim uangnya: transfer ke rekening itu, atau lewat dasbor Midtrans untuk kartu dan dompet digital. Transfer bank tidak bisa dikembalikan lewat Midtrans.
4. Tekan **Uang sudah dikirim**. Key dicabut, tagihannya menjadi "Dikembalikan", dan rekening tujuan dihapus.

Yang dihitung hanya pembayaran yang sudah masuk saat Anda menekan **Proses**, dikurangi yang sudah dikembalikan Midtrans. Pembayaran yang masuk setelahnya muncul di daftar tinjauan dan dikembalikan terpisah.

Kalau rekeningnya salah, tekan **Rekening salah**; pembeli diminta membetulkannya. Refund dalam 14 hari pertama tidak bisa ditolak. Hak itu berlaku satu kali untuk setiap pembeli; permintaan lain perlu alasan dan bisa ditolak.

## Pembayaran yang perlu ditinjau

Uang yang masuk tetapi tidak bisa diterapkan sendiri muncul di Panda Panel Key beserta sebabnya. Pembeli sudah diberi tahu bahwa pembayarannya sedang diperiksa. Selesaikan dulu, misalnya dengan memperpanjang lisensinya atau mengembalikan uangnya, lalu tutup tinjauannya. Menutup tinjauan hanya mencatat; lisensinya tidak berubah.

Pembayaran yang belum punya lisensi, misalnya pembelian yang jumlahnya tidak cocok, hanya bisa ditutup sebagai "Sudah ditangani" dengan memilih lisensi pembelinya. Buat lisensinya dulu bila belum ada, dengan email pembeli. Dari lisensi itulah pembeli bisa mengajukan refund.

| Sebab | Biasanya |
|---|---|
| Jumlah atau merchant tidak cocok | `MIDTRANS_MERCHANT` salah. Periksa ini lebih dulu bila banyak yang muncul sekaligus. |
| Domain sudah punya lisensi berjalan | Pembeli membayar dua tagihan untuk domain yang sama. |
| Lisensi berubah sejak tagihan dibuat | Pembeli membayar tagihan lama setelah memperpanjang atau naik varian. |
| Lisensi dicabut atau sedang di-refund | Pembayaran masuk setelahnya. |
| Uang kembali lewat Midtrans | Kartu dibatalkan, chargeback, atau refund dari dasbor. Lisensinya masih berlaku sampai Anda mencabutnya. |

## Memindahkan lisensi ke orang lain

Ganti email pemegangnya lewat **Ubah**. Lisensinya lepas dari akun lama dan menjadi milik akun dengan email baru saat orang itu membukanya. Tagihan yang belum dibayar pemegang lama ditutup. Selesaikan dulu refund yang terbuka; selama itu emailnya tidak bisa diganti.

## Gangguan di pihak kita

Package tetap membuka panel pembeli sampai 14 hari tanpa server ini. Bila gangguannya sampai mengunci pembeli yang lisensinya masih berlaku, ganti waktunya: buka lisensinya, **Perpanjang**, lalu **Per hari**.
