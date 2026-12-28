// Cloud control-plane service (Stage 31A, ADR-060).
// Pure orchestration: wake decisions, job lifecycle, usage, watchdog.
// The provider API and persistence are injected boundaries.

import {
  CLOUD_ID_RE,
  CLOUD_SETTINGS_DEFAULTS,
  DEFAULT_CAPS,
  type CloudBundle,
  type CloudWorkspaceSettings,
  type CloudCaps,
  type CloudJob,
  type CloudInteractiveLaunch,
  type CloudMachine,
  type CloudNetworkUsage,
  type CloudSchedule,
  type CloudScheduleDefinition,
  type CloudSession,
  type CloudUsageEntry,
  type CloudKeyEnvelope,
} from "./model.js";
import { packForSize } from "./packs.js";
import type { CloudProvider } from "./provider.js";
import type { CloudStore } from "./store.js";
import { deviceEnvelope, unwrapDataKey, wrapDataKey } from "./escrow.js";
import { isValidTimeZone, nextOccurrence } from "./timezone.js";

function unionSeconds(entries: CloudUsageEntry[]): number {
  const intervals = entries
    .filter((entry) => entry.endedAtMs > entry.startedAtMs)
    .map((entry) => [entry.startedAtMs, entry.endedAtMs] as const)
    .sort((a, b) => a[0] - b[0]);
  let total = 0;
  let start = 0;
  let end = 0;
  for (const [nextStart, nextEnd] of intervals) {
    if (start === 0) {
      start = nextStart;
      end = nextEnd;
      continue;
    }
    if (nextStart <= end) {
      end = Math.max(end, nextEnd);
    } else {
      total += end - start;
      start = nextStart;
      end = nextEnd;
    }
  }
  if (start !== 0) total += end - start;
  return Math.max(0, Math.floor(total / 1000));
}

export const CLOUD_TASK_GRACE_MS = 60 * 60 * 1000;
export const CLOUD_JOB_DEADLINE_MS = 5 * 60 * 1000;
export const CLOUD_BYO_JOB_DEADLINE_MS = 15 * 60 * 1000;
export const CLOUD_LEASE_MS = 2 * 60 * 1000;
export const CLOUD_WAKE_BUFFER_MS = 60 * 1000;
export const CLOUD_MACHINE_TOKEN_TTL_MS = 2 * 60 * 60 * 1000;
export const CLOUD_REMOTE_LOGIN_TTL_MS = 5 * 60 * 1000;
/** Maximum runner profile save time before the control plane fails it. */
export const CLOUD_INTERACTIVE_SAVE_TIMEOUT_MS = 5 * 60 * 1000;
/** Keep a failed/closed machine alive briefly so the user can retry save. */
export const CLOUD_SAVE_RETRY_GRACE_MS = 3 * 60 * 1000;
/** Highest task schema this control plane expects the runner to load. */
export const CLOUD_TASK_SCHEMA_VERSION = 5;

const SESSION_PHASES = new Set([
  "booting",
  "bundle_installed",
  "browser_starting",
  "browser_ready",
  "vnc_starting",
  "ready",
  "connected",
  "failed",
  "closed",
]);

/** Failures that happen before the task can execute. None of these should bill. */
function isPreExecutionFailure(input: { errorCode: string | null; summary: string }): boolean {
  const text = `${input.errorCode ?? ""} ${input.summary}`;
  return /TASK_DATA_CORRUPTED|TASK_SCHEMA_UNSUPPORTED|CLOUD_RUNNER_OUTDATED|CLOUD_NEEDS_UNLOCK|CLOUD_NEEDS_LOGIN/.test(
    text,
  );
}

export interface EnableCloudInput {
  mode: "managed";
  orgId?: string;
  workspaceId?: string;
  profileGroupId: string;
  region: string;
  size: string;
  volumeGb?: number;
  keyMode: "device" | "escrow";
  /** Persistent sleeping machine (default) or a fresh machine per run. */
  execution?: "persistent" | "ephemeral";
  /** Automatic uses a dynamic IP. Fixed creates a per-workspace app. */
  connectionMode?: "automatic" | "fixed";
  /** Keep the workspace runner awake for live watches. */
  alwaysOn?: boolean;
}

export interface CloudLocation {
  code: string;
  name: string;
  country: string;
  geoRegion: string;
  dataRateGroup: "standard" | "regional" | "premium";
  requiresPaidPlan: boolean;
}

export interface SyncScheduleInput {
  orgId?: string;
  workspaceId?: string;
  taskId: string;
  taskName?: string;
  scheduleLabel?: string;
  profileGroupId: string;
  recurrence: string;
  periodMs: number;
  runAtMs: number;
  endAtMs: number | null;
  timezone: string;
  missedPolicy: "skip" | "run_on_recovery";
  /** Authoritative wall-clock definition resolved server-side. */
  definition?: CloudScheduleDefinition | null;
  alertPolicy?: Record<string, unknown> | null;
}

export interface SyncBundleInput {
  orgId?: string;
  workspaceId?: string;
  profileGroupId: string;
  revision: number;
  sha256: string;
  bytes: number;
  keyMode?: "device" | "escrow";
  dataKeyB64?: string;
  keyEnvelope?: CloudKeyEnvelope;
  objectKey: string;
  source?: "desktop" | "cloud";
  bundleScope?: "workspace" | "profile";
  baseBundleId?: string;
}

export interface CloudAlertHooks {
  onRunStarted(input: {
    accountId: string;
    workspaceId: string;
    scheduleId: string;
    taskId: string;
    taskName: string;
    runId: string;
    runNumber: number;
    policy?: unknown;
  }): Promise<void>;
  onRunTerminal(input: {
    accountId: string;
    workspaceId: string;
    scheduleId: string;
    taskId: string;
    taskName: string;
    runId: string;
    runNumber: number;
    deepLink?: string;
    status: "completed" | "failed" | "missed" | "needs_login" | "needs_unlock" | "cancelled";
    errorCode?: string;
    summary?: string;
    policy?: unknown;
  }): Promise<void>;
}

export interface CloudCreditHooks {
  reserve(orgId: string, workspaceId: string, runId: string, creditWeight: number): Promise<void>;
  settle(
    orgId: string,
    workspaceId: string,
    runId: string,
    seconds: number,
    creditWeight: number,
    meta?: Record<string, unknown>,
  ): Promise<void>;
  release(orgId: string, workspaceId: string, runId: string): Promise<void>;
  chargeNetwork?(
    orgId: string,
    workspaceId: string,
    runId: string,
    providerCostUsd: number,
    breakdown: Record<string, unknown>,
  ): Promise<number>;
}

interface EphemeralSettlement {
  orgId: string;
  workspaceId: string;
  runId: string;
  creditWeight: number;
  mode: "job" | "interactive";
  finishedAtMs: number;
  jobId?: string;
  sessionId?: string;
}

export interface JobResultInput {
  status: CloudJob["state"];
  startedAtMs: number;
  finishedAtMs: number;
  summary: string;
  errorCode: string | null;
  failureContext?: Record<string, unknown> | null;
}

export interface RunnerProgress {
  phase: string;
  atMs: number;
}

export interface CloudAccountLimits {
  computeMinutes: number;
  volumeGb: number;
  cloudFilesBytes: number;
  /** Start of the current billing period (usage resets here). */
  periodStartMs: number;
}

export class CloudError extends Error {
  constructor(
    readonly code: string,
    message: string,
    readonly status = 400,
  ) {
    super(message);
  }
}

function isPrivateHostname(hostname: string): boolean {
  const host = hostname.toLowerCase().replace(/^\[|\]$/g, "");
  if (
    host === "localhost" ||
    host.endsWith(".localhost") ||
    host.endsWith(".local") ||
    host === "0.0.0.0" ||
    host === "::" ||
    host === "::1"
  ) {
    return true;
  }
  if (/^127\./.test(host) || /^169\.254\./.test(host) || /^10\./.test(host)) {
    return true;
  }
  if (/^192\.168\./.test(host)) return true;
  const match = /^172\.(\d+)\./.exec(host);
  if (match) {
    const second = Number(match[1]);
    if (second >= 16 && second <= 31) return true;
  }
  if (/^100\.(6[4-9]|[7-9]\d|1[01]\d|12[0-7])\./.test(host)) return true;
  if (/^fc[0-9a-f]{2}:/i.test(host) || /^fd[0-9a-f]{2}:/i.test(host)) return true;
  if (/^fe80:/i.test(host)) return true;
  return false;
}

/** Validates the public HTTPS origin a BYO runner uses for browser streaming. */
export function normalizePublicBaseUrl(raw: string): string {
  const value = raw.trim();
  if (!value || value.length > 256) {
    throw new CloudError(
      "CLOUD_INVALID_REQUEST",
      "Public browser URL must be a valid HTTPS address.",
      400,
    );
  }
  let parsed: URL;
  try {
    parsed = new URL(value);
  } catch {
    throw new CloudError(
      "CLOUD_INVALID_REQUEST",
      "Public browser URL must be a valid HTTPS address.",
      400,
    );
  }
  if (parsed.protocol !== "https:") {
    throw new CloudError("CLOUD_INVALID_REQUEST", "Public browser URL must use https://.", 400);
  }
  if (parsed.username || parsed.password || parsed.search || parsed.hash) {
    throw new CloudError(
      "CLOUD_INVALID_REQUEST",
      "Public browser URL must not include credentials, query, or fragment.",
      400,
    );
  }
  if (parsed.pathname !== "/" && parsed.pathname !== "") {
    throw new CloudError(
      "CLOUD_INVALID_REQUEST",
      "Public browser URL must be an origin without a path.",
      400,
    );
  }
  if (!parsed.hostname || isPrivateHostname(parsed.hostname)) {
    throw new CloudError(
      "CLOUD_INVALID_REQUEST",
      "Public browser URL must resolve to a public host.",
      400,
    );
  }
  return parsed.origin;
}

export class CloudService {
  private locationsCache: { atMs: number; rows: CloudLocation[] } | null = null;

  constructor(
    private store: CloudStore,
    private provider: CloudProvider,
    private imageVersion: string,
    private caps: CloudCaps = DEFAULT_CAPS,
    private now: () => number = Date.now,
    private escrowKeyB64?: string,
    private limitsFor?: (accountId: string) => Promise<CloudAccountLimits>,
    private alertHooks?: CloudAlertHooks,
    private executionGate?: (
      orgId: string,
      workspaceId: string,
    ) => Promise<{ blocked: boolean; reason: string }>,
    private creditHooks?: CloudCreditHooks,
    private configuredRunnerSchema: number = CLOUD_TASK_SCHEMA_VERSION,
  ) {}

  /** Highest task schema the deployed runner image is expected to support. */
  runnerSchemaVersion(): number {
    return this.configuredRunnerSchema;
  }

  runnerCompatible(): boolean {
    return this.configuredRunnerSchema >= CLOUD_TASK_SCHEMA_VERSION;
  }

  /** Installed by the Worker when managed credits are enforced. */
  setCreditHooks(hooks: CloudCreditHooks): void {
    this.creditHooks = hooks;
  }

  /** Installed by the Worker after tenancy is available. */
  setExecutionGate(
    gate: (orgId: string, workspaceId: string) => Promise<{ blocked: boolean; reason: string }>,
  ): void {
    this.executionGate = gate;
  }

  private async executionBlocked(
    orgId: string,
    workspaceId: string,
  ): Promise<{ blocked: boolean; reason: string }> {
    if (!this.executionGate || !workspaceId) return { blocked: false, reason: "" };
    try {
      return await this.executionGate(orgId, workspaceId);
    } catch {
      // A tenancy lookup failure must not silently start work.
      return { blocked: true, reason: "Workspace availability could not be verified." };
    }
  }

  caps_(): CloudCaps {
    return this.caps;
  }

  private isTransientRun(machine: CloudMachine): boolean {
    return machine.profileGroupId.includes("#run#");
  }

  private isDurableCloudSetup(machine: CloudMachine): boolean {
    if (this.isTransientRun(machine)) return false;
    if (machine.executionMode === "ephemeral") return !machine.providerMachineId;
    return true;
  }

  /**
   * Removes invisible ephemeral run records left behind by failed provisioning.
   * A provider machine is destroyed first; if destruction fails the row stays
   * visible to the retry sweep instead of becoming an orphan.
   */
  private async cleanupStaleTransientRuns(accountId: string, workspaceId: string): Promise<void> {
    const now = this.now();
    const stale = (await this.store.listMachines(accountId)).filter(
      (machine) =>
        this.isTransientRun(machine) &&
        (!workspaceId || machine.workspaceId === workspaceId) &&
        (machine.state === "error" || machine.state === "stopped") &&
        now - machine.updatedAtMs > 5 * 60_000,
    );
    for (const machine of stale) {
      try {
        await this.retireEphemeral(machine);
      } catch {
        // Keep the row for a later retry; never hide a live provider machine.
      }
    }
  }

  private async workspaceAppName(workspaceId: string): Promise<string> {
    const bytes = new TextEncoder().encode(workspaceId);
    const digest = await crypto.subtle.digest("SHA-256", bytes);
    const hex = [...new Uint8Array(digest)]
      .map((value) => value.toString(16).padStart(2, "0"))
      .join("");
    return `keres-ws-${hex.slice(0, 18)}`;
  }

  private async ensureFixedWorkspace(
    workspaceId: string,
    region: string,
  ): Promise<{ appName: string; fixedIp: string }> {
    if (!this.provider.ensureApp || !this.provider.allocateEgress) {
      throw new CloudError(
        "CLOUD_FIXED_IP_UNAVAILABLE",
        "Fixed IP is not available on this deployment.",
        503,
      );
    }
    const appName = await this.workspaceAppName(workspaceId);
    await this.provider.ensureApp(appName, region);
    // A shared IPv4 gives the workspace app a routable *.fly.dev hostname so
    // noVNC and native input can reach the machine. Egress stays a separate
    // static pair and is unaffected by this ingress address.
    await this.provider.allocateIngress?.(appName);
    let egress = this.provider.egressForApp
      ? await this.provider.egressForApp(appName, region)
      : null;
    if (!egress?.v4) {
      egress = await this.provider.allocateEgress(appName, region);
    }
    if (!egress.v4) {
      throw new CloudError(
        "CLOUD_FIXED_IP_UNAVAILABLE",
        "A fixed IP could not be allocated in this location.",
        503,
      );
    }
    return { appName, fixedIp: egress.v4 };
  }

  async locations(): Promise<CloudLocation[]> {
    const now = this.now();
    if (this.locationsCache && now - this.locationsCache.atMs < 60 * 60 * 1000) {
      return this.locationsCache.rows;
    }
    const rows = this.provider.regions ? await this.provider.regions() : [];
    const mapped: CloudLocation[] = rows.map((row) => ({
      code: row.code,
      name: row.name,
      country: row.country,
      geoRegion: row.geoRegion,
      dataRateGroup:
        row.geoRegion === "africa"
          ? "premium"
          : row.geoRegion === "asia_pacific" || row.geoRegion === "south_america"
            ? "regional"
            : "standard",
      requiresPaidPlan: row.requiresPaidPlan,
    }));
    this.locationsCache = { atMs: now, rows: mapped };
    return mapped;
  }

