# Desain Tahap 4: Database per Tenant

Tanggal: 8 Desember 2026 · Acuan: PRD-03

## Bentuk

- **Database central** (yang sudah ada): akun, tenant, keanggotaan, aktivasi, registry database.
- **Satu database per tenant**: `<prefix>_tenant_<id tenant>`.
  - skema `platform`: catatan migrasi, hanya untuk provisioner.
  - skema `core`: perusahaan dan cabang.
  - skema per aplikasi (`hrms`, `fatms`, ...): dibuat saat aplikasinya diaktifkan. Tabelnya milik aplikasi itu, jadi untuk sekarang kosong.

## Role

| Role | Login | Hak |
|---|---|---|
| `..._owner` | tidak | pemilik database dan skema, dipakai saat migrasi |
| `..._core` | ya | baca, tambah, ubah di skema `core`; tidak bisa menghapus atau membuat tabel |
| `..._<app>` | ya | hanya skemanya sendiri |

`CONNECT` dicabut dari `PUBLIC`, jadi role tenant A tidak bisa membuka database tenant B. Password acak, disimpan terenkripsi (`APP_KEY`).

## Provisioning

Satu job (`ProvisionTenant`) yang menyamakan keadaan server dengan keadaan yang diminta di central. Semua langkah idempoten, jadi mengulang job adalah cara melanjutkan setelah gagal atau restart. Dikunci per tenant, antrean `provisioning`.

- Tenant: `requested → provisioning → active | failed`, `active ↔ suspended`.
- Aplikasi: `provisioning → active | failed`, `disabled`.

Gagal tidak pernah menjadi aktif. Pesan untuk pengguna hanya nama langkah; rinciannya di log.

Kredensial provisioner (`TENANCY_ADMIN_URL`) berhak membuat database dan role. Di luar produksi, bila kosong dipakai `DATABASE_URL`.

## Akses saat berjalan

`tenancy::on_core(&tenant, ...)` menjalankan query dengan role `core` milik tenant itu. Tidak ada tenant global yang bisa berubah. Tenant yang belum aktif ditolak.

## Backup

`tenants:backup` (harian) menulis dump terenkripsi, menyimpan 7 terakhir. `tenants:restore` selalu ke database baru yang terpisah.

## Belum dikerjakan dari PRD-03

- Entitlement dan kompatibilitas versi (TN-03): menunggu lisensi dan rilis aplikasi pertama.
- RPO 15 menit (TN-09): perlu arsip WAL di server database.
- API provisioning internal dan cara aplikasi mengambil kredensialnya: bagian PRD-04.
- Placement, kuota, upgrade terjadwal (TN-12).
