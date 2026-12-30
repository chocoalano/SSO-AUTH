# Pembelian Lisensi Panda Panel Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Developer pemakai Panda Panel membeli, membayar, memperpanjang, dan mengurus key-nya sendiri di `/panda-panel`.

**Architecture:** Tabel pesanan sendiri di samping tagihan tenant, dengan pembacaan jawaban Midtrans yang dipakai bersama. Semua uang masuk lewat satu fungsi `panda_orders::sync`, yang menerapkan pembayaran sekali di bawah kunci baris atau menandainya untuk ditinjau. Halaman pembeli ada di area masuk tanpa tenant.

**Tech Stack:** Laravel for Rust 0.1.5, PostgreSQL, Inertia v3 + React + TypeScript + shadcn, Midtrans Snap, crate `psl`.

**Spec:** [2026-12-30-panda-panel-purchase-design.md](../specs/2026-12-30-panda-panel-purchase-design.md), di atas [desain lisensi](../specs/2026-12-30-panda-panel-license-design.md).

## Global Constraints

- Harga per bulan: `single` Rp 1.000.000, `saas` Rp 3.000.000; periode 1, 3, 6, 12 bulan; kelipatan penuh.
- Naik varian: `ceil(2.000.000 × (bulan utuh × 30 + min(sisa hari dibulatkan ke atas, 30)) ÷ 30)`; sisa paling sedikit 2 hari.
- Tagihan berlaku 24 jam sejak dibuat; pemeriksaan ulang 3 hari; buang tagihan tak dibayar milik akun terhapus setelah 7 hari.
- Ganti domain: 14 hari; kembali ke domain sebelumnya: 28 hari. Refund tanpa alasan: 14 hari. Pengingat: 14, 7, 1 hari.
- Key lengkap tidak pernah ada di props, log, email, audit, atau sesi tanpa enkripsi. Rekening tujuan tidak pernah ada di audit.
- Milik orang lain dijawab 404. Teks berbahasa Indonesia. `APP_NAME` tidak ditulis langsung.
- Tidak ada commit kecuali diminta pemilik. Tes tagihan tenant tidak diubah.

## Review Focus

- Dua notifikasi Midtrans yang sama datang bersamaan: diterapkan sekali. → Task 3
- Pembeli membuka dua tab dan membayar tagihan lama yang sudah diganti: uangnya diterapkan bila masih cocok, selain itu ditinjau. → Task 3
- Email pemegang ditulis superadmin dengan huruf besar: tetap diklaim. → Task 4
- Pembeli tanpa password (masuk lewat Google) menekan "Tampilkan key": diberi tahu cara membuat password. → Task 4
- Lisensi habis tepat saat halaman terbuka: naik varian ditolak dengan arahan memperpanjang. → Task 3

---

### Task 1: Pondasi bersama

**Files:** Modify `src/midtrans.rs`, `src/actions/billing.rs`, `src/actions/panda_licenses.rs`, `Cargo.toml`; Test `tests/panda_licenses.rs`.

**Produces:** `midtrans::outcome(order_id, amount) -> Result<Outcome, MidtransError>`; `Outcome::{NotStarted, Waiting, Paid{method}, Expired, Failed, Reversed{in_full}, Mismatched{is_paid}}`; `midtrans::call_off(order_id, payment_page: &str)`; `domain_of` menolak akhiran publik.

- [x] Tes akhiran publik (`co.id`, `www.my.id`, `vercel.app`, `github.io` ditolak; `toko.vercel.app` diterima)
- [x] `outcome` dipisah dari `billing::sync`; `tests/billing.rs` dan `tests/in_app_billing.rs` lulus tanpa diubah
- [x] `Reversed{in_full}`, `Mismatched{is_paid}`, dan `call_off` (batalkan sesi Snap; bila sudah berjalan, kedaluwarsakan transaksinya)

### Task 2: Data, setelan, dan syarat

**Files:** Create `database/migrations/2026_12_30_000001_create_panda_order_tables.rs`, `src/models/panda_order.rs`, `src/models/panda_refund.rs`, `src/config/panda.rs`, `src/actions/panda_terms.rs`, `resources/views/panda/{terms,contract}.html`; Modify `src/models/panda_license.rs`, `.env.example`, `src/testing.rs`.

**Produces:**
- `PandaLicense` + `user_id: Option<u64>`, `previous_domain`, `domain_changed_at`, `reminded_days: Option<i64>`; `PandaLicensePolicy::manage`.
- `PandaOrder { number, user_id, panda_license_id, panda_terms_id, kind: OrderKind, status: InvoiceStatus, edition, domain, months, monthly_amount, amount, license_ends_at, buyer_name, buyer_email, sandbox, redirect_url, payment_type, paid_at, review: Option<Review> }`; `PandaOrderPolicy::manage`; `PandaTerms { hash, body }`.
- `PandaRefund { panda_license_id, user_id, buyer_email, by_right, reason, destination: Option<Encrypted<String>>, status: RefundStatus, amount, note, decided_at }`.
- `panda_terms::seller() -> Seller`, `current() -> PandaTerms`, `contract(&PandaOrder) -> String`.

