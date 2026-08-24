import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import { checkForUpdates, getUpdatesStatus, installUpdate } from "../services/updates";
import { updateConfig } from "../services/ipc";
import type { UpdateCheckOutcome, UpdatesStatus } from "../types";

interface UpdateStore {
  status: UpdatesStatus | null;
  loading: boolean;
  checking: boolean;
  installing: boolean;
  saving: boolean;
  error: string | null;
  lastCheck: UpdateCheckOutcome | null;
  load: () => Promise<void>;
  saveFeedUrl: (url: string) => Promise<boolean>;
  checkNow: () => Promise<boolean>;
  install: () => Promise<boolean>;
  clearError: () => void;
}

export const useUpdateStore = create<UpdateStore>((set, get) => ({
  status: null,
  loading: false,
  checking: false,
  installing: false,
  saving: false,
  error: null,
  lastCheck: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const status = await getUpdatesStatus();
      set({ status, lastCheck: status.lastCheck?.outcome ?? null, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  saveFeedUrl: async (url) => {
    set({ saving: true, error: null });
    try {
      const config = await updateConfig({ feedUrl: url });
      const feedUrl = config.update?.feedUrl ?? "";
      set({
        status: get().status
          ? { ...get().status!, feedUrlConfigured: feedUrl.trim().length > 0 }
          : null,
        saving: false,
      });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, saving: false });
      return false;
    }
  },

  checkNow: async () => {
    set({ checking: true, error: null });
    try {
      const outcome = await checkForUpdates();
      set({ lastCheck: outcome, checking: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, checking: false });
      return false;
    }
  },

  install: async () => {
    set({ installing: true, error: null });
    try {
      await installUpdate();
      // The app exits for installation; mark installing so the UI can show
      // "Installer launched" before the window closes.
      set({ installing: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, installing: false });
      return false;
    }
  },

  clearError: () => set({ error: null }),
}));
