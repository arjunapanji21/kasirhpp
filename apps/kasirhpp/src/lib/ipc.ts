// Typed invoke() wrappers over the Tauri IPC boundary (DESIGN.md §3.2).
// The frontend never runs SQL and never holds secrets; every call goes
// through these wrappers and returns the shared IpcResponse envelope.
import { invoke } from "@tauri-apps/api/core";
import type {
  BackupArchiveRequest,
  BackupExportRequest,
  BackupExportResult,
  BackupManifestInfo,
  BackupRestoreResult,
  BackupStatus,
  BalanceSheetReport,
  CashFlowReport,
  ExpenseAccount,
  ExpenseTemplate,
  IpcResponse,
  LicenseStatus,
  OnboardingPayload,
  OnboardingStatus,
  OperationalExpense,
  OperationalExpenseInput,
  PosCheckoutInput,
  PosProduct,
  PriceHistoryEntry,
  PrintResult,
  ProductCategory,
  ProductPhotoData,
  ProductPhotoUploadRequest,
  ProductRecipeInput,
  ProductWithHpp,
  ProfitLossReport,
  PurchaseReceiptDetail,
  PurchaseReceiptInput,
  PurchaseReceiptSummary,
  RawMaterial,
  RawMaterialInput,
  ReceiptTextResult,
  ReportExportRequest,
  ReportExportResult,
  ReportPdfRequest,
  ReportPdfResult,
  SaleDetail,
  SaleSummary,
  SessionContext,
  StaffChangePinRequest,
  StaffCreateRequest,
  StaffSetActiveRequest,
  StaffUser,
  StoreProfile,
  VoidSaleRequest,
} from "../../../../packages/shared/src/index";

export async function posCommitSale(input: PosCheckoutInput): Promise<SaleDetail> {
  const res = await invoke<IpcResponse<SaleDetail>>("pos_commit_sale", {
    req: input,
  });
  return res.data;
}

// Cashier-safe POS catalog (M10): the Owner-only `hpp_list_products`
// cannot load the catalog for a logged-in cashier, so POS uses this
// instead when the role is Cashier. The payload has no HPP/cost/margin
// field by construction (see PosProduct).
export async function posListProducts(): Promise<PosProduct[]> {
  const res = await invoke<IpcResponse<PosProduct[]>>("pos_list_products");
  return res.data;
}

export async function posListCategories(): Promise<ProductCategory[]> {
  const res = await invoke<IpcResponse<ProductCategory[]>>("pos_list_categories");
  return res.data;
}

export async function posVoidSale(input: VoidSaleRequest): Promise<SaleDetail> {
  const res = await invoke<IpcResponse<SaleDetail>>("pos_void_sale", {
    req: input,
  });
  return res.data;
}

export async function posListSales(limit = 100): Promise<SaleSummary[]> {
  const res = await invoke<IpcResponse<SaleSummary[]>>("pos_list_sales", { limit });
  return res.data;
}

export async function posGetSale(saleId: string): Promise<SaleDetail> {
  const res = await invoke<IpcResponse<SaleDetail>>("pos_get_sale", { saleId });
  return res.data;
}

export async function printerPrintReceipt(saleId: string): Promise<PrintResult> {
  const res = await invoke<IpcResponse<PrintResult>>("printer_print_receipt", {
    req: { saleId },
  });
  return res.data;
}

export async function printerReceiptText(saleId: string): Promise<ReceiptTextResult> {
  const res = await invoke<IpcResponse<ReceiptTextResult>>("printer_receipt_text", {
    req: { saleId },
  });
  return res.data;
}

export async function purchaseCreate(
  input: PurchaseReceiptInput,
): Promise<PurchaseReceiptDetail> {
  const res = await invoke<IpcResponse<PurchaseReceiptDetail>>("purchase_create", {
    req: input,
  });
  return res.data;
}

export async function purchaseList(): Promise<PurchaseReceiptSummary[]> {
  const res = await invoke<IpcResponse<PurchaseReceiptSummary[]>>("purchase_list");
  return res.data;
}

