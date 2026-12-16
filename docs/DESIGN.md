# System Architecture & UI/UX Design Specification (`DESIGN.md`)

| Field | Specification |
| :--- | :--- |
| **Project Name** | **KasirHPP** |
| **Document Version** | `1.0.0` |
| **Status** | Approved for Database Schema (`DATABASE.md`) |
| **Target Runtime** | Tauri v2 Mobile (Android WebView + Rust Core) |
| **UI Orientation** | Portrait Mobile (`360dp` – `430dp` Logical Width, Responsive up to `480dp`) |
| **Visual Standard** | Minimalist, High-Contrast, Strictly Zero-Emoji, Light & Dark Mode |

---

## 1. High-Level System Architecture & Ecosystem Topology

**KasirHPP** follows a **Single-Device, Zero-Cloud, Local-First Layered Architecture** encapsulated inside a Tauri v2 Android application package (`.apk`). All UI rendering happens in an isolated Android System WebView running React + TypeScript, while all financial arithmetic, double-entry ledger mutations, SQLite persistence, cryptographic verification, and Bluetooth ESC/POS thermal printing execute inside a compiled **Rust Core** binary via typed Tauri IPC commands.

### 1.1 Architectural Layers & Topology

1. **Presentation Layer (React 19 + TypeScript + TailwindCSS):**
   - Renders portrait-optimized screens, touch-friendly POS grids, bottom sheets, and financial reports.
   - Holds zero raw SQL queries and zero cryptographic secrets; communicates strictly via strongly typed `invoke<T>()` IPC wrappers.
   - Uses `Zustand` for ephemeral UI state (active POS cart, active modal sheet, active date filter) and `TanStack Query` for deterministic cache invalidation upon Rust database mutations.
2. **IPC & Feature-Gate Bridge (Tauri v2 Core Commands):**
   - Exposes domain-grouped `#[tauri::command]` handlers (`auth_*`, `onboarding_*`, `hpp_*`, `purchase_*`, `expense_*`, `pos_*`, `printer_*`, `report_*`, `backup_*`, `license_*`).
   - Enforces **Role-Based Access Control (RBAC)** and **Tier Gating (`FREE` vs. `PRO`)** at the Rust boundary before executing sensitive queries (e.g., blocking `Cashier` PIN sessions from invoking `hpp_get_product_cost_breakdown` or `report_get_balance_sheet`).
3. **Domain & Accounting Engine (Rust Core):**
   - **Integer Financial Engine (`i64`):** All monetary values are stored and calculated in whole Rupiah (`i64`) to eliminate floating-point rounding drift.
   - **Double-Entry Ledger Engine:** Automatically translates every business event (Opening Balance, Material Purchase, Operational Expense, POS Sale, Sale Void, Owner Capital/Drawing) into balanced `journal_headers` + `journal_lines` entries (`SUM(debit) == SUM(credit)`).
   - **Dynamic HPP Calculator:** Recalculates ingredient weighted-average harga beli (price per purchase unit) on every purchase receipt and computes live product `True Unit HPP` (`Material BOM Cost + Unit Production Cost`).
4. **Persistence & Security Layer (SQLite WAL + Android Keystore):**
   - Embedded **SQLite 3** configured with `journal_mode = WAL`, `foreign_keys = ON`, and `synchronous = FULL`.
   - **Android Keystore** via Rust JNI bridge stores the device backup recovery key, active `Ed25519`-verified Pro license payload, and session signing secret.
5. **Hardware & OS Integration Layer (Native Android Bridges):**
   - **Bluetooth ESC/POS Bridge:** Connects via Android Bluetooth Classic (`RFCOMM` SPP) or BLE to 58mm/80mm thermal printers and dispatches raw ESC/POS byte buffers.
   - **Storage Access Framework (SAF) & Share Bridge:** Exports/imports `.khpp.bak` encrypted archives and shares monochrome PDF/PNG receipts via native Android intents.

---

## 2. Internal Subsystem Breakdown

