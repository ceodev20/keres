import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Activity } from "./Activity";
import type { ActivityEntry, ActivityKind, ActivitySeverity } from "../stores/activityStore";

const mock = vi.hoisted(() => {
  let nextId = 1;
  const entry = (kind: ActivityKind, severity: ActivitySeverity, label: string): ActivityEntry => ({
    id: nextId++,
    atMs: Date.now(),
    kind,
    severity,
    label,
  });
  return {
    entry,
    state: {
      entries: [] as ActivityEntry[],
      record: vi.fn(),
      clear: vi.fn(),
    },
  };
});

vi.mock("../stores/activityStore", () => ({
  useActivityStore: (selector: (state: typeof mock.state) => unknown) => selector(mock.state),
  initActivityFeed: vi.fn(),
}));

describe("Activity", () => {
  beforeEach(() => {
    mock.state.entries = [];
    mock.state.clear.mockReset();
  });

  it("renders the empty teaching state", () => {
    render(<Activity />);

    expect(screen.getByText("Nothing here yet")).toBeInTheDocument();
    expect(screen.getByText(/Launch a browser/i)).toBeInTheDocument();
  });

  it("lists entries newest first with kind and time", () => {
    mock.state.entries = [
      mock.entry("runtime", "success", "Chromium browser running"),
      mock.entry("profile", "info", "Profile created"),
    ];

    render(<Activity />);

    const feed = screen.getByTestId("activity-feed");
    const labels = feed.querySelectorAll("p.flex-1");
    expect(labels[0]).toHaveTextContent("Profile created");
    expect(labels[1]).toHaveTextContent("Chromium browser running");
    expect(screen.getAllByText("just now")).toHaveLength(2);
  });

  it("filters by kind", () => {
    mock.state.entries = [
      mock.entry("runtime", "success", "Browser running"),
      mock.entry("network", "info", "Connection test passed"),
    ];

    render(<Activity />);
    fireEvent.click(screen.getByRole("button", { name: "Network" }));

    expect(screen.getByTestId("activity-feed")).toHaveTextContent("Connection test passed");
    expect(screen.getByTestId("activity-feed")).not.toHaveTextContent("Browser running");
  });

  it("clears the feed on request", () => {
    mock.state.entries = [mock.entry("profile", "info", "Profile updated")];

    render(<Activity />);
    fireEvent.click(screen.getByRole("button", { name: /Clear/ }));

    expect(mock.state.clear).toHaveBeenCalled();
  });
});