- [x] Tes: teks yang sama memberi versi yang sama; identitas penjual yang berubah memberi versi baru; tagihan lama tetap menunjuk versi lama
- [x] Migrasi, model, setelan, templat

### Task 3: Uang

**Files:** Create `src/actions/panda_orders.rs`, `tests/panda_orders.rs`; Modify `src/http/handlers/midtrans_notifications.rs`, `src/console/{mod,panda}.rs`, `src/mail/mod.rs`, `resources/views/mail/panda-notice.html`.

**Produces:** `is_open()`, `price(Edition) -> i64`, `upgrade_amount(now, ends_at) -> i64`, `purchase(&User, Purchase, &PandaTerms)`, `renew(&User, PandaLicense, Edition, months, &PandaTerms)`, `upgrade(&User, PandaLicense, &PandaTerms)` (semua `-> PandaOrder`), `payment_page(PandaOrder) -> String`, `sync(&PandaOrder)`, `reconcile() -> usize`, `resolve(PandaOrder, Resolution)`; perintah `panda:sync-orders` (tiap jam).

- [x] Tes hitungan: 15 hari = 1.000.000; tepat 12 bulan = 24.000.000; 31 hari dalam sebulan ≤ 2.000.000; 2 hari = 133.334
- [x] Tes setiap baris "Kapan pembelian terbuka" dan setiap baris "Saat uang masuk", kedua celah harga, notifikasi ganda, tidak cocok, dibalik, tagihan diganti, webhook hilang
- [x] Implementasi sampai lulus

### Task 4: Mengurus lisensi

**Files:** Modify `src/actions/panda_licenses.rs`, `src/actions/account_lifecycle.rs`; Create `tests/panda_buyers.rs`.

**Produces:** `claim(&User)`, `owned_by(&User)`, `domain_changes_at(&PandaLicense) -> Option<Timestamp>`, `move_domain(PandaLicense, String)`, `prolong(PandaLicense, days)`, `remind() -> usize`; perintah `panda:remind` (harian 01:00 UTC = 08:00 WIB).

- [x] Tes klaim (terverifikasi, belum terverifikasi, huruf besar, ganti email pemegang), aturan domain 14/28 hari, pengingat sekali per tahap, hapus akun
- [x] Implementasi sampai lulus

### Task 5: Refund

**Files:** Create `src/actions/panda_refunds.rs`, `tests/panda_refunds.rs`.

**Produces:** `offer(&User, &PandaLicense) -> Offer { by_right, until, amount }`, `request`, `correct`, `withdraw`, `begin`, `send_back`, `complete(refund, amount)`, `reject(refund, note)`.

- [x] Tes hari ke-14 dan ke-15, satu kali per akun dan per email, penarikan setelah diproses, jumlah, tagihan uji coba, penghapusan rekening
- [x] Implementasi sampai lulus

### Task 6: Halaman pembeli

**Files:** Create `src/http/handlers/panda/{mod,licenses,orders,order_payments,order_status_checks,order_contracts,license_renewals,license_upgrades,license_domains,license_keys,license_key_reveals,license_refunds,terms}.rs`, `resources/js/pages/panda/{Licenses,License,NewOrder,Order,Terms}.tsx`, `resources/js/components/panda/*.tsx`; Modify `src/routes/web.rs`, `resources/js/layouts/ConsoleLayout.tsx`.

- [x] Tes HTTP: alur beli sampai key terlihat, 404 untuk orang lain di setiap alamat, password wajib untuk key, key tidak ada di props
- [x] Handler, rute, halaman

### Task 7: Superadmin

**Files:** Create `src/http/handlers/superadmin/{panda_order_reviews,panda_refund_processings,panda_refund_completions,panda_refund_rejections}.rs`; Modify `panda_licenses.rs`, `panda_license_extensions.rs`, `overview.rs`, `labels.ts`, `PandaLicense(s).tsx`.

- [x] Tes: tinjauan ditutup dengan dua cara, alur refund, perpanjangan per hari, formulir basi ditolak, daftar perhatian
- [x] Handler dan halaman

### Task 8: Pemeriksaan akhir

- [x] Semua tes, `cargo fmt --check`, clippy `-D warnings`, `types:check`, `vp check` berkas yang disentuh, `npm run build`
- [x] Alur lengkap di peramban dengan Midtrans tiruan, terang, gelap, dan ponsel
- [x] Satu pemeriksa independen atas seluruh perubahan
- [x] `docs/panda-panel.md`: setelan, perintah, dan urutan membuka penjualan