| Subsystem | Layer | Technology / Crate / Package | Architectural Responsibility |
| :--- | :--- | :--- | :--- |
| **UI Shell & Routing** | Frontend | `React 19`, `TypeScript 5.x`, `React Router v7` | Portrait single-column shell, bottom navigation bar, route guards (`Owner` vs. `Cashier`). |
| **Styling & Components** | Frontend | `TailwindCSS v4`, `Lucide React`, `Vaul` (Bottom Drawer) | CSS variable theme tokens (Light/Dark), vector iconography (zero emojis), swipeable mobile drawers. |
| **Client State & Cache** | Frontend | `Zustand`, `TanStack Query v5` | POS cart state, numpad input state, automatic query invalidation after IPC writes. |
| **App Container & IPC** | Core Bridge | `Tauri v2` (`tauri`, `tauri-plugin-fs`, `tauri-plugin-dialog`, `tauri-plugin-share`) | WebView lifecycle, Android permission orchestration, type-safe JSON-RPC over IPC. |
| **Async Runtime & SQL** | Rust Core | `tokio`, `sqlx` (with `sqlite` feature) or `rusqlite` (`bundled`) | Connection pooling, atomic `BEGIN IMMEDIATE` transactions, `VACUUM INTO` hot backups. |
| **Cryptography & Licensing** | Rust Core | `ed25519-dalek`, `aes-gcm`, `argon2`, `sha2`, `rand`, `zeroize` | Offline Pro license verification, AES-256-GCM backup encryption, Argon2id PIN hashing. |
| **Archive & Compression** | Rust Core | `zip` (Deflate) + `serde_json` | Bundles `kasirhpp.db`, `manifest.json` (SHA-256 checksum & schema version), and metadata into `.khpp.bak`. |
| **Thermal Printing** | Rust + Kotlin | `tauri-plugin-bluetooth-printer` (Custom JNI/Kotlin Plugin) | Scans paired BT devices, manages `BLUETOOTH_CONNECT`/`SCAN` runtime permissions, writes ESC/POS bytes. |
| **PDF / Receipt Export** | Rust Core | `printpdf` or WebView offscreen canvas capture | Generates A4/thermal PDF financial statements (P&L, Cash Flow, Balance Sheet) and shareable receipts. |

---

## 3. Core Business Logic & IPC Contracts

### 3.1 Deterministic Financial & HPP Formulas

1. **Material Cost Basis — Harga Beli (M12, 2026-12-16):**
   A raw material's price is its **harga beli per purchase unit** (`purchase_price`, Rupiah per Galon/Kg/Pack) — what the user pays and knows. The user never enters a per-smallest-unit (per ml/gram) price. `current_unit_cost` remains only as a derived cache `round(purchase_price / conversion_factor)` for inventory-movement snapshots; HPP never reads it.

2. **Weighted-Average Harga Beli (`PUR`):**
   When purchasing $Q_{in}$ purchase units of a raw material at total line cost $C_{in}$, with previous stock $Q_{prev}$ purchase units (stock in base units / conversion factor) at harga beli $P_{prev}$:
   $$\text{NewPurchasePrice} = \left\lfloor \frac{(Q_{prev} \times P_{prev}) + C_{in}}{Q_{prev} + Q_{in}} \right\rceil$$
   *(Rounded to the nearest Rupiah. If $Q_{prev} \le 0$, $\text{NewPurchasePrice} = \lfloor C_{in} / Q_{in} \rceil$.)*

3. **True Product Unit HPP (`HPP`):**
   For product $P$ with Bill of Materials items $i \in \{1..n\}$ (usage $\text{Qty}_i$ in base units, harga beli $\text{PurchasePrice}_i$, conversion factor $\text{Factor}_i$) and direct unit production cost $C_{prod}$ (e.g., LPG/electricity/assembly labor per 1 pcs):
   $$\text{TrueUnitHPP}(P) = \left( \sum_{i=1}^{n} \left\lceil \frac{\text{Qty}_i \times \text{PurchasePrice}_i}{\text{Factor}_i} \right\rceil \right) + C_{prod}$$

4. **Double-Entry Auto-Posting Matrix:**

| Business Event | Debit Account (`+`) | Credit Account (`-`) | Amount Formula |
| :--- | :--- | :--- | :--- |
| **Onboarding Opening Cash/Bank** | `1101 Cash Drawer` / `1102 Bank & QRIS` | `3101 Owner's Capital` | Initial balance entered |
| **Onboarding Opening Stock** | `1201 Raw Material Inventory` | `3101 Owner's Capital` | Initial stock valuation |
| **Material Purchase Receipt** | `1201 Raw Material Inventory` | `1101 Cash` or `1102 Bank` | Receipt grand total |
| **Daily Operational Expense** | `5201..5207 Expense Account` | `1101 Cash` or `1102 Bank` | Expense amount |
| **POS Sale (Revenue Leg)** | `1101 Cash` or `1102 Bank & QRIS` | `4101 Product Sales Revenue` | Net paid amount |
| **POS Sale (COGS / HPP Leg)** | `5101 Cost of Goods Sold (HPP)` | `1201 Raw Material Inventory` | $\sum (\text{QtySold} \times \text{TrueUnitHPP})$ |
| **Owner Capital / Drawing** | `1101/1102` (In) or `3102 Drawings` (Out) | `3101 Capital` (In) or `1101/1102` (Out) | Transfer amount |

