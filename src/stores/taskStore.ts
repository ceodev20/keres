import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import * as api from "../services/task";
import { useNotificationStore } from "./notificationStore";
import type {
  AttemptRecord,
  DeliveryRecord,
  ScheduleRequest,
  TaskCreateRequest,
  TaskDefinition,
  TaskDelivery,
  TaskEventPayload,
  TaskAttemptTraceEvent,
  WatchTrigger,
} from "../types";

interface TaskStore {
  tasks: TaskDefinition[];
  loading: boolean;
  /** True after the first list fetch settles (even empty/error): tabs show
   * their empty state instead of a perpetual "Loading..." when empty. */
  loaded: boolean;
  busyId: string | null;
  error: string | null;

  /** Attempt history per task, loaded on demand (newest first). */
  attemptsByTask: Record<string, AttemptRecord[]>;
  attemptsLoadingId: string | null;

  /** Delivery history per task (decoupled from task status). */
  deliveriesByTask: Record<string, DeliveryRecord[]>;
  /** Live/backfilled replay progress keyed by agent execution id. */
  progressByExecution: Record<string, TaskAttemptTraceEvent[]>;

  load: () => Promise<void>;
  create: (request: TaskCreateRequest) => Promise<TaskDefinition | null>;
  remove: (taskId: string) => Promise<boolean>;
  run: (taskId: string) => Promise<boolean>;
  rearm: (taskId: string) => Promise<boolean>;
  cancel: (taskId: string) => Promise<boolean>;
  pause: (taskId: string) => Promise<boolean>;
  resume: (taskId: string) => Promise<boolean>;
  duplicate: (taskId: string) => Promise<boolean>;
  setSchedule: (taskId: string, schedule: ScheduleRequest) => Promise<boolean>;
  clearSchedule: (taskId: string) => Promise<boolean>;
  pauseSchedule: (taskId: string) => Promise<boolean>;
  resumeSchedule: (taskId: string) => Promise<boolean>;
  disableSchedule: (taskId: string) => Promise<boolean>;
  enableSchedule: (taskId: string) => Promise<boolean>;
  previewSchedule: (schedule: ScheduleRequest, count?: number) => Promise<number[] | null>;
  /**
   * Creates an LLM-free replay task for a human recording and arms it on a
   * schedule: create → activate → schedule. Returns the task, or null with
   * `error` set when any step fails.
   */
  scheduleRecordingReplay: (request: {
    name: string;
    agentId: string;
    recordingId: string;
    schedule: ScheduleRequest;
    delivery?: TaskDelivery | null;
    watches?: WatchTrigger[];
  }) => Promise<TaskDefinition | null>;
  /**
   * Creates an LLM-free replay task for a human recording without a schedule:
   * create → activate, ready for manual runs. Returns the task, or null with
   * `error` set when any step fails.
   */
  createRecordingReplay: (request: {
    name: string;
    agentId: string;
    recordingId: string;
    watches?: WatchTrigger[];
  }) => Promise<TaskDefinition | null>;
  /**
   * Creates a canonical workflow task (ADR-074) and arms it for manual runs.
   * No AI agent is required; the reserved `local` owner replays the verified
   * workflow deterministically.
   */
  createWorkflowTask: (request: {
    name: string;
    workflowId: string;
    workflowRevision?: number | null;
    goal?: string;
    watches?: WatchTrigger[];
  }) => Promise<TaskDefinition | null>;
  loadAttempts: (taskId: string, force?: boolean) => Promise<void>;
  loadDeliveries: (taskId: string, force?: boolean) => Promise<void>;
  loadAttemptTrace: (taskId: string, attemptId: string) => Promise<void>;
  /**
   * Replaces a task's external delivery destinations (Stage 25). Rebuilds
   * the full update request from the stored definition so unrelated fields
   * survive; recording-replay tasks are refused (their update shape cannot
   * round-trip through the generic request).
   */
  updateDelivery: (taskId: string, delivery: TaskDelivery | null) => Promise<boolean>;
  /** Move a task between desktop and cloud execution. */
  updateExecutionTarget: (taskId: string, target: "desktop" | "cloud") => Promise<boolean>;
  clearError: () => void;

  initTaskEvents: () => Promise<void>;
}

let taskEventsInitialized = false;

