import { create } from "zustand";

import { getAppHealth, getAppInfo, getConfig, listPaths } from "../services/ipc";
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
}

export const useAppStore = create<AppStore>((set) => ({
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
}));