export async function purchaseGet(purchaseId: string): Promise<PurchaseReceiptDetail> {
  const res = await invoke<IpcResponse<PurchaseReceiptDetail>>("purchase_get", {
    purchaseId,
  });
  return res.data;
}

export async function purchaseMaterialPriceHistory(
  materialId: string,
): Promise<PriceHistoryEntry[]> {
  const res = await invoke<IpcResponse<PriceHistoryEntry[]>>(
    "purchase_material_price_history",
    { materialId },
  );
  return res.data;
}

export async function expenseCreate(
  input: OperationalExpenseInput,
): Promise<OperationalExpense> {
  const res = await invoke<IpcResponse<OperationalExpense>>("expense_create", {
    req: input,
  });
  return res.data;
}

export async function expenseList(): Promise<OperationalExpense[]> {
  const res = await invoke<IpcResponse<OperationalExpense[]>>("expense_list");
  return res.data;
}

export async function expenseListAccounts(): Promise<ExpenseAccount[]> {
  const res = await invoke<IpcResponse<ExpenseAccount[]>>("expense_list_accounts");
  return res.data;
}

export async function expenseTemplatesList(): Promise<ExpenseTemplate[]> {
  const res = await invoke<IpcResponse<ExpenseTemplate[]>>("expense_templates_list");
  return res.data;
}

export async function hppListMaterials(): Promise<RawMaterial[]> {
  const res = await invoke<IpcResponse<RawMaterial[]>>("hpp_list_materials");
  return res.data;
}

export async function hppUpsertMaterial(input: RawMaterialInput): Promise<RawMaterial> {
  const res = await invoke<IpcResponse<RawMaterial>>("hpp_upsert_material", {
    req: input,
  });
  return res.data;
}

export async function hppListCategories(): Promise<ProductCategory[]> {
  const res = await invoke<IpcResponse<ProductCategory[]>>("hpp_list_categories");
  return res.data;
}

export async function hppListProducts(): Promise<ProductWithHpp[]> {
  const res = await invoke<IpcResponse<ProductWithHpp[]>>("hpp_list_products");
  return res.data;
}

export async function hppGetProduct(productId: string): Promise<ProductWithHpp> {
  const res = await invoke<IpcResponse<ProductWithHpp>>("hpp_get_product", {
    productId,
  });
  return res.data;
}

export async function hppUpsertProductRecipe(
  input: ProductRecipeInput,
): Promise<ProductWithHpp> {
  const res = await invoke<IpcResponse<ProductWithHpp>>("hpp_upsert_product_recipe", {
    req: input,
  });
  return res.data;
}

// -- Product photos (M9) ---------------------------------------------------

export async function productSetPhoto(
  input: ProductPhotoUploadRequest,
): Promise<ProductWithHpp> {
  const res = await invoke<IpcResponse<ProductWithHpp>>("product_set_photo", {
    req: input,
  });
  return res.data;
}

export async function productRemovePhoto(productId: string): Promise<ProductWithHpp> {
  const res = await invoke<IpcResponse<ProductWithHpp>>("product_remove_photo", {
    productId,
  });
  return res.data;
}

export async function productPhotoData(productId: string): Promise<ProductPhotoData> {
  const res = await invoke<IpcResponse<ProductPhotoData>>("product_photo_data", {
    productId,
  });
  return res.data;
}

export async function onboardingGetStatus(): Promise<OnboardingStatus> {
  const res = await invoke<IpcResponse<OnboardingStatus>>("onboarding_get_status");
  return res.data;
}

export async function onboardingCompleteSetup(
  payload: OnboardingPayload,
): Promise<SessionContext> {
  const res = await invoke<IpcResponse<SessionContext>>("onboarding_complete_setup", {
    req: payload,
  });
  return res.data;
}

export async function authLoginPin(userId: string, pin: string): Promise<SessionContext> {
  const res = await invoke<IpcResponse<SessionContext>>("auth_login_pin", {
    req: { userId, pin },
  });
  return res.data;
}

