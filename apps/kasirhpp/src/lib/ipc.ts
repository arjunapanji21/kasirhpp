// Typed invoke() wrappers over the Tauri IPC boundary (DESIGN.md §3.2).
// The frontend never runs SQL and never holds secrets; every call goes
// through these wrappers and returns the shared IpcResponse envelope.
import { invoke } from "@tauri-apps/api/core";
import type {
  ExpenseAccount,
  ExpenseTemplate,
  IpcResponse,
  LicenseStatus,
  OnboardingPayload,
  OnboardingStatus,
  OperationalExpense,
  OperationalExpenseInput,
  PriceHistoryEntry,
  ProductCategory,
  ProductRecipeInput,
  ProductWithHpp,
  PurchaseReceiptDetail,
  PurchaseReceiptInput,
  PurchaseReceiptSummary,
  RawMaterial,
  RawMaterialInput,
  SessionContext,
} from "../../../../packages/shared/src/index";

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

export async function licenseGetStatus(): Promise<LicenseStatus> {
  const res = await invoke<IpcResponse<LicenseStatus>>("license_get_status");
  return res.data;
}
