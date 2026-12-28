use laravel::db::AnyTransaction;

/// The catalog as it was while it lived in the code. Later changes are made from the superadmin panel.
const APPS: &str = r#"
    ('HRMS', 'SDM & kehadiran', 'Data karyawan dan struktur organisasi, jadwal shift dan absensi, cuti, sampai draf penggajian.', 'fondasi', '[]', 1),
    ('FATMS', 'Keuangan & akuntansi', 'Bagan akun, jurnal yang selalu seimbang, piutang dan utang, kas dan bank, anggaran, laporan keuangan.', 'fondasi', '["HRMS"]', 2),
    ('GAMS', 'Umum & fasilitas', 'Permintaan layanan, pemesanan ruang tanpa bentrok, aset umum, dan pengajuan biaya.', 'operasional', '["HRMS","FATMS"]', 3),
    ('ITMS', 'Layanan IT', 'Tiket helpdesk, inventaris perangkat, lisensi perangkat lunak, dan permintaan akses.', 'operasional', '["HRMS","FATMS"]', 4),
    ('MTCMS', 'Perawatan & teknisi', 'Jadwal perawatan, perintah kerja, penugasan teknisi, dan catatan waktu henti mesin.', 'operasional', '["HRMS","FATMS"]', 5),
    ('ERP', 'Pembelian & produksi', 'Permintaan dan pesanan pembelian, penerimaan barang, daftar bahan, dan perintah produksi.', 'penjualan', '["HRMS","FATMS"]', 6),
    ('INVMS', 'Gudang & stok', 'Penerimaan, transfer antar gudang, stok opname, di atas satu buku stok yang sama.', 'penjualan', '["HRMS","FATMS"]', 7),
    ('CRM', 'Pelanggan & prospek', 'Prospek, tahapan penjualan, penawaran harga, kampanye, dan layanan pelanggan.', 'penjualan', '["HRMS","FATMS"]', 8),
    ('POS', 'Kasir & toko', 'Shift kasir, penjualan barang atau jasa, pembayaran, struk, dan retur.', 'penjualan', '["HRMS","FATMS"]', 9)
"#;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("business_apps", |table| {
            table.id();
            // Also names the application's schema in each tenant database, and its roles.
            table.string("code").length(16).unique();
            table.string("area");
            table.string("summary").length(500);
            table.string("category").length(16);
            table.json("requires");
            table.big_integer("position");
            table.timestamp("retired_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.query(laravel::db::sqlx::AssertSqlSafe(format!(
        "INSERT INTO business_apps (code, area, summary, category, requires, position, created_at, updated_at) \
         SELECT code, area, summary, category, requires::jsonb, position, now(), now() \
         FROM (VALUES {APPS}) AS app(code, area, summary, category, requires, position)"
    )))
    .statement()
    .await?;

    Ok(())
}
