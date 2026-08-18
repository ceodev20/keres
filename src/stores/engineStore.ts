import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import { discoverEngines, installEngine } from "../services/engine";
import type { Engine, EngineDescriptor, EngineInstallResult } from "../types";

interface EngineStore {
  descriptors: Partial<Record<Engine, EngineDescriptor>>;
  loading: boolean;
  installing: Engine | null;
  error: string | null;
  loadAll: () => Promise<void>;
  install: (engine: Engine) => Promise<EngineInstallResult | null>;
  clearError: () => void;
}

export const useEngineStore = create<EngineStore>((set, get) => ({
  descriptors: {},
  loading: false,
  installing: null,
  error: null,

  loadAll: async () => {
    set({ loading: true, error: null });
    try {
      const descriptors = await discoverEngines();
      const byEngine = Object.fromEntries(
        descriptors.map((descriptor) => [descriptor.engine, descriptor]),
      ) as Partial<Record<Engine, EngineDescriptor>>;
      set({ descriptors: byEngine, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  install: async (engine) => {
    set({ error: null, installing: engine });
    try {
      const result = await installEngine(engine);
      await get().loadAll();
      return result;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    } finally {
      set({ installing: null });
    }
  },

  clearError: () => set({ error: null }),
}));
