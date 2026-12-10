# KasirHPP User Guide (`USER_GUIDE.md`)

| Document Info | Specification |
| :--- | :--- |
| **Application Name** | **KasirHPP** |
| **Document Version** | `1.0.0` |
| **Target Platform** | Android Mobile Smartphones & Handheld POS Devices (Portrait Orientation) |
| **Operating Architecture** | 100% Offline-First (Local SQLite WAL + AES-256-GCM Backup Encryption) |
| **Licensing Tiers** | Free Tier (Single Owner-Operator) & Pro Tier (Multi-Role Owner + Cashier Staff) |

---

## 1. System Overview & Core Capabilities

**KasirHPP** is a 100% offline-first mobile Point of Sale (POS), recipe-driven Cost of Goods Sold (COGS / *HPP*) calculator, and automated double-entry accounting application designed specifically for small businesses operating on portrait smartphones.

### 1.1 Key Architectural Advantages
1. **100% Offline Execution:** Every POS sale, recipe cost calculation, supplier purchase receipt, daily operational expense, and financial report runs locally inside an embedded **SQLite (WAL Mode)** database powered by a compiled **Rust Core**. The app operates indefinitely with zero internet connection or monthly cloud subscription.
2. **Dynamic True Unit HPP Calculation:** Each menu item links directly to a Bill of Materials (raw ingredient quantities) plus a per-unit direct production cost (e.g., cooking gas, electricity, or preparation labor per 1 unit of *Roti Bakar*). Whenever a new ingredient purchase receipt is recorded, KasirHPP recalculates weighted-average ingredient unit costs and updates the **True Unit HPP** across all affected products automatically.
3. **Automated Double-Entry Bookkeeping:** Every sale, material purchase, and daily operational expense automatically posts balanced debit and credit entries to the internal general ledger, keeping your **Profit & Loss**, **Cash Flow**, and **Balance Sheet** statements reconciled in real time.
4. **Zero-Data-Loss Device Portability:** Export your entire database, recipes, transaction history, and store settings into a single encrypted, SHA-256 verified backup archive (`.khpp.bak`) and restore it onto a replacement Android phone in seconds without repeating initial setup.

### 1.2 Free Tier vs. Pro Tier Comparison

| Capability / Access Level | Free Tier | Pro Tier |
| :--- | :--- | :--- |
| **POS Cashier Transactions & Thermal Receipt Printing** | Unlimited | Unlimited |
| **True Unit HPP Calculator & Product Recipes (BOM)** | Unlimited | Unlimited |
| **Material Purchase Receipts & Daily Overhead Tracking** | Unlimited | Unlimited |
| **Profit & Loss, Cash Flow & Balance Sheet Reports** | Full Access + PDF/CSV Export | Full Access + PDF/CSV Export |
| **Encrypted Database Export & Restore (`.khpp.bak`)** | Full Access (100% Parity) | Full Access (100% Parity) |
| **User Accounts & Role Separation** | 1 Owner-Operator Account | 1 Owner + Up to 10 Cashier Accounts |
| **Cashier Screen Restriction** | Not Applicable (Full Access) | Active (Hides HPP, supplier costs, overhead & Balance Sheet from Cashiers) |

---

## 2. Prerequisites & Initial Installation

### 2.1 Recommended Device Specifications
- **Operating System:** Android 10.0 or newer (`arm64-v8a` / `armeabi-v7a`).
- **Storage Space:** At least 100 MB of free internal storage for the app and long-term transaction history.
- **Screen Orientation:** Portrait mode (`360dp` to `430dp` logical width).
- **Receipt Printer (Optional):** Bluetooth Classic (`SPP`) or Bluetooth Low Energy (`BLE`) thermal printer supporting **58mm** (32-char) or **80mm** (48-char) **ESC/POS** commands.

