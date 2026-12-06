import { fireEvent, render, screen, waitFor } from "@testing-library/react";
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
      providersLoaded: true,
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
  setSchedule: vi.fn(),
  clearSchedule: vi.fn(),
  pauseSchedule: vi.fn(),
  resumeSchedule: vi.fn(),
  disableSchedule: vi.fn(),
  enableSchedule: vi.fn(),
  previewSchedule: vi.fn(async () => []),
  createRecordingReplay: vi.fn(),
  scheduleRecordingReplay: vi.fn(),
  loadAttempts: vi.fn(),
  loadDeliveries: vi.fn(),
  updateDelivery: vi.fn(),
  clearError: vi.fn(),
  initTaskEvents: vi.fn(async () => {}),
  deliveriesByTask: {},
};
vi.mock("../stores/taskStore", () => {
  const hook = (selector?: (s: typeof taskState) => unknown) =>
    selector ? selector(taskState) : taskState;
  hook.getState = () => taskState;
  return { useTaskStore: hook, resetTaskStore: vi.fn() };
});

vi.mock("../components/HumanRecordingsPanel", () => ({
  HumanRecordingsPanel: () => <div data-testid="recordings" />,
}));

const integrationState = {
  accounts: [],
  load: vi.fn(),
};
vi.mock("../stores/integrationStore", () => {
  const hook = (selector?: (s: typeof integrationState) => unknown) =>
    selector ? selector(integrationState) : integrationState;
  hook.getState = () => integrationState;
  return { useIntegrationStore: hook };
});

const recordingState = {
  recordings: [],
  loaded: true,
  load: vi.fn(),
};
vi.mock("../stores/humanRecordingStore", () => {
  const hook = (selector?: (s: typeof recordingState) => unknown) =>
    selector ? selector(recordingState) : recordingState;
  hook.getState = () => recordingState;
  return { useHumanRecordingStore: hook };
});

// Recording starts from Workflows itself: the button opens the floating
// recorder unscoped (it asks for a profile), never redirects to Profiles.
const overlayMock = { openFor: vi.fn() };
vi.mock("../stores/humanRecorderOverlayStore", () => ({
  useHumanRecorderOverlay: (selector?: (s: typeof overlayMock) => unknown) =>
    selector ? selector(overlayMock) : overlayMock,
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
    mock.state.providers = [];
    mock.state.running = [];
    (mock.state as unknown as { providersLoaded: boolean }).providersLoaded = true;
    (taskState as { tasks: unknown[] }).tasks = [];
    Object.values(mock.state).forEach((value) => {
      if (typeof value === "function") value.mockClear();
    });
    overlayMock.openFor.mockClear();
  });

  it("loads tasks on mount and shows the clean task tabs", async () => {
    renderPage();
    expect(screen.getByTestId("workflows-tabs")).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: /^Tasks/ })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByRole("tab", { name: /^Schedules/ })).toBeInTheDocument();
    expect(screen.queryByRole("tab", { name: /^Captured/ })).not.toBeInTheDocument();
    await waitFor(() => expect(mock.state.load).toHaveBeenCalled());
  });

  it("switches between tasks and schedules", () => {
    (taskState as { tasks: unknown[] }).tasks = [
      {
        id: "task_a",
        name: "Morning check",
        description: "",
        agentId: "agent_1",
        goal: "",
        instructions: "",
        priority: "normal",
        outputPolicy: "save_result",
        executionTarget: "recording",
        constraints: {},
        retry: { maxAttempts: 1, backoffMs: 5000 },
        dependsOn: [],
        status: "scheduled",
        version: 1,
        createdAtMs: 0,
        updatedAtMs: 0,
        schemaVersion: 1,
        schedule: {
          kind: "daily",
          timezone: "UTC",
          utcOffsetMinutes: 0,
          hour: 8,
          minute: 0,
          paused: false,
          nextRunAtMs: 1_700_000_000_000,
          triggerCount: 1,
          schemaVersion: 1,
        },
      },
    ];
    renderPage();
    expect(screen.getByTestId("tasks-panel")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("tab", { name: /^Schedules/ }));
    expect(screen.getByTestId("schedules-tab")).toBeInTheDocument();
    expect(screen.getByTestId("schedule-row-task_a")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("tab", { name: /^Tasks/ }));
    expect(screen.getByTestId("tasks-panel")).toBeInTheDocument();
    (taskState as { tasks: unknown[] }).tasks = [];
  });

  it("shows no agent section, cards, or jobs chrome", () => {
    mock.state.agents = [mock.agent];
    renderPage();
    expect(screen.queryByTestId("agents-section")).not.toBeInTheDocument();
    expect(screen.queryByTestId("agent-grid")).not.toBeInTheDocument();
    expect(screen.queryByTestId("agent-card")).not.toBeInTheDocument();
    expect(screen.queryByText(/No agents yet/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/jobs total/i)).not.toBeInTheDocument();
    expect(screen.getByTestId("new-task-link")).toBeInTheDocument();
  });

  it("new task goes to the Task Studio instead of opening the schedule dialog", () => {
    renderPage();
    fireEvent.click(screen.getByTestId("new-task-link"));
    expect(screen.queryByTestId("new-task-dialog")).not.toBeInTheDocument();
  });

  it("shows the tasks empty state instead of a stuck spinner", () => {
    renderPage();
    expect(screen.queryByText(/loading/i)).toBeNull();
    expect(screen.getByText(/no tasks yet/i)).toBeInTheDocument();
  });
});
