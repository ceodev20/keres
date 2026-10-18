import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { TasksPanel } from "./TasksPanel";
import type {
  AgentSummary,
  AttemptRecord,
  DeliveryRecord,
  TaskDefinition,
  TaskStatus,
} from "../types";

const mock = vi.hoisted(() => {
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
  const task = (overrides: Partial<TaskDefinition> & { id: string }): TaskDefinition => ({
    name: "Find headlines",
    description: "",
    agentId: "agent_1",
    goal: "Collect ten headlines",
    instructions: "",
    priority: "normal",
    outputPolicy: "save_result",
    executionTarget: "auto",
    constraints: {},
    retry: { maxAttempts: 1, backoffMs: 5000 },
    dependsOn: [],
    status: "ready",
    version: 1,
    createdAtMs: 0,
    updatedAtMs: 0,
    schemaVersion: 1,
    ...overrides,
  });
  const attempt = (n: number, overrides: Partial<AttemptRecord> = {}): AttemptRecord => ({
    attemptId: `att_${n}`,
    taskId: "task_a",
    taskVersion: 1,
    attemptNumber: n,
    agentId: "agent_1",
    prompt: "p",
    status: "completed",
    queuedAtMs: 0,
    resultSummary: `${n} of 10 headlines found`,
    ...overrides,
  });
  return {
    agent,
    task,
    attempt,
    state: {
      tasks: [] as TaskDefinition[],
      loading: false,
      loaded: true,
      busyId: null as string | null,
      error: null as string | null,
      attemptsByTask: {} as Record<string, AttemptRecord[]>,
      attemptsLoadingId: null as string | null,
      deliveriesByTask: {} as Record<string, DeliveryRecord[]>,
      load: vi.fn(),
      create: vi.fn(),
      remove: vi.fn(async () => true),
      run: vi.fn(),
      rearm: vi.fn(),
      cancel: vi.fn(),
      pause: vi.fn(),
      resume: vi.fn(),
      duplicate: vi.fn(async () => true),
      setSchedule: vi.fn(),
      clearSchedule: vi.fn(),
      pauseSchedule: vi.fn(),
      resumeSchedule: vi.fn(),
      disableSchedule: vi.fn(),
      enableSchedule: vi.fn(),
      previewSchedule: vi.fn(async () => []),
      loadAttempts: vi.fn(),
      loadDeliveries: vi.fn(),
      updateDelivery: vi.fn(async () => true),
      clearError: vi.fn(),
      initTaskEvents: vi.fn(async () => {}),
    },
  };
});

vi.mock("../stores/taskStore", () => {
  const hook = (selector?: (s: typeof mock.state) => unknown) =>
    selector ? selector(mock.state) : mock.state;
  hook.getState = () => mock.state;
  return { useTaskStore: hook, resetTaskStore: vi.fn() };
});

function renderPanel() {
  return render(<TasksPanel agents={[mock.agent]} />);
}

