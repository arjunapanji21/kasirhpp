-- KasirHPP — 001_initial_schema.sql
-- Source: docs/DATABASE.md v1.0.0 §3.1 DDL (17 tables, 10 indexes), copied verbatim;
-- no tables, columns or indexes invented.
-- Apply with: sqlite3 kasirhpp.db < migrations/001_initial_schema.sql

-- ============================================================================
-- KasirHPP Production SQLite Schema (v1.0.0)
-- Enforce PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; at connection
-- ============================================================================

-- 1. Singleton Store & Hardware Configuration
CREATE TABLE IF NOT EXISTS store_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    store_name TEXT NOT NULL DEFAULT 'Usaha Saya',
    store_address TEXT NOT NULL DEFAULT '',
    store_phone TEXT NOT NULL DEFAULT '',
    receipt_footer TEXT NOT NULL DEFAULT 'Terima kasih atas kunjungan Anda',
    paper_width_mm INTEGER NOT NULL DEFAULT 58 CHECK (paper_width_mm IN (58, 80)),
    printer_mac_address TEXT,
    printer_device_name TEXT,
    low_margin_threshold_pct INTEGER NOT NULL DEFAULT 20 CHECK (low_margin_threshold_pct BETWEEN 0 AND 100),
    onboarding_completed INTEGER NOT NULL DEFAULT 0 CHECK (onboarding_completed IN (0, 1)),
    last_backup_at TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 2. Users & Role-Based Access Control (Free: 1 OWNER | Pro: OWNER + CASHIERs)
CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    full_name TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('OWNER', 'CASHIER')),
    pin_hash TEXT NOT NULL,
    pin_salt TEXT NOT NULL,
    biometric_enabled INTEGER NOT NULL DEFAULT 0 CHECK (biometric_enabled IN (0, 1)),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 3. Double-Entry Chart of Accounts (COA)
