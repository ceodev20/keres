// Supabase REST boundary (service role, server-side only).
// The Worker is the backend boundary: it verifies Supabase JWTs, reads the
// service-data tables from migration 0001, and never exposes the service key
// or workspace data to clients.

import type { BackendDevice, BackendEntitlement, Env, Plan } from "./types.js";
import { entitlementForPlan, parsePlan } from "./entitlements.js";

function serviceHeaders(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
  };
}

function restBase(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}

export function configured(env: Env): boolean {
  return Boolean(env.SUPABASE_URL && env.SUPABASE_SERVICE_ROLE_KEY);
}

/**
 * First-sign-in provisioning: a verified Supabase user gains their Keres
 * service identity (account row + default Free entitlement) exactly once.
 * Webhooks and entitlement reads never create identities — only this does,
 * and only after email proof. Safe to call on every callback (upsert).
 */
export async function ensureAccount(
  env: Env,
  accountId: string,
  displayLabel: string,
): Promise<boolean> {
  if (!configured(env)) return false;
  const headers = serviceHeaders(env);
  const now = Date.now();
  // Check-first (not blind upsert) so repeat sign-ins never rewrite the
  // original creation timestamp or an in-flight Pro entitlement.
  const existing = await fetch(
    `${restBase(env)}/keres_accounts?id=eq.${encodeURIComponent(accountId)}&select=id`,
    { headers },
  );
  if (!existing.ok) return false;
  const rows = (await existing.json()) as Array<{ id: string }>;
  if (rows.length > 0) return true;
  const acct = await fetch(`${restBase(env)}/keres_accounts`, {
    method: "POST",
    headers,
    body: JSON.stringify({ id: accountId, display_label: displayLabel, created_at_ms: now }),
  });
  if (!acct.ok && acct.status !== 409) return false;
  const existingEnt = await fetch(
    `${restBase(env)}/keres_entitlements?account_id=eq.${encodeURIComponent(accountId)}&select=account_id`,
    { headers },
  );
  if (!existingEnt.ok) return false;
  const entRows = (await existingEnt.json()) as Array<{ account_id: string }>;
  if (entRows.length > 0) return true; // Pro (or Free) row stands — never touch it here.
  const ent = await fetch(`${restBase(env)}/keres_entitlements`, {
    method: "POST",
    headers,
    body: JSON.stringify({
      account_id: accountId,
      plan: "free",
      plan_version: 1,
      profile_cap: 5,
      sync_enabled: false,
      cli_enabled: false,
      cloud_enabled: false,
      updated_at_ms: now,
    }),
  });
  return ent.ok || ent.status === 409;
}

export async function fetchEntitlement(
  env: Env,
  accountId: string,
): Promise<BackendEntitlement | null> {
  if (!configured(env)) return null;
  const res = await fetch(
    `${restBase(env)}/keres_entitlements?account_id=eq.${encodeURIComponent(accountId)}&select=plan,plan_version,profile_cap,sync_enabled,cli_enabled,cloud_enabled`,
    { headers: serviceHeaders(env) },
  );
  if (!res.ok) return null;
  const rows = (await res.json()) as Array<{
    plan: string;
    plan_version: number;
    profile_cap: number | null;
    sync_enabled: boolean;
    cli_enabled: boolean;
    cloud_enabled: boolean;
  }>;
  const row = rows[0];
  if (!row) return null;
  const plan: Plan = parsePlan(row.plan) ?? "free";
  const base = entitlementForPlan(plan);
  return {
    ...base,
    planVersion: row.plan_version,
    profileCap: row.profile_cap,
    syncEnabled: row.sync_enabled,
    cliEnabled: row.cli_enabled,
    cloudEnabled: row.cloud_enabled,
  };
}

export async function listDevices(
  env: Env,
  accountId: string,
  thisDeviceId: string,
): Promise<BackendDevice[] | null> {
  if (!configured(env)) return null;
  const res = await fetch(
    `${restBase(env)}/keres_devices?account_id=eq.${encodeURIComponent(accountId)}&select=device_id,name,platform,revoked,last_seen_ms&order=last_seen_ms.desc`,
    { headers: serviceHeaders(env) },
  );
  if (!res.ok) return null;
  const rows = (await res.json()) as Array<{
    device_id: string;
    name: string;
    platform: string;
    revoked: boolean;
    last_seen_ms: number;
  }>;
  return rows.map((row) => ({
    deviceId: row.device_id,
    name: row.name,
    platform: row.platform,
    revoked: row.revoked,
    lastSeenMs: row.last_seen_ms,
    isThisDevice: row.device_id === thisDeviceId,
  }));
}
