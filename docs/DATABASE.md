# Database Architecture & Production Schema (`DATABASE.md`)

| Field | Specification |
| :--- | :--- |
| **Project Name** | **KasirHPP** |
| **Document Version** | `1.0.0` |
| **Schema Version** | `1` (`PRAGMA user_version = 1`) |
| **Database Engine** | Embedded **SQLite 3** (`rusqlite` / `sqlx` bundled in Rust Core) |
| **Concurrency & Durability** | `WAL` Mode (`journal_mode = WAL`), `foreign_keys = ON`, `synchronous = FULL` |
| **Monetary Precision** | Exact Signed 64-Bit Integers (`INTEGER` / `i64` in Whole Rupiah — Zero Float Drift) |

---

## 1. Persistence Architecture Overview

### 1.1 Single Source of Truth & Connection Pragmas
**KasirHPP** stores all operational, recipe costing, inventory, and double-entry accounting records inside a single local SQLite database file (`kasirhpp.db`) located in the application's private internal storage directory (`/data/data/com.kasirhpp.app/databases/kasirhpp.db`).

Every database connection opened by the Rust Core executes the following mandatory initialization pragmas before serving any IPC command:

```sql
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
PRAGMA synchronous = FULL;
PRAGMA temp_store = MEMORY;
PRAGMA cache_size = -16000; -- 16 MB page cache
```

### 1.2 Concurrency & Atomic Accounting Guarantees
1. **Serialized Write Mutex:** All mutating Rust IPC commands acquire an application-level `tokio::sync::Mutex<()>` write lock and wrap all reads/writes inside an explicit `BEGIN IMMEDIATE TRANSACTION ... COMMIT` block.
2. **Immutable Double-Entry Ledger:** Financial statements (**Profit & Loss**, **Cash Flow**, and **Balance Sheet**) are never computed from mutable summary counters. Instead, every financial event atomically writes balanced rows to `journal_headers` and `journal_lines` where `SUM(debit_amount) == SUM(credit_amount)`.
3. **Point-in-Time HPP Snapshots:** Because raw material costs fluctuate whenever new supplier purchase receipts (*nota belanja bahan*) are entered, `sale_items` captures an immutable snapshot of `unit_material_hpp`, `unit_production_cost`, and `unit_total_hpp` at the exact timestamp of each POS checkout.
4. **Zero-Float Integer Arithmetic:**
   - All currency columns (`*_amount`, `*_price`, `*_cost`, `*_balance`) are stored as `INTEGER` (`i64` in Rust) representing whole Rupiah (`Rp 1 = 1`).
   - Physical ingredient quantities (`stock_qty`, `usage_qty`, `purchased_qty`) are stored as `REAL` in standardized base units (`gram`, `ml`, or `pcs`) with deterministic rounding rules in Rust Core.

---

## 2. Entity-Relationship Overview