CREATE TABLE IF NOT EXISTS accounts (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    account_type TEXT NOT NULL CHECK (
        account_type IN ('ASSET', 'LIABILITY', 'EQUITY', 'REVENUE', 'COGS', 'EXPENSE')
    ),
    normal_balance TEXT NOT NULL CHECK (normal_balance IN ('DEBIT', 'CREDIT')),
    is_system INTEGER NOT NULL DEFAULT 1 CHECK (is_system IN (0, 1)),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

-- 4. Double-Entry Accounting Journal Headers
CREATE TABLE IF NOT EXISTS journal_headers (
    id TEXT PRIMARY KEY,
    entry_date TEXT NOT NULL,
    source_type TEXT NOT NULL CHECK (
        source_type IN ('ONBOARDING', 'PURCHASE', 'EXPENSE', 'SALE', 'SALE_VOID', 'CAPITAL_TRANSFER')
    ),
    source_id TEXT NOT NULL,
    description TEXT NOT NULL,
    created_by TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 5. Double-Entry Accounting Journal Lines
CREATE TABLE IF NOT EXISTS journal_lines (
    id TEXT PRIMARY KEY,
    journal_id TEXT NOT NULL REFERENCES journal_headers(id) ON DELETE CASCADE,
    account_code TEXT NOT NULL REFERENCES accounts(code) ON DELETE RESTRICT,
    debit_amount INTEGER NOT NULL DEFAULT 0 CHECK (debit_amount >= 0),
    credit_amount INTEGER NOT NULL DEFAULT 0 CHECK (credit_amount >= 0),
    memo TEXT,
    CHECK (
        (debit_amount > 0 AND credit_amount = 0) OR
        (credit_amount > 0 AND debit_amount = 0)
    )
);

-- 6. Raw Materials & Unit Conversion Master
CREATE TABLE IF NOT EXISTS raw_materials (
    id TEXT PRIMARY KEY,
    sku TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    purchase_unit_label TEXT NOT NULL,
    base_unit_label TEXT NOT NULL,
    conversion_factor REAL NOT NULL DEFAULT 1.0 CHECK (conversion_factor > 0),
    stock_base_qty REAL NOT NULL DEFAULT 0.0,
    min_stock_base_qty REAL NOT NULL DEFAULT 0.0 CHECK (min_stock_base_qty >= 0),
    current_unit_cost INTEGER NOT NULL DEFAULT 0 CHECK (current_unit_cost >= 0),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 7. Product Categories
CREATE TABLE IF NOT EXISTS product_categories (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

-- 8. Sellable Products & Per-Unit Production Cost
CREATE TABLE IF NOT EXISTS products (
    id TEXT PRIMARY KEY,
    category_id TEXT NOT NULL REFERENCES product_categories(id) ON DELETE RESTRICT,
    sku TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    selling_price INTEGER NOT NULL CHECK (selling_price >= 0),
    unit_production_cost INTEGER NOT NULL DEFAULT 0 CHECK (unit_production_cost >= 0),
    cached_material_hpp INTEGER NOT NULL DEFAULT 0 CHECK (cached_material_hpp >= 0),
    cached_total_hpp INTEGER NOT NULL DEFAULT 0 CHECK (cached_total_hpp >= 0),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 9. Product Recipes (Bill of Materials per 1 Unit Sold)
CREATE TABLE IF NOT EXISTS product_recipes (
    id TEXT PRIMARY KEY,
    product_id TEXT NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    material_id TEXT NOT NULL REFERENCES raw_materials(id) ON DELETE RESTRICT,
    usage_base_qty REAL NOT NULL CHECK (usage_base_qty > 0),
    UNIQUE (product_id, material_id)
);

-- 10. Material Purchase Receipts (Nota Belanja Bahan)
CREATE TABLE IF NOT EXISTS purchase_receipts (
    id TEXT PRIMARY KEY,
    receipt_number TEXT NOT NULL UNIQUE,
    supplier_name TEXT NOT NULL DEFAULT 'Supplier Umum',
    purchase_date TEXT NOT NULL,
    payment_account_code TEXT NOT NULL CHECK (payment_account_code IN ('1101', '1102'))
        REFERENCES accounts(code) ON DELETE RESTRICT,
    total_amount INTEGER NOT NULL CHECK (total_amount >= 0),
    notes TEXT,
    journal_id TEXT NOT NULL REFERENCES journal_headers(id) ON DELETE RESTRICT,
    created_by TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 11. Material Purchase Receipt Line Items
CREATE TABLE IF NOT EXISTS purchase_receipt_items (
    id TEXT PRIMARY KEY,
    purchase_id TEXT NOT NULL REFERENCES purchase_receipts(id) ON DELETE CASCADE,
    material_id TEXT NOT NULL REFERENCES raw_materials(id) ON DELETE RESTRICT,
    purchased_qty REAL NOT NULL CHECK (purchased_qty > 0),
    converted_base_qty REAL NOT NULL CHECK (converted_base_qty > 0),
    line_total_cost INTEGER NOT NULL CHECK (line_total_cost >= 0),
    computed_unit_cost INTEGER NOT NULL CHECK (computed_unit_cost >= 0)
);

-- 12. Quick Templates for Recurring Operational Expenses
CREATE TABLE IF NOT EXISTS expense_templates (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    expense_account_code TEXT NOT NULL REFERENCES accounts(code) ON DELETE RESTRICT,
    default_amount INTEGER NOT NULL DEFAULT 0 CHECK (default_amount >= 0),
    default_payment_account_code TEXT NOT NULL DEFAULT '1101' CHECK (default_payment_account_code IN ('1101', '1102'))
        REFERENCES accounts(code) ON DELETE RESTRICT,
    sort_order INTEGER NOT NULL DEFAULT 0
);

-- 13. Daily Operational & Overhead Expenses
CREATE TABLE IF NOT EXISTS operational_expenses (
    id TEXT PRIMARY KEY,
    expense_number TEXT NOT NULL UNIQUE,
    expense_date TEXT NOT NULL,
    title TEXT NOT NULL,
    expense_account_code TEXT NOT NULL REFERENCES accounts(code) ON DELETE RESTRICT,
    payment_account_code TEXT NOT NULL CHECK (payment_account_code IN ('1101', '1102'))
        REFERENCES accounts(code) ON DELETE RESTRICT,
    amount INTEGER NOT NULL CHECK (amount > 0),
    notes TEXT,
    journal_id TEXT NOT NULL REFERENCES journal_headers(id) ON DELETE RESTRICT,
    created_by TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 14. POS Sales Transactions
CREATE TABLE IF NOT EXISTS sales (
    id TEXT PRIMARY KEY,
    client_request_id TEXT NOT NULL UNIQUE,
    receipt_number TEXT NOT NULL UNIQUE,
    sale_date TEXT NOT NULL,
    cashier_id TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    subtotal_amount INTEGER NOT NULL CHECK (subtotal_amount >= 0),
    discount_amount INTEGER NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    grand_total_amount INTEGER NOT NULL CHECK (grand_total_amount >= 0),
    total_hpp_amount INTEGER NOT NULL CHECK (total_hpp_amount >= 0),
    payment_method TEXT NOT NULL CHECK (payment_method IN ('CASH', 'QRIS', 'TRANSFER')),
    payment_account_code TEXT NOT NULL CHECK (payment_account_code IN ('1101', '1102'))
        REFERENCES accounts(code) ON DELETE RESTRICT,
    amount_tendered INTEGER NOT NULL CHECK (amount_tendered >= 0),
    change_amount INTEGER NOT NULL DEFAULT 0 CHECK (change_amount >= 0),
    status TEXT NOT NULL DEFAULT 'COMPLETED' CHECK (status IN ('COMPLETED', 'VOIDED')),
    void_reason TEXT,
    voided_at TEXT,
    journal_id TEXT NOT NULL REFERENCES journal_headers(id) ON DELETE RESTRICT,
    void_journal_id TEXT REFERENCES journal_headers(id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 15. POS Sales Line Items (With Immutable HPP Snapshot at Moment of Sale)
CREATE TABLE IF NOT EXISTS sale_items (
    id TEXT PRIMARY KEY,
    sale_id TEXT NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
    product_id TEXT NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    product_name_snapshot TEXT NOT NULL,
    qty INTEGER NOT NULL CHECK (qty > 0),
    unit_selling_price INTEGER NOT NULL CHECK (unit_selling_price >= 0),
    unit_material_hpp_snapshot INTEGER NOT NULL CHECK (unit_material_hpp_snapshot >= 0),
    unit_production_cost_snapshot INTEGER NOT NULL CHECK (unit_production_cost_snapshot >= 0),
    unit_total_hpp_snapshot INTEGER NOT NULL CHECK (unit_total_hpp_snapshot >= 0),
    line_revenue_total INTEGER NOT NULL CHECK (line_revenue_total >= 0),
    line_hpp_total INTEGER NOT NULL CHECK (line_hpp_total >= 0)
);

-- 16. Raw Material Inventory Audit Ledger
CREATE TABLE IF NOT EXISTS inventory_movements (
    id TEXT PRIMARY KEY,
    material_id TEXT NOT NULL REFERENCES raw_materials(id) ON DELETE RESTRICT,
    movement_type TEXT NOT NULL CHECK (
        movement_type IN ('OPENING_STOCK', 'PURCHASE_IN', 'SALE_DEDUCT', 'SALE_VOID_RETURN', 'STOCK_OPNAME_ADJ')
    ),
    reference_id TEXT NOT NULL,
    qty_delta_base REAL NOT NULL,
    balance_after_base REAL NOT NULL,
    unit_cost_at_event INTEGER NOT NULL CHECK (unit_cost_at_event >= 0),
    created_by TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- 17. Encrypted Backup & Restore Audit Log
CREATE TABLE IF NOT EXISTS backup_history (
    id TEXT PRIMARY KEY,
    action_type TEXT NOT NULL CHECK (action_type IN ('EXPORT', 'IMPORT')),
    file_name TEXT NOT NULL,
    sha256_checksum TEXT NOT NULL,
    is_password_protected INTEGER NOT NULL DEFAULT 0 CHECK (is_password_protected IN (0, 1)),
    performed_by TEXT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- ============================================================================
-- Performance Indexes for Portrait Mobile Reporting & POS Search
-- ============================================================================
CREATE INDEX IF NOT EXISTS idx_journal_headers_date ON journal_headers(entry_date);
CREATE INDEX IF NOT EXISTS idx_journal_lines_journal_id ON journal_lines(journal_id);
CREATE INDEX IF NOT EXISTS idx_journal_lines_account_code ON journal_lines(account_code);
CREATE INDEX IF NOT EXISTS idx_products_category_active ON products(category_id, is_active);
CREATE INDEX IF NOT EXISTS idx_product_recipes_material_id ON product_recipes(material_id);
CREATE INDEX IF NOT EXISTS idx_purchase_receipts_date ON purchase_receipts(purchase_date);
CREATE INDEX IF NOT EXISTS idx_operational_expenses_date ON operational_expenses(expense_date);
CREATE INDEX IF NOT EXISTS idx_sales_date_status ON sales(sale_date, status);
CREATE INDEX IF NOT EXISTS idx_sale_items_sale_id ON sale_items(sale_id);
CREATE INDEX IF NOT EXISTS idx_inventory_movements_material_date ON inventory_movements(material_id, created_at);

PRAGMA user_version = 1;
