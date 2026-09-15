import { invoke } from "@tauri-apps/api/core";

import type {
  AuthDevice,
  AuthStatus,
  BackendInfo,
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

export function authDevices(): Promise<AuthDevice[]> {
  return invoke("auth_devices");
}

export function authRevokeDevice(deviceId: string): Promise<void> {
  return invoke("auth_device_revoke", { deviceId });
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

/** Starts a Pro checkout for the signed-in account. Returns the payment URL to open. */
export function authCheckout(): Promise<{ url: string }> {
  return invoke("auth_checkout");
}
