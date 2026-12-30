export interface Entitlement {
  plan: "free" | "plus" | "pro";
  cloudEnabled: boolean;
  profileCap: number | null;
  cloudPack?: string;
  computeMinutesLimit?: number;
  volumeGb?: number;
  cloudFilesQuotaBytes?: number;
}

export interface RemoteSession {
  sessionId: string;
  deviceId: string;
  deviceName: string;
  platform: string;
  browser: string;
  country: string;
  createdAt: string;
  lastSeenAt: string;
  expiresAt: string;
  current: boolean;
}

export interface SessionResponse {
  accountId: string;
  deviceId: string;
  displayLabel: string;
  entitlement: Entitlement | null;
  planSku?: string;
  passkeyConfigured: boolean;
  session: RemoteSession;
}

export interface CloudMachine {
  machineId: string;
  provider: string;
  profileGroupId: string;
  region: string;
  size: string;
  state: string;
  keyMode: "device" | "escrow";
  imageVersion: string;
  lastWakeAtMs?: number;
  lastSleepAtMs?: number;
  specs?: { cpu: string; memoryMb: number; storageGb: number; region: string };
}

export interface CloudJob {
  jobId: string;
  machineId: string;
  taskId: string;
  taskName: string;
  scheduleLabel: string;
  state: string;
  errorCode: string | null;
  summary: string;
  progressPhase?: string;
  progressUpdatedAtMs?: number;
  failureContext?: {
    profileId?: string;
    failureUrl?: string;
    startUrl?: string;
    screenshotPath?: string;
    summary?: string;
    errorCode?: string;
    capturedAtMs?: number;
  } | null;
  createdAtMs: number;
  startedAtMs: number | null;
  finishedAtMs: number | null;
}

export interface CloudScheduleDefinition {
  kind: "once" | "daily" | "weekly" | "monthly" | "interval" | "cron";
  timezone: string;
  utcOffsetMinutes?: number;
  runAtMs?: number | null;
  hour?: number | null;
  minute?: number | null;
  daysOfWeek?: number[];
  dayOfMonth?: number | null;
  intervalMs?: number | null;
  startAtMs?: number | null;
  endAtMs?: number | null;
}

export interface AlertPolicy {
  events: string[];
  destinations: string[];
  autoArchive: "next_run" | "until_resolved";
}

export interface CloudSchedule {
  scheduleId: string;
  taskId: string;
  taskName: string;
  scheduleLabel: string;
  profileGroupId: string;
  recurrence: string;
  runAtMs: number;
  wakeAtMs: number;
  timezone: string;
  state: "queued" | "fired" | "expired" | "paused";
  missedPolicy: string;
  lastFiredAtMs: number;
  lastError: string;
  missedCount: number;
  alertPolicy?: AlertPolicy | null;
}

export interface CloudProfile {
  profileId: string;
  profileName: string;
  engine: string;
}

export interface CloudWorkspaceSettings {
  accountId: string;
  workspaceId: string;
  maxJobMinutes: number;
  browserSessionMinutes: number;
  defaultProfileId: string;
  updatedAtMs: number;
}

export interface CloudStatus {
  enabled: boolean;
  settings?: CloudWorkspaceSettings;
  machines: CloudMachine[];
  profiles?: CloudProfile[];
  jobs: CloudJob[];
  schedules: CloudSchedule[];
  usageMinutes: number;
  usage: {
    jobMinutes: number;
    interactiveMinutes: number;
    machineMinutes?: number;
    overlapMinutes?: number;
    remainingMinutes: number;
    days?: Array<{
      day: string;
      minutes: number;
      jobMinutes: number;
      interactiveMinutes: number;
    }>;
  };
  periodStartMs: number;
  caps: {
    monthlyMinutes: number;
    maxJobMinutes: number;
    cloudFilesQuotaBytes?: number;
  };
  addons?: {
    pack: string;
    cloudFilesUsageBytes: number;
    cloudFilesQuotaBytes: number;
    periodEndMs: number;
  };
}

export interface CloudTask {
  taskId: string;
  taskName: string;
  profileGroupId: string;
  updatedAt: string;
}

export interface RemoteLogin {
  sessionId: string;
  transport?: "selkies" | "novnc";
  streamUrl?: string;
  viewUrl: string;
  websocketUrl?: string;
  controlUrl?: string;
  wsUrl?: string;
  token: string;
  expiresAtMs: number;
}

export interface AlertItem {
  id: string;
  kind: string;
  severity: "info" | "success" | "warning" | "error" | "critical";
  state: "open" | "acknowledged" | "resolved" | "superseded" | "expired";
  scheduleId: string;
  taskId: string;
  taskName: string;
  runId: string;
  runNumber: number;
  title: string;
  body: string;
  deepLink: string;
  errorCode: string;
  occurrences: number;
  createdAt: string;
  lastSeenAt: string;
}

export interface ApprovalItem {
  id: string;
  workspaceId: string;
  executionId: string;
  agentId: string;
  tool: string;
  risk: string;
  reason: string;
  preview: string;
  state: "pending" | "approved" | "denied" | "cancelled" | "expired";
  createdAt: string;
  expiresAt: string;
  decidedAt: string | null;
  decidedBy: string;
}

export interface BroadcastItem {
  id: string;
  kind: "admin";
  severity: string;
  priority: string;
  title: string;
  body: string;
  link: string | null;
  createdAtMs: number;
  read: boolean;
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

export interface AppNotification {
  id: string;
  kind: string;
  title: string;
  body: string;
  severity: "info" | "success" | "warning" | "error" | "critical";
  priority?: string;
  link?: string | null;
  createdAtMs?: number;
  createdAt?: string;
  read?: boolean;
}
export interface RemoteLoginStatus {
  sessionId: string;
  state: string;
  phase?: string;
  errorCode?: string;
  errorMessage?: string;
  expiresAtMs: number;
  stateStatus?: string;
  stateError?: string;
  stateSavedAtMs?: number;
  streamAvailable?: boolean;
  streamErrorCode?: string;
  streamErrorMessage?: string;
  saveProgress?: string;
  saveRetryAvailable?: boolean;
}
