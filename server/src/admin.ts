// Operator console backend (ADR-041 admin portal).
//
// Narrow by design: account lookup, device inspection + revoke, suspend /
// unsuspend, audit tail. No bulk actions, no plan editing (billing owns
// plans via webhooks  -  manual flips would desync Lemon Squeezy), no data
// export (the backend holds no workspace data to export).
//
// Access: a single operator key (`ADMIN_API_KEY` env secret) sent as
// `X-Admin-Key`. Missing env fails closed (admin disabled, never open).
// Every mutation writes an IDs-only audit row. Multi-admin roles are a
// documented follow-up; v1 is one key, rotated via `wrangler secret put`.

import { configured } from "./supabase.js";
import { entitlementForPlan } from "./entitlements.js";
import type { Env } from "./types.js";

export interface AdminAccount {
  id: string;
  displayLabel: string;
  plan: string;
  /** Operator grant window (0 = none/manual purchase). Shown in console. */
  proExpiresAtMs: number;
  suspended: boolean;
  suspendedReason: string;
  suspendedMessage: string;
  suspendedAtMs: number;
  /** Account creation = first-install proxy (service data, no tracking). */
  accountCreatedMs: number;
  /** Max device last_seen = last activity anywhere on the account. */
  lastActiveMs: number;
  deviceTotal: number;
  deviceActive: number;
  devicePending: number;
  subscriptionStatus: string;
  /** High + normal anomaly signals (fleet/country/burst/churn)  -  0 is quiet. */
  anomalyCount: number;
  cloudPack: string;
  computeMinutesUsed: number;
  computeMinutesLimit: number;
  cloudFilesBytesUsed: number;
  cloudFilesQuotaBytes: number;
  cloudMachineCount: number;
  cloudScheduleCount: number;
  monthlyRecurringCents: number;
  /** List-price value of compute consumed this period (100h add-on = $9.99). */
  computeValueCents: number;
  /** Recurring + consumed compute value; a useful operator cost view. */
  estimatedUsageCents: number;
}

/** Single-account anomaly signals (Stage 31). Computed from device rows,
 * never from audit noise: the exact "one account on 5 devices" case is a
 * fleet-size signal, geo-spread and registration bursts catch sharing and
 * resale, churn and staleness catch the rest. Routine auto-approval is NOT
 * an anomaly  -  every legitimate device produces one. */
export interface AccountAnomaly {
  key: string;
  severity: "high" | "normal" | "low";
  message: string;
}

export interface AnomalyDevice {
  status: string;
  revoked: boolean;
  registeredAtMs: number;
  lastSeenMs: number;
  lastCountry: string;
}

export function accountAnomalies(
  devices: AnomalyDevice[],
  plan: string,
  nowMs: number,
): AccountAnomaly[] {
  const out: AccountAnomaly[] = [];
  const live = devices.filter((d) => d.status !== "revoked" && !d.revoked);
  const day = 86_400_000;
  if (plan !== "pro" && live.length > 2) {
    out.push({
      key: "over-free-cap",
      severity: "high",
      message: `${live.length} active devices on a Free plan (covers 2)  -  likely sharing`,
    });
  }
  if (live.length >= 5) {
    out.push({
      key: "fleet-five",
      severity: "high",
      message: `${live.length} active devices  -  possible account sharing`,
    });
  } else if (live.length >= 3) {
    out.push({
      key: "fleet-three",
      severity: "normal",
      message: `${live.length} active devices  -  worth a glance`,
    });
  }
  const fresh = live.filter((d) => nowMs - d.registeredAtMs < day).length;
  if (fresh >= 3) {
    out.push({
      key: "device-burst",
      severity: "high",
      message: `${fresh} devices registered in the last 24 hours`,
    });
  }
  const countries = new Set(
    live.filter((d) => nowMs - d.lastSeenMs < 7 * day && d.lastCountry).map((d) => d.lastCountry),
  );
  if (countries.size >= 2) {
    out.push({
      key: "geo-spread",
      severity: "high",
      message: `Active in ${countries.size} countries this week (${[...countries].join(", ")})`,
    });
  }
  const revoked = devices.filter((d) => d.status === "revoked" || d.revoked).length;
  if (revoked >= 2) {
    out.push({
      key: "revoke-churn",
      severity: "normal",
      message: `${revoked} revoked devices  -  churn or cleanup`,
    });
  }
  if (live.length > 0 && live.every((d) => nowMs - d.lastSeenMs > 30 * day)) {
    out.push({ key: "stale-fleet", severity: "low", message: "No device seen in 30+ days" });
  }
  return out;
}

/** Routine events hidden by default in the console (still stored, still API-visible). */
export function isRoutineAuditEvent(event: string): boolean {
  return event === "device.auto_approved" || event === "device.auto_approved_purchase";
}

