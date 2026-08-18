import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import { auditEnvironment, getEnvironment, regenerateEnvironment } from "../services/environment";
import type { EnvironmentAudit, EnvironmentDescriptor } from "../types";

interface EnvironmentStore {
  environments: Record<string, EnvironmentDescriptor>;
  audits: Record<string, EnvironmentAudit>;
  loading: boolean;
  busyProfileId: string | null;
  error: string | null;
  loadForProfile: (profileId: string) => Promise<void>;
  auditForProfile: (profileId: string) => Promise<void>;
  regenerate: (profileId: string) => Promise<boolean>;
  clear: (profileId: string) => void;
  clearError: () => void;
}

export const useEnvironmentStore = create<EnvironmentStore>((set) => ({
  environments: {},
  audits: {},
  loading: false,
  busyProfileId: null,
  error: null,

  loadForProfile: async (profileId) => {
    set((state) => ({ loading: state.environments[profileId] === undefined, error: null }));
    try {
      const environment = await getEnvironment(profileId);
      set((state) => ({
        environments: { ...state.environments, [profileId]: environment },
        loading: false,
      }));
    } catch (cause) {
      // ENVIRONMENT_NOT_FOUND is expected for profiles created before Stage 7;
      // the card renders a muted note instead of an error banner.
      if (toKeresError(cause).code !== "ENVIRONMENT_NOT_FOUND") {
        set({ error: toKeresError(cause).message, loading: false });
      } else {
        set({ loading: false });
      }
    }
  },

  auditForProfile: async (profileId) => {
    try {
      const audit = await auditEnvironment(profileId);
      set((state) => ({ audits: { ...state.audits, [profileId]: audit } }));
    } catch {
      // Auditing is best-effort; the card degrades to the descriptor alone.
    }
  },

  regenerate: async (profileId) => {
    set({ error: null, busyProfileId: profileId });
    try {
      const environment = await regenerateEnvironment(profileId);
      const audit = await auditEnvironment(profileId).catch(() => null);
      set((state) => ({
        environments: { ...state.environments, [profileId]: environment },
        audits: audit ? { ...state.audits, [profileId]: audit } : state.audits,
        busyProfileId: null,
      }));
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyProfileId: null });
      return false;
    }
  },

  clear: (profileId) =>
    set((state) => {
      const environments = { ...state.environments };
      const audits = { ...state.audits };
      delete environments[profileId];
      delete audits[profileId];
      return { environments, audits };
    }),

  clearError: () => set({ error: null }),
}));
