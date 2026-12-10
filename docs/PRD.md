# Product Requirements Document (PRD)

| Field | Specification |
| :--- | :--- |
| **Project Name** | **KasirHPP** *(Working Title — Configurable via App Branding)* |
| **Document Version** | `1.0.0` |
| **Status** | Approved for Architecture & Design (`DESIGN.md`) |
| **Target Platforms** | Cross-Platform Mobile (Android & iOS) — **Android v1.0 Primary Launch** (Portrait Orientation) |
| **Architecture Type** | 100% Offline-First Mobile POS & Accounting Engine (Tauri v2 + React/TS/TailwindCSS + Rust Core + SQLite WAL) |
| **Monetization Model** | Freemium — Free Tier (Single Owner-Operator, Full 6 Core Modules) & Pro Tier (Multi-Role Staff + Signed Offline License) |

---

## 1. Executive Summary & Architectural Premise

### 1.1 Executive Summary
**KasirHPP** is an offline-first mobile Point of Sale (POS), true Cost of Goods Sold (COGS / *Harga Pokok Penjualan* — HPP) calculator, and double-entry financial accounting application engineered specifically for micro, small, and medium enterprises (MSMEs / UMKM) operating on portrait smartphones. Unlike conventional mobile cashiers that only record gross revenue, KasirHPP links raw material purchase receipts (*nota belanja bahan*) and per-unit production labor/packaging costs directly to product recipes (Bill of Materials), dynamically computing the **true unit HPP** (e.g., 1 portion of *Roti Bakar* combining bread, spread, toppings, gas/electricity allocation, and per-unit preparation cost) alongside daily operational overhead to generate real-time **Profit & Loss (Laba Rugi)**, **Cash Flow (Arus Kas)**, and **Balance Sheet (Neraca)** statements without requiring an internet connection or cloud subscription.

### 1.2 Architectural Premise
1. **Zero-Cloud Dependency (100% Offline-First):** All transactional, inventory, recipe, and ledger operations execute locally on-device inside an embedded **SQLite (WAL Mode)** database governed by a **Rust Core** engine within **Tauri v2 Mobile**.
2. **Portrait-First Ergonomic Simplicity:** Every screen is optimized for one-handed operation on compact smartphone screens (360dp–430dp width) using a clean, minimalist, zero-emoji interface with deterministic skeleton loading states and progressive disclosure.
3. **Zero-Data-Loss Device Portability:** Business owners can export their entire SQLite state, configuration, and audit trail into an AES-256-GCM encrypted, SHA-256 verified backup archive (`.khpp.bak` / `.zip`) and restore it on a replacement phone in under 60 seconds without repeating initial business setup.
4. **Independent Freemium Licensing:** Distributed initially via direct Android `.apk` installation without Google Play Billing fees. All 6 core operational modules are unlocked in the Free Tier for solo owner-operators, while multi-staff role separation (`Owner` + `Cashier` PIN accounts) is unlocked via an asymmetric **Ed25519 Signed Offline License Key** persisted in the **Android Keystore**.

### 1.3 Problem Statement
MSME food, beverage, and retail owners frequently misprice products because they track sales in a basic cashier app while recording ingredient purchases and daily expenses (ice, gas, electricity, rent, packaging) on paper or mental estimates. Existing full-featured ERP/POS suites suffer from three critical barriers for mobile-first merchants:
- **Cluttered Desktop-Shrunk UIs:** Complex multi-column tables that are unusable on small portrait phone screens.
- **Static HPP Assumptions:** Inability to automatically recalculate true product COGS when ingredient purchase prices fluctuate or when per-unit production labor/utility costs are factored in.
- **Cloud Lock-In & Migration Friction:** Mandatory monthly cloud fees, broken offline modes during unstable mobile signals, or painful re-setup when switching smartphones.

### 1.4 Quantifiable Success Metrics (KPIs)

