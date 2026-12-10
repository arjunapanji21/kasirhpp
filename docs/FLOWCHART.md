# System Flowcharts & Deterministic Execution Lifecycles (`FLOWCHART.md`)

| Field | Specification |
| :--- | :--- |
| **Project Name** | **KasirHPP** |
| **Document Version** | `1.0.0` |
| **Diagram Standard** | Mermaid v10+ (`flowchart TD` & `sequenceDiagram`) |
| **Parity Reference** | Aligned with `PRD.md` v1.0.0, `DESIGN.md` v1.0.0, and `DATABASE.md` v1.0.0 |

---

## 1. End-to-End System Topology & Data Flow

### 1.1 Architecture & Local-First Data Flow Diagram

```mermaid
flowchart TD
    subgraph AndroidDevice["Android Portrait Mobile Device (100% Offline-First)"]
        subgraph WebView["Presentation Layer (React 19 + TypeScript + TailwindCSS)"]
            UI_POS["POS Cashier & Cart Sheet"]
            UI_HPP["Product & True HPP Builder"]
            UI_PUR["Material Purchase & Overhead"]
            UI_FIN["P&L, Cash Flow & Balance Sheet"]
            UI_SET["Settings, Backup & Pro License"]
        end

        subgraph TauriBridge["Tauri v2 Typed IPC Boundary"]
            IPC_GUARD["RBAC & Tier Gate (OWNER vs CASHIER / FREE vs PRO)"]
            IPC_MUTEX["tokio::sync::Mutex Write Serializer"]
        end

        subgraph RustCore["Rust Core Domain & Accounting Engine"]
            ENG_HPP["Weighted-Avg Cost & True Unit HPP Engine"]
            ENG_ACC["Double-Entry Ledger Engine (i64 Rupiah)"]
            ENG_SEC["Argon2id PIN & Ed25519 License Verifier"]
            ENG_BAK["VACUUM INTO + AES-256-GCM + SHA-256 Packer"]
        end

        subgraph StorageHardware["Local Persistence & Native Android Bridges"]
            SQLITE[("SQLite 3 WAL Mode\n(kasirhpp.db)")]
            KEYSTORE["Android Keystore\n(Pro License & Portable Key)"]
            BT_BRIDGE["Bluetooth Classic / BLE Bridge\n(58mm / 80mm ESC/POS)"]
            SAF_BRIDGE["Android SAF / Share Sheet\n(.khpp.bak & PDF/CSV)"]
        end
    end

    THERMAL["Bluetooth Thermal Receipt Printer"]
    EXT_FILE["External Storage / Replacement Phone"]

    UI_POS & UI_HPP & UI_PUR & UI_FIN & UI_SET -->|"invoke() JSON-RPC"| IPC_GUARD
    IPC_GUARD -->|"Read Queries"| SQLITE
    IPC_GUARD -->|"Write Mutations"| IPC_MUTEX
    IPC_MUTEX --> ENG_HPP & ENG_ACC & ENG_SEC & ENG_BAK

    ENG_HPP & ENG_ACC -->|"BEGIN IMMEDIATE ... COMMIT"| SQLITE
    ENG_SEC <-->|"Seal / Read Secrets"| KEYSTORE
    ENG_BAK <-->|"Hot Snapshot & Swap"| SQLITE
    ENG_BAK <-->|"Read / Write .khpp.bak"| SAF_BRIDGE

    UI_POS -->|"printer_print_receipt"| BT_BRIDGE
    BT_BRIDGE -->|"RFCOMM / BLE ESC/POS Bytes"| THERMAL
    SAF_BRIDGE <-->|"Encrypted Migration File"| EXT_FILE
```

### 1.2 Deterministic Topology Execution Rules
1. **Zero Direct Database Access from WebView:** The React frontend never executes SQL directly. Every read or write dispatches a typed `invoke()` IPC call through `IPC_GUARD`.
2. **Boundary Authorization:** `IPC_GUARD` checks the active `SessionContext` (`role` and `tier`) before routing. Any `CASHIER` session attempting to invoke `hpp_*`, `purchase_*`, `expense_*`, `report_*`, or `backup_*` commands is rejected immediately with `FORBIDDEN_ROLE`.
3. **Serialized Atomic Commits:** All state-mutating operations acquire `IPC_MUTEX` and execute inside a single SQLite `BEGIN IMMEDIATE` transaction so inventory deductions, HPP updates, and double-entry journal postings succeed or roll back together.

