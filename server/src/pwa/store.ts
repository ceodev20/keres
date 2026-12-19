// Supabase REST persistence for Keres Remote. Service-role only. Every query
// is account-scoped by the caller before it reaches this module.

import type { Env } from "../types.js";
import { randomToken } from "./auth.js";

export type AlertState = "open" | "acknowledged" | "resolved" | "superseded" | "expired";
export type AlertSeverity = "info" | "success" | "warning" | "error" | "critical";

export interface PasskeyRow {
  accountId: string;
  version: number;
  saltB64: string;
  hashB64: string;
  iterations: number;
  failedAttempts: number;
  lockedUntil: string | null;
  createdAt: string;
  updatedAt: string;
  lastUsedAt: string | null;
}

export interface DevicePasskeyRow {
  id: string;
  accountId: string;
  label: string;
  saltB64: string;
  hashB64: string;
  iterations: number;
  deviceId: string;
  deviceName: string;
  status: "active" | "revoked";
  failedAttempts: number;
  lockedUntil: string | null;
  createdAt: string;
  lastUsedAt: string | null;
  revokedAt: string | null;
}
export interface SessionRow {
  sessionId: string;
  sessionHash: string;
  accountId: string;
  deviceId: string;
  deviceName: string;
  platform: string;
  browser: string;
  country: string;
  passkeyVersion: number;
  passkeyId: string;
  createdAt: string;
  lastSeenAt: string;
  expiresAt: string;
  absoluteExpiresAt: string;
  revokedAt: string | null;
}

export interface AlertRow {
  id: string;
  accountId: string;
  workspaceId: string;
  kind: string;
  severity: AlertSeverity;
  state: AlertState;
  scheduleId: string;
  taskId: string;
  taskName: string;
  runId: string;
  runNumber: number;
  title: string;
  body: string;
  deepLink: string;
  errorCode: string;
  dedupeKey: string;
  occurrences: number;
  createdAt: string;
  lastSeenAt: string;
  acknowledgedAt: string | null;
  resolvedAt: string | null;
  supersededAt: string | null;
}

export interface PushSubscriptionRow {
  id: string;
  accountId: string;
  sessionId: string;
  endpoint: string;
  p256dh: string;
  auth: string;
  userAgent: string;
  country: string;
  createdAt: string;
  lastSeenAt: string;
  revokedAt: string | null;
}

export interface TaskCatalogRow {
  accountId: string;
  workspaceId: string;
  profileGroupId: string;
  taskId: string;
  taskName: string;
  updatedAt: string;
}

export interface ProfileCatalogRow {
  accountId: string;
  workspaceId: string;
  profileId: string;
  profileName: string;
  engine: string;
  updatedAt: string;
}

export interface AlertInput {
  accountId: string;
  workspaceId?: string;
  kind: string;
  severity: AlertSeverity;
  scheduleId?: string;
  taskId?: string;
  taskName?: string;
  runId?: string;
  runNumber?: number;
  title: string;
  body: string;
  deepLink?: string;
  errorCode?: string;
  dedupeKey: string;
}

function headers(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
  };
}

function restBase(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}

function configured(env: Env): boolean {
  return Boolean(env.SUPABASE_URL && env.SUPABASE_SERVICE_ROLE_KEY);
}

async function getRows<T>(env: Env, path: string): Promise<T[]> {
  if (!configured(env)) return [];
  try {
    const response = await fetch(`${restBase(env)}/${path}`, { headers: headers(env) });
    if (!response.ok) return [];
    const body = (await response.json()) as unknown;
    return Array.isArray(body) ? (body as T[]) : [];
  } catch {
    return [];
  }
}

async function insert<T>(env: Env, table: string, body: unknown): Promise<T | null> {
  if (!configured(env)) return null;
  try {
    const response = await fetch(`${restBase(env)}/${table}`, {
      method: "POST",
      headers: { ...headers(env), Prefer: "return=representation" },
      body: JSON.stringify(body),
    });
    if (!response.ok) return null;
    const rows = (await response.json()) as T[];
    return rows[0] ?? null;
  } catch {
    return null;
  }
}

