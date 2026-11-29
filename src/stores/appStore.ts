import { create } from "zustand";

import { getAppHealth, getAppInfo, getConfig, listPaths } from "../services/ipc";
import { configureDevAccess } from "../services/gateway";
import { toKeresError } from "../lib/errors";
import type { AppConfig, AppInfo, HealthStatus, PathInfo } from "../types";

interface AppStore {
  appInfo: AppInfo | null;
  health: HealthStatus | null;
  paths: PathInfo[];
  config: AppConfig | null;
  loading: boolean;
  error: string | null;
  load: () => Promise<void>;
  /** Persists Developer Mode (ADR-070) and reflects it immediately. */
  setDeveloperMode: (enabled: boolean) => Promise<boolean>;
}

export const useAppStore = create<AppStore>((set, get) => ({
  appInfo: null,
  health: null,
  paths: [],
  config: null,
  loading: false,
  error: null,
  load: async () => {
    set({ loading: true, error: null });
    try {
      const [appInfo, health, paths, config] = await Promise.all([
        getAppInfo(),
        getAppHealth(),
        listPaths(),
        getConfig(),
      ]);
      set({ appInfo, health, paths, config, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },
  setDeveloperMode: async (enabled) => {
    try {
      await configureDevAccess({ developerMode: enabled });
      const config = get().config;
      if (config) {
        set({
          config: {
            ...config,
            developerAccess: { ...config.developerAccess, developerMode: enabled },
          },
        });
      } else {
        // Toggled before the first config load settled: read the saved value
        // so the UI reflects what the backend actually persisted.
        const fresh = await getConfig();
        set({ config: fresh });
      }
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },
}));
