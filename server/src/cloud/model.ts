// Keres Cloud control-plane model (Stage 31A, ADR-060).
// Service data only: identifiers, job metadata, usage, and encrypted bundle
// references. Never plaintext profile contents, cookies, or task outputs.

export type CloudMachineState = "stopped" | "waking" | "running" | "idle" | "stopping" | "error";

export type CloudJobState =
  | "queued"
  | "waking"
  | "claimed"
  | "running"
  | "completed"
  | "failed"
  | "needs_login"
  | "needs_unlock"
  | "cancelled"
  | "missed";

export type CloudSessionState = "pending" | "active" | "closed" | "expired";

export type CloudConnectionMode = "automatic" | "fixed";

export interface CloudInteractiveLaunch {
  profileId: string;
  loginUrl: string;
  mobile: boolean;
  viewportWidth: number;
  viewportHeight: number;
  viewportDpr: number;
  x11Mode: string;
  transport: "selkies" | "novnc";
  streamOrigin: string;
  bundleId: string;
  bundleDownloadPath: string;
  bundleSource?: "desktop" | "cloud" | "";
  workspaceId: string;
  imageVersion: string;
  maxMinutes?: number;
}

export interface CloudMachine {
  machineId: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  /** `fly` (managed) or `byo` (self-hosted runner). */
  provider: string;
  providerMachineId: string;
  volumeId: string;
  profileGroupId: string;
  region: string;
  size: string;
  volumeGb: number;
  keyMode: "device" | "escrow";
  executionMode: "persistent" | "ephemeral";
  /** Workspace runner kept awake for live watches (monthly add-on or BYO). */
  alwaysOn?: boolean;
  /** User-facing connection choice: automatic (dynamic IP) or fixed IP. */
  connectionMode?: CloudConnectionMode;
  /** Static egress IPv4 assigned to this workspace app, when fixed. */
  fixedIp?: string;
  /** Fly app that owns this machine. Fixed-IP workspaces get their own app. */
  workspaceAppName?: string;
  /** Public HTTPS origin of a self-hosted runner used for browser streaming. */
  publicBaseUrl?: string;
  /** Last time fixed-IP/network usage was settled, in epoch milliseconds. */
  networkBilledAtMs?: number;
  state: CloudMachineState;
  imageVersion: string;
  /** Version reported by `runner/ready`; empty until the runner checks in. */
  runnerVersion: string;
  /** Highest task schema this runner can load. 0 means an older runner. */
  taskSchemaVersion: number;
  readyAtMs: number;
  tokenHash: string;
  tokenExpiresAtMs: number;
  lastWakeAtMs: number;
  lastSleepAtMs: number;
  createdAtMs: number;
  updatedAtMs: number;
}

/**
 * Declarative schedule definition stored with a cloud schedule. The control
 * plane resolves this against the schedule's IANA timezone on every advance,
 * so device timezone, cloud region, and DST cannot shift a run. This mirrors
 * the desktop's authoring model minus its runtime cursor.
 */
export interface CloudScheduleDefinition {
  kind: "once" | "daily" | "weekly" | "monthly" | "interval" | "cron";
  timezone: string;
  utcOffsetMinutes?: number;
  runAtMs?: number | null;
  hour?: number | null;
  minute?: number | null;
  daysOfWeek?: number[];
  dayOfMonth?: number | null;
  monthPolicy?: "skip" | "run_last_day";
  intervalMs?: number | null;
  anchorMs?: number | null;
  cronExpr?: string | null;
  startAtMs?: number | null;
  endAtMs?: number | null;
}