### 3.2 Tauri IPC Command Contracts (`#[tauri::command]`)

All IPC commands return a unified envelope `Result<IpcResponse<T>, IpcError>` so the React frontend handles domain errors cleanly without unhandled promise rejections.

```typescript
// Shared IPC Envelope
export interface IpcError {
  code:
    | "UNAUTHORIZED_PIN"
    | "FORBIDDEN_ROLE"
    | "PRO_LICENSE_REQUIRED"
    | "INVALID_LICENSE_SIGNATURE"
    | "INSUFFICIENT_PAYMENT"
    | "UNBALANCED_JOURNAL"
    | "BACKUP_CORRUPT_OR_WRONG_PASSWORD"
    | "PRINTER_DISCONNECTED"
    | "DB_CONSTRAINT_ERROR";
  message: string;
}

// 1. Auth & License Commands
// auth_login_pin(req: { userId: string; pin: string }) -> SessionContext
// license_activate_key(req: { licenseKey: string }) -> LicenseStatus
export interface LicenseStatus {
  tier: "FREE" | "PRO";
  licenseId: string | null;
  holderName: string | null;
  activatedAt: string | null;
  maxStaffAccounts: number; // 1 for FREE, 10 for PRO
}

// 2. Onboarding & Setup
// onboarding_complete_setup(req: OnboardingPayload) -> SessionContext
export interface OnboardingPayload {
  storeName: string;
  storeAddress: string;
  storePhone: string;
  receiptFooter: string;
  paperWidthMm: 58 | 80;
  initialCashBalance: number; // i64 Rupiah
  initialBankBalance: number; // i64 Rupiah
  ownerName: string;
  ownerPin: string;           // 6 digits
  seedSampleData: boolean;
}

// 3. HPP & Recipe Engine
// hpp_upsert_product_recipe(req: ProductRecipeInput) -> ProductWithHpp
export interface ProductRecipeInput {
  productId?: string;
  sku: string;
  name: string;
  categoryId: string;
  sellingPrice: number;       // i64 Rupiah
  unitProductionCost: number; // i64 Rupiah (e.g. gas + labor per 1 pcs Roti Bakar)
  ingredients: Array<{
    materialId: string;
    usageQty: number;         // In material's base unit (e.g. 25.0 grams)
  }>;
}

// 4. Material Purchase & Operational Expense
// purchase_record_receipt(req: PurchaseReceiptInput) -> { purchaseId: string; affectedProductsCount: number }
// expense_record_operational(req: OperationalExpenseInput) -> { expenseId: string }

// 5. POS Checkout & Thermal Print
// pos_commit_sale(req: PosCheckoutInput) -> SaleReceiptPayload
export interface PosCheckoutInput {
  items: Array<{
    productId: string;
    qty: number;
    unitPrice: number;
  }>;
  discountAmount: number;
  paymentMethod: "CASH" | "QRIS" | "TRANSFER";
  amountTendered: number;
  autoPrintReceipt: boolean;
}

// printer_print_receipt(req: { saleId: string }) -> { printed: boolean }

// 6. Financial Statements
// report_get_profit_loss(req: { startDate: string; endDate: string }) -> ProfitLossReport
// report_get_cash_flow(req: { startDate: string; endDate: string }) -> CashFlowReport
// report_get_balance_sheet(req: { asOfDate: string }) -> BalanceSheetReport

// 7. Encrypted Backup & Restore
// backup_export_archive(req: { destinationUri: string; customPassword?: string }) -> { fileName: string; sha256: string; sizeBytes: number }
// backup_inspect_archive(req: { sourceUri: string; customPassword?: string }) -> BackupManifestPreview
// backup_restore_archive(req: { sourceUri: string; customPassword?: string }) -> { restoredTables: number; storeName: string }
```

### 3.3 Concurrency & SQLite WAL Integrity Rules
- **Write Serialization:** All mutating Rust commands acquire an async `tokio::sync::Mutex<()>` write guard and execute inside `BEGIN IMMEDIATE TRANSACTION ... COMMIT` so concurrent UI taps (e.g., double-tapping "Confirm Payment") cannot produce duplicate receipts or race conditions on stock quantities.
- **Idempotency Token:** `pos_commit_sale` accepts a client-generated `clientRequestId` (UUIDv4) stored in `sales.client_request_id` (`UNIQUE`) to guarantee duplicate taps never create duplicate sales.

