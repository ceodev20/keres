import { create } from "zustand";

import { openUpgradeForEntitlement } from "../lib/entitlement";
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
  /** Force a fresh discovery (used after install/rollback). */
  loadAll: (force?: boolean) => Promise<void>;
  install: (engine: Engine) => Promise<EngineInstallResult | null>;
  checkUpdate: (engine: Engine) => Promise<boolean>;
  rollback: (engine: Engine) => Promise<boolean>;
  clearError: () => void;
  clearUpdate: (engine: Engine) => void;
}

let discoveredOnce = false;

export const useEngineStore = create<EngineStore>((set, get) => ({
  descriptors: {},
  loading: false,
  installing: null,
  error: null,
  updates: {},
  checking: {},
  rollingBack: {},

  loadAll: async (force = false) => {
    // Discovery probes browser binaries and is comparatively expensive; the
    // results change only through install/rollback, so after the first
    // successful discovery every page mount reuses the store instead of
    // re-probing. This is what keeps the Diagnostics/Settings nav instant.
    if (discoveredOnce && !force) return;
    set({ loading: true, error: null });
    try {
      const descriptors = await discoverEngines();
      const byEngine = Object.fromEntries(
        descriptors.map((descriptor) => [descriptor.engine, descriptor]),
      ) as Partial<Record<Engine, EngineDescriptor>>;
      discoveredOnce = true;
      set({ descriptors: byEngine, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  install: async (engine) => {
    set({ error: null, installing: engine });
    try {
      const result = await installEngine(engine);
      await get().loadAll(true);
      // A successful install lands on the latest version, so any previous
      // update-check result for this engine is stale.
      const updates = { ...get().updates };
      delete updates[engine];
      set({ updates });
      return result;
    } catch (cause) {
      // Only the Camoufox install is plan-gated, so a plan refusal here can
      // only mean that — the upgrade moment beats an error line.
      if (!openUpgradeForEntitlement(cause, "Camoufox hardened browser")) {
        set({ error: toKeresError(cause).message });
      }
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
      await get().loadAll(true);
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
