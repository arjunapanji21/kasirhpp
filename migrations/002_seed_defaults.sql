-- KasirHPP — 002_seed_defaults.sql
-- Source: docs/DATABASE.md v1.0.0 §3.2 seed (store_settings, 14 COA accounts,
-- 3 product categories, 3 expense templates), copied verbatim.

-- ============================================================================
-- KasirHPP Default Chart of Accounts & Singleton Settings Seed
-- ============================================================================

INSERT OR IGNORE INTO store_settings (id, store_name, receipt_footer, paper_width_mm, onboarding_completed)
VALUES (1, 'KasirHPP Store', 'Terima kasih telah berbelanja', 58, 0);

-- Standard MSME Double-Entry Chart of Accounts
INSERT OR IGNORE INTO accounts (code, name, account_type, normal_balance, is_system) VALUES
    ('1101', 'Kas Tunai (Cash Drawer)', 'ASSET', 'DEBIT', 1),
    ('1102', 'Rekening Bank & QRIS', 'ASSET', 'DEBIT', 1),
    ('1201', 'Persediaan Bahan Baku', 'ASSET', 'DEBIT', 1),
    ('3101', 'Modal Awal & Tambahan Pemilik', 'EQUITY', 'CREDIT', 1),
    ('3102', 'Prive / Penarikan Pemilik', 'EQUITY', 'DEBIT', 1),
    ('4101', 'Pendapatan Penjualan Produk', 'REVENUE', 'CREDIT', 1),
    ('4102', 'Potongan / Diskon Penjualan', 'REVENUE', 'DEBIT', 1),
    ('5101', 'Harga Pokok Penjualan (HPP)', 'COGS', 'DEBIT', 1),
    ('5201', 'Biaya Gas LPG & Bahan Bakar', 'EXPENSE', 'DEBIT', 1),
    ('5202', 'Biaya Listrik & Air', 'EXPENSE', 'DEBIT', 1),
    ('5203', 'Biaya Sewa Tempat / Lapak', 'EXPENSE', 'DEBIT', 1),
    ('5204', 'Biaya Gaji & Upah Harian', 'EXPENSE', 'DEBIT', 1),
    ('5205', 'Biaya Kemasan & Perlengkapan Non-Resep', 'EXPENSE', 'DEBIT', 1),
    ('5206', 'Biaya Promosi & Platform', 'EXPENSE', 'DEBIT', 1),
    ('5207', 'Biaya Operasional Lain-Lain', 'EXPENSE', 'DEBIT', 1);

-- Default Product Categories
INSERT OR IGNORE INTO product_categories (id, name, sort_order) VALUES
    ('cat-food-01', 'Makanan Utama', 1),
    ('cat-bev-02', 'Minuman', 2),
    ('cat-addon-03', 'Tambahan / Topping', 3);

-- Default Quick Expense Templates
INSERT OR IGNORE INTO expense_templates (id, title, expense_account_code, default_amount, default_payment_account_code, sort_order) VALUES
    ('tpl-exp-01', 'Isi Ulang Gas LPG 3kg', '5201', 22000, '1101', 1),
    ('tpl-exp-02', 'Token Listrik Lapak', '5202', 50000, '1101', 2),
    ('tpl-exp-03', 'Es Batu Kristal Harian', '5205', 15000, '1101', 3);
