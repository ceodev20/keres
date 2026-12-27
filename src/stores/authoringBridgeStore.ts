import { create } from "zustand";

import type {
  AuthoringCaptureBinding,
  AuthoringDraft,
  AuthoringEvent,
} from "../services/authoring";

interface AuthoringBridgeState {
  eventId: number;
  lastEvent: string | null;
  draft: AuthoringDraft | null;
  capture: AuthoringCaptureBinding | null;
  /** Backend draft id currently reflected in the local recorder draft store. */
  activeDraftId: string | null;
  activeRevision: number;
  applyEvent: (event: AuthoringEvent) => void;
  clearCapture: () => void;
}

export const useAuthoringBridge = create<AuthoringBridgeState>((set) => ({
  eventId: 0,
  lastEvent: null,
  draft: null,
  capture: null,
  activeDraftId: null,
  activeRevision: 0,
  applyEvent: (event) =>
    set((state) => {
      const draft = event.draft ?? state.draft;
      const capture =
        event.capture !== undefined ? event.capture : (draft?.capture ?? state.capture);
      const revision = draft?.revision ?? state.activeRevision;
      return {
        eventId: state.eventId + 1,
        lastEvent: event.event,
        draft,
        capture: capture ?? null,
        activeDraftId: draft?.draftId ?? state.activeDraftId,
        activeRevision: revision,
      };
    }),
  clearCapture: () => set({ capture: null }),
}));
