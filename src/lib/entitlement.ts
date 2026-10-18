import { useAuthStore } from "../stores/authStore";
import { useUpgradeStore } from "../stores/upgradeStore";
import { toKeresError } from "./errors";

/**
 * UI-side plan gating (ADR-038 D3). The backend always enforces; the UI only
 * decides what to show. Unknown plan (status not loaded yet) means ALLOW —
 * gating on a guess would lock out Pro users on slow loads, while the
 * backend refuses for real.
 */
export function useIsKnownFree(): boolean {
  return useAuthStore((state) => state.status?.plan === "free");
}

export function useIsPro(): boolean {
  return useAuthStore((state) => state.status?.plan === "pro");
}

/**
 * Backend-refusal translator (ADR-038 D4). The instant pre-gate only fires
 * when the plan is KNOWN-free; every other state (signed out, status still
 * loading, stale snapshot) reaches the backend, which refuses with
 * ENTITLEMENT_REQUIRED. Showing that as a raw error line would be a dead
 * end — translate it into the single upgrade moment instead. Returns true
 * when it handled the error (callers must not also render it).
 */
export function openUpgradeForEntitlement(cause: unknown, feature: string): boolean {
  if (toKeresError(cause).code === "ENTITLEMENT_REQUIRED") {
    useUpgradeStore.getState().open(feature);
    return true;
  }
  return false;
}
