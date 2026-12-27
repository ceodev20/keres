import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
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
  return render(
    <MemoryRouter>
      <TasksPanel agents={[mock.agent]} />
    </MemoryRouter>,
  );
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
    expect(screen.getByText(/your tasks and their latest run/i)).toBeInTheDocument();
  });

  it("hides the runner owner on replay rows", () => {
    mock.state.tasks = [mock.task({ id: "task_replay", executionTarget: "recording" })];
    renderPanel();
    const row = screen.getByTestId("task-row-task_replay");
    expect(within(row).getAllByText("Recorded task").length).toBeGreaterThan(0);
    expect(within(row).queryByText(/Research Assistant/i)).toBeNull();
  });

  it("shows when each task was created", () => {
    mock.state.tasks = [
      mock.task({ id: "task_time", createdAtMs: Date.UTC(2026, 8, 4, 10, 42) }),
      mock.task({ id: "task_unknown", createdAtMs: 0 }),
    ];
    renderPanel();
    const timed = screen.getByTestId("task-row-task_time");
    expect(within(timed).getByText(/Created /)).toBeInTheDocument();
    const unknown = screen.getByTestId("task-row-task_unknown");
    expect(within(unknown).getByText(/Creation time unavailable/)).toBeInTheDocument();
  });

  it("shows Live watch only on tasks with a watcher", () => {
    mock.state.tasks = [
      mock.task({ id: "task_plain" }),
      mock.task({
        id: "task_watch",
        watches: [
          {
            watcherId: "watch_1",
            profileId: "profile_1",
            pageUrl: "https://example.com/",
            target: { selector: "#feed" },
            event: "child_added",
            cooldownMs: 1500,
            alertIncludeText: true,
            health: { reloadAfterMinutes: 5, watchdogMinutes: 0 },
            attribute: "class",
            itemKeyAttribute: "href",
            openMode: "same_tab",
            itemSelector: null,
            listEdge: "any",
            ignoreScrollMs: 0,
          },
        ],
      }),
    ];
    render(
      <MemoryRouter>
        <TasksPanel agents={[mock.agent]} scope="all" />
      </MemoryRouter>,
    );
    expect(
      within(screen.getByTestId("task-row-task_watch")).getByTestId("task-watch-task_watch"),
    ).toBeInTheDocument();
    expect(
      within(screen.getByTestId("task-row-task_plain")).queryByTestId("task-watch-task_plain"),
    ).toBeNull();
  });

  it("filters by agent when filterAgentId is set", () => {
    mock.state.tasks = [
      mock.task({ id: "t1", agentId: "agent_1" }),
      mock.task({ id: "t2", agentId: "agent_2" }),
    ];
    render(
      <MemoryRouter>
        <TasksPanel agents={[mock.agent]} filterAgentId="agent_1" />
      </MemoryRouter>,
    );
    expect(screen.getByTestId("task-row-t1")).toBeInTheDocument();
    expect(screen.queryByTestId("task-row-t2")).toBeNull();
  });

  it("shows history-only controls: stop while active, delete when finished", () => {
    mock.state.tasks = [
      mock.task({ id: "task_run", status: "running" satisfies TaskStatus }),
      mock.task({ id: "task_done", status: "completed" satisfies TaskStatus }),
      mock.task({ id: "task_draft", status: "draft" satisfies TaskStatus }),
    ];
    renderPanel();
    expect(screen.getByTestId("task-row-task_run")).toBeInTheDocument();
    expect(screen.getByTestId("task-row-task_done")).toBeInTheDocument();
    expect(screen.getByTestId("task-row-task_draft")).toBeInTheDocument();

    const runRow = screen.getByTestId("task-row-task_run");
    expect(within(runRow).getByRole("button", { name: /^Stop$/i })).toBeInTheDocument();
    expect(within(runRow).queryByRole("button", { name: /Pause/i })).toBeNull();
    expect(within(runRow).queryByRole("button", { name: /Delete task/i })).toBeNull();
    for (const id of ["task_done", "task_draft"]) {
      const row = screen.getByTestId(`task-row-${id}`);
      expect(within(row).getByRole("button", { name: /Delete task/i })).toBeInTheDocument();
    }
    expect(screen.queryByRole("button", { name: /Run again/i })).toBeNull();
    expect(screen.queryByRole("button", { name: /Duplicate/i })).toBeNull();
    expect(screen.queryByRole("button", { name: /Copy to cloud/i })).toBeNull();
  });

  it("stops a running history row", async () => {
    mock.state.tasks = [mock.task({ id: "task_run", status: "running" })];
    renderPanel();
    fireEvent.click(
      within(screen.getByTestId("task-row-task_run")).getByRole("button", { name: /^Stop$/i }),
    );
    await waitFor(() => expect(mock.state.cancel).toHaveBeenCalledWith("task_run"));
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

  it("keeps scheduled and cloud tasks out of the local history", () => {
    mock.state.tasks = [
      mock.task({ id: "task_scheduled", status: "scheduled", schedule: {} as never }),
      mock.task({ id: "task_cloud", status: "completed", executionTarget: "cloud" }),
    ];
    renderPanel();
    expect(screen.queryByTestId("task-row-task_scheduled")).toBeNull();
    expect(screen.queryByTestId("task-row-task_cloud")).toBeNull();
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
