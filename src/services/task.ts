import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  AttemptRecord,
  DeliveryRecord,
  ScheduleRequest,
  TaskCreateRequest,
  TaskDefinition,
  TaskEventPayload,
  TaskAttemptTrace,
} from "../types";

export const TASK_EVENT_CHANNEL = "task://event";

export function listTasks(): Promise<TaskDefinition[]> {
  return invoke("task_list");
}

export function getTask(taskId: string): Promise<TaskDefinition> {
  return invoke("task_get", { taskId });
}

export function createTask(request: TaskCreateRequest): Promise<TaskDefinition> {
  return invoke("task_create", { request });
}

export function updateTask(taskId: string, request: TaskCreateRequest): Promise<TaskDefinition> {
  return invoke("task_update", { taskId, request });
}

export function deleteTask(taskId: string): Promise<void> {
  return invoke("task_delete", { taskId });
}

/** Read-only validation report; an empty list means ready to run. */
export function validateTask(taskId: string): Promise<string[]> {
  return invoke("task_validate", { taskId });
}

/** Validate without queueing (DRAFT → READY): the arming step for tasks that gain their trigger later. */
export function activateTask(taskId: string): Promise<TaskDefinition> {
  return invoke("task_activate", { taskId });
}

/** Run now (Stage 23's only trigger until the Stage 24 scheduler). */
export function runTask(taskId: string): Promise<TaskDefinition> {
  return invoke("task_run", { taskId });
}

/** Terminal → READY, preserving history. */
export function rearmTask(taskId: string): Promise<TaskDefinition> {
  return invoke("task_rearm", { taskId });
}

export function cancelTask(taskId: string): Promise<TaskDefinition> {
  return invoke("task_cancel", { taskId });
}

export function pauseTask(taskId: string): Promise<TaskDefinition> {
  return invoke("task_pause", { taskId });
}

export function resumeTask(taskId: string): Promise<TaskDefinition> {
  return invoke("task_resume", { taskId });
}

export function duplicateTask(
  taskId: string,
  target?: "cloud" | "desktop" | "auto" | "recording",
  includeSchedule = true,
): Promise<TaskDefinition> {
  return invoke("task_duplicate", { taskId, target: target ?? null, includeSchedule });
}

export function taskAttempts(taskId: string): Promise<AttemptRecord[]> {
  return invoke("task_attempts", { taskId });
}

export function getAttempt(taskId: string, attemptId: string): Promise<AttemptRecord> {
  return invoke("task_attempt_get", { taskId, attemptId });
}

export interface AttemptFailureArtifact {
  executionId: string;
  profileId: string;
  failureUrl: string;
  startUrl: string;
  errorCode: string;
  summary: string;
  capturedAtMs: number;
  screenshotMime: string;
  screenshotBase64: string;
}

export function getAttemptFailureArtifact(
  taskId: string,
  attemptId: string,
): Promise<AttemptFailureArtifact> {
  return invoke("task_attempt_failure_artifact", { taskId, attemptId });
}

export function openAttemptFailurePage(taskId: string, attemptId: string): Promise<string> {
  return invoke("task_attempt_open_failure", { taskId, attemptId });
}

export function getAttemptTrace(
  taskId: string,
  attemptId: string,
  limit = 200,
  afterSeq = 0,
): Promise<TaskAttemptTrace> {
  return invoke("task_attempt_trace", { taskId, attemptId, limit, afterSeq });
}

/** Delivery history for one task (decoupled from task status). */
export function taskDeliveries(taskId: string): Promise<DeliveryRecord[]> {
  return invoke("task_deliveries", { taskId });
}

// --- Stage 24: schedules ----------------------------------------------------

/** Attach (or replace) a schedule and arm the task. */
export function setSchedule(taskId: string, schedule: ScheduleRequest): Promise<TaskDefinition> {
  return invoke("task_set_schedule", { taskId, schedule });
}

/** Remove the schedule; the task returns to READY with history kept. */
export function clearSchedule(taskId: string): Promise<TaskDefinition> {
  return invoke("task_clear_schedule", { taskId });
}

/** Freeze the schedule in place (kept, ignored by the scanner). */
export function pauseSchedule(taskId: string): Promise<TaskDefinition> {
  return invoke("task_pause_schedule", { taskId });
}

/** Unfreeze the schedule; the next run is recomputed from now. */
export function resumeSchedule(taskId: string): Promise<TaskDefinition> {
  return invoke("task_resume_schedule", { taskId });
}

/** Switch the schedule off while retaining it. */
export function disableSchedule(taskId: string): Promise<TaskDefinition> {
  return invoke("task_disable_schedule", { taskId });
}

/** Switch a retained schedule back on. */
export function enableSchedule(taskId: string): Promise<TaskDefinition> {
  return invoke("task_enable_schedule", { taskId });
}

/** Read-only preview of upcoming runs (UTC millis). */
export function previewSchedule(schedule: ScheduleRequest, count = 5): Promise<number[]> {
  return invoke("task_schedule_preview", { schedule, count });
}

/** Subscribes to `task://event`; returns an unsubscribe function. */
export function reportRemoteAlert(
  taskId: string,
  status: string,
  errorCode?: string,
  summary?: string,
): Promise<void> {
  return invoke("task_report_remote_alert", {
    taskId,
    status,
    errorCode: errorCode ?? null,
    summary: summary ?? null,
  });
}

export async function subscribeTaskEvents(
  handler: (event: TaskEventPayload) => void,
): Promise<() => void> {
  const unlisten = await listen<TaskEventPayload>(TASK_EVENT_CHANNEL, (event) => {
    handler(event.payload);
  });
  return unlisten;
}