### 2.2 Installing the Direct APK Package
1. Download the official **`KasirHPP-v1.0.0.apk`** installer onto your Android smartphone.
2. Tap the `.apk` file in your Android **Files** app or browser download notification.
3. If prompted by Android security settings (*"Install unknown apps"*), tap **Settings**, toggle **Allow from this source**, and tap **Install**.
4. Launch **KasirHPP** once installation finishes.

### 2.3 First-Launch Onboarding (4-Step Setup Wizard)
Upon first launch, KasirHPP displays the **Business Setup Wizard** with two paths:
- **Path A — Returning User / Device Migration:** Tap **Restore from Backup File (`.khpp.bak`)** at the top of Step 1 to import your existing `.khpp.bak` archive and skip manual configuration completely.
- **Path B — New Business Setup:** Complete the 4 guided steps:
  1. **Store Identity:** Enter your **Store Name**, **Address**, **Phone Number**, **Receipt Footer** (e.g., *"Thank you for your visit"*), and select thermal paper width (**58mm** or **80mm**).
  2. **Opening Cash & Bank Balances:** Enter your starting **Cash Drawer (`1101`)** and **Bank / QRIS (`1102`)** balances. KasirHPP automatically posts balanced opening capital entries so your Balance Sheet starts balanced.
  3. **Owner Security PIN:** Enter the **Owner Name** and create a **6-Digit Security PIN** (with optional Android Biometric fingerprint/face unlock).
  4. **Confirm & Launch:** Tap **Complete Setup** to enter your workspace.

### 2.4 Pairing a Bluetooth Thermal Receipt Printer
1. Power on your Bluetooth thermal printer and enable Bluetooth in Android Settings.
2. Pair the printer in **Android Bluetooth Settings** first (default pairing PIN is typically `0000` or `1234`).
3. Open **KasirHPP** -> **Settings** -> **Bluetooth Thermal Printer**.
4. Tap **Scan Devices**, select your paired printer from the list, and tap **Print Test Receipt** to confirm alignment and save the printer as default.

---

## 3. Step-by-Step Feature Walkthroughs

The Owner workspace is organized into **5 Bottom Navigation Tabs**: **POS**, **Products & HPP**, **Purchases & Expenses**, **Reports**, and **Settings**.

### 3.1 Managing Raw Materials & True Unit HPP (`Products & HPP`)
1. **Register Raw Materials:**
   - Open **Products & HPP** -> select the **Raw Materials** segment -> tap **+ Add Material**.
   - Enter **Material Name** (e.g., *Sliced White Bread*), **Purchase Unit** (e.g., *Pack*), **Recipe Usage Unit** (e.g., *slice*), and **Conversion Factor** (enter `10` if 1 Pack equals 10 slices).
   - Optionally enter a starting unit cost and a **Minimum Stock Alert** threshold.
2. **Create Sellable Products & HPP Recipes:**
   - Switch to the **Products** segment -> tap **+ Add Product**.
   - Enter **Product Name** (e.g., *Chocolate Cheese Toast*), **Category**, and **Selling Price** (e.g., `Rp 15.000`).
   - Under **Recipe Composition (BOM)**, add each ingredient consumed per **1 unit sold** (e.g., `2 slices` Bread, `15 g` Butter, `25 g` Chocolate Spread, `20 g` Grated Cheese, and `1 pcs` Packaging Box).
   - Under **Unit Production Cost**, enter direct per-unit preparation overhead outside raw ingredients (e.g., `Rp 1.000` per portion for cooking gas and direct preparation labor).
   - KasirHPP immediately displays **Material HPP**, **Unit Production Cost**, **True Unit HPP**, **Gross Profit**, and **Margin %** with a status badge (`PROFIT` or `LOW MARGIN` if below `20%`).

