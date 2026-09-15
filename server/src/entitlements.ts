// Plan → entitlement mapping. Single source of truth for the gate matrix
// (ADR-031 D4): Free = 5 profiles, no premium flags; Pro = unlimited +
// sync/cli/cloud flags. Availability (does the build implement it yet?) is a
// separate desktop concern — the backend only reports entitlement.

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
    };
  }
  return {
    plan: "free",
    planVersion: PLAN_VERSION,
    profileCap: FREE_PROFILE_CAP,
    syncEnabled: false,
    cliEnabled: false,
    cloudEnabled: false,
  };
}

export function parsePlan(value: unknown): Plan | null {
  return value === "free" || value === "pro" ? value : null;
}