---

## 4. UI/UX Design System (Portrait Mobile)

### 4.1 Core Design Principles
1. **Strictly Zero-Emoji Interface:** No emojis are permitted in UI copy, category badges, toast alerts, empty states, or thermal receipts. Use **Lucide Icons** (`1.75px` stroke width) paired with crisp uppercase/sentence-case text labels.
2. **One-Handed Thumb-Zone Ergonomics:** Primary action buttons (`Pay`, `Save Receipt`, `Print`) sit in the bottom `30%` of the viewport (`min-height: 48px`, `border-radius: 12px`).
3. **Progressive Disclosure for Financial Complexity:** Cashiers and owners see clean, uncluttered cards first; detailed HPP ingredient breakdowns and double-entry journal lines expand inside swipeable bottom sheets on tap.

### 4.2 Color Token System (Light Mode & Dark Mode)

Designed for high contrast in bright outdoor food stalls (**Light Mode**) and low eye strain during night operations (**Dark Mode**).

| Token Name | CSS Variable | Light Mode Hex | Dark Mode Hex | Semantic Usage |
| :--- | :--- | :--- | :--- | :--- |
| **Background Primary** | `--bg-primary` | `#F8FAFC` | `#090D16` | Main viewport canvas |
| **Surface Elevated** | `--bg-surface` | `#FFFFFF` | `#111827` | Product cards, report cards, bottom sheets |
| **Surface Subtle** | `--bg-subtle` | `#F1F5F9` | `#1E293B` | Input fields, table headers, skeleton base |
| **Border Hairline** | `--border-subtle` | `#E2E8F0` | `#273449` | Card dividers, list separators (`1px solid`) |
| **Text Primary** | `--text-primary` | `#0F172A` | `#F8FAFC` | Headings, Rupiah totals, primary labels |
| **Text Secondary** | `--text-secondary` | `#475569` | `#94A3B8` | Subtitles, unit specs, timestamps |
| **Brand Primary** | `--brand-primary` | `#0F766E` | `#14B8A6` | Primary CTAs, active nav tab, focus rings (Teal) |
| **Brand Primary Text** | `--brand-on-primary` | `#FFFFFF` | `#042F2E` | Label text inside primary CTA buttons |
| **Semantic Profit / In** | `--status-profit` | `#15803D` | `#22C55E` | Net profit, positive margin, cash inflow |
| **Semantic Warning** | `--status-warning` | `#B45309` | `#F59E0B` | Low HPP margin alert (`< 20%`), low stock |
| **Semantic Expense / Out** | `--status-danger` | `#B91C1C` | `#EF4444` | Expenses, voids, negative margin, cash outflow |

### 4.3 Typography Scale (Mobile Portrait)
- **Primary Font:** `Plus Jakarta Sans` (fallback `Inter`, `system-ui`, `sans-serif`) — clean geometric legibility on small screens.
- **Numeric / Monospace Font:** `JetBrains Mono` with `font-variant-numeric: tabular-nums` enforced on **all currency amounts, quantities, HPP figures, and receipt previews** so columns align vertically.

| Role | Size / Line-Height | Weight | Usage |
| :--- | :--- | :--- | :--- |
| **Screen Title** | `20px / 28px` | `700` (Bold) | Top bar page heading |
| **KPI Hero Figure** | `24px / 32px` | `700` (Bold, Tabular) | Daily Sales, Net Profit, Cart Grand Total |
| **Section Header** | `15px / 22px` | `600` (SemiBold) | Card titles, report group headers |
| **Body Primary** | `14px / 20px` | `500` (Medium) | Product names, ingredient rows, form inputs |
| **Caption / Metadata** | `12px / 16px` | `400` (Regular) | SKU codes, timestamps, unit cost breakdown |
| **Status Pill** | `11px / 14px` | `600` (SemiBold, Uppercase) | `PROFIT 42%`, `LOW MARGIN`, `PRO`, `BALANCED` |

### 4.4 Skeleton Loading States
To eliminate layout shift during SQLite report aggregation or catalog filtering, every async view renders structured shimmer placeholders matching exact card dimensions:
- **POS Grid Skeleton:** 2-column grid of rounded `12px` cards (`height: 112px`) with pulsing `--bg-subtle` title bar (`60%` width) and price pill (`40%` width).
- **Financial Statement Skeleton:** Summary KPI card (`height: 88px`) followed by 5 horizontal ledger rows (`height: 44px`, left label bar + right tabular figure bar).