  async enable(accountId: string, input: EnableCloudInput): Promise<CloudMachine> {
    const workspaceId = input.workspaceId ?? "";
    // Cloud setup belongs to the workspace, not to a profile. The profile is
    // selected per task/schedule; the runner can serve many. Transient #run#
    // machines are invisible to status(), so they must never satisfy setup.
    await this.cleanupStaleTransientRuns(accountId, workspaceId);
    const now = this.now();
    const connectionMode = input.connectionMode === "fixed" ? "fixed" : "automatic";
    const existing = (await this.store.listMachines(accountId)).find(
      (machine) => machine.workspaceId === workspaceId && this.isDurableCloudSetup(machine),
    );
    if (existing) {
      const currentMode = existing.connectionMode ?? "automatic";
      if (currentMode !== connectionMode || existing.region !== input.region) {
        const isEphemeralTemplate =
          existing.executionMode === "ephemeral" && !existing.providerMachineId;
        if (!isEphemeralTemplate) {
          throw new CloudError(
            "CLOUD_RECONFIGURE_REQUIRED",
            "Remove the cloud setup before changing location or connection.",
            409,
          );
        }
        // Ephemeral setups are templates, not live machines. Reconfigure in
        // place so schedules keep their machine id and no profile data moves.
        if (existing.workspaceAppName && this.provider.deleteApp) {
          try {
            await this.provider.deleteApp(existing.workspaceAppName);
          } catch {
            // A failed cleanup must not block the new choice.
          }
        }
        const fixed =
          connectionMode === "fixed"
            ? await this.ensureFixedWorkspace(workspaceId, input.region)
            : null;
        const updated: CloudMachine = {
          ...existing,
          region: input.region,
          connectionMode,
          fixedIp: fixed?.fixedIp ?? "",
          workspaceAppName: fixed?.appName ?? "",
          networkBilledAtMs: now,
          updatedAtMs: now,
        };
        await this.store.updateMachine(updated);
        return updated;
      }
      return existing;
    }

    const machineId = newId("cm");
    const execution = input.execution === "ephemeral" ? "ephemeral" : "persistent";
    const fixed =
      connectionMode === "fixed"
        ? await this.ensureFixedWorkspace(workspaceId, input.region)
        : null;
    if (execution === "ephemeral") {
      // A template record only. The provider machine is created per run and
      // destroyed when the job finishes; there is no Fly Volume.
      const template: CloudMachine = {
        machineId,
        accountId,
        orgId: input.orgId ?? "",
        workspaceId: input.workspaceId ?? "",
        provider: this.provider.name,
        providerMachineId: "",
        volumeId: "",
        profileGroupId: input.profileGroupId,
        region: input.region,
        size: input.size,
        volumeGb: 0,
        keyMode: input.keyMode,
        executionMode: "ephemeral",
        connectionMode,
        fixedIp: fixed?.fixedIp ?? "",
        workspaceAppName: fixed?.appName ?? "",
        networkBilledAtMs: now,
        state: "stopped",
        imageVersion: this.imageVersion,
        runnerVersion: "",
        taskSchemaVersion: 0,
        readyAtMs: 0,
        tokenHash: "",
        tokenExpiresAtMs: 0,
        lastWakeAtMs: 0,
        lastSleepAtMs: 0,
        createdAtMs: now,
        updatedAtMs: now,
      };
      return this.store.ensureMachine(template);
    }
    const created = await this.provider.createMachine({
      machineId,
      accountId,
      region: input.region,
      size: input.size,
      volumeGb: input.volumeGb ?? packForSize(input.size).volumeGb,
      imageVersion: this.imageVersion,
      appName: fixed?.appName,
    });
    const machine: CloudMachine = {
      machineId,
      accountId,
      orgId: input.orgId ?? "",
      workspaceId: input.workspaceId ?? "",
      provider: this.provider.name,
      providerMachineId: created.providerMachineId,
      volumeId: created.volumeId,
      profileGroupId: "",
      region: input.region,
      size: input.size,
      volumeGb: input.volumeGb ?? packForSize(input.size).volumeGb,
      keyMode: input.keyMode,
      executionMode: "persistent",
      alwaysOn: input.alwaysOn === true,
      connectionMode,
      fixedIp: fixed?.fixedIp ?? "",
      workspaceAppName: fixed?.appName ?? "",
      networkBilledAtMs: now,
      state: "stopped",
      imageVersion: this.imageVersion,
      runnerVersion: "",
      taskSchemaVersion: 0,
      readyAtMs: 0,
      tokenHash: "",
      tokenExpiresAtMs: 0,
      lastWakeAtMs: 0,
      lastSleepAtMs: 0,
      createdAtMs: now,
      updatedAtMs: now,
    };
    const saved = await this.store.ensureMachine(machine);
    if (input.alwaysOn === true) {
      return await this.startAlwaysOn(saved);
    }
    return saved;
  }

  /** Starts a workspace runner for live watches and installs the latest
   * escrow bundle. The machine never sleeps while Always-On is active. */
  async startAlwaysOn(machine: CloudMachine): Promise<CloudMachine> {
    if (machine.provider === "byo") return machine;
    if (machine.state === "running" || machine.state === "waking") return machine;
    const now = this.now();
    const env: Record<string, string> = { KERES_MODE: "always_on" };
    const bundle = await this.store.latestBundle(
      machine.accountId,
      machine.profileGroupId,
      machine.workspaceId,
      "workspace",
    );
    if (bundle) {
      env.KERES_BUNDLE_ID = bundle.bundleId;
      env.KERES_BUNDLE_DOWNLOAD_PATH = `/v1/cloud/profiles/${bundle.bundleId}/download`;
      if (bundle.keyEnvelope.mode === "escrow" && this.escrowKeyB64) {
        try {
          env.KERES_BUNDLE_KEY = await unwrapDataKey(this.escrowKeyB64, bundle.keyEnvelope);
        } catch {
          // Runner reports needs_unlock honestly.
        }
      }
    }
    await this.wake(machine, now, env);
    return { ...machine, state: "waking", lastWakeAtMs: now };
  }

  /**
   * BYO enrollment: create a machine record whose "provider" is the user's
   * own always-on runner. No Fly API is called; the returned token is the
   * runner credential.
   */
  async enrollByo(
    accountId: string,
    profileGroupId: string,
    orgId = "",
    workspaceId = "",
    alwaysOn = false,
  ): Promise<{ machine: CloudMachine; token: string }> {
    const now = this.now();
    const existing = (await this.store.listMachines(accountId)).find(
      (machine) => machine.provider === "byo" && machine.workspaceId === workspaceId,
    );
    const token = randomToken();
    const tokenHash = await hashToken(token);
    const machineId = existing?.machineId ?? newId("cm");
    const machine: CloudMachine = existing
      ? {
          ...existing,
          alwaysOn,
          state: "stopped",
          tokenHash,
          tokenExpiresAtMs: now + (alwaysOn ? 365 : 30) * 24 * 60 * 60 * 1000,
          updatedAtMs: now,
        }
      : {
          machineId,
          accountId,
          orgId,
          workspaceId,
          provider: "byo",
          providerMachineId: `byo_${newId("node")}`,
          volumeId: "",
          profileGroupId,
          region: "self",
          size: "custom",
          volumeGb: 0,
          keyMode: "device",
          executionMode: "persistent",
          alwaysOn,
          state: "stopped",
          imageVersion: "byo",
          runnerVersion: "",
          taskSchemaVersion: 0,
          readyAtMs: 0,
          tokenHash,
          tokenExpiresAtMs: now + (alwaysOn ? 365 : 30) * 24 * 60 * 60 * 1000,
          lastWakeAtMs: 0,
          lastSleepAtMs: 0,
          createdAtMs: now,
          updatedAtMs: now,
        };
    await this.store.ensureMachine(machine);
    return { machine, token };
  }
  /** Latest encrypted bundle for a runner that keeps its own process alive
   * (BYO always-on). The machine authenticates with its token. */
  async runnerBundle(machine: CloudMachine): Promise<{
    bundleId: string;
    downloadPath: string;
    bundleKey: string | null;
  } | null> {
    const bundle = await this.store.latestBundle(
      machine.accountId,
      machine.profileGroupId,
      machine.workspaceId,
      "workspace",
    );
    if (!bundle) return null;
    let bundleKey: string | null = null;
    if (bundle.keyEnvelope.mode === "escrow" && this.escrowKeyB64) {
      try {
        bundleKey = await unwrapDataKey(this.escrowKeyB64, bundle.keyEnvelope);
      } catch {
        bundleKey = null;
      }
    }
    return {
      bundleId: bundle.bundleId,
      downloadPath: `/v1/cloud/profiles/${bundle.bundleId}/download`,
      bundleKey,
    };
  }

  async getMachine(accountId: string, machineId: string): Promise<CloudMachine | null> {
    return this.store.getMachine(accountId, machineId);
  }

  /** Managed Always-On runners currently consuming a plan slot. */
  async alwaysOnCount(accountId: string): Promise<number> {
    const machines = await this.store.listMachines(accountId);
    return machines.filter((machine) => machine.alwaysOn === true && machine.provider !== "byo")
      .length;
  }

  async status(
    accountId: string,
    workspaceId = "",
  ): Promise<{
    machines: CloudMachine[];
    jobs: CloudJob[];
    schedules: CloudSchedule[];
    usageMinutes: number;
    usage: {
      jobMinutes: number;
      interactiveMinutes: number;
      machineMinutes: number;
      overlapMinutes: number;
      days: Array<{ day: string; minutes: number; jobMinutes: number; interactiveMinutes: number }>;
    };
    periodStartMs: number;
    caps: CloudCaps;
  }> {
    await this.cleanupStaleTransientRuns(accountId, workspaceId);
    const stored = (await this.store.listMachines(accountId)).filter(
      (machine) =>
        (!workspaceId || machine.workspaceId === workspaceId) && !this.isTransientRun(machine),
    );
    const machines: CloudMachine[] = [];
    for (const machine of stored) {
      machines.push(await this.reconcileMachine(machine));
    }
    const jobs = (await this.store.listJobs(accountId, 20)).filter(
      (job) => !workspaceId || job.workspaceId === workspaceId,
    );
    const schedules = (await this.store.listSchedules(accountId)).filter(
      (schedule) => !workspaceId || schedule.workspaceId === workspaceId,
    );
    const limits = await this.accountLimits(accountId);
    const usage = await this.usage(accountId, workspaceId);
    return {
      machines,
      jobs,
      schedules,
      usageMinutes: usage.minutesUsed,
      usage: {
        jobMinutes: usage.jobMinutes,
        interactiveMinutes: usage.interactiveMinutes,
        machineMinutes: usage.machineMinutes,
        overlapMinutes: usage.overlapMinutes,
        days: usage.days,
      },
      periodStartMs: limits.periodStartMs,
      caps: {
        ...this.caps,
        monthlyMinutes: limits.computeMinutes,
        volumeGb: limits.volumeGb,
        cloudFilesQuotaBytes: limits.cloudFilesBytes,
      },
    };
  }

  async capsForAccount(accountId: string): Promise<CloudCaps> {
    const limits = await this.accountLimits(accountId);
    return {
      ...this.caps,
      monthlyMinutes: limits.computeMinutes,
      volumeGb: limits.volumeGb,
      cloudFilesQuotaBytes: limits.cloudFilesBytes,
    };
  }

  async periodStartFor(accountId: string): Promise<number> {
    return (await this.accountLimits(accountId)).periodStartMs;
  }

  private async accountLimits(accountId: string): Promise<CloudAccountLimits> {
    if (this.limitsFor) {
      try {
        return await this.limitsFor(accountId);
      } catch {
        // Fall through to the deployment defaults.
      }
    }
    return {
      computeMinutes: this.caps.monthlyMinutes,
      volumeGb: this.caps.volumeGb ?? 3,
      cloudFilesBytes: this.caps.cloudFilesQuotaBytes ?? 10 * 1024 * 1024 * 1024,
      periodStartMs: monthStart(this.now()),
    };
  }

  /**
   * Enforces the compute allowance before a new run. Reserves the maximum
   * possible duration of every already-active job so concurrent or queued
   * work cannot overshoot the cap by a full job window.
   */
  private async ensureAllowance(accountId: string): Promise<void> {
    // Credit-enabled orgs are limited by their wallet and per-run timeout.
    // Keeping the legacy minute cap would create a second, invisible limit.
    if (this.creditHooks) return;
    const limits = await this.accountLimits(accountId);
    const usage = await this.usage(accountId);
    const jobs = await this.store.listJobs(accountId, 100);
    const reservedMinutes =
      jobs.filter(
        (job) => job.state === "queued" || job.state === "claimed" || job.state === "running",
      ).length * this.caps.maxJobMinutes;
    if (usage.minutesUsed + reservedMinutes >= limits.computeMinutes) {
      throw new CloudError(
        "CLOUD_COMPUTE_EXHAUSTED",
        "This account has used its cloud compute allowance. Add compute hours or wait for the next billing period.",
        402,
      );
    }
  }

  /**
   * Keeps the control-plane view honest when the runner exits on its own.
   * Without this, a completed job can leave the UI saying "running" until the
   * user presses Turn off, even though Fly already stopped the Machine.
   */
  private async reconcileMachine(machine: CloudMachine): Promise<CloudMachine> {
    if (machine.provider === "byo") return machine;
    if (machine.executionMode === "ephemeral" && !machine.providerMachineId) return machine;
    let providerState: string | null = null;
    try {
      providerState = await this.provider.getMachineState(machine);
    } catch {
      return machine;
    }
    if (!providerState) return machine;
    const mapped: CloudMachine["state"] | null =
      providerState === "started"
        ? "running"
        : providerState === "starting"
          ? "waking"
          : providerState === "stopping"
            ? "stopping"
            : providerState === "stopped" || providerState === "suspended"
              ? "stopped"
              : null;
    if (!mapped || mapped === machine.state) return machine;
    const now = this.now();
    const updated: CloudMachine = {
      ...machine,
      state: mapped,
      lastSleepAtMs: mapped === "stopped" ? now : machine.lastSleepAtMs,
      updatedAtMs: now,
    };
    await this.store.updateMachine(updated);
    return updated;
  }

  async cloudSettings(accountId: string, workspaceId: string): Promise<CloudWorkspaceSettings> {
    const stored = await this.store.getCloudSettings(accountId, workspaceId);
    if (stored) return stored;
    return {
      accountId,
      workspaceId,
      maxJobMinutes: CLOUD_SETTINGS_DEFAULTS.maxJobMinutes,
      browserSessionMinutes: CLOUD_SETTINGS_DEFAULTS.browserSessionMinutes,
      defaultProfileId: CLOUD_SETTINGS_DEFAULTS.defaultProfileId,
      updatedAtMs: 0,
    };
  }

  async updateCloudSettings(
    accountId: string,
    workspaceId: string,
    input: {
      maxJobMinutes?: unknown;
      browserSessionMinutes?: unknown;
      defaultProfileId?: unknown;
    },
  ): Promise<CloudWorkspaceSettings> {
    const current = await this.cloudSettings(accountId, workspaceId);
    const rawJob = Number(input.maxJobMinutes ?? current.maxJobMinutes);
    const rawSession = Number(input.browserSessionMinutes ?? current.browserSessionMinutes);
    const maxJobMinutes = Number.isFinite(rawJob)
      ? Math.max(1, Math.min(30, Math.round(rawJob)))
      : current.maxJobMinutes;
    const browserSessionMinutes = Number.isFinite(rawSession)
      ? Math.max(5, Math.min(240, Math.round(rawSession)))
      : current.browserSessionMinutes;
    const defaultProfileId =
      typeof input.defaultProfileId === "string"
        ? input.defaultProfileId.trim().slice(0, 128)
        : current.defaultProfileId;
    const settings: CloudWorkspaceSettings = {
      ...current,
      maxJobMinutes,
      browserSessionMinutes,
      defaultProfileId,
      updatedAtMs: this.now(),
    };
    await this.store.saveCloudSettings(settings);
    return settings;
  }

  async clearJobs(accountId: string, workspaceId = ""): Promise<number> {
    return this.store.clearTerminalJobs(accountId, workspaceId || undefined);
  }

  async listJobs(accountId: string, limit = 100): Promise<CloudJob[]> {
    return this.store.listJobs(accountId, Math.max(1, Math.min(1000, limit)));
  }

  async disable(accountId: string, machineId: string): Promise<void> {
    const machine = await this.requireMachine(accountId, machineId);
    if (machine.provider === "byo") {
      // Turning off a self-hosted runner means removing the enrollment, not
      // merely sleeping it. The record must disappear so the user can choose
      // managed cloud or enroll a different server again.
      await this.store.cancelSchedulesForMachine(machineId);
      await this.store.deleteMachine(accountId, machineId);
      return;
    }
    // Managed machines only sleep. Scheduled runs remain queued and the cron
    // wakes the machine again at the next occurrence.
    if (machine.state !== "stopped") {
      try {
        await this.provider.stopMachine(machine);
      } catch {
        // Provider failure must not block the user's sleep action.
      }
    }
    await this.updateMachine(machine, { state: "stopped", lastSleepAtMs: this.now() });
  }

  /**
   * Removes the cloud setup entirely: schedules, provider machine/volume, and
   * the control-plane record. Used by "Remove setup" so the user can return to
   * the Enable Cloud / Use my own server choice.
   */
  async remove(accountId: string, machineId: string): Promise<void> {
    const machine = await this.requireMachine(accountId, machineId);
    await this.store.cancelSchedulesForMachine(machineId);
    if (machine.provider !== "byo") {
      try {
        await this.provider.destroyMachine(machine);
      } catch {
        // Record removal still proceeds; diagnostics keep the provider error.
      }
      try {
        await this.provider.destroyVolume(machine);
      } catch {
        // The machine is gone; an orphaned volume is visible to the provider.
      }
    }
    await this.store.deleteMachine(accountId, machineId);
    if (machine.connectionMode === "fixed" && machine.workspaceAppName && this.provider.deleteApp) {
      try {
        await this.provider.deleteApp(machine.workspaceAppName);
      } catch {
        // The app is no longer useful; a later operator sweep can remove it.
      }
    }
  }

