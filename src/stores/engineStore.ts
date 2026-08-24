import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import {
  checkEngineUpdate,
  discoverEngines,
  installEngine,
  rollbackEngine,
} from "../services/engine";
import type { Engine, EngineDescriptor, EngineInstallResult, EngineUpdateInfo } from "../types";

interface EngineStore {
  descriptors: Partial<Record<Engine, EngineDescriptor>>;
  loading: boolean;
  installing: Engine | null;
  error: string | null;
  /** Last update-check result per engine (Stage 17). */
  updates: Partial<Record<Engine, EngineUpdateInfo>>;
  checking: Partial<Record<Engine, boolean>>;
  rollingBack: Partial<Record<Engine, boolean>>;
  loadAll: () => Promise<void>;
  install: (engine: Engine) => Promise<EngineInstallResult | null>;
  checkUpdate: (engine: Engine) => Promise<boolean>;
  rollback: (engine: Engine) => Promise<boolean>;
  clearError: () => void;
  clearUpdate: (engine: Engine) => void;
}

export const useEngineStore = create<EngineStore>((set, get) => ({
  descriptors: {},
  loading: false,
  installing: null,
  error: null,
  updates: {},
  checking: {},
  rollingBack: {},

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

  checkUpdate: async (engine) => {
    set({ checking: { ...get().checking, [engine]: true }, error: null });
    try {
      const info = await checkEngineUpdate(engine);
      set({
        updates: { ...get().updates, [engine]: info },
        checking: { ...get().checking, [engine]: false },
      });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, checking: { ...get().checking, [engine]: false } });
      return false;
    }
  },

  rollback: async (engine) => {
    set({ rollingBack: { ...get().rollingBack, [engine]: true }, error: null });
    try {
      await rollbackEngine(engine);
      await get().loadAll();
      // The active version changed; a previous check result is stale.
      const updates = { ...get().updates };
      delete updates[engine];
      set({ updates, rollingBack: { ...get().rollingBack, [engine]: false } });
      return true;
    } catch (cause) {
      set({
        error: toKeresError(cause).message,
        rollingBack: { ...get().rollingBack, [engine]: false },
      });
      return false;
    }
  },

  clearError: () => set({ error: null }),
  clearUpdate: (engine) => {
    const updates = { ...get().updates };
    delete updates[engine];
    set({ updates });
  },
}));