| Entity (Table Name) | Primary Key | Foreign Keys | Cardinality & Architectural Role |
| :--- | :--- | :--- | :--- |
| **`store_settings`** | `id` (`INTEGER CHECK(id = 1)`) | None | Singleton (`1:1`) storing business identity, thermal printer MAC/width, and onboarding state. |
| **`users`** | `id` (`TEXT` UUIDv4) | None | Stores `OWNER` (Free & Pro) and `CASHIER` (Pro) profiles with `Argon2id` PIN hashes. |
| **`accounts`** | `code` (`TEXT`, e.g., `'1101'`) | None | Standard MSME Chart of Accounts (`ASSET`, `LIABILITY`, `EQUITY`, `REVENUE`, `COGS`, `EXPENSE`). |
| **`journal_headers`** | `id` (`TEXT` UUIDv4) | `created_by -> users(id)` | Master accounting journal header (`1:N` with `journal_lines`) linking source modules to the ledger. |
| **`journal_lines`** | `id` (`TEXT` UUIDv4) | `journal_id -> journal_headers(id)`, `account_code -> accounts(code)` | Individual debit/credit postings driving Profit & Loss, Cash Flow, and Balance Sheet queries. |
| **`raw_materials`** | `id` (`TEXT` UUIDv4) | None | Master raw ingredients/packaging with unit conversion factors, stock levels, and weighted-avg unit cost. |
| **`product_categories`** | `id` (`TEXT` UUIDv4) | None | Organizational categories for portrait POS catalog filtering (`Food`, `Beverage`, `Add-on`). |
| **`products`** | `id` (`TEXT` UUIDv4) | `category_id -> product_categories(id)` | Sellable menu items storing `selling_price`, `unit_production_cost`, and live cached `True Unit HPP`. |
| **`product_recipes`** | `id` (`TEXT` UUIDv4) | `product_id -> products(id)`, `material_id -> raw_materials(id)` | Bill of Materials (`N:M` junction) defining exact ingredient quantities per 1 unit of product. |
| **`purchase_receipts`** | `id` (`TEXT` UUIDv4) | `payment_account_code -> accounts(code)`, `journal_id -> journal_headers(id)`, `created_by -> users(id)` | Header record for supplier ingredient purchase receipts (*nota belanja bahan*). |
| **`purchase_receipt_items`** | `id` (`TEXT` UUIDv4) | `purchase_id -> purchase_receipts(id)`, `material_id -> raw_materials(id)` | Line items (`1:N`) recording purchased units, base unit conversion, and unit cost updates. |
| **`expense_templates`** | `id` (`TEXT` UUIDv4) | `expense_account_code -> accounts(code)` | 1-tap quick templates for recurring daily overhead (e.g., LPG gas, ice cubes, daily booth power). |
| **`operational_expenses`** | `id` (`TEXT` UUIDv4) | `expense_account_code -> accounts(code)`, `payment_account_code -> accounts(code)`, `journal_id -> journal_headers(id)`, `created_by -> users(id)` | Daily operational & overhead expenses posted directly to Expense and Cash/Bank accounts. |
| **`sales`** | `id` (`TEXT` UUIDv4) | `cashier_id -> users(id)`, `payment_account_code -> accounts(code)`, `journal_id -> journal_headers(id)` | POS receipt header with `client_request_id` idempotency guard, payment tender, and void audit fields. |
| **`sale_items`** | `id` (`TEXT` UUIDv4) | `sale_id -> sales(id)`, `product_id -> products(id)` | Sold line items (`1:N`) freezing `unit_price` and `unit_total_hpp` at time of transaction. |
| **`inventory_movements`** | `id` (`TEXT` UUIDv4) | `material_id -> raw_materials(id)`, `created_by -> users(id)` | Immutable stock ledger logging every purchase intake, POS recipe deduction, adjustment, and void reversal. |
| **`backup_history`** | `id` (`TEXT` UUIDv4) | `performed_by -> users(id)` | Audit log of encrypted `.khpp.bak` exports and restores with SHA-256 verification digests. |

---

## 3. Complete Production Schema (SQLite DDL & Seed Data)

### 3.1 DDL Schema (`001_initial_schema.sql`)

```sql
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
    -- M12 (migration 004): harga beli per 1 purchase unit, the material
    -- cost basis. current_unit_cost is a derived cache only.
    purchase_price INTEGER NOT NULL DEFAULT 0 CHECK (purchase_price >= 0),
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
```

### 3.2 Initial Seed Data (`001_seed_defaults.sql`)

```sql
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
```

### 3.3 Core Financial Statement SQL Queries (Deterministic Reporting)

1. **Balance Sheet (`Neraca`) Query as of `asOfDate`:**
   - **Assets:** `SUM(debit_amount - credit_amount)` for accounts `1101`, `1102`, `1201` where `entry_date <= asOfDate`.
   - **Equity & Current Earnings:** `SUM(credit_amount - debit_amount)` for all `EQUITY`, `REVENUE`, `COGS`, and `EXPENSE` accounts where `entry_date <= asOfDate` (since `Net Income = Revenue - COGS - Expense` closes mathematically into Equity).
   - **Invariant Check:** Rust Core asserts `TotalAssets == TotalLiabilities + TotalEquity` before returning the payload to the UI.