  async syncSchedule(accountId: string, input: SyncScheduleInput): Promise<CloudSchedule> {
    const machines = await this.store.listMachines(accountId);
    const machine =
      (input.workspaceId
        ? machines.find(
            (candidate) =>
              candidate.workspaceId === input.workspaceId &&
              candidate.executionMode === "persistent",
          )
        : undefined) ?? machines[0];
    if (!machine) throw new CloudError("CLOUD_NOT_CONFIGURED", "Cloud is not enabled.", 409);
    this.ensureRunnerCompatible(machine);
    const now = this.now();
    const definition =
      input.definition && isValidTimeZone(input.definition.timezone)
        ? input.definition
        : input.definition
          ? { ...input.definition, timezone: "UTC" }
          : null;
    const resolved = definition ? nextOccurrence(definition, now) : null;
    const runAtMs = resolved ?? input.runAtMs;
    if (runAtMs <= 0 || input.periodMs < 0) {
      throw new CloudError("CLOUD_INVALID_REQUEST", "Invalid schedule.", 400);
    }
    const timezone = definition?.timezone ?? input.timezone;
    const schedule: CloudSchedule = {
      scheduleId: `cs_${accountId}_${input.taskId}`.slice(0, 128),
      accountId,
      orgId: input.orgId ?? machine.orgId,
      workspaceId: input.workspaceId ?? machine.workspaceId,
      machineId: machine.machineId,
      taskId: input.taskId,
      taskName: (input.taskName ?? "").slice(0, 120),
      scheduleLabel: (input.scheduleLabel ?? "").slice(0, 160),
      profileGroupId: input.profileGroupId,
      recurrence: input.recurrence,
      periodMs: input.periodMs,
      runAtMs,
      wakeAtMs: Math.max(now, runAtMs - this.caps.wakeBufferMs),
      endAtMs: input.endAtMs,
      timezone,
      missedPolicy: input.missedPolicy,
      state: "queued",
      definition,
      lastFiredAtMs: 0,
      lastError: "",
      missedCount: 0,
      alertPolicy: input.alertPolicy ?? {
        events: ["failed", "missed", "needs_login", "recovered"],
        destinations: ["keres_remote"],
        autoArchive: "next_run",
      },
      createdAtMs: now,
      updatedAtMs: now,
    };
    await this.store.upsertSchedule(schedule);
    return schedule;
  }

  async setScheduleState(
    accountId: string,
    scheduleId: string,
    action: "pause" | "resume",
  ): Promise<CloudSchedule> {
    const schedule = (await this.store.listSchedules(accountId)).find(
      (item) => item.scheduleId === scheduleId,
    );
    if (!schedule) {
      throw new CloudError("CLOUD_SCHEDULE_NOT_FOUND", "Schedule not found.", 404);
    }
    const now = this.now();
    if (action === "pause") {
      const paused: CloudSchedule = {
        ...schedule,
        state: "paused",
        updatedAtMs: now,
      };
      await this.store.updateSchedule(paused);
      return paused;
    }
    let runAtMs = schedule.runAtMs;
    if (runAtMs <= now) {
      const next = schedule.definition ? nextOccurrence(schedule.definition, now) : null;
      if (next !== null) {
        runAtMs = next;
      } else if (schedule.periodMs > 0) {
        const periods = Math.floor((now - runAtMs) / schedule.periodMs) + 1;
        runAtMs = runAtMs + periods * schedule.periodMs;
      } else {
        runAtMs = now;
      }
    }
    const resumed: CloudSchedule = {
      ...schedule,
      state: "queued",
      runAtMs,
      wakeAtMs: Math.max(now, runAtMs - this.caps.wakeBufferMs),
      updatedAtMs: now,
    };
    await this.store.updateSchedule(resumed);
    return resumed;
  }

  async deleteSchedule(accountId: string, scheduleId: string): Promise<void> {
    const schedule = (await this.store.listSchedules(accountId)).find(
      (item) => item.scheduleId === scheduleId,
    );
    if (!schedule) {
      throw new CloudError("CLOUD_SCHEDULE_NOT_FOUND", "Schedule not found.", 404);
    }
    await this.store.deleteSchedule(scheduleId);
  }

  /**
   * Remove one cloud task's server-side footprint (ADR-071): every schedule
   * for that task id, and its jobs (active jobs are cancelled first). The
   * task definition itself lives in the encrypted bundle and is pruned from
   * the catalog by the caller. Other tasks are untouched.
   */
  async deleteTask(accountId: string, taskId: string): Promise<void> {
    const schedules = (await this.store.listSchedules(accountId)).filter(
      (schedule) => schedule.taskId === taskId,
    );
    for (const schedule of schedules) {
      await this.store.deleteSchedule(schedule.scheduleId);
    }

    const jobs = (await this.store.listJobs(accountId, 500)).filter((job) => job.taskId === taskId);
    const terminal = ["completed", "failed", "cancelled", "missed", "needs_login", "needs_unlock"];
    for (const job of jobs) {
      if (!terminal.includes(job.state)) await this.cancelJob(accountId, job.jobId);
      await this.deleteJob(accountId, job.jobId);
    }
  }

  async runNow(
    accountId: string,
    taskId: string,
    profileGroupId: string,
    taskName = "",
    workspaceId = "",
  ): Promise<CloudJob> {
    await this.ensureAllowance(accountId);
    const candidates = (await this.store.listMachines(accountId)).filter((candidate) =>
      workspaceId ? candidate.workspaceId === workspaceId : true,
    );
    const machine =
      candidates.find((candidate) => candidate.executionMode === "persistent") ??
      candidates.find((candidate) => candidate.profileGroupId === profileGroupId) ??
      candidates[0];
    if (!machine) throw new CloudError("CLOUD_NOT_CONFIGURED", "Cloud is not enabled.", 409);
    const settings = await this.cloudSettings(accountId, machine.workspaceId);
    this.ensureRunnerCompatible(machine);
    const gate = await this.executionBlocked(machine.orgId, machine.workspaceId);
    if (gate.blocked) {
      throw new CloudError("CLOUD_WORKSPACE_PAUSED", gate.reason, 423);
    }
    const now = this.now();
    const occurrenceId = `manual:${taskId}:${now}`;
    if (this.creditHooks && machine.orgId && machine.provider !== "byo") {
      try {
        await this.creditHooks.reserve(
          machine.orgId,
          machine.workspaceId,
          occurrenceId,
          packForSize(machine.size).creditWeight,
        );
      } catch (error) {
        throw new CloudError(
          "CLOUD_CREDITS_EXHAUSTED",
          error instanceof Error ? error.message : "Not enough credits.",
          402,
        );
      }
    }
    const bundle = await this.store.latestBundle(
      accountId,
      profileGroupId,
      machine.workspaceId || workspaceId,
      "workspace",
    );
    const runMachine =
      machine.executionMode === "ephemeral"
        ? await this.provisionEphemeralRun(machine, now, {
            KERES_MODE: "scheduled",
          })
        : machine;
    const job = await this.store.createJob(
      this.newJob(
        accountId,
        runMachine,
        taskId,
        occurrenceId,
        "manual",
        now,
        now,
        bundle?.bundleId ?? null,
        taskName,
        "Run now",
        settings.maxJobMinutes,
      ),
    );
    if (machine.executionMode === "persistent") {
      const activeJob = (await this.store.listJobs(accountId, 20)).some(
        (candidate) =>
          candidate.machineId === machine.machineId &&
          (candidate.state === "claimed" || candidate.state === "running"),
      );
      if (!activeJob) {
        await this.ensureMachineReadyForJob(machine, now, true);
      }
    }
    return job;
  }

  /**
   * Enqueues an event-triggered browser run. Admission, credit reservation,
   * bundle lookup, and machine wake mirror runNow so schedules, manual runs,
   * and webhooks share one billing/lifecycle path.
   */
  async enqueueEventJob(input: {
    accountId: string;
    orgId: string;
    workspaceId: string;
    taskId: string;
    taskName: string;
    profileGroupId: string;
    triggerId: string;
    triggerName: string;
    eventId: string;
    variables: Record<string, string>;
  }): Promise<{ job: CloudJob | null; skipped: string }> {
    await this.ensureAllowance(input.accountId);
    const candidates = (await this.store.listMachines(input.accountId)).filter(
      (candidate) => !input.workspaceId || candidate.workspaceId === input.workspaceId,
    );
    const machine =
      candidates.find((candidate) => candidate.profileGroupId === input.profileGroupId) ??
      candidates.find((candidate) => candidate.executionMode === "persistent") ??
      candidates[0];
    if (!machine) {
      return { job: null, skipped: "Cloud is not enabled for this workspace." };
    }
    const settings = await this.cloudSettings(input.accountId, machine.workspaceId);
    this.ensureRunnerCompatible(machine);
    const gate = await this.executionBlocked(machine.orgId, machine.workspaceId);
    if (gate.blocked) return { job: null, skipped: gate.reason || "Workspace paused." };
    const now = this.now();
    const occurrenceId = `event:${input.triggerId}:${input.eventId}`.slice(0, 240);
    if (this.creditHooks && machine.orgId && machine.provider !== "byo") {
      try {
        await this.creditHooks.reserve(
          machine.orgId,
          machine.workspaceId,
          occurrenceId,
          packForSize(machine.size).creditWeight,
        );
      } catch (error) {
        return {
          job: null,
          skipped: error instanceof Error ? error.message : "Not enough credits.",
        };
      }
    }
    const profileGroupId = input.profileGroupId || machine.profileGroupId;
    const bundle = await this.store.latestBundle(
      input.accountId,
      profileGroupId,
      machine.workspaceId || input.workspaceId,
      "workspace",
    );
    if (!bundle) {
      return { job: null, skipped: "The task workspace has not been synced to Cloud yet." };
    }
    const runMachine =
      machine.executionMode === "ephemeral"
        ? await this.provisionEphemeralRun(machine, now, { KERES_MODE: "scheduled" })
        : machine;
    const baseJob = this.newJob(
      input.accountId,
      runMachine,
      input.taskId,
      occurrenceId,
      "event",
      now,
      now,
      bundle.bundleId,
      input.taskName,
      `Event: ${input.triggerName}`.slice(0, 160),
      settings.maxJobMinutes,
    );
    const job = await this.store.createJob({
      ...baseJob,
      triggerId: input.triggerId,
      triggerEventId: input.eventId,
      triggerVars: input.variables,
    });
    if (machine.executionMode === "persistent") {
      const activeJob = (await this.store.listJobs(input.accountId, 20)).some(
        (candidate) =>
          candidate.machineId === machine.machineId &&
          (candidate.state === "claimed" || candidate.state === "running"),
      );
      if (!activeJob) {
        try {
          await this.ensureMachineReadyForJob(machine, now, true);
        } catch (error) {
          // The job stays queued; cron/tick recovers and wakes it.
          console.warn(
            `trigger_wake_failed trigger=${input.triggerId} ${error instanceof Error ? error.message : "unknown"}`,
          );
        }
      }
    }
    return { job, skipped: "" };
  }

  async syncBundle(accountId: string, input: SyncBundleInput): Promise<CloudBundle> {
    const now = this.now();
    const source = input.source === "cloud" ? "cloud" : "desktop";
    const bundleScope = source === "cloud" ? "profile" : "workspace";
    const latest = await this.store.latestBundle(
      accountId,
      input.profileGroupId,
      input.workspaceId,
    );
    if (latest && input.baseBundleId && latest.bundleId !== input.baseBundleId) {
      throw new CloudError(
        "CLOUD_PROFILE_CONFLICT",
        "A newer profile state was saved on another device. Refresh the profile before saving this version.",
        409,
      );
    }
    let envelope = input.keyEnvelope;
    if (!envelope) {
      const mode = input.keyMode ?? "device";
      if (mode === "escrow") {
        if (!input.dataKeyB64 || !this.escrowKeyB64) {
          throw new CloudError(
            "CLOUD_NOT_CONFIGURED",
            "Cloud escrow is not configured on this deployment.",
            503,
          );
        }
        envelope = await wrapDataKey(this.escrowKeyB64, input.dataKeyB64, now);
      } else {
        envelope = deviceEnvelope(now);
      }
    }
    const bundle: CloudBundle = {
      bundleId: newId("cb"),
      accountId,
      orgId: input.orgId ?? "",
      workspaceId: input.workspaceId ?? "",
      profileGroupId: input.profileGroupId,
      revision: input.revision,
      sha256: input.sha256,
      bytes: input.bytes,
      objectKey: input.objectKey,
      keyEnvelope: envelope,
      source,
      bundleScope,
      baseBundleId: input.baseBundleId ?? "",
      createdAtMs: now,
      revokedAtMs: null,
    };
    await this.store.saveBundle(bundle);
    return bundle;
  }

  async latestBundle(
    accountId: string,
    profileGroupId: string,
    workspaceId?: string,
    scope?: "workspace" | "profile",
  ): Promise<CloudBundle | null> {
    return this.store.latestBundle(accountId, profileGroupId, workspaceId, scope);
  }

  async completeBundleUpload(
    accountId: string,
    bundleId: string,
    objectKey: string,
    bytes: number,
  ): Promise<void> {
    const bundle = await this.store.getBundle(accountId, bundleId);
    if (!bundle) throw new CloudError("CLOUD_JOB_NOT_FOUND", "Bundle not found.", 404);
    await this.store.updateBundle({ ...bundle, objectKey, bytes });
  }

  async getBundle(accountId: string, bundleId: string): Promise<CloudBundle | null> {
    return this.store.getBundle(accountId, bundleId);
  }

  async deleteBundle(accountId: string, bundleId: string): Promise<void> {
    await this.store.deleteBundle(accountId, bundleId);
  }

  async deleteJob(accountId: string, jobId: string, workspaceId = ""): Promise<void> {
    const job = await this.store.getJob(jobId);
    if (!job || job.accountId !== accountId || (workspaceId && job.workspaceId !== workspaceId)) {
      throw new CloudError("CLOUD_JOB_NOT_FOUND", "Job not found.", 404);
    }
    if (
      !["completed", "failed", "cancelled", "missed", "needs_login", "needs_unlock"].includes(
        job.state,
      )
    ) {
      throw new CloudError("CLOUD_JOB_ACTIVE", "Cancel this run before deleting it.", 409);
    }
    const deleted = await this.store.deleteJob(accountId, jobId);
    if (!deleted) throw new CloudError("CLOUD_JOB_NOT_FOUND", "Job not found.", 404);
  }

  async cancelJob(accountId: string, jobId: string): Promise<CloudJob> {
    const job = await this.store.getJob(jobId);
    if (!job || job.accountId !== accountId) {
      throw new CloudError("CLOUD_JOB_NOT_FOUND", "Job not found.", 404);
    }
    if (job.state === "completed" || job.state === "failed" || job.state === "cancelled") {
      return job;
    }
    const now = this.now();
    const updated = { ...job, state: "cancelled" as const, finishedAtMs: now };
    await this.store.updateJob(updated);
    const machine = await this.store.getMachine(accountId, job.machineId);
    if (this.creditHooks && job.orgId && machine?.executionMode !== "ephemeral") {
      try {
        await this.creditHooks.release(job.orgId, job.workspaceId, job.occurrenceId);
      } catch {
        // The hold expires on its own if release cannot be recorded.
      }
    }
    if (job.startedAtMs && job.startedAtMs < now) {
      await this.recordUsageInterval(
        accountId,
        job.machineId,
        job.jobId,
        job.startedAtMs,
        now,
        "job",
      );
    }
    if (machine) {
      if (machine.executionMode === "ephemeral") {
        await this.retireEphemeral(machine, {
          orgId: job.orgId,
          workspaceId: job.workspaceId,
          runId: job.occurrenceId,
          creditWeight: packForSize(machine.size).creditWeight,
          mode: "job",
          finishedAtMs: now,
          jobId: job.jobId,
        });
        return updated;
      }
      if (machine.provider === "byo") {
        await this.updateMachine(machine, { state: "idle", updatedAtMs: now });
        return updated;
      }
      try {
        await this.provider.stopMachine(machine);
      } catch {
        // The watchdog retries the stop on the next tick.
      }
      await this.updateMachine(machine, {
        state: "stopped",
        lastSleepAtMs: now,
      });
    }
    return updated;
  }

