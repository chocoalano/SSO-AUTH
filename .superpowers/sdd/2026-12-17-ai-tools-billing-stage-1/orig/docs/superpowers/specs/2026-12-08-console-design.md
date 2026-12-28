# Desain Tahap 3: Console

Tanggal: 8 Desember 2026 · Acuan: PRD-01

## Cakupan

| Kebutuhan | Isi |
|---|---|
| CP-01, CP-02 | Buat tenant (nama, slug), pindah tenant |
| CP-03, CP-04 | Katalog dan rencana aktivasi dengan prasyarat, dikonfirmasi pemilik |
| CP-06 | Nonaktifkan tanpa menghapus data, ditolak bila masih ada yang bergantung |
| CP-07 | Perusahaan (kode tidak bisa diubah) dan cabang |
| CP-08 | Undang, tangguhkan, cabut anggota; pemilik terakhir dilindungi |
| CP-09 | Launcher; SSO menolak aplikasi yang tidak aktif untuk pengguna |
| CP-11 | Jejak audit per tenant, hanya bisa dibaca |

**Ditunda:** database per tenant dan job provisioning (PRD-03, CP-05), billing dan lisensi (CP-10, CP-12), persona dan scope per perusahaan (PRD-02), panel platform admin.

Karena belum ada provisioning, aktivasi berlaku seketika.

## Aturan

- Peran: pemilik, admin, anggota. Admin tidak bisa mengubah pemilik.
- Bukan anggota aktif mendapat 404. Anggota biasa yang mencoba mengelola mendapat 403.
- Undangan diterima oleh akun dengan email terverifikasi yang sama.
- Klien SSO yang ditandai `--app KODE` hanya bisa dimasuki anggota aktif dari tenant yang mengaktifkan aplikasi itu. `userinfo` menyertakan daftar tenant tersebut. Saat akses hilang, token ditolak.
- Katalog dan dependensi aplikasi punya satu sumber di server, dipakai console dan landing page.