describe("TasksPanel", () => {
  beforeEach(() => {
    mock.state.tasks = [];
    mock.state.attemptsByTask = {};
    (mock.state as unknown as { loaded: boolean }).loaded = true;
    Object.values(mock.state).forEach((value) => {
      if (typeof value === "function") value.mockClear();
    });
  });

  it("loads tasks and event pump on mount", async () => {
    renderPanel();
    await waitFor(() => expect(mock.state.load).toHaveBeenCalled());
    expect(mock.state.initTaskEvents).toHaveBeenCalled();
  });

  it("is history-only: no duplicate prompt, creation lives on the recording", () => {
    renderPanel();
    expect(screen.queryByTestId("task-create-goal")).toBeNull();
    expect(screen.queryByTestId("task-run-now")).toBeNull();
    expect(screen.getByText(/every task lands here/i)).toBeInTheDocument();
  });

  it("hides the runner owner on replay rows", () => {
    mock.state.tasks = [mock.task({ id: "task_replay", executionTarget: "recording" })];
    renderPanel();
    const row = screen.getByTestId("task-row-task_replay");
    expect(within(row).getByText("Recorded replay")).toBeInTheDocument();
    expect(within(row).queryByText(/Research Assistant/i)).toBeNull();
  });

  it("filters by agent when filterAgentId is set", () => {
    mock.state.tasks = [
      mock.task({ id: "t1", agentId: "agent_1" }),
      mock.task({ id: "t2", agentId: "agent_2" }),
    ];
    render(<TasksPanel agents={[mock.agent]} filterAgentId="agent_1" />);
    expect(screen.getByTestId("task-row-t1")).toBeInTheDocument();
    expect(screen.queryByTestId("task-row-t2")).toBeNull();
  });

  it("groups running and finished tasks and offers status-appropriate actions", () => {
    mock.state.tasks = [
      mock.task({ id: "task_run", status: "running" satisfies TaskStatus }),
      mock.task({ id: "task_done", status: "completed" satisfies TaskStatus }),
      mock.task({ id: "task_draft", status: "draft" satisfies TaskStatus }),
    ];
    renderPanel();
    expect(screen.getByTestId("task-row-task_run")).toBeInTheDocument();
    expect(screen.getByTestId("task-row-task_done")).toBeInTheDocument();
    expect(screen.getByTestId("task-row-task_draft")).toBeInTheDocument();

    expect(screen.getByRole("button", { name: /Pause/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Cancel$/i })).toBeInTheDocument();
    const doneRow = screen.getByTestId("task-row-task_done");
    expect(within(doneRow).getByRole("button", { name: /Delete task/i })).toBeInTheDocument();
    const draftRow = screen.getByTestId("task-row-task_draft");
    expect(within(draftRow).getByRole("button", { name: /Delete task/i })).toBeInTheDocument();
    const runRow = screen.getByTestId("task-row-task_run");
    expect(within(runRow).queryByRole("button", { name: /Delete task/i })).toBeNull();
  });

  it("wires the row actions to store commands", async () => {
    mock.state.tasks = [
      mock.task({ id: "task_run", status: "paused" }),
      mock.task({ id: "task_done", status: "failed" }),
    ];
    renderPanel();
    fireEvent.click(screen.getByRole("button", { name: /Resume/i }));
    await waitFor(() => expect(mock.state.resume).toHaveBeenCalledWith("task_run"));
    const runAgainButtons = screen.getAllByRole("button", { name: /Run again/i });
    fireEvent.click(runAgainButtons[runAgainButtons.length - 1]);
    await waitFor(() => expect(mock.state.run).toHaveBeenCalledWith("task_done"));
  });

  it("deletes through the confirm dialog", async () => {
    mock.state.tasks = [mock.task({ id: "task_gone", status: "draft" })];
    renderPanel();
    fireEvent.click(
      within(screen.getByTestId("task-row-task_gone")).getByRole("button", {
        name: /Delete task/i,
      }),
    );
    // The dialog's confirm is the second "Delete task" button on screen.
    const confirms = screen.getAllByRole("button", { name: "Delete task" });
    fireEvent.click(confirms[confirms.length - 1]);
    await waitFor(() => expect(mock.state.remove).toHaveBeenCalledWith("task_gone"));
  });

  it("copies through the duplicate action", async () => {
    mock.state.tasks = [mock.task({ id: "task_src", status: "scheduled" })];
    renderPanel();
    fireEvent.click(
      within(screen.getByTestId("task-row-task_src")).getByRole("button", { name: /Duplicate/i }),
    );
    await waitFor(() => expect(mock.state.duplicate).toHaveBeenCalledWith("task_src"));
  });

  it("expands attempt history with summaries and errors", async () => {
    mock.state.tasks = [mock.task({ id: "task_a", status: "failed" })];
    mock.state.attemptsByTask = {
      task_a: [
        mock.attempt(2, {
          status: "failed",
          resultSummary: undefined,
          error: {
            category: "network_error",
            code: "PROVIDER_TIMEOUT",
            message: "provider timed out",
          },
        }),
        mock.attempt(1),
      ],
    };
    renderPanel();
    fireEvent.click(screen.getByTestId("task-history-toggle-task_a"));
    expect(await screen.findByTestId("task-attempt-2")).toBeInTheDocument();
    expect(screen.getByText(/Attempt 1 · completed/)).toBeInTheDocument();
    expect(screen.getByText(/1 of 10 headlines found/)).toBeInTheDocument();
    expect(screen.getByText(/provider timed out/)).toBeInTheDocument();
  });

  it("shows the empty state when nothing exists", () => {
    renderPanel();
    expect(screen.getByText(/No tasks yet/i)).toBeInTheDocument();
  });

  it("never shows a stuck spinner for an empty list after the first fetch", () => {
    mock.state.tasks = [];
    renderPanel();
    expect(screen.queryByText(/loading/i)).toBeNull();
    expect(screen.getByText(/No tasks yet/i)).toBeInTheDocument();
  });

  it("shows the spinner only before the first fetch settles", () => {
    (mock.state as unknown as { loaded: boolean }).loaded = false;
    renderPanel();
    expect(screen.getByText(/loading tasks/i)).toBeInTheDocument();
  });

  it("expands the per-attempt run log for scheduled replays", () => {
    mock.state.tasks = [
      mock.task({
        id: "task_log",
        status: "completed" satisfies TaskStatus,
        executionTarget: "recording",
      }),
    ];
    mock.state.attemptsByTask = {
      task_log: [
        mock.attempt(1, {
          status: "completed",
          resultSummary: "replay completed 2/2 steps",
          runLog: ["Step 1/2: Setting a value", "Step 2/2: Checking a condition"],
        }),
      ],
    };
    renderPanel();
    fireEvent.click(screen.getByTestId("task-history-toggle-task_log"));
    expect(screen.getByTestId("task-runlog-1")).toBeInTheDocument();
    expect(screen.getByText(/Run log · 2 lines/i)).toBeInTheDocument();
    expect(screen.getByText("Step 1/2: Setting a value")).toBeInTheDocument();
  });
});
