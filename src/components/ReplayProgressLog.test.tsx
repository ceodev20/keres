import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { ReplayProgressLog } from "./ReplayProgressLog";
import type { ActiveReplayRun } from "../stores/humanRecordingStore";

const storeMock = vi.hoisted(() => ({
  state: {
    activeRun: null as ActiveReplayRun | null,
    stopReplay: vi.fn(async () => true),
    clearReplayLog: vi.fn(),
  },
}));

vi.mock("../stores/humanRecordingStore", () => {
  const hook = (selector?: (s: typeof storeMock.state) => unknown) =>
    selector ? selector(storeMock.state) : storeMock.state;
  hook.getState = () => storeMock.state;
  return { useHumanRecordingStore: hook };
});

function setRun(run: ActiveReplayRun | null) {
  storeMock.state.activeRun = run;
}

describe("ReplayProgressLog", () => {
  it("renders nothing without a run", () => {
    setRun(null);
    const { container } = render(<ReplayProgressLog runId="replay_1" />);
    expect(container).toBeEmptyDOMElement();
  });

  it("ignores runs started by another panel", () => {
    setRun({ runId: "replay_other", log: ["Step 1/2: Opening x"], active: true });
    const { container } = render(<ReplayProgressLog runId="replay_1" />);
    expect(container).toBeEmptyDOMElement();
  });

  it("streams lines and offers Stop while active", () => {
    setRun({ runId: "replay_1", log: ["Step 1/1: AI is deciding", "AI answered"], active: true });
    render(<ReplayProgressLog runId="replay_1" />);
    expect(screen.getByText("Step 1/1: AI is deciding")).toBeTruthy();
    expect(screen.getByText("AI answered")).toBeTruthy();
    fireEvent.click(screen.getByTestId("replay-stop"));
    expect(storeMock.state.stopReplay).toHaveBeenCalled();
  });

  it("stays for review with Dismiss after finish", () => {
    setRun({ runId: "replay_1", log: ["Done — 1 step completed."], active: false });
    render(<ReplayProgressLog runId="replay_1" />);
    expect(screen.getByText("Done — 1 step completed.")).toBeTruthy();
    expect(screen.queryByTestId("replay-stop")).toBeNull();
    fireEvent.click(screen.getByTestId("replay-log-dismiss"));
    expect(storeMock.state.clearReplayLog).toHaveBeenCalled();
  });
});
