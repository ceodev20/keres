// Internal catalog. Users and the frontend see these SKUs only; providers are
// mapped in `keres_billing_products` / env, never exposed.
//
// Pricing v2: Free / Plus / Pro. Pro workspaces are unlimited (-1). Always-On
// is a single add-on priced per workspace; BYO servers are free and not sold.

export type PlanSku = "plan_free" | "plan_plus" | "plan_pro";
export type PackSku = "pack_10k";
export type AddonSku = "addon_always_on";
export type BillingSku = PlanSku | PackSku | AddonSku;

export interface CatalogProduct {
  sku: BillingSku;
  kind: "plan" | "pack" | "addon";
  name: string;
  priceCents: number;
  currency: string;
  credits: number;
  period: "month" | "none";
  /** -1 means unlimited (Pro). */
  workspaceLimit: number;
  bonusPercent: number;
  /** Managed Always-On workspaces included with the plan. */
  alwaysOnIncluded: number;
}

export const CATALOG: CatalogProduct[] = [
  {
    sku: "plan_free",
    kind: "plan",
    name: "Free",
    priceCents: 0,
    currency: "usd",
    credits: 0,
    period: "month",
    workspaceLimit: 1,
    bonusPercent: 0,
    alwaysOnIncluded: 0,
  },
  {
    sku: "plan_plus",
    kind: "plan",
    name: "Plus",
    priceCents: 1900,
    currency: "usd",
    credits: 10000,
    period: "month",
    workspaceLimit: 5,
    bonusPercent: 0,
    alwaysOnIncluded: 0,
  },
  {
    sku: "plan_pro",
    kind: "plan",
    name: "Pro",
    priceCents: 4900,
    currency: "usd",
    credits: 50000,
    period: "month",
    workspaceLimit: -1,
    bonusPercent: 0,
    alwaysOnIncluded: 1,
  },
  {
    sku: "pack_10k",
    kind: "pack",
    name: "10,000 credits",
    priceCents: 1000,
    currency: "usd",
    credits: 10000,
    period: "none",
    workspaceLimit: 1,
    bonusPercent: 0,
    alwaysOnIncluded: 0,
  },
  {
    sku: "addon_always_on",
    kind: "addon",
    name: "Always-On Workspace",
    priceCents: 1900,
    currency: "usd",
    credits: 0,
    period: "month",
    workspaceLimit: 1,
    bonusPercent: 0,
    alwaysOnIncluded: 1,
  },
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

export function isAddonSku(sku: BillingSku): sku is AddonSku {
  return sku === "addon_always_on";
}

export function isUnlimitedWorkspaces(limit: number): boolean {
  return limit < 0;
}
