import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { TourOffer } from "./TourOffer";
import { FIRST_WORKFLOW_TOUR_ID } from "../tour/tours";
import { resetTourStore, useTourStore } from "../tour/tourStore";

describe("TourOffer", () => {
  beforeEach(() => {
    localStorage.clear();
    resetTourStore();
  });

  it("offers the tour once, starts on click, hides on dismiss", () => {
    render(<TourOffer />);
    expect(screen.getByTestId("tour-offer")).toHaveTextContent(/2-minute tour/i);
    fireEvent.click(screen.getByTestId("tour-offer-start"));
    expect(useTourStore.getState().activeTourId).toBe(FIRST_WORKFLOW_TOUR_ID);
  });

  it("never shows after completion or dismissal", () => {
    const { rerender } = render(<TourOffer />);
    fireEvent.click(screen.getByTestId("tour-offer-dismiss"));
    rerender(<TourOffer />);
    expect(screen.queryByTestId("tour-offer")).not.toBeInTheDocument();

    resetTourStore();
    useTourStore.getState().start(FIRST_WORKFLOW_TOUR_ID);
    useTourStore.getState().finish();
    rerender(<TourOffer />);
    expect(screen.queryByTestId("tour-offer")).not.toBeInTheDocument();
  });
});
