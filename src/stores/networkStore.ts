import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import {
  clearCredentials,
  getNetworkStatus,
  setCredentials,
  subscribeNetworkEvents,
  testNetwork,
  validateNetwork,
} from "../services/network";
import { updateProfile } from "../services/profile";
import { useProfileStore } from "./profileStore";
import type {
  CredentialSetRequest,
  NetworkStatus,
  NetworkTestResult,
  ProfileNetwork,
} from "../types";

interface NetworkStore {
  statuses: Record<string, NetworkStatus>;
  lastTest: Record<string, NetworkTestResult>;
  loading: boolean;
  testingProfileId: string | null;
  savingCredentialsFor: string | null;
  savingConfigFor: string | null;
  error: string | null;
  loadForProfile: (profileId: string) => Promise<void>;
  test: (profileId: string) => Promise<void>;
  saveNetwork: (profileId: string, network: ProfileNetwork) => Promise<boolean>;
  saveCredentials: (profileId: string, request: CredentialSetRequest) => Promise<boolean>;
  removeCredentials: (profileId: string) => Promise<boolean>;
  clear: (profileId: string) => void;
  clearError: () => void;
}

let eventsAttached = false;

function attachEvents() {
  if (eventsAttached) return;
  eventsAttached = true;
  void subscribeNetworkEvents((payload) => {
    // Test-completed and state-changed events carry a fresh status; a light
    // reload keeps the store in sync with the authoritative Rust state.
    void useNetworkStore.getState().loadForProfile(payload.profileId);
  });
}

/** Attaches the network event subscription exactly once. */
export function initNetworkEvents() {
  attachEvents();
}

export const useNetworkStore = create<NetworkStore>((set) => ({
  statuses: {},
  lastTest: {},
  loading: false,
  testingProfileId: null,
  savingCredentialsFor: null,
  savingConfigFor: null,
  error: null,

  loadForProfile: async (profileId) => {
    set((state) => ({ loading: state.statuses[profileId] === undefined, error: null }));
    try {
      const status = await getNetworkStatus(profileId);
      set((state) => ({
        statuses: { ...state.statuses, [profileId]: status },
        loading: false,
      }));
    } catch {
      // A status read is best-effort; the card degrades gracefully.
      set({ loading: false });
    }
  },

  test: async (profileId) => {
    set({ error: null, testingProfileId: profileId });
    try {
      const result = await testNetwork(profileId);
      const status = await getNetworkStatus(profileId).catch(() => null);
      set((state) => ({
        lastTest: { ...state.lastTest, [profileId]: result },
        statuses: status ? { ...state.statuses, [profileId]: status } : state.statuses,
        testingProfileId: null,
      }));
    } catch (cause) {
      set({ error: toKeresError(cause).message, testingProfileId: null });
    }
  },

  saveNetwork: async (profileId, network) => {
    set({ error: null, savingConfigFor: profileId });
    try {
      await updateProfile(profileId, { network });
      await useProfileStore.getState().load();
      set({ savingConfigFor: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, savingConfigFor: null });
      return false;
    }
  },

  saveCredentials: async (profileId, request) => {
    set({ error: null, savingCredentialsFor: profileId });
    try {
      await setCredentials(profileId, request);
      // Re-validate through the authoritative path so launch-time errors
      // surface immediately instead of later.
      await validateNetwork(profileId).catch(() => null);
      await getNetworkStatus(profileId).catch(() => null);
      set({ savingCredentialsFor: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, savingCredentialsFor: null });
      return false;
    }
  },

  removeCredentials: async (profileId) => {
    set({ error: null, savingCredentialsFor: profileId });
    try {
      await clearCredentials(profileId);
      await getNetworkStatus(profileId).catch(() => null);
      set({ savingCredentialsFor: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, savingCredentialsFor: null });
      return false;
    }
  },

  clear: (profileId) =>
    set((state) => {
      const statuses = { ...state.statuses };
      const lastTest = { ...state.lastTest };
      delete statuses[profileId];
      delete lastTest[profileId];
      return { statuses, lastTest };
    }),

  clearError: () => set({ error: null }),
}));
