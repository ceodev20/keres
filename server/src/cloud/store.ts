// Cloud control-plane persistence (Stage 31A).
// Memory implementation for hermetic tests; Supabase implementation for
// deployed environments. Service data only (ADR-060 §5).

import type {
  CloudBundle,
  CloudJob,
  CloudMachine,
  CloudNetworkUsage,
  CloudSchedule,
  CloudSession,
  CloudUsageEntry,
  CloudWorkspaceSettings,
} from "./model.js";

export class CloudStoreError extends Error {
  constructor(
    readonly table: string,
    readonly status: number,
    readonly detail: string,
  ) {
    super(`cloud store ${table} failed (${status})`);
  }
}

export interface CloudStore {
  ensureMachine(machine: CloudMachine): Promise<CloudMachine>;
  getMachine(accountId: string, machineId: string): Promise<CloudMachine | null>;
  listMachines(accountId: string): Promise<CloudMachine[]>;
  listNetworkBillingMachines(): Promise<CloudMachine[]>;
  updateMachine(machine: CloudMachine): Promise<void>;
  deleteMachine(accountId: string, machineId: string): Promise<void>;
  findMachineByToken(tokenHash: string): Promise<CloudMachine | null>;

  upsertSchedule(schedule: CloudSchedule): Promise<void>;
  dueSchedules(nowMs: number, limit: number): Promise<CloudSchedule[]>;
  updateSchedule(schedule: CloudSchedule): Promise<void>;
  deleteSchedule(scheduleId: string): Promise<void>;
  cancelSchedulesForMachine(machineId: string): Promise<void>;
  listSchedules(accountId: string): Promise<CloudSchedule[]>;

  createJob(job: CloudJob): Promise<CloudJob>;
  getJob(jobId: string): Promise<CloudJob | null>;
  listJobs(accountId: string, limit: number): Promise<CloudJob[]>;
  claimNextJob(machineId: string, nowMs: number, leaseMs: number): Promise<CloudJob | null>;
  updateJob(job: CloudJob): Promise<void>;
  deleteJob(accountId: string, jobId: string): Promise<boolean>;
  clearTerminalJobs(accountId: string, workspaceId?: string): Promise<number>;
  runningJobs(nowMs: number): Promise<CloudJob[]>;
  overdueJobs(nowMs: number): Promise<CloudJob[]>;
  staleQueuedJobs(nowMs: number, maxAgeMs: number): Promise<CloudJob[]>;
  wakingMachines(nowMs: number, bootDeadlineMs: number): Promise<CloudMachine[]>;
  queuedJobsForMachine(machineId: string): Promise<CloudJob[]>;

  recordUsage(entry: CloudUsageEntry): Promise<void>;
  updateUsage(entry: CloudUsageEntry): Promise<void>;
  getUsage(accountId: string, id: string): Promise<CloudUsageEntry | null>;
  usageSince(accountId: string, sinceMs: number): Promise<CloudUsageEntry[]>;

  saveBundle(bundle: CloudBundle): Promise<void>;
  getBundle(accountId: string, bundleId: string): Promise<CloudBundle | null>;
  updateBundle(bundle: CloudBundle): Promise<void>;
  deleteBundle(accountId: string, bundleId: string): Promise<void>;
  latestBundle(
    accountId: string,
    profileGroupId: string,
    workspaceId?: string,
    scope?: "workspace" | "profile",
  ): Promise<CloudBundle | null>;

  saveSession(session: CloudSession): Promise<void>;
  getSession(sessionId: string): Promise<CloudSession | null>;
  activeSessionsForMachine(machineId: string, nowMs: number): Promise<CloudSession[]>;
  updateSession(session: CloudSession): Promise<void>;
  expiredSessions(nowMs: number): Promise<CloudSession[]>;
  closingSessions(limit?: number): Promise<CloudSession[]>;

  saveNetworkUsage(entry: CloudNetworkUsage): Promise<void>;
  latestNetworkUsage(
    accountId: string,
    appName: string,
    kind: CloudNetworkUsage["kind"],
  ): Promise<CloudNetworkUsage | null>;
  listNetworkUsage(
    accountId: string,
    workspaceId: string,
    limit: number,
  ): Promise<CloudNetworkUsage[]>;

