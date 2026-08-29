import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import * as api from "../services/recording";
import type { TaskRecording } from "../types";

interface RecordingStore {
  recordings: TaskRecording[];
  loading: boolean;
  busyId: string | null;
  error: string | null;
  /** Replay executions we launched (executionId -> recordingId) so the UI can
   *  show live status and toast the terminal outcome. */
  activeReplays: Record<string, string>;

  load: () => Promise<void>;
  remove: (recordingId: string) => Promise<boolean>;
  /** Starts an LLM-free replay; returns the live execution id or null. */
  replay: (recordingId: string) => Promise<string | null>;
  clearReplay: (executionId: string) => void;
  clearError: () => void;
}

export const useRecordingStore = create<RecordingStore>((set) => ({
  recordings: [],
  loading: false,
  busyId: null,
  error: null,
  activeReplays: {},

  load: async () => {
    set({ loading: true, error: null });
    try {
      const recordings = await api.listRecordings();
      set({ recordings, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  remove: async (recordingId) => {
    set({ busyId: recordingId, error: null });
    try {
      await api.deleteRecording(recordingId);
      set((state) => ({
        recordings: state.recordings.filter((recording) => recording.recordingId !== recordingId),
        busyId: null,
      }));
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  replay: async (recordingId) => {
    set({ busyId: recordingId, error: null });
    try {
      const descriptor = await api.replayRecording(recordingId);
      set((state) => ({
        busyId: null,
        activeReplays: {
          ...state.activeReplays,
          [descriptor.executionId]: recordingId,
        },
      }));
      return descriptor.executionId;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  clearReplay: (executionId) =>
    set((state) => {
      const activeReplays = { ...state.activeReplays };
      delete activeReplays[executionId];
      return { activeReplays };
    }),

  clearError: () => set({ error: null }),
}));

/** Refresh helper: call after a replay/agent run completes. */
export function refreshRecordings(): void {
  void useRecordingStore.getState().load();
}
