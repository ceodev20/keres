import { invoke } from "@tauri-apps/api/core";

import type {
  AuthConfig,
  ConnectedAccount,
  ExecuteToolResult,
  IntegrationsStatus,
  IntegrationTool,
  LinkSession,
  ServiceLink,
  ToolkitAuth,
  ToolkitInfo,
  TrialStatus,
} from "../types";

/**
 * Where the project API key lives. Verified against Composio's own site
 * navigation (dashboard login → Platform → project → Settings → API Keys);
 * the in-app steps name that path so the button is a shortcut, not a maze.
 */
export const COMPOSIO_KEY_PAGE_URL = "https://dashboard.composio.dev/login";

/** Connection status: key presence + health probe. Never key material. */
export function integrationsStatus(): Promise<IntegrationsStatus> {
  return invoke("integrations_status");
}

/** Free-trial meter (ADR-039): local reads only, no network. */
export function integrationsTrial(): Promise<TrialStatus> {
  return invoke("integrations_trial");
}

/** Stores the Composio API key in the OS keyring. Travels over IPC once. */
export function setIntegrationsKey(apiKey: string): Promise<void> {
  return invoke("integrations_set_key", { apiKey });
}

export function clearIntegrationsKey(): Promise<void> {
  return invoke("integrations_clear_key");
}

/** Lightweight reachability probe; returns the connected-account count. */
export function testIntegrations(): Promise<number> {
  return invoke("integrations_test");
}

export function listToolkits(): Promise<ToolkitInfo[]> {
  return invoke("integrations_toolkits");
}

export function listIntegrationTools(
  toolkit?: string | null,
  limit = 100,
): Promise<IntegrationTool[]> {
  return invoke("integrations_tools", { toolkit: toolkit ?? null, limit });
}

export function listAccounts(): Promise<ConnectedAccount[]> {
  return invoke("integrations_accounts");
}

/**
 * Starts a hosted Connect Link flow. Open `redirectUrl` in a browser; the
 * account appears under `listAccounts` once the user authorizes.
 */
export function connectAccount(authConfigId: string): Promise<LinkSession> {
  return invoke("integrations_connect", { authConfigId });
}

/** Sign-in methods for a service (OAuth-first discovery). */
export function listAuthConfigs(toolkit?: string | null): Promise<AuthConfig[]> {
  return invoke("integrations_auth_configs", { toolkit: toolkit ?? null });
}

/**
 * One-click OAuth connect for a service: resolves the default sign-in
 * method and starts the hosted flow. Open `redirectUrl`, then refresh the
 * account list for the ACTIVE account.
 */
export function connectService(toolkit: string): Promise<ServiceLink> {
  return invoke("integrations_connect_service", { toolkit });
}

/** How a service signs in (managed OAuth vs pasted credential + fields). */
export function getToolkitAuth(toolkit: string): Promise<ToolkitAuth> {
  return invoke("integrations_toolkit_auth", { toolkit });
}

/**
 * Connects a credential-scheme service (API key, bearer, Basic). Values
 * travel over IPC once into Composio and are never stored locally —
 * clear them from UI state as soon as the call settles.
 */
export function connectServiceWithKey(
  toolkit: string,
  mode: string,
  fields: Array<{ name: string; value: string }>,
): Promise<ConnectedAccount> {
  return invoke("integrations_connect_with_key", { toolkit, mode, fields });
}

export function disconnectAccount(accountId: string): Promise<void> {
  return invoke("integrations_disconnect", { accountId });
}

export function setAccountEnabled(accountId: string, enabled: boolean): Promise<void> {
  return invoke("integrations_set_account_enabled", { accountId, enabled });
}

/** Manual "test action" invocation (bounded preview back, never full dump). */
export function executeIntegrationTool(
  toolSlug: string,
  args: Record<string, unknown>,
  connectedAccountId?: string | null,
): Promise<ExecuteToolResult> {
  return invoke("integrations_execute_tool", {
    request: {
      toolSlug,
      arguments: args,
      connectedAccountId: connectedAccountId ?? null,
    },
  });
}

/** Stored integration transport preference (ADR-072). */
export function getIntegrationMode(): Promise<"auto" | "managed" | "byo"> {
  return invoke("integrations_mode");
}

/** Switch between Keres-managed integrations and a BYO Composio key. */
export function setIntegrationMode(mode: "auto" | "managed" | "byo"): Promise<void> {
  return invoke("integrations_set_mode", { mode });
}