---

## 2. Onboarding, Authentication & Pro License Activation Flow

### 2.1 First-Launch Setup, Restore Bypass & PIN Login (`FR-ONB-01..03`, `FR-LIC-01..03`)

```mermaid
flowchart TD
    START(["App Cold Start"]) --> INIT_DB["Initialize SQLite WAL & Run Migrations (PRAGMA user_version)"]
    INIT_DB --> CHECK_ONB{"store_settings.onboarding_completed == 1?"}

    CHECK_ONB -->|"No (Fresh Install)"| ONB_STEP1["Onboarding Step 1: Welcome & Setup Choice"]
    ONB_STEP1 --> CHOICE_RESTORE{"User Action?"}

    CHOICE_RESTORE -->|"Restore from Backup File"| PICK_BAK["Select .khpp.bak via Android SAF"]
    PICK_BAK --> RESTORE_FLOW["Execute Verified Restore Lifecycle (Section 5)"]
    RESTORE_FLOW --> LOGIN_SCREEN

    CHOICE_RESTORE -->|"New Business Setup"| ONB_STEP2["Step 2: Store Identity (Name, Address, Paper 58/80mm)"]
    ONB_STEP2 --> ONB_STEP3["Step 3: Opening Balances (Cash Drawer 1101 & Bank 1102)"]
    ONB_STEP3 --> ONB_STEP4["Step 4: Create Owner Profile & 6-Digit PIN"]
    ONB_STEP4 --> COMMIT_ONB["IPC: onboarding_complete_setup"]
    COMMIT_ONB --> POST_OPEN["Insert users (OWNER), store_settings, & Balanced Opening Journal (1101/1102 vs 3101)"]
    POST_OPEN --> OWNER_HOME(["Enter Owner Workspace (FREE Tier Active)"])

    CHECK_ONB -->|"Yes (Configured Store)"| CHECK_TIER{"Check Android Keystore for Valid Ed25519 Pro Token"}
    CHECK_TIER -->|"FREE Tier (Single Owner)"| LOGIN_OWNER["PIN / Biometric Lock Screen (Owner Only)"]
    CHECK_TIER -->|"PRO Tier (Multi-Role)"| LOGIN_SCREEN["User Selector (Owner / Active Cashiers) + PIN Pad"]

    LOGIN_OWNER --> VERIFY_PIN
    LOGIN_SCREEN --> VERIFY_PIN["IPC: auth_login_pin (Argon2id Hash Verification)"]
    VERIFY_PIN --> PIN_VALID{"Hash Matches?"}

    PIN_VALID -->|"No"| FAIL_COUNT{"Failed Attempts >= 5?"}
    FAIL_COUNT -->|"Yes"| LOCKOUT["Enforce 30s Exponential Keypad Cooldown (UNAUTHORIZED_PIN)"]
    FAIL_COUNT -->|"No"| LOGIN_SCREEN

    PIN_VALID -->|"Yes"| ROLE_ROUTE{"Authenticated User Role?"}
    ROLE_ROUTE -->|"OWNER"| OWNER_HOME
    ROLE_ROUTE -->|"CASHIER (Pro)"| CASHIER_HOME(["Enter Restricted Cashier Workspace (POS & Shift Only)"])
```

### 2.2 Offline Pro License Activation Sequence (`FR-LIC-02`)