async function upsert(env: Env, table: string, conflict: string, body: unknown): Promise<boolean> {
  if (!configured(env)) return false;
  try {
    const response = await fetch(`${restBase(env)}/${table}?on_conflict=${conflict}`, {
      method: "POST",
      headers: { ...headers(env), Prefer: "resolution=merge-duplicates" },
      body: JSON.stringify(body),
    });
    return response.ok;
  } catch {
    return false;
  }
}

async function patch(env: Env, table: string, filter: string, body: unknown): Promise<boolean> {
  if (!configured(env)) return false;
  try {
    const response = await fetch(`${restBase(env)}/${table}?${filter}`, {
      method: "PATCH",
      headers: headers(env),
      body: JSON.stringify(body),
    });
    return response.ok;
  } catch {
    return false;
  }
}

async function remove(env: Env, table: string, filter: string): Promise<boolean> {
  if (!configured(env)) return false;
  try {
    const response = await fetch(`${restBase(env)}/${table}?${filter}`, {
      method: "DELETE",
      headers: headers(env),
    });
    return response.ok;
  } catch {
    return false;
  }
}

function nowIso(): string {
  return new Date().toISOString();
}

function alertId(): string {
  return `al_${Date.now().toString(36)}_${randomToken(9)}`;
}

export async function getPasskey(env: Env, accountId: string): Promise<PasskeyRow | null> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_passkeys?account_id=eq.${encodeURIComponent(accountId)}&select=*`,
  );
  return rows[0] ? passkeyFromRow(rows[0]) : null;
}

export async function savePasskey(env: Env, row: PasskeyRow): Promise<boolean> {
  const body = {
    account_id: row.accountId,
    version: row.version,
    salt_b64: row.saltB64,
    hash_b64: row.hashB64,
    iterations: row.iterations,
    failed_attempts: row.failedAttempts,
    locked_until: row.lockedUntil,
    created_at: row.createdAt,
    updated_at: row.updatedAt,
    last_used_at: row.lastUsedAt,
  };
  if (!configured(env)) return false;
  try {
    const response = await fetch(`${restBase(env)}/keres_pwa_passkeys`, {
      method: "POST",
      headers: { ...headers(env), Prefer: "resolution=merge-duplicates" },
      body: JSON.stringify(body),
    });
    return response.ok;
  } catch {
    return false;
  }
}

export async function updatePasskey(
  env: Env,
  accountId: string,
  body: Record<string, unknown>,
): Promise<boolean> {
  return patch(env, "keres_pwa_passkeys", `account_id=eq.${encodeURIComponent(accountId)}`, body);
}

export async function createSession(env: Env, row: SessionRow): Promise<boolean> {
  const inserted = await insert<Record<string, unknown>>(env, "keres_pwa_sessions", {
    session_id: row.sessionId,
    session_hash: row.sessionHash,
    account_id: row.accountId,
    device_id: row.deviceId,
    device_name: row.deviceName,
    platform: row.platform,
    browser: row.browser,
    country: row.country,
    passkey_version: row.passkeyVersion,
    passkey_id: row.passkeyId,
    created_at: row.createdAt,
    last_seen_at: row.lastSeenAt,
    expires_at: row.expiresAt,
    absolute_expires_at: row.absoluteExpiresAt,
    revoked_at: null,
  });
  return inserted !== null;
}

export async function getDevicePasskey(env: Env, id: string): Promise<DevicePasskeyRow | null> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_device_passkeys?id=eq.${encodeURIComponent(id)}&select=*`,
  );
  return rows[0] ? devicePasskeyFromRow(rows[0]) : null;
}

