import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import {
  configureDevAccess,
  configureGateway,
  getGatewayStatus,
  revealGatewayToken,
} from "../services/gateway";
import type { GatewayStatus, GatewayUpdates } from "../types";

interface GatewayStore {
  status: GatewayStatus | null;
  revealedToken: string | null;
  showEndpoints: boolean;
  loading: boolean;
  saving: boolean;
  error: string | null;
  load: () => Promise<void>;
  save: (updates: GatewayUpdates) => Promise<boolean>;
  reveal: () => Promise<boolean>;
  hideToken: () => void;
  setShowEndpoints: (show: boolean) => Promise<boolean>;
  clearError: () => void;
}

export const useGatewayStore = create<GatewayStore>((set) => ({
  status: null,
  revealedToken: null,
  showEndpoints: false,
  loading: false,
  saving: false,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const status = await getGatewayStatus();
      set({ status, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  save: async (updates) => {
    set({ saving: true, error: null });
    try {
      const status = await configureGateway(updates);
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
      const token = await revealGatewayToken();
      set({ revealedToken: token });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  hideToken: () => set({ revealedToken: null }),

  setShowEndpoints: async (show) => {
    set({ error: null });
    try {
      await configureDevAccess({ showEndpoints: show });
      set({ showEndpoints: show });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  clearError: () => set({ error: null }),
}));
