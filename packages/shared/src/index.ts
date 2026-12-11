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
  currentUnitCost: number; // i64 Rupiah per base unit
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
  currentUnitCost: number; // i64 Rupiah per base unit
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
  unitCost: number; // i64 Rupiah
  lineCost: number; // i64 Rupiah, ceil(usage x unit cost)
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
