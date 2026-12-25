import { invoke } from "@tauri-apps/api/core";

import { useWorkspaceStore } from "../stores/workspaceStore";
import type {
  TaskTrigger,
  TriggerCatalogEvent,
  TriggerEventRecord,
  TriggerSampleField,
} from "../types";

export function listTriggerCatalog(options: { toolkit?: string; query?: string } = {}) {
  return invoke<{ triggers: TriggerCatalogEvent[] }>("trigger_catalog", {
    toolkit: options.toolkit ?? null,
    query: options.query ?? null,
  }).then((result) => result.triggers ?? []);
}

export interface TriggerStatus {
  webhookReceiverConfigured: boolean;
  appEventsConfigured: boolean;
  activeTriggers: number;
  customWebhooks: number;
  totalTriggers: number;
  lastEventAtMs: number;
  lastError: string;
}

export function getTriggerStatus(workspaceId?: string) {
  return invoke<TriggerStatus>("trigger_status", {
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  });
}

export function listTaskTriggers(taskId?: string, workspaceId?: string) {
  return invoke<{ triggers: TaskTrigger[] }>("trigger_list", {
    taskId: taskId ?? null,
    workspaceId: workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
  }).then((result) => result.triggers ?? []);
}

export function createTaskTrigger(input: {
  taskId: string;
  taskName: string;
  profileGroupId?: string;
  workspaceId?: string;
  name?: string;
  kind: "app_event" | "webhook";
  providerSlug?: string;
  providerEventName?: string;
  connectedAccountId?: string;
  config?: Record<string, unknown>;
  overlapPolicy?: "queue" | "skip";
  cooldownSeconds?: number;
  maxPending?: number;
  signing?: boolean;
}) {
  return invoke<TaskTrigger>("trigger_create", {
    input: {
      ...input,
      workspaceId: input.workspaceId ?? useWorkspaceStore.getState().selectedWorkspaceId ?? null,
    },
  });
}

export function updateTaskTrigger(
  triggerId: string,
  patch: {
    name?: string;
    enabled?: boolean;
    config?: Record<string, unknown>;
    overlapPolicy?: "queue" | "skip";
    cooldownSeconds?: number;
    maxPending?: number;
  },
) {
  return invoke<TaskTrigger>("trigger_update", { triggerId, input: patch });
}

export function deleteTaskTrigger(triggerId: string) {
  return invoke<void>("trigger_delete", { triggerId });
}

export function sampleTaskTrigger(triggerId: string) {
  return invoke<{ state: "ready" | "waiting"; fields: TriggerSampleField[]; sampleAtMs: number }>(
    "trigger_sample",
    { triggerId },
  );
}

export function listTriggerEvents(triggerId: string, limit = 30) {
  return invoke<{ events: TriggerEventRecord[] }>("trigger_events", { triggerId, limit }).then(
    (result) => result.events ?? [],
  );
}