export const useTaskStore = create<TaskStore>((set, get) => ({
  tasks: [],
  loading: false,
  loaded: false,
  busyId: null,
  error: null,

  attemptsByTask: {},
  progressByExecution: {},
  attemptsLoadingId: null,

  deliveriesByTask: {},

  load: async () => {
    // Only show the "loading" state on the very first fetch (no data yet).
    // Refresh cycles after data exists run silently so re-navigating to the
    // Automations page never shows a stuck "Loading history..." spinner.
    const hasData = get().tasks.length > 0;
    set({ loading: !hasData, error: null });
    try {
      const tasks = await api.listTasks();
      set({ tasks, loading: false, loaded: true });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false, loaded: true });
    }
  },

  create: async (request) => {
    set({ busyId: "new", error: null });
    try {
      const task = await api.createTask(request);
      await get().load();
      set({ busyId: null });
      return task;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  remove: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.deleteTask(taskId);
      set((state) => ({
        tasks: state.tasks.filter((task) => task.id !== taskId),
        busyId: null,
      }));
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  run: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.runTask(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  rearm: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.rearmTask(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  cancel: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.cancelTask(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  pause: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.pauseTask(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  resume: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.resumeTask(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  duplicate: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.duplicateTask(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  setSchedule: async (taskId, schedule) => {
    set({ busyId: taskId, error: null });
    try {
      await api.setSchedule(taskId, schedule);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  clearSchedule: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.clearSchedule(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  pauseSchedule: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.pauseSchedule(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  resumeSchedule: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.resumeSchedule(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  disableSchedule: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.disableSchedule(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  enableSchedule: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      await api.enableSchedule(taskId);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  previewSchedule: async (schedule, count = 5) => {
    try {
      return await api.previewSchedule(schedule, count);
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    }
  },

  scheduleRecordingReplay: async ({ name, agentId, recordingId, schedule, delivery, watches }) => {
    set({ busyId: "new", error: null });
    try {
      const task = await api.createTask({
        name,
        description: "",
        agentId,
        goal: `Replay "${name}"`,
        instructions: "",
        executionTarget: "recording",
        delivery: delivery ?? null,
        recordingId,
        ...(watches && watches.length ? { watches } : {}),
      });
      // Draft → Ready (arming), then attach the schedule. No run is queued.
      await api.activateTask(task.id);
      const armed = await api.setSchedule(task.id, schedule);
      await get().load();
      set({ busyId: null });
      return armed;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  createRecordingReplay: async ({ name, agentId, recordingId, watches }) => {
    set({ busyId: "new", error: null });
    try {
      const task = await api.createTask({
        name,
        description: "",
        agentId,
        goal: `Replay "${name}"`,
        instructions: "",
        executionTarget: "recording",
        recordingId,
        ...(watches && watches.length ? { watches } : {}),
      });
      // Draft or captured task, ready to arm. No schedule and no run queued.
      await api.activateTask(task.id);
      await get().load();
      set({ busyId: null });
      return task;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  createWorkflowTask: async ({ name, workflowId, workflowRevision, goal, watches }) => {
    set({ busyId: "new", error: null });
    try {
      const task = await api.createTask({
        name,
        description: "",
        agentId: "local",
        goal: goal?.trim() || `Run "${name}"`,
        instructions: "",
        executionTarget: "workflow",
        workflowId,
        workflowRevision: workflowRevision ?? 1,
        ...(watches && watches.length
          ? { watches, retry: { maxAttempts: 1, backoffMs: 5000 } }
          : {}),
      });
      await api.activateTask(task.id);
      await get().load();
      set({ busyId: null });
      return task;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  loadAttempts: async (taskId, force = false) => {
    if (!force && get().attemptsByTask[taskId]) return;
    set({ attemptsLoadingId: taskId });
    try {
      const attempts = await api.taskAttempts(taskId);
      set((state) => ({
        attemptsByTask: { ...state.attemptsByTask, [taskId]: attempts },
        attemptsLoadingId: null,
      }));
    } catch (cause) {
      set({ error: toKeresError(cause).message, attemptsLoadingId: null });
    }
  },

  loadAttemptTrace: async (taskId, attemptId) => {
    try {
      const trace = await api.getAttemptTrace(taskId, attemptId, 200, 0);
      set((state) => ({
        progressByExecution: {
          ...state.progressByExecution,
          [trace.executionId]: trace.events ?? [],
        },
      }));
    } catch {
      // Trace is optional (legacy attempts) ? never break the attempts view.
    }
  },
  loadDeliveries: async (taskId, force = false) => {
    if (!force && get().deliveriesByTask[taskId]) return;
    try {
      const deliveries = await api.taskDeliveries(taskId);
      set((state) => ({
        deliveriesByTask: { ...state.deliveriesByTask, [taskId]: deliveries },
      }));
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  updateDelivery: async (taskId, delivery) => {
    const task = get().tasks.find((item) => item.id === taskId);
    if (!task || task.executionTarget === "recording" || task.executionTarget === "workflow")
      return false;
    set({ busyId: taskId, error: null });
    try {
      await api.updateTask(taskId, {
        name: task.name,
        description: task.description,
        agentId: task.agentId,
        goal: task.goal,
        instructions: task.instructions,
        priority: task.priority,
        outputPolicy: task.outputPolicy,
        delivery: delivery && (delivery.channels.length > 0 || delivery.remote) ? delivery : null,
        executionTarget: task.executionTarget,
        constraints: task.constraints,
        retry: task.retry,
        dependsOn: task.dependsOn,
      });
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  updateExecutionTarget: async (taskId, target) => {
    const task = get().tasks.find((item) => item.id === taskId);
    if (!task) return false;
    set({ busyId: taskId, error: null });
    try {
      await api.updateTask(taskId, {
        name: task.name,
        description: task.description,
        agentId: task.agentId,
        goal: task.goal,
        instructions: task.instructions,
        priority: task.priority,
        outputPolicy: task.outputPolicy,
        delivery: task.delivery ?? null,
        executionTarget: target === "cloud" ? "cloud" : task.recordingId ? "recording" : "desktop",
        constraints: task.constraints,
        retry: task.retry,
        dependsOn: task.dependsOn,
        recordingId: task.recordingId ?? null,
      });
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  clearError: () => set({ error: null }),

  initTaskEvents: async () => {
    // ONE pump for the webview lifetime — the bus has no unsubscribe
    // (Stage 12 lesson; the Stage 22 double-feed bug came from exactly this).
    if (taskEventsInitialized) return;
    taskEventsInitialized = true;
    await api.subscribeTaskEvents((event: TaskEventPayload) => {
      switch (event.type) {
        case "CREATED":
        case "DELETED":
        case "REARMED":
          void get().load();
          break;
        case "QUEUED":
        case "STARTED":
        case "PAUSED":
        case "RESUMED":
        case "CANCELLING":
        case "CANCELLED":
          void get().load();
          break;
        case "COMPLETED":
          void api.reportRemoteAlert(event.taskId, "completed").catch(() => undefined);
          void get().load();
          break;
        case "FAILED":
          void api
            .reportRemoteAlert(event.taskId, "failed", event.errorCode ?? undefined)
            .catch(() => undefined);
          void get().load();
          break;
        case "RETRYING":
        case "SCHEDULE_SET":
        case "SCHEDULE_CLEARED":
        case "SCHEDULE_PAUSED":
        case "SCHEDULE_RESUMED":
        case "SCHEDULE_DISABLED":
        case "SCHEDULE_ENABLED":
          void get().load();
          break;
        case "SCHEDULE_TRIGGERED":
          void api.reportRemoteAlert(event.taskId, "started").catch(() => undefined);
          void get().load();
          break;
        case "SCHEDULE_MISSED":
          void api.reportRemoteAlert(event.taskId, "missed").catch(() => undefined);
          void get().load();
          break;
        case "SCHEDULE_SKIPPED":
        case "SCHEDULE_EXPIRED":
          // Status moved on the wire; refresh the authoritative list. Cheap:
          // one IPC round trip per transition, no polling.
          void get().load();
          break;
        case "UPDATED":
          void get().load();
          break;
        case "ATTEMPT_PROGRESS": {
          const item: TaskAttemptTraceEvent = {
            seq: event.seq,
            kind: event.kind,
            stepSeq: event.stepSeq ?? null,
            stepIndex: event.stepIndex ?? null,
            stepTotal: event.stepTotal ?? null,
            ok: event.ok ?? null,
            summary: event.summary,
          };
          set((state) => {
            const previous = state.progressByExecution[event.executionId] ?? [];
            const next = previous.some((p) => p.seq === item.seq)
              ? previous
              : [...previous, item].slice(-500);
            return {
              progressByExecution: {
                ...state.progressByExecution,
                [event.executionId]: next,
              },
            };
          });
          break;
        }
        case "ATTEMPT_FINISHED":
          // Refresh history for an expanded task view and pull the alert that
          // the replay just wrote to the server. Waiting for the ten-minute
          // poll made watch notifications feel missing.
          if (get().attemptsByTask[event.taskId]) {
            void get().loadAttempts(event.taskId, true);
          }
          void useNotificationStore.getState().refresh();
          break;
        case "DELIVERY_FINISHED":
          // Delivery never moves task status; refresh delivery history only.
          if (get().deliveriesByTask[event.taskId]) {
            void get().loadDeliveries(event.taskId, true);
          }
          break;
      }
    });
  },
}));

/** Test seam: reset transient state between suites. */
export function resetTaskStore(): void {
  taskEventsInitialized = false;
  useTaskStore.setState({
    tasks: [],
    loading: false,
    loaded: false,
    busyId: null,
    error: null,
    attemptsByTask: {},
    attemptsLoadingId: null,
    deliveriesByTask: {},
  });
}