### 3.2 Recording Supplier Purchase Receipts (`Purchases & Expenses` -> `Material Purchases`)
1. Open **Purchases & Expenses** -> ensure **Material Purchases** is selected -> tap **+ Record Purchase Receipt**.
2. Enter **Supplier Name**, **Purchase Date**, and select the **Payment Source** (**Cash Drawer `1101`** or **Bank / QRIS `1102`**).
3. Tap **+ Add Material Line**, select the raw material, enter **Purchased Quantity** in purchase units (e.g., `5 Packs`), and enter the **Line Total Cost** from your supplier receipt.
4. Tap **Save Purchase Receipt**. KasirHPP atomically:
   - Increases raw material stock in base units (`5 Packs x 10 = 50 slices`).
   - Recalculates weighted-average ingredient unit cost.
   - Updates **True Unit HPP** across all menu items linked to those ingredients.
   - Posts double-entry ledger records (`Debit: 1201 Raw Material Inventory`, `Credit: 1101 Cash or 1102 Bank`).

### 3.3 Logging Daily Operational Overhead (`Purchases & Expenses` -> `Operational Expenses`)
1. Open **Purchases & Expenses** -> switch to **Operational Expenses**.
2. Tap a **Quick Template** at the top (e.g., *LPG 3kg Refill* or *Daily Ice Cubes*) for 1-tap entry, or tap **+ Record Expense**.
3. Select the **Expense Account** (LPG/Fuel, Electricity & Water, Stall Rent, Daily Wages, Non-Recipe Supplies, Marketing, or Miscellaneous), enter the **Amount**, and select **Cash** or **Bank/QRIS**.
4. Tap **Save Expense** to post directly to Profit & Loss and Cash Flow.

### 3.4 Processing POS Checkout & Thermal Printing (`POS`)
1. Open the **POS** tab and tap product cards to add items to the cart (filter by category tabs or search bar at the top).
2. Tap the bottom **Cart Sheet** to adjust quantities (`+` / `-`) or apply an optional transaction discount.
3. Tap **Pay** and choose a payment method:
   - **Cash (`CASH`):** Tap quick denomination chips (`Exact`, `Rp 10.000`, `Rp 20.000`, `Rp 50.000`, `Rp 100.000`) or enter tendered cash via the on-screen numpad; change is computed automatically.
   - **QRIS / Bank Transfer:** Routes revenue directly to **Bank & QRIS (`1102`)**.
4. Confirm that **Auto-Print Receipt** is toggled on (if using a thermal printer) and tap **Confirm Payment**.
5. KasirHPP commits the sale, deducts recipe ingredients from inventory, freezes the exact `True Unit HPP` snapshot on the sale line items, posts Revenue and COGS ledger entries, and sends ESC/POS print commands to your thermal printer. If the printer is turned off, the sale remains safely saved and you can tap **Reprint Receipt** or **Share Digital Receipt (PDF/Image)**.

### 3.5 Reviewing Financial Statements (`Reports`)
Open the **Reports** tab and select a date filter (*Today*, *This Week*, *This Month*, or *Custom Range*):
1. **Profit & Loss (*Laba Rugi*):** Shows Gross Sales, Discounts, Net Revenue, Total COGS (*HPP Terjual*), Gross Profit, itemized Operational Expenses, and Net Profit with margin percentages.
2. **Cash Flow (*Arus Kas*):** Reconciles Opening Cash & Bank Balance, Cash Inflows (Sales, Capital Additions), and Cash Outflows (Material Purchases, Operational Expenses, Owner Drawings) to Closing Cash & Bank Balance.
3. **Balance Sheet (*Neraca*):** Displays point-in-time **Assets** (Cash Drawer + Bank/QRIS + Remaining Raw Material Inventory Value) versus **Liabilities & Equity** (Owner Capital + Retained Earnings + Current Period Net Profit) with verified `BALANCED` status.
4. **Export Reports:** Tap **Export** in the top-right corner to generate a formatted **PDF** or **CSV** file.

### 3.6 Activating Pro License & Managing Cashier Staff (`Settings`)
1. Open **Settings** -> **License & Pro Upgrade**.
2. Paste your signed offline license key (`KHPP-PRO-...`) and tap **Activate Pro License**. Rust Core verifies the **Ed25519** digital signature locally and seals the license inside **Android Keystore**.
3. Once **PRO** is active, open **Staff & Cashier Management** -> tap **+ Add Cashier**, enter the cashier's name, and assign a **6-Digit PIN**.
4. When a Cashier logs in with their PIN, only **POS** and **Shift & Printer** tabs are accessible—all HPP breakdowns, ingredient costs, operational expenses, financial reports, and database backup tools remain locked.

