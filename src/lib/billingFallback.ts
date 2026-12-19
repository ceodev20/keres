import type { BillingCatalog } from "../services/billing";

/**
 * Last-known public catalog used when the live catalog cannot load (offline,
 * signed-out local install, server unreachable). Mirrors the server catalog;
 * checkout remains server-authoritative.
 */
export const FALLBACK_BILLING_CATALOG: BillingCatalog = {
  provider: "offline",
  configured: false,
  products: [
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
  ],
};
