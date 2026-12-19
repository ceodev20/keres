// Supabase REST boundary (service role, server-side only).
// The Worker is the backend boundary: it verifies Supabase JWTs, reads the
// service-data tables from migration 0001, and never exposes the service key
// or workspace data to clients.

import type { BackendDevice, BackendEntitlement, Env, Plan } from "./types.js";
import { isCloudPack, limitsFor } from "./cloud/packs.js";
import { entitlementForPlan, parsePlan } from "./entitlements.js";
import type {
  ActivateOutcome,
  ApproveOutcome,
  DeviceInput,
  DeviceRegistry,
  DeviceStatus,
  RegistryDevice,
} from "./devices.js";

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
    // ADR-038 D1: Free = 3 profiles with the CLI included.
    body: JSON.stringify({
      account_id: accountId,
      plan: "free",
      plan_version: 1,
      profile_cap: 3,
      sync_enabled: false,
      cli_enabled: true,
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
    `${restBase(env)}/keres_entitlements?account_id=eq.${encodeURIComponent(accountId)}&select=*`,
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
    addon_always_on_active?: boolean | null;
    addon_always_on_quantity?: number | null;
    addon_always_on_period_end_ms?: number | null;
    always_on_included?: number | null;
    always_on_slots?: number | null;
    pro_expires_at_ms?: number | null;
    cloud_pack?: string | null;
    addon_compute_quantity?: number | null;
    addon_storage_active?: boolean | null;
    addon_storage_quantity?: number | null;
    addon_compute_once_minutes?: number | null;
    addon_storage_once_until_ms?: number | null;
    addon_once_expires_at_ms?: number | null;
    cloud_period_start_ms?: number | null;
    cloud_period_end_ms?: number | null;
  }>;
  const row = rows[0];
  if (!row) return null;
  const expiresAtMs = Number(row.pro_expires_at_ms) || 0;
  const plan: Plan = parsePlan(row.plan) ?? "free";
  // Operator grant window (migration 0008): past the window the lease
  // reads Free — no cron, evaluated on every read. The row itself is
  // left for the console (and the next grant) to see.
  if (plan !== "free" && expiresAtMs > 0 && Date.now() >= expiresAtMs) {
    return { ...entitlementForPlan("free"), planVersion: row.plan_version, proExpiresAtMs: 0 };
  }
  const base = entitlementForPlan(plan);
  const cloudPack = isCloudPack(row.cloud_pack) ? row.cloud_pack : (base.cloudPack ?? "balanced");
  const addonComputeQuantity = Math.max(0, Number(row.addon_compute_quantity) || 0);
  const addonStorageQuantity = Math.max(
    Number(row.addon_storage_quantity) || 0,
    row.addon_storage_active ? 1 : 0,
  );
  const addonStorageActive = addonStorageQuantity > 0;
  const now = Date.now();
  const addonOnceExpiresAtMs = Number(row.addon_once_expires_at_ms) || 0;
  const onceValid = addonOnceExpiresAtMs > now;
  const addonComputeOnceMinutes = onceValid
    ? Math.max(0, Number(row.addon_compute_once_minutes) || 0)
    : 0;
  const addonStorageOnceUntilMs = Number(row.addon_storage_once_until_ms) || 0;
  const addonStorageOnceActive = addonStorageOnceUntilMs > now;
  const limits = limitsFor(
    cloudPack,
    addonComputeQuantity,
    addonStorageQuantity,
    addonComputeOnceMinutes,
    addonStorageOnceActive,
  );
  const alwaysOnIncluded = Math.max(
    0,
    Number(row.always_on_included) || (plan === "pro" ? 1 : 0),
  );
  const addonAlwaysOnQuantity = Math.max(
    0,
    Number(row.addon_always_on_quantity) || (row.addon_always_on_active === true ? 1 : 0),
  );
  const alwaysOnSlots = Math.max(
    alwaysOnIncluded + addonAlwaysOnQuantity,
    Number(row.always_on_slots) || 0,
  );
  return {
    ...base,
    planVersion: row.plan_version,
    profileCap: row.profile_cap,
    syncEnabled: row.sync_enabled,
    cliEnabled: row.cli_enabled,
    cloudEnabled: row.cloud_enabled,
    alwaysOnIncluded,
    addonAlwaysOnQuantity,
    alwaysOnSlots,
    alwaysOnActive: alwaysOnSlots > 0,
    addonAlwaysOnPeriodEndMs: Number(row.addon_always_on_period_end_ms) || 0,
    cloudPack,
    addonComputeQuantity,
    addonStorageActive,
    addonStorageQuantity,
    addonComputeOnceMinutes,
    addonStorageOnceUntilMs,
    addonOnceExpiresAtMs,
    cloudPeriodStartMs: Number(row.cloud_period_start_ms) || 0,
    cloudPeriodEndMs: Number(row.cloud_period_end_ms) || 0,
    computeMinutesLimit: limits.computeMinutes,
    volumeGb: limits.volumeGb,
    cloudFilesQuotaBytes: limits.cloudFilesBytes,
    proExpiresAtMs: plan === "pro" ? expiresAtMs : 0,
  };
}

