import type {
  AlertItem,
  AlertPolicy,
  BroadcastItem,
  CloudFileEntry,
  CloudFilesList,
  CloudJob,
  CloudSchedule,
  CloudStatus,
  CloudTask,
  RemoteLogin,
  RemoteLoginStatus,
  SessionResponse,
} from "./types";

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

const CACHE_PREFIX = "keres.cache.v2.";
let activeWorkspace = "";

/** The workspace used to namespace scoped PWA caches and requests. */
export function setApiWorkspace(workspaceId: string): void {
  activeWorkspace = workspaceId;
}

export function currentApiWorkspace(): string {
  return activeWorkspace;
}

function cacheKey(scope: string, path: string): string {
  return `${CACHE_PREFIX}${scope || "global"}.${path}`;
}

function readCacheFor<T>(scope: string, path: string): T | null {
  try {
    const raw = localStorage.getItem(cacheKey(scope, path));
    return raw ? (JSON.parse(raw) as T) : null;
  } catch {
    return null;
  }
}

export function readCache<T>(path: string): T | null {
  return readCacheFor<T>("global", path);
}

export function clearWorkspaceCache(workspaceId: string): void {
  const prefix = `${CACHE_PREFIX}${workspaceId || "global"}.`;
  for (const key of Object.keys(localStorage)) {
    if (key.startsWith(prefix)) localStorage.removeItem(key);
  }
}

export function clearApiCache(): void {
  for (const key of Object.keys(localStorage)) {
    if (key.startsWith(CACHE_PREFIX)) localStorage.removeItem(key);
  }
}

async function request<T>(
  path: string,
  options: RequestInit = {},
  scopedWorkspace = "",
): Promise<T> {
  const scope = scopedWorkspace;
  const headers = new Headers(options.headers);
  headers.set("x-keres-pwa", "1");
  if (options.body && !(options.body instanceof Blob) && !headers.has("content-type")) {
    headers.set("content-type", "application/json");
  }
  const method = (options.method ?? "GET").toUpperCase();
  let response: Response;
  try {
    response = await fetch(`/api${path}`, {
      ...options,
      headers,
      credentials: "same-origin",
    });
  } catch (error) {
    if (method === "GET") {
      const cached = readCacheFor<T>(scope, path);
      if (cached !== null) return cached;
    }
    throw error;
  }
  if (response.status === 204) return undefined as T;
  const text = await response.text();
  let body: unknown = null;
  try {
    body = text ? JSON.parse(text) : null;
  } catch {
    body = null;
  }
  if (!response.ok) {
    const error = body as { code?: string; message?: string } | null;
    throw new ApiError(
      response.status,
      error?.code ?? `HTTP_${response.status}`,
      error?.message ?? "Keres could not complete that request.",
    );
  }
  if (method === "GET" && text.length < 1_500_000) {
    try {
      localStorage.setItem(cacheKey(scope, path), text);
    } catch {
      // Storage pressure must not break live responses.
    }
  }
  return body as T;
}

export function deviceId(): string {
  const key = "keres.remote.device";
  const existing = localStorage.getItem(key);
  if (existing) return existing;
  const value = `pwa_${crypto.randomUUID().replace(/-/g, "").slice(0, 24)}`;
  localStorage.setItem(key, value);
  return value;
}

export function sameOriginSocketUrl(url: string): string {
  try {
    const parsed = new URL(url);
    const scheme = window.location.protocol === "https:" ? "wss" : "ws";
    return `${scheme}://${window.location.host}/api${parsed.pathname}${parsed.search}`;
  } catch {
    return url;
  }
}

