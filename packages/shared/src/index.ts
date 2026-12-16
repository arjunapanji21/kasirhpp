// KasirHPP shared IPC contracts.
// Source: docs/DESIGN.md v1.0.0 §3.2. All money is i64 whole Rupiah.
// The React app imports these types directly; the Rust side mirrors them
// in apps/kasirhpp/src-tauri/src/main.rs.

export type Tier = "FREE" | "PRO";
export type Role = "OWNER" | "CASHIER";
export type PaymentMethod = "CASH" | "QRIS" | "TRANSFER";
export type PaperWidthMm = 58 | 80;

export type IpcErrorCode =
  | "UNAUTHORIZED_PIN"
  | "FORBIDDEN_ROLE"
  | "PRO_LICENSE_REQUIRED"
  | "INVALID_LICENSE_SIGNATURE"
  | "INSUFFICIENT_PAYMENT"
  | "UNBALANCED_JOURNAL"
  | "BACKUP_CORRUPT_OR_WRONG_PASSWORD"
  | "PRINTER_DISCONNECTED"
  | "DB_CONSTRAINT_ERROR"
  // Temporary M1 code for commands whose logic lands in M2-M6. Removed as each
  // milestone ships its real implementation.
  | "NOT_IMPLEMENTED";

export interface IpcError {
  code: IpcErrorCode;
  message: string;
}

export interface IpcResponse<T> {
  data: T;
}

export interface SessionContext {
  userId: string;
  fullName: string;
  role: Role;
  tier: Tier;
}

export interface OnboardingPayload {
  storeName: string;
  storeAddress: string;
  storePhone: string;
  receiptFooter: string;
  paperWidthMm: PaperWidthMm;
  initialCashBalance: number; // i64 Rupiah
  initialBankBalance: number; // i64 Rupiah
  ownerName: string;
  ownerPin: string; // 6 digits
  seedSampleData: boolean;
}

export interface OnboardingStatus {
  onboardingCompleted: boolean;
  storeName: string | null;
}

export interface LicenseStatus {
  tier: Tier;
  licenseId: string | null;
  holderName: string | null;
  activatedAt: string | null;
  maxStaffAccounts: number; // 1 for FREE, 10 for PRO
}

export interface ProductRecipeInput {
  productId?: string;
  sku: string;
  name: string;
  categoryId: string;
  sellingPrice: number; // i64 Rupiah
  unitProductionCost: number; // i64 Rupiah
  ingredients: Array<{
    materialId: string;
    usageQty: number; // in the material's base unit
  }>;
}

export interface RawMaterial {
  id: string;
  sku: string;
  name: string;
  purchaseUnitLabel: string;
  baseUnitLabel: string;
  conversionFactor: number;
  stockBaseQty: number;
  minStockBaseQty: number;
  purchasePrice: number; // i64 Rupiah per 1 purchase unit (harga beli, M12)
  isActive: boolean;
}

export interface RawMaterialInput {
  materialId?: string;
  sku: string;
  name: string;
  purchaseUnitLabel: string;
  baseUnitLabel: string;
  conversionFactor: number;
  minStockBaseQty: number;
  purchasePrice: number; // i64 Rupiah per 1 purchase unit (harga beli)
}

export interface ProductCategory {
  id: string;
  name: string;
}

export interface RecipeLine {
  materialId: string;
  materialName: string;
  materialSku: string;
  baseUnitLabel: string;
  usageBaseQty: number;
  purchaseUnitLabel: string;
  purchasePrice: number; // i64 Rupiah per purchase unit (harga beli)
  conversionFactor: number;
  lineCost: number; // i64 Rupiah, ceil(usage x purchasePrice / conversionFactor)
}

export interface ProductWithHpp {
  id: string;
  categoryId: string;
  categoryName: string;
  sku: string;
  name: string;
  sellingPrice: number; // i64 Rupiah
  unitProductionCost: number; // i64 Rupiah
  materialHpp: number; // i64 Rupiah
  totalHpp: number; // i64 Rupiah
  grossProfit: number; // i64 Rupiah
  marginPct: number;
  lowMargin: boolean;
  isActive: boolean;
  recipe: RecipeLine[];
  /** File name of the product photo in the app data dir's photos/ folder (M9); null when the product has no photo. */
  photoPath: string | null;
}