export interface CloudSchedule {
  scheduleId: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  machineId: string;
  taskId: string;
  /** Human-readable task name snapshot (survives task rename/delete). */
  taskName: string;
  /** Human-readable schedule summary, e.g. "Every day at 09:00". */
  scheduleLabel: string;
  profileGroupId: string;
  recurrence: string;
  periodMs: number;
  runAtMs: number;
  wakeAtMs: number;
  endAtMs: number | null;
  timezone: string;
  missedPolicy: "skip" | "run_on_recovery";
  state: "queued" | "fired" | "expired" | "paused";
  /** Full authoring definition; server-computed occurrences are derived from it. */
  definition: CloudScheduleDefinition | null;
  /** Alert destinations/events; metadata only. */
  alertPolicy?: Record<string, unknown> | null;
  lastFiredAtMs: number;
  lastError: string;
  missedCount: number;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface CloudJob {
  jobId: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  machineId: string;
  taskId: string;
  /** Human-readable task name snapshot (survives task rename/delete). */
  taskName: string;
  /** Human-readable schedule label for scheduled runs; "Run now" for manual. */
  scheduleLabel: string;
  occurrenceId: string;
  kind: "scheduled" | "manual" | "interactive" | "event";
  state: CloudJobState;
  bundleId: string | null;
  jobTokenHash: string;
  deadlineMs: number;
  /** Earliest instant the runner may start executing (the scheduled time). */
  notBeforeMs: number;
  leaseExpiresAtMs: number;
  createdAtMs: number;
  startedAtMs: number | null;
  finishedAtMs: number | null;
  errorCode: string | null;
  summary: string;
  /** Latest durable runner phase reported with a heartbeat. */
  progressPhase?: string;
  progressUpdatedAtMs?: number;
  /** Private failure screenshot/URL/profile context for page recovery. */
  failureContext?: Record<string, unknown> | null;
  /** Event trigger origin; runner-only variables are never listed publicly. */
  triggerId?: string;
  triggerEventId?: string;
  triggerVars?: Record<string, string>;
}

export interface CloudUsageEntry {
  id: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  machineId: string;
  jobId: string;
  startedAtMs: number;
  endedAtMs: number;
  seconds: number;
  kind?: "job" | "interactive" | "machine";
}

export interface CloudNetworkUsage {
  id: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  appName: string;
  region: string;
  kind: "fixed_ip" | "data";
  bytes: number;
  hours: number;
  providerCostMicros: number;
  credits: number;
  periodStartMs: number;
  periodEndMs: number;
  createdAtMs: number;
}

export interface CloudKeyEnvelope {
  mode: "device" | "escrow";
  kdf: {
    algorithm: string;
    mCostKib: number;
    tCost: number;
    pCost: number;
    saltB64: string;
  };
  nonceB64: string;
  wrappedKeyB64: string;
  createdAtMs: number;
  revokedAtMs: number | null;
}

export interface CloudBundle {
  bundleId: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  profileGroupId: string;
  revision: number;
  sha256: string;
  bytes: number;
  objectKey: string;
  keyEnvelope: CloudKeyEnvelope;
  /** Where this bundle came from. Cloud bundles carry browser state changes. */
  source?: "desktop" | "cloud";
  /** Workspace bundles include tasks/workflows; profile bundles only carry browser state. */
  bundleScope?: "workspace" | "profile";
  /** Bundle this cloud-state upload was based on (stale-upload protection). */
  baseBundleId?: string;
  createdAtMs: number;
  revokedAtMs: number | null;
}

export interface CloudSession {
  sessionId: string;
  accountId: string;
  orgId: string;
  workspaceId: string;
  machineId: string;
  tokenHash: string;
  purpose: "remote_login";
  state: CloudSessionState;
  /** Set by the first real VNC/control WebSocket upgrade; 0 = never connected. */
  connectedAtMs: number;
  lastSeenAtMs: number;
  expiresAtMs: number;
  /** Bundle uploaded by the runner when this interactive session closed. */
  stateBundleId?: string;
  stateSyncedAtMs?: number;
  /** Explicit profile-state save lifecycle for interactive sessions. */
  stateStatus?: "none" | "saving" | "saved" | "failed";
  stateError?: string;
  stateSavedAtMs?: number;
  /** When the user closed/expired the session; drives save timeout/cleanup. */
  closedAtMs?: number;
  /** Startup progress reported by the runner (`booting`, `browser_ready`, ...). */
  phase?: string;
  /** Safe failure code/message reported by the runner. */
  errorCode?: string;
  errorMessage?: string;
  /** Non-secret launch configuration for self-hosted interactive sessions. */
  launchConfig?: CloudInteractiveLaunch | null;
  /** When a BYO runner claimed this interactive session for execution. */
  runnerClaimedAtMs?: number;
  /** Runner-reported save phase (e.g. capturing, uploading, retrying, saved). */
  saveProgress?: string;
  saveProgressAtMs?: number;
  /** Set by retry-save so a still-running runner re-uploads its saved bundle. */
  saveRetryRequestedAtMs?: number;
  createdAtMs: number;
}

export interface CloudWorkspaceSettings {
  accountId: string;
  workspaceId: string;
  maxJobMinutes: number;
  browserSessionMinutes: number;
  defaultProfileId: string;
  updatedAtMs: number;
}

export const CLOUD_SETTINGS_DEFAULTS = {
  maxJobMinutes: 5,
  browserSessionMinutes: 30,
  defaultProfileId: "",
};

export interface CloudCaps {
  monthlyMinutes: number;
  maxJobMinutes: number;
  wakeBufferMs: number;
  bootDeadlineMs: number;
  volumeGb?: number;
  cloudFilesQuotaBytes?: number;
}

export const DEFAULT_CAPS: CloudCaps = {
  monthlyMinutes: 600,
  maxJobMinutes: 5,
  wakeBufferMs: 60_000,
  bootDeadlineMs: 120_000,
};

export const CLOUD_ID_RE = /^[A-Za-z0-9:._-]{1,128}$/;

export function validCloudId(value: unknown): value is string {
  return typeof value === "string" && CLOUD_ID_RE.test(value);
}
