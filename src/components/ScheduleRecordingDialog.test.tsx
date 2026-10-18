import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ScheduleRecordingDialog } from "./ScheduleRecordingDialog";
import type { AgentSummary, HumanRecording } from "../types";

const taskMock = vi.hoisted(() => ({
  state: {
    error: null as string | null,
    scheduleRecordingReplay: vi.fn(async () => ({ id: "task_1" })),
    previewSchedule: vi.fn(async () => [1_787_184_000_000]),
  },
}));

const agentMock = vi.hoisted(() => {
  const agent = (id: string, profileId: string): AgentSummary => ({
    id,
    name: `Agent ${id}`,
    description: "",
    profileId,
    providerId: "anthropic",
    model: "m",
    permissionPreset: "browse_and_interact",
    approvalPolicy: { preset: "balanced" },
    createdAtMs: 0,
    updatedAtMs: 0,
  });
  return {
    agents: [agent("agent_1", "profile_1"), agent("agent_9", "profile_9")],
    load: vi.fn(async () => {}),
    providers: [] as {
      providerId: string;
      configured: boolean;
      models: { id: string }[];
    }[],
    loadProviders: vi.fn(async () => {}),
    create: vi.fn(async (request: unknown) => {
      void request;
      return true;
    }),
  };
});

vi.mock("../stores/taskStore", () => {
  const hook = (selector?: (s: typeof taskMock.state) => unknown) =>
    selector ? selector(taskMock.state) : taskMock.state;
  hook.getState = () => taskMock.state;
  return { useTaskStore: hook };
});

vi.mock("../stores/agentStore", () => {
  const hook = (selector?: (s: typeof agentMock) => unknown) =>
    selector ? selector(agentMock) : agentMock;
  hook.getState = () => agentMock;
  return { useAgentStore: hook };
});

function recording(): HumanRecording {
  return {
    recordingId: "hrec_1",
    name: "Morning checkout",
    profileId: "profile_1",
    engine: "chromium",
    status: "completed",
    createdAtMs: 0,
    updatedAtMs: 0,
    durationMs: 60_000,
    steps: [
      { seq: 1, kind: "navigate", meta: {} },
      { seq: 2, kind: "click", meta: {} },
    ],
  } as unknown as HumanRecording;
}

describe("ScheduleRecordingDialog", () => {
  beforeEach(() => {
    Object.values(taskMock.state).forEach((value) => {
      if (typeof value === "function") value.mockClear();
    });
  });

  it("offers no runner picker — the profile's runner is used quietly", async () => {
    render(<ScheduleRecordingDialog recording={recording()} open onClose={() => {}} />);
    expect(screen.getByTestId("schedule-recording-hrec_1")).toBeInTheDocument();
    expect(screen.queryByText(/run as/i)).toBeNull();
    expect(screen.queryByText("Agent agent_1")).toBeNull();
    await waitFor(() => expect(taskMock.state.previewSchedule).toHaveBeenCalled());
    fireEvent.click(screen.getByText("Schedule replays"));
    await waitFor(() => expect(taskMock.state.scheduleRecordingReplay).toHaveBeenCalled());
    const calls = taskMock.state.scheduleRecordingReplay.mock.calls as unknown as [
      { agentId: string },
    ][];
    // agent_1 shares profile_1, so it owns the replay — never agent_9.
    expect(calls[0]![0]).toMatchObject({ agentId: "agent_1" });
  });

  it("sets up a quiet runner when no agent exists yet", async () => {
    agentMock.agents = [];
    agentMock.providers = [{ providerId: "openai", configured: true, models: [{ id: "m" }] }];
    let createdProfile: string | null = null;
    agentMock.create.mockImplementation(async (request: unknown) => {
      createdProfile = (request as { profileId: string }).profileId;
      agentMock.agents = [
        {
          id: "agent_auto",
          name: "Morning checkout runner",
          description: "",
          profileId: "profile_1",
          providerId: "openai",
          model: "m",
          permissionPreset: "browse_and_interact",
          approvalPolicy: { preset: "balanced" },
          createdAtMs: 0,
          updatedAtMs: 0,
        },
      ];
      return true;
    });
    try {
      render(<ScheduleRecordingDialog recording={recording()} open onClose={() => {}} />);
      expect(screen.queryByText(/run as/i)).toBeNull();
      await waitFor(() => expect(taskMock.state.previewSchedule).toHaveBeenCalled());
      fireEvent.click(screen.getByText("Schedule replays"));
      await waitFor(() => expect(agentMock.create).toHaveBeenCalled());
      expect(createdProfile).toBe("profile_1");
      await waitFor(() => expect(taskMock.state.scheduleRecordingReplay).toHaveBeenCalled());
    } finally {
      agentMock.agents = [
        {
          id: "agent_1",
          name: "Agent agent_1",
          description: "",
          profileId: "profile_1",
          providerId: "anthropic",
          model: "m",
          permissionPreset: "browse_and_interact",
          approvalPolicy: { preset: "balanced" },
          createdAtMs: 0,
          updatedAtMs: 0,
        },
        {
          id: "agent_9",
          name: "Agent agent_9",
          description: "",
          profileId: "profile_9",
          providerId: "anthropic",
          model: "m",
          permissionPreset: "browse_and_interact",
          approvalPolicy: { preset: "balanced" },
          createdAtMs: 0,
          updatedAtMs: 0,
        },
      ];
      agentMock.providers = [];
    }
  });

  it("creates and arms the replay task in one step", async () => {
    render(<ScheduleRecordingDialog recording={recording()} open onClose={() => {}} />);
    await waitFor(() => expect(taskMock.state.previewSchedule).toHaveBeenCalled());
    fireEvent.click(screen.getByText("Schedule replays"));
    await waitFor(() => expect(taskMock.state.scheduleRecordingReplay).toHaveBeenCalled());
    const calls = taskMock.state.scheduleRecordingReplay.mock.calls as unknown as [
      { name: string; agentId: string; recordingId: string; schedule: object },
    ][];
    expect(calls[0]![0]).toMatchObject({
      name: "Morning checkout",
      agentId: "agent_1",
      recordingId: "hrec_1",
    });
    // Success state tells the user where to watch the runs.
    await waitFor(() => expect(screen.getByText(/watch it under schedules/i)).toBeInTheDocument());
  });
});
