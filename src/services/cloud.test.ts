import { beforeEach, describe, expect, it, vi } from "vitest";

import type { TaskDefinition } from "../types";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  duplicateTask: vi.fn(),
  listTasks: vi.fn(),
  deleteTask: vi.fn(),
  activateTask: vi.fn(),
  pauseSchedule: vi.fn(),
  syncScheduleCalls: [] as string[],
  statusSchedules: [] as Array<{
    taskId: string;
    scheduleId: string;
    state: string;
    profileGroupId: string;
    taskName: string;
    runAtMs: number;
    recurrence: string;
    timezone: string;
  }>,
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("../stores/profileStore", () => ({
  useProfileStore: {
    getState: () => ({ profiles: [{ id: "profile_1" }] }),
  },
}));
vi.mock("./task", () => ({
  duplicateTask: mocks.duplicateTask,
  listTasks: mocks.listTasks,
  deleteTask: mocks.deleteTask,
  activateTask: mocks.activateTask,
  pauseSchedule: mocks.pauseSchedule,
}));

import {
  copyTaskToCloud,
  moveScheduleToCloudAndStart,
  startCloudScheduleOnServer,
} from "./cloud";

function task(overrides: Partial<TaskDefinition> = {}): TaskDefinition {
  return {
    id: "task_src",
    name: "Daily report",
    description: "",
    agentId: "agent_1",
    goal: "Report",
    instructions: "",
    priority: "normal",
    outputPolicy: "save_result",
    executionTarget: "desktop",
    constraints: {},
    retry: { maxAttempts: 1, backoffMs: 5000 },
    dependsOn: [],
    schedule: {
      kind: "daily",
      timezone: "Africa/Lagos",
      utcOffsetMinutes: 60,
      hour: 9,
      minute: 0,
      paused: false,
    } as never,
    status: "scheduled",
    version: 1,
    createdAtMs: 1,
    updatedAtMs: 1,
    schemaVersion: 3,
    ...overrides,
  } as TaskDefinition;
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.duplicateTask.mockReset();
  mocks.listTasks.mockReset();
  mocks.deleteTask.mockReset();
  mocks.activateTask.mockReset();
  mocks.pauseSchedule.mockReset();
  mocks.syncScheduleCalls = [];
  mocks.statusSchedules = [];
  mocks.listTasks.mockResolvedValue([]);
  mocks.pauseSchedule.mockResolvedValue({});

  mocks.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
    if (command === "cloud_status") {
      return {
        machines: [{ machineId: "m1", profileGroupId: "profile_1" }],
        schedules: mocks.statusSchedules,
        jobs: [],
      };
    }
    if (command === "cloud_sync_profile") return { bundleId: "b1", bytes: 1, keyMode: "escrow" };
    if (command === "cloud_sync_task_catalog") return 0;
    if (command === "cloud_sync_schedule") {
      const taskId = String(args?.taskId ?? "");
      mocks.syncScheduleCalls.push(taskId);
      mocks.statusSchedules = [
        {
          taskId,
          scheduleId: "cs_1",
          state: "queued",
          profileGroupId: "profile_1",
          taskName: "Daily report (Cloud)",
          runAtMs: 0,
          recurrence: "daily",
          timezone: "Africa/Lagos",
        },
      ];
      return undefined;
    }
    if (command === "cloud_schedule_action") return undefined;
    if (command === "cloud_run_now") return { jobId: "cj_1" };
    return undefined;
  });
});

describe("cloud copy orchestration", () => {
  it("copies a schedule into Cloud schedules only and switches the local schedule off", async () => {
    mocks.duplicateTask.mockResolvedValue(
      task({ id: "copy_1", name: "Daily report (Cloud)", executionTarget: "cloud" }),
    );

    const copy = await copyTaskToCloud(task(), "schedule");

    expect(copy.id).toBe("copy_1");
    expect(mocks.duplicateTask).toHaveBeenCalledWith("task_src", "cloud", true);
    expect(mocks.syncScheduleCalls).toEqual(["copy_1"]);
    expect(mocks.invoke).toHaveBeenCalledWith("cloud_schedule_action", {
      scheduleId: "cs_1",
      action: "pause",
    });
    expect(mocks.pauseSchedule).toHaveBeenCalledWith("task_src");
  });

  it("copies a task into Cloud tasks without a schedule", async () => {
    mocks.duplicateTask.mockResolvedValue(
      task({
        id: "copy_2",
        name: "Daily report (Cloud)",
        executionTarget: "cloud",
        schedule: null,
        status: "ready",
      }),
    );

    await copyTaskToCloud(task(), "task");

    expect(mocks.duplicateTask).toHaveBeenCalledWith("task_src", "cloud", false);
    expect(mocks.syncScheduleCalls).toEqual([]);
    expect(mocks.pauseSchedule).not.toHaveBeenCalled();
  });

  it("starts an unstarted schedule with resume + run now (PWA parity)", async () => {
    await startCloudScheduleOnServer("cs_1", "copy_1");

    expect(mocks.invoke).toHaveBeenCalledWith("cloud_schedule_action", {
      scheduleId: "cs_1",
      action: "resume",
    });
    expect(mocks.invoke).toHaveBeenCalledWith("cloud_run_now", {
      taskId: "copy_1",
      profileGroupId: "profile_1",
      workspaceId: "",
    });
  });

  it("moves and starts a schedule atomically before disabling the local one", async () => {
    mocks.duplicateTask.mockResolvedValue(
      task({ id: "copy_1", name: "Daily report (Cloud)", executionTarget: "cloud" }),
    );

    const copy = await moveScheduleToCloudAndStart(task());

    expect(copy.id).toBe("copy_1");
    expect(mocks.invoke).toHaveBeenCalledWith("cloud_schedule_action", {
      scheduleId: "cs_1",
      action: "resume",
    });
    expect(mocks.invoke).toHaveBeenCalledWith("cloud_run_now", {
      taskId: "copy_1",
      profileGroupId: "profile_1",
      workspaceId: "",
    });
    expect(mocks.pauseSchedule).toHaveBeenCalledWith("task_src");
  });

  it("removes a newly created cloud copy when the move cannot start", async () => {
    mocks.duplicateTask.mockResolvedValue(
      task({ id: "copy_1", name: "Daily report (Cloud)", executionTarget: "cloud" }),
    );
    mocks.invoke.mockImplementation(async (command: string) => {
      if (command === "cloud_status") {
        return { machines: [{ machineId: "m1", taskSchemaVersion: 4 }], schedules: [], jobs: [] };
      }
      if (command === "cloud_sync_schedule") return undefined;
      if (command === "cloud_sync_profile") return {};
      if (command === "cloud_sync_task_catalog") return 0;
      if (command === "cloud_task_delete") return undefined;
      return undefined;
    });

    await expect(moveScheduleToCloudAndStart(task())).rejects.toThrow(
      "Cloud did not create the schedule",
    );
    expect(mocks.invoke).toHaveBeenCalledWith("cloud_task_delete", { taskId: "copy_1" });
    expect(mocks.deleteTask).toHaveBeenCalledWith("copy_1");
    expect(mocks.pauseSchedule).not.toHaveBeenCalled();
  });
});