  private async waitForPendingProfileSave(
    accountId: string,
    workspaceId: string,
    profileId: string,
  ): Promise<void> {
    const now = this.now();
    const matches = async (): Promise<CloudSession | null> => {
      const sessions = (await this.store.closingSessions(100))
        .filter(
          (session) =>
            session.accountId === accountId &&
            (!workspaceId || session.workspaceId === workspaceId) &&
            session.launchConfig?.profileId === profileId &&
            (session.closedAtMs || 0) > now - 10 * 60_000,
        )
        .sort((a, b) => (b.closedAtMs || 0) - (a.closedAtMs || 0));
      return sessions[0] ?? null;
    };
    for (let attempt = 0; attempt < 16; attempt += 1) {
      const latest = await matches();
      if (!latest) return;
      const pending =
        latest.stateStatus === "saving" ||
        ((!latest.stateStatus || latest.stateStatus === "none") &&
          (latest.state === "closed" || latest.state === "expired"));
      if (!pending) return;
      await new Promise((resolve) => setTimeout(resolve, 500));
    }
    throw new CloudError(
      "CLOUD_SAVE_IN_PROGRESS",
      "Keres is still finishing the previous browser save. It will open automatically when ready.",
      409,
    );
  }

  async createRemoteLogin(
    accountId: string,
    machineId: string,
    profileId: string,
    loginUrl: string,
    mobile = false,
    viewport: { width: number; height: number } | null = null,
    x11Mode = "tigervnc",
    transport = "selkies",
    streamOrigin = "",
    viewportDpr = 1,
  ): Promise<{ session: CloudSession; token: string }> {
    let machine = await this.requireMachine(accountId, machineId);
    if (machine.provider !== "fly" && machine.provider !== "byo" && machine.provider !== "memory") {
      throw new CloudError(
        "CLOUD_BROWSER_UNSUPPORTED",
        "This runner cannot stream a cloud browser.",
        409,
      );
    }
    const isByo = machine.provider === "byo";
    const requiresEscrow = machine.provider === "fly" || isByo;
    if (machine.provider === "fly" || isByo) {
      await this.waitForPendingProfileSave(accountId, machine.workspaceId, profileId);
    }
    const cloudSettings = await this.cloudSettings(accountId, machine.workspaceId);
    if (isByo) {
      if (!machine.publicBaseUrl) {
        throw new CloudError(
          "CLOUD_BROWSER_ENDPOINT_REQUIRED",
          "Reinstall your self-hosted runner with --public-url https://<your-domain> to enable the cloud browser.",
          409,
        );
      }
      if (!machine.readyAtMs || !machine.runnerVersion) {
        throw new CloudError(
          "CLOUD_RUNNER_OFFLINE",
          "Your self-hosted runner has not connected yet. Start it, then open the browser again.",
          409,
        );
      }
      if (machine.tokenExpiresAtMs > 0 && machine.tokenExpiresAtMs <= this.now()) {
        throw new CloudError(
          "CLOUD_RUNNER_OFFLINE",
          "Your self-hosted runner enrollment expired. Generate a new connection command.",
          409,
        );
      }
      this.ensureRunnerCompatible(machine);
      const active = (
        await this.store.activeSessionsForMachine(machine.machineId, this.now())
      ).filter((session) => session.phase !== "failed" && session.phase !== "closed");
      if (active.length > 0) {
        throw new CloudError(
          "CLOUD_BUSY",
          "A cloud browser is already open on this server. Close it first, then open another.",
          409,
        );
      }
      const jobs = await this.store.listJobs(accountId, 50);
      if (
        jobs.some(
          (job) =>
            job.machineId === machine.machineId &&
            (job.state === "queued" || job.state === "claimed" || job.state === "running"),
        )
      ) {
        throw new CloudError(
          "CLOUD_BUSY",
          "A cloud task is using this server. Wait for it to finish, then open the browser.",
          409,
        );
      }
    } else {
      await this.ensureAllowance(accountId);
    }
    let reserved = false;
    let provisionedRun: CloudMachine | null = null;
    const sessionId = newId("csn");
    const interactiveRunId = `interactive:${sessionId}`;
    try {
      if (this.creditHooks && machine.orgId && !isByo) {
        try {
          await this.creditHooks.reserve(
            machine.orgId,
            machine.workspaceId,
            interactiveRunId,
            packForSize(machine.size).creditWeight,
          );
          reserved = true;
        } catch (error) {
          throw new CloudError(
            "CLOUD_CREDITS_EXHAUSTED",
            error instanceof Error
              ? error.message
              : "Not enough credits to open the cloud browser.",
            402,
          );
        }
      }
      const launchEnv: Record<string, string> = {
        KERES_MODE: "interactive",
        KERES_PROFILE_ID: profileId,
        KERES_LOGIN_URL: loginUrl,
        ...(mobile ? { KERES_INTERACTIVE_MOBILE: "1" } : {}),
        ...(mobile && viewportDpr > 1 ? { KERES_INTERACTIVE_DPR: String(viewportDpr) } : {}),
        ...(viewport
          ? {
              KERES_INTERACTIVE_SCREEN: `${viewport.width}x${viewport.height}`,
            }
          : {}),
        KERES_INTERACTIVE_X11: x11Mode === "xvfb" ? "xvfb" : "tigervnc",
        KERES_MAX_INTERACTIVE_MINUTES: String(cloudSettings.browserSessionMinutes),
        KERES_CLOUD_TRANSPORT: transport === "novnc" ? "novnc" : "selkies",
        ...(streamOrigin ? { SELKIES_ALLOWED_ORIGINS: streamOrigin } : {}),
      };
      const bundle = await this.store.latestBundle(accountId, profileId, machine.workspaceId);
      launchEnv.KERES_WORKSPACE_ID = machine.workspaceId;
      launchEnv.KERES_SESSION_ID = sessionId;
      if (!requiresEscrow) {
        if (bundle) {
          launchEnv.KERES_BUNDLE_ID = bundle.bundleId;
          launchEnv.KERES_BUNDLE_DOWNLOAD_PATH = `/v1/cloud/profiles/${bundle.bundleId}/download`;
          if (bundle.keyEnvelope.mode === "escrow" && this.escrowKeyB64) {
            try {
              launchEnv.KERES_BUNDLE_KEY = await unwrapDataKey(
                this.escrowKeyB64,
                bundle.keyEnvelope,
              );
            } catch {
              // The runner reports needs_unlock if the key cannot be unwrapped.
            }
          }
        }
      } else {
        if (!bundle) {
          throw new CloudError(
            "CLOUD_PROFILE_SYNC_REQUIRED",
            "This profile has not been saved to Cloud yet. Sync it from Keres desktop before opening the Cloud browser.",
            409,
          );
        }
        if (bundle.keyEnvelope.mode !== "escrow" || !this.escrowKeyB64) {
          throw new CloudError(
            "CLOUD_PROFILE_SYNC_REQUIRED",
            "This profile is not saved with Cloud escrow encryption. Sync it from Keres desktop with escrow enabled before opening the Cloud browser.",
            409,
          );
        }
        let unwrappedKey: string;
        try {
          unwrappedKey = await unwrapDataKey(this.escrowKeyB64, bundle.keyEnvelope);
        } catch {
          throw new CloudError(
            "CLOUD_PROFILE_STATE_UNREADABLE",
            "The saved Cloud profile could not be unlocked. Sync this profile again from Keres desktop.",
            409,
          );
        }
        launchEnv.KERES_BUNDLE_ID = bundle.bundleId;
        launchEnv.KERES_BUNDLE_DOWNLOAD_PATH = `/v1/cloud/profiles/${bundle.bundleId}/download`;
        if (!isByo) {
          launchEnv.KERES_BUNDLE_KEY = unwrappedKey;
        }
        launchEnv.KERES_BUNDLE_SOURCE = bundle.source ?? "";
      }
      let freshlyProvisioned = false;
      if (machine.executionMode === "ephemeral" && !machine.providerMachineId) {
        machine = await this.provisionEphemeralRun(machine, this.now(), launchEnv);
        machineId = machine.machineId;
        provisionedRun = machine;
        freshlyProvisioned = true;
      }
      if (!freshlyProvisioned && (machine.state === "running" || machine.state === "waking")) {
        const jobs = await this.store.listJobs(accountId, 20);
        if (
          jobs.some(
            (job) =>
              job.machineId === machineId &&
              (job.state === "queued" || job.state === "claimed" || job.state === "running"),
          )
        ) {
          throw new CloudError(
            "CLOUD_BUSY",
            "A cloud task is using this machine. Wait for it to finish, then open the browser.",
            409,
          );
        }
        // A managed ephemeral template only stores configuration; the image in
        // service config is authoritative and may be newer than the template.
        machine = { ...machine, imageVersion: this.imageVersion };
        // An interactive machine is already running a browser profile. To honor
        // a newly selected profile, stop it and start a fresh interactive run
        // with the requested profile. Billing is tied to a session's real
        // connectedAt timestamp, never to the machine wake time. BYO runners
        // stay online and run one interactive session at a time.
        if (!isByo) {
          try {
            await this.provider.stopMachine(machine);
          } catch {
            // A failed stop still gets replaced by the new wake below.
          }
          await this.updateMachine(machine, {
            state: "stopped",
            lastSleepAtMs: this.now(),
          });
          machine = { ...machine, state: "stopped" };
        }
      }
      const now = this.now();
      const token = randomToken();
      const resolvedViewportWidth = viewport?.width ?? (mobile ? 393 : 1920);
      const resolvedViewportHeight = viewport?.height ?? (mobile ? 792 : 1080);
      const launchConfig: CloudInteractiveLaunch = {
        profileId,
        loginUrl,
        mobile,
        viewportWidth: resolvedViewportWidth,
        viewportHeight: resolvedViewportHeight,
        viewportDpr: mobile && viewportDpr > 1 ? viewportDpr : mobile ? 2.75 : 1,
        x11Mode: x11Mode === "xvfb" ? "xvfb" : "tigervnc",
        transport: transport === "novnc" ? "novnc" : "selkies",
        streamOrigin,
        bundleId: bundle?.bundleId ?? "",
        bundleDownloadPath: bundle ? `/v1/cloud/profiles/${bundle.bundleId}/download` : "",
        bundleSource: bundle?.source ?? "",
        workspaceId: machine.workspaceId,
        imageVersion: machine.imageVersion || this.imageVersion,
        maxMinutes: cloudSettings.browserSessionMinutes,
      };
      const session: CloudSession = {
        sessionId,
        accountId,
        orgId: machine.orgId,
        workspaceId: machine.workspaceId,
        machineId,
        tokenHash: await hashToken(token),
        purpose: "remote_login",
        state: "pending",
        phase: "booting",
        connectedAtMs: 0,
        lastSeenAtMs: 0,
        expiresAtMs: now + CLOUD_REMOTE_LOGIN_TTL_MS,
        launchConfig,
        runnerClaimedAtMs: 0,
        createdAtMs: now,
      };
      try {
        await this.store.saveSession(session);
      } catch (error) {
        if ((error as { status?: number } | null)?.status === 409) {
          throw new CloudError(
            "CLOUD_BUSY",
            "A cloud browser is already open on this machine. Close it first, then open another.",
            409,
          );
        }
        throw error;
      }
      if (isByo) {
        if (machine.state !== "running") {
          await this.wake(machine, now, launchEnv);
        }
      } else if (
        machine.state === "stopped" ||
        machine.state === "error" ||
        machine.state === "stopping" ||
        machine.state === "idle"
      ) {
        await this.wake(machine, now, launchEnv);
      }
      return { session, token };
    } catch (error) {
      if (provisionedRun) {
        try {
          await this.retireEphemeral(provisionedRun);
        } catch {
          // The stale-run sweep retries provider cleanup.
        }
      }
      if (reserved && this.creditHooks) {
        try {
          await this.creditHooks.release(machine.orgId, machine.workspaceId, interactiveRunId);
        } catch {
          // The hold expires on its own if release cannot be recorded.
        }
      }
      throw error;
    }
  }

  /** Claims the next pending interactive session for a self-hosted runner. */
  async claimInteractiveSession(machine: CloudMachine): Promise<{
    session: CloudSession;
    launch: CloudInteractiveLaunch;
    bundleDownloadPath: string;
    bundleKey: string;
  } | null> {
    if (machine.provider !== "byo") return null;
    const now = this.now();
    const sessions = await this.store.activeSessionsForMachine(machine.machineId, now);
    const candidate = sessions
      .filter(
        (session) =>
          session.state === "pending" &&
          !session.runnerClaimedAtMs &&
          session.phase !== "failed" &&
          session.launchConfig,
      )
      .sort((a, b) => a.createdAtMs - b.createdAtMs)[0];
    if (!candidate || !candidate.launchConfig) return null;
    const launch = candidate.launchConfig;
    const bundle = await this.store.getBundle(candidate.accountId, launch.bundleId);
    if (!bundle || bundle.keyEnvelope.mode !== "escrow" || !this.escrowKeyB64) {
      const failed: CloudSession = {
        ...candidate,
        phase: "failed",
        errorCode: "CLOUD_PROFILE_STATE_UNREADABLE",
        errorMessage:
          "The saved Cloud profile could not be unlocked. Sync this profile again from Keres desktop.",
      };
      await this.store.updateSession(failed);
      throw new CloudError(
        "CLOUD_PROFILE_STATE_UNREADABLE",
        "The saved Cloud profile could not be unlocked. Sync this profile again from Keres desktop.",
        409,
      );
    }
    let bundleKey: string;
    try {
      bundleKey = await unwrapDataKey(this.escrowKeyB64, bundle.keyEnvelope);
    } catch {
      const failed: CloudSession = {
        ...candidate,
        phase: "failed",
        errorCode: "CLOUD_PROFILE_STATE_UNREADABLE",
        errorMessage:
          "The saved Cloud profile could not be unlocked. Sync this profile again from Keres desktop.",
      };
      await this.store.updateSession(failed);
      throw new CloudError(
        "CLOUD_PROFILE_STATE_UNREADABLE",
        "The saved Cloud profile could not be unlocked. Sync this profile again from Keres desktop.",
        409,
      );
    }
    const claimed: CloudSession = {
      ...candidate,
      runnerClaimedAtMs: now,
      phase: "booting",
    };
    await this.store.updateSession(claimed);
    return {
      session: claimed,
      launch,
      bundleDownloadPath: launch.bundleDownloadPath,
      bundleKey,
    };
  }

  /** Lets a runner watch its interactive session for close/expiry requests. */
  async runnerSessionStatus(machine: CloudMachine, sessionId: string): Promise<CloudSession> {
    const session = await this.store.getSession(sessionId);
    if (!session || session.machineId !== machine.machineId) {
      throw new CloudError("CLOUD_SESSION_EXPIRED", "Session not found.", 404);
    }
    return session;
  }

  /** Computes whether the Worker can stream this live session right now. */
  streamAvailability(
    session: CloudSession,
    machine: CloudMachine | null,
    envAppName: string | undefined,
  ): { available: boolean; code: string; message: string } {
    if (session.state === "closed" || session.state === "expired") {
      return {
        available: false,
        code: "CLOUD_SESSION_CLOSED",
        message: "This cloud browser session has ended. Start a new session.",
      };
    }
    if (!machine) {
      return {
        available: false,
        code: "CLOUD_BROWSER_MACHINE_GONE",
        message: "The cloud browser machine is no longer available. Start a new session.",
      };
    }
    if (machine.provider === "byo") {
      if (!machine.publicBaseUrl) {
        return {
          available: false,
          code: "CLOUD_BROWSER_ENDPOINT_REQUIRED",
          message: "This self-hosted runner has no public browser URL configured.",
        };
      }
      return { available: true, code: "", message: "" };
    }
    if (machine.provider !== "fly") {
      return {
        available: false,
        code: "CLOUD_BROWSER_UNSUPPORTED",
        message: "This runner cannot stream a cloud browser.",
      };
    }
    if (!(machine.workspaceAppName || envAppName)) {
      return {
        available: false,
        code: "CLOUD_NOT_CONFIGURED",
        message: "Cloud browser streaming is not configured on this deployment.",
      };
    }
    return { available: true, code: "", message: "" };
  }

  async authenticateSessionToken(sessionId: string, token: string): Promise<CloudSession> {
    const session = await this.store.getSession(sessionId);
    if (!session) throw new CloudError("CLOUD_SESSION_EXPIRED", "Session not found.", 404);
    if (session.expiresAtMs <= this.now()) {
      throw new CloudError("CLOUD_SESSION_EXPIRED", "Session expired.", 401);
    }
    if ((await hashToken(token)) !== session.tokenHash) {
      throw new CloudError("CLOUD_UNAUTHORIZED", "Session token is invalid.", 401);
    }
    return session;
  }

  /** Called only after a real WebSocket upgrade, never at session creation. */
  async markSessionConnected(sessionId: string, token: string): Promise<CloudSession> {
    const session = await this.authenticateSessionToken(sessionId, token);
    const now = this.now();
    const connected: CloudSession = {
      ...session,
      state: session.state === "pending" ? "active" : session.state,
      phase: session.phase === "failed" ? session.phase : "connected",
      connectedAtMs: session.connectedAtMs > 0 ? session.connectedAtMs : now,
      lastSeenAtMs: now,
      expiresAtMs: Math.max(session.expiresAtMs, now + CLOUD_REMOTE_LOGIN_TTL_MS),
    };
    await this.store.updateSession(connected);
    return connected;
  }

