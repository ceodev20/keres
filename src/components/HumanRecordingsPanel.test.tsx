import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { HumanRecordingsPanel } from "./HumanRecordingsPanel";
import type { CompiledTask, HumanRecording, HumanStep } from "../types";

const step = (seq: number, kind: HumanStep["kind"], value?: string): HumanStep => ({
  seq,
  kind,
  label: null,
  selector: null,
  locator: null,
  tag: null,
  role: null,
  name: null,
  text: null,
  value: value ?? null,
  url: null,
  variable: null,
  attribute: null,
  key: null,
  condition: null,
  resilience: null,
  pageUrl: null,
  frameSelector: null,
  meta: {},
});

const recording: HumanRecording = {
  schemaVersion: 2,
  recordingId: "hrec_test",
  name: "task5 flow",
  profileId: "profile_1",
  engine: "chromium",
  status: "completed",
  createdAtMs: 1_000,
  updatedAtMs: 2_000,
  durationMs: 1_000,
  steps: [step(1, "navigate"), step(2, "fill", "hello world")],
};

const compiled: CompiledTask = {
  schemaVersion: 6,
  recordingId: "hrec_test",
  compiledAtMs: 3_000,
  source: "human_recording",
  nodes: [],
  provenance: [
    {
      seq: 2,
      argPath: "value",
      provenance: "user_provided",
      role: null,
      recordedValue: "hello world",
    },
  ],
  stepModes: [
    { seq: 1, mode: "deterministic" },
    { seq: 2, mode: "deterministic" },
  ],
  stats: {
    sourceSteps: 2,
    queryCount: 0,
    edgeCount: 0,
    roleCount: 0,
    locatorCount: 0,
    provenanceCount: 1,
    intelligenceCount: 0,
  },
};

const mock = vi.hoisted(() => ({
  recordings: [] as HumanRecording[],
  compiledById: {} as Record<string, CompiledTask>,
  loadCompiled: vi.fn(async () => undefined),
}));

vi.mock("../stores/humanRecordingStore", () => {
  const state = () => ({
    recordings: mock.recordings,
    loading: false,
    loaded: true,
    load: vi.fn(),
    error: null,
    busyId: null,
    activeRun: null,
    compiledById: mock.compiledById,
    compiledLoadingId: null,
    remove: vi.fn(),
    replay: vi.fn(),
    stopReplay: vi.fn(),
    clearReplayLog: vi.fn(),
    clearError: vi.fn(),
    loadCompiled: mock.loadCompiled,
  });
  const hook = (selector?: (s: ReturnType<typeof state>) => unknown) =>
    selector ? selector(state()) : state();
  (hook as unknown as { getState: () => unknown }).getState = () => state();
  return { useHumanRecordingStore: hook };
});

vi.mock("../stores/humanRecorderDraftStore", () => ({
  useHumanRecorderDraft: () => ({
    varValues: {},
    tabNames: {},
    registerTab: vi.fn(),
    setActivePageId: vi.fn(),
    setVarValues: vi.fn(),
  }),
}));

vi.mock("../stores/profileStore", () => ({
  useProfileStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ profiles: [] }),
}));

vi.mock("../services/humanRecording", () => ({
  adoptReplayFinalPage: vi.fn(),
  REPLAY_STOPPED_MESSAGE: "Replay stopped by the user.",
}));

vi.mock("../services/session", () => ({
  listSessions: vi.fn(async () => []),
}));

// The panel's Record buttons open the floating recorder, never redirect.
const overlayMock = { openFor: vi.fn() };
vi.mock("../stores/humanRecorderOverlayStore", () => ({
  useHumanRecorderOverlay: (selector?: (s: typeof overlayMock) => unknown) =>
    selector ? selector(overlayMock) : overlayMock,
}));

describe("HumanRecordingsPanel replay plan", () => {
  beforeEach(() => {
    mock.recordings = [recording];
    mock.compiledById = {};
    mock.loadCompiled.mockClear();
    overlayMock.openFor.mockClear();
  });

  it("fetches the compiled plan on expand and shows the free badge + breakdown", async () => {
    const view = render(
      <MemoryRouter>
        <HumanRecordingsPanel />
      </MemoryRouter>,
    );
    fireEvent.click(screen.getByTestId("human-steps-toggle-hrec_test"));
    await waitFor(() => expect(mock.loadCompiled).toHaveBeenCalledWith("hrec_test"));

    expect(screen.getByTestId("human-replay-hrec_test")).toHaveTextContent("Replay");

    mock.compiledById = { hrec_test: compiled };
    view.rerender(
      <MemoryRouter>
        <HumanRecordingsPanel />
      </MemoryRouter>,
    );
    expect(screen.getByTestId("freereplay-hrec_test")).toHaveTextContent("Free replay");
    expect(screen.getByTestId("human-replay-hrec_test")).toHaveTextContent("Run free");
    const plan = screen.getByTestId("replaypath-hrec_test");
    expect(plan).toHaveTextContent("runs fully free");
    expect(plan).toHaveTextContent("1 value from you");
    expect(screen.getByTestId("stepmode-hrec_test-1")).toHaveTextContent("Runs free");
  });

  it("record buttons start capture in Task Studio", () => {
    mock.recordings = [];
    render(
      <MemoryRouter initialEntries={["/agents"]}>
        <Routes>
          <Route path="/agents" element={<HumanRecordingsPanel />} />
          <Route path="/create" element={<div data-testid="task-studio-route" />} />
        </Routes>
      </MemoryRouter>,
    );
    fireEvent.click(screen.getByTestId("record-flow-empty"));
    expect(screen.getByTestId("task-studio-route")).toBeInTheDocument();
  });

  it("header capture button starts Task Studio too", () => {
    render(
      <MemoryRouter initialEntries={["/agents"]}>
        <Routes>
          <Route path="/agents" element={<HumanRecordingsPanel filterProfileId="profile_1" />} />
          <Route path="/create" element={<div data-testid="task-studio-route" />} />
        </Routes>
      </MemoryRouter>,
    );
    fireEvent.click(screen.getByTestId("record-flow"));
    expect(screen.getByTestId("task-studio-route")).toBeInTheDocument();
  });
});
