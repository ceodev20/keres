/**
 * Keres Cloud control-plane client.
 *
 * This is the same HTTP API the desktop app uses. It is intentionally
 * separate from the local browser gateway: cloud machines are account
 * resources, not browser sessions on this device.
 *
 * Authentication is a Keres account access token. Never log it; pass it via
 * the KERES_CLOUD_TOKEN environment variable or the constructor.
 */

export interface CloudClientOptions {
  /** Defaults to https://api.keresruntime.com */
  baseUrl?: string;
  /** Keres account access token. */
  token: string;
  timeoutMs?: number;
}

export interface CloudStatus {
  enabled: boolean;
  machines: Array<Record<string, unknown>>;
  jobs: CloudJob[];
  schedules: CloudSchedule[];
  usageMinutes: number;
  usage?: { jobMinutes: number; interactiveMinutes: number; remainingMinutes: number };
  periodStartMs?: number;
  caps: Record<string, unknown>;
  addons?: Record<string, unknown>;
}

export interface CloudJob {
  jobId: string;
  machineId: string;
  taskId: string;
  taskName?: string;
  scheduleLabel?: string;
  occurrenceId: string;
  kind: "scheduled" | "manual" | "interactive";
  state: string;
  errorCode?: string | null;
  summary?: string;
  createdAtMs: number;
  startedAtMs?: number | null;
  finishedAtMs?: number | null;
}

export interface CloudSchedule {
  scheduleId: string;
  taskId: string;
  taskName?: string;
  scheduleLabel?: string;
  profileGroupId: string;
  recurrence: string;
  periodMs: number;
  runAtMs: number;
  wakeAtMs: number;
  endAtMs?: number | null;
  timezone: string;
  missedPolicy: string;
  state: string;
  lastFiredAtMs?: number;
  lastError?: string;
  missedCount?: number;
}

export interface CloudFileEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  updatedMs: number;
  contentType?: string | null;
}

export interface CloudFilesList {
  path: string;
  entries: CloudFileEntry[];
  usageBytes: number;
  quotaBytes: number;
}

export interface CloudScheduleInput {
  taskId: string;
  taskName?: string;
  scheduleLabel?: string;
  profileGroupId: string;
  recurrence: string;
  periodMs: number;
  runAtMs: number;
  endAtMs?: number | null;
  timezone: string;
  missedPolicy: "skip" | "run_on_recovery";
  definition?: Record<string, unknown> | null;
}

export interface CloudSyncProfileInput {
  profileGroupId: string;
  /** Encrypted `.kbundle` bytes produced by the desktop/CLI. */
  bundle: Uint8Array;
  keyMode?: "device" | "escrow";
  /** Required for escrow: the base64 data key. */
  dataKeyB64?: string;
  revision?: number;
}

export interface CloudRemoteLogin {
  sessionId: string;
  viewUrl: string;
  websocketUrl?: string;
  token: string;
  expiresAtMs: number;
}

export class CloudApiError extends Error {
  constructor(
    public readonly code: string,
    message: string,
    public readonly status: number,
  ) {
    super(message);
    this.name = "CloudApiError";
  }
}

export class KeresCloudClient {
  private readonly baseUrl: string;
  private readonly token: string;
  private readonly timeoutMs: number;

  constructor(options: CloudClientOptions) {
    this.baseUrl = (options.baseUrl ?? "https://api.keresruntime.com").replace(/\/$/, "");
    this.token = options.token;
    this.timeoutMs = options.timeoutMs ?? 60_000;
  }