  /** Extends an active remote-browser session. PWA clients heartbeat while visible. */
  async heartbeatSession(
    sessionId: string,
    token: string,
    background?: (task: Promise<void>) => void,
  ): Promise<CloudSession> {
    const session = await this.authenticateSessionToken(sessionId, token);
    if (session.state === "expired") {
      throw new CloudError("CLOUD_SESSION_EXPIRED", "Session expired.", 401);
    }
    if (session.state === "closed") {
      // Closing returns before the runner finishes saving. Clients may keep
      // polling the same session token to learn saved/failed state. Once the
      // terminal state is known, return it immediately and let machine
      // retirement run in the background (waitUntil) so Quit is not blocked
      // on Fly destroy latency.
      const finalize = () =>
        this.finalizeClosedSession(sessionId).catch((error) => {
          console.error("cloud_session_finalize_failed", sessionId, String(error));
        });
      if (session.stateStatus === "saved" || session.stateStatus === "failed") {
        const task = finalize();
        if (background) background(task);
        else await task;
        return session;
      }
      await finalize();
      return (await this.store.getSession(sessionId)) ?? session;
    }
    const now = this.now();
    const ready = session.phase === "ready" || session.phase === "connected";
    const bootDeadlineMs = session.createdAtMs + 240_000;
    if (!ready && now >= bootDeadlineMs) {
      const failed: CloudSession = {
        ...session,
        phase: "failed",
        errorCode: "CLOUD_BROWSER_BOOT_TIMEOUT",
        errorMessage: "The cloud browser did not finish starting in time. Start a new session.",
        lastSeenAtMs: now,
        expiresAtMs: Math.min(session.expiresAtMs, now),
      };
      await this.store.updateSession(failed);
      return failed;
    }
    if (!ready || session.phase === "failed") {
      return session;
    }
    const updated: CloudSession = {
      ...session,
      lastSeenAtMs: now,
      expiresAtMs: Math.max(session.expiresAtMs, now + CLOUD_REMOTE_LOGIN_TTL_MS),
    };
    await this.store.updateSession(updated);
    return updated;
  }

  async markSessionPhase(
    machine: CloudMachine,
    sessionId: string,
    phase: string,
    errorCode = "",
    errorMessage = "",
  ): Promise<CloudSession> {
    const session = await this.store.getSession(sessionId);
    if (!session || session.machineId !== machine.machineId) {
      throw new CloudError("CLOUD_SESSION_EXPIRED", "Session not found.", 404);
    }
    if (session.state === "closed" || session.state === "expired") {
      return session;
    }
    const normalized = SESSION_PHASES.has(phase) ? phase : "booting";
    if (session.phase === "failed" && normalized !== "failed") {
      return session;
    }
    if (
      normalized !== "ready" &&
      normalized !== "connected" &&
      this.now() >= session.createdAtMs + 240_000 &&
      normalized !== "failed"
    ) {
      const failed: CloudSession = {
        ...session,
        phase: "failed",
        errorCode: "CLOUD_BROWSER_BOOT_TIMEOUT",
        errorMessage: "The cloud browser did not finish starting in time. Start a new session.",
        expiresAtMs: this.now(),
      };
      await this.store.updateSession(failed);
      return failed;
    }
    const updated: CloudSession = {
      ...session,
      phase: normalized,
      errorCode: normalized === "failed" ? errorCode.trim().slice(0, 80) : "",
      errorMessage: normalized === "failed" ? errorMessage.trim().slice(0, 300) : "",
    };
    await this.store.updateSession(updated);
    return updated;
  }

  /**
   * Atomic save acknowledgement path used when the runner uploads a
   * Cloud-origin bundle (handleProfileSync). The bundle metadata and the
   * session state are written by the same request, so a dropped follow-up
   * state-ack request can never leave a closed session stuck saving.
   */
  async ackSessionSaved(
    accountId: string,
    sessionId: string,
    bundleId: string,
  ): Promise<CloudSession | null> {
    const session = await this.store.getSession(sessionId);
    if (!session || session.accountId !== accountId) return null;
    if (session.stateStatus === "saved") return session;
    const now = this.now();
    const updated: CloudSession = {
      ...session,
      stateBundleId: bundleId,
      stateSyncedAtMs: now,
      stateSavedAtMs: now,
      stateStatus: "saved",
      stateError: "",
      saveProgress: "saved",
      saveProgressAtMs: now,
      saveRetryRequestedAtMs: 0,
    };
    await this.store.updateSession(updated);
    return updated;
  }

  async markSessionState(
    machine: CloudMachine,
    sessionId: string,
    bundleId: string,
    explicitStatus = "",
    explicitError = "",
    progress = "",
  ): Promise<CloudSession> {
    const session = await this.store.getSession(sessionId);
    if (!session || session.machineId !== machine.machineId) {
      throw new CloudError("CLOUD_SESSION_EXPIRED", "Session not found.", 404);
    }
    if (session.stateStatus === "saved") return session;
    const now = this.now();
    if (explicitStatus === "saving") {
      const updated: CloudSession = {
        ...session,
        stateStatus: "saving",
        stateError: "",
        saveProgress: progress.trim().slice(0, 80) || "saving",
        saveProgressAtMs: now,
      };
      await this.store.updateSession(updated);
      return updated;
    }
    const failed =
      explicitStatus === "failed" ||
      (!bundleId && explicitStatus !== "saved" && explicitStatus !== "saving");
    const updated: CloudSession = failed
      ? {
          ...session,
          stateStatus: "failed",
          stateError:
            explicitError.trim().slice(0, 300) ||
            "The cloud browser could not save the latest profile state.",
          saveProgress: "failed",
          saveProgressAtMs: now,
        }
      : {
          ...session,
          stateBundleId: bundleId || session.stateBundleId || "",
          stateSyncedAtMs: now,
          stateSavedAtMs: now,
          stateStatus: "saved",
          stateError: "",
          saveProgress: "saved",
          saveProgressAtMs: now,
          saveRetryRequestedAtMs: 0,
        };
    await this.store.updateSession(updated);
    return updated;
  }

  /**
   * Re-arms a closed session whose profile save failed/timed out. The runner
   * keeps its saved bundle and retry window alive so the next poll/upload can
   * succeed without capturing the (stopped) browser again.
   */
  async retrySessionSave(
    accountId: string,
    sessionId: string,
    token: string,
  ): Promise<CloudSession> {
    const session = await this.store.getSession(sessionId);
    if (!session || session.accountId !== accountId) {
      throw new CloudError("CLOUD_SESSION_EXPIRED", "Session not found.", 404);
    }
    if ((await hashToken(token)) !== session.tokenHash) {
      throw new CloudError("CLOUD_UNAUTHORIZED", "Session token is invalid.", 401);
    }
    if (session.stateStatus === "saved") return session;
    if (session.stateStatus === "saving") return session;
    const now = this.now();
    const failedAt = session.saveProgressAtMs || session.closedAtMs || session.createdAtMs;
    if (session.stateStatus === "failed" && now - failedAt > CLOUD_SAVE_RETRY_GRACE_MS) {
      throw new CloudError(
        "CLOUD_SESSION_SAVE_UNAVAILABLE",
        "The previous Cloud browser can no longer save its profile. Start a new session.",
        409,
      );
    }
    const machine = await this.store.getMachine(accountId, session.machineId);
    if (!machine) {
      throw new CloudError(
        "CLOUD_SESSION_SAVE_UNAVAILABLE",
        "The previous Cloud browser machine is no longer available. Start a new session.",
        409,
      );
    }
    if (session.state !== "closed" && session.state !== "expired") {
      throw new CloudError(
        "CLOUD_SESSION_SAVE_UNAVAILABLE",
        "This Cloud browser session is still active.",
        409,
      );
    }
    const updated: CloudSession = {
      ...session,
      state: "closed",
      phase: "closed",
      closedAtMs: now,
      stateStatus: "saving",
      stateError: "",
      stateSavedAtMs: 0,
      saveProgress: "retrying",
      saveProgressAtMs: now,
      saveRetryRequestedAtMs: now,
    };
    await this.store.updateSession(updated);
    return updated;
  }

  async closeRemoteLogin(
    accountId: string,
    sessionId: string,
    background?: (task: Promise<void>) => void,
    skipSave = false,
  ): Promise<CloudSession> {
    const session = await this.store.getSession(sessionId);
    if (!session || session.accountId !== accountId) {
      throw new CloudError("CLOUD_SESSION_EXPIRED", "Session not found.", 404);
    }
    if (session.state === "closed") return session;
    const closedAtMs = this.now();
    // A session whose stream never connected has no browser activity to save.
    // Do not signal the runner or wait for profile export: retire it directly.
    const neverConnected = session.connectedAtMs === 0;
    const skipRunnerSave = neverConnected || skipSave;
    const closed: CloudSession = {
      ...session,
      state: "closed" as const,
      phase: "closed",
      errorCode: "",
      errorMessage: "",
      closedAtMs,
      stateStatus:
        session.stateStatus === "saved" || session.stateStatus === "failed"
          ? session.stateStatus
          : skipRunnerSave
            ? "saved"
            : "saving",
      stateError: "",
      saveProgress: skipRunnerSave ? "saved" : "closing",
      saveProgressAtMs: closedAtMs,
      ...(skipRunnerSave ? { stateSavedAtMs: closedAtMs } : { saveRetryRequestedAtMs: 0 }),
    };
    await this.store.updateSession(closed);
    const machine = await this.store.getMachine(accountId, session.machineId);
    if (machine) {
      const now = this.now();
      const startedAt = session.connectedAtMs;
      const seconds = startedAt > 0 ? Math.max(0, Math.floor((now - startedAt) / 1000)) : 0;
      if (startedAt > 0 && startedAt < now) {
        await this.store.recordUsage({
          id: `cu_interactive_${session.sessionId}`,
          accountId,
          orgId: machine.orgId,
          workspaceId: machine.workspaceId,
          machineId: machine.machineId,
          jobId: session.sessionId,
          startedAtMs: startedAt,
          endedAtMs: now,
          seconds,
          kind: "interactive",
        });
      }
      // Self-hosted runners stay online. Their interactive child watches the
      // session state, saves the profile when needed, and returns to idle.
      if (machine.provider === "byo") return closed;
      if (machine.executionMode === "ephemeral") {
        if (skipRunnerSave) {
          // Nothing changed (or the stream never connected): skip the browser
          // profile export and retire the machine immediately.
          const cleanup = this.finalizeClosedSession(session.sessionId).catch((error) => {
            console.error("cloud_session_finalize_failed", session.sessionId, String(error));
          });
          if (background) background(cleanup);
          else await cleanup;
          return closed;
        }
        // Signal the runner to save and exit without holding the response
        // open. Durable finalization happens in tick()/heartbeatSession()
        // after the saved acknowledgement arrives; a long waitUntil can be
        // terminated before the runner's upload completes.
        await this.signalGracefulStop(machine, background);
        if (machine.provider === "fly") return closed;
        const cleanup = this.finalizeClosedSession(session.sessionId);
        if (background) background(cleanup);
        else await cleanup;
        return closed;
      }
      if (this.creditHooks && machine.orgId && machine.provider !== "byo") {
        const runId = `interactive:${session.sessionId}`;
        try {
          if (seconds > 0) {
            await this.creditHooks.settle(
              machine.orgId,
              machine.workspaceId,
              runId,
              seconds,
              packForSize(machine.size).creditWeight,
            );
          } else {
            await this.creditHooks.release(machine.orgId, machine.workspaceId, runId);
          }
        } catch {
          // The hold remains visible to the operator audit and expiry sweep.
        }
      }
      const others = (await this.store.activeSessionsForMachine(machine.machineId, now)).filter(
        (candidate) => candidate.sessionId !== session.sessionId,
      );
      if (others.length > 0) return closed;
      try {
        await this.provider.stopMachine(machine);
      } catch {
        // Next tick retries.
      }
      await this.updateMachine(machine, { state: "stopped", lastSleepAtMs: now });
    }
    return closed;
  }

  private async signalGracefulStop(
    machine: CloudMachine,
    background?: (task: Promise<void>) => void,
  ): Promise<void> {
    if (machine.provider === "byo") return;
    if (!machine.providerMachineId) return;
    try {
      if (this.provider.signalMachine) {
        await this.provider.signalMachine(machine);
        return;
      }
      const task = this.provider.stopMachine(machine).catch(() => undefined);
      if (background) background(task);
      else await task;
    } catch (error) {
      // Signal endpoint failed/missing: start a bounded stop request in the
      // background; the durable tick retries if the machine stays alive.
      console.warn("cloud_signal_stop_failed", machine.machineId, String(error));
      const task = this.provider.stopMachine(machine).catch(() => undefined);
      if (background) background(task);
    }
  }

  /**
   * Finalizes a closed/expired session after its runner acknowledged saved
   * or failed profile state. Called by heartbeat polling and the cron tick so
   * cleanup is durable and never depends on a long Worker waitUntil task.
   */
  private async finalizeClosedSession(sessionId: string): Promise<void> {
    const session = await this.store.getSession(sessionId);
    if (!session || (session.state !== "closed" && session.state !== "expired")) return;
    // Legacy/bad rows can have an empty machine id; never query with "".
    if (!session.machineId) return;
    const machine = await this.store.getMachine(session.accountId, session.machineId);
    if (!machine || machine.executionMode !== "ephemeral") return;
    const now = this.now();
    const saveStartedAt = session.closedAtMs || session.createdAtMs;
    let current = session;
    if (
      (current.stateStatus === "saving" ||
        !current.stateStatus ||
        current.stateStatus === "none") &&
      now - saveStartedAt > CLOUD_INTERACTIVE_SAVE_TIMEOUT_MS
    ) {
      current = {
        ...current,
        stateStatus: "failed",
        stateError:
          "Timed out while saving the browser profile to Cloud. You can retry from Save & close.",
        saveProgress: "timed_out",
        saveProgressAtMs: now,
      };
      await this.store.updateSession(current);
      console.error("cloud_interactive_state_save_timeout", session.sessionId);
    }
    const durableSave = machine.provider === "fly";
    if (durableSave && current.stateStatus !== "saved") {
      if (current.stateStatus !== "failed") return;
      // Keep the ephemeral runner alive briefly so a failed/timed-out save can
      // be retried before the machine is retired.
      const failedAt = current.saveProgressAtMs || current.closedAtMs || now;
      if (now - failedAt < CLOUD_SAVE_RETRY_GRACE_MS) return;
    }
    if (!machine.providerMachineId) return;
    try {
      // The runner already received SIGTERM during close; finalization only
      // retires the ephemeral machine (and saved/failed cleanup no longer
      // needs another signal round-trip).
      await this.retireEphemeral(machine, {
        orgId: machine.orgId,
        workspaceId: machine.workspaceId,
        runId: `interactive:${session.sessionId}`,
        creditWeight: packForSize(machine.size).creditWeight,
        mode: "interactive",
        finishedAtMs: now,
        sessionId: session.sessionId,
      });
    } catch (error) {
      // Leave the row for the next tick retry; never hide a live machine.
      console.error("cloud_ephemeral_finalize_failed", session.sessionId, String(error));
    }
  }

  private async finalizeClosedSessions(): Promise<void> {
    let sessions: CloudSession[] = [];
    try {
      sessions = await this.store.closingSessions(50);
    } catch {
      return;
    }
    for (const session of sessions) {
      try {
        await this.finalizeClosedSession(session.sessionId);
      } catch (error) {
        console.error("cloud_session_finalize_failed", session.sessionId, String(error));
      }
    }
  }

  async authenticateMachine(token: string): Promise<CloudMachine> {
    if (!token) throw new CloudError("CLOUD_UNAUTHORIZED", "Machine token required.", 401);
    const machine = await this.store.findMachineByToken(await hashToken(token));
    if (!machine) {
      throw new CloudError("CLOUD_UNAUTHORIZED", "Machine token is invalid or expired.", 401);
    }
    return machine;
  }

  async verifyJobToken(machine: CloudMachine, jobId: string, jobToken: string): Promise<CloudJob> {
    const job = await this.store.getJob(jobId);
    if (!job || job.machineId !== machine.machineId) {
      throw new CloudError("CLOUD_JOB_NOT_FOUND", "Job not found.", 404);
    }
    if (!jobToken || (await hashToken(jobToken)) !== job.jobTokenHash) {
      throw new CloudError("CLOUD_UNAUTHORIZED", "Job token is invalid.", 401);
    }
    return job;
  }

