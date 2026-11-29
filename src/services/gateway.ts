import { invoke } from "@tauri-apps/api/core";

import type { GatewayStatus, GatewayUpdates } from "../types";

export function getGatewayStatus(): Promise<GatewayStatus> {
  return invoke("gateway_status");
}

export function configureGateway(updates: GatewayUpdates): Promise<GatewayStatus> {
  return invoke("gateway_configure", { updates });
}

export function rotateGatewayToken(): Promise<void> {
  return invoke("gateway_rotate_token");
}

/** Explicit user action only; the token is shown for copy-paste into clients. */
export function revealGatewayToken(): Promise<string> {
  return invoke("gateway_reveal_token");
}

/** Developer-access disclosure controls (ADR-070). Either field may be
 * sent independently; the backend applies only what is present. */
export function configureDevAccess(updates: {
  showEndpoints?: boolean;
  developerMode?: boolean;
}): Promise<void> {
  return invoke("dev_access_configure", updates);
}