### 4.5 Portrait Screen Map & Navigation Architecture

1. **Bottom Navigation Bar (Owner Role — 5 Tabs, `height: 64px`):**
   - `POS` (`ShoppingBag` icon) — Quick order entry, cart sheet, payment & thermal print.
   - `Produk & HPP` (`Layers` icon) — Sellable products, recipe BOM builder, unit production cost, live HPP & margin monitor.
   - `Belanja & Biaya` (`Receipt` icon) — Dual-segmented tab: **Belanja Bahan** (Purchase Receipts) & **Biaya Operasional** (Daily Overhead).
   - `Laporan` (`BarChart3` icon) — Tri-segmented financial suite: **Laba Rugi**, **Arus Kas**, and **Neraca** with date filters & PDF/CSV export.
   - `Pengaturan` (`Settings` icon) — Store profile, Bluetooth printer pairing, **Backup & Restore Database**, Staff PIN management (Pro), and License Activation.
2. **Bottom Navigation Bar (Cashier Role — Pro Tier, 2 Tabs):**
   - `POS` — Cashier checkout & receipt reprint.
   - `Shift & Printer` — Current shift sales summary, printer status, and lock/switch user PIN.

### 4.6 Touch & Numeric Keypad Shortcuts
- **Custom Tactile Numpad Sheet:** Monetary and quantity inputs open an ergonomic built-in portrait numpad with `000` quick-zeros, exact cash denomination chips (`Pas`, `Rp 10.000`, `Rp 20.000`, `Rp 50.000`, `Rp 100.000`), and instant change calculation.
- **Hardware Keyboard / External Numpad Support:** `Enter` confirms payment/line item, `Escape` closes active bottom sheet, and `/` focuses product search when a Bluetooth keypad is attached.

---

## 5. Security, Encryption & Deployment Architecture

### 5.1 Security & Encryption at Rest
- **PIN Authentication (`Argon2id`):** User PINs (6 digits) are hashed in Rust using `Argon2id` (`m=19456, t=2, p=1`) with a 16-byte cryptographically random salt (`OsRng`). After 5 consecutive failed PIN attempts, a 30-second exponential cooldown locks the keypad.
- **Offline Pro License Verification (`Ed25519`):**
  - Vendor generates signed license tokens formatted as `KHPP-PRO-<BASE64URL_PAYLOAD>.<BASE64URL_SIGNATURE>` using a private `Ed25519` signing key kept strictly offline by the vendor.
  - Payload JSON includes `{ "license_id": "LIC-2026-XXXX", "holder": "Toko Sari", "tier": "PRO", "issued_at": "2026-12-10", "portable": true }`.
  - Rust Core verifies the signature against the embedded `32-byte` `Ed25519` public key and writes the verified token into **Android Keystore** (`EncryptedSharedPreferences` / Keystore AES-256 key alias `com.kasirhpp.license`).
- **Encrypted Database Migration Archive (`.khpp.bak`):**
  - Export runs `VACUUM INTO '/cache/export_snapshot.db'` to produce a clean, defragmented SQLite image without mid-transaction WAL artifacts.
  - Generates `manifest.json` containing `schema_version`, `app_version`, `exported_at`, `store_name`, `row_counts`, and the `SHA-256` digest of `export_snapshot.db`.
  - Compresses both files into a ZIP stream and encrypts the entire payload with **AES-256-GCM** using a 256-bit key derived via `Argon2id` from either the built-in portable recovery key (default 1-tap restore) or the owner's custom backup password.
  - **Atomic Restore Safeguard:** Before overwriting the live database during import, Rust automatically saves the current live DB to `pre_restore_rollback.db`, validates the decrypted archive's `SHA-256` hash and `schema_version`, swaps the SQLite file handle, and runs `PRAGMA integrity_check`.

### 5.2 Android Direct APK Build & Deployment Pipeline
- **Build Target:** `cargo tauri android build --apk --target aarch64` (plus `armv7` universal release if supporting older 32-bit Android phones).
- **Android Manifest Permissions (Minimal Principle):**
  - `android.permission.BLUETOOTH_SCAN` (`usesPermissionFlags="neverForLocation"`)
  - `android.permission.BLUETOOTH_CONNECT`
  - `android.permission.USE_BIOMETRIC`
  - Zero `INTERNET` permission required in v1.0 (reinforcing 100% offline privacy guarantee to merchants).
- **Release Signing:** Signed with a dedicated Android Upload/Release Keystore (`v2` + `v3` APK Signature Scheme) for direct distribution via website, Lynk.id, or WhatsApp delivery.
