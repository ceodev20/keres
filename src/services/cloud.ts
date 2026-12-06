import { invoke } from "@tauri-apps/api/core";

import type {
  CloudConnectionMode,
  CloudFileEntry,
  CloudFilesList,
  CloudJob,
  CloudLocation,
  CloudMachine,
  CloudNetworkUsageSummary,
  CloudRemoteLogin,
  CloudRemotePasskey,
  CloudStatus,
  CloudSyncResult,
  CloudEnrollResult,
  CloudProfilePullResult,
  TaskDefinition,
} from "../types";
import { activateTask, deleteTask, duplicateTask, getTask, listTasks, pauseSchedule } from "./task";
import { getHumanRecording } from "./humanRecording";
import { useProfileStore } from "../stores/profileStore";
import { useWorkspaceStore } from "../stores/workspaceStore";


/** Resolve the local browser profile a cloud task must run with. */
export async function cloudProfileForTask(taskId: string): Promise<string> {
  try {
    const task = await getTask(taskId);
    if (task.recordingId) {
      const recording = await getHumanRecording(task.recordingId).catch(() => null);
      if (recording?.profileId) return recording.profileId;
    }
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

export function getCloudStatus(workspaceId?: string): Promise<CloudStatus> {
  return invoke("cloud_status", {
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

const REQUIRED_RUNNER_SCHEMA = 4;

/** Refuse to copy or queue work the deployed runner cannot deserialize. */
export function assertRunnerCompatible(machine: CloudMachine): void {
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

export function disableCloud(machineId: string): Promise<void> {
  return invoke("cloud_disable", { machineId });
}

export function removeCloud(machineId: string): Promise<void> {
  return invoke("cloud_remove", { machineId });
}

export function runTaskInCloud(taskId: string, profileGroupId: string): Promise<CloudJob> {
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
  assertRunnerCompatible(machine);
  const profileGroupId = await cloudProfileForTask(taskId);
  if (!profileGroupId) throw new Error("Choose a profile before running this task in Cloud.");
  if (!syncedForCloudRun.has(profileGroupId)) {
    await syncCloudProfile(profileGroupId, "escrow");
    syncedForCloudRun.add(profileGroupId);
  }
  return runTaskInCloud(taskId, profileGroupId);
}

export async function moveTaskToCloud(taskId: string, hasSchedule: boolean): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not enabled. Enable it from the Cloud page first.");
  }
  assertRunnerCompatible(machine);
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
  assertRunnerCompatible(machine);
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
  assertRunnerCompatible(machine);
  const profileGroupId = await cloudProfileForTask(taskId);
  if (!profileGroupId) throw new Error("Choose a profile before moving this schedule to Cloud.");
  if (!syncedForCloudRun.has(profileGroupId)) {
    await syncCloudProfile(profileGroupId, "escrow");
    syncedForCloudRun.add(profileGroupId);
  }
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
  assertRunnerCompatible(machine);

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
  assertRunnerCompatible(machine);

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
  assertRunnerCompatible(machine);
  await resumeCloudSchedule(scheduleId);
  const profileGroupId = await cloudProfileForTask(taskId);
  if (!profileGroupId) throw new Error("Choose a profile before running this schedule in Cloud.");
  await runTaskInCloud(taskId, profileGroupId);
}

/** Queue one manual run of a cloud task/schedule (PWA "Run now" parity). */
export async function runCloudTaskNow(taskId: string, profileGroupId?: string): Promise<void> {
  const status = await getCloudStatus();
  const machine = status.machines[0];
  if (!machine) {
    throw new Error("Cloud is not turned on. Open Cloud and turn it on first.");
  }
  assertRunnerCompatible(machine);
  const resolvedProfile = profileGroupId || (await cloudProfileForTask(taskId));
  if (!resolvedProfile) throw new Error("Choose a profile before running this task in Cloud.");
  await runTaskInCloud(taskId, resolvedProfile);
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
): Promise<CloudRemoteLogin> {
  return invoke("cloud_remote_login", { machineId, profileId, loginUrl });
}

export function closeCloudRemoteLogin(sessionId: string): Promise<void> {
  return invoke("cloud_close_remote_login", { sessionId });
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

export function enrollCloudServer(profileGroupId: string): Promise<CloudEnrollResult> {
  return invoke("cloud_enroll_server", { profileGroupId });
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
  productKey: "base" | "compute" | "storage" | "compute_once" | "storage_once",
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
