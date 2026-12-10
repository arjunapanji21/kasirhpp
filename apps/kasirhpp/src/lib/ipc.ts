// Typed invoke() wrappers over the Tauri IPC boundary (DESIGN.md §3.2).
// The frontend never runs SQL and never holds secrets; every call goes
// through these wrappers and returns the shared IpcResponse envelope.
import { invoke } from "@tauri-apps/api/core";
import type {
  IpcResponse,
  LicenseStatus,
  OnboardingPayload,
  OnboardingStatus,
  ProductCategory,
  ProductRecipeInput,
  ProductWithHpp,
  RawMaterial,
  RawMaterialInput,
  SessionContext,
} from "../../../../packages/shared/src/index";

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