export async function updateCloudPack(
  env: Env,
  accountId: string,
  pack: "efficient" | "balanced" | "power",
): Promise<BackendEntitlement | null> {
  if (!configured(env)) return null;
  const current = await fetchEntitlement(env, accountId);
  if (!current) return null;
  const limits = limitsFor(
    pack,
    current.addonComputeQuantity ?? 0,
    current.addonStorageQuantity ?? (current.addonStorageActive ? 1 : 0),
    current.addonComputeOnceMinutes ?? 0,
    (current.addonStorageOnceUntilMs ?? 0) > Date.now(),
  );
  const res = await fetch(
    `${restBase(env)}/keres_entitlements?account_id=eq.${encodeURIComponent(accountId)}`,
    {
      method: "PATCH",
      headers: serviceHeaders(env),
      body: JSON.stringify({
        cloud_pack: pack,
        compute_minutes_limit: limits.computeMinutes,
        volume_gb: limits.volumeGb,
        cloud_files_quota_bytes: limits.cloudFilesBytes,
        updated_at_ms: Date.now(),
      }),
    },
  );
  if (!res.ok) return null;
  return fetchEntitlement(env, accountId);
}

export async function listDevices(
  env: Env,
  accountId: string,
  thisDeviceId: string,
): Promise<BackendDevice[] | null> {
  const registry = new SupabaseDeviceRegistry(env);
  const rows = await registry.list(accountId);
  return rows.map((row) => ({
    deviceId: row.deviceId,
    name: row.name,
    platform: row.platform,
    revoked: row.revoked,
    lastSeenMs: row.lastSeenMs,
    isThisDevice: row.deviceId === thisDeviceId,
    status: row.status,
    client: row.client,
    lastCountry: row.lastCountry,
    appVersion: row.appVersion,
    signInCount: row.signInCount,
    registeredAtMs: row.registeredAtMs,
  }));
}

type DeviceRow = {
  device_id: string;
  account_id: string;
  name: string;
  platform: string;
  registered_at_ms: number;
  last_seen_ms: number;
  revoked: boolean;
  status: string;
  approved_by_device: string | null;
  client: string;
  last_country: string;
  app_version: string;
  sign_in_count: number;
};

function toRegistry(row: DeviceRow): RegistryDevice {
  const status: DeviceStatus =
    row.status === "pending" || row.status === "revoked" ? row.status : "active";
  return {
    accountId: row.account_id,
    deviceId: row.device_id,
    name: row.name,
    platform: row.platform,
    client: row.client ?? "",
    status,
    approvedByDevice: row.approved_by_device,
    registeredAtMs: row.registered_at_ms,
    lastSeenMs: row.last_seen_ms,
    lastCountry: row.last_country ?? "",
    revoked: row.revoked || status === "revoked",
    appVersion: row.app_version ?? "",
    signInCount: row.sign_in_count ?? 0,
  };
}

const DEVICE_SELECT =
  "device_id,account_id,name,platform,registered_at_ms,last_seen_ms,revoked,status,approved_by_device,client,last_country,app_version,sign_in_count";

/** Best-effort IDs-only audit insert. Failures are swallowed: audit must
 * never break the request it observes. */
async function recordAudit(
  env: Env,
  accountId: string,
  event: string,
  deviceId: string,
  atMs: number,
): Promise<void> {
  try {
    await fetch(`${restBase(env)}/keres_security_audit`, {
      method: "POST",
      headers: serviceHeaders(env),
      body: JSON.stringify({
        account_id: accountId,
        event,
        device_id: deviceId,
        at_ms: atMs,
      }),
    });
  } catch {
    // Audit is observability, not control flow.
  }
}

