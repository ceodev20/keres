import { create } from "zustand";

import { openUpgradeForEntitlement } from "../lib/entitlement";
import { toKeresError } from "../lib/errors";
import {
  checkEngineUpdate,
  discoverChromiumCandidates,
  discoverEngines,
  installEngine,
  pauseEngineInstall,
  rollbackEngine,
  subscribeEngineInstallProgress,
} from "../services/engine";
import type {
  ChromiumCandidate,
  Engine,
  EngineDescriptor,
  EngineInstallProgress,
  EngineInstallResult,
  EngineUpdateInfo,
} from "../types";

interface EngineStore {
  descriptors: Partial<Record<Engine, EngineDescriptor>>;
  chromiumCandidates: ChromiumCandidate[];
  loading: boolean;
  installing: Engine | null;
  installProgress: Partial<Record<Engine, EngineInstallProgress>>;
  installErrors: Partial<Record<Engine, string>>;
  pausing: Partial<Record<Engine, boolean>>;
  error: string | null;
  /** Last update-check result per engine (Stage 17). */
  updates: Partial<Record<Engine, EngineUpdateInfo>>;
  checking: Partial<Record<Engine, boolean>>;
  updatesChecked: Partial<Record<Engine, boolean>>;
  rollingBack: Partial<Record<Engine, boolean>>;
  /** Force a fresh discovery (used after install/rollback). */
  loadAll: (force?: boolean) => Promise<void>;
  install: (engine: Engine) => Promise<EngineInstallResult | null>;
  pauseInstall: (engine: Engine) => Promise<boolean>;
  refreshUpdates: (force?: boolean) => Promise<void>;
  initEvents: () => Promise<void>;
  checkUpdate: (engine: Engine, quiet?: boolean) => Promise<boolean>;
  rollback: (engine: Engine) => Promise<boolean>;
  clearError: () => void;
  clearUpdate: (engine: Engine) => void;
}

let discoveredOnce = false;
let engineEventsInitialized = false;

export const useEngineStore = create<EngineStore>((set, get) => ({
  descriptors: {},
  chromiumCandidates: [],
  loading: false,
  installing: null,
  installProgress: {},
  installErrors: {},
  pausing: {},
  error: null,
  updates: {},
  checking: {},
  updatesChecked: {},
  rollingBack: {},

  loadAll: async (force = false) => {
    // Discovery probes browser binaries and is comparatively expensive; the
    // results change only through install/rollback, so after the first
    // successful discovery every page mount reuses the store instead of
    // re-probing. This is what keeps the Diagnostics/Settings nav instant.
    if (discoveredOnce && !force) return;
    set({ loading: true, error: null });
    try {
      const [descriptors, chromiumCandidates] = await Promise.all([
        discoverEngines(),
        discoverChromiumCandidates().catch(() => []),
      ]);
      const byEngine = Object.fromEntries(
        descriptors.map((descriptor) => [descriptor.engine, descriptor]),
      ) as Partial<Record<Engine, EngineDescriptor>>;
      discoveredOnce = true;
      set({ descriptors: byEngine, chromiumCandidates, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  install: async (engine) => {
    const descriptor = get().descriptors[engine];
    const partial = descriptor?.download;
    set({
      error: null,
      installing: engine,
      pausing: { ...get().pausing, [engine]: false },
      installErrors: { ...get().installErrors, [engine]: undefined },
      installProgress: {
        ...get().installProgress,
        [engine]: {
          engine,
          stage: "preparing",
          message: "Checking the latest version",
          version: partial?.version ?? null,
          downloadedBytes: partial?.downloadedBytes ?? 0,
          totalBytes: partial?.totalBytes ?? null,
          resumedFromBytes: partial?.downloadedBytes ?? 0,
        },
      },
    });
    try {
      const result = await installEngine(engine);
      await get().loadAll(true);
      const updates = { ...get().updates };
      updates[engine] = {
        engine,
        currentVersion: result.version,
        latestVersion: result.version,
        updateAvailable: false,
      };
      const installProgress = { ...get().installProgress };
      delete installProgress[engine];
      const installErrors = { ...get().installErrors };
      delete installErrors[engine];
      set({
        updates,
        updatesChecked: { ...get().updatesChecked, [engine]: true },
        installProgress,
        installErrors,
      });
      return result;
    } catch (cause) {
      const error = toKeresError(cause);
      if (error.code !== "ENGINE_INSTALL_PAUSED") {
        if (!openUpgradeForEntitlement(cause, "Camoufox hardened browser")) {
          set({
            installErrors: { ...get().installErrors, [engine]: error.message },
          });
        }
      }
      return null;
    } finally {
      set({
        installing: null,
        pausing: { ...get().pausing, [engine]: false },
      });
    }
  },

  pauseInstall: async (engine) => {
    set({ pausing: { ...get().pausing, [engine]: true } });
    try {
      const paused = await pauseEngineInstall(engine);
      if (!paused) {
        set({ pausing: { ...get().pausing, [engine]: false } });
      }
      return paused;
    } catch {
      set({ pausing: { ...get().pausing, [engine]: false } });
      return false;
    }
  },

  refreshUpdates: async (force = false) => {
    const engines = Object.values(get().descriptors)
      .filter((descriptor): descriptor is EngineDescriptor => Boolean(descriptor))
      .filter((descriptor) => descriptor.source === "managed")
      .map((descriptor) => descriptor.engine);
    await Promise.all(
      engines.map(async (engine) => {
        if (!force && get().updatesChecked[engine]) return;
        await get().checkUpdate(engine, true);
      }),
    );
  },

  initEvents: async () => {
    if (engineEventsInitialized) return;
    engineEventsInitialized = true;
    await subscribeEngineInstallProgress((progress) => {
      set({
        installProgress: { ...get().installProgress, [progress.engine]: progress },
      });
    });
  },

  checkUpdate: async (engine, quiet = false) => {
    set({
      checking: { ...get().checking, [engine]: true },
      ...(quiet ? {} : { error: null }),
    });
    try {
      const info = await checkEngineUpdate(engine);
      set({
        updates: { ...get().updates, [engine]: info },
        updatesChecked: { ...get().updatesChecked, [engine]: true },
        checking: { ...get().checking, [engine]: false },
      });
      return true;
    } catch (cause) {
      set({
        ...(quiet ? {} : { error: toKeresError(cause).message }),
        updatesChecked: { ...get().updatesChecked, [engine]: true },
        checking: { ...get().checking, [engine]: false },
      });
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