```mermaid
sequenceDiagram
    actor Owner
    participant UI as React Settings UI
    participant Rust as Rust Core (ed25519-dalek)
    participant Keystore as Android Keystore
    participant DB as SQLite (users)

    Owner->>UI: Paste Signed License Key (KHPP-PRO-...)
    UI->>Rust: invoke("license_activate_key", { licenseKey })
    Rust->>Rust: Decode Base64URL Payload & 64-Byte Signature
    Rust->>Rust: Verify Ed25519 Signature with Embedded Vendor Public Key

    alt Invalid Format or Tampered Signature
        Rust-->>UI: Err(INVALID_LICENSE_SIGNATURE)
        UI-->>Owner: Display Error Banner (Invalid License Key)
    else Valid Signature & tier == "PRO"
        Rust->>Keystore: Store Verified License Token in Hardware-Backed Keystore
        Keystore-->>Rust: Seal Confirmed
        Rust-->>UI: Ok(LicenseStatus { tier: "PRO", maxStaffAccounts: 10 })
        UI-->>Owner: Unlock Staff PIN Management & Multi-Role Login
        Owner->>UI: Create Cashier Account (Name + 6-Digit PIN)
        UI->>Rust: invoke("staff_create_cashier", { fullName, pin })
        Rust->>DB: INSERT INTO users (role = 'CASHIER', pin_hash = Argon2id)
        DB-->>Rust: Row Committed
        Rust-->>UI: Ok(CashierProfile)
    end
```

---

## 3. Material Purchase Intake & Dynamic HPP Recalculation Flow

### 3.1 Purchase Receipt & True Unit HPP Cascade (`FR-PUR-01..02`, `FR-HPP-01..04`)

```mermaid
flowchart TD
    START_PUR(["Owner Opens Belanja Bahan (Purchase Intake)"]) --> FORM_PUR["Input Supplier Name, Payment Source (1101 Cash / 1102 Bank), & Purchased Items"]
    FORM_PUR --> SUBMIT_PUR["IPC: purchase_record_receipt"]
    SUBMIT_PUR --> BEGIN_TX["SQLite: BEGIN IMMEDIATE TRANSACTION"]

    BEGIN_TX --> LOOP_ITEMS["For Each Purchased Material Line Item"]
    LOOP_ITEMS --> CONVERT_QTY["Convert Purchased Qty to Base Unit\n(converted_base_qty = purchased_qty * conversion_factor)"]
    CONVERT_QTY --> CALC_WMA["Compute New Weighted-Average Unit Cost:\n((prev_stock * prev_unit_cost) + line_total_cost) / (prev_stock + converted_base_qty)"]
    CALC_WMA --> UPD_MAT["UPDATE raw_materials:\nstock_base_qty += converted_base_qty,\ncurrent_unit_cost = new_unit_cost"]
    UPD_MAT --> INS_INV["INSERT INTO inventory_movements (movement_type = 'PURCHASE_IN')"]

    INS_INV --> MORE_ITEMS{"More Line Items?"}
    MORE_ITEMS -->|"Yes"| LOOP_ITEMS
    MORE_ITEMS -->|"No"| FIND_PRODS["Query All Products Linked via product_recipes to Updated Materials"]

    FIND_PRODS --> RECALC_HPP["For Each Linked Product:\n1. Sum(usage_base_qty * current_unit_cost) -> cached_material_hpp\n2. Add unit_production_cost -> cached_total_hpp"]
    RECALC_HPP --> CHECK_MARGIN{"Margin % < low_margin_threshold_pct?"}
    CHECK_MARGIN -->|"Yes"| FLAG_LOW["Mark Product Status: LOW MARGIN Alert"]
    CHECK_MARGIN -->|"No"| FLAG_OK["Mark Product Status: HEALTHY MARGIN"]

    FLAG_LOW & FLAG_OK --> POST_JOURNAL["Create Double-Entry Journal (source_type = 'PURCHASE'):\nDEBIT 1201 Raw Material Inventory (total_amount)\nCREDIT 1101 Cash or 1102 Bank (total_amount)"]
    POST_JOURNAL --> COMMIT_TX["SQLite: COMMIT TRANSACTION"]
    COMMIT_TX --> DONE_PUR(["Return Updated Product HPP & Margin Summary to UI"])
```

### 3.2 Deterministic HPP & Accounting Rules on Purchase
1. **Atomic Inventory & Cost Cascade:** A single purchase receipt updates raw material stock, recalculates weighted-average ingredient cost, updates `cached_total_hpp` across all affected menu products (e.g., *Roti Bakar Cokelat* and *Roti Bakar Keju* simultaneously if butter price changes), and posts the accounting journal inside one database transaction.
2. **Zero Historical Retroactive Mutation:** Updating `cached_total_hpp` only affects **future** POS sales; past sales preserve their historical margin via `sale_items.unit_total_hpp_snapshot`.