  getCloudSettings(accountId: string, workspaceId: string): Promise<CloudWorkspaceSettings | null>;
  saveCloudSettings(settings: CloudWorkspaceSettings): Promise<void>;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export class MemoryCloudStore implements CloudStore {
  private machines = new Map<string, CloudMachine>();
  private schedules = new Map<string, CloudSchedule>();
  private jobs = new Map<string, CloudJob>();
  private usage: CloudUsageEntry[] = [];
  private bundles = new Map<string, CloudBundle>();
  private sessions = new Map<string, CloudSession>();
  private networkUsage: CloudNetworkUsage[] = [];
  private cloudSettings = new Map<string, CloudWorkspaceSettings>();

  private static machineKey(accountId: string, machineId: string): string {
    return `${accountId}/${machineId}`;
  }

  async ensureMachine(machine: CloudMachine): Promise<CloudMachine> {
    const key = MemoryCloudStore.machineKey(machine.accountId, machine.machineId);
    const existing = this.machines.get(key);
    if (existing) return clone(existing);
    this.machines.set(key, clone(machine));
    return clone(machine);
  }

  async getMachine(accountId: string, machineId: string): Promise<CloudMachine | null> {
    const found = this.machines.get(MemoryCloudStore.machineKey(accountId, machineId));
    return found ? clone(found) : null;
  }

  async listMachines(accountId: string): Promise<CloudMachine[]> {
    return [...this.machines.values()]
      .filter((machine) => machine.accountId === accountId)
      .map(clone);
  }

  async listNetworkBillingMachines(): Promise<CloudMachine[]> {
    return [...this.machines.values()]
      .filter((machine) => (machine.connectionMode ?? "automatic") === "fixed")
      .map(clone);
  }

  async updateMachine(machine: CloudMachine): Promise<void> {
    this.machines.set(
      MemoryCloudStore.machineKey(machine.accountId, machine.machineId),
      clone(machine),
    );
  }

  async deleteMachine(accountId: string, machineId: string): Promise<void> {
    this.machines.delete(MemoryCloudStore.machineKey(accountId, machineId));
    // Mirrors `keres_cloud_sessions.machine_id ... ON DELETE SET NULL`.
    for (const [sessionId, session] of this.sessions) {
      if (session.accountId === accountId && session.machineId === machineId) {
        this.sessions.set(sessionId, clone({ ...session, machineId: "" }));
      }
    }
  }

  async findMachineByToken(tokenHash: string): Promise<CloudMachine | null> {
    for (const machine of this.machines.values()) {
      if (machine.tokenHash === tokenHash && machine.tokenExpiresAtMs > Date.now()) {
        return clone(machine);
      }
    }
    return null;
  }

  async upsertSchedule(schedule: CloudSchedule): Promise<void> {
    this.schedules.set(schedule.scheduleId, clone(schedule));
  }

  async dueSchedules(nowMs: number, limit: number): Promise<CloudSchedule[]> {
    return [...this.schedules.values()]
      .filter((schedule) => schedule.state === "queued" && schedule.wakeAtMs <= nowMs)
      .sort((a, b) => a.wakeAtMs - b.wakeAtMs)
      .slice(0, limit)
      .map(clone);
  }

  async updateSchedule(schedule: CloudSchedule): Promise<void> {
    this.schedules.set(schedule.scheduleId, clone(schedule));
  }

  async deleteSchedule(scheduleId: string): Promise<void> {
    this.schedules.delete(scheduleId);
  }

  async listSchedules(accountId: string): Promise<CloudSchedule[]> {
    return [...this.schedules.values()]
      .filter((schedule) => schedule.accountId === accountId)
      .sort((a, b) => a.runAtMs - b.runAtMs)
      .map(clone);
  }

  async cancelSchedulesForMachine(machineId: string): Promise<void> {
    for (const [key, schedule] of this.schedules) {
      if (schedule.machineId === machineId) {
        this.schedules.set(key, { ...schedule, state: "paused" });
      }
    }
  }

  async createJob(job: CloudJob): Promise<CloudJob> {
    for (const existing of this.jobs.values()) {
      if (existing.accountId === job.accountId && existing.occurrenceId === job.occurrenceId) {
        return clone(existing);
      }
    }
    this.jobs.set(job.jobId, clone(job));
    return clone(job);
  }

  async getJob(jobId: string): Promise<CloudJob | null> {
    const found = this.jobs.get(jobId);
    return found ? clone(found) : null;
  }

  async listJobs(accountId: string, limit: number): Promise<CloudJob[]> {
    return [...this.jobs.values()]
      .filter((job) => job.accountId === accountId)
      .sort((a, b) => b.createdAtMs - a.createdAtMs)
      .slice(0, limit)
      .map(clone);
  }

  async claimNextJob(machineId: string, nowMs: number, leaseMs: number): Promise<CloudJob | null> {
    const candidates = [...this.jobs.values()]
      .filter((job) => job.machineId === machineId && job.state === "queued")
      .sort((a, b) => a.createdAtMs - b.createdAtMs);
    const job = candidates[0];
    if (!job) return null;
    job.state = "claimed";
    job.startedAtMs = nowMs;
    job.leaseExpiresAtMs = nowMs + leaseMs;
    this.jobs.set(job.jobId, clone(job));
    return clone(job);
  }

  async updateJob(job: CloudJob): Promise<void> {
    this.jobs.set(job.jobId, clone(job));
  }

  async deleteJob(accountId: string, jobId: string): Promise<boolean> {
    const job = this.jobs.get(jobId);
    if (!job || job.accountId !== accountId) return false;
    return this.jobs.delete(jobId);
  }

  async clearTerminalJobs(accountId: string, workspaceId?: string): Promise<number> {
    const terminal = new Set([
      "completed",
      "failed",
      "cancelled",
      "missed",
      "needs_login",
      "needs_unlock",
    ]);
    let cleared = 0;
    for (const [jobId, job] of this.jobs) {
      if (
        job.accountId === accountId &&
        (!workspaceId || job.workspaceId === workspaceId) &&
        terminal.has(job.state)
      ) {
        this.jobs.delete(jobId);
        cleared += 1;
      }
    }
    return cleared;
  }

  async overdueJobs(nowMs: number): Promise<CloudJob[]> {
    return [...this.jobs.values()]
      .filter(
        (job) =>
          (job.state === "claimed" || job.state === "running") &&
          job.deadlineMs > 0 &&
          job.deadlineMs <= nowMs,
      )
      .slice(0, 100)
      .map(clone);
  }

  async runningJobs(nowMs: number): Promise<CloudJob[]> {
    return [...this.jobs.values()]
      .filter(
        (job) =>
          (job.state === "claimed" || job.state === "running") &&
          job.leaseExpiresAtMs > 0 &&
          job.leaseExpiresAtMs <= nowMs,
      )
      .map(clone);
  }

  async staleQueuedJobs(nowMs: number, maxAgeMs: number): Promise<CloudJob[]> {
    return [...this.jobs.values()]
      .filter((job) => job.state === "queued" && job.notBeforeMs + maxAgeMs <= nowMs)
      .map(clone);
  }

  async wakingMachines(nowMs: number, bootDeadlineMs: number): Promise<CloudMachine[]> {
    return [...this.machines.values()]
      .filter(
        (machine) => machine.state === "waking" && nowMs - machine.lastWakeAtMs > bootDeadlineMs,
      )
      .map(clone);
  }

  async queuedJobsForMachine(machineId: string): Promise<CloudJob[]> {
    return [...this.jobs.values()]
      .filter((job) => job.machineId === machineId && job.state === "queued")
      .map(clone);
  }

  async recordUsage(entry: CloudUsageEntry): Promise<void> {
    if (this.usage.some((existing) => existing.id === entry.id)) return;
    this.usage.push(clone(entry));
  }
  async updateUsage(entry: CloudUsageEntry): Promise<void> {
    const index = this.usage.findIndex((existing) => existing.id === entry.id);
    if (index >= 0) this.usage[index] = clone(entry);
  }
  async getUsage(accountId: string, id: string): Promise<CloudUsageEntry | null> {
    const entry = this.usage.find((item) => item.accountId === accountId && item.id === id);
    return entry ? clone(entry) : null;
  }

  async usageSince(accountId: string, sinceMs: number): Promise<CloudUsageEntry[]> {
    return this.usage
      .filter((entry) => entry.accountId === accountId && entry.startedAtMs >= sinceMs)
      .map(clone);
  }

  async saveBundle(bundle: CloudBundle): Promise<void> {
    this.bundles.set(bundle.bundleId, clone(bundle));
  }

  async getBundle(accountId: string, bundleId: string): Promise<CloudBundle | null> {
    const found = this.bundles.get(bundleId);
    return found && found.accountId === accountId ? clone(found) : null;
  }

  async deleteBundle(accountId: string, bundleId: string): Promise<void> {
    const found = this.bundles.get(bundleId);
    if (found && found.accountId === accountId) this.bundles.delete(bundleId);
  }

  async updateBundle(bundle: CloudBundle): Promise<void> {
    this.bundles.set(bundle.bundleId, clone(bundle));
  }

  async latestBundle(
    accountId: string,
    profileGroupId: string,
    workspaceId?: string,
    scope?: "workspace" | "profile",
  ): Promise<CloudBundle | null> {
    const found = [...this.bundles.values()]
      .filter(
        (bundle) =>
          bundle.accountId === accountId &&
          bundle.profileGroupId === profileGroupId &&
          (workspaceId ? bundle.workspaceId === workspaceId || bundle.workspaceId === "" : true) &&
          (scope ? (bundle.bundleScope ?? "workspace") === scope : true) &&
          bundle.revokedAtMs === null &&
          bundle.objectKey.length > 0,
      )
      .sort((a, b) => b.createdAtMs - a.createdAtMs);
    // A cloud machine unlocks escrow bundles with its server-held key. A newer
    // device-key bundle is unusable there and must not shadow a decryptable
    // escrow bundle.
    const usable = found.find((bundle) => bundle.keyEnvelope.mode === "escrow") ?? found[0];
    return usable ? clone(usable) : null;
  }

  async saveSession(session: CloudSession): Promise<void> {
    this.sessions.set(session.sessionId, clone(session));
  }

  async getSession(sessionId: string): Promise<CloudSession | null> {
    const found = this.sessions.get(sessionId);
    return found ? clone(found) : null;
  }

  async updateSession(session: CloudSession): Promise<void> {
    this.sessions.set(session.sessionId, clone(session));
  }
  async activeSessionsForMachine(machineId: string, nowMs: number): Promise<CloudSession[]> {
    return [...this.sessions.values()]
      .filter(
        (session) =>
          session.machineId === machineId &&
          (session.state === "pending" || session.state === "active") &&
          session.expiresAtMs > nowMs,
      )
      .map(clone);
  }

  async expiredSessions(nowMs: number): Promise<CloudSession[]> {
    return [...this.sessions.values()]
      .filter(
        (session) =>
          (session.state === "pending" || session.state === "active") &&
          session.expiresAtMs <= nowMs,
      )
      .map(clone);
  }

  async closingSessions(limit = 50): Promise<CloudSession[]> {
    return [...this.sessions.values()]
      .filter((session) => session.state === "closed" || session.state === "expired")
      .slice(0, Math.max(1, Math.min(limit, 100)))
      .map(clone);
  }

  async getCloudSettings(
    accountId: string,
    workspaceId: string,
  ): Promise<CloudWorkspaceSettings | null> {
    const found = this.cloudSettings.get(`${accountId}/${workspaceId}`);
    return found ? clone(found) : null;
  }

  async saveCloudSettings(settings: CloudWorkspaceSettings): Promise<void> {
    this.cloudSettings.set(`${settings.accountId}/${settings.workspaceId}`, clone(settings));
  }

  async saveNetworkUsage(entry: CloudNetworkUsage): Promise<void> {
    if (this.networkUsage.some((item) => item.id === entry.id)) return;
    this.networkUsage.push(clone(entry));
  }

  async latestNetworkUsage(
    accountId: string,
    appName: string,
    kind: CloudNetworkUsage["kind"],
  ): Promise<CloudNetworkUsage | null> {
    const found = this.networkUsage
      .filter(
        (item) => item.accountId === accountId && item.appName === appName && item.kind === kind,
      )
      .sort((a, b) => b.periodEndMs - a.periodEndMs)[0];
    return found ? clone(found) : null;
  }

  async listNetworkUsage(
    accountId: string,
    workspaceId: string,
    limit: number,
  ): Promise<CloudNetworkUsage[]> {
    return this.networkUsage
      .filter((item) => item.accountId === accountId && item.workspaceId === workspaceId)
      .sort((a, b) => b.createdAtMs - a.createdAtMs)
      .slice(0, Math.max(1, Math.min(limit, 200)))
      .map(clone);
  }
}

// --- Supabase implementation ------------------------------------------------

type Row = Record<string, unknown>;

function serviceHeaders(env: CloudSupabaseEnv): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "content-type": "application/json",
  };
}

