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

export interface CloudMachine {
  machineId: string;
  accountId: string;
  provider: string;
  providerMachineId: string;
  volumeId: string;
  profileGroupId: string;
  region: string;
  size: string;
  volumeGb: number;
  keyMode: "device" | "escrow";
  state: CloudMachineState;
  imageVersion: string;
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
  machineId: string;
  taskId: string;
  /** Human-readable task name snapshot (survives task rename/delete). */
  taskName: string;
  /** Human-readable schedule label for scheduled runs; "Run now" for manual. */
  scheduleLabel: string;
  occurrenceId: string;
  kind: "scheduled" | "manual" | "interactive";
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
}

export interface CloudUsageEntry {
  id: string;
  accountId: string;
  machineId: string;
  jobId: string;
  startedAtMs: number;
  endedAtMs: number;
  seconds: number;
  kind?: "job" | "interactive" | "machine";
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
  profileGroupId: string;
  revision: number;
  sha256: string;
  bytes: number;
  objectKey: string;
  keyEnvelope: CloudKeyEnvelope;
  createdAtMs: number;
  revokedAtMs: number | null;
}

export interface CloudSession {
  sessionId: string;
  accountId: string;
  machineId: string;
  tokenHash: string;
  purpose: "remote_login";
  state: CloudSessionState;
  expiresAtMs: number;
  createdAtMs: number;
}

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
