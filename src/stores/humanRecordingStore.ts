import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import { normalizeStepsForIpc } from "../lib/humanFlow";
import * as api from "../services/humanRecording";
import type { CompiledTask, HumanRecording } from "../types";

export interface ActiveReplayRun {
  runId: string;
  /** Live plain-language lines, newest last. Kept after finish for review. */
  log: string[];
  active: boolean;
}

interface HumanRecordingStore {
  recordings: HumanRecording[];
  loading: boolean;
  /** True after the first list fetch settles: empty tabs show their empty
   * state instead of a perpetual "Loading..." on every visit. */
  loaded: boolean;
  busyId: string | null;
  error: string | null;
  /** Latest replay run (live while `active`, reviewable after). */
  activeRun: ActiveReplayRun | null;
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
  /** Asks the running replay to stop at the next safe point. */
  stopReplay: () => Promise<boolean>;
  clearReplayLog: () => void;
  clearError: () => void;
  /** Compiled replay plans by recording id (step modes + provenance). */
  compiledById: Record<string, CompiledTask>;
  compiledLoadingId: string | null;
  /** Loads (and caches) the compiled replay plan for one recording. */
  loadCompiled: (recordingId: string) => Promise<void>;
}

export const useHumanRecordingStore = create<HumanRecordingStore>((set, get) => ({
  recordings: [],
  loading: false,
  loaded: false,
  busyId: null,
  error: null,
  activeRun: null,
  compiledById: {},
  compiledLoadingId: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const recordings = await api.listHumanRecordings();
      set({ recordings, loading: false, loaded: true });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false, loaded: true });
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
    const run = await startRunTracking(set, get);
    try {
      const result = await api.replayHumanRecording(recordingId, profileId ?? null, run.runId);
      finishRunTracking(set, get, run);
      set({ busyId: null });
      return result;
    } catch (cause) {
      finishRunTracking(set, get, run);
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  replayDraft: async (profileId, steps, name, aiFixBudget) => {
    const draftId = `draft_${Date.now()}`;
    set({ busyId: draftId, error: null });
    const run = await startRunTracking(set, get);
    try {
      const result = await api.replayHumanDraft(
        profileId,
        normalizeStepsForIpc(steps),
        name ?? null,
        aiFixBudget ?? null,
        run.runId,
      );
      finishRunTracking(set, get, run);
      set({ busyId: null });
      return result;
    } catch (cause) {
      finishRunTracking(set, get, run);
      set({ error: toKeresError(cause).message, busyId: null });
      return null;
    }
  },

  stopReplay: async () => {
    const runId = get().activeRun?.runId;
    if (!runId) return false;
    try {
      return await api.cancelReplay(runId);
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  clearReplayLog: () => set({ activeRun: null }),

  clearError: () => set({ error: null }),

  loadCompiled: async (recordingId) => {
    set({ compiledLoadingId: recordingId, error: null });
    try {
      const compiled = await api.getHumanCompiledRecording(recordingId);
      set((state) => ({
        compiledById: { ...state.compiledById, [recordingId]: compiled },
        compiledLoadingId: null,
      }));
    } catch (cause) {
      set({ error: toKeresError(cause).message, compiledLoadingId: null });
    }
  },
}));

/** Run-tracking helpers: subscribe to progress BEFORE the invoke (the run id
 * is generated here, so no event can arrive before the listener exists),
 * append this run's lines to the store log, and mark completion after. */

interface RunTracker {
  runId: string;
  unlisten: () => void;
}

async function startRunTracking(
  set: (partial: Partial<HumanRecordingStore>) => void,
  get: () => HumanRecordingStore,
): Promise<RunTracker> {
  const runId = `replay_${Date.now()}_${Math.floor(Math.random() * 1e6)}`;
  set({ activeRun: { runId, log: [], active: true } });
  let unlisten: () => void = () => {};
  try {
    unlisten = await api.subscribeReplayProgress((progress) => {
      if (progress.runId !== runId) return;
      const current = get().activeRun;
      if (!current || current.runId !== runId) return;
      const line = progress.message?.trim();
      if (!line) return;
      // Cap the visible log so a chatty run cannot grow memory unboundedly.
      const log = [...current.log, line].slice(-300);
      set({ activeRun: { ...current, log } });
    });
  } catch {
    // Progress is best-effort: the replay result still arrives via invoke.
  }
  return { runId, unlisten };
}

function finishRunTracking(
  set: (partial: Partial<HumanRecordingStore>) => void,
  get: () => HumanRecordingStore,
  run: RunTracker,
): void {
  try {
    run.unlisten();
  } catch {
    // Listener already gone — the run's own lines stay for review.
  }
  const current = get().activeRun;
  if (current && current.runId === run.runId) {
    set({ activeRun: { ...current, active: false } });
  }
}
