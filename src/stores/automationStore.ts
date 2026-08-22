import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import {
  getAutomationCapabilities,
  runAutomation,
  subscribeAutomationEvents,
} from "../services/automation";
import type {
  ActionResult,
  AutomationCapabilities,
  AutomationOperation,
  PageSnapshot,
  ScreenshotData,
} from "../types";

interface AutomationStore {
  capabilities: Record<string, AutomationCapabilities>;
  snapshots: Record<string, PageSnapshot | null>;
  screenshots: Record<string, ScreenshotData | null>;
  lastResult: Record<string, ActionResult | null>;
  busy: string | null;
  error: string | null;
  loadCapabilities: (sessionId: string) => Promise<void>;
  execute: (
    sessionId: string,
    operation: AutomationOperation,
    key: string,
  ) => Promise<ActionResult | null>;
  navigate: (sessionId: string, pageId: string, url: string) => Promise<ActionResult | null>;
  reload: (sessionId: string, pageId: string) => Promise<ActionResult | null>;
  snapshot: (sessionId: string, pageId: string) => Promise<PageSnapshot | null>;
  screenshot: (sessionId: string, pageId: string) => Promise<ScreenshotData | null>;
  clickRef: (sessionId: string, pageId: string, refId: string) => Promise<ActionResult | null>;
  fillRef: (
    sessionId: string,
    pageId: string,
    refId: string,
    value: string,
  ) => Promise<ActionResult | null>;
  evaluate: (sessionId: string, pageId: string, script: string) => Promise<ActionResult | null>;
  clearError: () => void;
}

let eventsAttached = false;

function attachEvents() {
  if (eventsAttached) return;
  eventsAttached = true;
  void subscribeAutomationEvents(() => {
    // Action events update nothing persistent; keep the listener so the
    // channel is consumed and future automation history can hook in.
  });
}

export const useAutomationStore = create<AutomationStore>((set, get) => ({
  capabilities: {},
  snapshots: {},
  screenshots: {},
  lastResult: {},
  busy: null,
  error: null,

  loadCapabilities: async (sessionId) => {
    try {
      const capabilities = await getAutomationCapabilities(sessionId);
      set((state) => ({ capabilities: { ...state.capabilities, [sessionId]: capabilities } }));
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  execute: async (sessionId, operation, key) => {
    set({ error: null, busy: key });
    try {
      const result = await runAutomation(sessionId, operation);
      set((state) => ({ lastResult: { ...state.lastResult, [key]: result } }));
      if (result.status !== "COMPLETED") {
        set({ error: result.error?.message ?? "The automation action failed." });
      }
      return result;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    } finally {
      set({ busy: null });
    }
  },

  navigate: async (sessionId, pageId, url) =>
    get().execute(
      sessionId,
      { type: "navigate", pageId, url, waitUntil: "LOAD" },
      `navigate:${pageId}`,
    ),

  reload: async (sessionId, pageId) =>
    get().execute(sessionId, { type: "reload", pageId }, `reload:${pageId}`),

  snapshot: async (sessionId, pageId) => {
    const result = await get().execute(
      sessionId,
      { type: "snapshot", pageId },
      `snapshot:${pageId}`,
    );
    if (result?.status === "COMPLETED" && result.data) {
      const snapshot = result.data as unknown as PageSnapshot;
      set((state) => ({ snapshots: { ...state.snapshots, [pageId]: snapshot } }));
      return snapshot;
    }
    return null;
  },

  screenshot: async (sessionId, pageId) => {
    const result = await get().execute(
      sessionId,
      {
        type: "screenshot",
        pageId,
        options: { mode: "VIEWPORT", format: "PNG", quality: null, fullPage: false },
      },
      `screenshot:${pageId}`,
    );
    if (result?.status === "COMPLETED" && result.data) {
      const data = result.data as unknown as ScreenshotData;
      set((state) => ({ screenshots: { ...state.screenshots, [pageId]: data } }));
      return data;
    }
    return null;
  },

  clickRef: async (sessionId, pageId, refId) =>
    get().execute(
      sessionId,
      { type: "click", pageId, target: { type: "ref", refId }, clickCount: 1 },
      `click:${pageId}:${refId}`,
    ),

  fillRef: async (sessionId, pageId, refId, value) =>
    get().execute(
      sessionId,
      { type: "fill", pageId, target: { type: "ref", refId }, value },
      `fill:${pageId}:${refId}`,
    ),

  evaluate: async (sessionId, pageId, script) =>
    get().execute(sessionId, { type: "evaluate", pageId, script }, `evaluate:${pageId}`),

  clearError: () => set({ error: null }),
}));

/** Attaches the automation event listener exactly once. */
export function initAutomationEvents() {
  attachEvents();
}