| Metric ID | KPI Name | Target Metric (v1.0) | Measurement Method |
| :--- | :--- | :--- | :--- |
| **KPI-01** | Guided Onboarding Completion Time | **< 4 minutes** from first app launch to first test receipt | Built-in local telemetry timer (`onboarding_completed_at - first_launch_at`) |
| **KPI-02** | POS Checkout-to-Print Latency | **< 1.5 seconds** from payment confirmation to ESC/POS print dispatch | Rust IPC command execution & Bluetooth socket write benchmark |
| **KPI-03** | HPP Recalculation Accuracy | **100% deterministic precision** (0 rounding drift using integer minor units / `i64` Rupiah) | Automated unit & integration test suite on weighted-average/latest ingredient cost + unit production cost |
| **KPI-04** | Full Database Backup & Restore Integrity | **100% record parity** (`0` lost rows) across device migration | SHA-256 checksum validation & post-restore row count verification |
| **KPI-05** | Offline Operational Uptime | **100% core functionality** with Airplane Mode enabled indefinitely | Zero external network calls required for all `P0` user journeys |
| **KPI-06** | Cold App Launch Time | **< 1.2 seconds** on mid-range Android devices (4GB RAM, Android 10+) | Tauri v2 WebView + SQLite WAL initialization profiling |

---

## 2. Target User Personas & Use Cases

### 2.1 Persona 1: Solo Owner-Operator (Free Tier — Primary)
- **Profile:** Budi (31), owner and sole operator of a street-food / coffee stall (*Kedai Roti Bakar & Kopi*) using an Android smartphone and a 58mm Bluetooth thermal printer.
- **Goals:**
  - Set up store profile, initial cash/bank capital, and product recipes once without accounting jargon.
  - Ring up customer orders quickly during rush hours and print thermal receipts.
  - Snap/input supplier purchase receipts (*nota belanja bahan*) when buying bread, butter, chocolate, and packaging, and immediately see how price hikes affect the real HPP and profit margin of 1 *Roti Bakar*.
  - Log daily operational expenses (LPG gas refill, booth electricity, ice cubes) and view daily net profit, cash balance, and business net worth.
  - Back up all data to local storage / WhatsApp Saved Messages so if his phone breaks or gets stolen, he can restore everything on a new phone immediately.

### 2.2 Persona 2: Growing Business Owner / Admin (Pro Tier)
- **Profile:** Sari (36), owner of a small bakery & beverage shop with 2 shift cashiers.
- **Goals:**
  - Upgrade to **KasirHPP Pro** using an offline license key purchased directly from the vendor.
  - Create restricted `Cashier` PIN profiles so staff can process sales, open/close cashier shifts, and print receipts without seeing sensitive supplier prices, product HPP margins, or the Balance Sheet.
  - Review consolidated Profit & Loss, Cash Flow, and Balance Sheet reports at the end of each week.

### 2.3 Persona 3: Frontline Cashier Staff (Pro Tier — Restricted Role)
- **Profile:** Rina (22), shift cashier operating the store's Android POS device.
- **Goals:**
  - Log in swiftly via a 4-to-6 digit numeric PIN.
  - Select menu items, apply item quantities, accept Cash/QRIS/Transfer payments, and trigger Bluetooth thermal receipt printing with minimal taps.

---

## 3. Functional Requirements

### 3.1 Onboarding & Initial Business Setup (`ONB`)

| ID | Requirement Title | Priority | Concrete Acceptance Behavior |
| :--- | :--- | :--- | :--- |
| **FR-ONB-01** | Guided 4-Step Setup Wizard | `P0` | On first launch with an empty database, the app presents a mobile portrait wizard: (1) Business Identity (Store Name, Address, Phone, Receipt Footer), (2) Payment & Cash Accounts (Cash Drawer, Bank/QRIS initial balances), (3) Security Setup (6-digit Owner PIN + optional Android Biometric unlock), and (4) Optional Sample Data or Restore Existing Backup shortcut. |
| **FR-ONB-02** | Opening Balance Journal Initialization | `P0` | Entering initial Cash on Hand, Bank/E-Wallet balance, and initial Inventory value during onboarding automatically posts balanced double-entry opening journal entries (`Debit: Cash/Bank/Inventory`, `Credit: Owner's Capital / Modal Awal`) so the Balance Sheet starts balanced (`Assets = Liabilities + Equity`). |
| **FR-ONB-03** | Zero-Setup Restore Bypass | `P0` | Step 1 of onboarding provides a prominent **"Restore from Backup File"** action allowing returning users on a new device to import a `.khpp.bak` archive and skip manual configuration completely. |

### 3.2 Real HPP & Recipe Costing Engine (`HPP`)

