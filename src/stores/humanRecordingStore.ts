import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import * as api from "../services/humanRecording";
import type { HumanRecording } from "../types";

interface HumanRecordingStore {
  recordings: HumanRecording[];
  loading: boolean;
  busyId: string | null;
  error: string | null;
  load: () => Promise<void>;
  save: (recording: HumanRecording) => Promise<HumanRecording | null>;
  remove: (recordingId: string) => Promise<boolean>;
  replay: (
    recordingId: string,
    profileId?: string | null,
  ) => Promise<import("../types").HumanPlaybackResult | null>;
  replayDraft: (
    profileId: string,
    steps: import("../types").HumanStep[],
    name?: string | null,
    aiFixBudget?: number | null,
  ) => Promise<import("../types").HumanPlaybackResult | null>;
  clearError: () => void;
}

export const useHumanRecordingStore = create<HumanRecordingStore>((set) => ({
  recordings: [],
  loading: false,
  busyId: null,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const recordings = await api.listHumanRecordings();
      set({ recordings, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  save: async (recording) => {
    set({ busyId: recording.recordingId, error: null });
    try {
      const saved = await api.saveHumanRecording(recording);
      set((state) => ({
        recordings: [saved, ...state.recordings.filter((r) => r.recordingId !== saved.recordingId)],
        busyId: null,
      }));
      return saved;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  remove: async (recordingId) => {
    set({ busyId: recordingId, error: null });
    try {
      await api.deleteHumanRecording(recordingId);
      set((state) => ({
        recordings: state.recordings.filter((r) => r.recordingId !== recordingId),
        busyId: null,
      }));
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  replay: async (recordingId, profileId) => {
    set({ busyId: recordingId, error: null });
    try {
      const result = await api.replayHumanRecording(recordingId, profileId ?? null);
      set({ busyId: null });
      return result;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  replayDraft: async (profileId, steps, name, aiFixBudget) => {
    const draftId = `draft_${Date.now()}`;
    set({ busyId: draftId, error: null });
    try {
      const result = await api.replayHumanDraft(
        profileId,
        steps,
        name ?? null,
        aiFixBudget ?? null,
      );
      set({ busyId: null });
      return result;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  clearError: () => set({ error: null }),
}));