/**
 * Cashier-safe POS catalog row (M10). Returned by `pos_list_products`
 * for Owner and Cashier alike. It has NO cost field at all — no HPP,
 * no production cost, no recipe, no margin — so a cashier can load the
 * POS catalog without ever seeing cost data. Availability is `isActive`
 * (there is no per-product stock column; stock lives in materials).
 */
export interface PosProduct {
  id: string;
  categoryId: string;
  categoryName: string;
  name: string;
  sellingPrice: number; // i64 Rupiah
  isActive: boolean;
  /** File name of the product photo in the app data dir's photos/ folder (M9); null when the product has no photo. */
  photoPath: string | null;
}

/** Upload a product photo (M9): base64 of the frontend-downscaled JPEG/PNG, no data-URL prefix. */
export interface ProductPhotoUploadRequest {
  productId: string;
  mimeType: string;
  base64: string;
}

/** A product photo ready to display (M9). */
export interface ProductPhotoData {
  mimeType: string;
  /** data:image/jpeg;base64,... — usable directly as an <img> src. */
  dataUrl: string;
}

export interface PosCheckoutInput {
  items: Array<{
    productId: string;
    qty: number;
    unitPrice: number;
  }>;
  discountAmount: number;
  paymentMethod: PaymentMethod;
  amountTendered: number;
  autoPrintReceipt: boolean;
  // Idempotency key: a retried commit with the same id returns the
  // original sale instead of posting a duplicate (FR-POS-03). The
  // frontend generates one UUID per checkout attempt and keeps it stable
  // across retries of that same attempt.
  clientRequestId: string;
}

export interface SaleItemDetail {
  id: string;
  productId: string;
  productName: string;
  qty: number;
  // Field names must match the Rust SaleItemDetail JSON exactly
  // (crates/kasir-core/src/sales.rs, serde camelCase). M8: the old
  // names unitPrice / unitHppSnapshot / lineTotal never existed in
  // the JSON, so the detail screen read undefined and showed "Rp NaN".
  unitSellingPrice: number; // i64 Rupiah
  unitMaterialHpp: number; // i64 Rupiah, frozen at sale time
  unitProductionCost: number; // i64 Rupiah, frozen at sale time
  unitTotalHpp: number; // i64 Rupiah, frozen at sale time
  lineRevenueTotal: number; // i64 Rupiah
  lineHppTotal: number; // i64 Rupiah
}

export interface SaleDetail {
  id: string;
  clientRequestId: string;
  receiptNumber: string;
  saleDate: string; // ISO date
  cashierId: string;
  cashierName: string;
  status: "COMPLETED" | "VOIDED";
  subtotalAmount: number; // i64 Rupiah
  discountAmount: number; // i64 Rupiah
  grandTotalAmount: number; // i64 Rupiah
  totalHppAmount: number; // i64 Rupiah
  grossProfitAmount: number; // i64 Rupiah, grand total minus total HPP (0 when voided)
  paymentMethod: PaymentMethod;
  paymentAccountCode: string;
  paymentAccountName: string;
  amountTendered: number; // i64 Rupiah
  changeAmount: number; // i64 Rupiah
  voidReason: string | null;
  voidedAt: string | null;
  createdAt: string;
  items: SaleItemDetail[];
}

export interface SaleSummary {
  id: string;
  receiptNumber: string;
  saleDate: string; // ISO date
  cashierName: string;
  grandTotalAmount: number; // i64 Rupiah
  totalHppAmount: number; // i64 Rupiah
  paymentMethod: PaymentMethod;
  status: "COMPLETED" | "VOIDED";
  itemCount: number;
  createdAt: string;
}

export interface PrintResult {
  printed: boolean;
  receiptNumber: string;
  byteCount: number;
}

export interface ReceiptTextResult {
  saleId: string;
  receiptNumber: string;
  paperWidthMm: number;
  text: string;
}

export interface VoidSaleRequest {
  saleId: string;
  reason: string;
}