export const api = {
  signIn(email: string, deviceName: string) {
    return request<{ linkId: string; expiresAtMs: number }>("/v1/pwa/auth/start", {
      method: "POST",
      body: JSON.stringify({
        email,
        deviceId: deviceId(),
        deviceName,
        platform: navigator.platform || "web",
        appVersion: "0.1.0",
      }),
    });
  },
  pollSignIn(linkId: string) {
    return request<{
      status: "pending" | "complete";
      accountId?: string;
      displayLabel?: string;
      passkeyConfigured?: boolean;
      lockedUntilMs?: number;
    }>(`/v1/pwa/auth/poll?link_id=${encodeURIComponent(linkId)}`);
  },
  unlock(linkId: string, passkey: string, options?: { setup?: boolean; reset?: boolean }) {
    return request<SessionResponse>("/v1/pwa/auth/unlock", {
      method: "POST",
      body: JSON.stringify({ linkId, passkey, ...options }),
    });
  },
  passkeyLogin(passkey: string, deviceName: string) {
    return request<SessionResponse>("/v1/pwa/auth/passkey", {
      method: "POST",
      body: JSON.stringify({
        passkey,
        deviceId: deviceId(),
        deviceName,
        platform: navigator.platform || "web",
      }),
    });
  },
  remotePasskeys() {
    return request<{
      passkeys: Array<{
        id: string;
        label: string;
        deviceId: string;
        deviceName: string;
        createdAt: string;
        lastUsedAt: string | null;
      }>;
    }>("/v1/pwa/passkeys");
  },
  session() {
    return request<SessionResponse>("/v1/pwa/session");
  },
  logout() {
    return request<{ ok: true }>("/v1/pwa/logout", { method: "POST" });
  },
  devices() {
    return request<{ count: number; devices: import("./types").RemoteSession[] }>(
      "/v1/pwa/devices",
    );
  },
  revokeDevice(sessionId: string) {
    return request<{ ok: true }>(`/v1/pwa/devices/${encodeURIComponent(sessionId)}`, {
      method: "DELETE",
    });
  },
  setPasskey(newPasskey: string, currentPasskey?: string) {
    return request<{ ok: true; version: number }>("/v1/pwa/passkey", {
      method: "POST",
      body: JSON.stringify({ newPasskey, currentPasskey }),
    });
  },
  resetPasskey() {
    return request<{ ok: true }>("/v1/pwa/passkey", { method: "DELETE" });
  },
  pushKey() {
    return request<{ publicKey: string; configured: boolean }>("/v1/pwa/push/public-key");
  },
  pushStatus() {
    return request<{ configured: boolean; active: number; lastSeenAt: string | null }>(
      "/v1/pwa/push/status",
    );
  },
  testPush() {
    return request<{ ok: true; delivered: number; failed: number }>("/v1/pwa/push/test", {
      method: "POST",
      body: JSON.stringify({}),
    });
  },
  subscribePush(subscription: PushSubscriptionJSON) {
    return request<{ ok: true }>("/v1/pwa/push/subscribe", {
      method: "POST",
      body: JSON.stringify(subscription),
    });
  },
  unsubscribePush(endpoint: string) {
    return request<{ ok: true }>("/v1/pwa/push/subscribe", {
      method: "DELETE",
      body: JSON.stringify({ endpoint }),
    });
  },
  approvals(workspaceId = activeWorkspace) {
    return request<{ approvals: import("./types").ApprovalItem[] }>(
      `/v1/pwa/approvals?view=pending&workspaceId=${encodeURIComponent(workspaceId)}`,
      {},
      workspaceId,
    );
  },
  decideApproval(id: string, decision: "approved" | "denied", workspaceId = activeWorkspace) {
    return request<{ approval: import("./types").ApprovalItem }>(
      `/v1/pwa/approvals/${encodeURIComponent(id)}/decision?workspaceId=${encodeURIComponent(workspaceId)}`,
      { method: "POST", body: JSON.stringify({ decision }) },
      workspaceId,
    );
  },
  alerts(view: "current" | "past" = "current", workspaceId = activeWorkspace) {
    return request<{ alerts: AlertItem[]; broadcasts: BroadcastItem[] }>(
      `/v1/pwa/alerts?view=${view}&workspaceId=${encodeURIComponent(workspaceId)}`,
      {},
      workspaceId,
    );
  },
  clearPastAlerts(workspaceId = activeWorkspace) {
    return request<{ ok: true }>(
      `/v1/pwa/alerts/clear-past?workspaceId=${encodeURIComponent(workspaceId)}`,
      { method: "POST" },
      workspaceId,
    );
  },
  clearJobs(workspaceId = activeWorkspace) {
    return request<{ cleared: number }>(
      "/v1/cloud/jobs/clear",
      { method: "POST", body: JSON.stringify({ workspaceId }) },
      workspaceId,
    );
  },
  deleteJob(jobId: string, workspaceId = activeWorkspace) {
    return request<{ ok: true }>(
      `/v1/cloud/jobs/${encodeURIComponent(jobId)}?workspaceId=${encodeURIComponent(workspaceId)}`,
      { method: "DELETE" },
      workspaceId,
    );
  },
  acknowledgeAlert(id: string, workspaceId = activeWorkspace) {
    return request<{ alert: AlertItem }>(
      `/v1/pwa/alerts/${encodeURIComponent(id)}/acknowledge?workspaceId=${encodeURIComponent(workspaceId)}`,
      { method: "POST" },
      workspaceId,
    );
  },
  resolveAlert(id: string, workspaceId = activeWorkspace) {
    return request<{ alert: AlertItem }>(
      `/v1/pwa/alerts/${encodeURIComponent(id)}/resolve?workspaceId=${encodeURIComponent(workspaceId)}`,
      { method: "POST" },
      workspaceId,
    );
  },
  readBroadcast(id: string) {
    return request<{ ok: true }>(`/v1/pwa/alerts/${encodeURIComponent(id)}/read`, {
      method: "POST",
    });
  },
  archiveRun(scheduleId: string) {
    return request<{ ok: true }>(
      `/v1/pwa/schedules/${encodeURIComponent(scheduleId)}/alerts/archive-run`,
      { method: "POST" },
    );
  },
  orgs() {
    return request<{
      organizations: Array<{
        org: { orgId: string; name: string; plan: string };
        role: string;
        workspaces: Array<{
          workspaceId: string;
          orgId: string;
          name: string;
          status: string;
          personal: boolean;
          role: string;
        }>;
      }>;
    }>("/v1/orgs");
  },
  orgCredits(orgId: string) {
    return request<{
      wallet: { balanceCredits: number; reservedCredits: number };
      ledger: Array<{ kind: string; credits: number }>;
    }>(`/v1/orgs/${encodeURIComponent(orgId)}/credits`);
  },
  billingCatalog() {
    return request<{
      provider: string;
      configured: boolean;
      products: Array<{
        sku: string;
        kind: "plan" | "pack" | "addon";
        name: string;
        priceCents: number;
        credits: number;
        bonusPercent: number;
        workspaceLimit?: number;
        alwaysOnIncluded?: number;
        period?: string;
      }>;
    }>("/v1/billing/catalog");
  },
  billingCheckout(sku: string, quantity: number, orgId?: string) {
    return request<{ url: string }>("/v1/billing/checkout", {
      method: "POST",
      body: JSON.stringify({ sku, quantity, orgId }),
    });
  },
  cloudStatus(workspaceId = activeWorkspace) {
    return request<CloudStatus>(
      `/v1/cloud/status?workspaceId=${encodeURIComponent(workspaceId)}`,
      {},
      workspaceId,
    );
  },
  tasks(workspaceId = activeWorkspace) {
    return request<{ tasks: CloudTask[] }>(
      `/v1/cloud/tasks?workspaceId=${encodeURIComponent(workspaceId)}`,
      {},
      workspaceId,
    );
  },
  syncSchedule(input: {
    workspaceId: string;
    taskId: string;
    taskName: string;
    scheduleLabel: string;
    profileGroupId: string;
    recurrence: string;
    periodMs: number;
    runAtMs: number;
    timezone: string;
    missedPolicy: string;
    definition: unknown;
    alertPolicy: AlertPolicy;
  }) {
    return request<CloudSchedule>(
      "/v1/cloud/schedules/sync",
      {
        method: "POST",
        body: JSON.stringify(input),
      },
      input.workspaceId,
    );
  },
  scheduleAction(scheduleId: string, action: "pause" | "resume") {
    return request<CloudSchedule>(
      `/v1/cloud/schedules/${encodeURIComponent(scheduleId)}/${action}`,
      { method: "POST" },
    );
  },
  deleteSchedule(scheduleId: string) {
    return request<{ ok: true }>(`/v1/cloud/schedules/${encodeURIComponent(scheduleId)}`, {
      method: "DELETE",
    });
  },
  runNow(taskId: string, taskName: string, profileGroupId: string, workspaceId = activeWorkspace) {
    return request<CloudJob>(
      "/v1/cloud/run-now",
      {
        method: "POST",
        body: JSON.stringify({ taskId, taskName, profileGroupId, workspaceId }),
      },
      workspaceId,
    );
  },
  cancelJob(jobId: string, workspaceId = activeWorkspace) {
    return request<CloudJob>(
      `/v1/cloud/jobs/${encodeURIComponent(jobId)}/cancel`,
      { method: "POST" },
      workspaceId,
    );
  },
  remoteLogin(
    machineId: string,
    profileId: string,
    loginUrl = "about:blank",
    mobile = false,
    viewport?: { width: number; height: number; dpr?: number },
  ) {
    return request<RemoteLogin>("/v1/cloud/remote-login", {
      method: "POST",
      body: JSON.stringify({
        machineId,
        profileId,
        loginUrl,
        mobile,
        viewportWidth: viewport?.width,
        viewportHeight: viewport?.height,
        viewportDpr: viewport?.dpr,
      }),
    });
  },
  heartbeatRemoteLogin(sessionId: string, token: string) {
    return request<RemoteLoginStatus>(
      `/v1/cloud/remote-login/${encodeURIComponent(sessionId)}/heartbeat`,
      { method: "POST", body: JSON.stringify({ token }) },
    );
  },
  closeRemoteLogin(sessionId: string, skipSave = false) {
    return request<{ sessionId: string }>(
      `/v1/cloud/remote-login/${encodeURIComponent(sessionId)}/close`,
      { method: "POST", keepalive: true, body: JSON.stringify({ skipSave }) },
    );
  },
  retryRemoteLoginSave(sessionId: string, token: string) {
    return request<RemoteLoginStatus>(
      `/v1/cloud/remote-login/${encodeURIComponent(sessionId)}/retry-save`,
      { method: "POST", body: JSON.stringify({ token }) },
    );
  },
  files(path: string, workspaceId = activeWorkspace) {
    return request<CloudFilesList>(
      `/v1/cloud/files?path=${encodeURIComponent(path)}&workspaceId=${encodeURIComponent(workspaceId)}`,
      {},
      workspaceId,
    );
  },
  mkdir(path: string, workspaceId = activeWorkspace) {
    return request<CloudFileEntry>(
      "/v1/cloud/files/folder",
      {
        method: "POST",
        body: JSON.stringify({ path, workspaceId }),
      },
      workspaceId,
    );
  },
  deleteFile(path: string, workspaceId = activeWorkspace) {
    return request<{ ok: true; deleted: number }>(
      `/v1/cloud/files?path=${encodeURIComponent(path)}&workspaceId=${encodeURIComponent(workspaceId)}`,
      { method: "DELETE" },
      workspaceId,
    );
  },
  copyFile(from: string, to: string, workspaceId = activeWorkspace) {
    return request<{ ok: true; path: string }>(
      "/v1/cloud/files/copy",
      {
        method: "POST",
        body: JSON.stringify({ from, to, workspaceId }),
      },
      workspaceId,
    );
  },
  moveFile(from: string, to: string, workspaceId = activeWorkspace) {
    return request<{ ok: true; path: string }>(
      "/v1/cloud/files/move",
      {
        method: "POST",
        body: JSON.stringify({ from, to, workspaceId }),
      },
      workspaceId,
    );
  },
  upload(path: string, file: File, workspaceId = activeWorkspace) {
    return request<CloudFileEntry>(
      `/v1/cloud/files/upload?path=${encodeURIComponent(path)}&workspaceId=${encodeURIComponent(workspaceId)}`,
      {
        method: "POST",
        body: file,
        headers: {
          "content-type": file.type || "application/octet-stream",
        },
      },
      workspaceId,
    );
  },
  downloadUrl(path: string, workspaceId = activeWorkspace): string {
    return `/api/v1/cloud/files/download?path=${encodeURIComponent(path)}&workspaceId=${encodeURIComponent(workspaceId)}`;
  },
  checkout(productKey: string) {
    return request<{ url: string }>("/v1/billing/checkout", {
      method: "POST",
      body: JSON.stringify({ productKey, quantity: 1 }),
    });
  },
};
