import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AgentDetail } from "./AgentDetail";
import type { AgentSummary } from "../types";

const mock = vi.hoisted(() => {
  const agent: AgentSummary = {
    id: "agent_1",
    name: "Price watcher",
    description: "watches prices",
    profileId: "profile_1",
    providerId: "anthropic",
    model: "claude-sonnet-4-5",
    approvalPolicy: { preset: "balanced" },
    permissionPreset: "observe_only",
    createdAtMs: 0,
    updatedAtMs: 0,
  };
  return {
    agent,
    definition: {
      ...agent,
      limits: {
        maxSteps: 25,
        maxToolCalls: 100,
        maxRuntimeMs: 600_000,
        maxRetries: 2,
        retryDelayMs: 1_000,
      },
      observationLevel: "standard",
      memoryPolicy: { enabled: false, retention: "days_30" },
    } as const,
    state: {
      agents: [] as AgentSummary[],
      loading: false,
      busyId: null as string | null,
      error: null as string | null,
      running: [] as {
        executionId: string;
        agentId: string;
        status: string;
        phase: string;
      }[],
      activity: [],
      providers: [],
      providersLoading: false,
      providersLoaded: true,
      providerBusyId: null as string | null,
      load: vi.fn(async () => {}),
      loadProviders: vi.fn(),
      create: vi.fn(),
      remove: vi.fn(),
      run: vi.fn(),
      cancel: vi.fn(),
      clearError: vi.fn(),
      configureProvider: vi.fn(),
      disconnectProvider: vi.fn(),
      testProvider: vi.fn(),
      setProviderBaseUrl: vi.fn(),
      pauseExecution: vi.fn(),
      resumeExecution: vi.fn(),
      initAgentEvents: vi.fn(async () => {}),
    },
  };
});

vi.mock("../stores/agentStore", () => {
  const hook = (selector?: (s: typeof mock.state) => unknown) =>
    selector ? selector(mock.state) : mock.state;
  hook.getState = () => mock.state;
  return { useAgentStore: hook, resetAgentStore: vi.fn() };
});

const taskState = {
  tasks: [],
  loading: false,
  loaded: true,
  busyId: null,
  error: null,
  attemptsByTask: {},
  attemptsLoadingId: null,
  load: vi.fn(),
  create: vi.fn(),
  remove: vi.fn(),
  run: vi.fn(),
  rearm: vi.fn(),
  cancel: vi.fn(),
  pause: vi.fn(),
  resume: vi.fn(),
  duplicate: vi.fn(),
  loadAttempts: vi.fn(),
  clearError: vi.fn(),
  initTaskEvents: vi.fn(async () => {}),
};
vi.mock("../stores/taskStore", () => {
  const hook = (selector?: (s: typeof taskState) => unknown) =>
    selector ? selector(taskState) : taskState;
  hook.getState = () => taskState;
  return { useTaskStore: hook, resetTaskStore: vi.fn() };
});

vi.mock("../services/agent", () => ({
  getAgent: vi.fn(),
  getExecutionTrace: vi.fn(),
  listExecutions: vi.fn(async () => []),
  deleteExecution: vi.fn(async () => true),
  clearExecutions: vi.fn(async () => 1),
}));

vi.mock("../components/ApprovalsCard", () => ({
  ApprovalsCard: () => <div data-testid="approvals" />,
}));
vi.mock("../components/MemoryCard", () => ({
  MemoryCard: () => <div data-testid="memory" />,
}));
vi.mock("../components/TasksPanel", () => ({
  TasksPanel: () => <div data-testid="tasks" />,
}));
vi.mock("../components/RecordingsPanel", () => ({
  RecordingsPanel: () => <div data-testid="recordings" />,
}));

function renderPage() {
  return render(
    <MemoryRouter initialEntries={["/agents/agent_1"]}>
      <Routes>
        <Route path="/agents/:agentId" element={<AgentDetail />} />
      </Routes>
    </MemoryRouter>,
  );
}

describe("AgentDetail", () => {
  beforeEach(() => {
    mock.state.agents = [];
    mock.state.loading = false;
    mock.state.running = [];
    Object.values(mock.state).forEach((value) => {
      if (typeof value === "function") value.mockClear();
    });
  });

  it("offers per-run delete and clear-history in Past runs", async () => {
    mock.state.agents = [mock.agent];
    const api = await import("../services/agent");
    vi.mocked(api.getAgent).mockResolvedValue(mock.definition);
    vi.mocked(api.listExecutions).mockResolvedValue([
      {
        executionId: "exec_1",
        agentId: "agent_1",
        agentName: "Price watcher",
        goal: "check prices",
        status: "completed",
        steps: [],
        startedAtMs: 1_000,
        finishedAtMs: 2_000,
        resultSummary: "done",
        failure: null,
        limitHit: null,
        usage: { inputTokens: 1200, outputTokens: 300, modelCalls: 2, unmeasuredCalls: 0 },
        model: "claude-sonnet-4-5",
        provider: "anthropic",
        costMicroUsd: 6000,
        costExact: true,
      },
    ]);
    renderPage();
    expect(await screen.findByTestId("run-history")).toBeInTheDocument();
    expect(screen.getByTestId("delete-run-exec_1")).toBeInTheDocument();
    expect(screen.getByTestId("clear-history")).toBeInTheDocument();
    // Billed spend renders on the run line: 1200+300 tok, 6000 micro = $0.0060.
    expect(
      screen.getByText((content) => content.includes("1.5k tok · $0.0060")),
    ).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("delete-run-exec_1"));
    fireEvent.click(screen.getByRole("button", { name: "Delete run" }));
    await waitFor(() =>
      expect(vi.mocked(api.deleteExecution)).toHaveBeenCalledWith("agent_1", "exec_1"),
    );

    fireEvent.click(screen.getByTestId("clear-history"));
    fireEvent.click(screen.getByRole("button", { name: "Clear history" }));
    await waitFor(() => expect(vi.mocked(api.clearExecutions)).toHaveBeenCalledWith("agent_1"));
  });

  it("shows the agent's run panel once the store and definition arrive", async () => {
    mock.state.agents = [mock.agent];
    vi.mocked((await import("../services/agent")).getAgent).mockResolvedValue(mock.definition);
    renderPage();
    expect(await screen.findByTestId("run-panel")).toBeInTheDocument();
    expect(screen.getByText("Price watcher")).toBeInTheDocument();
  });

  it("never flashes 'Agent not found' while the store is still loading", () => {
    // The store starts with loading=true and an empty list (fresh visit).
    mock.state.loading = true;
    mock.state.agents = [];
    renderPage();
    expect(screen.queryByText(/Agent not found/i)).not.toBeInTheDocument();
    expect(screen.getByText(/Loading agent/i)).toBeInTheDocument();
  });

  it("shows 'Agent not found' only after loading has settled", async () => {
    mock.state.loading = false;
    mock.state.agents = [];
    vi.mocked((await import("../services/agent")).getAgent).mockRejectedValue(
      new Error("not found"),
    );
    renderPage();
    await waitFor(() => expect(screen.getByText(/Agent not found/i)).toBeInTheDocument());
  });
});
