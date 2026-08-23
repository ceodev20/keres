import { create } from "zustand";

import { createCoalesced } from "../lib/coalesce";
import { toKeresError } from "../lib/errors";
import {
  closePage as closePageService,
  closeSession as closeSessionService,
  createPage as createPageService,
  createSession as createSessionService,
  listPages,
  listSessions,
  subscribeSessionEvents,
} from "../services/session";
import type { PageModel, SessionDescriptor, SessionOwner } from "../types";

interface SessionStore {
  sessions: SessionDescriptor[];
  pages: Record<string, PageModel[]>;
  loading: boolean;
  busy: string | null;
  error: string | null;
  load: () => Promise<void>;
  loadPages: (sessionId: string) => Promise<void>;
  create: (runtimeId: string, owner: SessionOwner) => Promise<SessionDescriptor | null>;
  close: (sessionId: string) => Promise<void>;
  createPage: (sessionId: string) => Promise<PageModel | null>;
  closePage: (sessionId: string, pageId: string) => Promise<void>;
  clearError: () => void;
}

let eventsAttached = false;

function attachEvents() {
  if (eventsAttached) return;
  eventsAttached = true;
  // Coalesced (Stage 15): session events arrive in bursts during page churn.
  const coalescedLoad = createCoalesced(() => {
    void useSessionStore.getState().load();
  });
  const pendingPages = new Set<string>();
  const coalescedPageLoad = createCoalesced(() => {
    const store = useSessionStore.getState();
    for (const sessionId of pendingPages) {
      void store.loadPages(sessionId);
    }
    pendingPages.clear();
  });
  void subscribeSessionEvents((payload) => {
    coalescedLoad();
    if (payload.sessionId) {
      pendingPages.add(payload.sessionId);
      coalescedPageLoad();
    }
  });
}

export const useSessionStore = create<SessionStore>((set, get) => ({
  sessions: [],
  pages: {},
  loading: false,
  busy: null,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const sessions = await listSessions();
      set({ sessions, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  loadPages: async (sessionId) => {
    try {
      const pages = await listPages(sessionId);
      set((state) => ({ pages: { ...state.pages, [sessionId]: pages } }));
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  create: async (runtimeId, owner) => {
    set({ error: null, busy: `create:${runtimeId}` });
    try {
      const session = await createSessionService({ runtimeId, owner });
      await get().load();
      return session;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    } finally {
      set({ busy: null });
    }
  },

  close: async (sessionId) => {
    set({ error: null, busy: `close:${sessionId}` });
    try {
      await closeSessionService(sessionId);
      await get().load();
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busy: null });
    }
  },

  createPage: async (sessionId) => {
    set({ error: null, busy: `page:${sessionId}` });
    try {
      const page = await createPageService(sessionId);
      await get().loadPages(sessionId);
      return page;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return null;
    } finally {
      set({ busy: null });
    }
  },

  closePage: async (sessionId, pageId) => {
    set({ error: null, busy: `page:${sessionId}` });
    try {
      await closePageService(sessionId, pageId);
      await get().loadPages(sessionId);
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    } finally {
      set({ busy: null });
    }
  },

  clearError: () => set({ error: null }),
}));

/** Attaches the session event listener exactly once. */
export function initSessionEvents() {
  attachEvents();
}