  async getJob(accountId: string, jobId: string): Promise<CloudJob | null> {
    const job = await this.store.getJob(jobId);
    return job && job.accountId === accountId ? job : null;
  }

  async runnerReady(
    machine: CloudMachine,
    input: {
      runnerVersion?: string;
      imageVersion?: string;
      taskSchemaVersion?: number;
      publicBaseUrl?: string;
    } = {},
  ): Promise<CloudMachine> {
    const now = this.now();
    const patch: Partial<CloudMachine> = {
      runnerVersion: String(input.runnerVersion ?? machine.runnerVersion ?? "").slice(0, 80),
      imageVersion: String(input.imageVersion ?? machine.imageVersion ?? "").slice(0, 200),
      taskSchemaVersion: Math.max(
        0,
        Math.min(1000, Math.floor(Number(input.taskSchemaVersion) || 0)),
      ),
      readyAtMs: now,
    };
    if (machine.provider === "byo" && input.publicBaseUrl !== undefined) {
      const raw = input.publicBaseUrl.trim();
      patch.publicBaseUrl = raw ? normalizePublicBaseUrl(raw) : "";
    }
    if (machine.provider === "byo" || machine.state === "waking") {
      patch.state = "running";
    }
    return this.updateMachine(machine, patch);
  }

  async claimJob(machine: CloudMachine): Promise<{
    job: CloudJob;
    jobToken: string;
    bundleKey: string | null;
    profileBundleId: string;
    profileBundleKey: string | null;
  } | null> {
    if (machine.provider === "byo" && machine.state === "stopped") return null;
    if (machine.state === "waking") {
      await this.updateMachine(machine, { state: "running" });
    }
    const job = await this.store.claimNextJob(machine.machineId, this.now(), CLOUD_LEASE_MS);
    if (!job) return null;
    const baseBundle = job.bundleId
      ? await this.store.getBundle(job.accountId, job.bundleId)
      : null;
    const profileGroupId = baseBundle?.profileGroupId ?? "";
    const workspaceId = baseBundle?.workspaceId ?? job.workspaceId;
    let workspaceBundle =
      baseBundle?.bundleScope === "workspace" || baseBundle?.bundleScope === undefined
        ? baseBundle
        : null;
    if (!workspaceBundle && profileGroupId) {
      workspaceBundle = await this.store.latestBundle(
        job.accountId,
        profileGroupId,
        workspaceId,
        "workspace",
      );
    }
    let profileBundle: CloudBundle | null = null;
    if (workspaceBundle) {
      const latest = await this.store.latestBundle(
        job.accountId,
        workspaceBundle.profileGroupId,
        workspaceBundle.workspaceId || workspaceId,
      );
      if (
        latest &&
        latest.bundleId !== workspaceBundle.bundleId &&
        latest.createdAtMs >= workspaceBundle.createdAtMs
      ) {
        profileBundle = latest;
      }
    }
    const jobToken = randomToken();
    const claimed: CloudJob = {
      ...job,
      bundleId: workspaceBundle?.bundleId ?? null,
      state: "claimed",
      jobTokenHash: await hashToken(jobToken),
    };
    await this.store.updateJob(claimed);
    const unwrap = async (bundle: CloudBundle | null): Promise<string | null> => {
      if (!bundle || bundle.keyEnvelope.mode !== "escrow" || !this.escrowKeyB64) return null;
      try {
        return await unwrapDataKey(this.escrowKeyB64, bundle.keyEnvelope);
      } catch {
        return null;
      }
    };
    return {
      job: claimed,
      jobToken,
      bundleKey: await unwrap(workspaceBundle),
      profileBundleId: profileBundle?.bundleId ?? "",
      profileBundleKey: await unwrap(profileBundle),
    };
  }

  async heartbeat(machine: CloudMachine, jobId: string, progress: RunnerProgress): Promise<void> {
    const job = await this.store.getJob(jobId);
    if (!job || job.machineId !== machine.machineId) {
      throw new CloudError("CLOUD_JOB_NOT_FOUND", "Job not found.", 404);
    }
    const now = this.now();
    const phase = String(progress.phase ?? "")
      .trim()
      .slice(0, 80);
    const meaningfulPhase =
      phase && phase !== "running" && phase !== "waiting_for_schedule" && phase !== "keepalive";
    await this.store.updateJob({
      ...job,
      state: job.state === "claimed" ? "running" : job.state,
      leaseExpiresAtMs: now + CLOUD_LEASE_MS,
      ...(meaningfulPhase ? { progressPhase: phase, progressUpdatedAtMs: now } : {}),
    });
    if (machine.state === "waking") {
      await this.updateMachine(machine, { state: "running", lastWakeAtMs: now });
    }
  }

  async reportResult(
    machine: CloudMachine,
    jobId: string,
    input: JobResultInput,
  ): Promise<CloudJob> {
    const job = await this.store.getJob(jobId);
    if (!job || job.machineId !== machine.machineId) {
      throw new CloudError("CLOUD_JOB_NOT_FOUND", "Job not found.", 404);
    }
    const now = this.now();
    const finishedAt = input.finishedAtMs > 0 ? input.finishedAtMs : now;
    const startedAt = input.startedAtMs > 0 ? input.startedAtMs : (job.startedAtMs ?? now);
    const updated: CloudJob = {
      ...job,
      state: input.status,
      startedAtMs: startedAt,
      finishedAtMs: finishedAt,
      errorCode: input.errorCode,
      summary: input.summary.slice(0, 500),
      failureContext: input.failureContext ?? job.failureContext ?? null,
    };
    await this.store.updateJob(updated);
    if (this.alertHooks) {
      try {
        const schedule = (await this.store.listSchedules(job.accountId)).find(
          (candidate) => candidate.taskId === job.taskId && candidate.machineId === job.machineId,
        );
        await this.alertHooks.onRunTerminal({
          accountId: job.accountId,
          workspaceId: job.workspaceId,
          scheduleId: schedule?.scheduleId ?? `run-now:${job.taskId}`,
          taskId: job.taskId,
          taskName: job.taskName,
          runId: job.jobId,
          runNumber: 0,
          deepLink: job.kind === "manual" ? "/mobile/work?tab=runs" : undefined,
          status: input.status as
            "completed" | "failed" | "missed" | "needs_login" | "needs_unlock" | "cancelled",
          errorCode: input.errorCode ?? undefined,
          summary: input.summary,
          policy: schedule?.alertPolicy ?? undefined,
        });
      } catch {
        // Alerts never change the job result.
      }
    }
    const preExecutionFailure = isPreExecutionFailure(input);
    if (!preExecutionFailure) {
      try {
        await this.store.recordUsage({
          id: `cu_${job.jobId}`,
          accountId: job.accountId,
          orgId: job.orgId,
          workspaceId: job.workspaceId,
          machineId: job.machineId,
          jobId: job.jobId,
          startedAtMs: startedAt,
          endedAtMs: finishedAt,
          seconds: Math.max(0, Math.floor((finishedAt - startedAt) / 1000)),
          kind: "job",
        });
      } catch {
        // Usage accounting must not leave the machine looking alive forever.
      }
    }
    if (
      machine.executionMode !== "ephemeral" &&
      machine.alwaysOn !== true &&
      this.creditHooks &&
      job.orgId &&
      machine.provider !== "byo"
    ) {
      try {
        if (preExecutionFailure) {
          await this.creditHooks.release(job.orgId, job.workspaceId, job.occurrenceId);
        } else {
          await this.creditHooks.settle(
            job.orgId,
            job.workspaceId,
            job.occurrenceId,
            Math.max(0, Math.floor((finishedAt - startedAt) / 1000)),
            packForSize(machine.size).creditWeight,
          );
        }
      } catch {
        // Settlement is retried on the next reconciliation; never alter result.
      }
    }

    if (machine.executionMode === "ephemeral") {
      await this.retireEphemeral(machine, {
        orgId: job.orgId,
        workspaceId: job.workspaceId,
        runId: job.occurrenceId,
        creditWeight: packForSize(machine.size).creditWeight,
        mode: "job",
        finishedAtMs: finishedAt,
        jobId: job.jobId,
      });
      return updated;
    }

    let queued: CloudJob[] = [];
    try {
      queued = await this.store.queuedJobsForMachine(job.machineId);
    } catch {
      queued = [];
    }
    if (queued.length === 0) {
      if (machine.provider === "byo") {
        await this.updateMachine(machine, { state: "idle", lastSleepAtMs: now });
      } else {
        try {
          await this.provider.stopMachine(machine);
        } catch {
          // Watchdog and next tick recover a failed stop.
        }
        await this.updateMachine(machine, {
          state: "stopped",
          lastSleepAtMs: now,
        });
      }
    }
    return updated;
  }

  async machineSleep(machine: CloudMachine): Promise<void> {
    // Self-hosted runners stay online; sleep is a managed-provider concept.
    if (machine.provider === "byo") return;
    // The runner normally exits after reporting sleep. Also issue the
    // provider stop so a runner that lingers (or a failed exit) cannot leave
    // the machine billing in "running" after the job is finished.
    try {
      await this.provider.stopMachine(machine);
    } catch {
      // The watchdog/status reconciliation will retry observation.
    }
    await this.updateMachine(machine, { state: "stopped", lastSleepAtMs: this.now() });
  }

  async usage(
    accountId: string,
    workspaceId = "",
  ): Promise<{
    minutesUsed: number;
    jobMinutes: number;
    interactiveMinutes: number;
    machineMinutes: number;
    overlapMinutes: number;
    days: Array<{
      day: string;
      minutes: number;
      jobMinutes: number;
      interactiveMinutes: number;
    }>;
    entries: CloudUsageEntry[];
  }> {
    const limits = await this.accountLimits(accountId);
    const entries = (await this.store.usageSince(accountId, limits.periodStartMs)).filter(
      (entry) => !workspaceId || entry.workspaceId === workspaceId,
    );
    const totalSeconds = unionSeconds(entries);
    const jobSeconds = unionSeconds(
      entries.filter((entry) => entry.kind === "job" || entry.id.startsWith("cu_cj_")),
    );
    const machineSeconds = unionSeconds(
      entries.filter((entry) => entry.kind === "machine" || entry.id.startsWith("cu_machine_")),
    );
    const rawSeconds = entries.reduce((sum, entry) => sum + entry.seconds, 0);
    const interactiveSeconds = Math.max(0, totalSeconds - jobSeconds);
    const byDay = new Map<string, CloudUsageEntry[]>();
    for (const entry of entries) {
      const day = new Date(entry.startedAtMs).toISOString().slice(0, 10);
      const bucket = byDay.get(day) ?? [];
      bucket.push(entry);
      byDay.set(day, bucket);
    }
    const days = [...byDay.entries()]
      .sort(([a], [b]) => (a < b ? 1 : -1))
      .map(([day, items]) => {
        const minutes = unionSeconds(items);
        const jobs = unionSeconds(
          items.filter((entry) => entry.kind === "job" || entry.id.startsWith("cu_cj_")),
        );
        return {
          day,
          minutes: Math.floor(minutes / 60),
          jobMinutes: Math.floor(jobs / 60),
          interactiveMinutes: Math.floor(Math.max(0, minutes - jobs) / 60),
        };
      });
    return {
      minutesUsed: Math.floor(totalSeconds / 60),
      jobMinutes: Math.floor(jobSeconds / 60),
      interactiveMinutes: Math.floor(interactiveSeconds / 60),
      machineMinutes: Math.floor(machineSeconds / 60),
      overlapMinutes: Math.floor(Math.max(0, rawSeconds - totalSeconds) / 60),
      days,
      entries,
    };
  }

  private async startMachineUsage(
    accountId: string,
    machineId: string,
    startedAtMs: number,
    orgId = "",
    workspaceId = "",
  ): Promise<void> {
    const id = `cu_machine_${machineId}_${startedAtMs}`;
    await this.store.recordUsage({
      id,
      accountId,
      orgId,
      workspaceId,
      machineId,
      jobId: `machine:${machineId}`,
      startedAtMs,
      endedAtMs: startedAtMs,
      seconds: 0,
      kind: "machine",
    });
  }

  private async closeMachineUsage(machine: CloudMachine, endedAtMs: number): Promise<void> {
    if (machine.provider === "byo" || machine.lastWakeAtMs <= 0) return;
    const id = `cu_machine_${machine.machineId}_${machine.lastWakeAtMs}`;
    const existing = await this.store.getUsage(machine.accountId, id);
    if (!existing || existing.seconds > 0) return;
    const seconds = Math.max(0, Math.floor((endedAtMs - existing.startedAtMs) / 1000));
    if (seconds <= 0) return;
    await this.store.updateUsage({
      ...existing,
      endedAtMs,
      seconds,
      kind: "machine",
    });
  }

  private async recordUsageInterval(
    accountId: string,
    machineId: string,
    jobId: string,
    startedAtMs: number,
    endedAtMs: number,
    kind: "job" | "interactive",
    orgId = "",
    workspaceId = "",
  ): Promise<void> {
    if (endedAtMs <= startedAtMs) return;
    const id = kind === "job" ? `cu_${jobId}` : `cu_interactive_${jobId}`;
    await this.store.recordUsage({
      id,
      accountId,
      orgId,
      workspaceId,
      machineId,
      jobId,
      startedAtMs,
      endedAtMs,
      seconds: Math.max(0, Math.floor((endedAtMs - startedAtMs) / 1000)),
      kind,
    });
  }

  async recordUsageForTests(entry: CloudUsageEntry): Promise<void> {
    await this.store.recordUsage(entry);
  }

  /**
   * One scheduler pass. Safe to call from overlapping cron invocations:
   * jobs are idempotent by occurrence id, and a running machine never starts
   * a second one.
   */
  async tick(): Promise<void> {
    const now = this.now();
    const stage = async (name: string, run: () => Promise<void>) => {
      try {
        await run();
      } catch (error) {
        console.error("cloud_tick_stage_failed", name, String(error).slice(0, 300));
      }
    };
    await stage("schedules", async () => {
      const due = await this.store.dueSchedules(now, 50);
      for (const schedule of due) {
        try {
          await this.fireSchedule(schedule, now);
        } catch (error) {
          console.error("cloud_schedule_failed", schedule.scheduleId, String(error).slice(0, 300));
        }
      }
    });
    await stage("watchdog", () => this.watchdog(now));
    await stage("overdue_jobs", () => this.expireOverdueJobs(now));
    await stage("stale_jobs", () => this.expireStaleJobs(now));
    await stage("interactive_sessions", () => this.expireInteractiveSessions(now));
    await stage("closed_sessions", () => this.finalizeClosedSessions());
    await stage("network_usage", () => this.collectNetworkUsage(now));
  }

  /**
   * Charges provider costs that are not tied to compute seconds: the hourly
   * fixed IP and outbound data. Costs land in the same credit ledger as
   * compute so users see one understandable balance.
   */
  async networkUsage(
    accountId: string,
    workspaceId: string,
    limit = 50,
  ): Promise<{
    entries: CloudNetworkUsage[];
    totalCredits: number;
    totalBytes: number;
    totalHours: number;
    fixedIpCredits: number;
    dataCredits: number;
    dataBytes: number;
    fixedIpHours: number;
  }> {
    const entries = await this.store.listNetworkUsage(accountId, workspaceId, limit);
    const fixedIp = entries.filter((entry) => entry.kind === "fixed_ip");
    const data = entries.filter((entry) => entry.kind === "data");
    return {
      entries,
      totalCredits: entries.reduce((sum, entry) => sum + entry.credits, 0),
      totalBytes: data.reduce((sum, entry) => sum + entry.bytes, 0),
      totalHours: fixedIp.reduce((sum, entry) => sum + entry.hours, 0),
      fixedIpCredits: fixedIp.reduce((sum, entry) => sum + entry.credits, 0),
      dataCredits: data.reduce((sum, entry) => sum + entry.credits, 0),
      dataBytes: data.reduce((sum, entry) => sum + entry.bytes, 0),
      fixedIpHours: fixedIp.reduce((sum, entry) => sum + entry.hours, 0),
    };
  }