export interface CloudSupabaseEnv {
  SUPABASE_URL?: string;
  SUPABASE_SERVICE_ROLE_KEY?: string;
}

function restBase(env: CloudSupabaseEnv): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}

function iso(value: number): string {
  return new Date(value).toISOString();
}

function ms(value: unknown): number {
  if (typeof value === "number") return value;
  if (typeof value === "string") return Date.parse(value) || 0;
  return 0;
}

function machineFromRow(row: Row): CloudMachine {
  return {
    machineId: String(row.machine_id),
    accountId: String(row.account_id),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    provider: String(row.provider),
    providerMachineId: String(row.provider_machine_id),
    volumeId: String(row.volume_id),
    profileGroupId: String(row.profile_group_id),
    region: String(row.region),
    size: String(row.size),
    volumeGb: Number(row.volume_gb) || 10,
    keyMode: row.key_mode === "escrow" ? "escrow" : "device",
    executionMode: row.execution_mode === "ephemeral" ? "ephemeral" : "persistent",
    alwaysOn: row.always_on === true,
    connectionMode: row.connection_mode === "fixed" ? "fixed" : "automatic",
    fixedIp: String(row.fixed_ip ?? ""),
    workspaceAppName: String(row.workspace_app_name ?? ""),
    publicBaseUrl: String(row.public_base_url ?? ""),
    networkBilledAtMs: Number(row.network_billed_at_ms) || 0,
    state: String(row.state) as CloudMachine["state"],
    imageVersion: String(row.image_version),
    runnerVersion: String(row.runner_version ?? ""),
    taskSchemaVersion: Number(row.task_schema_version) || 0,
    readyAtMs: ms(row.ready_at),
    tokenHash: String(row.token_hash ?? ""),
    tokenExpiresAtMs: ms(row.token_expires_at),
    lastWakeAtMs: ms(row.last_wake_at),
    lastSleepAtMs: ms(row.last_sleep_at),
    createdAtMs: ms(row.created_at),
    updatedAtMs: ms(row.updated_at),
  };
}

