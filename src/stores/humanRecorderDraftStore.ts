import { create } from "zustand";

import { moveStepInList } from "../lib/humanFlow";
import type { HumanStep, WatchTrigger } from "../types";

type DraftStep = Omit<HumanStep, "seq"> & { seq: number };

interface DraftState {
  profileId: string | null;
  name: string;
  steps: DraftStep[];
  tabNames: Record<string, string>; // pageId -> tag/tabName
  nextTabIndex: number; // for auto tab1/tab2
  fileCursors: Record<string, number>; // cursorKey -> index for incremental reads
  activePageId: string | null; // persistent active tab for switch
  varValues: Record<string, string>; // live values for variables (extracts/set at record time) — used for AI preview
  aiFixBudget: number | null; // cap on AI repairs per replay shown in the header; null = default (5), 0 = off
  /** Watch draft prepared while recording; carried into task creation. */
  watchDraft: WatchTrigger | null;
  /** Saved recording this watch belongs to after Save. */
  watchDraftRecordingId: string | null;
  /** The next captured click should follow the watched item. */
  dynamicNextClick: boolean;
  setProfile: (id: string | null) => void;
  setName: (n: string) => void;
  setSteps: (steps: DraftStep[] | ((prev: DraftStep[]) => DraftStep[])) => void;
  addStep: (s: DraftStep) => void;
  /** Bulk insert in one update. Seqs are restamped (Date.now() + index) so
   * steps built in a loop never share a seq — duplicate seqs corrupt list
   * keys, removal, and reorder. */
  addSteps: (list: DraftStep[]) => void;
  removeStep: (seq: number) => void;
  clear: () => void;
  registerTab: (pageId: string, tag?: string | null) => string; // returns name
  getTabName: (pageId: string) => string | undefined;
  setTabName: (pageId: string, name: string) => void;
  getCursor: (key: string) => number;
  setCursor: (key: string, idx: number) => void;
  incCursor: (key: string) => number;
  setActivePageId: (id: string | null) => void;
  setVarValue: (name: string, value: string) => void;
  setVarValues: (map: Record<string, string>) => void;
  setAiFixBudget: (n: number | null) => void;
  setWatchDraft: (watch: WatchTrigger | null) => void;
  setWatchDraftRecordingId: (id: string | null) => void;
  setDynamicNextClick: (on: boolean) => void;
  updateStep: (seq: number, patch: Partial<DraftStep>) => void;
  moveStep: (seq: number, toIndex: number) => void;
}

const STORAGE_KEY = "keres-human-recorder-draft";

function loadInitial(): Pick<
  DraftState,
  | "profileId"
  | "name"
  | "steps"
  | "tabNames"
  | "nextTabIndex"
  | "fileCursors"
  | "activePageId"
  | "varValues"
  | "aiFixBudget"
  | "watchDraft"
  | "watchDraftRecordingId"
  | "dynamicNextClick"
> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<DraftState>;
      return {
        profileId: (parsed.profileId as string | null) ?? null,
        name: (parsed.name as string) ?? "",
        steps: (parsed.steps as DraftStep[]) ?? [],
        tabNames: (parsed.tabNames as Record<string, string>) ?? {},
        nextTabIndex: (parsed.nextTabIndex as number) ?? 1,
        fileCursors: (parsed.fileCursors as Record<string, number>) ?? {},
        activePageId: (parsed.activePageId as string | null) ?? null,
        varValues: (parsed.varValues as Record<string, string>) ?? {},
        aiFixBudget: (parsed.aiFixBudget as number | null) ?? null,
        watchDraft: (parsed.watchDraft as WatchTrigger | null) ?? null,
        watchDraftRecordingId: (parsed.watchDraftRecordingId as string | null) ?? null,
        dynamicNextClick: parsed.dynamicNextClick === true,
      };
    }
  } catch {
    /* ignore */
  }
  return {
    profileId: null,
    name: "",
    steps: [],
    tabNames: {},
    nextTabIndex: 1,
    fileCursors: {},
    activePageId: null,
    varValues: {},
    aiFixBudget: null,
    watchDraft: null,
    watchDraftRecordingId: null,
    dynamicNextClick: false,
  };
}

function persist(state: DraftState) {
  try {
    localStorage.setItem(
      STORAGE_KEY,
      JSON.stringify({
        profileId: state.profileId,
        name: state.name,
        steps: state.steps,
        tabNames: state.tabNames,
        nextTabIndex: state.nextTabIndex,
        fileCursors: state.fileCursors,
        activePageId: state.activePageId,
        varValues: state.varValues,
        aiFixBudget: state.aiFixBudget,
        watchDraft: state.watchDraft,
        watchDraftRecordingId: state.watchDraftRecordingId,
        dynamicNextClick: state.dynamicNextClick,
      }),
    );
  } catch {
    /* ignore */
  }
}

