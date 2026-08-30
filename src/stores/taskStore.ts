import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import * as api from "../services/task";
import type { AttemptRecord, TaskCreateRequest, TaskDefinition, TaskEventPayload } from "../types";

interface TaskStore {
  tasks: TaskDefinition[];
  loading: boolean;
  busyId: string | null;
  error: string | null;

  /** Attempt history per task, loaded on demand (newest first). */
  attemptsByTask: Record<string, AttemptRecord[]>;
  attemptsLoadingId: string | null;

  load: () => Promise<void>;
  create: (request: TaskCreateRequest) => Promise<TaskDefinition | null>;
  remove: (taskId: string) => Promise<boolean>;
  run: (taskId: string) => Promise<boolean>;
  rearm: (taskId: string) => Promise<boolean>;
  cancel: (taskId: string) => Promise<boolean>;
  pause: (taskId: string) => Promise<boolean>;
  resume: (taskId: string) => Promise<boolean>;
  duplicate: (taskId: string) => Promise<boolean>;
  loadAttempts: (taskId: string, force?: boolean) => Promise<void>;
  clearError: () => void;

  initTaskEvents: () => Promise<void>;
}

let taskEventsInitialized = false;

export const useTaskStore = create<TaskStore>((set, get) => ({
  tasks: [],
  loading: false,
  busyId: null,
  error: null,

  attemptsByTask: {},
  attemptsLoadingId: null,

  load: async () => {
    // Only show the "loading" state on the very first fetch (no data yet).
    // Refresh cycles after data exists run silently so re-navigating to the
    // Automations page never shows a stuck "Loading history..." spinner.
    const hasData = get().tasks.length > 0;
    set({ loading: !hasData, error: null });
    try {
      const tasks = await api.listTasks();
      set({ tasks, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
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
        case "COMPLETED":
        case "FAILED":
        case "RETRYING":
          // Status moved on the wire; refresh the authoritative list. Cheap:
          // one IPC round trip per transition, no polling.
          void get().load();
          break;
        case "UPDATED":
          void get().load();
          break;
        case "ATTEMPT_FINISHED":
          // Refresh history for an expanded task view.
          if (get().attemptsByTask[event.taskId]) {
            void get().loadAttempts(event.taskId, true);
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
    busyId: null,
    error: null,
    attemptsByTask: {},
    attemptsLoadingId: null,
  });
}
