import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ScheduleEditor } from "./ScheduleEditor";
import type { TaskDefinition, TaskSchedule } from "../types";

const mock = vi.hoisted(() => ({
  state: {
    busyId: null as string | null,
    error: null as string | null,
    clearError: vi.fn(),
    setSchedule: vi.fn(async () => true),
    pauseSchedule: vi.fn(async () => true),
    resumeSchedule: vi.fn(async () => true),
    disableSchedule: vi.fn(async () => true),
    enableSchedule: vi.fn(async () => true),
    clearSchedule: vi.fn(async () => true),
    previewSchedule: vi.fn(async () => [1_787_184_000_000, 1_787_270_400_000]),
  },
}));

vi.mock("../stores/taskStore", () => {
  const hook = (selector?: (s: typeof mock.state) => unknown) =>
    selector ? selector(mock.state) : mock.state;
  hook.getState = () => mock.state;
  return { useTaskStore: hook };
});

function taskWithoutSchedule(): TaskDefinition {
  return {
    id: "task_a",
    name: "Morning check",
    description: "",
    agentId: "agent_1",
    goal: "Check messages",
    instructions: "",
    priority: "normal",
    outputPolicy: "save_result",
    executionTarget: "auto",
    constraints: {},
    retry: { maxAttempts: 1, backoffMs: 5000 },
    dependsOn: [],
    schedule: null,
    status: "ready",
    version: 1,
    createdAtMs: 0,
    updatedAtMs: 0,
    schemaVersion: 2,
  };
}

function dailySchedule(): TaskSchedule {
  return {
    kind: "daily",
    timezone: "Africa/Lagos",
    utcOffsetMinutes: 60,
    hour: 9,
    minute: 0,
    paused: false,
    nextRunAtMs: 1_787_270_400_000,
    triggerCount: 0,
    schemaVersion: 1,
  };
}