function networkUsageFromRow(row: Row): CloudNetworkUsage {
  return {
    id: String(row.id),
    accountId: String(row.account_id),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    appName: String(row.app_name),
    region: String(row.region),
    kind: row.kind === "data" ? "data" : "fixed_ip",
    bytes: Number(row.bytes) || 0,
    hours: Number(row.hours) || 0,
    providerCostMicros: Number(row.provider_cost_micros) || 0,
    credits: Number(row.credits) || 0,
    periodStartMs: ms(row.period_start),
    periodEndMs: ms(row.period_end),
    createdAtMs: ms(row.created_at),
  };
}

function networkUsageRow(entry: CloudNetworkUsage): Row {
  return {
    id: entry.id,
    account_id: entry.accountId,
    org_id: entry.orgId,
    workspace_id: entry.workspaceId,
    app_name: entry.appName,
    region: entry.region,
    kind: entry.kind,
    bytes: entry.bytes,
    hours: entry.hours,
    provider_cost_micros: entry.providerCostMicros,
    credits: entry.credits,
    period_start: iso(entry.periodStartMs),
    period_end: iso(entry.periodEndMs),
    created_at: iso(entry.createdAtMs),
  };
}

function machineRow(machine: CloudMachine): Row {
  return {
    machine_id: machine.machineId,
    account_id: machine.accountId,
    org_id: machine.orgId,
    workspace_id: machine.workspaceId,
    provider: machine.provider,
    provider_machine_id: machine.providerMachineId,
    volume_id: machine.volumeId,
    profile_group_id: machine.profileGroupId,
    region: machine.region,
    size: machine.size,
    volume_gb: machine.volumeGb,
    key_mode: machine.keyMode,
    execution_mode: machine.executionMode,
    always_on: machine.alwaysOn === true,
    connection_mode: machine.connectionMode ?? "automatic",
    fixed_ip: machine.fixedIp ?? "",
    workspace_app_name: machine.workspaceAppName ?? "",
    public_base_url: machine.publicBaseUrl ?? "",
    network_billed_at_ms: machine.networkBilledAtMs ?? 0,
    state: machine.state,
    image_version: machine.imageVersion,
    runner_version: machine.runnerVersion,
    task_schema_version: machine.taskSchemaVersion,
    ready_at: iso(machine.readyAtMs),
    token_hash: machine.tokenHash,
    token_expires_at: iso(machine.tokenExpiresAtMs),
    last_wake_at: iso(machine.lastWakeAtMs),
    last_sleep_at: iso(machine.lastSleepAtMs),
    created_at: iso(machine.createdAtMs),
    updated_at: iso(machine.updatedAtMs),
  };
}

function scheduleFromRow(row: Row): CloudSchedule {
  return {
    scheduleId: String(row.schedule_id),
    accountId: String(row.account_id),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    machineId: String(row.machine_id ?? ""),
    taskId: String(row.task_id),
    taskName: String(row.task_name ?? ""),
    scheduleLabel: String(row.schedule_label ?? ""),
    profileGroupId: String(row.profile_group_id),
    recurrence: String(row.recurrence),
    periodMs: ms(row.period_ms),
    runAtMs: ms(row.run_at),
    wakeAtMs: ms(row.wake_at),
    endAtMs: row.end_at ? ms(row.end_at) : null,
    timezone: String(row.timezone),
    missedPolicy: row.missed_policy === "run_on_recovery" ? "run_on_recovery" : "skip",
    state: String(row.state) as CloudSchedule["state"],
    definition:
      row.schedule_json && typeof row.schedule_json === "object"
        ? (row.schedule_json as CloudSchedule["definition"])
        : null,
    alertPolicy:
      row.alert_policy && typeof row.alert_policy === "object"
        ? (row.alert_policy as Record<string, unknown>)
        : null,
    lastFiredAtMs: ms(row.last_fired_at),
    lastError: String(row.last_error ?? ""),
    missedCount: Number(row.missed_count) || 0,
    createdAtMs: ms(row.created_at),
    updatedAtMs: ms(row.updated_at),
  };
}

function scheduleRow(schedule: CloudSchedule): Row {
  return {
    schedule_id: schedule.scheduleId,
    account_id: schedule.accountId,
    org_id: schedule.orgId,
    workspace_id: schedule.workspaceId,
    machine_id: schedule.machineId,
    task_id: schedule.taskId,
    task_name: schedule.taskName,
    schedule_label: schedule.scheduleLabel,
    profile_group_id: schedule.profileGroupId,
    recurrence: schedule.recurrence,
    period_ms: schedule.periodMs,
    run_at: iso(schedule.runAtMs),
    wake_at: iso(schedule.wakeAtMs),
    end_at: schedule.endAtMs ? iso(schedule.endAtMs) : null,
    timezone: schedule.timezone,
    missed_policy: schedule.missedPolicy,
    state: schedule.state,
    schedule_json: schedule.definition,
    last_fired_at: schedule.lastFiredAtMs ? iso(schedule.lastFiredAtMs) : null,
    last_error: schedule.lastError,
    missed_count: schedule.missedCount,
    alert_policy: schedule.alertPolicy ?? null,
    created_at: iso(schedule.createdAtMs),
    updated_at: iso(schedule.updatedAtMs),
  };
}

function jobFromRow(row: Row): CloudJob {
  return {
    jobId: String(row.job_id),
    accountId: String(row.account_id),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    machineId: String(row.machine_id ?? ""),
    taskId: String(row.task_id),
    taskName: String(row.task_name ?? ""),
    scheduleLabel: String(row.schedule_label ?? ""),
    occurrenceId: String(row.occurrence_id),
    kind: String(row.kind) as CloudJob["kind"],
    state: String(row.state) as CloudJob["state"],
    bundleId: row.bundle_id ? String(row.bundle_id) : null,
    jobTokenHash: String(row.job_token_hash ?? ""),
    deadlineMs: ms(row.deadline),
    notBeforeMs: row.not_before ? ms(row.not_before) : ms(row.created_at),
    leaseExpiresAtMs: ms(row.lease_expires_at),
    createdAtMs: ms(row.created_at),
    startedAtMs: row.started_at ? ms(row.started_at) : null,
    finishedAtMs: row.finished_at ? ms(row.finished_at) : null,
    errorCode: row.error_code ? String(row.error_code) : null,
    summary: String(row.summary ?? ""),
    progressPhase: String(row.progress_phase ?? ""),
    progressUpdatedAtMs: row.progress_updated_at ? ms(row.progress_updated_at) : 0,
    failureContext: (row.failure_context as Record<string, unknown> | null) ?? null,
    triggerId: String(row.trigger_id ?? ""),
    triggerEventId: String(row.trigger_event_id ?? ""),
    triggerVars:
      row.trigger_vars && typeof row.trigger_vars === "object"
        ? (row.trigger_vars as Record<string, string>)
        : {},
  };
}

