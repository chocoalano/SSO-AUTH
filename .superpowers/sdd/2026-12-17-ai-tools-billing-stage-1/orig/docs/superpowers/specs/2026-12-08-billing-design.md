# Billing langganan dengan Midtrans

Acuan: PRD-01 CP-04, CP-10, CP-12. Harga paket belum diputuskan (PRD-00), jadi kode tidak memuat angka apa pun.

## Model

- Prabayar, per aplikasi per tenant, dalam rupiah per bulan. Pelanggan membayar 1, 3, 6, atau 12 bulan sekaligus.
- Operator menetapkan harga dengan `billing:price`. Aplikasi tanpa harga gratis.
- `BILLING_PAYMENTS_ENABLED=false`: tidak ada yang ditagih atau dibatasi.
- Tagihan billing terpisah dari jurnal FATMS.

## Hak pakai

Sebuah aplikasi boleh dipakai bila ia dan semua prasyaratnya gratis atau langganannya belum lewat masa tenggang 7 hari. Aturan ini diperiksa saat aktivasi dan saat SSO. Berakhirnya langganan tidak menghapus data atau database.

Saat harga dipasang pada aplikasi yang sudah dipakai tenant, tenant itu mendapat masa tenggang 7 hari.

## Pembayaran

Midtrans Snap dengan halaman bayar milik Midtrans (redirect). Tidak ada skrip pihak ketiga di halaman kita, sehingga client key tidak dipakai.

Status hanya dipercaya dari Get Status API yang dipanggil dengan server key. Notifikasi webhook, kembalinya pelanggan, dan tombol "Cek status" semuanya memicu pemeriksaan yang sama; isi notifikasi tidak dipercaya. Nominal (dan merchant, bila diisi) harus cocok. Tiap tagihan hanya bisa memperpanjang langganan satu kali.

Refund dan chargeback hanya ditandai dan dicatat di audit. Pencabutan masa langganan diputuskan operator.

## Belum termasuk

PPN dan faktur pajak, prorata, diskon, pengingat lewat email, tagihan berulang otomatis, kuota dan meter pemakaian (CP-12), peran billing admin tersendiri.