describe("ScheduleEditor", () => {
  beforeEach(() => {
    mock.state.error = null;
    Object.values(mock.state).forEach((value) => {
      if (typeof value === "function") value.mockClear();
    });
  });

  it("shows a single Schedule button instead of the full form", () => {
    render(<ScheduleEditor task={taskWithoutSchedule()} />);
    expect(screen.getByTestId("schedule-open-task_a")).toBeInTheDocument();
    // The preset form stays hidden until asked for — no configuration noise.
    expect(screen.queryByTestId("schedule-form-task_a")).toBeNull();
  });

  it("expands presets (never cron) and previews upcoming runs", async () => {
    render(<ScheduleEditor task={taskWithoutSchedule()} />);
    fireEvent.click(screen.getByTestId("schedule-open-task_a"));
    expect(screen.getByTestId("schedule-form-task_a")).toBeInTheDocument();
    expect(screen.getByText("Every day")).toBeInTheDocument();
    expect(screen.getByText("Every weekday")).toBeInTheDocument();
    expect(screen.queryByPlaceholderText(/0 9 \* \* \*/i)).toBeNull();
    await waitFor(() => expect(mock.state.previewSchedule).toHaveBeenCalled());
  });

  it("saves a schedule through the store and collapses", async () => {
    render(<ScheduleEditor task={taskWithoutSchedule()} />);
    fireEvent.click(screen.getByTestId("schedule-open-task_a"));
    fireEvent.click(screen.getByTestId("schedule-save-task_a"));
    await waitFor(() => expect(mock.state.setSchedule).toHaveBeenCalled());
    const calls = mock.state.setSchedule.mock.calls as unknown as [string, object][];
    expect(calls[0]![0]).toBe("task_a");
    await waitFor(() => expect(screen.queryByTestId("schedule-form-task_a")).toBeNull());
  });

  it("summarizes an active schedule with icon actions", () => {
    const task = {
      ...taskWithoutSchedule(),
      status: "scheduled" as const,
      schedule: dailySchedule(),
    };
    render(<ScheduleEditor task={task} />);
    expect(screen.getByTestId("schedule-task_a")).toHaveTextContent(/every day/i);
    // No heavy form on sight — one line plus quiet icon buttons.
    expect(screen.queryByTestId("schedule-form-task_a")).toBeNull();

    fireEvent.click(screen.getByTestId("schedule-pause-task_a"));
    expect(mock.state.pauseSchedule).toHaveBeenCalledWith("task_a");
    fireEvent.click(screen.getByTestId("schedule-disable-task_a"));
    expect(mock.state.disableSchedule).toHaveBeenCalledWith("task_a");
  });

  it("offers resume for paused schedules and switch-on for disabled ones", () => {
    const paused = {
      ...taskWithoutSchedule(),
      status: "scheduled" as const,
      schedule: { ...dailySchedule(), paused: true },
    };
    const { rerender } = render(<ScheduleEditor task={paused} />);
    fireEvent.click(screen.getByTestId("schedule-resume-task_a"));
    expect(mock.state.resumeSchedule).toHaveBeenCalledWith("task_a");

    const disabled = {
      ...taskWithoutSchedule(),
      status: "disabled" as const,
      schedule: dailySchedule(),
    };
    rerender(<ScheduleEditor task={disabled} />);
    fireEvent.click(screen.getByTestId("schedule-enable-task_a"));
    expect(mock.state.enableSchedule).toHaveBeenCalledWith("task_a");
  });

  it("opens the picker prefilled when changing a schedule", () => {
    const task = {
      ...taskWithoutSchedule(),
      status: "scheduled" as const,
      schedule: dailySchedule(),
    };
    render(<ScheduleEditor task={task} />);
    fireEvent.click(screen.getByTestId("schedule-change-task_a"));
    expect(screen.getByTestId("schedule-dialog-task_a")).toBeInTheDocument();
    expect(screen.getByTestId("schedule-form-task_a")).toBeInTheDocument();
  });

  it("read-only summary in compact rows", () => {
    const task = {
      ...taskWithoutSchedule(),
      status: "scheduled" as const,
      schedule: dailySchedule(),
    };
    render(<ScheduleEditor task={task} allowEdit={false} />);
    expect(screen.getByTestId("schedule-task_a")).toHaveTextContent(/every day/i);
    expect(screen.queryByTestId("schedule-pause-task_a")).toBeNull();
  });

  it("labels terminal tasks Schedule again and blocks running tasks", () => {
    const completed = {
      ...taskWithoutSchedule(),
      status: "completed" as const,
    };
    const { rerender } = render(<ScheduleEditor task={completed} />);
    expect(screen.getByTestId("schedule-open-task_a")).toHaveTextContent(/schedule again/i);

    const running = {
      ...taskWithoutSchedule(),
      status: "running" as const,
    };
    rerender(<ScheduleEditor task={running} />);
    expect(screen.getByTestId("schedule-open-task_a")).toBeDisabled();
  });

  it("keeps the dialog open and shows the error when saving fails", async () => {
    mock.state.error = "stop the task before scheduling it";
    mock.state.setSchedule.mockResolvedValueOnce(false);
    render(<ScheduleEditor task={taskWithoutSchedule()} />);
    fireEvent.click(screen.getByTestId("schedule-open-task_a"));
    fireEvent.click(screen.getByTestId("schedule-save-task_a"));
    await waitFor(() => expect(mock.state.setSchedule).toHaveBeenCalled());
    expect(screen.getByTestId("schedule-dialog-task_a")).toBeInTheDocument();
    expect(screen.getByTestId("schedule-error-task_a")).toHaveTextContent(
      "stop the task before scheduling it",
    );
  });

  it("offers Schedule again on an ended schedule", () => {
    const task = {
      ...taskWithoutSchedule(),
      status: "expired" as const,
      schedule: dailySchedule(),
    };
    render(<ScheduleEditor task={task} />);
    expect(screen.getByTestId("schedule-task_a")).toHaveTextContent(/ended/i);
    fireEvent.click(screen.getByTestId("schedule-again-task_a"));
    expect(screen.getByTestId("schedule-dialog-task_a")).toBeInTheDocument();
  });
});