export async function listDevicePasskeys(env: Env, accountId: string): Promise<DevicePasskeyRow[]> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_device_passkeys?account_id=eq.${encodeURIComponent(accountId)}` +
      `&status=eq.active&order=created_at.desc&select=*`,
  );
  return rows.map(devicePasskeyFromRow);
}

export async function createDevicePasskey(env: Env, row: DevicePasskeyRow): Promise<boolean> {
  const inserted = await insert<Record<string, unknown>>(env, "keres_pwa_device_passkeys", {
    id: row.id,
    account_id: row.accountId,
    label: row.label,
    salt_b64: row.saltB64,
    hash_b64: row.hashB64,
    iterations: row.iterations,
    device_id: row.deviceId,
    device_name: row.deviceName,
    status: row.status,
    failed_attempts: row.failedAttempts,
    locked_until: row.lockedUntil,
    created_at: row.createdAt,
    last_used_at: row.lastUsedAt,
    revoked_at: row.revokedAt,
  });
  return inserted !== null;
}

export async function updateDevicePasskey(
  env: Env,
  id: string,
  body: Record<string, unknown>,
): Promise<boolean> {
  return patch(env, "keres_pwa_device_passkeys", `id=eq.${encodeURIComponent(id)}`, body);
}

export async function revokeDevicePasskey(
  env: Env,
  accountId: string,
  id: string,
): Promise<boolean> {
  return patch(
    env,
    "keres_pwa_device_passkeys",
    `id=eq.${encodeURIComponent(id)}&account_id=eq.${encodeURIComponent(accountId)}`,
    { status: "revoked", revoked_at: nowIso() },
  );
}

export async function revokePasskeyById(env: Env, id: string): Promise<void> {
  if (!id) return;
  await patch(env, "keres_pwa_device_passkeys", `id=eq.${encodeURIComponent(id)}`, {
    status: "revoked",
    revoked_at: nowIso(),
  });
}

export async function revokeSessionsForPasskey(env: Env, passkeyId: string): Promise<void> {
  if (!passkeyId) return;
  await patch(env, "keres_pwa_sessions", `passkey_id=eq.${encodeURIComponent(passkeyId)}`, {
    revoked_at: nowIso(),
  });
}

export async function accountDisplayLabel(env: Env, accountId: string): Promise<string> {
  const rows = await getRows<{ display_label: string }>(
    env,
    `keres_accounts?id=eq.${encodeURIComponent(accountId)}&select=display_label&limit=1`,
  );
  return rows[0]?.display_label?.trim() || "Keres User";
}
export async function sessionByHash(env: Env, hash: string): Promise<SessionRow | null> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_sessions?session_hash=eq.${encodeURIComponent(hash)}&revoked_at=is.null&select=*`,
  );
  return rows[0] ? sessionFromRow(rows[0]) : null;
}

