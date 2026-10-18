import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { RecordingsPanel } from "./RecordingsPanel";
import type { AgentSummary, CompiledTask, RecordingStep, TaskRecording } from "../types";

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
  compiledById: {} as Record<string, CompiledTask>,
  compiledLoadingId: null as string | null,
  load: vi.fn(),
  remove: vi.fn(),
  replay: vi.fn(async () => "exec_replay"),
  clearReplay: vi.fn(),
  clearError: vi.fn(),
  loadCompiled: vi.fn(async () => undefined),
};

const compiledFor = (recordingId: string, intelligenceCount: number): CompiledTask => ({
  schemaVersion: 6,
  recordingId,
  compiledAtMs: 2_000,
  source: "agent_run",
  nodes: [{ seq: 1, kind: "snapshot", expr: null, roles: ["email"] }],
  provenance: [
    {
      seq: 2,
      argPath: "value",
      provenance: "page_produced",
      role: "email",
      recordedValue: "fresh@tempmail.test",
    },
    {
      seq: 2,
      argPath: "other",
      provenance: "user_provided",
      role: null,
      recordedValue: "boss@company.com",
    },
  ],
  stepModes: [
    { seq: 1, mode: "query" },
    { seq: 2, mode: intelligenceCount > 0 ? "intelligence" : "deterministic" },
    { seq: 3, mode: "deterministic" },
  ],
  stats: {
    sourceSteps: 3,
    queryCount: 1,
    edgeCount: 1,
    roleCount: 1,
    locatorCount: 0,
    provenanceCount: 2,
    intelligenceCount,
  },
});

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
    state.compiledById = {};
    state.compiledLoadingId = null;
    state.load.mockClear();
    state.remove.mockClear();
    state.replay.mockClear();
    state.loadCompiled.mockClear();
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

  it("loads the compiled plan on expand and shows the free-replay badge", async () => {
    state.recordings = [recording({ recordingId: "rec_5" })];
    state.compiledById = { rec_5: compiledFor("rec_5", 0) };
    render(<RecordingsPanel agents={[agent]} />);
    // Badge appears once the compiled plan is known…
    expect(screen.getByTestId("freereplay-rec_5")).toHaveTextContent("Free replay");
    fireEvent.click(screen.getByTestId("recording-steps-toggle-rec_5"));
    const plan = screen.getByTestId("replaypath-rec_5");
    expect(within(plan).getByText(/runs fully free/)).toBeInTheDocument();
    expect(within(plan).getByText(/1 live value flow/)).toBeInTheDocument();
    expect(screen.getByTestId("stepmode-rec_5-1")).toHaveTextContent("Re-reads live");
    expect(screen.getByTestId("stepmode-rec_5-2")).toHaveTextContent("Runs free");
  });

  it("labels the run button Run free when no step needs the AI", async () => {
    state.recordings = [recording({ recordingId: "rec_8" })];
    state.compiledById = { rec_8: compiledFor("rec_8", 0) };
    render(<RecordingsPanel agents={[agent]} />);
    const button = screen.getByTestId("recording-replay-rec_8");
    expect(button).toHaveTextContent("Run free");
    expect(button).toHaveAttribute("title", "Run without the AI — no model calls");
  });

  it("labels the run button Replay when steps need the AI", async () => {
    state.recordings = [recording({ recordingId: "rec_9" })];
    state.compiledById = { rec_9: compiledFor("rec_9", 2) };
    render(<RecordingsPanel agents={[agent]} />);
    const button = screen.getByTestId("recording-replay-rec_9");
    expect(button).toHaveTextContent("Replay");
    expect(button).toHaveAttribute("title", "Replay — uses the AI for 2 steps");
  });

  it("shows the needs-AI badge and per-step verdicts for intelligence steps", async () => {
    state.recordings = [recording({ recordingId: "rec_6" })];
    state.compiledById = { rec_6: compiledFor("rec_6", 1) };
    render(<RecordingsPanel agents={[agent]} />);
    expect(screen.getByTestId("aisteps-rec_6")).toHaveTextContent("Uses AI for 1");
    fireEvent.click(screen.getByTestId("recording-steps-toggle-rec_6"));
    expect(screen.getByTestId("stepmode-rec_6-2")).toHaveTextContent("Needs AI");
  });

  it("fetches the compiled plan lazily when expanding", async () => {
    state.recordings = [recording({ recordingId: "rec_7" })];
    render(<RecordingsPanel agents={[agent]} />);
    expect(screen.queryByTestId("freereplay-rec_7")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("recording-steps-toggle-rec_7"));
    await waitFor(() => expect(state.loadCompiled).toHaveBeenCalledWith("rec_7"));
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
