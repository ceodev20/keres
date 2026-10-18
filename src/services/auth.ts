import { invoke } from "@tauri-apps/api/core";

import type {
  AuthDevice,
  AuthStatus,
  BackendInfo,
  DisconnectAllReport,
  EntitlementInfo,
  GatedFeature,
  SignInLink,
} from "../types";

/** Current account state. Always succeeds locally — no account, no network needed. */
export function authStatus(): Promise<AuthStatus> {
  return invoke("auth_status");
}

/** Starts magic-link sign-in: emails the link, opens the portal, then poll `authPoll`. */
export function authSignIn(email?: string | null): Promise<SignInLink> {
  return invoke("auth_sign_in", { email: email ?? null });
}

/**
 * Polls a pending sign-in. Resolves true once the account is active;
 * rejects when the request expired or was rejected.
 */
export function authPoll(linkId: string): Promise<boolean> {
  return invoke("auth_poll", { linkId });
}

export function authSignOut(): Promise<void> {
  return invoke("auth_sign_out");
}

/**
 * Disconnects everything at once: the account session plus every
 * integration credential on this machine (Composio key, Koofr link, AI
 * provider keys). Best-effort sweep — check `failed`. Profiles, tasks,
 * recordings, and backups are never touched. Server-side grants (Composio
 * connections, the Koofr app password) stay valid at their providers until
 * revoked there.
 */
export function authDisconnectAll(): Promise<DisconnectAllReport> {
  return invoke("auth_disconnect_all");
}

export function authDevices(): Promise<AuthDevice[]> {
  return invoke("auth_devices");
}

/**
 * Pulls the authoritative device registry and merges standing locally.
 * Settings calls this when the account card opens so the owner sees
 * machines awaiting approval. Offline failure keeps the local view.
 */
export function authDevicesRefresh(): Promise<AuthDevice[]> {
  return invoke("auth_devices_refresh");
}

export function authRevokeDevice(deviceId: string): Promise<void> {
  return invoke("auth_device_revoke", { deviceId });
}

/**
 * Owner approval from this machine: approves (or denies with
 * `approved=false`) a pending device. The caller must itself be active —
 * enforced server-side, so a pending machine can never approve itself.
 */
export function authApproveDevice(deviceId: string, approved: boolean): Promise<void> {
  return invoke("auth_device_approve", { deviceId, approved });
}

/** Revalidates entitlements against the provider (explicit user action). */
export function authEntitlements(): Promise<EntitlementInfo> {
  return invoke("auth_entitlements");
}

/**
 * Premium gate: resolves true when entitled. Rejects with
 * ENTITLEMENT_REQUIRED (upgrade copy in the message) when not.
 */
export function authRequireFeature(feature: GatedFeature): Promise<boolean> {
  return invoke("auth_require_feature", { feature });
}

/** Which account server sign-in uses. Always succeeds locally. */
export function authBackend(): Promise<BackendInfo> {
  return invoke("auth_backend");
}

/**
 * Changes the account server at runtime (no restart, no rebuild).
 * Pass null (or blank) for local-only. Rejects on non-https addresses.
 */
export function authSetBackend(url: string | null): Promise<BackendInfo> {
  return invoke("auth_set_backend", { url });
}

/**
 * This machine's anonymous install identity (ADR-042): the random install
 * id plus the last successful heartbeat, for matching the machine to its
 * operator-console row. Always succeeds locally.
 */
export function authTelemetry(): Promise<{ installId: string; lastBeatMs: number }> {
  return invoke("auth_telemetry");
}

/**
 * Forces an install heartbeat now (ADR-041 D2f): after upgrading, the
 * beat is what learns the ban cleared server-side. Best-effort — outcome
 * lands in the next status read, never in an error surface.
 */
export function authBeatNow(): Promise<void> {
  return invoke("auth_beat_now");
}

/** Starts a Pro checkout for the signed-in account. Returns the payment URL to open. */
export function authCheckout(): Promise<{ url: string }> {
  return invoke("auth_checkout");
}

export interface ClaimOutcome {
  activated: boolean;
  /** ACTIVATED | ALREADY_ACTIVE | NOT_PRO | NEEDS_APPROVAL */
  code: string;
}

/**
 * Links a dead-end purchase (paid restore): asks the server to activate
 * this pending device when the account is Pro and no active device exists
 * to approve it. Never throws for explicit verdicts (NOT_PRO,
 * NEEDS_APPROVAL ride inside the outcome); transport failures reject and
 * the caller treats them as "try again".
 */
export function authClaimPurchase(): Promise<ClaimOutcome> {
  return invoke("auth_claim_purchase");
}
