import { create } from "zustand";

import { createCoalesced } from "../lib/coalesce";
import { toKeresError } from "../lib/errors";
import {
  createProfile as createProfileService,
  deleteProfile,
  launchProfile,
  listProfiles,
  stopProfile,
  subscribeProfileEvents,
  updateProfile,
} from "../services/profile";
import { subscribeRuntimeEvents } from "../services/runtime";
import type { CreateProfileRequest, ProfileDescriptor, UpdateProfileRequest } from "../types";

interface ProfileStore {
  profiles: ProfileDescriptor[];
  loading: boolean;
  busyId: string | null;
  error: string | null;
  load: () => Promise<void>;
  create: (request: CreateProfileRequest) => Promise<ProfileDescriptor | null>;
  update: (profileId: string, request: UpdateProfileRequest) => Promise<void>;
  remove: (profileId: string, force?: boolean) => Promise<void>;
  launch: (profileId: string) => Promise<void>;
  stop: (profileId: string) => Promise<void>;
  clearError: () => void;
}

let eventsAttached = false;

function attachEvents() {
  if (eventsAttached) return;
  eventsAttached = true;
  // Profile status is derived from the runtime registry, so both profile and
  // runtime events can change what the Profiles page shows. Bursts are
  // coalesced per channel (Stage 15).
  const coalescedProfileLoad = createCoalesced(() => {
    void useProfileStore.getState().load();
  });
  const coalescedRuntimeLoad = createCoalesced(() => {
    void useProfileStore.getState().load();
  });
  void subscribeProfileEvents(() => {
    coalescedProfileLoad();
  });
  void subscribeRuntimeEvents(() => {
    coalescedRuntimeLoad();
  });
}

export const useProfileStore = create<ProfileStore>((set, get) => ({
  profiles: [],
  loading: false,
  busyId: null,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const profiles = await listProfiles();
      set({ profiles, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  create: async (request) => {
    set({ error: null, busyId: "new" });
    try {
      const profile = await createProfileService(request);
      await get().load();
      return profile;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    } finally {
      set({ busyId: null });
    }
  },

  update: async (profileId, request) => {
    set({ error: null, busyId: profileId });
    try {
      await updateProfile(profileId, request);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busyId: null });
    }
  },

  remove: async (profileId, force) => {
    set({ error: null, busyId: profileId });
    try {
      await deleteProfile(profileId, force);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busyId: null });
    }
  },

  launch: async (profileId) => {
    set({ error: null, busyId: profileId });
    try {
      await launchProfile(profileId);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busyId: null });
    }
  },

  stop: async (profileId) => {
    set({ error: null, busyId: profileId });
    try {
      await stopProfile(profileId);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busyId: null });
    }
  },

  clearError: () => set({ error: null }),
}));

/** Attaches the profile event listener exactly once. */
export function initProfileEvents() {
  attachEvents();
}
