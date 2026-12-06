// Plan → entitlement mapping. Single source of truth for the gate matrix
// (ADR-031 D4, amended by ADR-038 D1): Free = 3 profiles, CLI included, no
// other premium flags; Pro = unlimited + sync/cli/cloud flags. Availability
// (does the build implement it yet?) is a separate desktop concern — the
// backend only reports entitlement.

import { CLOUD_PACKS, PLAN_CLOUD_FILES_BYTES } from "./cloud/packs.js";
import { FREE_PROFILE_CAP } from "./security.js";
import type { BackendEntitlement, Plan } from "./types.js";

export const PLAN_VERSION = 1;

export function entitlementForPlan(plan: Plan): BackendEntitlement {
  if (plan === "pro") {
    return {
      plan: "pro",
      planVersion: PLAN_VERSION,
      profileCap: null,
      syncEnabled: true,
      cliEnabled: true,
      cloudEnabled: true,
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
  return {
    plan: "free",
    planVersion: PLAN_VERSION,
    profileCap: FREE_PROFILE_CAP,
    syncEnabled: false,
    // ADR-038 D1: the CLI is free. The gate stays structurally in place.
    cliEnabled: true,
    cloudEnabled: false,
  };
}

export function parsePlan(value: unknown): Plan | null {
  return value === "free" || value === "pro" ? value : null;
}