2. **Profit & Loss (`Laba Rugi`) Query for `[startDate, endDate]`:**
   - **Net Revenue:** `SUM(credit_amount - debit_amount)` for `account_type = 'REVENUE'`.
   - **Total COGS (`HPP Terjual`):** `SUM(debit_amount - credit_amount)` for `account_code = '5101'`.
   - **Gross Profit (`Laba Kotor`):** `Net Revenue - Total COGS`.
   - **Operating Overhead (`Biaya Operasional`):** Grouped `SUM(debit_amount - credit_amount)` by `account_code` (`5201..5207`).
   - **Net Profit (`Laba Bersih`):** `Gross Profit - SUM(Operating Overhead)`.

3. **Cash Flow (`Arus Kas`) Query for `[startDate, endDate]`:**
   - Directly queries `journal_lines` touching cash/bank accounts (`account_code IN ('1101', '1102')`) grouped by `journal_headers.source_type` (`SALE`, `SALE_VOID`, `PURCHASE`, `EXPENSE`, `CAPITAL_TRANSFER`), reconciling `Opening Cash & Bank Balance` to `Closing Cash & Bank Balance`.

---

## 4. Secret Encryption, Query Optimization & Backup/Migration Strategy

### 4.1 Secrets Separation (SQLite vs. Android Keystore)
To guarantee that exported database backups remain portable across devices without leaking device-specific cryptographic keys:
- **Stored Inside SQLite (`kasirhpp.db`):** Store data, user accounts with `Argon2id` PIN hashes, Chart of Accounts, recipes, HPP snapshots, sales, purchases, expenses, and double-entry journals.
- **Stored Inside Android Keystore (Hardware-Backed):**
  - `com.kasirhpp.license_token`: Verified `Ed25519` Pro license string.
  - `com.kasirhpp.portable_backup_key`: Deterministic 256-bit key used when the user selects **Standard 1-Tap Portable Backup** (allowing seamless import on any replacement Android phone running KasirHPP).

### 4.2 Atomic Backup & Device Migration Protocol
1. **Export (`backup_export_archive`):**
   - Acquires Rust write mutex.
   - Executes `VACUUM INTO '/data/data/com.kasirhpp.app/cache/kasirhpp_clean.db';` to produce a standalone, defragmented SQLite file with zero pending WAL frames.
   - Computes `SHA-256` hex digest of `kasirhpp_clean.db` and writes `manifest.json` (`{ "schema_version": 1, "app_version": "1.0.0", "store_name": "...", "sha256": "...", "record_counts": {...} }`).
   - Packages both files into an in-memory ZIP buffer, encrypts with **AES-256-GCM** (random 96-bit nonce prepended to ciphertext), and writes to the user-selected Android SAF URI (`KasirHPP_Backup_YYYYMMDD_HHMM.khpp.bak`).
   - Updates `store_settings.last_backup_at` and logs the export in `backup_history`.
2. **Import / Restore (`backup_restore_archive`):**
   - Decrypts the selected `.khpp.bak` file in memory and validates `manifest.json` (`schema_version <= CURRENT_SCHEMA_VERSION` and exact `SHA-256` match against extracted SQLite bytes).
   - Creates a local rollback copy (`kasirhpp_pre_restore.db`) of the current database.
   - Closes active SQLite pool handles, atomically replaces `kasirhpp.db` (and removes stale `-wal`/`-shm` sidecar files), reopens the pool, runs `PRAGMA integrity_check;`, and executes forward migrations if `manifest.schema_version < CURRENT_SCHEMA_VERSION`.

### 4.3 Forward Schema Migration Strategy
- Every future app release checks `PRAGMA user_version` at startup inside Rust Core.
- Sequential embedded SQL migration scripts (`002_*.sql`, `003_*.sql`) execute inside individual transactions, incrementing `PRAGMA user_version` atomically so older backups imported into newer versions of KasirHPP upgrade seamlessly without data loss.