---

## 4. Keyboard & Numpad Shortcuts

| Shortcut / Control | Context | Action |
| :--- | :--- | :--- |
| **Quick Denomination Chips** | POS Payment Sheet | Instantly fills tendered cash (`Exact`, `10k`, `20k`, `50k`, `100k`) |
| **`000` Numpad Key** | Built-in Portrait Numpad | Appends three zeros for rapid Rupiah entry |
| **`/` (Slash Key)** | External Bluetooth Keypad | Focuses the POS product search input |
| **`Enter`** | External Bluetooth Keypad | Confirms active payment or line-item entry |
| **`Escape`** | External Bluetooth Keypad | Dismisses the currently open bottom sheet |

---

## 5. Security Best Practices & Database Migration

### 5.1 Exporting Encrypted Backups (`.khpp.bak`)
1. Go to **Settings** -> **Backup & Restore Database** -> tap **Export Database Now**.
2. Choose **Standard Portable Mode** (recommended for 1-tap cross-device recovery without password loss risk) or **Custom Password Mode** (AES-256-GCM derived via Argon2id).
3. Save the generated `.khpp.bak` archive to external storage, cloud drive, or your personal Saved Messages chat.

### 5.2 Restoring onto a Replacement Android Device
1. Install **KasirHPP** on the new Android phone.
2. On Step 1 of the **Onboarding Wizard** (or under **Settings** -> **Backup & Restore Database** -> **Import / Restore Database**), select your `.khpp.bak` file.
3. KasirHPP verifies the **AES-256-GCM** authenticity tag and **SHA-256** checksum before atomically swapping the database—restoring 100% of your store profile, staff PINs, raw materials, recipes, HPP snapshots, sales, purchases, expenses, and accounting ledgers with zero re-setup. *(Pro users simply re-paste their `KHPP-PRO-...` key on the new device).*

---

## 6. Troubleshooting Reference Table

| Symptom | Common Cause | Resolution Steps |
| :--- | :--- | :--- |
| **Bluetooth printer does not appear in scan list** | Bluetooth is disabled, printer is not paired in Android OS, or Nearby Devices permission was denied. | Enable Bluetooth, pair the printer in **Android Bluetooth Settings** first, then grant **Nearby Devices** permission when prompted by KasirHPP. |
| **Sale succeeded, but no paper receipt printed** | Low printer battery, inverted thermal paper roll, or temporary Bluetooth disconnection. | Your sale is already safely committed in SQLite. Check printer power and paper orientation, then tap **Reprint Receipt** or **Share Digital Receipt**. |
| **Product HPP displays `Rp 0` or unexpectedly low cost** | Ingredients in the recipe have no recorded purchase receipt yet, or unit conversion factor is incorrect. | Record at least one purchase receipt under **Purchases & Expenses** -> **Material Purchases**, or verify the **Conversion Factor** in **Raw Materials**. |
| **`LOW MARGIN` warning pill appears on a product** | Recent supplier purchase increased ingredient cost, pushing product margin below `20%`. | Tap the product card to inspect which ingredient cost increased, then adjust selling price or review recipe quantities. |
| **Backup `.khpp.bak` import fails integrity check** | File was truncated during transfer, altered, or an incorrect custom backup password was entered. | Re-transfer the original `.khpp.bak` file as a **Document** (avoid image compression) and verify exact password casing if password-protected. |
| **PIN lock screen freezes for 30 seconds** | 5 consecutive invalid PIN attempts triggered brute-force protection. | Wait 30 seconds for the cooldown timer to expire, verify the selected user profile (`Owner` vs. `Cashier`), and enter the correct 6-digit PIN. |