export async function listSessions(env: Env, accountId: string): Promise<SessionRow[]> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_sessions?account_id=eq.${encodeURIComponent(accountId)}&revoked_at=is.null&order=last_seen_at.desc&select=*`,
  );
  return rows.map(sessionFromRow);
}

export async function touchSession(
  env: Env,
  sessionId: string,
  expiresAt: string,
  lastSeenAt = nowIso(),
): Promise<void> {
  await patch(env, "keres_pwa_sessions", `session_id=eq.${encodeURIComponent(sessionId)}`, {
    last_seen_at: lastSeenAt,
    expires_at: expiresAt,
  });
}

export async function revokeSession(
  env: Env,
  accountId: string,
  sessionId: string,
): Promise<boolean> {
  return patch(
    env,
    "keres_pwa_sessions",
    `session_id=eq.${encodeURIComponent(sessionId)}&account_id=eq.${encodeURIComponent(accountId)}`,
    { revoked_at: nowIso() },
  );
}

export async function revokeAllSessions(
  env: Env,
  accountId: string,
  exceptSessionId = "",
): Promise<boolean> {
  const account = `account_id=eq.${encodeURIComponent(accountId)}&revoked_at=is.null`;
  const filter = exceptSessionId
    ? `${account}&session_id=neq.${encodeURIComponent(exceptSessionId)}`
    : account;
  return patch(env, "keres_pwa_sessions", filter, { revoked_at: nowIso() });
}

export async function revokePushForSession(env: Env, sessionId: string): Promise<void> {
  if (!sessionId) return;
  await patch(
    env,
    "keres_pwa_push_subscriptions",
    `session_id=eq.${encodeURIComponent(sessionId)}`,
    {
      revoked_at: nowIso(),
    },
  );
}

export async function createAlert(env: Env, input: AlertInput): Promise<AlertRow | null> {
  const existing = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_alerts?account_id=eq.${encodeURIComponent(input.accountId)}` +
      `&workspace_id=eq.${encodeURIComponent(input.workspaceId ?? "")}` +
      `&dedupe_key=eq.${encodeURIComponent(input.dedupeKey)}&select=*`,
  );
  if (existing[0]) {
    const row = alertFromRow(existing[0]);
    if (row.state === "open" || row.state === "acknowledged") {
      await patch(env, "keres_pwa_alerts", `id=eq.${encodeURIComponent(row.id)}`, {
        occurrences: row.occurrences + 1,
        last_seen_at: nowIso(),
        title: input.title,
        body: input.body,
        error_code: input.errorCode ?? row.errorCode,
      });
      return {
        ...row,
        occurrences: row.occurrences + 1,
        lastSeenAt: nowIso(),
        title: input.title,
        body: input.body,
        errorCode: input.errorCode ?? row.errorCode,
      };
    }
  }
  const now = nowIso();
  const row: AlertRow = {
    id: alertId(),
    accountId: input.accountId,
    workspaceId: input.workspaceId ?? "",
    kind: input.kind,
    severity: input.severity,
    state: "open",
    scheduleId: input.scheduleId ?? "",
    taskId: input.taskId ?? "",
    taskName: input.taskName ?? "",
    runId: input.runId ?? "",
    runNumber: input.runNumber ?? 0,
    title: input.title,
    body: input.body,
    deepLink: input.deepLink ?? "",
    errorCode: input.errorCode ?? "",
    dedupeKey: input.dedupeKey,
    occurrences: 1,
    createdAt: now,
    lastSeenAt: now,
    acknowledgedAt: null,
    resolvedAt: null,
    supersededAt: null,
  };
  const inserted = await insert<Record<string, unknown>>(env, "keres_pwa_alerts", {
    id: row.id,
    account_id: row.accountId,
    workspace_id: row.workspaceId,
    kind: row.kind,
    severity: row.severity,
    state: row.state,
    schedule_id: row.scheduleId,
    task_id: row.taskId,
    task_name: row.taskName,
    run_id: row.runId,
    run_number: row.runNumber,
    title: row.title,
    body: row.body,
    deep_link: row.deepLink,
    error_code: row.errorCode,
    dedupe_key: row.dedupeKey,
    occurrences: row.occurrences,
    created_at: row.createdAt,
    last_seen_at: row.lastSeenAt,
  });
  return inserted ? row : null;
}

/**
 * PostgREST treats an unquoted empty operand as a broken/empty filter. Legacy
 * workflow alerts were written with `workspace_id = ''`, so they must be
 * matched with a quoted empty string, not `workspace_id.eq.`.
 */
export function alertWorkspaceScope(workspaceId: string): string {
  const scoped = workspaceId.trim();
  if (!scoped) return "";
  return `&or=(workspace_id.eq.${encodeURIComponent(scoped)},workspace_id.eq.%22%22)`;
}

export async function listAlerts(
  env: Env,
  accountId: string,
  workspaceId: string,
  view: "current" | "past",
): Promise<AlertRow[]> {
  const states =
    view === "current" ? "state=in.(open,acknowledged)" : "state=in.(resolved,superseded,expired)";
  // Legacy workflow alerts were written before the desktop sent a workspace
  // id; keep them visible in the active workspace instead of hiding them.
  const scope = alertWorkspaceScope(workspaceId);
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_alerts?account_id=eq.${encodeURIComponent(accountId)}${scope}&${states}&order=created_at.desc&limit=100&select=*`,
  );
  return rows.map(alertFromRow);
}

export async function clearPastAlerts(
  env: Env,
  accountId: string,
  workspaceId: string,
): Promise<boolean> {
  const scope = alertWorkspaceScope(workspaceId);


  return remove(
    env,
    "keres_pwa_alerts",
    `account_id=eq.${encodeURIComponent(accountId)}${scope}&state=in.(resolved,superseded,expired)`,
  );
}
export async function getAlert(
  env: Env,
  accountId: string,
  workspaceId: string,
  id: string,
): Promise<AlertRow | null> {
  const scope = alertWorkspaceScope(workspaceId);


  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_alerts?id=eq.${encodeURIComponent(id)}&account_id=eq.${encodeURIComponent(accountId)}${scope}&select=*`,
  );
  return rows[0] ? alertFromRow(rows[0]) : null;
}

