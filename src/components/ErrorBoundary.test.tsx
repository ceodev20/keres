import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { ErrorBoundary } from "./ErrorBoundary";

function Boom(): React.ReactNode {
  throw new Error("Cannot read properties of undefined (reading 'usage')");
}

describe("ErrorBoundary", () => {
  it("shows a recovery screen with the message instead of a blank app", () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    render(
      <ErrorBoundary>
        <Boom />
      </ErrorBoundary>,
    );
    expect(screen.getByTestId("ui-crash-fallback")).toBeTruthy();
    expect(screen.getByTestId("ui-crash-message").textContent).toContain("usage");
    expect(screen.getByTestId("ui-crash-reload")).toBeTruthy();
    // The component stack ships with the report so one paste diagnoses.
    fireEvent.click(screen.getByTestId("ui-crash-stack-toggle"));
    expect(screen.getByTestId("ui-crash-stack").textContent).toContain("Boom");
    vi.restoreAllMocks();
  });

  it("renders children normally when nothing throws", () => {
    render(
      <ErrorBoundary>
        <p>healthy</p>
      </ErrorBoundary>,
    );
    expect(screen.getByText("healthy")).toBeTruthy();
  });
});