| ID | Requirement Title | Priority | Concrete Acceptance Behavior |
| :--- | :--- | :--- | :--- |
| **FR-HPP-01** | Raw Material & Unit Conversion Master | `P0` | Users can register raw materials (`bahan baku`) with purchase unit vs. recipe usage unit conversion (e.g., 1 Pack Roti Tawar = 10 slices; 1 Kg Cokelat = 1,000 grams) and track current weighted-average or latest unit cost. |
| **FR-HPP-02** | Multi-Component Product Recipe (BOM) | `P0` | Each sellable product supports a Bill of Materials (BOM) listing required raw material quantities per 1 unit sold (e.g., 2 slices bread + 15g butter + 25g chocolate spread + 1 lunch box). |
| **FR-HPP-03** | Per-Unit Production / Preparation Cost (*Biaya Pembuatan*) | `P0` | Users can define explicit per-unit direct production costs per product (e.g., gas/cooking energy allocation, direct labor piece-rate, or assembly fee per 1 pcs *Roti Bakar*) alongside raw material BOM cost. |
| **FR-HPP-04** | Real-Time HPP & Margin Computation | `P0` | System computes `True Unit HPP = Sum(Ingredient Qty * Current Ingredient Unit Cost) + Unit Production Cost`, displays gross profit (`Selling Price - True Unit HPP`) and margin percentage (`%`), and flags low-margin products when ingredient prices rise. |

### 3.3 Material Purchase & Inventory Intake (`PUR`)

| ID | Requirement Title | Priority | Concrete Acceptance Behavior |
| :--- | :--- | :--- | :--- |
| **FR-PUR-01** | Purchase Receipt (*Nota Belanja Bahan*) Entry | `P0` | Users can record supplier purchase receipts containing supplier name, receipt date, payment source (Cash Drawer or Bank/Transfer), and multiple line items (material, purchased quantity, total line price). |
| **FR-PUR-02** | Automatic Unit Cost & Stock Update | `P0` | Saving a purchase receipt atomically increments raw material stock quantities, recalculates weighted-average unit cost, updates the `True Unit HPP` of all linked products, and posts accounting entries (`Debit: Raw Material Inventory`, `Credit: Cash/Bank`). |
| **FR-PUR-03** | Purchase History & Price Trend Inspection | `P1` | Users can inspect past purchase receipts and view historical unit cost changes per raw material to detect supplier price inflation. |

### 3.4 Operational & Overhead Expense Tracking (`OPX`)

| ID | Requirement Title | Priority | Concrete Acceptance Behavior |
| :--- | :--- | :--- | :--- |
| **FR-OPX-01** | Daily Operational Expense Entry | `P0` | Users can log daily/periodic operational expenses categorized into standard MSME accounts (Electricity & Water, LPG/Fuel, Rent, Staff Wages, Marketing, Packaging/Supplies, Miscellaneous) with payment source (Cash or Bank). |
| **FR-OPX-02** | Automated Expense Ledger Posting | `P0` | Every saved expense posts a double-entry journal (`Debit: Operational Expense Account`, `Credit: Cash/Bank`) and immediately reflects in the Profit & Loss and Cash Flow statements. |
| **FR-OPX-03** | Recurring Expense Quick-Templates | `P1` | Users can save frequent daily expenses (e.g., "Es Batu Harian", "Gas LPG 3kg") as 1-tap templates for fast entry on mobile. |

### 3.5 Mobile POS Cashier & Receipt Printing (`POS` & `PRT`)

| ID | Requirement Title | Priority | Concrete Acceptance Behavior |
| :--- | :--- | :--- | :--- |
| **FR-POS-01** | Portrait Touch Catalog & Cart | `P0` | Displays product cards with category filter tabs, instant search, live selling price, and a collapsible bottom cart sheet showing item count, subtotal, optional discount, tax/service charge (optional), and grand total. |
| **FR-POS-02** | Multi-Method Payment & Change Calculation | `P0` | Supports Cash (with quick denomination buttons and automatic change calculation), QRIS, and Bank Transfer; records payment method into the corresponding asset account. |
| **FR-POS-03** | Atomic Sale, COGS Recognition & Stock Deduction | `P0` | Confirming a sale atomically: (1) records the sales transaction with a snapshot of each item's `True Unit HPP` at the moment of sale, (2) deducts raw material stock according to product recipes, and (3) posts revenue and COGS double-entry journals (`Debit: Cash/Bank`, `Credit: Sales Revenue`; `Debit: COGS / HPP`, `Credit: Raw Material Inventory`). |
| **FR-POS-04** | Transaction Void / Refund with Audit Trail | `P1` | Authorized users (Owner or Cashier with Owner PIN override) can void a transaction, automatically reversing stock deductions and posting offsetting accounting entries with a mandatory reason note. |
| **FR-PRT-01** | Bluetooth Thermal ESC/POS Printing (58mm / 80mm) | `P0` | Scans, pairs, and persists a default Bluetooth Classic / BLE thermal printer; formats crisp 58mm (32-char) and 80mm (48-char) ESC/POS receipts including store header, itemized list, total, payment method, change, and footer note, plus a 1-tap "Reprint Receipt" action. |
| **FR-PRT-02** | Digital Receipt Image / PDF Share Fallback | `P1` | Allows sharing a clean monochrome receipt image/PDF via Android system share sheet (e.g., WhatsApp) when a physical thermal printer is unavailable or out of paper. |