export async function setAlertState(
  env: Env,
  accountId: string,
  workspaceId: string,
  id: string,
  state: AlertState,
): Promise<AlertRow | null> {
  const now = nowIso();
  const body: Record<string, unknown> = { state };
  if (state === "acknowledged") body.acknowledged_at = now;
  if (state === "resolved") body.resolved_at = now;
  if (state === "superseded") body.superseded_at = now;
  const scope = alertWorkspaceScope(workspaceId);


  const ok = await patch(
    env,
    "keres_pwa_alerts",
    `id=eq.${encodeURIComponent(id)}&account_id=eq.${encodeURIComponent(accountId)}${scope}`,
    body,
  );
  return ok ? getAlert(env, accountId, workspaceId, id) : null;
}

export async function archiveRunAlerts(
  env: Env,
  accountId: string,
  scheduleId: string,
  newRunId: string,
): Promise<void> {
  if (!scheduleId) return;
  const filter =
    `account_id=eq.${encodeURIComponent(accountId)}` +
    `&schedule_id=eq.${encodeURIComponent(scheduleId)}` +
    `&state=in.(open,acknowledged)` +
    `&run_id=neq.${encodeURIComponent(newRunId)}`;
  await patch(env, "keres_pwa_alerts", filter, {
    state: "superseded",
    superseded_at: nowIso(),
  });
}

export async function resolveScheduleAlerts(
  env: Env,
  accountId: string,
  scheduleId: string,
): Promise<void> {
  if (!scheduleId) return;
  const filter =
    `account_id=eq.${encodeURIComponent(accountId)}` +
    `&schedule_id=eq.${encodeURIComponent(scheduleId)}` +
    `&state=in.(open,acknowledged)`;
  await patch(env, "keres_pwa_alerts", filter, {
    state: "resolved",
    resolved_at: nowIso(),
  });
}

export async function archiveScheduleAlerts(
  env: Env,
  accountId: string,
  scheduleId: string,
): Promise<void> {
  if (!scheduleId) return;
  const filter =
    `account_id=eq.${encodeURIComponent(accountId)}` +
    `&schedule_id=eq.${encodeURIComponent(scheduleId)}` +
    `&state=in.(open,acknowledged)`;
  await patch(env, "keres_pwa_alerts", filter, {
    state: "superseded",
    superseded_at: nowIso(),
  });
}

export async function hasOpenScheduleAlerts(
  env: Env,
  accountId: string,
  scheduleId: string,
): Promise<boolean> {
  if (!scheduleId) return false;
  const rows = await getRows<{ id: string }>(
    env,
    `keres_pwa_alerts?account_id=eq.${encodeURIComponent(accountId)}` +
      `&schedule_id=eq.${encodeURIComponent(scheduleId)}` +
      `&state=in.(open,acknowledged)&select=id&limit=1`,
  );
  return rows.length > 0;
}

export async function deletePasskey(env: Env, accountId: string): Promise<void> {
  await remove(env, "keres_pwa_passkeys", `account_id=eq.${encodeURIComponent(accountId)}`);
}

export async function readBroadcasts(env: Env, accountId: string): Promise<Set<string>> {
  const rows = await getRows<{ broadcast_id: string }>(
    env,
    `keres_pwa_broadcast_reads?account_id=eq.${encodeURIComponent(accountId)}&select=broadcast_id`,
  );
  return new Set(rows.map((row) => row.broadcast_id));
}

export async function markBroadcastRead(
  env: Env,
  accountId: string,
  broadcastId: string,
): Promise<void> {
  if (!configured(env)) return;
  try {
    await fetch(`${restBase(env)}/keres_pwa_broadcast_reads`, {
      method: "POST",
      headers: { ...headers(env), Prefer: "resolution=merge-duplicates" },
      body: JSON.stringify({ account_id: accountId, broadcast_id: broadcastId, read_at: nowIso() }),
    });
  } catch {
    // Read state is a convenience; the feed still works.
  }
}

