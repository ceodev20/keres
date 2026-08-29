import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { RecordingsPanel } from "./RecordingsPanel";
import type { AgentSummary, RecordingStep, TaskRecording } from "../types";

const agent: AgentSummary = {
  id: "agent_1",
  name: "Research Assistant",
  description: "",
  profileId: "profile_1",
  providerId: "anthropic",
  model: "claude-sonnet-4-5",
  approvalPolicy: { preset: "balanced" },
  permissionPreset: "browse_and_interact",
  createdAtMs: 0,
  updatedAtMs: 0,
};

const step = (
  seq: number,
  tool: string,
  overrides: Partial<RecordingStep> = {},
): RecordingStep => ({
  seq,
  tool,
  arguments: { url: "https://example.test" },
  result: null,
  status: "completed",
  errorCode: null,
  durationMs: 12,
  pageId: "page_1",
  pageUrl: "https://example.test",
  refSelectors: [],
  ...overrides,
});

const recording = (overrides: Partial<TaskRecording> & { recordingId: string }): TaskRecording => ({
  schemaVersion: 1,
  sourceExecutionId: "exec_1",
  agentId: "agent_1",
  agentName: "Research Assistant",
  profileId: "profile_1",
  engine: "chromium",
  goal: "Register on Nairaland",
  status: "completed",
  recordedAtMs: 1_000,
  startedAtMs: 900,
  finishedAtMs: 1_100,
  durationMs: 200,
  steps: [step(1, "navigate"), step(2, "fill"), step(3, "finish")],
  ...overrides,
});

const state = {
  recordings: [] as TaskRecording[],
  loading: false,
  busyId: null as string | null,
  error: null as string | null,
  activeReplays: {} as Record<string, string>,
  load: vi.fn(),
  remove: vi.fn(),
  replay: vi.fn(async () => "exec_replay"),
  clearReplay: vi.fn(),
  clearError: vi.fn(),
};

vi.mock("../stores/recordingStore", () => {
  const hook = (selector?: (s: typeof state) => unknown) => (selector ? selector(state) : state);
  hook.getState = () => state;
  return { useRecordingStore: hook, refreshRecordings: vi.fn() };
});

vi.mock("../services/agent", () => ({
  subscribeAgentEvents: vi.fn(async () => () => undefined),
}));

describe("RecordingsPanel", () => {
  beforeEach(() => {
    state.recordings = [];
    state.busyId = null;
    state.activeReplays = {};
    state.load.mockClear();
    state.remove.mockClear();
    state.replay.mockClear();
  });

  it("shows a replaying badge while a replay is live", async () => {
    state.recordings = [recording({ recordingId: "rec_4" })];
    state.activeReplays = { exec_replay: "rec_4" };
    render(<RecordingsPanel agents={[agent]} />);
    expect(screen.getByTestId("recording-replaying-rec_4")).toBeInTheDocument();
    expect(screen.getByTestId("recording-replay-rec_4")).toBeDisabled();
  });

  it("loads and shows the empty state when nothing is compiled", async () => {
    render(<RecordingsPanel agents={[agent]} />);
    expect(screen.getByText(/No compiled tasks yet/i)).toBeInTheDocument();
    await waitFor(() => expect(state.load).toHaveBeenCalled());
  });

  it("lists recordings with status, agent, step count, and goal", async () => {
    state.recordings = [recording({ recordingId: "rec_1" })];
    render(<RecordingsPanel agents={[agent]} />);
    const row = screen.getByTestId("recording-row-rec_1");
    expect(within(row).getByText("Compiled")).toBeInTheDocument();
    expect(within(row).getByText(/Register on Nairaland/i)).toBeInTheDocument();
    expect(
      within(row).getByText(
        (content) => content.includes("3 steps") && content.includes("3 completed"),
      ),
    ).toBeInTheDocument();
  });

  it("expands a recording to show its compiled step stream", async () => {
    state.recordings = [
      recording({
        recordingId: "rec_2",
        steps: [step(1, "navigate"), step(2, "fill"), step(3, "finish")],
      }),
    ];
    render(<RecordingsPanel agents={[agent]} />);
    fireEvent.click(screen.getByTestId("recording-steps-toggle-rec_2"));
    const steps = screen.getByTestId("recording-steps-rec_2");
    expect(within(steps).getByText(/1\. navigate/)).toBeInTheDocument();
    expect(within(steps).getByText(/2\. fill/)).toBeInTheDocument();
    expect(within(steps).getByText(/3\. finish/)).toBeInTheDocument();
  });

  it("replays a compiled task LLM-free", async () => {
    state.recordings = [recording({ recordingId: "rec_3" })];
    render(<RecordingsPanel agents={[agent]} />);
    fireEvent.click(screen.getByTestId("recording-replay-rec_3"));
    await waitFor(() => expect(state.replay).toHaveBeenCalledWith("rec_3"));
  });

  it("filters to one agent's recordings", async () => {
    state.recordings = [
      recording({ recordingId: "rec_own", agentId: "agent_1" }),
      recording({ recordingId: "rec_other", agentId: "agent_9" }),
    ];
    render(<RecordingsPanel agents={[agent]} filterAgentId="agent_1" />);
    expect(screen.getByTestId("recording-row-rec_own")).toBeInTheDocument();
    expect(screen.queryByTestId("recording-row-rec_other")).not.toBeInTheDocument();
  });
});
