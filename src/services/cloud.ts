import { invoke } from "@tauri-apps/api/core";

import type {
  CloudConnectionMode,
  CloudFileEntry,
  CloudFilesList,
  CloudJob,
  CloudLocation,
  CloudMachine,
  CloudNetworkRuns,
  CloudNetworkUsageSummary,
  CloudRemoteLogin,
  CloudRemoteLoginStatus,
  CloudRemotePasskey,
  CloudStatus,
  CloudSyncResult,
  CloudEnrollResult,
  CloudProfilePullResult,
  CloudWorkspaceSettings,
  TaskDefinition,
} from "../types";
import {
  activateTask,
  clearSchedule,
  deleteTask,
  duplicateTask,
  getTask,
  listTasks,
  pauseSchedule,
} from "./task";
import { getHumanRecording } from "./humanRecording";
import { getWorkflow } from "./workflow";
import { cloudUsesManagedChromium, profileBrowserLabel } from "../lib/engines";
import { useProfileStore } from "../stores/profileStore";
import { useWorkspaceStore } from "../stores/workspaceStore";

/** One-time confirmation when Cloud will substitute Keres Chromium for a
 * desktop-only browser choice such as Microsoft Edge. */
export function confirmCloudBrowserFallback(profileId: string): void {
  const profile = useProfileStore.getState().profiles.find((item) => item.id === profileId);
  if (!profile || !cloudUsesManagedChromium(profile)) return;
  const storageKey = `keres.cloud.managedChromium.${profileId}`;
  try {
    if (window.sessionStorage.getItem(storageKey) === "1") return;
  } catch {
    /* storage unavailable; ask every time */
  }
  const local = profileBrowserLabel(profile);
  const proceed =
    typeof window === "undefined" || typeof window.confirm !== "function"
      ? true
      : window.confirm(
          `${local} is desktop-only. Cloud will run this profile with Keres Chromium instead. Your local browser choice stays unchanged.\n\nContinue in Cloud?`,
        );
  if (!proceed) {
    throw new Error(
      `Cloud run cancelled. Switch this profile's browser to Keres Chromium to avoid this notice.`,
    );
  }
  try {
    window.sessionStorage.setItem(storageKey, "1");
  } catch {
    /* ignore */
  }
}

/** Resolve the local browser profile a cloud task must run with. */
export async function cloudProfileForTask(taskId: string): Promise<string> {
  try {
    const task = await getTask(taskId);
    if (task.workflowId) {
      const workflow = await getWorkflow(task.workflowId).catch(() => null);
      if (workflow?.defaultProfileId?.trim()) return workflow.defaultProfileId.trim();
    }
    if (task.recordingId) {
      const recording = await getHumanRecording(task.recordingId).catch(() => null);
      if (recording?.profileId?.trim()) return recording.profileId.trim();
    }
    if (task.watches?.[0]?.profileId?.trim()) return task.watches[0].profileId.trim();
  } catch {
    // Fall through to the local profile list for legacy tasks.
  }
  return useProfileStore.getState().profiles[0]?.id ?? "";
}

export function createRemotePasskey(label?: string): Promise<CloudRemotePasskey> {
  return invoke("cloud_create_remote_passkey", { label: label ?? "Keres Remote device" });
}

export function listRemotePasskeys(): Promise<CloudRemotePasskey[]> {
  return invoke("cloud_list_remote_passkeys");
}

export function revealRemotePasskey(id: string): Promise<CloudRemotePasskey> {
  return invoke("cloud_reveal_remote_passkey", { id });
}

export function revokeRemotePasskey(id: string): Promise<void> {
  return invoke("cloud_revoke_remote_passkey", { id });
}
export async function getCloudLocations(): Promise<CloudLocation[]> {
  const result = await invoke<{ locations: CloudLocation[] }>("cloud_locations");
  return result.locations ?? [];
}