export async function authLogout(): Promise<boolean> {
  const res = await invoke<IpcResponse<boolean>>("auth_logout");
  return res.data;
}

export async function licenseGetStatus(): Promise<LicenseStatus> {
  const res = await invoke<IpcResponse<LicenseStatus>>("license_get_status");
  return res.data;
}

export async function licenseActivateKey(licenseKey: string): Promise<LicenseStatus> {
  const res = await invoke<IpcResponse<LicenseStatus>>("license_activate_key", {
    req: { licenseKey },
  });
  return res.data;
}

export async function backupExportArchive(
  input: BackupExportRequest,
): Promise<BackupExportResult> {
  const res = await invoke<IpcResponse<BackupExportResult>>("backup_export_archive", {
    req: input,
  });
  return res.data;
}

export async function backupInspectArchive(
  input: BackupArchiveRequest,
): Promise<BackupManifestInfo> {
  const res = await invoke<IpcResponse<BackupManifestInfo>>("backup_inspect_archive", {
    req: input,
  });
  return res.data;
}

export async function backupRestoreArchive(
  input: BackupArchiveRequest,
): Promise<BackupRestoreResult> {
  const res = await invoke<IpcResponse<BackupRestoreResult>>("backup_restore_archive", {
    req: input,
  });
  return res.data;
}

export async function backupGetStatus(): Promise<BackupStatus> {
  const res = await invoke<IpcResponse<BackupStatus>>("backup_get_status");
  return res.data;
}

export async function staffListCashiers(): Promise<StaffUser[]> {
  const res = await invoke<IpcResponse<StaffUser[]>>("staff_list_cashiers");
  return res.data;
}

export async function staffListStaff(): Promise<StaffUser[]> {
  const res = await invoke<IpcResponse<StaffUser[]>>("staff_list_staff");
  return res.data;
}

export async function staffCreateCashier(input: StaffCreateRequest): Promise<StaffUser> {
  const res = await invoke<IpcResponse<StaffUser>>("staff_create_cashier", {
    req: input,
  });
  return res.data;
}

export async function staffSetCashierActive(
  input: StaffSetActiveRequest,
): Promise<StaffUser> {
  const res = await invoke<IpcResponse<StaffUser>>("staff_set_cashier_active", {
    req: input,
  });
  return res.data;
}

export async function staffChangeCashierPin(
  input: StaffChangePinRequest,
): Promise<StaffUser> {
  const res = await invoke<IpcResponse<StaffUser>>("staff_change_cashier_pin", {
    req: input,
  });
  return res.data;
}

export async function reportGetProfitLoss(
  startDate: string,
  endDate: string,
): Promise<ProfitLossReport> {
  const res = await invoke<IpcResponse<ProfitLossReport>>("report_get_profit_loss", {
    req: { startDate, endDate },
  });
  return res.data;
}

export async function reportGetCashFlow(
  startDate: string,
  endDate: string,
): Promise<CashFlowReport> {
  const res = await invoke<IpcResponse<CashFlowReport>>("report_get_cash_flow", {
    req: { startDate, endDate },
  });
  return res.data;
}

export async function reportGetBalanceSheet(asOfDate: string): Promise<BalanceSheetReport> {
  const res = await invoke<IpcResponse<BalanceSheetReport>>("report_get_balance_sheet", {
    req: { asOfDate },
  });
  return res.data;
}

export async function reportExportCsv(
  input: ReportExportRequest,
): Promise<ReportExportResult> {
  const res = await invoke<IpcResponse<ReportExportResult>>("report_export_csv", {
    req: input,
  });
  return res.data;
}

export async function reportExportPdf(
  input: ReportPdfRequest,
): Promise<ReportPdfResult> {
  const res = await invoke<IpcResponse<ReportPdfResult>>("report_export_pdf", {
    req: input,
  });
  return res.data;
}

export async function storeGetProfile(): Promise<StoreProfile> {
  const res = await invoke<IpcResponse<StoreProfile>>("store_get_profile");
  return res.data;
}