### 3.6 Financial Reporting Suite (`FIN`)

| ID | Requirement Title | Priority | Concrete Acceptance Behavior |
| :--- | :--- | :--- | :--- |
| **FR-FIN-01** | Profit & Loss Statement (*Laporan Laba Rugi*) | `P0` | Filterable by Today, This Week, This Month, or Custom Date Range; displays Gross Sales, Discounts, Net Revenue, Total COGS (*HPP Terjual*), Gross Profit, itemized Operational Overhead Expenses, and Net Profit (*Laba Bersih*) with margin percentages. |
| **FR-FIN-02** | Cash Flow Statement (*Laporan Arus Kas*) | `P0` | Tracks actual cash and bank inflows and outflows categorized into Operating Activities (Cash Sales, Material Purchases, Operational Expenses) and Financing/Capital Activities (Owner Capital Injection, Owner Drawings/*Prive*), reconciling Opening Cash Balance to Closing Cash Balance. |
| **FR-FIN-03** | Balance Sheet (*Laporan Neraca*) | `P0` | Real-time point-in-time financial position displaying **Assets** (Cash Drawer, Bank/QRIS Balance, Raw Material Inventory Value) versus **Liabilities & Equity** (Owner's Initial Capital, Retained Earnings, Current Period Net Profit, less Owner Drawings), enforcing `Assets == Liabilities + Equity`. |
| **FR-FIN-04** | Report Export (PDF / CSV) | `P1` | Exports Profit & Loss, Cash Flow, and Balance Sheet summaries into clean printable PDF or CSV spreadsheets for external bookkeeping or tax filing. |

### 3.7 Encrypted Backup & Seamless Device Migration (`BAK`)

| ID | Requirement Title | Priority | Concrete Acceptance Behavior |
| :--- | :--- | :--- | :--- |
| **FR-BAK-01** | Full Database Snapshot Export | `P0` | Executes an atomic SQLite online backup (`VACUUM INTO`), bundles the database and app metadata into a compressed archive encrypted with **AES-256-GCM** (using a user-defined backup passphrase or default recovery key) alongside a **SHA-256 integrity manifest**, outputting a `.khpp.bak` file via Android Storage Access Framework (SAF) or Share Sheet. |
| **FR-BAK-02** | Verified Full Database Restore | `P0` | Validates file structure, decrypts the archive, verifies the SHA-256 checksum prior to touching live data, stages the restored SQLite file, swaps the active connection atomically, and reloads all stores—restoring 100% of products, recipes, HPP history, transactions, journals, and printer/store settings with zero re-setup. |
| **FR-BAK-03** | Backup Reminder & Auto-Local Snapshot | `P1` | Displays a non-intrusive reminder badge if no manual export has occurred in 7 days and maintains a rolling local pre-restore safety snapshot before overwriting data during an import. |

### 3.8 Freemium Tier & Offline Pro Licensing (`LIC`)

| ID | Requirement Title | Priority | Concrete Acceptance Behavior |
| :--- | :--- | :--- | :--- |
| **FR-LIC-01** | Free Tier Full Single-Owner Access | `P0` | Installs with `FREE` tier active by default, granting unlimited transactions, products, HPP recipes, purchase receipts, overhead entries, financial reports, Bluetooth printing, and encrypted database backup/restore for a single `Owner` user. |
| **FR-LIC-02** | Offline Ed25519 License Key Activation | `P0` | Users can enter or paste a signed license key (`KHPP-PRO-...`) in Settings -> Upgrade to Pro. Rust Core verifies the **Ed25519** digital signature offline against an embedded public key and stores the verified license payload in **Android Keystore**. |
| **FR-LIC-03** | Pro Multi-Role Staff Management (`Owner` + `Cashier`) | `P0` | When `PRO` tier is active, the Owner can create, edit, and deactivate multiple `Cashier` accounts with individual PINs. Active `Cashier` sessions are restricted strictly to POS Checkout, Receipt Reprint, and Shift Summary—hiding HPP breakdowns, purchase cost prices, operational overhead, financial reports, and database export/import. |

---

## 4. Non-Functional Requirements

### 4.1 UI/UX Design Standards
- **Portrait Mobile Ergonomics:** Designed exclusively for vertical mobile screens (`360px` to `430px` logical width) with bottom-anchored primary navigation (maximum 4–5 tabs), thumb-zone primary action buttons (`min-height: 48px`), and swipeable bottom sheets instead of cramped modal dialogs.
- **Clean, Minimalist, Zero-Emoji Interface:** Strictly **no emojis** anywhere in the UI, labels, status badges, receipts, or documentation. All iconography uses crisp monochrome/duotone vector icons (Lucide Icons) paired with semantic status pills (`PROFIT`, `LOW MARGIN`, `BALANCED`, `SYNCED`).
- **Theme Support & Skeleton States:** Full **Light Mode** (high-contrast daylight readability for outdoor stalls) and **Dark Mode** (low-glare night stall operation) support, with structured **Skeleton Loading States** during database queries or report aggregation.

### 4.2 Security & Cryptography
- **Credential & License Storage:** Owner/Cashier PINs are hashed with **Argon2id** (or PBKDF2-HMAC-SHA256) with per-user random salts in SQLite; Pro license tokens and backup encryption keys are sealed inside **Android Keystore** via Rust JNI/plugin bindings.
- **Database Integrity:** SQLite runs in **Write-Ahead Logging (`WAL`)** mode with `PRAGMA foreign_keys = ON` and `PRAGMA synchronous = FULL` during financial journal commits to prevent database corruption on sudden battery loss.

### 4.3 Performance Targets
- **Cold Start:** `< 1,200 ms` on mid-range Android devices.
- **POS Cart & Search Responsiveness:** `< 50 ms` local query latency for catalogs up to `5,000` products and `100,000` historical transactions.
- **Financial Report Aggregation:** `< 250 ms` to compute Profit & Loss, Cash Flow, and Balance Sheet across 12 months of ledger entries via indexed SQLite views/queries in Rust.

### 4.4 Commercial & Distribution Readiness
- **Direct APK Distribution Ready:** Signed Android Release APK/AAB build pipeline with ProGuard/R8 shrinking, zero mandatory Google Play Services runtime dependencies, and deterministic semantic versioning (`v1.0.0`).

---

## 5. Out of Scope (v1.0) & Technical Risks / Mitigations

### 5.1 Out of Scope for v1.0
- Multi-branch real-time cloud synchronization across separate physical store locations (planned for v2.0).
- Accounts Payable (*Hutang Supplier* installment tracking) and Accounts Receivable (*Kasbon Pelanggan*) credit ledgers (all v1.0 purchases and sales settle immediately via Cash or Bank/QRIS).
- Barcode hardware scanner HID / camera OCR receipt parsing (v1.0 uses manual fast-entry templates and touch search).
- iOS App Store distribution (architecture is cross-platform Tauri v2 ready, but v1.0 release packaging targets Android first).

### 5.2 Technical Risks & Mitigations

| Risk ID | Risk Description | Severity | Mitigation Strategy |
| :--- | :--- | :--- | :--- |
| **RSK-01** | Android Bluetooth Classic/BLE permission fragmentation across Android 10, 12, and 14+ causing thermal printer connection failures. | High | Implement a dedicated Rust/Android Bluetooth bridge requesting runtime `BLUETOOTH_SCAN` and `BLUETOOTH_CONNECT` permissions explicitly with auto-reconnect and ESC/POS test-print verification during setup. |
| **RSK-02** | Floating-point rounding errors causing Balance Sheet imbalance (`Assets != Liabilities + Equity`). | High | Store all monetary values strictly as signed 64-bit integers (`i64`) in minor currency units (Rupiah) and enforce balanced double-entry journal validation inside a single SQLite `BEGIN IMMEDIATE` transaction before commit. |
| **RSK-03** | User forgets backup encryption passphrase when restoring data on a new device. | Medium | Allow users to choose between **Standard Portable Backup** (encrypted with an app-derived recovery key for seamless 1-tap restore across devices) and **Password-Protected Backup** (custom user passphrase with explicit recovery warning). |
| **RSK-04** | APK reverse-engineering attempts to bypass Pro multi-role restrictions. | Medium | Perform Ed25519 signature verification and feature-gate checks inside compiled Rust Core functions rather than JavaScript frontend state, and strip debug symbols in release builds. |