export interface PurchaseReceiptInput {
  supplierName: string;
  purchaseDate: string; // ISO date
  paymentAccountCode: "1101" | "1102";
  items: Array<{
    materialId: string;
    purchasedQty: number;
    lineTotalCost: number; // i64 Rupiah
  }>;
  notes?: string;
}

export interface OperationalExpenseInput {
  title: string;
  expenseAccountCode: string; // 5201..5207
  paymentAccountCode: "1101" | "1102";
  amount: number; // i64 Rupiah
  expenseDate: string; // ISO date
  notes?: string;
}

export interface PurchaseItemDetail {
  id: string;
  materialId: string;
  materialName: string;
  materialSku: string;
  purchaseUnitLabel: string;
  baseUnitLabel: string;
  purchasedQty: number;
  convertedBaseQty: number;
  lineTotalCost: number; // i64 Rupiah
  computedUnitCost: number; // i64 Rupiah per base unit, weighted average
}

export interface PurchaseReceiptSummary {
  id: string;
  receiptNumber: string;
  supplierName: string;
  purchaseDate: string; // ISO date
  paymentAccountCode: "1101" | "1102";
  paymentAccountName: string;
  totalAmount: number; // i64 Rupiah
  notes?: string | null;
  itemCount: number;
  createdAt: string;
}

export interface PurchaseReceiptDetail extends PurchaseReceiptSummary {
  items: PurchaseItemDetail[];
}

export interface PriceHistoryEntry {
  purchaseDate: string; // ISO date
  receiptNumber: string;
  supplierName: string;
  purchasedQty: number;
  convertedBaseQty: number;
  lineTotalCost: number; // i64 Rupiah
  computedUnitCost: number; // i64 Rupiah per base unit
}

export interface ExpenseTemplate {
  id: string;
  title: string;
  expenseAccountCode: string;
  expenseAccountName: string;
  defaultAmount: number; // i64 Rupiah
  defaultPaymentAccountCode: "1101" | "1102";
  sortOrder: number;
}

export interface ExpenseAccount {
  code: string;
  name: string;
}

export interface OperationalExpense {
  id: string;
  expenseNumber: string;
  expenseDate: string; // ISO date
  title: string;
  expenseAccountCode: string;
  expenseAccountName: string;
  paymentAccountCode: "1101" | "1102";
  paymentAccountName: string;
  amount: number; // i64 Rupiah
  notes?: string | null;
  createdAt: string;
}

// Laporan Keuangan (M5): semua angka dibaca dari baris jurnal saja
// (DATABASE.md §1.2) — tidak pernah dihitung ulang dari tabel
// penjualan/belanja/biaya. Uang i64 Rupiah; margin persen bulat.

export interface ExpenseLine {
  accountCode: string;
  accountName: string;
  amount: number; // i64 Rupiah
}

export interface ProfitLossReport {
  startDate: string; // YYYY-MM-DD
  endDate: string; // YYYY-MM-DD
  grossSales: number; // i64 Rupiah
  discounts: number; // i64 Rupiah
  netRevenue: number; // i64 Rupiah
  cogs: number; // i64 Rupiah
  grossProfit: number; // i64 Rupiah
  grossMarginPct: number; // persen bulat
  overhead: ExpenseLine[];
  totalOverhead: number; // i64 Rupiah
  netProfit: number; // i64 Rupiah
  netMarginPct: number; // persen bulat
  journalCount: number;
}

export interface CashFlowRow {
  sourceType: string;
  sourceLabel: string;
  category: "OPERATING" | "FINANCING";
  inflow: number; // i64 Rupiah
  outflow: number; // i64 Rupiah
  netFlow: number; // i64 Rupiah
  journalCount: number;
}

export interface CashAccountBalance {
  accountCode: "1101" | "1102";
  accountName: string;
  opening: number; // i64 Rupiah
  inflow: number; // i64 Rupiah
  outflow: number; // i64 Rupiah
  closing: number; // i64 Rupiah
}

export interface CashFlowReport {
  startDate: string; // YYYY-MM-DD
  endDate: string; // YYYY-MM-DD
  openingCash: number; // i64 Rupiah
  closingCash: number; // i64 Rupiah
  accounts: CashAccountBalance[];
  rows: CashFlowRow[];
  totalInflow: number; // i64 Rupiah
  totalOutflow: number; // i64 Rupiah
  netFlow: number; // i64 Rupiah
}

