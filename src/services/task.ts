import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type { AttemptRecord, TaskCreateRequest, TaskDefinition, TaskEventPayload } from "../types";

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

export function duplicateTask(taskId: string): Promise<TaskDefinition> {
  return invoke("task_duplicate", { taskId });
}

export function taskAttempts(taskId: string): Promise<AttemptRecord[]> {
  return invoke("task_attempts", { taskId });
}

export function getAttempt(taskId: string, attemptId: string): Promise<AttemptRecord> {
  return invoke("task_attempt_get", { taskId, attemptId });
}

/** Subscribes to `task://event`; returns an unsubscribe function. */
export async function subscribeTaskEvents(
  handler: (event: TaskEventPayload) => void,
): Promise<() => void> {
  const unlisten = await listen<TaskEventPayload>(TASK_EVENT_CHANNEL, (event) => {
    handler(event.payload);
  });
  return unlisten;
}
