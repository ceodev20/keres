import { create } from "zustand";

import * as api from "../services/watch";
import { toKeresError } from "../lib/errors";
import type {
  PickedTarget,
  TaskDefinition,
  WatchEventPayload,
  WatchEventResult,
  WatchEventSummary,
  WatchPreview,
  WatchStatus,
  WatchTrigger,
} from "../types";

interface WatchStore {
  statuses: Record<string, WatchStatus>;
  history: Record<string, WatchEventSummary[]>;
  loading: boolean;
  loaded: boolean;
  busyId: string | null;
  error: string | null;

  loadAll: () => Promise<void>;
  load: (taskId: string) => Promise<WatchStatus | null>;
  loadHistory: (taskId: string, limit?: number) => Promise<void>;
  configure: (taskId: string, watches: WatchTrigger[]) => Promise<TaskDefinition | null>;
  arm: (taskId: string) => Promise<boolean>;
  disarm: (taskId: string) => Promise<boolean>;
  pause: (taskId: string) => Promise<boolean>;
  resume: (taskId: string) => Promise<boolean>;
  test: (taskId: string) => Promise<WatchEventResult | null>;
  checkNow: (taskId: string) => Promise<boolean>;
  pickArea: (profileId: string, pageUrl: string) => Promise<PickedTarget | null>;
  openPreview: (profileId: string, pageUrl: string) => Promise<WatchPreview | null>;
  releasePreview: (profileId: string, pageUrl: string) => Promise<void>;
  initEvents: () => Promise<void>;
  clearError: () => void;
}

let watchEventsInitialized = false;

function mergeStatus(
  current: Record<string, WatchStatus>,
  status: WatchStatus,
): Record<string, WatchStatus> {
  return { ...current, [status.taskId]: status };
}

export const useWatchStore = create<WatchStore>((set, get) => ({
  statuses: {},
  history: {},
  loading: false,
  loaded: false,
  busyId: null,
  error: null,

  loadAll: async () => {
    set({ loading: true, error: null });
    try {
      const list = await api.listWatches();
      const statuses: Record<string, WatchStatus> = {};
      for (const status of list) statuses[status.taskId] = status;
      set({ statuses, loading: false, loaded: true });
    } catch (cause) {
      set({ loading: false, loaded: true, error: toKeresError(cause).message });
    }
  },

  load: async (taskId) => {
    try {
      const status = await api.watchStatus(taskId);
      set((state) => ({ statuses: mergeStatus(state.statuses, status) }));
      return status;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    }
  },

  loadHistory: async (taskId, limit = 20) => {
    try {
      const items = await api.watchHistory(taskId, limit);
      set((state) => ({ history: { ...state.history, [taskId]: items } }));
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  configure: async (taskId, watches) => {
    set({ busyId: taskId, error: null });
    try {
      const task = await api.configureWatch(taskId, watches);
      set({ busyId: null });
      return task;
    } catch (cause) {
      set({ busyId: null, error: toKeresError(cause).message });
      return null;
    }
  },

  arm: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      const status = await api.armWatch(taskId);
      set((state) => ({
        busyId: null,
        statuses: mergeStatus(state.statuses, status),
      }));
      return true;
    } catch (cause) {
      set({ busyId: null, error: toKeresError(cause).message });
      return false;
    }
  },

  disarm: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      const status = await api.disarmWatch(taskId);
      set((state) => ({
        busyId: null,
        statuses: mergeStatus(state.statuses, status),
      }));
      return true;
    } catch (cause) {
      set({ busyId: null, error: toKeresError(cause).message });
      return false;
    }
  },

  pause: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      const status = await api.pauseWatch(taskId);
      set((state) => ({
        busyId: null,
        statuses: mergeStatus(state.statuses, status),
      }));
      return true;
    } catch (cause) {
      set({ busyId: null, error: toKeresError(cause).message });
      return false;
    }
  },

  resume: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      const status = await api.resumeWatch(taskId);
      set((state) => ({
        busyId: null,
        statuses: mergeStatus(state.statuses, status),
      }));
      return true;
    } catch (cause) {
      set({ busyId: null, error: toKeresError(cause).message });
      return false;
    }
  },

  test: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      const result = await api.testWatch(taskId);
      set({ busyId: null });
      return result;
    } catch (cause) {
      set({ busyId: null, error: toKeresError(cause).message });
      return null;
    }
  },

  checkNow: async (taskId) => {
    set({ busyId: taskId, error: null });
    try {
      const status = await api.checkWatchNow(taskId);
      set((state) => ({
        busyId: null,
        statuses: mergeStatus(state.statuses, status),
      }));
      void get().loadHistory(taskId);
      window.setTimeout(() => {
        void get().load(taskId);
        void get().loadHistory(taskId);
      }, 2200);
      return true;
    } catch (cause) {
      set({ busyId: null, error: toKeresError(cause).message });
      return false;
    }
  },

  pickArea: async (profileId, pageUrl) => {
    set({ error: null });
    try {
      return await api.pickWatchArea(profileId, pageUrl);
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    }
  },

  openPreview: async (profileId, pageUrl) => {
    set({ error: null });
    try {
      return await api.openWatchPreview(profileId, pageUrl);
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    }
  },

  releasePreview: async (profileId, pageUrl) => {
    try {
      await api.releaseWatchPreview(profileId, pageUrl);
    } catch {
      /* closing a preview is best effort */
    }
  },

  initEvents: async () => {
    if (watchEventsInitialized) return;
    watchEventsInitialized = true;
    try {
      await api.subscribeWatchEvents((event: WatchEventPayload) => {
        // Local watches send their own purposeful alert step. Do not create a
        // synthetic "started" notification here: the terminal event archived
        // it moments later, which made the bell badge flicker and left the
        // user with a phone popup that had no matching inbox row.
        if (event.type === "NEEDS_ATTENTION") {
          set({ error: event.message });
        }
        void get().load(event.taskId);
        if (event.type === "TRIGGERED" || event.type === "QUEUED") {
          void get().loadHistory(event.taskId);
        }
      });
    } catch {
      watchEventsInitialized = false;
    }
  },

  clearError: () => set({ error: null }),
}));

export function resetWatchStore(): void {
  watchEventsInitialized = false;
  useWatchStore.setState({
    statuses: {},
    history: {},
    loading: false,
    loaded: false,
    busyId: null,
    error: null,
  });
}