export interface BalanceSheetRow {
  accountCode: string;
  accountName: string;
  balance: number; // i64 Rupiah, arah saldo normal akun
}

export interface BalanceSheetReport {
  asOfDate: string; // YYYY-MM-DD
  assets: BalanceSheetRow[];
  totalAssets: number; // i64 Rupiah
  liabilities: BalanceSheetRow[];
  totalLiabilities: number; // i64 Rupiah
  equityAccounts: BalanceSheetRow[];
  retainedEarnings: number; // i64 Rupiah
  currentPeriodProfit: number; // i64 Rupiah
  totalEquity: number; // i64 Rupiah
  totalLiabilitiesAndEquity: number; // i64 Rupiah
  balanced: boolean;
  discrepancy: number; // i64 Rupiah, 0 bila seimbang
}

export type ReportKind = "profit_loss" | "cash_flow" | "balance_sheet";

export interface ReportExportRequest {
  reportKind: ReportKind;
  startDate: string; // YYYY-MM-DD
  endDate: string; // YYYY-MM-DD
  asOfDate: string; // YYYY-MM-DD
}

export interface ReportExportResult {
  fileName: string;
  csv: string;
}

// M7: real PDF file export (FR-FIN-04). The PDF is written by Rust to
// the folder the Owner types in; the frontend shows the saved path.
export interface ReportPdfRequest {
  reportKind: ReportKind;
  startDate: string; // YYYY-MM-DD
  endDate: string; // YYYY-MM-DD
  asOfDate: string; // YYYY-MM-DD
  destinationDir: string;
}

export interface ReportPdfResult {
  fileName: string;
  filePath: string;
}

// M7: store profile for the Settings "Toko" menu (read-only in this
// build — editing the store profile has no command yet).
export interface StoreProfile {
  storeName: string;
  storeAddress: string;
  storePhone: string;
  receiptFooter: string;
  paperWidthMm: number;
}

// ---------------------------------------------------------------------------
// M6: Backup & restore, licensing, staff (FR-BAK-01..03, FR-LIC-01..03).
// Mirror of the Rust structs in apps/kasirhpp/src-tauri/src/lib.rs.
// ---------------------------------------------------------------------------

export interface BackupExportRequest {
  destinationUri: string;
  customPassword?: string | null;
  isPortable?: boolean;
}

export interface BackupExportResult {
  fileName: string;
  sha256: string;
  exportedAt: string;
  recordCounts: Record<string, number>;
  isPortable: boolean;
  /** Product photos copied into the archive (M9). */
  photoCount: number;
}

export interface BackupArchiveRequest {
  sourceUri: string;
  customPassword?: string | null;
}

export interface BackupManifestInfo {
  schemaVersion: number;
  appVersion: string;
  exportedAt: string;
  storeName: string;
  isPortable: boolean;
  recordCounts: Record<string, number>;
  /** Product photos stored in the archive (M9). 0 for old backups. */
  photoCount: number;
}

export interface BackupRestoreResult {
  restoredAt: string;
  storeName: string;
  recordCounts: Record<string, number>;
  rollbackFile: string | null;
  /** Product photos extracted back into the app data dir (M9). */
  photoCount: number;
}

export interface BackupHistoryRow {
  id: string;
  actionType: "EXPORT" | "IMPORT";
  fileName: string;
  sha256Checksum: string;
  isPasswordProtected: boolean;
  createdAt: string;
  performedByName: string | null;
}

export interface BackupStatus {
  lastBackupAt: string | null;
  daysSinceBackup: number | null;
  needsReminder: boolean;
  history: BackupHistoryRow[];
}

export interface StaffUser {
  id: string;
  fullName: string;
  role: Role;
  isActive: boolean;
  createdAt: string;
}

export interface StaffCreateRequest {
  fullName: string;
  pin: string;
}

export interface StaffSetActiveRequest {
  userId: string;
  isActive: boolean;
}

export interface StaffChangePinRequest {
  userId: string;
  newPin: string;
}
