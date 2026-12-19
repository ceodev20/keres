import { invoke } from "@tauri-apps/api/core";

export interface BillingProduct {
  sku: string;
  kind: "plan" | "pack" | "addon";
  name: string;
  priceCents: number;
  currency: string;
  credits: number;
  period: string;
  workspaceLimit: number;
  bonusPercent: number;
  alwaysOnIncluded?: number;
}

export interface BillingCatalog {
  provider: string;
  configured: boolean;
  products: BillingProduct[];
}

export interface BillingSummary {
  plan: {
    sku: "plan_free" | "plan_plus" | "plan_pro";
    status: string;
    periodEndMs: number;
    workspaceLimit: number;
  };
  credits: {
    balance: number;
    reserved: number;
    lots?: Array<{
      lotId: string;
      sourceKind: string;
      creditsRemaining: number;
      expiresAtMs: number;
      revokedAtMs?: number;
    }>;
  };
}

export async function getBillingCatalog(): Promise<BillingCatalog> {
  return invoke<BillingCatalog>("billing_catalog");
}

export async function getBillingSummary(orgId: string): Promise<BillingSummary> {
  return invoke<BillingSummary>("billing_summary", { orgId });
}

export async function startBillingCheckout(
  sku: string,
  quantity: number,
  orgId?: string,
): Promise<string> {
  const result = await invoke<{ url: string }>("billing_checkout", {
    sku,
    quantity,
    orgId: orgId ?? null,
  });
  return result.url;
}