export async function pushSubscriptions(
  env: Env,
  accountId: string,
): Promise<PushSubscriptionRow[]> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_push_subscriptions?account_id=eq.${encodeURIComponent(accountId)}&revoked_at=is.null&select=*`,
  );
  return rows.map(pushFromRow);
}

export async function pushSubscriptionStatus(
  env: Env,
  accountId: string,
): Promise<{ active: number; lastSeenAt: string | null }> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_pwa_push_subscriptions?account_id=eq.${encodeURIComponent(accountId)}&revoked_at=is.null&select=last_seen_at`,
  ).catch(() => []);
  let lastSeenAt: string | null = null;
  for (const row of rows) {
    const value = String(row.last_seen_at ?? "");
    if (value && (!lastSeenAt || value > lastSeenAt)) lastSeenAt = value;
  }
  return { active: rows.length, lastSeenAt };
}

export async function allPushSubscriptions(env: Env): Promise<PushSubscriptionRow[]> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    "keres_pwa_push_subscriptions?revoked_at=is.null&select=*&limit=10000",
  );
  return rows.map(pushFromRow);
}

export async function savePushSubscription(env: Env, row: PushSubscriptionRow): Promise<boolean> {
  if (!configured(env)) return false;
  try {
    const response = await fetch(
      `${restBase(env)}/keres_pwa_push_subscriptions?on_conflict=endpoint`,
      {
        method: "POST",
        headers: { ...headers(env), Prefer: "resolution=merge-duplicates" },
        body: JSON.stringify({
          id: row.id,
          account_id: row.accountId,
          session_id: row.sessionId,
          endpoint: row.endpoint,
          p256dh: row.p256dh,
          auth: row.auth,
          user_agent: row.userAgent,
          country: row.country,
          created_at: row.createdAt,
          last_seen_at: row.lastSeenAt,
          revoked_at: null,
        }),
      },
    );
    return response.ok;
  } catch {
    return false;
  }
}

export async function revokePushByEndpoint(
  env: Env,
  accountId: string,
  endpoint: string,
): Promise<void> {
  await patch(
    env,
    "keres_pwa_push_subscriptions",
    `account_id=eq.${encodeURIComponent(accountId)}&endpoint=eq.${encodeURIComponent(endpoint)}`,
    { revoked_at: nowIso() },
  );
}

export async function markPushDead(env: Env, id: string): Promise<void> {
  await patch(env, "keres_pwa_push_subscriptions", `id=eq.${encodeURIComponent(id)}`, {
    revoked_at: nowIso(),
  });
}

export async function syncTaskCatalog(
  env: Env,
  accountId: string,
  workspaceId: string,
  tasks: Array<{ taskId: string; taskName: string; profileGroupId: string }>,
): Promise<number> {
  if (!configured(env)) return 0;
  const scoped = tasks.slice(0, 500);
  const keep = new Set(scoped.map((task) => task.taskId));
  const existing = await getRows<Record<string, unknown>>(
    env,
    `keres_cloud_task_catalog?account_id=eq.${encodeURIComponent(accountId)}` +
      `&workspace_id=eq.${encodeURIComponent(workspaceId)}&select=task_id`,
  ).catch(() => []);
  for (const row of existing) {
    const taskId = String(row.task_id ?? "");
    if (taskId && !keep.has(taskId)) {
      await remove(
        env,
        "keres_cloud_task_catalog",
        `account_id=eq.${encodeURIComponent(accountId)}` +
          `&workspace_id=eq.${encodeURIComponent(workspaceId)}` +
          `&task_id=eq.${encodeURIComponent(taskId)}`,
      );
    }
  }
  let count = 0;
  for (const task of scoped) {
    const ok = await upsert(env, "keres_cloud_task_catalog", "account_id,task_id", {
      account_id: accountId,
      workspace_id: workspaceId,
      profile_group_id: task.profileGroupId,
      task_id: task.taskId,
      task_name: task.taskName,
      updated_at: nowIso(),
    });
    if (ok) count += 1;
  }
  return count;
}

