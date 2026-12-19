// Plan → entitlement mapping. Single source of truth for the gate matrix.
// Free = 3 profiles, CLI included, no premium flags; Plus/Pro = unlimited
// profiles + sync/cli/cloud. Pro includes one managed Always-On slot; extra
// slots are added from the add-on quantity.

import { CLOUD_PACKS, PLAN_CLOUD_FILES_BYTES } from "./cloud/packs.js";
import { FREE_PROFILE_CAP } from "./security.js";
import type { BackendEntitlement, Plan } from "./types.js";

export const PLAN_VERSION = 2;

function paid(plan: "plus" | "pro"): BackendEntitlement {
  const alwaysOnIncluded = plan === "pro" ? 1 : 0;
  return {
    plan,
    planVersion: PLAN_VERSION,
    profileCap: null,
    syncEnabled: true,
    cliEnabled: true,
    cloudEnabled: true,
    alwaysOnActive: alwaysOnIncluded > 0,
    alwaysOnIncluded,
    addonAlwaysOnQuantity: 0,
    alwaysOnSlots: alwaysOnIncluded,
    cloudPack: "balanced",
    computeMinutesLimit: CLOUD_PACKS.balanced.computeMinutes,
    volumeGb: CLOUD_PACKS.balanced.volumeGb,
    cloudFilesQuotaBytes: PLAN_CLOUD_FILES_BYTES,
    addonComputeQuantity: 0,
    addonStorageActive: false,
    addonStorageQuantity: 0,
    cloudPeriodStartMs: 0,
    cloudPeriodEndMs: 0,
  };
}

export function entitlementForPlan(plan: Plan): BackendEntitlement {
  if (plan === "plus") return paid("plus");
  if (plan === "pro") return paid("pro");
  return {
    plan: "free",
    planVersion: PLAN_VERSION,
    profileCap: FREE_PROFILE_CAP,
    syncEnabled: false,
    // ADR-038 D1: the CLI is free. The gate stays structurally in place.
    cliEnabled: true,
    cloudEnabled: false,
    alwaysOnIncluded: 0,
    addonAlwaysOnQuantity: 0,
    alwaysOnSlots: 0,
  };
}

/** Apply a purchased Always-On add-on quantity on top of the plan slots. */
export function withAlwaysOnSlots(
  entitlement: BackendEntitlement,
  addonQuantity: number,
): BackendEntitlement {
  const quantity = Math.max(0, Math.floor(Number(addonQuantity) || 0));
  const included = Math.max(0, Math.floor(Number(entitlement.alwaysOnIncluded) || 0));
  return {
    ...entitlement,
    addonAlwaysOnQuantity: quantity,
    alwaysOnActive: entitlement.alwaysOnActive === true || quantity > 0,
    alwaysOnSlots: included + quantity,
  };
}

export function parsePlan(value: unknown): Plan | null {
  return value === "free" || value === "plus" || value === "pro" ? value : null;
}
