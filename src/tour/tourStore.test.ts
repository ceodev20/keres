import { beforeEach, describe, expect, it } from "vitest";

import { FIRST_WORKFLOW_TOUR_ID } from "./tours";
import { resetTourStore, useTourStore } from "./tourStore";

describe("tourStore", () => {
  beforeEach(() => {
    localStorage.clear();
    resetTourStore();
  });

  it("starts at step zero and walks forward and back", () => {
    useTourStore.getState().start(FIRST_WORKFLOW_TOUR_ID);
    expect(useTourStore.getState().activeTourId).toBe(FIRST_WORKFLOW_TOUR_ID);
    expect(useTourStore.getState().stepIndex).toBe(0);
    useTourStore.getState().next();
    useTourStore.getState().next();
    expect(useTourStore.getState().stepIndex).toBe(2);
    useTourStore.getState().back();
    expect(useTourStore.getState().stepIndex).toBe(1);
    // Back never goes below zero.
    useTourStore.getState().back();
    useTourStore.getState().back();
    expect(useTourStore.getState().stepIndex).toBe(0);
  });

  it("finish marks completion and silences the offer forever", () => {
    useTourStore.getState().start(FIRST_WORKFLOW_TOUR_ID);
    useTourStore.getState().finish();
    const state = useTourStore.getState();
    expect(state.activeTourId).toBeNull();
    expect(state.completed[FIRST_WORKFLOW_TOUR_ID]).toBe(true);
    expect(state.offerDismissed).toBe(true);
    expect(
      JSON.parse(localStorage.getItem("keres-tour") ?? "{}").completed?.[FIRST_WORKFLOW_TOUR_ID],
    ).toBe(true);
  });

  it("dismissOffer hides the offer without starting anything", () => {
    useTourStore.getState().dismissOffer();
    expect(useTourStore.getState().offerDismissed).toBe(true);
    expect(useTourStore.getState().activeTourId).toBeNull();
  });

  it("next without an active tour is a no-op", () => {
    useTourStore.getState().next();
    expect(useTourStore.getState().stepIndex).toBe(0);
  });
});
