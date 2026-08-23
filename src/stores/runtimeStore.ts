import { create } from "zustand";

import { createCoalesced } from "../lib/coalesce";
import { toKeresError } from "../lib/errors";
import {
  createRuntime as createRuntimeService,
  listRuntimes,
  recoverRuntime,
  restartRuntime,
  startRuntime,
  stopRuntime,
  subscribeRuntimeEvents,
} from "../services/runtime";
import type { CreateRuntimeRequest, RuntimeDescriptor } from "../types";

interface RuntimeStore {
  runtimes: RuntimeDescriptor[];
  loading: boolean;
  busyId: string | null;
  error: string | null;
  load: () => Promise<void>;
  create: (request: CreateRuntimeRequest) => Promise<RuntimeDescriptor | null>;
  start: (runtimeId: string) => Promise<void>;
  stop: (runtimeId: string) => Promise<void>;
  restart: (runtimeId: string) => Promise<void>;
  recover: (runtimeId: string) => Promise<void>;
  clearError: () => void;
}

let eventsAttached = false;

function attachEvents() {
  if (eventsAttached) return;
  eventsAttached = true;
  // Event bursts are coalesced (Stage 15): one launch emits several backend
  // events; the list is refetched once per trailing window instead of per event.
  const coalescedLoad = createCoalesced(() => {
    void useRuntimeStore.getState().load();
  });
  void subscribeRuntimeEvents(() => {
    coalescedLoad();
  });
}

export const useRuntimeStore = create<RuntimeStore>((set, get) => ({
  runtimes: [],
  loading: false,
  busyId: null,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const runtimes = await listRuntimes();
      set({ runtimes, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  create: async (request) => {
    set({ error: null, busyId: "new" });
    try {
      const runtime = await createRuntimeService(request);
      await get().load();
      return runtime;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    } finally {
      set({ busyId: null });
    }
  },

  start: async (runtimeId) => {
    set({ error: null, busyId: runtimeId });
    try {
      await startRuntime(runtimeId);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busyId: null });
    }
  },

  stop: async (runtimeId) => {
    set({ error: null, busyId: runtimeId });
    try {
      await stopRuntime(runtimeId);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busyId: null });
    }
  },

  restart: async (runtimeId) => {
    set({ error: null, busyId: runtimeId });
    try {
      await restartRuntime(runtimeId);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busyId: null });
    }
  },

  recover: async (runtimeId) => {
    set({ error: null, busyId: runtimeId });
    try {
      await recoverRuntime(runtimeId);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busyId: null });
    }
  },

  clearError: () => set({ error: null }),
}));

/** Attaches the runtime event listener exactly once. */
export function initRuntimeEvents() {
  attachEvents();
}