function jobRow(job: CloudJob): Row {
  return {
    job_id: job.jobId,
    account_id: job.accountId,
    org_id: job.orgId,
    workspace_id: job.workspaceId,
    machine_id: job.machineId || null,
    task_id: job.taskId,
    task_name: job.taskName,
    schedule_label: job.scheduleLabel,
    occurrence_id: job.occurrenceId,
    kind: job.kind,
    state: job.state,
    bundle_id: job.bundleId,
    job_token_hash: job.jobTokenHash,
    deadline: iso(job.deadlineMs),
    not_before: iso(job.notBeforeMs),
    lease_expires_at: iso(job.leaseExpiresAtMs),
    created_at: iso(job.createdAtMs),
    started_at: job.startedAtMs ? iso(job.startedAtMs) : null,
    finished_at: job.finishedAtMs ? iso(job.finishedAtMs) : null,
    error_code: job.errorCode,
    summary: job.summary,
    progress_phase: job.progressPhase ?? "",
    progress_updated_at: job.progressUpdatedAtMs ? iso(job.progressUpdatedAtMs) : null,
    failure_context: job.failureContext ?? null,
    trigger_id: job.triggerId ?? "",
    trigger_event_id: job.triggerEventId ?? "",
    trigger_vars: job.triggerVars ?? {},
  };
}

function bundleFromRow(row: Row): CloudBundle {
  return {
    bundleId: String(row.bundle_id),
    accountId: String(row.account_id),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    profileGroupId: String(row.profile_group_id),
    revision: Number(row.revision) || 0,
    sha256: String(row.sha256),
    bytes: Number(row.bytes) || 0,
    objectKey: String(row.object_key),
    keyEnvelope: row.key_envelope as CloudBundle["keyEnvelope"],
    source: row.source === "cloud" ? "cloud" : "desktop",
    bundleScope: row.bundle_scope === "profile" ? "profile" : "workspace",
    baseBundleId: String(row.base_bundle_id ?? ""),
    createdAtMs: ms(row.created_at),
    revokedAtMs: row.revoked_at ? ms(row.revoked_at) : null,
  };
}

function bundleRow(bundle: CloudBundle): Row {
  return {
    bundle_id: bundle.bundleId,
    account_id: bundle.accountId,
    org_id: bundle.orgId,
    workspace_id: bundle.workspaceId,
    profile_group_id: bundle.profileGroupId,
    revision: bundle.revision,
    sha256: bundle.sha256,
    bytes: bundle.bytes,
    object_key: bundle.objectKey,
    key_envelope: bundle.keyEnvelope,
    source: bundle.source ?? "desktop",
    bundle_scope: bundle.bundleScope === "profile" ? "profile" : "workspace",
    base_bundle_id: bundle.baseBundleId ?? "",
    created_at: iso(bundle.createdAtMs),
    revoked_at: bundle.revokedAtMs ? iso(bundle.revokedAtMs) : null,
  };
}

function sessionFromRow(row: Row): CloudSession {
  return {
    sessionId: String(row.session_id),
    accountId: String(row.account_id),
    orgId: String(row.org_id ?? ""),
    workspaceId: String(row.workspace_id ?? ""),
    // Nullable once the ephemeral machine is retired; the closed session row
    // stays readable so clients can observe saved/failed save state.
    machineId: String(row.machine_id ?? ""),
    tokenHash: String(row.token_hash),
    purpose: "remote_login",
    state: String(row.state) as CloudSession["state"],
    connectedAtMs: ms(row.connected_at),
    lastSeenAtMs: ms(row.last_seen_at),
    expiresAtMs: ms(row.expires_at),
    stateBundleId: String(row.state_bundle_id ?? ""),
    stateSyncedAtMs: row.state_synced_at ? ms(row.state_synced_at) : 0,
    stateStatus: (String(row.state_status ?? "none") as CloudSession["stateStatus"]) ?? "none",
    stateError: String(row.state_error ?? ""),
    stateSavedAtMs: row.state_saved_at ? ms(row.state_saved_at) : 0,
    closedAtMs: row.closed_at ? ms(row.closed_at) : 0,
    phase: String(row.phase ?? ""),
    errorCode: String(row.error_code ?? ""),
    errorMessage: String(row.error_message ?? ""),
    launchConfig:
      row.launch_config && typeof row.launch_config === "object"
        ? (row.launch_config as CloudSession["launchConfig"])
        : null,
    runnerClaimedAtMs: row.runner_claimed_at ? ms(row.runner_claimed_at) : 0,
    saveProgress: String(row.save_progress ?? ""),
    saveProgressAtMs: row.save_progress_at ? ms(row.save_progress_at) : 0,
    saveRetryRequestedAtMs: row.save_retry_requested_at ? ms(row.save_retry_requested_at) : 0,
    createdAtMs: ms(row.created_at),
  };
}

function sessionRow(session: CloudSession): Row {
  return {
    session_id: session.sessionId,
    account_id: session.accountId,
    org_id: session.orgId,
    workspace_id: session.workspaceId,
    machine_id: session.machineId || null,
    token_hash: session.tokenHash,
    purpose: session.purpose,
    state: session.state,
    connected_at: iso(session.connectedAtMs),
    last_seen_at: iso(session.lastSeenAtMs),
    expires_at: iso(session.expiresAtMs),
    state_bundle_id: session.stateBundleId ?? "",
    state_synced_at: session.stateSyncedAtMs ? iso(session.stateSyncedAtMs) : null,
    state_status: session.stateStatus ?? "none",
    state_error: session.stateError ?? "",
    state_saved_at: session.stateSavedAtMs ? iso(session.stateSavedAtMs) : null,
    closed_at: session.closedAtMs ? iso(session.closedAtMs) : null,
    phase: session.phase ?? "",
    error_code: session.errorCode ?? "",
    error_message: session.errorMessage ?? "",
    launch_config: session.launchConfig ?? null,
    runner_claimed_at: session.runnerClaimedAtMs ? iso(session.runnerClaimedAtMs) : null,
    save_progress: session.saveProgress ?? "",
    save_progress_at: session.saveProgressAtMs ? iso(session.saveProgressAtMs) : null,
    save_retry_requested_at: session.saveRetryRequestedAtMs
      ? iso(session.saveRetryRequestedAtMs)
      : null,
    created_at: iso(session.createdAtMs),
  };
}

export class SupabaseCloudStore implements CloudStore {
  constructor(private env: CloudSupabaseEnv) {}

