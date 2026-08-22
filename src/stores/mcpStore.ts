import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import { configureMcp, getMcpStatus, revealMcpToken } from "../services/mcp";
import type { McpStatus, McpUpdates } from "../types";

interface McpStore {
  status: McpStatus | null;
  revealedToken: string | null;
  loading: boolean;
  saving: boolean;
  error: string | null;
  load: () => Promise<void>;
  save: (updates: McpUpdates) => Promise<boolean>;
  reveal: () => Promise<boolean>;
  hideToken: () => void;
  clearError: () => void;
}

export const useMcpStore = create<McpStore>((set) => ({
  status: null,
  revealedToken: null,
  loading: false,
  saving: false,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const status = await getMcpStatus();
      set({ status, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  save: async (updates) => {
    set({ saving: true, error: null });
    try {
      const status = await configureMcp(updates);
      set({ status, saving: false });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, saving: false });
      return false;
    }
  },

  reveal: async () => {
    set({ error: null });
    try {
      const token = await revealMcpToken();
      set({ revealedToken: token });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  hideToken: () => set({ revealedToken: null }),
  clearError: () => set({ error: null }),
}));
