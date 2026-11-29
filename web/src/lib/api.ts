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

const CACHE_PREFIX = "keres.cache.v1.";

function cacheKey(path: string): string {
  return `${CACHE_PREFIX}${path}`;
}

export function readCache<T>(path: string): T | null {
  try {
    const raw = localStorage.getItem(cacheKey(path));
    return raw ? (JSON.parse(raw) as T) : null;
  } catch {
    return null;
  }
}

export function clearApiCache(): void {
  for (const key of Object.keys(localStorage)) {
    if (key.startsWith(CACHE_PREFIX)) localStorage.removeItem(key);
  }
}

async function request<T>(path: string, options: RequestInit = {}): Promise<T> {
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
      const cached = readCache<T>(path);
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
      localStorage.setItem(cacheKey(path), text);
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
  alerts(view: "current" | "past" = "current") {
    return request<{ alerts: AlertItem[]; broadcasts: BroadcastItem[] }>(
      `/v1/pwa/alerts?view=${view}`,
    );
  },
  clearPastAlerts() {
    return request<{ ok: true }>("/v1/pwa/alerts/clear-past", { method: "POST" });
  },
  clearJobs() {
    return request<{ cleared: number }>("/v1/cloud/jobs/clear", { method: "POST" });
  },
  acknowledgeAlert(id: string) {
    return request<{ alert: AlertItem }>(`/v1/pwa/alerts/${encodeURIComponent(id)}/acknowledge`, {
      method: "POST",
    });
  },
  resolveAlert(id: string) {
    return request<{ alert: AlertItem }>(`/v1/pwa/alerts/${encodeURIComponent(id)}/resolve`, {
      method: "POST",
    });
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
  cloudStatus() {
    return request<CloudStatus>("/v1/cloud/status");
  },
  tasks() {
    return request<{ tasks: CloudTask[] }>("/v1/cloud/tasks");
  },
  syncSchedule(input: {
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
    return request<CloudSchedule>("/v1/cloud/schedules/sync", {
      method: "POST",
      body: JSON.stringify(input),
    });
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
  runNow(taskId: string, taskName: string, profileGroupId: string) {
    return request<CloudJob>("/v1/cloud/run-now", {
      method: "POST",
      body: JSON.stringify({ taskId, taskName, profileGroupId }),
    });
  },
  remoteLogin(
    machineId: string,
    profileId: string,
    loginUrl = "about:blank",
    mobile = false,
    viewport?: { width: number; height: number },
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
      }),
    });
  },
  closeRemoteLogin(sessionId: string) {
    return request<{ sessionId: string }>(
      `/v1/cloud/remote-login/${encodeURIComponent(sessionId)}/close`,
      { method: "POST" },
    );
  },
  files(path: string) {
    return request<CloudFilesList>(`/v1/cloud/files?path=${encodeURIComponent(path)}`);
  },
  mkdir(path: string) {
    return request<CloudFileEntry>("/v1/cloud/files/folder", {
      method: "POST",
      body: JSON.stringify({ path }),
    });
  },
  deleteFile(path: string) {
    return request<{ ok: true; deleted: number }>(
      `/v1/cloud/files?path=${encodeURIComponent(path)}`,
      { method: "DELETE" },
    );
  },
  copyFile(from: string, to: string) {
    return request<{ ok: true; path: string }>("/v1/cloud/files/copy", {
      method: "POST",
      body: JSON.stringify({ from, to }),
    });
  },
  moveFile(from: string, to: string) {
    return request<{ ok: true; path: string }>("/v1/cloud/files/move", {
      method: "POST",
      body: JSON.stringify({ from, to }),
    });
  },
  upload(path: string, file: File) {
    return request<CloudFileEntry>(`/v1/cloud/files/upload?path=${encodeURIComponent(path)}`, {
      method: "POST",
      body: file,
      headers: {
        "content-type": file.type || "application/octet-stream",
      },
    });
  },
  downloadUrl(path: string): string {
    return `/api/v1/cloud/files/download?path=${encodeURIComponent(path)}`;
  },
  checkout(productKey: string) {
    return request<{ url: string }>("/v1/billing/checkout", {
      method: "POST",
      body: JSON.stringify({ productKey, quantity: 1 }),
    });
  },
};
