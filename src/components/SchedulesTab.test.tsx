import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SchedulesTab } from "./SchedulesTab";
import type { TaskDefinition } from "../types";

const mock = vi.hoisted(() => {
  const task = (overrides: Partial<TaskDefinition> & { id: string }): TaskDefinition => ({
    name: "Morning check",
    description: "",
    agentId: "agent_1",
    goal: "Check things",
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
    ...overrides,
  });
  return {
    task,
    state: {
      tasks: [] as TaskDefinition[],
      busyId: null as string | null,
      error: null as string | null,
      run: vi.fn(async () => true),
      pauseSchedule: vi.fn(),
      resumeSchedule: vi.fn(),
      enableSchedule: vi.fn(),
      setSchedule: vi.fn(async () => true),
      clearError: vi.fn(),
    },
  };
});

vi.mock("../stores/taskStore", () => {
  const hook = (selector?: (s: typeof mock.state) => unknown) =>
    selector ? selector(mock.state) : mock.state;
  hook.getState = () => mock.state;
  return { useTaskStore: hook };
});

function daily(id: string, paused = false): TaskDefinition {
  return mock.task({
    id,
    schedule: {
      kind: "daily",
      timezone: "UTC",
      utcOffsetMinutes: 0,
      hour: 8,
      minute: 0,
      paused,
      nextRunAtMs: 1_700_000_000_000,
      triggerCount: 3,
      schemaVersion: 1,
    },
  });
}

describe("SchedulesTab", () => {
  beforeEach(() => {
    mock.state.tasks = [];
    mock.state.busyId = null;
    mock.state.run.mockClear();
    mock.state.pauseSchedule.mockClear();
    mock.state.resumeSchedule.mockClear();
  });

  it("shows only tasks that run on a schedule", () => {
    mock.state.tasks = [
      daily("task_scheduled"),
      mock.task({ id: "task_manual", status: "ready", schedule: null }),
    ];
    render(<SchedulesTab onNewTask={() => undefined} />);
    expect(screen.getByTestId("schedule-row-task_scheduled")).toBeInTheDocument();
    expect(screen.queryByTestId("schedule-row-task_manual")).not.toBeInTheDocument();
    expect(screen.getByText(/Every day at 08:00/)).toBeInTheDocument();
  });

  it("switches a schedule off and back on", () => {
    mock.state.tasks = [daily("task_a")];
    const { rerender } = render(<SchedulesTab onNewTask={() => undefined} />);
    fireEvent.click(screen.getByTestId("schedule-toggle-task_a"));
    expect(mock.state.pauseSchedule).toHaveBeenCalledWith("task_a");

    mock.state.tasks = [daily("task_a", true)];
    rerender(<SchedulesTab onNewTask={() => undefined} />);
    expect(screen.getByText("Off")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("schedule-toggle-task_a"));
    expect(mock.state.resumeSchedule).toHaveBeenCalledWith("task_a");
  });

  it("runs a schedule now", () => {
    mock.state.tasks = [daily("task_a")];
    render(<SchedulesTab onNewTask={() => undefined} />);
    fireEvent.click(screen.getByTestId("schedule-run-task_a"));
    expect(mock.state.run).toHaveBeenCalledWith("task_a");
  });

  it("edits the schedule inline without leaving the tab", () => {
    mock.state.tasks = [daily("task_a")];
    render(<SchedulesTab onNewTask={() => undefined} />);
    // Closed by default; opens in place, never jumps tabs.
    expect(screen.queryByTestId("schedule-dialog-task_a")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("schedule-edit-task_a"));
    expect(screen.getByTestId("schedule-dialog-task_a")).toBeInTheDocument();
    fireEvent.click(screen.getByText("Cancel"));
    expect(screen.queryByTestId("schedule-dialog-task_a")).not.toBeInTheDocument();
  });

  it("offers task creation in place when no schedule exists yet", () => {
    const onNewTask = vi.fn();
    render(<SchedulesTab onNewTask={onNewTask} />);
    expect(screen.getByText(/No scheduled tasks yet/i)).toBeInTheDocument();
    fireEvent.click(screen.getByText(/New scheduled task/i));
    expect(onNewTask).toHaveBeenCalled();
  });
});