export function getCloudNetworkUsage(workspaceId?: string): Promise<CloudNetworkUsageSummary> {
  return invoke("cloud_network_usage", {
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

export function getCloudNetworkRuns(workspaceId?: string): Promise<CloudNetworkRuns> {
  return invoke("cloud_network_runs", {
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

export function getCloudStatus(workspaceId?: string): Promise<CloudStatus> {
  return invoke("cloud_status", {
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

export function getCloudSettings(workspaceId?: string): Promise<CloudWorkspaceSettings> {
  return invoke("cloud_get_settings", {
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

export function updateCloudSettings(
  input: Partial<
    Pick<CloudWorkspaceSettings, "maxJobMinutes" | "browserSessionMinutes" | "defaultProfileId">
  >,
  workspaceId?: string,
): Promise<CloudWorkspaceSettings> {
  return invoke("cloud_update_settings", {
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
    input,
  });
}

const REQUIRED_RUNNER_SCHEMA = 5;

/** Refuse to copy or queue work the deployed runner cannot deserialize. */
export function assertRunnerCompatible(
  machine: CloudMachine,
  status?: Pick<CloudStatus, "runnerCompatible">,
): void {
  if (status?.runnerCompatible === false) {
    throw new Error(
      "Your Cloud runner needs an update before it can run this task. Update the app and runner, then try again.",
    );
  }
  const schema = machine.taskSchemaVersion ?? 0;
  const neverReported = (machine.readyAtMs ?? 0) > 0 && schema === 0;
  if (neverReported || (schema > 0 && schema < REQUIRED_RUNNER_SCHEMA)) {
    throw new Error(
      "Your Cloud runner needs an update before it can run this task. Update the runner from Cloud, then try again.",
    );
  }
}

export function enableCloud(
  profileGroupId: string,
  options?: {
    keyMode?: "device" | "escrow";
    connectionMode?: CloudConnectionMode;
    size?: "light" | "standard" | "heavy";
    pack?: "efficient" | "balanced" | "power";
    region?: string;
    execution?: "persistent" | "ephemeral" | "always_on";
  },
): Promise<CloudMachine> {
  return invoke("cloud_enable", {
    profileGroupId,
    keyMode: options?.keyMode ?? "device",
    connectionMode: options?.connectionMode ?? "automatic",
    size: options?.size ?? "standard",
    cloudPack: options?.pack ?? "balanced",
    region: options?.region ?? "fra",
    workspaceId: useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

export function disableCloud(machineId: string, workspaceId?: string): Promise<void> {
  return invoke("cloud_disable", {
    machineId,
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

export function removeCloud(machineId: string, workspaceId?: string): Promise<void> {
  return invoke("cloud_remove", {
    machineId,
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

export function runTaskInCloud(taskId: string, profileGroupId: string): Promise<CloudJob> {
  confirmCloudBrowserFallback(profileGroupId);
  return invoke("cloud_run_now", {
    taskId,
    profileGroupId,
    workspaceId: useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

const syncedForCloudRun = new Set<string>();

/** Runs a local task once on the account's cloud machine.
 * Resolves the machine's profile group (not the task's local profile) and
 * refreshes the encrypted bundle once per app session so the task exists. */
export async function runTaskInCloudNow(taskId: string): Promise<CloudJob> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not enabled. Enable it from the Cloud page first.");
  }
  assertRunnerCompatible(machine, status);
  const profileGroupId = await cloudProfileForTask(taskId);
  if (!profileGroupId) throw new Error("Choose a profile before running this task in Cloud.");
  await syncCloudProfile(profileGroupId, "escrow");
  syncedForCloudRun.add(profileGroupId);
  await syncCloudTaskCatalog(profileGroupId);
  return runTaskInCloud(taskId, profileGroupId);
}

/**
 * Atomic desktop "Run in Cloud": preflight, reuse/create the Cloud copy,
 * refresh the encrypted bundle and catalog, queue the run, and roll back a
 * copy created by this attempt if queueing never started a job.
 */
export async function runTaskOnceInCloud(task: TaskDefinition): Promise<CloudJob> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not turned on. Open Cloud and turn it on first.");
  }
  assertRunnerCompatible(machine, status);

  const existing = cloudCopyFor(await listTasks(), task.id, "task");
  const created = existing === undefined;
  let copy = existing;
  try {
    if (!copy) copy = await duplicateTask(task.id, "cloud", false);
    const profileGroupId = await cloudProfileForTask(task.id);
    if (!profileGroupId) throw new Error("Choose a profile before running this task in Cloud.");
    await syncCloudProfile(profileGroupId, "escrow");
    syncedForCloudRun.add(profileGroupId);
    await syncCloudTaskCatalog(profileGroupId);
    return await runTaskInCloud(copy.id, profileGroupId);
  } catch (cause) {
    if (created && copy) {
      await deleteCloudTask(copy.id).catch(() => undefined);
      await deleteTask(copy.id).catch(() => undefined);
    }
    throw cause;
  }
}

/** Remove only the server schedule; keep the Cloud task available for Run now/Schedule. */
export async function removeCloudSchedule(schedule: {
  scheduleId: string;
  taskId: string;
}): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not turned on. Nothing to change.");
  }
  await deleteCloudSchedule(schedule.scheduleId);
  const localTask = (await listTasks().catch(() => [])).find((task) => task.id === schedule.taskId);
  if (localTask?.schedule) {
    await clearSchedule(localTask.id).catch(() => undefined);
  }
  const profileGroupId =
    (await cloudProfileForTask(schedule.taskId).catch(() => "")) || machine.profileGroupId;
  if (profileGroupId) {
    await syncCloudTaskCatalog(profileGroupId).catch(() => 0);
  }
}

export async function moveTaskToCloud(taskId: string, hasSchedule: boolean): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not enabled. Enable it from the Cloud page first.");
  }
  assertRunnerCompatible(machine, status);
  // The task definition lives inside the encrypted bundle, so a target change
  // must always rebuild it even if this session synced an older bundle.
  const profileGroupId = await cloudProfileForTask(taskId);
  if (!profileGroupId) throw new Error("Choose a profile before moving this task to Cloud.");
  await syncCloudProfile(profileGroupId, "escrow");
  syncedForCloudRun.add(profileGroupId);
  await syncCloudTaskCatalog(profileGroupId);
  if (hasSchedule) await syncCloudSchedule(taskId);
}

/** Reliable cloud start: target must already be cloud, then refresh the
 * bundle/catalog so the runner sees that target, sync the schedule, and queue
 * the first run. */
export async function startCloudSchedule(taskId: string): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not enabled. Enable it from the Cloud page first.");
  }
  assertRunnerCompatible(machine, status);
  const profileGroupId = await cloudProfileForTask(taskId);
  if (!profileGroupId) throw new Error("Choose a profile before starting this schedule in Cloud.");
  await syncCloudProfile(profileGroupId, "escrow");
  syncedForCloudRun.add(profileGroupId);
  await syncCloudTaskCatalog(profileGroupId);
  await syncCloudSchedule(taskId);
  await runTaskInCloud(taskId, profileGroupId);
}

export async function pushScheduleToCloud(taskId: string): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not enabled. Enable it from the Cloud page first.");
  }
  assertRunnerCompatible(machine, status);
  const profileGroupId = await cloudProfileForTask(taskId);
  if (!profileGroupId) throw new Error("Choose a profile before moving this schedule to Cloud.");
  await syncCloudProfile(profileGroupId, "escrow");
  syncedForCloudRun.add(profileGroupId);
  await syncCloudTaskCatalog(profileGroupId);
  await syncCloudSchedule(taskId);
  const next = await getCloudStatus();
  const schedule = (next.schedules ?? []).find((item) => item.taskId === taskId);
  if (schedule && schedule.state === "queued") {
    await pauseCloudSchedule(schedule.scheduleId);
  }
}

/** The existing cloud copy of a desktop task, per surface (ADR-071). */
export function cloudCopyFor(
  tasks: TaskDefinition[],
  originalTaskId: string,
  kind: CloudCopyKind = "task",
): TaskDefinition | undefined {
  return tasks.find(
    (task) =>
      task.executionTarget === "cloud" &&
      task.cloudCopyOf === originalTaskId &&
      (kind === "schedule" ? Boolean(task.schedule) : !task.schedule),
  );
}

export type CloudCopyKind = "task" | "schedule";

/**
 * Copy a task to the cloud without touching the desktop task (ADR-071).
 *
 * - `task` copies drop the schedule and appear under Cloud tasks (available
 *   to the PWA for one-off runs and new schedules).
 * - `schedule` copies keep the schedule, appear under Cloud schedules only
 *   (paused/unstarted), and switch the local schedule off so work never runs
 *   twice.
 */
export async function copyTaskToCloud(
  task: TaskDefinition,
  kind: CloudCopyKind = "task",
): Promise<TaskDefinition> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not turned on. Open Cloud and turn it on first.");
  }
  assertRunnerCompatible(machine, status);

  const existing = cloudCopyFor(await listTasks(), task.id, kind);
  if (existing) return existing;

  const includeSchedule = kind === "schedule";
  const copy = await duplicateTask(task.id, "cloud", includeSchedule);
  const profileGroupId = await cloudProfileForTask(task.id);
  if (!profileGroupId) throw new Error("Choose a profile before copying this task to Cloud.");
  await syncCloudProfile(profileGroupId, "escrow");
  syncedForCloudRun.add(profileGroupId);
  await syncCloudTaskCatalog(profileGroupId);

  if (kind === "schedule" && copy.schedule) {
    await syncCloudSchedule(copy.id);
    const after = await getCloudStatus();
    const schedule = (after.schedules ?? []).find((item) => item.taskId === copy.id);
    if (schedule && schedule.state === "queued") {
      await pauseCloudSchedule(schedule.scheduleId);
    }
    // Hand the schedule over: the desktop copy stays, the local schedule goes
    // off so the same work is not performed twice.
    if (!task.schedule?.paused) {
      await pauseSchedule(task.id);
    }
  }
  return copy;
}

/**
 * Move a desktop schedule to Cloud and start it as one operation.
 *
 * The local schedule is only switched off after the cloud schedule exists,
 * is resumed, and the first run is queued. If any step fails, the newly
 * created cloud copy is removed so the user never ends up with two paused
 * halves and no active schedule.
 */
export async function moveScheduleToCloudAndStart(task: TaskDefinition): Promise<TaskDefinition> {
  if (!task.schedule) throw new Error("This task has no schedule to move.");
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not turned on. Open Cloud and turn it on first.");
  }
  assertRunnerCompatible(machine, status);

  const existing = cloudCopyFor(await listTasks(), task.id, "schedule");
  const created = existing === undefined;
  const copy = existing ?? (await duplicateTask(task.id, "cloud", true));
  try {
    const profileGroupId = await cloudProfileForTask(copy.id);
    if (!profileGroupId) throw new Error("Choose a profile before moving this schedule to Cloud.");
    await syncCloudProfile(profileGroupId, "escrow");
    syncedForCloudRun.add(profileGroupId);
    await syncCloudTaskCatalog(profileGroupId);
    await syncCloudSchedule(copy.id);

    const after = await getCloudStatus();
    const schedule = (after.schedules ?? []).find((item) => item.taskId === copy.id);
    if (!schedule) throw new Error("Cloud did not create the schedule. Nothing was moved.");
    await resumeCloudSchedule(schedule.scheduleId);
    await runTaskInCloud(copy.id, profileGroupId);

    if (!task.schedule.paused) await pauseSchedule(task.id);
    return copy;
  } catch (cause) {
    if (created) {
      await rollbackMovedSchedule(copy).catch(() => undefined);
    }
    throw cause;
  }
}

async function rollbackMovedSchedule(copy: TaskDefinition): Promise<void> {
  const status = await getCloudStatus().catch(() => null);
  const schedule = status?.schedules?.find((item) => item.taskId === copy.id);
  if (schedule) await pauseCloudSchedule(schedule.scheduleId).catch(() => undefined);
  await deleteCloudTask(copy.id).catch(() => undefined);
  await deleteTask(copy.id).catch(() => undefined);
}

/**
 * Start an unstarted cloud schedule exactly like the PWA: re-arm it on the
 * server, then queue one run immediately. Works from the server schedule id,
 * so it does not depend on the local copy still existing.
 */
export async function startCloudScheduleOnServer(
  scheduleId: string,
  taskId: string,
): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not turned on. Open Cloud and turn it on first.");
  }
  assertRunnerCompatible(machine, status);
  const profileGroupId = await cloudProfileForTask(taskId);
  if (!profileGroupId) throw new Error("Choose a profile before running this schedule in Cloud.");
  await syncCloudProfile(profileGroupId, "escrow");
  syncedForCloudRun.add(profileGroupId);
  await syncCloudTaskCatalog(profileGroupId);
  await resumeCloudSchedule(scheduleId);
  await runTaskInCloud(taskId, profileGroupId);
}

/** Queue one manual run of a cloud task/schedule (PWA "Run now" parity). */
export async function runCloudTaskNow(taskId: string, profileGroupId?: string): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not turned on. Open Cloud and turn it on first.");
  }
  assertRunnerCompatible(machine, status);
  const resolvedProfile =
    (await cloudProfileForTask(taskId).catch(() => "")) || profileGroupId || "";
  if (!resolvedProfile) throw new Error("Choose a profile before running this task in Cloud.");
  await syncCloudProfile(resolvedProfile, "escrow");
  syncedForCloudRun.add(resolvedProfile);
  await syncCloudTaskCatalog(resolvedProfile);
  const localTask = (await listTasks().catch(() => [])).find((task) => task.id === taskId);
  if (localTask?.schedule) {
    await syncCloudSchedule(taskId).catch(() => undefined);
  }
  await runTaskInCloud(taskId, resolvedProfile);
}

/** Best-effort bundle refresh after a workflow edit so PWA/cloud runs see it. */
export async function refreshCloudWorkspaceBundle(): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) return;
  const tasks = await listTasks().catch(() => []);
  const cloudTasks = tasks.filter((task) => task.executionTarget === "cloud");
  const resolved = await Promise.all(
    cloudTasks.map((task) => cloudProfileForTask(task.id).catch(() => "")),
  );
  const profileIds = [
    ...new Set(
      resolved
        .map((profileId) => profileId.trim())
        .filter(Boolean)
        .concat(
          cloudTasks.length === 0
            ? [machine.profileGroupId || useProfileStore.getState().profiles[0]?.id || ""]
            : [],
        ),
    ),
  ].filter(Boolean);
  if (profileIds.length === 0) return;
  for (const profileGroupId of profileIds) {
    await syncCloudProfile(profileGroupId, "escrow");
    syncedForCloudRun.add(profileGroupId);
  }
  await syncCloudTaskCatalog(profileIds[0] ?? machine.profileGroupId).catch(() => 0);
  for (const task of cloudTasks) {
    if (task.schedule) {
      await syncCloudSchedule(task.id).catch(() => undefined);
    }
  }
}

/**
 * Delete a cloud copy (and only the copy). Server schedules and jobs for that
 * task id are removed, the local copy is deleted, and the catalog is pruned so
 * the PWA stops offering it. The desktop original is never touched.
 *
 * Legacy cloud tasks (moved before ADR-071) have no `cloudCopyOf`; a desktop
 * copy is created first so deleting the cloud task never destroys work.
 */
export async function deleteCloudCopy(copy: TaskDefinition): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not turned on. Nothing to remove.");
  }

  if (!copy.cloudCopyOf) {
    const restored = await duplicateTask(copy.id, copy.recordingId ? "recording" : "desktop");
    if (restored.status === "draft") {
      // Best effort: a validated copy is immediately usable on this machine.
      await activateTask(restored.id).catch(() => undefined);
    }
  }

  await deleteCloudTask(copy.id);
  await deleteTask(copy.id);
}

export function openCloudRemoteLogin(
  machineId: string,
  profileId: string,
  loginUrl = "about:blank",
  viewport?: { width: number; height: number; dpr?: number },
): Promise<CloudRemoteLogin> {
  return invoke("cloud_remote_login", {
    machineId,
    profileId,
    loginUrl,
    viewportWidth: viewport?.width,
    viewportHeight: viewport?.height,
    viewportDpr: viewport?.dpr,
  });
}

export function getCloudRemoteLoginStatus(
  sessionId: string,
  token: string,
): Promise<CloudRemoteLoginStatus> {
  return invoke("cloud_remote_login_status", { sessionId, token });
}

export function closeCloudRemoteLogin(sessionId: string, skipSave = false): Promise<void> {
  return invoke("cloud_close_remote_login", { sessionId, skipSave });
}

export function retryCloudRemoteLogin(
  sessionId: string,
  token: string,
): Promise<CloudRemoteLoginStatus> {
  return invoke("cloud_retry_remote_login", { sessionId, token });
}

export function syncCloudProfile(
  profileGroupId: string,
  keyMode: "device" | "escrow" = "escrow",
): Promise<CloudSyncResult> {
  return invoke("cloud_sync_profile", { profileGroupId, keyMode });
}

/** Pull cloud browser state (cookies/logins) into the matching local profile. */
export function pullCloudProfile(
  profileId: string,
  force = false,
): Promise<CloudProfilePullResult> {
  return invoke("cloud_pull_profile", { profileId, force });
}

/** Upload every local profile needed by this workspace runner. */
export async function syncCloudProfiles(
  profileGroupIds: string[],
  keyMode: "device" | "escrow" = "escrow",
  onProgress?: (done: number, total: number, profileGroupId: string) => void,
): Promise<number> {
  const ids = [...new Set(profileGroupIds.filter(Boolean))];
  let synced = 0;
  for (const profileGroupId of ids) {
    onProgress?.(synced, ids.length, profileGroupId);
    await syncCloudProfile(profileGroupId, keyMode);
    syncedForCloudRun.add(profileGroupId);
    synced += 1;
    onProgress?.(synced, ids.length, profileGroupId);
  }
  return synced;
}

export function syncCloudProfileCatalog(): Promise<number> {
  return invoke("cloud_sync_profile_catalog");
}

export function syncCloudTaskCatalog(profileGroupId: string): Promise<number> {
  return invoke("cloud_sync_task_catalog", { profileGroupId });
}

export function syncCloudSchedule(taskId: string): Promise<void> {
  return invoke("cloud_sync_schedule", { taskId });
}

export function syncCloudWatch(taskId: string): Promise<TaskDefinition> {
  return invoke("cloud_sync_watch", { taskId });
}

export function enrollCloudServer(
  profileGroupId: string,
  alwaysOn = false,
): Promise<CloudEnrollResult> {
  return invoke("cloud_enroll_server", { profileGroupId, alwaysOn });
}

export function listCloudFiles(path = ""): Promise<CloudFilesList> {
  return invoke("cloud_files_list", { path });
}

export function uploadCloudFile(path: string, localPath: string): Promise<CloudFileEntry> {
  return invoke("cloud_files_upload", { path, localPath });
}

export function downloadCloudFile(path: string, destination: string): Promise<number> {
  return invoke("cloud_files_download", { path, destination });
}

export function deleteCloudFile(path: string): Promise<void> {
  return invoke("cloud_files_delete", { path });
}

export function createCloudFolder(path: string): Promise<CloudFileEntry> {
  return invoke("cloud_files_create_folder", { path });
}

export function moveCloudFile(fromPath: string, toPath: string): Promise<void> {
  return invoke("cloud_files_move", { fromPath, toPath });
}

export function copyCloudFile(fromPath: string, toPath: string): Promise<void> {
  return invoke("cloud_files_copy", { fromPath, toPath });
}

export interface CloudFilePreview {
  kind: "media" | "document" | "sheet" | "none";
  mime?: string;
  base64?: string;
  content?: string;
  pages?: number;
  columns: string[];
  rows: string[][];
  truncated: boolean;
}

export function previewCloudFile(path: string): Promise<CloudFilePreview> {
  return invoke("cloud_files_preview", { path });
}

export function cancelCloudJob(jobId: string): Promise<CloudJob> {
  return invoke("cloud_cancel_job", { jobId });
}

export function deleteCloudJob(jobId: string): Promise<void> {
  return invoke("cloud_delete_job", { jobId });
}

export function clearCloudJobs(): Promise<number> {
  return invoke("cloud_clear_jobs");
}
export function cloudCheckout(
  productKey: "base" | "compute" | "storage" | "compute_once" | "storage_once" | "always_on",
  quantity = 1,
): Promise<string> {
  return invoke("cloud_checkout", { productKey, quantity });
}
export function pauseCloudSchedule(scheduleId: string): Promise<void> {
  return invoke("cloud_schedule_action", { scheduleId, action: "pause" });
}

export function resumeCloudSchedule(scheduleId: string): Promise<void> {
  return invoke("cloud_schedule_action", { scheduleId, action: "resume" });
}

export function deleteCloudSchedule(scheduleId: string): Promise<void> {
  return invoke("cloud_schedule_delete", { scheduleId });
}

/** Remove a cloud task's schedules, jobs, and catalog entry server-side. */
export function deleteCloudTask(taskId: string): Promise<void> {
  return invoke("cloud_task_delete", { taskId });
}