---

## 4. POS Checkout, Double-Entry Ledger & Bluetooth Thermal Print Sequence

### 4.1 End-to-End POS Transaction & ESC/POS Printing (`FR-POS-01..03`, `FR-PRT-01..02`)

```mermaid
sequenceDiagram
    actor User as Owner / Cashier
    participant UI as React POS Screen
    participant Rust as Rust Core (pos_commit_sale)
    participant DB as SQLite WAL
    participant BT as Bluetooth ESC/POS Bridge
    participant Printer as Thermal Printer (58/80mm)

    User->>UI: Tap Products, Adjust Quantities, Tap "Bayar"
    UI->>UI: Generate UUIDv4 clientRequestId & Open Payment Sheet
    User->>UI: Select Method (CASH/QRIS/TRANSFER), Enter Tendered Amount, Tap "Konfirmasi"
    UI->>Rust: invoke("pos_commit_sale", { clientRequestId, items, paymentMethod, amountTendered, autoPrint })

    Rust->>DB: BEGIN IMMEDIATE TRANSACTION
    Rust->>DB: Check Idempotency (SELECT id FROM sales WHERE client_request_id = ?)

    alt Duplicate Tap Detected
        DB-->>Rust: Existing Sale Record
        Rust-->>UI: Ok(ExistingSaleReceiptPayload)
    else New Transaction
        Rust->>DB: Fetch Current Products (selling_price, cached_material_hpp, unit_production_cost, cached_total_hpp)
        Rust->>Rust: Validate amountTendered >= grandTotalAmount
        Rust->>DB: INSERT INTO sales & sale_items (Freezing unit_total_hpp_snapshot)

        loop For Each Sold Product Recipe Ingredient
            Rust->>DB: Deduct raw_materials.stock_base_qty
            Rust->>DB: INSERT INTO inventory_movements (movement_type = 'SALE_DEDUCT')
        end

        Rust->>DB: Create Journal Header (source_type = 'SALE')
        Rust->>DB: Leg 1 (Revenue): DEBIT 1101/1102 | CREDIT 4101 Sales Revenue (grandTotal)
        Rust->>DB: Leg 2 (COGS): DEBIT 5101 COGS (HPP) | CREDIT 1201 Inventory (totalHpp)
        Rust->>DB: Assert SUM(debit_amount) == SUM(credit_amount)
        Rust->>DB: COMMIT TRANSACTION
        Rust-->>UI: Ok(SaleReceiptPayload)
    end

    alt autoPrint == true
        UI->>Rust: invoke("printer_print_receipt", { saleId })
        Rust->>Rust: Format Monochrome ESC/POS Byte Buffer (58mm=32ch / 80mm=48ch)
        Rust->>BT: Write Bytes to Saved Printer MAC
        alt Printer Connected & Ready
            BT->>Printer: Transmit ESC/POS Commands + Feed/Cut
            Printer-->>BT: ACK
            BT-->>Rust: Ok(printed: true)
            Rust-->>UI: Ok(printed: true)
            UI-->>User: Show Receipt Success Sheet
        else Printer Off or Out of Range
            BT-->>Rust: Err(PRINTER_DISCONNECTED)
            Rust-->>UI: Err(PRINTER_DISCONNECTED)
            UI-->>User: Sale Saved! Show Non-Blocking "Retry Print" or "Share Digital Receipt"
        end
    end
```

### 4.2 Sale Commitment & Printer Resilience Rules
1. **Sale Commit Decoupled from Printer Availability:** A Bluetooth printer disconnect (`PRINTER_DISCONNECTED`) **never** rolls back a committed POS sale. The transaction and ledger entries are already safely committed in SQLite, and the UI offers an immediate 1-tap **"Cetak Ulang"** (Retry Print) or **"Bagikan Struk"** (Share PNG/PDF) fallback.
2. **Strict Ledger Balance Assertion:** Before `COMMIT`, Rust Core verifies that the sum of Revenue and COGS debits equals the sum of Revenue and Inventory credits (`UNBALANCED_JOURNAL` guard).

---

## 5. Encrypted Backup Export & Verified Device Migration Lifecycle