  private async request(path: string, init: RequestInit = {}): Promise<Response> {
    return fetch(`${restBase(this.env)}${path}`, {
      ...init,
      headers: { ...serviceHeaders(this.env), ...(init.headers ?? {}) },
    });
  }

  private async failure(table: string, res: Response): Promise<CloudStoreError> {
    const detail = (await res.text().catch(() => "")).slice(0, 400);
    console.warn(`cloud_store_failed ${table} ${res.status} ${detail}`);
    return new CloudStoreError(table, res.status, detail);
  }

  private async rows(path: string): Promise<Row[]> {
    const table = path.split("/")[1] ?? "unknown";
    const res = await this.request(path);
    if (!res.ok) throw await this.failure(table, res);
    return (await res.json()) as Row[];
  }

  private async insert(table: string, row: Row, onConflict?: string): Promise<void> {
    const query = onConflict ? `?on_conflict=${encodeURIComponent(onConflict)}` : "";
    const res = await this.request(`/${table}${query}`, {
      method: "POST",
      headers: {
        prefer: onConflict ? "resolution=merge-duplicates,return=minimal" : "return=minimal",
      },
      body: JSON.stringify(row),
    });
    if (!res.ok) throw await this.failure(table, res);
  }

  private async patch(table: string, filter: string, row: Row): Promise<void> {
    const res = await this.request(`/${table}?${filter}`, {
      method: "PATCH",
      headers: { prefer: "return=minimal" },
      body: JSON.stringify(row),
    });
    if (!res.ok) throw await this.failure(table, res);
  }

  async ensureMachine(machine: CloudMachine): Promise<CloudMachine> {
    await this.insert("keres_cloud_machines", machineRow(machine), "machine_id");
    return machine;
  }

  async getMachine(accountId: string, machineId: string): Promise<CloudMachine | null> {
    if (!machineId.trim()) return null;
    const rows = await this.rows(
      `/keres_cloud_machines?account_id=eq.${encodeURIComponent(accountId)}&machine_id=eq.${encodeURIComponent(machineId)}&limit=1`,
    );
    return rows[0] ? machineFromRow(rows[0]) : null;
  }

  async listMachines(accountId: string): Promise<CloudMachine[]> {
    const rows = await this.rows(
      `/keres_cloud_machines?account_id=eq.${encodeURIComponent(accountId)}&select=*`,
    );
    return rows.map(machineFromRow);
  }

  async listNetworkBillingMachines(): Promise<CloudMachine[]> {
    const rows = await this.rows(
      "/keres_cloud_machines?connection_mode=eq.fixed&select=*&limit=1000",
    );
    return rows.map(machineFromRow);
  }

  async updateMachine(machine: CloudMachine): Promise<void> {
    await this.patch(
      "keres_cloud_machines",
      `machine_id=eq.${encodeURIComponent(machine.machineId)}`,
      machineRow(machine),
    );
  }

  async deleteMachine(accountId: string, machineId: string): Promise<void> {
    const res = await this.request(
      `/keres_cloud_machines?account_id=eq.${encodeURIComponent(accountId)}&machine_id=eq.${encodeURIComponent(machineId)}`,
      { method: "DELETE", headers: { prefer: "return=minimal" } },
    );
    if (!res.ok) throw await this.failure("keres_cloud_machines", res);
  }

  async findMachineByToken(tokenHash: string): Promise<CloudMachine | null> {
    const rows = await this.rows(
      `/keres_cloud_machines?token_hash=eq.${encodeURIComponent(tokenHash)}&token_expires_at=gt.${encodeURIComponent(new Date().toISOString())}&limit=1`,
    );
    return rows[0] ? machineFromRow(rows[0]) : null;
  }

  async upsertSchedule(schedule: CloudSchedule): Promise<void> {
    await this.insert("keres_cloud_schedules", scheduleRow(schedule), "schedule_id");
  }

  async dueSchedules(nowMs: number, limit: number): Promise<CloudSchedule[]> {
    const rows = await this.rows(
      `/keres_cloud_schedules?state=eq.queued&wake_at=lte.${encodeURIComponent(new Date(nowMs).toISOString())}&order=wake_at.asc&limit=${limit}`,
    );
    return rows.map(scheduleFromRow);
  }

  async updateSchedule(schedule: CloudSchedule): Promise<void> {
    await this.patch(
      "keres_cloud_schedules",
      `schedule_id=eq.${encodeURIComponent(schedule.scheduleId)}`,
      scheduleRow(schedule),
    );
  }

  async deleteSchedule(scheduleId: string): Promise<void> {
    const res = await this.request(
      `/keres_cloud_schedules?schedule_id=eq.${encodeURIComponent(scheduleId)}`,
      { method: "DELETE" },
    );
    if (!res.ok) throw await this.failure("keres_cloud_schedules", res);
  }

  async listSchedules(accountId: string): Promise<CloudSchedule[]> {
    const rows = await this.rows(
      `/keres_cloud_schedules?account_id=eq.${encodeURIComponent(accountId)}&order=run_at.asc`,
    );
    return rows.map(scheduleFromRow);
  }

  async cancelSchedulesForMachine(machineId: string): Promise<void> {
    await this.patch(
      "keres_cloud_schedules",
      `machine_id=eq.${encodeURIComponent(machineId)}&state=eq.queued`,
      { state: "paused", updated_at: new Date().toISOString() },
    );
  }

  async createJob(job: CloudJob): Promise<CloudJob> {
    await this.insert("keres_cloud_jobs", jobRow(job), "account_id,occurrence_id");
    const rows = await this.rows(
      `/keres_cloud_jobs?account_id=eq.${encodeURIComponent(job.accountId)}&occurrence_id=eq.${encodeURIComponent(job.occurrenceId)}&limit=1`,
    );
    return rows[0] ? jobFromRow(rows[0]) : job;
  }

  async getJob(jobId: string): Promise<CloudJob | null> {
    const rows = await this.rows(
      `/keres_cloud_jobs?job_id=eq.${encodeURIComponent(jobId)}&limit=1`,
    );
    return rows[0] ? jobFromRow(rows[0]) : null;
  }

  async listJobs(accountId: string, limit: number): Promise<CloudJob[]> {
    const rows = await this.rows(
      `/keres_cloud_jobs?account_id=eq.${encodeURIComponent(accountId)}&order=created_at.desc&limit=${limit}`,
    );
    return rows.map(jobFromRow);
  }