  async networkRuns(
    accountId: string,
    workspaceId: string,
    limit = 10,
  ): Promise<{
    windowStartMs: number;
    totalBytes: number;
    totalRuns: number;
    runs: Array<{ instanceId: string; machineId: string; profileGroupId: string; bytes: number }>;
  }> {
    if (!this.provider.usageByInstance) {
      return { windowStartMs: 0, totalBytes: 0, totalRuns: 0, runs: [] };
    }
    const now = this.now();
    const since = now - 24 * 60 * 60 * 1000;
    const machines = (await this.store.listMachines(accountId)).filter(
      (machine) =>
        machine.workspaceId === workspaceId &&
        machine.connectionMode === "fixed" &&
        machine.workspaceAppName,
    );
    const byProviderId = new Map(
      machines
        .filter((machine) => machine.providerMachineId)
        .map((machine) => [machine.providerMachineId, machine]),
    );
    const appNames = [
      ...new Set(machines.map((machine) => machine.workspaceAppName).filter(Boolean)),
    ];
    const rows = (
      await Promise.all(
        appNames.map(async (appName) => {
          const usage = await this.provider.usageByInstance!(appName!, since);
          return usage.map((row) => {
            const machine = byProviderId.get(row.instance);
            return {
              instanceId: row.instance,
              machineId: machine?.machineId ?? "",
              profileGroupId: machine?.profileGroupId ?? "",
              bytes: row.bytes,
            };
          });
        }),
      )
    ).flat();
    rows.sort((a, b) => b.bytes - a.bytes);
    return {
      windowStartMs: since,
      totalBytes: rows.reduce((sum, row) => sum + row.bytes, 0),
      totalRuns: rows.length,
      runs: rows.slice(0, Math.max(1, Math.min(20, limit))),
    };
  }

  async collectNetworkUsage(now = this.now()): Promise<void> {
    if (!this.creditHooks?.chargeNetwork) return;
    const machines = await this.store.listNetworkBillingMachines();
    if (machines.length === 0) return;
    const locations = await this.locations().catch(() => []);
    const groups = new Map(locations.map((location) => [location.code, location.dataRateGroup]));
    for (const machine of machines) {
      const appName = machine.workspaceAppName || "";
      if (!appName || !machine.accountId || !machine.orgId || machine.provider === "byo") {
        continue;
      }
      const lastIp = await this.store.latestNetworkUsage(machine.accountId, appName, "fixed_ip");
      const ipStart = lastIp?.periodEndMs ?? machine.createdAtMs;
      const hours = Math.floor((now - ipStart) / 3_600_000);
      if (hours > 0) {
        const providerCostUsd = hours * 0.005;
        const credits = await this.creditHooks.chargeNetwork(
          machine.orgId,
          machine.workspaceId,
          `network:${appName}:fixed_ip:${ipStart}:${hours}`,
          providerCostUsd,
          { kind: "fixed_ip", appName, region: machine.region, hours },
        );
        if (credits === 0 && providerCostUsd > 0) {
          try {
            await this.provider.stopMachine(machine);
            await this.updateMachine(machine, { state: "stopped", updatedAtMs: now });
          } catch {
            // The next tick retries.
          }
          continue;
        }
        if (credits > 0) {
          const entry: CloudNetworkUsage = {
            id: `cnu_${appName}_ip_${ipStart}_${hours}`,
            accountId: machine.accountId,
            orgId: machine.orgId,
            workspaceId: machine.workspaceId,
            appName,
            region: machine.region,
            kind: "fixed_ip",
            bytes: 0,
            hours,
            providerCostMicros: Math.round(providerCostUsd * 1_000_000),
            credits,
            periodStartMs: ipStart,
            periodEndMs: ipStart + hours * 3_600_000,
            createdAtMs: now,
          };
          await this.store.saveNetworkUsage(entry);
          await this.store.updateMachine({
            ...machine,
            networkBilledAtMs: entry.periodEndMs,
            updatedAtMs: now,
          });
        } else if (now - ipStart >= 24 * 60 * 60 * 1000 && this.provider.deleteApp) {
          // Credits stayed empty for the full grace window. Release the paid
          // IP and fall back to the free dynamic connection; profile data and
          // schedules stay intact.
          try {
            await this.provider.deleteApp(appName);
            await this.store.updateMachine({
              ...machine,
              connectionMode: "automatic",
              fixedIp: "",
              workspaceAppName: "",
              networkBilledAtMs: now,
              updatedAtMs: now,
            });
          } catch {
            // Keep the fixed IP record so the next tick can retry the release.
          }
        }
      }

      if (!this.provider.appUsage) continue;
      const lastData = await this.store.latestNetworkUsage(machine.accountId, appName, "data");
      const dataStart = lastData?.periodEndMs ?? machine.createdAtMs;
      if (now - dataStart < 3_600_000) continue;
      const usage = await this.provider.appUsage(appName, dataStart);
      if (usage.bytes <= 0) continue;
      const group = groups.get(machine.region);
      const rate = group === "premium" ? 0.12 : group === "regional" ? 0.04 : 0.02;
      const providerCostUsd = (usage.bytes / (1024 * 1024 * 1024)) * rate;
      const credits = await this.creditHooks.chargeNetwork(
        machine.orgId,
        machine.workspaceId,
        `network:${appName}:data:${dataStart}:${usage.bytes}`,
        providerCostUsd,
        { kind: "data", appName, region: machine.region, bytes: usage.bytes },
      );
      if (credits === 0 && providerCostUsd > 0) {
        try {
          await this.provider.stopMachine(machine);
          await this.updateMachine(machine, { state: "stopped", updatedAtMs: now });
        } catch {
          // The next tick retries.
        }
        continue;
      }
      if (credits > 0) {
        const entry: CloudNetworkUsage = {
          id: `cnu_${appName}_data_${dataStart}_${usage.bytes}`,
          accountId: machine.accountId,
          orgId: machine.orgId,
          workspaceId: machine.workspaceId,
          appName,
          region: machine.region,
          kind: "data",
          bytes: usage.bytes,
          hours: 0,
          providerCostMicros: Math.round(providerCostUsd * 1_000_000),
          credits,
          periodStartMs: dataStart,
          periodEndMs: now,
          createdAtMs: now,
        };
        await this.store.saveNetworkUsage(entry);
      }
    }
  }

  private async fireSchedule(schedule: CloudSchedule, now: number): Promise<void> {
    const settings = await this.cloudSettings(schedule.accountId, schedule.workspaceId);
    let machine = await this.store.getMachine(schedule.accountId, schedule.machineId);
    if (!machine) {
      await this.store.updateSchedule({
        ...schedule,
        state: "paused",
        lastError: "The cloud machine no longer exists.",
        updatedAtMs: now,
      });
      return;
    }
    const bundle = await this.store.latestBundle(
      schedule.accountId,
      schedule.profileGroupId,
      schedule.workspaceId,
      "workspace",
    );
    const gate = await this.executionBlocked(schedule.orgId, schedule.workspaceId);
    if (gate.blocked) {
      const skipped = await this.store.createJob(
        this.newJob(
          schedule.accountId,
          machine,
          schedule.taskId,
          `${schedule.taskId}:${schedule.runAtMs}`,
          "scheduled",
          now,
          schedule.runAtMs,
          null,
          schedule.taskName,
          schedule.scheduleLabel,
          settings.maxJobMinutes,
        ),
      );
      await this.store.updateJob({
        ...skipped,
        state: "missed",
        finishedAtMs: now,
        errorCode: "CLOUD_WORKSPACE_PAUSED",
        summary: gate.reason.slice(0, 500),
      });
      await this.alertHooks?.onRunTerminal({
        accountId: schedule.accountId,
        workspaceId: schedule.workspaceId,
        scheduleId: schedule.scheduleId,
        taskId: schedule.taskId,
        taskName: schedule.taskName,
        runId: `${schedule.taskId}:${schedule.runAtMs}`,
        runNumber: 0,
        status: "missed",
        errorCode: "CLOUD_WORKSPACE_PAUSED",
        summary: gate.reason,
        policy: schedule.alertPolicy ?? undefined,
      });
      await this.advanceSchedule(
        { ...schedule, missedCount: schedule.missedCount + 1 },
        now,
        gate.reason || "The workspace is paused.",
      );
      return;
    }
    const occurrenceId = `${schedule.taskId}:${schedule.runAtMs}`;
    if (this.creditHooks && machine.orgId && machine.provider !== "byo") {
      try {
        await this.creditHooks.reserve(
          machine.orgId,
          machine.workspaceId,
          occurrenceId,
          packForSize(machine.size).creditWeight,
        );
      } catch (error) {
        const message = error instanceof Error ? error.message : "Not enough credits for this run.";
        const blocked = await this.store.createJob(
          this.newJob(
            schedule.accountId,
            machine,
            schedule.taskId,
            occurrenceId,
            "scheduled",
            now,
            schedule.runAtMs,
            bundle?.bundleId ?? null,
            schedule.taskName,
            schedule.scheduleLabel,
            settings.maxJobMinutes,
          ),
        );
        await this.store.updateJob({
          ...blocked,
          state: "failed",
          finishedAtMs: now,
          errorCode: "CLOUD_CREDITS_EXHAUSTED",
          summary: message.slice(0, 500),
        });
        await this.advanceSchedule(schedule, now, message);
        return;
      }
    }
    if (this.alertHooks) {
      try {
        await this.alertHooks.onRunStarted({
          accountId: schedule.accountId,
          workspaceId: schedule.workspaceId,
          scheduleId: schedule.scheduleId,
          taskId: schedule.taskId,
          taskName: schedule.taskName,
          runId: `${schedule.taskId}:${schedule.runAtMs}`,
          runNumber: 0,
          policy: schedule.alertPolicy ?? undefined,
        });
      } catch {
        // Alert archival is best-effort.
      }
    }
    try {
      await this.ensureAllowance(schedule.accountId);
    } catch (error) {
      const message =
        error instanceof CloudError
          ? error.message
          : "The account has no cloud compute allowance left.";
      const blocked = await this.store.createJob(
        this.newJob(
          schedule.accountId,
          machine,
          schedule.taskId,
          `${schedule.taskId}:${schedule.runAtMs}`,
          "scheduled",
          now,
          schedule.runAtMs,
          bundle?.bundleId ?? null,
          schedule.taskName,
          schedule.scheduleLabel,
          settings.maxJobMinutes,
        ),
      );
      await this.store.updateJob({
        ...blocked,
        state: "failed",
        finishedAtMs: now,
        errorCode: "CLOUD_COMPUTE_EXHAUSTED",
        summary: message.slice(0, 500),
      });
      await this.alertHooks?.onRunTerminal({
        accountId: schedule.accountId,
        workspaceId: schedule.workspaceId,
        scheduleId: schedule.scheduleId,
        taskId: schedule.taskId,
        taskName: schedule.taskName,
        runId: `${schedule.taskId}:${schedule.runAtMs}`,
        runNumber: 0,
        status: "failed",
        errorCode: "CLOUD_COMPUTE_EXHAUSTED",
        summary: message,
        policy: schedule.alertPolicy ?? undefined,
      });
      await this.advanceSchedule(schedule, now, message);
      return;
    }

    const lateBy = now - schedule.runAtMs;
    if (lateBy > CLOUD_TASK_GRACE_MS && schedule.missedPolicy === "skip") {
      const missed = await this.store.createJob(
        this.newJob(
          schedule.accountId,
          machine,
          schedule.taskId,
          `${schedule.taskId}:${schedule.runAtMs}`,
          "scheduled",
          now,
          schedule.runAtMs,
          bundle?.bundleId ?? null,
          schedule.taskName,
          schedule.scheduleLabel,
          settings.maxJobMinutes,
        ),
      );
      await this.store.updateJob({
        ...missed,
        state: "missed",
        finishedAtMs: now,
        summary: "The control plane woke too late for this occurrence.",
      });
      await this.alertHooks?.onRunTerminal({
        accountId: schedule.accountId,
        workspaceId: schedule.workspaceId,
        scheduleId: schedule.scheduleId,
        taskId: schedule.taskId,
        taskName: schedule.taskName,
        runId: `${schedule.taskId}:${schedule.runAtMs}`,
        runNumber: 0,
        status: "missed",
        summary: "The control plane woke too late for this occurrence.",
        policy: schedule.alertPolicy ?? undefined,
      });
      await this.advanceSchedule(
        {
          ...schedule,
          missedCount: schedule.missedCount + 1,
        },
        now,
        "The occurrence was skipped because the control plane woke too late.",
      );
      return;
    }

    const runMachine =
      machine.executionMode === "ephemeral"
        ? await this.provisionEphemeralRun(machine, now, {
            KERES_MODE: "scheduled",
          })
        : await this.ensureMachineReadyForJob(machine, now);

    await this.store.createJob(
      this.newJob(
        schedule.accountId,
        runMachine,
        schedule.taskId,
        `${schedule.taskId}:${schedule.runAtMs}`,
        "scheduled",
        now,
        schedule.runAtMs,
        bundle?.bundleId ?? null,
        schedule.taskName,
        schedule.scheduleLabel,
        settings.maxJobMinutes,
      ),
    );

    const fired: CloudSchedule = {
      ...schedule,
      lastFiredAtMs: now,
      lastError: "",
      updatedAtMs: now,
    };
    await this.store.updateSchedule(fired);
    await this.advanceSchedule(fired, now);
  }

  private async advanceSchedule(
    schedule: CloudSchedule,
    now: number,
    lastError = "",
  ): Promise<void> {
    if (schedule.definition) {
      let next = nextOccurrence(schedule.definition, schedule.runAtMs);
      let guard = 0;
      while (next !== null && next <= now && guard < 10_000) {
        next = nextOccurrence(schedule.definition, next);
        guard += 1;
      }
      if (next === null) {
        await this.store.updateSchedule({
          ...schedule,
          state: "expired",
          lastError,
          updatedAtMs: now,
        });
        return;
      }
      await this.store.updateSchedule({
        ...schedule,
        runAtMs: next,
        wakeAtMs: Math.max(now, next - this.caps.wakeBufferMs),
        state: "queued",
        lastError,
        updatedAtMs: now,
      });
      return;
    }
    if (schedule.periodMs <= 0) {
      await this.store.updateSchedule({
        ...schedule,
        state: "expired",
        lastError,
        updatedAtMs: now,
      });
      return;
    }
    const next = schedule.runAtMs + schedule.periodMs;
    if (schedule.endAtMs !== null && next > schedule.endAtMs) {
      await this.store.updateSchedule({
        ...schedule,
        state: "expired",
        lastError,
        updatedAtMs: now,
      });
      return;
    }
    await this.store.updateSchedule({
      ...schedule,
      runAtMs: next,
      wakeAtMs: Math.max(now, next - this.caps.wakeBufferMs),
      state: "queued",
      lastError,
      updatedAtMs: now,
    });
  }

  /**
   * Reconciles a stale "running" control-plane state against the provider and
   * makes sure a machine is actually up for a queued job. Without this, a
   * runner that exited after its last job leaves the record "running" and the
   * next schedule creates a queued job that nobody ever claims.
   */
  private async ensureMachineReadyForJob(
    machine: CloudMachine,
    now: number,
    restartIfNoActive = false,
  ): Promise<CloudMachine> {
    let current = await this.reconcileMachine(machine);
    if (current.provider === "byo") return current;
    if (restartIfNoActive) {
      const jobs = await this.store.listJobs(current.accountId, 100);
      const active = jobs.some(
        (job) =>
          job.machineId === current.machineId &&
          (job.state === "claimed" || job.state === "running"),
      );
      if (!active && (current.state === "running" || current.state === "waking")) {
        if (current.lastWakeAtMs > 0 && current.lastWakeAtMs < now) {
          await this.recordUsageInterval(
            current.accountId,
            current.machineId,
            `interactive:${current.machineId}:${current.lastWakeAtMs}`,
            current.lastWakeAtMs,
            now,
            "interactive",
          );
        }
        try {
          await this.provider.stopMachine(current);
        } catch {
          // The wake below still replaces the machine configuration.
        }
        current = await this.updateMachine(current, {
          state: "stopped",
          lastSleepAtMs: now,
        });
      }
    }
    if (
      current.state === "stopped" ||
      current.state === "error" ||
      current.state === "stopping" ||
      current.state === "idle"
    ) {
      await this.wake(current, now);
    }
    return current;
  }
  private async wake(
    machine: CloudMachine,
    now: number,
    extraEnv: Record<string, string> = {},
  ): Promise<void> {
    if (machine.provider === "byo") {
      await this.updateMachine(machine, {
        state: "running",
        lastWakeAtMs: now,
      });
      return;
    }
    // Bring the physical volume up to the account's current pack/add-on
    // allowance before starting. Fly can extend but never shrink, so a
    // downgrade keeps the larger physical disk until the machine is reset.
    let volumeGb = machine.volumeGb;
    if (machine.executionMode === "persistent") {
      const limits = await this.accountLimits(machine.accountId);
      if (limits.volumeGb > volumeGb) {
        try {
          await this.provider.resizeVolume(machine, limits.volumeGb);
          volumeGb = limits.volumeGb;
        } catch {
          // Starting with the old volume is safer than refusing the run.
        }
      }
    }
    // Existing machines move to the current image on their next wake. The
    // volume is untouched; only the machine config is refreshed before start.
    let imageVersion = machine.imageVersion;
    if (imageVersion !== this.imageVersion) {
      await this.provider.updateImage(machine, this.imageVersion);
      imageVersion = this.imageVersion;
    }
    const token = randomToken();
    const updated: CloudMachine = {
      ...machine,
      imageVersion,
      volumeGb,
      state: "waking",
      tokenHash: await hashToken(token),
      tokenExpiresAtMs: now + CLOUD_MACHINE_TOKEN_TTL_MS,
      lastWakeAtMs: now,
      updatedAtMs: now,
    };
    await this.store.updateMachine(updated);
    await this.startMachineUsage(
      machine.accountId,
      machine.machineId,
      now,
      machine.orgId,
      machine.workspaceId,
    );
    try {
      await this.provider.startMachine(updated, token, extraEnv);
    } catch (error) {
      await this.store.updateMachine({
        ...updated,
        state: "error",
        updatedAtMs: now,
      });
      await this.closeMachineUsage({ ...updated, state: "error" }, now);
      throw error;
    }
  }