### 5.1 Zero-Data-Loss Export & Cross-Device Restore (`FR-BAK-01..03`)

```mermaid
flowchart TD
    subgraph ExportLifecycle["A. Database Export Lifecycle (Source Device)"]
        EXP_START(["Owner Taps 'Export Backup Database'"]) --> EXP_OPT{"Choose Encryption Mode"}
        EXP_OPT -->|"Standard 1-Tap Portable Backup"| KEY_PORT["Derive 256-Bit Key from Built-In Portable Recovery Seed"]
        EXP_OPT -->|"Custom Password Backup"| KEY_PASS["Derive 256-Bit Key via Argon2id(CustomPassword, RandomSalt)"]

        KEY_PORT & KEY_PASS --> EXP_MUTEX["Acquire Rust Write Mutex"]
        EXP_MUTEX --> EXP_VACUUM["SQLite: VACUUM INTO '/cache/kasirhpp_clean.db'"]
        EXP_VACUUM --> EXP_HASH["Compute SHA-256 Digest & Table Row Counts -> manifest.json"]
        EXP_HASH --> EXP_ZIP["Compress kasirhpp_clean.db + manifest.json into ZIP Stream"]
        EXP_ZIP --> EXP_ENC["Encrypt ZIP Stream with AES-256-GCM (Random 96-Bit Nonce)"]
        EXP_ENC --> EXP_SAF["Write KasirHPP_Backup_YYYYMMDD_HHMM.khpp.bak via Android SAF"]
        EXP_SAF --> EXP_LOG["Update store_settings.last_backup_at & Insert backup_history"]
        EXP_LOG --> EXP_DONE(["Display Backup Success & SHA-256 Verification Badge"])
    end

    subgraph RestoreLifecycle["B. Database Import & Device Migration (New / Replacement Device)"]
        IMP_START(["Owner Selects .khpp.bak File on New Phone"]) --> IMP_DEC["Decrypt AES-256-GCM Stream (Prompt Password if Flagged)"]
        IMP_DEC --> DEC_OK{"Decryption & Auth Tag Valid?"}
        DEC_OK -->|"No"| IMP_ERR_PWD(["Abort: BACKUP_CORRUPT_OR_WRONG_PASSWORD (Live DB Untouched)"])

        DEC_OK -->|"Yes"| IMP_VERIFY["Extract manifest.json & Verify SHA-256 Checksum of SQLite Payload"]
        IMP_VERIFY --> HASH_OK{"SHA-256 Matches & schema_version <= Current?"}
        HASH_OK -->|"No"| IMP_ERR_HASH(["Abort: Integrity Check Failed (Live DB Untouched)"])

        HASH_OK -->|"Yes"| IMP_ROLLBACK["Backup Current Live DB to kasirhpp_pre_restore.db"]
        IMP_ROLLBACK --> IMP_SWAP["Close SQLite Pool -> Delete -wal/-shm -> Replace kasirhpp.db"]
        IMP_SWAP --> IMP_CHECK["Reopen Pool -> Run PRAGMA integrity_check & Forward Migrations"]
        IMP_CHECK --> IMP_LOG["Insert 'IMPORT' Audit Record into backup_history"]
        IMP_LOG --> IMP_DONE(["Reload App State: 100% Data Restored with Zero Re-Setup"])
    end
```

### 5.2 Deterministic Migration & Safety Guarantees
1. **Pre-Swap Validation:** Decryption, ZIP extraction, `schema_version` compatibility checks, and `SHA-256` digest verification happen completely in memory/staging **before** closing or modifying the active `kasirhpp.db` file.
2. **Automatic Rollback Safety Net:** Even after validation passes, the existing live database is preserved as `kasirhpp_pre_restore.db` prior to file replacement so recovery is always possible if the OS interrupts the swap.
3. **Complete Business Portability:** Restoring a `.khpp.bak` archive immediately reinstates `store_settings` (store name, receipt footer, 58/80mm paper width), `users` (Owner & Cashier PIN hashes), `raw_materials`, `products` + `product_recipes`, `purchase_receipts`, `operational_expenses`, `sales` + `sale_items`, and the entire double-entry `journal_headers` / `journal_lines` ledger.