/**
 * Production device registry (Supabase REST, migration 0003 columns).
 * Mirrors MemoryDeviceRegistry semantics exactly: email-proofed devices go
 * active immediately (ADR-040 D8), re-registration never escalates standing,
 * approval requires an active caller on the same account.
 */
export class SupabaseDeviceRegistry implements DeviceRegistry {
  constructor(private env: Env) {}

  private async rows(accountId: string, deviceId?: string): Promise<DeviceRow[]> {
    let url =
      `${restBase(this.env)}/keres_devices?account_id=eq.${encodeURIComponent(accountId)}` +
      `&select=${DEVICE_SELECT}`;
    if (deviceId) url += `&device_id=eq.${encodeURIComponent(deviceId)}`;
    const res = await fetch(url, { headers: serviceHeaders(this.env) });
    if (!res.ok) return [];
    return (await res.json()) as DeviceRow[];
  }

  async register(accountId: string, input: DeviceInput, nowMs: number): Promise<RegistryDevice> {
    const existing = await this.rows(accountId, input.deviceId);
    if (existing.length > 0) {
      const row = existing[0];
      // Refresh descriptors, never standing (see memory implementation).
      await fetch(
        `${restBase(this.env)}/keres_devices?device_id=eq.${encodeURIComponent(input.deviceId)}`,
        {
          method: "PATCH",
          headers: serviceHeaders(this.env),
          body: JSON.stringify({
            name: input.name || row.name,
            platform: input.platform || row.platform,
            client: input.client || row.client,
            app_version: input.appVersion || row.app_version,
          }),
        },
      );
      return toRegistry({ ...row, name: input.name || row.name });
    }
    // Email proof bootstraps trust (ADR-040 D8): every completing device is
    // the owner — active immediately, first or tenth. No approval queue.
    const status: DeviceStatus = "active";
    const payload = {
      device_id: input.deviceId,
      account_id: accountId,
      name: input.name,
      platform: input.platform,
      registered_at_ms: nowMs,
      last_seen_ms: nowMs,
      revoked: false,
      status,
      approved_by_device: input.deviceId,
      client: input.client,
      last_country: "",
      app_version: input.appVersion,
      sign_in_count: 0,
    };
    let inserted = false;
    try {
      const res = await fetch(`${restBase(this.env)}/keres_devices`, {
        method: "POST",
        headers: { ...serviceHeaders(this.env), Prefer: "resolution=ignore-duplicates" },
        body: JSON.stringify(payload),
      });
      inserted = res.ok;
      if (!res.ok) {
        // Loud, IDs-only: a failing device write used to masquerade as a
        // healthy registration (phantom row + audit every call). Never again.
        console.error(`device register insert failed: HTTP ${res.status} (device_id hidden)`);
      }
    } catch (err) {
      console.error(
        `device register insert threw: ${err instanceof Error ? err.message : "unknown"}`,
      );
    }
    // A lost race (two devices at once) resolves to the row standing: the
    // duplicate insert is ignored.
    const created = await this.rows(accountId, input.deviceId);
    const row = created.length > 0 ? created[0] : ({ ...payload, status } as DeviceRow);
    // Exactly one lifecycle event per device per account: audit only when
    // THIS call created the row (its registered stamp is fresh). Re-reports
    // refresh descriptors silently, heartbeats never audit, and a failed
    // insert audits nothing — the error above is the signal, not the audit.
    if (inserted && created.length > 0 && created[0].registered_at_ms >= nowMs - 5000) {
      await recordAudit(this.env, accountId, "device.auto_approved", input.deviceId, nowMs);
    }
    return toRegistry(row);
  }

  async get(accountId: string, deviceId: string): Promise<RegistryDevice | null> {
    const found = await this.rows(accountId, deviceId);
    return found.length > 0 ? toRegistry(found[0]) : null;
  }

  async list(accountId: string): Promise<RegistryDevice[]> {
    const found = await this.rows(accountId);
    return found.sort((a, b) => b.last_seen_ms - a.last_seen_ms).map(toRegistry);
  }