  /**
   * Cloud runs get a short wall-clock ceiling (BYO keeps the longer one).
   * Heartbeats keep the lease alive, so this sweep is what actually stops a
   * task that is still "running" but has already exceeded its cloud budget.
   */
  private async expireOverdueJobs(now: number): Promise<void> {
    const overdue = await this.store.overdueJobs(now);
    for (const job of overdue) {
      const machine = await this.store.getMachine(job.accountId, job.machineId);
      const byo = machine?.provider === "byo";
      const message = byo
        ? "The task exceeded the BYO job deadline."
        : "The task exceeded the 5-minute cloud limit and the machine was stopped.";
      await this.store.updateJob({
        ...job,
        state: "failed",
        finishedAtMs: now,
        errorCode: "CLOUD_JOB_TIMEOUT",
        summary: message,
      });
      const startedAt = job.startedAtMs ?? job.createdAtMs;
      if (startedAt < now) {
        await this.recordUsageInterval(
          job.accountId,
          job.machineId,
          job.jobId,
          startedAt,
          now,
          "job",
        );
      }
      if (machine) {
        if (machine.executionMode === "ephemeral") {
          await this.retireEphemeral(machine, {
            orgId: job.orgId,
            workspaceId: job.workspaceId,
            runId: job.occurrenceId,
            creditWeight: packForSize(machine.size).creditWeight,
            mode: "job",
            finishedAtMs: now,
            jobId: job.jobId,
          });
        } else {
          if (this.creditHooks && job.orgId && !byo) {
            try {
              await this.creditHooks.release(job.orgId, job.workspaceId, job.occurrenceId);
            } catch {
              // The hold expiry sweep will release it.
            }
          }
          if (!byo) {
            try {
              await this.provider.stopMachine(machine);
            } catch {
              // Next tick retries.
            }
          }
          await this.updateMachine(machine, {
            state: byo ? "idle" : "stopped",
            lastSleepAtMs: now,
          });
        }
      }
      if (this.alertHooks) {
        try {
          const schedule = (await this.store.listSchedules(job.accountId)).find(
            (candidate) => candidate.taskId === job.taskId && candidate.machineId === job.machineId,
          );
          await this.alertHooks.onRunTerminal({
            accountId: job.accountId,
            workspaceId: job.workspaceId,
            scheduleId: schedule?.scheduleId ?? `run-now:${job.taskId}`,
            taskId: job.taskId,
            taskName: job.taskName,
            runId: job.jobId,
            runNumber: 0,
            deepLink: job.kind === "manual" ? "/mobile/work?tab=runs" : undefined,
            status: "failed",
            errorCode: "CLOUD_JOB_TIMEOUT",
            summary: message,
            policy: schedule?.alertPolicy ?? undefined,
          });
        } catch {
          // Alerts never change job state.
        }
      }
    }
  }

  private async watchdog(now: number): Promise<void> {
    const expired = await this.store.runningJobs(now);
    for (const job of expired) {
      await this.store.updateJob({
        ...job,
        state: "failed",
        errorCode: "CLOUD_JOB_LEASE_EXPIRED",
        finishedAtMs: now,
        summary: "The runner stopped reporting before the job completed.",
      });
      const startedAt = job.startedAtMs ?? job.createdAtMs;
      if (startedAt < now) {
        await this.recordUsageInterval(
          job.accountId,
          job.machineId,
          job.jobId,
          startedAt,
          now,
          "job",
        );
      }
      const machine = await this.store.getMachine(job.accountId, job.machineId);
      if (machine) {
        if (machine.executionMode === "ephemeral") {
          await this.retireEphemeral(machine, {
            orgId: job.orgId,
            workspaceId: job.workspaceId,
            runId: job.occurrenceId,
            creditWeight: packForSize(machine.size).creditWeight,
            mode: "job",
            finishedAtMs: now,
            jobId: job.jobId,
          });
          continue;
        }
        if (
          this.creditHooks &&
          job.orgId &&
          machine.provider !== "byo" &&
          machine.alwaysOn !== true
        ) {
          try {
            await this.creditHooks.release(job.orgId, job.workspaceId, job.occurrenceId);
          } catch {
            // The expiry sweep will release it.
          }
        }
        if (machine.provider === "byo") {
          await this.updateMachine(machine, { state: "idle", updatedAtMs: now });
          continue;
        }
        try {
          await this.provider.stopMachine(machine);
        } catch {
          // Next tick retries.
        }
        await this.updateMachine(machine, { state: "error", updatedAtMs: now });
      }
    }

    const machines = await this.store.wakingMachines(now, this.caps.bootDeadlineMs);
    for (const machine of machines) {
      if (machine.provider === "byo") continue;
      if (machine.state === "waking") {
        try {
          await this.provider.stopMachine(machine);
        } catch {
          // Next tick retries.
        }
        await this.updateMachine(machine, { state: "error", updatedAtMs: now });
      }
    }
  }

  /**
   * A queued job whose machine never claimed it is dead work. Fail it
   * honestly after the boot deadline instead of letting it run hours later
   * when an unrelated wake happens.
   */
  private async expireStaleJobs(now: number): Promise<void> {
    const stale = await this.store.staleQueuedJobs(now, this.caps.bootDeadlineMs);
    for (const job of stale) {
      await this.store.updateJob({
        ...job,
        state: "failed",
        errorCode: "CLOUD_JOB_NOT_CLAIMED",
        finishedAtMs: now,
        summary: "The cloud machine did not pick up this run before the deadline.",
      });
    }
  }

  /**
   * Interactive noVNC sessions expire after five minutes. If the user never
   * closes the modal, the machine must still be stopped. Usage is billed only
   * from connectedAt, so a session that never connected costs nothing.
   */
  private async expireInteractiveSessions(now: number): Promise<void> {
    const sessions = await this.store.expiredSessions(now);
    for (const session of sessions) {
      const expiring: CloudSession = {
        ...session,
        state: "expired",
        phase: "closed",
        closedAtMs: now,
        stateStatus:
          session.stateStatus === "saved" || session.stateStatus === "failed"
            ? session.stateStatus
            : "saving",
      };
      await this.store.updateSession(expiring);
      const machine = await this.store.getMachine(session.accountId, session.machineId);
      const orgId = machine?.orgId || session.orgId;
      const workspaceId = machine?.workspaceId || session.workspaceId;
      const startedAt = session.connectedAtMs;
      const seconds = startedAt > 0 ? Math.max(0, Math.floor((now - startedAt) / 1000)) : 0;
      if (startedAt > 0 && startedAt < now) {
        await this.recordUsageInterval(
          session.accountId,
          session.machineId,
          session.sessionId,
          startedAt,
          now,
          "interactive",
          orgId,
          workspaceId,
        );
      }
      if (machine?.provider === "byo") {
        // The runner child polls the session state and flushes its profile
        // before exiting; the self-hosted machine itself stays online.
        continue;
      }
      if (machine) {
        await this.signalGracefulStop(machine);
      }
      if (machine?.executionMode === "ephemeral") {
        // Finalized by tick()/heartbeat once the runner acknowledges saved or
        // failed, or after the durable save timeout.
        continue;
      }
      if (this.creditHooks && orgId && (!machine || machine.provider !== "byo")) {
        const runId = `interactive:${session.sessionId}`;
        try {
          if (seconds > 0) {
            await this.creditHooks.settle(
              orgId,
              workspaceId,
              runId,
              seconds,
              packForSize(machine?.size ?? "standard").creditWeight,
            );
          } else {
            await this.creditHooks.release(orgId, workspaceId, runId);
          }
        } catch {
          // The operator audit surfaces the remaining active hold.
        }
      }
      if (!machine) continue;
      const others = (await this.store.activeSessionsForMachine(machine.machineId, now)).filter(
        (candidate) => candidate.sessionId !== session.sessionId,
      );
      if (others.length > 0) continue;
      if (machine.provider !== "byo") {
        try {
          await this.provider.stopMachine(machine);
        } catch {
          // Next tick retries.
        }
      }
      await this.updateMachine(machine, { state: "stopped", lastSleepAtMs: now });
    }
  }

  private newJob(
    accountId: string,
    machine: CloudMachine,
    taskId: string,
    occurrenceId: string,
    kind: CloudJob["kind"],
    now: number,
    notBeforeMs: number,
    bundleId: string | null,
    taskName = "",
    scheduleLabel = "",
    maxJobMinutes?: number,
  ): CloudJob {
    return {
      jobId: `cj_${taskId}_${now}`.slice(0, 128),
      accountId,
      orgId: machine.orgId,
      workspaceId: machine.workspaceId,
      machineId: machine.machineId,
      taskId,
      taskName: taskName.slice(0, 120),
      scheduleLabel: scheduleLabel.slice(0, 160),
      occurrenceId,
      kind,
      state: "queued",
      bundleId,
      jobTokenHash: "",
      deadlineMs:
        now +
        (maxJobMinutes && maxJobMinutes > 0
          ? Math.max(1, Math.min(60, maxJobMinutes)) * 60_000
          : machine.provider === "byo"
            ? CLOUD_BYO_JOB_DEADLINE_MS
            : CLOUD_JOB_DEADLINE_MS),
      notBeforeMs,
      leaseExpiresAtMs: 0,
      createdAtMs: now,
      startedAtMs: null,
      finishedAtMs: null,
      errorCode: null,
      summary: "",
    };
  }

  /** Creates a one-run machine (no volume) and starts it with its token. */
  private async provisionEphemeralRun(
    template: CloudMachine,
    now: number,
    extraEnv: Record<string, string> = {},
  ): Promise<CloudMachine> {
    const machineId = newId("cm");
    const token = randomToken();
    let created: { providerMachineId: string; volumeId: string } | null = null;
    try {
      created = await this.provider.createMachine({
        machineId,
        accountId: template.accountId,
        region: template.region,
        size: template.size,
        volumeGb: 0,
        imageVersion: this.imageVersion,
        ephemeral: true,
        machineToken: token,
        env: extraEnv,
        appName: template.workspaceAppName || undefined,
      });
      const run: CloudMachine = {
        ...template,
        machineId,
        providerMachineId: created.providerMachineId,
        imageVersion: this.imageVersion,
        volumeId: "",
        // Unique per run so the workspace/profile-group uniqueness invariant is
        // preserved. The job carries the bundle id, so the suffix is internal.
        profileGroupId: `${template.profileGroupId}#run#${machineId.slice(-10)}`,
        executionMode: "ephemeral",
        // Fly starts an ephemeral machine as part of create. It checks in with
        // runner/ready, which promotes this to running.
        state: "waking",
        tokenHash: await hashToken(token),
        tokenExpiresAtMs: now + CLOUD_MACHINE_TOKEN_TTL_MS,
        lastWakeAtMs: now,
        lastSleepAtMs: 0,
        createdAtMs: now,
        updatedAtMs: now,
      };
      await this.store.ensureMachine(run);
      await this.startMachineUsage(run.accountId, run.machineId, now, run.orgId, run.workspaceId);
      return run;
    } catch (error) {
      if (created) {
        try {
          await this.provider.destroyMachine({
            ...template,
            machineId,
            providerMachineId: created.providerMachineId,
            volumeId: created.volumeId,
          });
        } catch {
          // The stale-run sweep retries provider cleanup if the row exists.
        }
      }
      throw error;
    }
  }

  /** Destroys an ephemeral run, closes usage, settles uptime, then removes it. */
  private async retireEphemeral(
    machine: CloudMachine,
    settlement?: EphemeralSettlement,
  ): Promise<void> {
    const startedAt = machine.lastWakeAtMs > 0 ? machine.lastWakeAtMs : machine.createdAtMs;
    const readyAt = machine.readyAtMs > 0 ? machine.readyAtMs : startedAt;
    const finishedAt = Math.max(startedAt, settlement?.finishedAtMs ?? this.now());
    if (machine.executionMode !== "ephemeral" || !machine.providerMachineId) {
      await this.closeMachineUsage(machine, this.now());
      await this.store.deleteMachine(machine.accountId, machine.machineId);
      return;
    }
    try {
      await this.updateMachine(machine, { state: "stopped" });
      await this.provider.destroyMachine(machine);
    } catch {
      // Keep the row so a later sweep can retry. Deleting it now would orphan
      // a provider machine that may still be running.
      try {
        await this.updateMachine(machine, { state: "error" });
      } catch {
        // The row still has its previous state and will be retried.
      }
      return;
    }
    const destroyedAt = this.now();
    await this.closeMachineUsage(machine, destroyedAt);
    if (settlement && this.creditHooks && settlement.orgId && machine.provider !== "byo") {
      const bootSeconds = Math.max(0, Math.floor((readyAt - startedAt) / 1000));
      const activeSeconds = Math.max(0, Math.floor((finishedAt - readyAt) / 1000));
      const teardownSeconds = Math.max(0, Math.floor((destroyedAt - finishedAt) / 1000));
      const billedSeconds = Math.max(0, Math.ceil((destroyedAt - startedAt) / 1000));
      try {
        await this.creditHooks.settle(
          settlement.orgId,
          settlement.workspaceId,
          settlement.runId,
          billedSeconds,
          settlement.creditWeight,
          {
            billingWindow: settlement.mode,
            machineStartedAt: startedAt,
            machineReadyAt: readyAt,
            machineFinishedAt: finishedAt,
            machineDestroyedAt: destroyedAt,
            bootSeconds,
            activeSeconds,
            teardownSeconds,
            billedSeconds,
            jobId: settlement.jobId ?? "",
            sessionId: settlement.sessionId ?? "",
          },
        );
      } catch {
        // The hold remains visible to the admin audit and expiry sweep.
      }
    }
    await this.store.deleteMachine(machine.accountId, machine.machineId);
  }

  private async requireMachine(accountId: string, machineId: string): Promise<CloudMachine> {
    const machine = await this.store.getMachine(accountId, machineId);
    if (!machine) throw new CloudError("CLOUD_MACHINE_NOT_FOUND", "Machine not found.", 404);
    return machine;
  }

  private ensureRunnerCompatible(machine: CloudMachine): void {
    if (!this.runnerCompatible()) {
      throw new CloudError(
        "CLOUD_RUNNER_OUTDATED",
        "The cloud runner needs an update before it can run this task.",
        409,
      );
    }
    // A runner that checked in but did not report a schema is an older image.
    // The first wake before a runner checks in is allowed.
    const neverReported = machine.readyAtMs > 0 && machine.taskSchemaVersion === 0;
    if (
      neverReported ||
      (machine.taskSchemaVersion > 0 && machine.taskSchemaVersion < CLOUD_TASK_SCHEMA_VERSION)
    ) {
      throw new CloudError(
        "CLOUD_RUNNER_OUTDATED",
        "The cloud runner needs an update before it can run this task.",
        409,
      );
    }
  }

  private async updateMachine(
    machine: CloudMachine,
    patch: Partial<CloudMachine>,
  ): Promise<CloudMachine> {
    const updated = { ...machine, ...patch, updatedAtMs: this.now() };
    await this.store.updateMachine(updated);
    if (["stopped", "idle", "error"].includes(updated.state)) {
      await this.closeMachineUsage(machine, updated.updatedAtMs);
    }
    return updated;
  }
}

export function newId(prefix: string): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  const body = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  return `${prefix}_${body}`;
}

export function randomToken(): string {
  const bytes = new Uint8Array(32);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (byte) =>
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".charAt(byte % 64),
  ).join("");
}

export async function hashToken(token: string): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(token));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export function validCloudId(value: unknown): value is string {
  return typeof value === "string" && CLOUD_ID_RE.test(value);
}

function monthStart(nowMs: number): number {
  const date = new Date(nowMs);
  return Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), 1);
}
