// Cloud control-plane service (Stage 31A, ADR-060).
// Pure orchestration: wake decisions, job lifecycle, usage, watchdog.
// The provider API and persistence are injected boundaries.

import {
  CLOUD_ID_RE,
  DEFAULT_CAPS,
  type CloudBundle,
  type CloudCaps,
  type CloudJob,
  type CloudMachine,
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

export interface EnableCloudInput {
  mode: "managed";
  profileGroupId: string;
  region: string;
  size: string;
  volumeGb?: number;
  keyMode: "device" | "escrow";
}

export interface SyncScheduleInput {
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
  profileGroupId: string;
  revision: number;
  sha256: string;
  bytes: number;
  keyMode?: "device" | "escrow";
  dataKeyB64?: string;
  keyEnvelope?: CloudKeyEnvelope;
  objectKey: string;
}

export interface CloudAlertHooks {
  onRunStarted(input: {
    accountId: string;
    scheduleId: string;
    taskId: string;
    taskName: string;
    runId: string;
    runNumber: number;
    policy?: unknown;
  }): Promise<void>;
  onRunTerminal(input: {
    accountId: string;
    scheduleId: string;
    taskId: string;
    taskName: string;
    runId: string;
    runNumber: number;
    status: "completed" | "failed" | "missed" | "needs_login" | "needs_unlock" | "cancelled";
    errorCode?: string;
    summary?: string;
    policy?: unknown;
  }): Promise<void>;
}

export interface JobResultInput {
  status: CloudJob["state"];
  startedAtMs: number;
  finishedAtMs: number;
  summary: string;
  errorCode: string | null;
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

export class CloudService {
  constructor(
    private store: CloudStore,
    private provider: CloudProvider,
    private imageVersion: string,
    private caps: CloudCaps = DEFAULT_CAPS,
    private now: () => number = Date.now,
    private escrowKeyB64?: string,
    private limitsFor?: (accountId: string) => Promise<CloudAccountLimits>,
    private alertHooks?: CloudAlertHooks,
  ) {}

  caps_(): CloudCaps {
    return this.caps;
  }

  async enable(accountId: string, input: EnableCloudInput): Promise<CloudMachine> {
    const existing = (await this.store.listMachines(accountId)).find(
      (machine) => machine.profileGroupId === input.profileGroupId,
    );
    if (existing) return existing;

    const now = this.now();
    const machineId = newId("cm");
    const created = await this.provider.createMachine({
      machineId,
      accountId,
      region: input.region,
      size: input.size,
      volumeGb: input.volumeGb ?? packForSize(input.size).volumeGb,
      imageVersion: this.imageVersion,
    });
    const machine: CloudMachine = {
      machineId,
      accountId,
      provider: this.provider.name,
      providerMachineId: created.providerMachineId,
      volumeId: created.volumeId,
      profileGroupId: input.profileGroupId,
      region: input.region,
      size: input.size,
      volumeGb: input.volumeGb ?? packForSize(input.size).volumeGb,
      keyMode: input.keyMode,
      state: "stopped",
      imageVersion: this.imageVersion,
      tokenHash: "",
      tokenExpiresAtMs: 0,
      lastWakeAtMs: 0,
      lastSleepAtMs: 0,
      createdAtMs: now,
      updatedAtMs: now,
    };
    return this.store.ensureMachine(machine);
  }

  /**
   * BYO enrollment: create a machine record whose "provider" is the user's
   * own always-on runner. No Fly API is called; the returned token is the
   * runner credential.
   */
  async enrollByo(
    accountId: string,
    profileGroupId: string,
  ): Promise<{ machine: CloudMachine; token: string }> {
    const now = this.now();
    const existing = (await this.store.listMachines(accountId)).find(
      (machine) => machine.provider === "byo" && machine.profileGroupId === profileGroupId,
    );
    const token = randomToken();
    const tokenHash = await hashToken(token);
    const machineId = existing?.machineId ?? newId("cm");
    const machine: CloudMachine = existing
      ? {
          ...existing,
          state: "stopped",
          tokenHash,
          tokenExpiresAtMs: now + 30 * 24 * 60 * 60 * 1000,
          updatedAtMs: now,
        }
      : {
          machineId,
          accountId,
          provider: "byo",
          providerMachineId: `byo_${newId("node")}`,
          volumeId: "",
          profileGroupId,
          region: "self",
          size: "custom",
          volumeGb: 0,
          keyMode: "device",
          state: "stopped",
          imageVersion: "byo",
          tokenHash,
          tokenExpiresAtMs: now + 30 * 24 * 60 * 60 * 1000,
          lastWakeAtMs: 0,
          lastSleepAtMs: 0,
          createdAtMs: now,
          updatedAtMs: now,
        };
    await this.store.ensureMachine(machine);
    return { machine, token };
  }
  async getMachine(accountId: string, machineId: string): Promise<CloudMachine | null> {
    return this.store.getMachine(accountId, machineId);
  }

  async status(accountId: string): Promise<{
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
    const stored = await this.store.listMachines(accountId);
    const machines: CloudMachine[] = [];
    for (const machine of stored) {
      machines.push(await this.reconcileMachine(machine));
    }
    const jobs = await this.store.listJobs(accountId, 20);
    const schedules = await this.store.listSchedules(accountId);
    const limits = await this.accountLimits(accountId);
    const usage = await this.usage(accountId);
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

  async clearJobs(accountId: string): Promise<number> {
    return this.store.clearTerminalJobs(accountId);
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
  }

  async syncSchedule(accountId: string, input: SyncScheduleInput): Promise<CloudSchedule> {
    const machine = (await this.store.listMachines(accountId))[0];
    if (!machine) throw new CloudError("CLOUD_NOT_CONFIGURED", "Cloud is not enabled.", 409);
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
  ): Promise<CloudJob> {
    await this.ensureAllowance(accountId);
    const machine = (await this.store.listMachines(accountId)).find(
      (candidate) => candidate.profileGroupId === profileGroupId,
    );
    if (!machine) throw new CloudError("CLOUD_NOT_CONFIGURED", "Cloud is not enabled.", 409);
    const now = this.now();
    const bundle = await this.store.latestBundle(accountId, profileGroupId);
    const job = await this.store.createJob(
      this.newJob(
        accountId,
        machine,
        taskId,
        `manual:${taskId}:${now}`,
        "manual",
        now,
        now,
        bundle?.bundleId ?? null,
        taskName,
        "Run now",
      ),
    );
    const activeJob = (await this.store.listJobs(accountId, 20)).some(
      (candidate) =>
        candidate.machineId === machine.machineId &&
        (candidate.state === "claimed" || candidate.state === "running"),
    );
    if (!activeJob) {
      await this.ensureMachineReadyForJob(machine, now, true);
    }
    return job;
  }

  async syncBundle(accountId: string, input: SyncBundleInput): Promise<CloudBundle> {
    const now = this.now();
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
      profileGroupId: input.profileGroupId,
      revision: input.revision,
      sha256: input.sha256,
      bytes: input.bytes,
      objectKey: input.objectKey,
      keyEnvelope: envelope,
      createdAtMs: now,
      revokedAtMs: null,
    };
    await this.store.saveBundle(bundle);
    return bundle;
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

  async deleteJob(accountId: string, jobId: string): Promise<void> {
    const job = await this.store.getJob(jobId);
    if (!job || job.accountId !== accountId) {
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
    const machine = await this.store.getMachine(accountId, job.machineId);
    if (machine) {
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

  async createRemoteLogin(
    accountId: string,
    machineId: string,
    profileId: string,
    loginUrl: string,
    mobile = false,
    viewport: { width: number; height: number } | null = null,
  ): Promise<{ session: CloudSession; token: string }> {
    await this.ensureAllowance(accountId);
    let machine = await this.requireMachine(accountId, machineId);
    if (machine.state === "running" || machine.state === "waking") {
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
      // An interactive machine is already running a browser profile. To honor
      // a newly selected profile, stop it and start a fresh interactive run
      // with the requested profile.
      if (machine.lastWakeAtMs > 0 && machine.lastWakeAtMs < this.now()) {
        await this.recordUsageInterval(
          accountId,
          machine.machineId,
          `interactive:${machine.machineId}:${machine.lastWakeAtMs}`,
          machine.lastWakeAtMs,
          this.now(),
          "interactive",
        );
      }
      if (machine.provider !== "byo") {
        try {
          await this.provider.stopMachine(machine);
        } catch {
          // A failed stop still gets replaced by the new wake below.
        }
      }
      await this.updateMachine(machine, {
        state: "stopped",
        lastSleepAtMs: this.now(),
      });
      machine = { ...machine, state: "stopped" };
    }
    const now = this.now();
    const token = randomToken();
    const session: CloudSession = {
      sessionId: newId("csn"),
      accountId,
      machineId,
      tokenHash: await hashToken(token),
      purpose: "remote_login",
      state: "pending",
      expiresAtMs: now + CLOUD_REMOTE_LOGIN_TTL_MS,
      createdAtMs: now,
    };
    await this.store.saveSession(session);
    const extraEnv: Record<string, string> = {
      KERES_MODE: "interactive",
      KERES_PROFILE_ID: profileId,
      KERES_LOGIN_URL: loginUrl,
      ...(mobile ? { KERES_INTERACTIVE_MOBILE: "1" } : {}),
      ...(mobile && viewport
        ? {
            KERES_INTERACTIVE_SCREEN: `${viewport.width}x${viewport.height}`,
          }
        : {}),
    };
    const bundle = await this.store.latestBundle(accountId, machine.profileGroupId);
    if (bundle) {
      extraEnv.KERES_BUNDLE_DOWNLOAD_PATH = `/v1/cloud/profiles/${bundle.bundleId}/download`;
      if (bundle.keyEnvelope.mode === "escrow" && this.escrowKeyB64) {
        try {
          extraEnv.KERES_BUNDLE_KEY = await unwrapDataKey(this.escrowKeyB64, bundle.keyEnvelope);
        } catch {
          // Runner reports needs_unlock if the key cannot be unwrapped.
        }
      }
    }
    if (
      machine.state === "stopped" ||
      machine.state === "error" ||
      machine.state === "stopping" ||
      machine.state === "idle"
    ) {
      await this.wake(machine, now, extraEnv);
    }
    return { session, token };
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

  async closeRemoteLogin(accountId: string, sessionId: string): Promise<CloudSession> {
    const session = await this.store.getSession(sessionId);
    if (!session || session.accountId !== accountId) {
      throw new CloudError("CLOUD_SESSION_EXPIRED", "Session not found.", 404);
    }
    const closed = { ...session, state: "closed" as const };
    await this.store.updateSession(closed);
    const machine = await this.store.getMachine(accountId, session.machineId);
    if (machine) {
      const now = this.now();
      const startedAt = machine.lastWakeAtMs > 0 ? machine.lastWakeAtMs : session.createdAtMs;
      await this.store.recordUsage({
        id: `cu_interactive_${session.sessionId}`,
        accountId,
        machineId: machine.machineId,
        jobId: session.sessionId,
        startedAtMs: startedAt,
        endedAtMs: now,
        seconds: Math.max(0, Math.floor((now - startedAt) / 1000)),
        kind: "interactive",
      });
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

  async runnerReady(machine: CloudMachine): Promise<CloudMachine> {
    const now = this.now();
    if (machine.provider === "byo" || machine.state === "waking") {
      return this.updateMachine(machine, { state: "running", lastWakeAtMs: now });
    }
    return machine;
  }

  async claimJob(
    machine: CloudMachine,
  ): Promise<{ job: CloudJob; jobToken: string; bundleKey: string | null } | null> {
    if (machine.provider === "byo" && machine.state === "stopped") return null;
    if (machine.state === "waking") {
      await this.updateMachine(machine, { state: "running", lastWakeAtMs: this.now() });
    }
    const job = await this.store.claimNextJob(machine.machineId, this.now(), CLOUD_LEASE_MS);
    if (!job) return null;
    const jobToken = randomToken();
    const claimed: CloudJob = {
      ...job,
      state: "claimed",
      jobTokenHash: await hashToken(jobToken),
    };
    await this.store.updateJob(claimed);
    let bundleKey: string | null = null;
    if (job.bundleId) {
      const bundle = await this.store.getBundle(job.accountId, job.bundleId);
      if (bundle?.keyEnvelope.mode === "escrow" && this.escrowKeyB64) {
        try {
          bundleKey = await unwrapDataKey(this.escrowKeyB64, bundle.keyEnvelope);
        } catch {
          bundleKey = null;
        }
      }
    }
    return { job: claimed, jobToken, bundleKey };
  }

  async heartbeat(machine: CloudMachine, jobId: string, _progress: RunnerProgress): Promise<void> {
    const job = await this.store.getJob(jobId);
    if (!job || job.machineId !== machine.machineId) {
      throw new CloudError("CLOUD_JOB_NOT_FOUND", "Job not found.", 404);
    }
    const now = this.now();
    await this.store.updateJob({
      ...job,
      state: job.state === "claimed" ? "running" : job.state,
      leaseExpiresAtMs: now + CLOUD_LEASE_MS,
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
    };
    await this.store.updateJob(updated);
    if (this.alertHooks) {
      try {
        const schedule = (await this.store.listSchedules(job.accountId)).find(
          (candidate) => candidate.taskId === job.taskId && candidate.machineId === job.machineId,
        );
        await this.alertHooks.onRunTerminal({
          accountId: job.accountId,
          scheduleId: schedule?.scheduleId ?? "",
          taskId: job.taskId,
          taskName: job.taskName,
          runId: job.jobId,
          runNumber: 0,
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
    try {
      await this.store.recordUsage({
        id: `cu_${job.jobId}`,
        accountId: job.accountId,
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
    // The runner normally exits after reporting sleep. Also issue the
    // provider stop so a runner that lingers (or a failed exit) cannot leave
    // the machine billing in "running" after the job is finished.
    if (machine.provider !== "byo") {
      try {
        await this.provider.stopMachine(machine);
      } catch {
        // The watchdog/status reconciliation will retry observation.
      }
    }
    await this.updateMachine(machine, { state: "stopped", lastSleepAtMs: this.now() });
  }

  async usage(accountId: string): Promise<{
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
    const entries = await this.store.usageSince(accountId, limits.periodStartMs);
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
  ): Promise<void> {
    const id = `cu_machine_${machineId}_${startedAtMs}`;
    await this.store.recordUsage({
      id,
      accountId,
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
  ): Promise<void> {
    if (endedAtMs <= startedAtMs) return;
    const id = kind === "job" ? `cu_${jobId}` : `cu_interactive_${jobId}`;
    await this.store.recordUsage({
      id,
      accountId,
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
    const due = await this.store.dueSchedules(now, 50);
    for (const schedule of due) {
      await this.fireSchedule(schedule, now);
    }
    await this.watchdog(now);
    await this.expireOverdueJobs(now);
    await this.expireStaleJobs(now);
    await this.expireInteractiveSessions(now);
  }

  private async fireSchedule(schedule: CloudSchedule, now: number): Promise<void> {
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
    const bundle = await this.store.latestBundle(schedule.accountId, schedule.profileGroupId);
    if (this.alertHooks) {
      try {
        await this.alertHooks.onRunStarted({
          accountId: schedule.accountId,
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

    machine = await this.ensureMachineReadyForJob(machine, now);

    await this.store.createJob(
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
    const limits = await this.accountLimits(machine.accountId);
    if (limits.volumeGb > volumeGb) {
      try {
        await this.provider.resizeVolume(machine, limits.volumeGb);
        volumeGb = limits.volumeGb;
      } catch {
        // Starting with the old volume is safer than refusing the run.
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
    await this.startMachineUsage(machine.accountId, machine.machineId, now);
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
      if (this.alertHooks) {
        try {
          const schedule = (await this.store.listSchedules(job.accountId)).find(
            (candidate) => candidate.taskId === job.taskId && candidate.machineId === job.machineId,
          );
          await this.alertHooks.onRunTerminal({
            accountId: job.accountId,
            scheduleId: schedule?.scheduleId ?? "",
            taskId: job.taskId,
            taskName: job.taskName,
            runId: job.jobId,
            runNumber: 0,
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
   * closes the modal, the machine must still be stopped and its time billed.
   */
  private async expireInteractiveSessions(now: number): Promise<void> {
    const sessions = await this.store.expiredSessions(now);
    for (const session of sessions) {
      await this.store.updateSession({ ...session, state: "expired" });
      const machine = await this.store.getMachine(session.accountId, session.machineId);
      if (!machine) continue;
      const startedAt = machine.lastWakeAtMs > 0 ? machine.lastWakeAtMs : session.createdAtMs;
      if (startedAt < now) {
        await this.recordUsageInterval(
          session.accountId,
          machine.machineId,
          session.sessionId,
          startedAt,
          now,
          "interactive",
        );
      }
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
  ): CloudJob {
    return {
      jobId: `cj_${taskId}_${now}`.slice(0, 128),
      accountId,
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
        now + (machine.provider === "byo" ? CLOUD_BYO_JOB_DEADLINE_MS : CLOUD_JOB_DEADLINE_MS),
      notBeforeMs,
      leaseExpiresAtMs: 0,
      createdAtMs: now,
      startedAtMs: null,
      finishedAtMs: null,
      errorCode: null,
      summary: "",
    };
  }

  private async requireMachine(accountId: string, machineId: string): Promise<CloudMachine> {
    const machine = await this.store.getMachine(accountId, machineId);
    if (!machine) throw new CloudError("CLOUD_MACHINE_NOT_FOUND", "Machine not found.", 404);
    return machine;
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