  private async request<T>(
    method: string,
    path: string,
    body?: unknown,
    raw?: Uint8Array,
    accept?: "json" | "bytes",
    contentType?: string,
  ): Promise<T> {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), this.timeoutMs);
    try {
      const headers: Record<string, string> = {
        authorization: `Bearer ${this.token}`,
      };
      let payload: RequestInit["body"] | undefined;
      if (raw) {
        headers["content-type"] = contentType ?? "application/octet-stream";
        payload = raw;
      } else if (body !== undefined) {
        headers["content-type"] = "application/json";
        payload = JSON.stringify(body);
      }
      const response = await fetch(`${this.baseUrl}${path}`, {
        method,
        headers,
        body: payload,
        signal: controller.signal,
      });
      if (!response.ok) {
        let code = "CLOUD_REQUEST_FAILED";
        let message = `Keres Cloud answered HTTP ${response.status}`;
        try {
          const parsed = (await response.json()) as { code?: string; message?: string };
          if (parsed.code) code = parsed.code;
          if (parsed.message) message = parsed.message;
        } catch {
          // Non-JSON error body: keep the status-only message.
        }
        throw new CloudApiError(code, message, response.status);
      }
      if (accept === "bytes") {
        return new Uint8Array(await response.arrayBuffer()) as unknown as T;
      }
      return (await response.json()) as T;
    } finally {
      clearTimeout(timer);
    }
  }

  status(): Promise<CloudStatus> {
    return this.request("GET", "/v1/cloud/status");
  }

  usage(): Promise<Record<string, unknown>> {
    return this.request("GET", "/v1/cloud/usage");
  }

  enable(input: {
    profileGroupId: string;
    pack?: "efficient" | "balanced" | "power";
    keyMode?: "device" | "escrow";
    region?: string;
    size?: string;
  }): Promise<Record<string, unknown>> {
    return this.request("POST", "/v1/cloud/enable", {
      mode: "managed",
      profileGroupId: input.profileGroupId,
      cloudPack: input.pack ?? "balanced",
      keyMode: input.keyMode ?? "escrow",
      region: input.region ?? "fra",
      size: input.size ?? "standard",
    });
  }

  disable(machineId: string): Promise<void> {
    return this.request("POST", "/v1/cloud/disable", { machineId });
  }

  remove(machineId: string): Promise<void> {
    return this.request("POST", "/v1/cloud/remove", { machineId });
  }

  async syncProfile(input: CloudSyncProfileInput): Promise<string> {
    const digest = await crypto.subtle.digest("SHA-256", input.bundle);
    const sha256 = Array.from(new Uint8Array(digest), (byte) =>
      byte.toString(16).padStart(2, "0"),
    ).join("");
    const keyMode = input.keyMode ?? "device";
    const synced = await this.request<{ bundleId: string; uploadPath: string }>(
      "POST",
      "/v1/cloud/profiles/sync",
      {
        profileGroupId: input.profileGroupId,
        revision: input.revision ?? 1,
        sha256,
        bytes: input.bundle.byteLength,
        keyMode,
        dataKeyB64: keyMode === "escrow" ? input.dataKeyB64 : undefined,
      },
    );
    await this.request("POST", synced.uploadPath, undefined, input.bundle);
    return synced.bundleId;
  }

  syncSchedule(input: CloudScheduleInput): Promise<CloudSchedule> {
    return this.request("POST", "/v1/cloud/schedules/sync", input);
  }

  setScheduleState(scheduleId: string, action: "pause" | "resume"): Promise<CloudSchedule> {
    return this.request("POST", `/v1/cloud/schedules/${encodeURIComponent(scheduleId)}/${action}`);
  }

  deleteSchedule(scheduleId: string): Promise<void> {
    return this.request("DELETE", `/v1/cloud/schedules/${encodeURIComponent(scheduleId)}`);
  }

  runNow(input: { taskId: string; taskName?: string; profileGroupId: string }): Promise<CloudJob> {
    return this.request("POST", "/v1/cloud/run-now", input);
  }

  cancelJob(jobId: string): Promise<CloudJob> {
    return this.request("POST", `/v1/cloud/jobs/${encodeURIComponent(jobId)}/cancel`);
  }

  clearJobs(): Promise<{ cleared: number }> {
    return this.request("POST", "/v1/cloud/jobs/clear");
  }

  filesList(path = ""): Promise<CloudFilesList> {
    return this.request("GET", `/v1/cloud/files?path=${encodeURIComponent(path)}`);
  }

  filesUpload(path: string, bytes: Uint8Array, contentType?: string): Promise<CloudFileEntry> {
    return this.request(
      "POST",
      `/v1/cloud/files/upload?path=${encodeURIComponent(path)}`,
      undefined,
      bytes,
      undefined,
      contentType,
    );
  }

  filesDownload(path: string): Promise<Uint8Array> {
    return this.request(
      "GET",
      `/v1/cloud/files/download?path=${encodeURIComponent(path)}`,
      undefined,
      undefined,
      "bytes",
    );
  }

  filesDelete(path: string): Promise<{ deleted: number }> {
    return this.request("DELETE", `/v1/cloud/files?path=${encodeURIComponent(path)}`);
  }

  filesMkdir(path: string): Promise<CloudFileEntry> {
    return this.request("POST", "/v1/cloud/files/folder", { path });
  }

  filesCopy(from: string, to: string): Promise<{ path: string }> {
    return this.request("POST", "/v1/cloud/files/copy", { from, to });
  }

  filesMove(from: string, to: string): Promise<{ path: string }> {
    return this.request("POST", "/v1/cloud/files/move", { from, to });
  }

  remoteLogin(
    machineId: string,
    profileId: string,
    loginUrl = "about:blank",
  ): Promise<CloudRemoteLogin> {
    return this.request("POST", "/v1/cloud/remote-login", {
      machineId,
      profileId,
      reason: "session_expired",
      loginUrl,
    });
  }

  closeRemoteLogin(sessionId: string): Promise<void> {
    return this.request("POST", `/v1/cloud/remote-login/${encodeURIComponent(sessionId)}/close`);
  }

  enrollServer(profileGroupId: string): Promise<Record<string, unknown>> {
    return this.request("POST", "/v1/cloud/enroll", { profileGroupId });
  }

  checkout(product: "base" | "compute" | "storage" | "compute_once" | "storage_once"): Promise<{
    url: string;
  }> {
    return this.request("POST", "/v1/cloud/checkout", { product, quantity: 1 });
  }
}