  async claimNextJob(machineId: string, nowMs: number, leaseMs: number): Promise<CloudJob | null> {
    const res = await this.request("/rpc/keres_claim_cloud_job", {
      method: "POST",
      body: JSON.stringify({
        p_machine_id: machineId,
        p_now: new Date(nowMs).toISOString(),
        p_lease_ms: leaseMs,
      }),
    });
    if (!res.ok) throw await this.failure("keres_claim_cloud_job", res);
    const body = await res.json();
    const row = Array.isArray(body) ? (body[0] as Row | undefined) : (body as Row);
    return row ? jobFromRow(row) : null;
  }

  async updateJob(job: CloudJob): Promise<void> {
    await this.patch("keres_cloud_jobs", `job_id=eq.${encodeURIComponent(job.jobId)}`, jobRow(job));
  }

  async deleteJob(accountId: string, jobId: string): Promise<boolean> {
    const res = await this.request(
      `/keres_cloud_jobs?account_id=eq.${encodeURIComponent(accountId)}&job_id=eq.${encodeURIComponent(jobId)}`,
      { method: "DELETE", headers: { prefer: "return=representation" } },
    );
    if (!res.ok) return false;
    const rows = (await res.json()) as Row[];
    return rows.length > 0;
  }

  async clearTerminalJobs(accountId: string, workspaceId?: string): Promise<number> {
    const states = "completed,failed,cancelled,missed,needs_login,needs_unlock";
    const res = await this.request(
      `/keres_cloud_jobs?account_id=eq.${encodeURIComponent(accountId)}${workspaceId ? `&workspace_id=eq.${encodeURIComponent(workspaceId)}` : ""}&state=in.(${states})`,
      { method: "DELETE", headers: { prefer: "return=representation" } },
    );
    if (!res.ok) return 0;
    try {
      const rows = (await res.json()) as unknown;
      return Array.isArray(rows) ? rows.length : 0;
    } catch {
      return 0;
    }
  }

  async overdueJobs(nowMs: number): Promise<CloudJob[]> {
    const rows = await this.rows(
      `/keres_cloud_jobs?state=in.(claimed,running)&deadline=lte.${encodeURIComponent(new Date(nowMs).toISOString())}&limit=100`,
    );
    return rows.map(jobFromRow);
  }

  async runningJobs(nowMs: number): Promise<CloudJob[]> {
    const rows = await this.rows(
      `/keres_cloud_jobs?state=in.(claimed,running)&lease_expires_at=lte.${encodeURIComponent(new Date(nowMs).toISOString())}&limit=100`,
    );
    return rows.map(jobFromRow);
  }

  async staleQueuedJobs(nowMs: number, maxAgeMs: number): Promise<CloudJob[]> {
    const rows = await this.rows(
      `/keres_cloud_jobs?state=eq.queued&not_before=lte.${encodeURIComponent(new Date(nowMs - maxAgeMs).toISOString())}&limit=100`,
    );
    return rows.map(jobFromRow);
  }

  async wakingMachines(nowMs: number, bootDeadlineMs: number): Promise<CloudMachine[]> {
    const rows = await this.rows(
      `/keres_cloud_machines?state=eq.waking&last_wake_at=lte.${encodeURIComponent(new Date(nowMs - bootDeadlineMs).toISOString())}&limit=100`,
    );
    return rows.map(machineFromRow);
  }

  async queuedJobsForMachine(machineId: string): Promise<CloudJob[]> {
    const rows = await this.rows(
      `/keres_cloud_jobs?machine_id=eq.${encodeURIComponent(machineId)}&state=eq.queued&order=created_at.asc&limit=100`,
    );
    return rows.map(jobFromRow);
  }

  async recordUsage(entry: CloudUsageEntry): Promise<void> {
    await this.insert(
      "keres_cloud_usage",
      {
        id: entry.id,
        account_id: entry.accountId,
        org_id: entry.orgId,
        workspace_id: entry.workspaceId,
        machine_id: entry.machineId,
        job_id: entry.jobId,
        started_at: iso(entry.startedAtMs),
        ended_at: iso(entry.endedAtMs),
        seconds: entry.seconds,
        kind: entry.kind ?? "job",
      },
      "id",
    );
  }

  async usageSince(accountId: string, sinceMs: number): Promise<CloudUsageEntry[]> {
    const rows = await this.rows(
      `/keres_cloud_usage?account_id=eq.${encodeURIComponent(accountId)}&started_at=gte.${encodeURIComponent(new Date(sinceMs).toISOString())}&order=started_at.desc&limit=1000`,
    );
    return rows.map((row) => {
      const id = String(row.id);
      const kind = id.startsWith("cu_machine_")
        ? "machine"
        : id.startsWith("cu_interactive_")
          ? "interactive"
          : row.kind === "machine" || row.kind === "interactive"
            ? (row.kind as CloudUsageEntry["kind"])
            : "job";
      return {
        id,
        accountId: String(row.account_id),
        orgId: String(row.org_id ?? ""),
        workspaceId: String(row.workspace_id ?? ""),
        machineId: String(row.machine_id),
        jobId: String(row.job_id),
        startedAtMs: ms(row.started_at),
        endedAtMs: ms(row.ended_at),
        seconds: Number(row.seconds) || 0,
        kind,
      };
    });
  }

  async updateUsage(entry: CloudUsageEntry): Promise<void> {
    await this.patch("keres_cloud_usage", `id=eq.${encodeURIComponent(entry.id)}`, {
      ended_at: iso(entry.endedAtMs),
      seconds: entry.seconds,
      kind: entry.kind ?? "job",
    });
  }

  async getUsage(accountId: string, id: string): Promise<CloudUsageEntry | null> {
    const rows = await this.rows(
      `/keres_cloud_usage?account_id=eq.${encodeURIComponent(accountId)}&id=eq.${encodeURIComponent(id)}&limit=1`,
    );
    if (!rows[0]) return null;
    const row = rows[0];
    return {
      id: String(row.id),
      accountId: String(row.account_id),
      orgId: String(row.org_id ?? ""),
      workspaceId: String(row.workspace_id ?? ""),
      machineId: String(row.machine_id),
      jobId: String(row.job_id),
      startedAtMs: ms(row.started_at),
      endedAtMs: ms(row.ended_at),
      seconds: Number(row.seconds) || 0,
      kind: String(row.id).startsWith("cu_machine_")
        ? "machine"
        : String(row.id).startsWith("cu_interactive_")
          ? "interactive"
          : row.kind === "machine" || row.kind === "interactive"
            ? (row.kind as CloudUsageEntry["kind"])
            : "job",
    };
  }