export const useHumanRecorderDraft = create<DraftState>((set, get) => {
  const initial =
    typeof window !== "undefined"
      ? loadInitial()
      : {
          profileId: null,
          name: "",
          steps: [] as DraftStep[],
          tabNames: {} as Record<string, string>,
          nextTabIndex: 1,
          fileCursors: {} as Record<string, number>,
          activePageId: null,
          varValues: {} as Record<string, string>,
          aiFixBudget: null as number | null,
          watchDraft: null as WatchTrigger | null,
          watchDraftRecordingId: null as string | null,
          dynamicNextClick: false,
        };
  return {
    ...initial,
    activePageId: (initial as DraftState).activePageId ?? null,
    varValues: (initial as DraftState).varValues ?? {},
    setProfile: (profileId) =>
      set((s) => {
        const ns = { ...s, profileId };
        // if switching profile, clear steps? Keep but scope per profile? For now reset if different
        if (s.profileId !== profileId) {
          // keep steps but tabNames scoped? simplest: reset steps on profile switch if previous had steps for other profile
          // we keep steps only if same profile; else clear previous draft to avoid leaking
          if (
            s.profileId !== null &&
            profileId !== null &&
            s.profileId !== profileId &&
            s.steps.length > 0
          ) {
            ns.steps = [];
            ns.name = "";
            ns.tabNames = {};
            ns.nextTabIndex = 1;
            ns.watchDraft = null;
            ns.watchDraftRecordingId = null;
            ns.dynamicNextClick = false;
          }
        }
        persist(ns as DraftState);
        return ns;
      }),
    setName: (name) =>
      set((s) => {
        const ns = { ...s, name };
        persist(ns as DraftState);
        return ns;
      }),
    setSteps: (updater) =>
      set((s) => {
        const next =
          typeof updater === "function"
            ? (updater as (prev: DraftStep[]) => DraftStep[])(s.steps)
            : updater;
        const ns = { ...s, steps: next };
        persist(ns as DraftState);
        return ns;
      }),
    addStep: (step) =>
      set((s) => {
        const ns = { ...s, steps: [...s.steps, step] };
        persist(ns as DraftState);
        return ns;
      }),
    addSteps: (list) =>
      set((s) => {
        const base = Date.now();
        const stamped = list.map((step, i) => ({ ...step, seq: base + i }));
        const ns = { ...s, steps: [...s.steps, ...stamped] };
        persist(ns as DraftState);
        return ns;
      }),
    removeStep: (seq) =>
      set((s) => {
        const ns = { ...s, steps: s.steps.filter((x) => x.seq !== seq) };
        persist(ns as DraftState);
        return ns;
      }),
    clear: () =>
      set((s) => {
        const ns = {
          ...s,
          steps: [],
          name: "",
          tabNames: {},
          nextTabIndex: 1,
          activePageId: null,
          varValues: {},
          watchDraft: null,
          watchDraftRecordingId: null,
          dynamicNextClick: false,
        };
        persist(ns as DraftState);
        return ns;
      }),
    setVarValue: (name, value) =>
      set((s) => {
        const ns = { ...s, varValues: { ...s.varValues, [name]: value } };
        persist(ns as DraftState);
        return ns;
      }),
    setVarValues: (map) =>
      set((s) => {
        const ns = { ...s, varValues: { ...s.varValues, ...map } };
        persist(ns as DraftState);
        return ns;
      }),
    setAiFixBudget: (aiFixBudget) =>
      set((s) => {
        const ns = { ...s, aiFixBudget };
        persist(ns as DraftState);
        return ns;
      }),
    setWatchDraft: (watchDraft) =>
      set((s) => {
        const ns = { ...s, watchDraft, watchDraftRecordingId: null };
        persist(ns as DraftState);
        return ns;
      }),
    setWatchDraftRecordingId: (watchDraftRecordingId) =>
      set((s) => {
        const ns = { ...s, watchDraftRecordingId };
        persist(ns as DraftState);
        return ns;
      }),
    setDynamicNextClick: (dynamicNextClick) =>
      set((s) => {
        const ns = { ...s, dynamicNextClick };
        persist(ns as DraftState);
        return ns;
      }),
    registerTab: (pageId, tag) => {
      const s = get();
      const existing = s.tabNames[pageId];
      if (existing) return existing;
      let name = tag?.trim() || "";
      if (!name) {
        name = `tab${s.nextTabIndex}`;
        set((prev) => {
          const ns = {
            ...prev,
            tabNames: { ...prev.tabNames, [pageId]: name },
            nextTabIndex: prev.nextTabIndex + 1,
          };
          persist(ns as DraftState);
          return ns;
        });
      } else {
        set((prev) => {
          const ns = { ...prev, tabNames: { ...prev.tabNames, [pageId]: name } };
          persist(ns as DraftState);
          return ns;
        });
      }
      return name;
    },
    getTabName: (pageId) => get().tabNames[pageId],
    setTabName: (pageId, name) =>
      set((s) => {
        const ns = { ...s, tabNames: { ...s.tabNames, [pageId]: name } };
        persist(ns as DraftState);
        return ns;
      }),
    getCursor: (key) => get().fileCursors[key] ?? 0,
    setCursor: (key, idx) =>
      set((s) => {
        const ns = { ...s, fileCursors: { ...s.fileCursors, [key]: idx } };
        persist(ns as DraftState);
        return ns;
      }),
    incCursor: (key) => {
      const cur = get().fileCursors[key] ?? 0;
      const next = cur + 1;
      set((s) => {
        const ns = { ...s, fileCursors: { ...s.fileCursors, [key]: next } };
        persist(ns as DraftState);
        return ns;
      });
      return cur;
    },
    setActivePageId: (id) =>
      set((s) => {
        const ns = { ...s, activePageId: id };
        persist(ns as DraftState);
        return ns;
      }),
    updateStep: (seq, patch) =>
      set((s) => {
        const ns = {
          ...s,
          steps: s.steps.map((st) => (st.seq === seq ? { ...st, ...patch } : st)),
        };
        persist(ns as DraftState);
        return ns;
      }),
    moveStep: (seq, toIndex) =>
      set((s) => {
        const ns = { ...s, steps: moveStepInList(s.steps, seq, toIndex) };
        persist(ns as DraftState);
        return ns;
      }),
  };
});