  async approve(
    accountId: string,
    targetDeviceId: string,
    approverDeviceId: string,
    approved: boolean,
    nowMs: number,
  ): Promise<ApproveOutcome> {
    const approver = await this.get(accountId, approverDeviceId);
    if (!approver || approver.status !== "active") {
      return { ok: false, reason: "caller-not-active" };
    }
    const target = await this.get(accountId, targetDeviceId);
    if (!target) return { ok: false, reason: "unknown-device" };
    if (target.deviceId !== approverDeviceId) {
      const status: DeviceStatus = approved ? "active" : "revoked";
      await fetch(
        `${restBase(this.env)}/keres_devices?device_id=eq.${encodeURIComponent(targetDeviceId)}`,
        {
          method: "PATCH",
          headers: serviceHeaders(this.env),
          body: JSON.stringify({
            status,
            revoked: !approved,
            approved_by_device: approved ? approverDeviceId : target.approvedByDevice,
            last_seen_ms: nowMs,
          }),
        },
      );
      await recordAudit(
        this.env,
        accountId,
        approved ? "device.approved" : "device.denied",
        targetDeviceId,
        nowMs,
      );
      return {
        ok: true,
        device: { ...target, status, revoked: !approved, lastSeenMs: nowMs },
      };
    }
    return { ok: true, device: target };
  }

  async revoke(accountId: string, deviceId: string, nowMs: number): Promise<boolean> {
    const target = await this.get(accountId, deviceId);
    if (!target) return false;
    await fetch(
      `${restBase(this.env)}/keres_devices?device_id=eq.${encodeURIComponent(deviceId)}`,
      {
        method: "PATCH",
        headers: serviceHeaders(this.env),
        body: JSON.stringify({ status: "revoked", revoked: true, last_seen_ms: nowMs }),
      },
    );
    await recordAudit(this.env, accountId, "device.revoked", deviceId, nowMs);
    return true;
  }

  async activatePurchaser(
    accountId: string,
    deviceId: string,
    nowMs: number,
  ): Promise<ActivateOutcome> {
    const target = await this.get(accountId, deviceId);
    if (!target) return { ok: false, reason: "unknown-device" };
    if (target.status === "revoked" || target.revoked) return { ok: false, reason: "revoked" };
    if (target.status === "active") return { ok: true, device: target };
    await fetch(
      `${restBase(this.env)}/keres_devices?device_id=eq.${encodeURIComponent(deviceId)}`,
      {
        method: "PATCH",
        headers: serviceHeaders(this.env),
        body: JSON.stringify({
          status: "active",
          revoked: false,
          approved_by_device: deviceId,
          last_seen_ms: nowMs,
        }),
      },
    );
    await recordAudit(this.env, accountId, "device.auto_approved_purchase", deviceId, nowMs);
    return {
      ok: true,
      device: {
        ...target,
        status: "active",
        revoked: false,
        approvedByDevice: deviceId,
        lastSeenMs: nowMs,
      },
    };
  }

  async heartbeat(
    accountId: string,
    deviceId: string,
    country: string,
    nowMs: number,
  ): Promise<void> {
    const body: Record<string, unknown> = { last_seen_ms: nowMs };
    if (country) body.last_country = country;
    await fetch(
      `${restBase(this.env)}/keres_devices?account_id=eq.${encodeURIComponent(accountId)}` +
        `&device_id=eq.${encodeURIComponent(deviceId)}`,
      { method: "PATCH", headers: serviceHeaders(this.env), body: JSON.stringify(body) },
    );
  }

  async noteSignIn(
    accountId: string,
    deviceId: string,
    country: string,
    nowMs: number,
  ): Promise<void> {
    // Read-modify-write on a per-device counter. Sign-ins are rare per
    // machine (one per session start), so a lost increment under true
    // concurrency is acceptable — presence (last_seen) never races.
    const found = await this.rows(accountId, deviceId);
    const current = found.length > 0 ? (found[0].sign_in_count ?? 0) : 0;
    const body: Record<string, unknown> = {
      last_seen_ms: nowMs,
      sign_in_count: current + 1,
    };
    if (country) body.last_country = country;
    await fetch(
      `${restBase(this.env)}/keres_devices?account_id=eq.${encodeURIComponent(accountId)}` +
        `&device_id=eq.${encodeURIComponent(deviceId)}`,
      { method: "PATCH", headers: serviceHeaders(this.env), body: JSON.stringify(body) },
    );
  }
}
