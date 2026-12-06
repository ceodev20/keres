// Internal catalog. Users and the frontend see these SKUs only; providers are
// mapped in `keres_billing_products` / env, never exposed.

export type PlanSku = "plan_free" | "plan_pro" | "plan_agency";
export type PackSku = "pack_10k" | "pack_60k" | "pack_150k";
export type BillingSku = PlanSku | PackSku;

export interface CatalogProduct {
  sku: BillingSku;
  kind: "plan" | "pack";
  name: string;
  priceCents: number;
  currency: string;
  credits: number;
  period: "month" | "none";
  workspaceLimit: number;
  bonusPercent: number;
}

export const CATALOG: CatalogProduct[] = [
  { sku: "plan_free", kind: "plan", name: "Free", priceCents: 0, currency: "usd", credits: 0, period: "month", workspaceLimit: 1, bonusPercent: 0 },
  { sku: "plan_pro", kind: "plan", name: "Pro", priceCents: 2900, currency: "usd", credits: 10000, period: "month", workspaceLimit: 5, bonusPercent: 0 },
  { sku: "plan_agency", kind: "plan", name: "Agency", priceCents: 14900, currency: "usd", credits: 50000, period: "month", workspaceLimit: 20, bonusPercent: 0 },
  { sku: "pack_10k", kind: "pack", name: "10,000 credits", priceCents: 1000, currency: "usd", credits: 10000, period: "none", workspaceLimit: 1, bonusPercent: 0 },
  { sku: "pack_60k", kind: "pack", name: "60,000 credits", priceCents: 5000, currency: "usd", credits: 60000, period: "none", workspaceLimit: 1, bonusPercent: 20 },
  { sku: "pack_150k", kind: "pack", name: "150,000 credits", priceCents: 10000, currency: "usd", credits: 150000, period: "none", workspaceLimit: 1, bonusPercent: 50 },
];

export function isSku(value: unknown): value is BillingSku {
  return typeof value === "string" && CATALOG.some((entry) => entry.sku === value);
}

export function productFor(sku: BillingSku): CatalogProduct {
  return CATALOG.find((entry) => entry.sku === sku) ?? CATALOG[0];
}

export function isPlanSku(sku: BillingSku): sku is PlanSku {
  return sku.startsWith("plan_");
}

export function isPackSku(sku: BillingSku): sku is PackSku {
  return sku.startsWith("pack_");
}
