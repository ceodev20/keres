import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Agents } from "./Agents";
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
      providerBusyId: null as string | null,
      load: vi.fn(),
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

// Stage 23: the coupled Tasks tab lives inside this page; keep it inert here.
const taskState = {
  tasks: [],
  loading: false,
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

vi.mock("../components/RecordingsPanel", () => ({
  RecordingsPanel: () => <div data-testid="recordings" />,
}));

function renderPage() {
  return render(
    <MemoryRouter initialEntries={["/agents"]}>
      <Agents />
    </MemoryRouter>,
  );
}

describe("Agents", () => {
  beforeEach(() => {
    mock.state.agents = [];
    mock.state.running = [];
    Object.values(mock.state).forEach((value) => {
      if (typeof value === "function") value.mockClear();
    });
  });

  it("shows the empty state and loads agents on mount", async () => {
    renderPage();
    expect(screen.getByText(/No agents yet/i)).toBeInTheDocument();
    await waitFor(() => expect(mock.state.load).toHaveBeenCalled());
    expect(mock.state.initAgentEvents).toHaveBeenCalled();
  });

  it("renders agent cards with provider, model and preset", async () => {
    mock.state.agents = [mock.agent];
    renderPage();
    const grid = await screen.findByTestId("agent-grid");
    expect(within(grid).getByTestId("agent-card")).toBeInTheDocument();
    expect(screen.getByText("Price watcher")).toBeInTheDocument();
    expect(screen.getByText("claude-sonnet-4-5")).toBeInTheDocument();
    expect(screen.getByText(/Observe only/i)).toBeInTheDocument();
    expect(screen.getByText(/Idle/i)).toBeInTheDocument();
  });

  it("marks a running agent", () => {
    mock.state.agents = [mock.agent];
    mock.state.running = [
      {
        executionId: "exec_1",
        agentId: "agent_1",
        status: "running",
        phase: "running",
      },
    ];
    renderPage();
    expect(screen.getByText(/Running/i)).toBeInTheDocument();
    const remove = screen.getByRole("button", { name: /Delete Price watcher/i });
    expect(remove).toBeDisabled();
  });

  it("points at recording instead of agent creation", async () => {
    renderPage();
    // No creation surface remains on this page: the way forward is Record.
    expect(screen.queryByTestId("open-agent-wizard")).not.toBeInTheDocument();
    expect(screen.getByTestId("record-workflow-link")).toBeInTheDocument();
    expect(await screen.findByText(/record one above/i)).toBeInTheDocument();
  });

  it("add provider opens the full provider list instead of deep-linking", async () => {
    mock.state.agents = [mock.agent];
    (mock.state.providers as import("../types").AdapterStatus[]) = [
      {
        providerId: "google",
        displayName: "Google Gemini",
        streaming: false,
        configured: true,
        models: [],
        error: null,
      },
    ];
    renderPage();
    fireEvent.click(screen.getByTestId("add-provider"));
    // The chooser (list of all providers) is shown, not Gemini's key form.
    expect(await screen.findByTestId("provider-grid")).toBeInTheDocument();
    expect(screen.getByTestId("provider-choice-google")).toBeInTheDocument();
    expect(screen.getByTestId("provider-choice-deepseek")).toBeInTheDocument();
    expect(screen.queryByTestId("connect-key-google")).not.toBeInTheDocument();
  });
});