export async function taskCatalog(
  env: Env,
  accountId: string,
  workspaceId: string,
  profileGroupId = "",
): Promise<TaskCatalogRow[]> {
  const scope = profileGroupId ? `&profile_group_id=eq.${encodeURIComponent(profileGroupId)}` : "";
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_cloud_task_catalog?account_id=eq.${encodeURIComponent(accountId)}` +
      `&workspace_id=eq.${encodeURIComponent(workspaceId)}${scope}` +
      `&order=task_name.asc&select=*`,
  );
  return rows.map((row) => ({
    accountId: String(row.account_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    profileGroupId: String(row.profile_group_id ?? ""),
    taskId: String(row.task_id ?? ""),
    taskName: String(row.task_name ?? ""),
    updatedAt: String(row.updated_at ?? ""),
  }));
}

export async function syncProfileCatalog(
  env: Env,
  accountId: string,
  workspaceId: string,
  profiles: Array<{ profileId: string; profileName: string; engine: string }>,
): Promise<number> {
  if (!configured(env)) return 0;
  const scoped = profiles.slice(0, 500);
  // An empty catalog almost always means the caller raced startup. Never
  // erase known profile names because of an empty client snapshot.
  if (scoped.length === 0) return 0;
  const keep = new Set(scoped.map((profile) => profile.profileId));
  const existing = await getRows<Record<string, unknown>>(
    env,
    `keres_cloud_profile_catalog?account_id=eq.${encodeURIComponent(accountId)}` +
      `&workspace_id=eq.${encodeURIComponent(workspaceId)}&select=profile_id`,
  ).catch(() => []);
  for (const row of existing) {
    const profileId = String(row.profile_id ?? "");
    if (profileId && !keep.has(profileId)) {
      await remove(
        env,
        "keres_cloud_profile_catalog",
        `account_id=eq.${encodeURIComponent(accountId)}` +
          `&workspace_id=eq.${encodeURIComponent(workspaceId)}` +
          `&profile_id=eq.${encodeURIComponent(profileId)}`,
      );
    }
  }
  let count = 0;
  for (const profile of scoped) {
    const ok = await upsert(env, "keres_cloud_profile_catalog", "account_id,profile_id", {
      account_id: accountId,
      workspace_id: workspaceId,
      profile_id: profile.profileId,
      profile_name: profile.profileName,
      engine: profile.engine,
      updated_at: nowIso(),
    });
    if (ok) count += 1;
  }
  return count;
}

export async function profileCatalog(
  env: Env,
  accountId: string,
  workspaceId: string,
): Promise<ProfileCatalogRow[]> {
  const rows = await getRows<Record<string, unknown>>(
    env,
    `keres_cloud_profile_catalog?account_id=eq.${encodeURIComponent(accountId)}` +
      `&workspace_id=eq.${encodeURIComponent(workspaceId)}` +
      `&order=profile_name.asc&select=*`,
  );
  return rows.map((row) => ({
    accountId: String(row.account_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    profileId: String(row.profile_id ?? ""),
    profileName: String(row.profile_name ?? ""),
    engine: String(row.engine ?? ""),
    updatedAt: String(row.updated_at ?? ""),
  }));
}

export async function deleteTaskCatalogEntry(
  env: Env,
  accountId: string,
  workspaceId: string,
  taskId: string,
): Promise<void> {
  const scope = workspaceId
    ? `&workspace_id=eq.${encodeURIComponent(workspaceId)}`
    : "";
  await remove(
    env,
    "keres_cloud_task_catalog",
    `account_id=eq.${encodeURIComponent(accountId)}${scope}` +
      `&task_id=eq.${encodeURIComponent(taskId)}`,
  );
}

export async function deleteTaskCatalog(
  env: Env,
  accountId: string,
  workspaceId: string,
  profileGroupId: string,
): Promise<void> {
  await remove(
    env,
    "keres_cloud_task_catalog",
    `account_id=eq.${encodeURIComponent(accountId)}` +
      `&workspace_id=eq.${encodeURIComponent(workspaceId)}` +
      `&profile_group_id=eq.${encodeURIComponent(profileGroupId)}`,
  );
}

function passkeyFromRow(row: Record<string, unknown>): PasskeyRow {
  return {
    accountId: String(row.account_id ?? ""),
    version: Number(row.version) || 1,
    saltB64: String(row.salt_b64 ?? ""),
    hashB64: String(row.hash_b64 ?? ""),
    iterations: Number(row.iterations) || 0,
    failedAttempts: Number(row.failed_attempts) || 0,
    lockedUntil: row.locked_until ? String(row.locked_until) : null,
    createdAt: String(row.created_at ?? ""),
    updatedAt: String(row.updated_at ?? ""),
    lastUsedAt: row.last_used_at ? String(row.last_used_at) : null,
  };
}

function devicePasskeyFromRow(row: Record<string, unknown>): DevicePasskeyRow {
  return {
    id: String(row.id ?? ""),
    accountId: String(row.account_id ?? ""),
    label: String(row.label ?? "Keres Remote device"),
    saltB64: String(row.salt_b64 ?? ""),
    hashB64: String(row.hash_b64 ?? ""),
    iterations: Number(row.iterations) || 0,
    deviceId: String(row.device_id ?? ""),
    deviceName: String(row.device_name ?? ""),
    status: row.status === "revoked" ? "revoked" : "active",
    failedAttempts: Number(row.failed_attempts) || 0,
    lockedUntil: row.locked_until ? String(row.locked_until) : null,
    createdAt: String(row.created_at ?? ""),
    lastUsedAt: row.last_used_at ? String(row.last_used_at) : null,
    revokedAt: row.revoked_at ? String(row.revoked_at) : null,
  };
}

function sessionFromRow(row: Record<string, unknown>): SessionRow {
  return {
    sessionId: String(row.session_id ?? ""),
    sessionHash: String(row.session_hash ?? ""),
    accountId: String(row.account_id ?? ""),
    deviceId: String(row.device_id ?? ""),
    deviceName: String(row.device_name ?? ""),
    platform: String(row.platform ?? ""),
    browser: String(row.browser ?? ""),
    country: String(row.country ?? ""),
    passkeyVersion: Number(row.passkey_version) || 1,
    passkeyId: String(row.passkey_id ?? ""),
    createdAt: String(row.created_at ?? ""),
    lastSeenAt: String(row.last_seen_at ?? ""),
    expiresAt: String(row.expires_at ?? ""),
    absoluteExpiresAt: String(row.absolute_expires_at ?? ""),
    revokedAt: row.revoked_at ? String(row.revoked_at) : null,
  };
}

function alertFromRow(row: Record<string, unknown>): AlertRow {
  return {
    id: String(row.id ?? ""),
    accountId: String(row.account_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    kind: String(row.kind ?? ""),
    severity: (String(row.severity ?? "error") as AlertSeverity) ?? "error",
    state: (String(row.state ?? "open") as AlertState) ?? "open",
    scheduleId: String(row.schedule_id ?? ""),
    taskId: String(row.task_id ?? ""),
    taskName: String(row.task_name ?? ""),
    runId: String(row.run_id ?? ""),
    runNumber: Number(row.run_number) || 0,
    title: String(row.title ?? ""),
    body: String(row.body ?? ""),
    deepLink: String(row.deep_link ?? ""),
    errorCode: String(row.error_code ?? ""),
    dedupeKey: String(row.dedupe_key ?? ""),
    occurrences: Number(row.occurrences) || 1,
    createdAt: String(row.created_at ?? ""),
    lastSeenAt: String(row.last_seen_at ?? ""),
    acknowledgedAt: row.acknowledged_at ? String(row.acknowledged_at) : null,
    resolvedAt: row.resolved_at ? String(row.resolved_at) : null,
    supersededAt: row.superseded_at ? String(row.superseded_at) : null,
  };
}

function pushFromRow(row: Record<string, unknown>): PushSubscriptionRow {
  return {
    id: String(row.id ?? ""),
    accountId: String(row.account_id ?? ""),
    sessionId: String(row.session_id ?? ""),
    endpoint: String(row.endpoint ?? ""),
    p256dh: String(row.p256dh ?? ""),
    auth: String(row.auth ?? ""),
    userAgent: String(row.user_agent ?? ""),
    country: String(row.country ?? ""),
    createdAt: String(row.created_at ?? ""),
    lastSeenAt: String(row.last_seen_at ?? ""),
    revokedAt: row.revoked_at ? String(row.revoked_at) : null,
  };
}