  async saveBundle(bundle: CloudBundle): Promise<void> {
    await this.insert("keres_cloud_bundles", bundleRow(bundle), "bundle_id");
  }

  async updateBundle(bundle: CloudBundle): Promise<void> {
    await this.patch(
      "keres_cloud_bundles",
      `account_id=eq.${encodeURIComponent(bundle.accountId)}&bundle_id=eq.${encodeURIComponent(bundle.bundleId)}`,
      bundleRow(bundle),
    );
  }

  async getBundle(accountId: string, bundleId: string): Promise<CloudBundle | null> {
    const rows = await this.rows(
      `/keres_cloud_bundles?account_id=eq.${encodeURIComponent(accountId)}&bundle_id=eq.${encodeURIComponent(bundleId)}&limit=1`,
    );
    return rows[0] ? bundleFromRow(rows[0]) : null;
  }

  async deleteBundle(accountId: string, bundleId: string): Promise<void> {
    const res = await this.request(
      `/keres_cloud_bundles?account_id=eq.${encodeURIComponent(accountId)}&bundle_id=eq.${encodeURIComponent(bundleId)}`,
      { method: "DELETE" },
    );
    if (!res.ok) throw await this.failure("keres_cloud_bundles", res);
  }

  async latestBundle(
    accountId: string,
    profileGroupId: string,
    workspaceId?: string,
    scope?: "workspace" | "profile",
  ): Promise<CloudBundle | null> {
    const rows = await this.rows(
      `/keres_cloud_bundles?account_id=eq.${encodeURIComponent(accountId)}&profile_group_id=eq.${encodeURIComponent(profileGroupId)}${workspaceId ? `&workspace_id=eq.${encodeURIComponent(workspaceId)}` : ""}${scope ? `&bundle_scope=eq.${scope}` : ""}&revoked_at=is.null&order=created_at.desc&limit=10`,
    );
    const uploaded = rows.filter((row) => String(row.object_key ?? "").length > 0);
    const escrow = uploaded.find((row) => {
      const envelope = row.key_envelope as { mode?: unknown } | null;
      return envelope?.mode === "escrow";
    });
    const selected = escrow ?? uploaded[0];
    return selected ? bundleFromRow(selected) : null;
  }

  async saveSession(session: CloudSession): Promise<void> {
    await this.insert("keres_cloud_sessions", sessionRow(session), "session_id");
  }

  async getSession(sessionId: string): Promise<CloudSession | null> {
    const rows = await this.rows(
      `/keres_cloud_sessions?session_id=eq.${encodeURIComponent(sessionId)}&limit=1`,
    );
    return rows[0] ? sessionFromRow(rows[0]) : null;
  }

  async updateSession(session: CloudSession): Promise<void> {
    await this.patch(
      "keres_cloud_sessions",
      `session_id=eq.${encodeURIComponent(session.sessionId)}`,
      sessionRow(session),
    );
  }
  async activeSessionsForMachine(machineId: string, nowMs: number): Promise<CloudSession[]> {
    const rows = await this.rows(
      `/keres_cloud_sessions?machine_id=eq.${encodeURIComponent(machineId)}` +
        `&state=in.(pending,active)&expires_at=gt.${encodeURIComponent(new Date(nowMs).toISOString())}&limit=20`,
    );
    return rows.map(sessionFromRow);
  }

  async expiredSessions(nowMs: number): Promise<CloudSession[]> {
    const rows = await this.rows(
      `/keres_cloud_sessions?state=in.(pending,active)&expires_at=lte.${encodeURIComponent(new Date(nowMs).toISOString())}&limit=100`,
    );
    return rows.map(sessionFromRow);
  }

  /** Closed sessions whose ephemeral machine still needs save/finalize work. */
  async closingSessions(limit = 50): Promise<CloudSession[]> {
    const rows = await this.rows(
      `/keres_cloud_sessions?state=in.(closed,expired)&order=created_at.desc&limit=${Math.max(1, Math.min(limit, 100))}`,
    );
    return rows.map(sessionFromRow);
  }

  async getCloudSettings(
    accountId: string,
    workspaceId: string,
  ): Promise<CloudWorkspaceSettings | null> {
    const rows = await this.rows(
      `/keres_cloud_workspace_settings?account_id=eq.${encodeURIComponent(accountId)}&workspace_id=eq.${encodeURIComponent(workspaceId)}&limit=1`,
    );
    const row = rows[0];
    if (!row) return null;
    return {
      accountId: String(row.account_id),
      workspaceId: String(row.workspace_id),
      maxJobMinutes: Number(row.max_job_minutes) || 5,
      browserSessionMinutes: Number(row.browser_session_minutes) || 30,
      defaultProfileId: String(row.default_profile_id ?? ""),
      updatedAtMs: ms(row.updated_at),
    };
  }

  async saveCloudSettings(settings: CloudWorkspaceSettings): Promise<void> {
    await this.insert(
      "keres_cloud_workspace_settings",
      {
        account_id: settings.accountId,
        workspace_id: settings.workspaceId,
        max_job_minutes: settings.maxJobMinutes,
        browser_session_minutes: settings.browserSessionMinutes,
        default_profile_id: settings.defaultProfileId,
        updated_at: iso(settings.updatedAtMs),
      },
      "account_id,workspace_id",
    );
  }

  async saveNetworkUsage(entry: CloudNetworkUsage): Promise<void> {
    await this.insert("keres_cloud_network_usage", networkUsageRow(entry), "id");
  }

  async latestNetworkUsage(
    accountId: string,
    appName: string,
    kind: CloudNetworkUsage["kind"],
  ): Promise<CloudNetworkUsage | null> {
    const rows = await this.rows(
      `/keres_cloud_network_usage?account_id=eq.${encodeURIComponent(accountId)}` +
        `&app_name=eq.${encodeURIComponent(appName)}&kind=eq.${encodeURIComponent(kind)}` +
        `&order=period_end.desc&limit=1`,
    );
    return rows[0] ? networkUsageFromRow(rows[0]) : null;
  }

  async listNetworkUsage(
    accountId: string,
    workspaceId: string,
    limit: number,
  ): Promise<CloudNetworkUsage[]> {
    const rows = await this.rows(
      `/keres_cloud_network_usage?account_id=eq.${encodeURIComponent(accountId)}` +
        `&workspace_id=eq.${encodeURIComponent(workspaceId)}` +
        `&order=created_at.desc&limit=${Math.max(1, Math.min(limit, 200))}`,
    );
    return rows.map(networkUsageFromRow);
  }
}
