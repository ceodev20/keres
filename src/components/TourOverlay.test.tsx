import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it } from "vitest";

import { TourOverlay } from "./TourOverlay";
import { FIRST_WORKFLOW_TOUR_ID } from "../tour/tours";
import { resetTourStore, useTourStore } from "../tour/tourStore";

function renderOverlay() {
  return render(
    <MemoryRouter initialEntries={["/"]}>
      <div data-testid="open-wizard">wizard button</div>
      <TourOverlay />
    </MemoryRouter>,
  );
}

describe("TourOverlay", () => {
  beforeEach(() => {
    localStorage.clear();
    resetTourStore();
    // jsdom reports zero rects for everything; the ring needs geometry.
    Element.prototype.getBoundingClientRect = () =>
      ({ top: 100, left: 100, width: 200, height: 40 }) as DOMRect;
  });

  it("stays hidden until a tour starts", () => {
    renderOverlay();
    expect(screen.queryByTestId("tour-overlay")).not.toBeInTheDocument();
  });

  it("walks the steps, rings the target, and finishes", async () => {
    renderOverlay();
    useTourStore.getState().start(FIRST_WORKFLOW_TOUR_ID);
    // Step 1: centered welcome (no target).
    expect(await screen.findByTestId("tour-overlay")).toHaveTextContent(/2 minutes/i);
    expect(screen.queryByTestId("tour-ring")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("tour-next"));

    // Step 2 navigates to /profiles and rings the wizard button.
    await waitFor(() => expect(screen.getByTestId("tour-ring")).toBeInTheDocument());
    expect(screen.getByTestId("tour-overlay")).toHaveTextContent(/own browser/i);
    fireEvent.click(screen.getByTestId("tour-next"));
    fireEvent.click(screen.getByTestId("tour-next"));
    fireEvent.click(screen.getByTestId("tour-next"));
    // Last step finishes and marks completion.
    fireEvent.click(screen.getByTestId("tour-next"));
    await waitFor(() =>
      expect(screen.queryByTestId("tour-overlay")).not.toBeInTheDocument(),
    );
    expect(useTourStore.getState().completed[FIRST_WORKFLOW_TOUR_ID]).toBe(true);
  });

  it("skip and Escape both exit without trapping", async () => {
    renderOverlay();
    useTourStore.getState().start(FIRST_WORKFLOW_TOUR_ID);
    expect(await screen.findByTestId("tour-overlay")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("tour-skip"));
    expect(screen.queryByTestId("tour-overlay")).not.toBeInTheDocument();

    useTourStore.getState().start(FIRST_WORKFLOW_TOUR_ID);
    expect(await screen.findByTestId("tour-overlay")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("tour-overlay")).not.toBeInTheDocument();
  });

  it("a missing target degrades to a centered card", async () => {
    render(
      <MemoryRouter initialEntries={["/"]}>
        <TourOverlay />
      </MemoryRouter>,
    );
    useTourStore.getState().start(FIRST_WORKFLOW_TOUR_ID);
    await screen.findByTestId("tour-overlay");
    fireEvent.click(screen.getByTestId("tour-next"));
    // No open-wizard in this DOM: card shows, no ring, tour continues.
    await waitFor(() =>
      expect(screen.getByTestId("tour-overlay")).toHaveTextContent(/own browser/i),
    );
    expect(screen.queryByTestId("tour-ring")).not.toBeInTheDocument();
  });
});