/** Constant-time compare so key probing learns nothing from timing. */
function keysEqual(a: string, b: string): boolean {
  if (!a || !b || a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

/** Single operator gate. Null env key = admin disabled entirely. */
export function adminAuthorized(req: Request, env: Env): boolean {
  const expected = env.ADMIN_API_KEY ?? "";
  if (!expected) return false;
  return keysEqual(req.headers.get("x-admin-key") ?? "", expected);
}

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

type AccountRow = {
  id: string;
  display_label: string;
  created_at_ms: number;
  suspended: boolean;
  suspended_reason: string;
  suspended_message: string;
  suspended_at_ms: number;
};

/** Suspension state. Null when the backend is unconfigured (fail closed). */
export async function fetchSuspension(
  env: Env,
  accountId: string,
): Promise<{ suspended: boolean; reason: string; message: string } | null> {
  if (!configured(env)) return null;
  const res = await fetch(
    `${restBase(env)}/keres_accounts?id=eq.${encodeURIComponent(accountId)}&select=suspended,suspended_reason,suspended_message`,
    { headers: serviceHeaders(env) },
  );
  if (!res.ok) return null;
  const rows = (await res.json()) as Array<{
    suspended: boolean;
    suspended_reason: string;
    suspended_message: string;
  }>;
  const row = rows[0];
  if (!row) return null;
  return {
    suspended: row.suspended === true,
    reason: row.suspended_reason ?? "",
    message: row.suspended_message ?? "",
  };
}

function cleanSearch(raw: string): string {
  return raw
    .trim()
    .slice(0, 64)
    .replace(/[^A-Za-z0-9@._\- ]/g, "");
}

export async function listAdminAccounts(
  env: Env,
  search: string,
  limit: number,
): Promise<AdminAccount[]> {
  const term = cleanSearch(search).toLowerCase();
  const cap = Math.min(Math.max(limit || 50, 1), 200);
  // Deliberately filter in code, not in PostgREST: accounts stay small and
  // this sidesteps every `or=`/`in.` dialect pitfall (live-proven: an `or`
  // filter silently matched nothing). One bounded fetch per table.
  const get = async (path: string): Promise<Row[]> => {
    const res = await fetch(`${restBase(env)}/${path}`, { headers: serviceHeaders(env) });
    if (!res.ok) return [];
    try {
      const body = (await res.json()) as unknown;
      return Array.isArray(body) ? (body as Row[]) : [];
    } catch {
      return [];
    }
  };
  const [accounts, ents, devs, subs, usage, machines, schedules] = await Promise.all([
    get(
      `keres_accounts?select=id,display_label,created_at_ms,suspended,suspended_reason,suspended_message,suspended_at_ms&order=id&limit=${cap}`,
    ) as Promise<AccountRow[]>,
    get(
      `keres_entitlements?select=account_id,plan,pro_expires_at_ms,cloud_pack,addon_compute_quantity,addon_storage_quantity,compute_minutes_limit,cloud_files_quota_bytes&limit=1000`,
    ),
    get(
      `keres_devices?select=account_id,status,last_seen_ms,registered_at_ms,last_country&limit=2000`,
    ),
    get(`keres_subscriptions?select=account_id,status&limit=1000`),
    get(`keres_cloud_usage?select=account_id,seconds&limit=5000`),
    get(`keres_cloud_machines?select=account_id&limit=2000`),
    get(`keres_cloud_schedules?select=account_id&limit=2000`),
  ]);
  const planOf = new Map(ents.map((e) => [String(e.account_id), String(e.plan)]));
  const expiryOf = new Map(
    ents.map((e) => [String(e.account_id), Number(e.pro_expires_at_ms) || 0]),
  );
  const subOf = new Map(subs.map((s) => [String(s.account_id), String(s.status)]));
  const entOf = new Map(ents.map((e) => [String(e.account_id), e]));
  const usageOf = new Map<string, number>();
  for (const u of usage) {
    const key = String(u.account_id);
    usageOf.set(key, (usageOf.get(key) ?? 0) + (Number(u.seconds) || 0));
  }
  const machineCountOf = new Map<string, number>();
  for (const m of machines) {
    const key = String(m.account_id);
    machineCountOf.set(key, (machineCountOf.get(key) ?? 0) + 1);
  }
  const scheduleCountOf = new Map<string, number>();
  for (const s of schedules) {
    const key = String(s.account_id);
    scheduleCountOf.set(key, (scheduleCountOf.get(key) ?? 0) + 1);
  }
  const MONTHLY_BASE_CENTS = 2900;
  const COMPUTE_ADDON_CENTS = 999;
  const STORAGE_ADDON_CENTS = 499;
  const devRows = new Map<string, Array<{ status: string; lastSeen: number }>>();
  const anomalyDevices = new Map<string, AnomalyDevice[]>();
  for (const d of devs) {
    const key = String(d.account_id);
    const status = String(d.status);
    const list = devRows.get(key) ?? [];
    list.push({ status, lastSeen: Number(d.last_seen_ms) || 0 });
    devRows.set(key, list);
    const devices = anomalyDevices.get(key) ?? [];
    devices.push({
      status,
      revoked: status === "revoked",
      registeredAtMs: Number(d.registered_at_ms) || 0,
      lastSeenMs: Number(d.last_seen_ms) || 0,
      lastCountry: String(d.last_country ?? ""),
    });
    anomalyDevices.set(key, devices);
  }
  const matches = (a: AccountRow): boolean => {
    if (!term) return true;
    return (
      a.id.toLowerCase().includes(term) || (a.display_label ?? "").toLowerCase().includes(term)
    );
  };
  return accounts.filter(matches).map((a) => {
    const rows = devRows.get(a.id) ?? [];
    const plan = planOf.get(a.id) ?? "free";
    const anomalies = accountAnomalies(anomalyDevices.get(a.id) ?? [], plan, Date.now());
    const ent = entOf.get(a.id);
    const monthlyCompute = Number(ent?.addon_compute_quantity) || 0;
    const monthlyStorage = Number(ent?.addon_storage_quantity) || 0;
    const monthlyRecurringCents =
      plan === "pro"
        ? MONTHLY_BASE_CENTS +
          monthlyCompute * COMPUTE_ADDON_CENTS +
          monthlyStorage * STORAGE_ADDON_CENTS
        : 0;
    const computeMinutesUsed = Math.floor((usageOf.get(a.id) ?? 0) / 60);
    const computeValueCents = Math.ceil((computeMinutesUsed / (100 * 60)) * COMPUTE_ADDON_CENTS);
    return {
      id: a.id,
      displayLabel: a.display_label ?? "",
      plan,
      proExpiresAtMs: expiryOf.get(a.id) ?? 0,
      suspended: a.suspended === true,
      suspendedReason: a.suspended_reason ?? "",
      suspendedMessage: a.suspended_message ?? "",
      suspendedAtMs: a.suspended_at_ms ?? 0,
      accountCreatedMs: a.created_at_ms ?? 0,
      lastActiveMs: rows.reduce((max, d) => Math.max(max, d.lastSeen), 0),
      deviceTotal: rows.length,
      deviceActive: rows.filter((d) => d.status === "active").length,
      devicePending: rows.filter((d) => d.status === "pending").length,
      subscriptionStatus: subOf.get(a.id) ?? "inactive",
      anomalyCount: anomalies.filter((item) => item.severity !== "low").length,
      cloudPack: String(ent?.cloud_pack ?? "balanced"),
      computeMinutesUsed,
      computeMinutesLimit: Number(ent?.compute_minutes_limit) || 0,
      cloudFilesBytesUsed: 0,
      cloudFilesQuotaBytes: Number(ent?.cloud_files_quota_bytes) || 0,
      cloudMachineCount: machineCountOf.get(a.id) ?? 0,
      cloudScheduleCount: scheduleCountOf.get(a.id) ?? 0,
      monthlyRecurringCents,
      computeValueCents,
      estimatedUsageCents: monthlyRecurringCents + computeValueCents,
    };
  });
}

/** Exact account lookup for the detail view (no filter dialect involved). */
export async function getAdminAccount(env: Env, accountId: string): Promise<AdminAccount | null> {
  const rows = await listAdminAccounts(env, "", 200);
  return rows.find((row) => row.id === accountId) ?? null;
}

type Row = Record<string, unknown>;

export async function setSuspended(
  env: Env,
  accountId: string,
  suspended: boolean,
  reason: string,
  message: string,
  nowMs: number,
): Promise<boolean> {
  const res = await fetch(
    `${restBase(env)}/keres_accounts?id=eq.${encodeURIComponent(accountId)}`,
    {
      method: "PATCH",
      headers: serviceHeaders(env),
      body: JSON.stringify({
        suspended,
        suspended_reason: suspended ? reason.slice(0, 280) : "",
        suspended_message: suspended ? message.slice(0, 500) : "",
        suspended_at_ms: suspended ? nowMs : 0,
      }),
    },
  );
  if (!res.ok) return false;
  try {
    await fetch(`${restBase(env)}/keres_security_audit`, {
      method: "POST",
      headers: serviceHeaders(env),
      body: JSON.stringify({
        account_id: accountId,
        event: suspended ? "admin.suspend" : "admin.unsuspend",
        device_id: "admin",
        at_ms: nowMs,
      }),
    });
  } catch {
    // Audit is observability, not control flow.
  }
  return true;
}

/**
 * Operator plan grant (Stage 31): lift an account to Pro for a fixed
 * window  -  or indefinitely (days 0)  -  or drop it back to Free. Billing
 * still owns paid plans: a webhook purchase clears the grant window, and
 * flipping to Free clears it too. Expiry is evaluated on read
 * (fetchEntitlement), so no cron is needed.
 */
export async function setAccountPlan(
  env: Env,
  accountId: string,
  plan: "free" | "plus" | "pro",
  days: number,
  nowMs: number,
): Promise<boolean> {
  const base = entitlementForPlan(plan);
  const expires = plan !== "free" && days > 0 ? nowMs + Math.round(days * 86_400_000) : 0;
  const res = await fetch(`${restBase(env)}/keres_entitlements?on_conflict=account_id`, {
    method: "POST",
    headers: { ...serviceHeaders(env), Prefer: "resolution=merge-duplicates" },
    body: JSON.stringify({
      account_id: accountId,
      plan: base.plan,
      plan_version: base.planVersion,
      profile_cap: base.profileCap,
      sync_enabled: base.syncEnabled,
      cli_enabled: base.cliEnabled,
      cloud_enabled: base.cloudEnabled,
      always_on_included: base.alwaysOnIncluded ?? 0,
      always_on_slots: base.alwaysOnSlots ?? 0,
      pro_expires_at_ms: expires,
      granted_by: "operator",
      granted_at_ms: nowMs,
      updated_at_ms: nowMs,
    }),
  });
  if (!res.ok) return false;
  try {
    await fetch(`${restBase(env)}/keres_security_audit`, {
      method: "POST",
      headers: serviceHeaders(env),
      body: JSON.stringify({
        account_id: accountId,
        event: plan === "pro" ? "admin.plan_grant" : "admin.plan_revoke",
        device_id: "admin",
        at_ms: nowMs,
      }),
    });
  } catch {
    // Audit is observability, not control flow.
  }
  return true;
}

/**
 * Operator deletes (Stage 31). Accounts cascade in the schema (devices,
 * entitlements, subscriptions, audit rows go with the account; installs
 * keep their row with account_id nulled)  -  the deletes below are explicit
 * per table so the operation stays correct even if a constraint is ever
 * relaxed, and each step is best-effort independent. Returns what was
 * removed for the console's confirmation line.
 */
export async function deleteAdminAccount(
  env: Env,
  accountId: string,
): Promise<{ account: boolean }> {
  const gone = { account: false };
  const tables = [
    "keres_devices",
    "keres_entitlements",
    "keres_subscriptions",
    "keres_security_audit",
  ];
  for (const table of tables) {
    try {
      await fetch(`${restBase(env)}/${table}?account_id=eq.${encodeURIComponent(accountId)}`, {
        method: "DELETE",
        headers: serviceHeaders(env),
      });
    } catch {
      // Best-effort per table; the account delete below still runs.
    }
  }
  try {
    const res = await fetch(
      `${restBase(env)}/keres_accounts?id=eq.${encodeURIComponent(accountId)}`,
      { method: "DELETE", headers: { ...serviceHeaders(env), Prefer: "return=representation" } },
    );
    if (res.ok) {
      const rows = (await res.json()) as unknown[];
      gone.account = Array.isArray(rows) && rows.length > 0;
    }
  } catch {
    // Reports not-found below.
  }
  return gone;
}

/** Removes one anonymous install row (suspension + history go with it). */
export async function deleteAdminInstall(env: Env, installId: string): Promise<boolean> {
  try {
    const res = await fetch(
      `${restBase(env)}/keres_installs?install_id=eq.${encodeURIComponent(installId)}`,
      { method: "DELETE", headers: { ...serviceHeaders(env), Prefer: "return=representation" } },
    );
    if (!res.ok) return false;
    const rows = (await res.json()) as unknown[];
    return Array.isArray(rows) && rows.length > 0;
  } catch {
    return false;
  }
}

export async function fetchAuditTail(
  env: Env,
  accountId: string,
  limit: number,
): Promise<Array<{ event: string; deviceId: string; atMs: number }>> {
  const cap = Math.min(Math.max(limit || 50, 1), 200);
  const res = await fetch(
    `${restBase(env)}/keres_security_audit?account_id=eq.${encodeURIComponent(accountId)}&select=event,device_id,at_ms&order=at_ms.desc&limit=${cap}`,
    { headers: serviceHeaders(env) },
  );
  if (!res.ok) return [];
  const rows = (await res.json()) as Array<{ event: string; device_id: string; at_ms: number }>;
  return rows.map((r) => ({ event: r.event, deviceId: r.device_id, atMs: r.at_ms }));
}
