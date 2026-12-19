import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { NewTaskDialog } from "./NewTaskDialog";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import type { HumanRecording, TaskDefinition, WatchTrigger } from "../types";

const recording: HumanRecording = {
  schemaVersion: 1,
  recordingId: "rec_1",
  name: "Price check",
  profileId: "profile_1",
  engine: null,
  status: "ready",
  createdAtMs: 0,
  updatedAtMs: 0,
  durationMs: 1000,
  steps: [],
};

const agent = {
  id: "agent_1",
  name: "Runner",
  description: "",
  profileId: "profile_1",
  providerId: "anthropic",
  model: "m",
  approvalPolicy: { preset: "balanced" },
  permissionPreset: "browse_and_interact",
  createdAtMs: 0,
  updatedAtMs: 0,
};

const taskState = {
  error: null as string | null,
  createRecordingReplay: vi.fn(),
  scheduleRecordingReplay: vi.fn(),
  previewSchedule: vi.fn(async () => [] as number[]),
};

const watchState = {
  error: null as string | null,
  arm: vi.fn(async () => true),
};

const agentState = {
  agents: [agent],
  providers: [],
  load: vi.fn(),
  loadProviders: vi.fn(),
  create: vi.fn(),
};

const recordingState = {
  recordings: [recording],
  load: vi.fn(),
};

vi.mock("../stores/taskStore", () => {
  const hook = (selector?: (s: typeof taskState) => unknown) =>
    selector ? selector(taskState) : taskState;
  hook.getState = () => taskState;
  return { useTaskStore: hook };
});

vi.mock("../stores/agentStore", () => {
  const hook = (selector?: (s: typeof agentState) => unknown) =>
    selector ? selector(agentState) : agentState;
  hook.getState = () => agentState;
  return { useAgentStore: hook, resetAgentStore: vi.fn() };
});

vi.mock("../stores/humanRecordingStore", () => {
  const hook = (selector?: (s: typeof recordingState) => unknown) =>
    selector ? selector(recordingState) : recordingState;
  hook.getState = () => recordingState;
  return { useHumanRecordingStore: hook };
});

vi.mock("../stores/watchStore", () => {
  const hook = (selector?: (s: typeof watchState) => unknown) =>
    selector ? selector(watchState) : watchState;
  hook.getState = () => watchState;
  return { useWatchStore: hook };
});

function renderDialog(props?: { onCreated?: (id: string) => void; onRecordNew?: () => void }) {
  return render(
    <NewTaskDialog
      open
      onClose={() => undefined}
      onCreated={props?.onCreated ?? (() => undefined)}
      onRecordNew={props?.onRecordNew ?? (() => undefined)}
    />,
  );
}

const madeTask = (id: string): TaskDefinition =>
  ({
    id,
    name: "t",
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
    status: "ready",
    version: 1,
    createdAtMs: 0,
    updatedAtMs: 0,
    schemaVersion: 1,
  }) as TaskDefinition;

describe("NewTaskDialog", () => {
  beforeEach(() => {
    agentState.agents = [agent];
    agentState.providers = [];
    taskState.createRecordingReplay.mockReset().mockResolvedValue(madeTask("task_new"));
    taskState.scheduleRecordingReplay.mockReset().mockResolvedValue(madeTask("task_new"));
    watchState.error = null;
    watchState.arm.mockReset().mockResolvedValue(true);
    useHumanRecorderDraft.setState({
      watchDraft: null,
      watchDraftRecordingId: null,
      dynamicNextClick: false,
    });
  });

  it("needs a name and a recording before it can create", () => {
    renderDialog();
    expect(screen.getByTestId("new-task-save")).toBeDisabled();
    fireEvent.change(screen.getByTestId("new-task-name"), { target: { value: "Morning check" } });
    expect(screen.getByTestId("new-task-save")).toBeDisabled();
    fireEvent.change(screen.getByTestId("new-task-recording"), { target: { value: "rec_1" } });
    expect(screen.getByTestId("new-task-save")).toBeEnabled();
  });

  it("creates an unscheduled task that is ready to run", async () => {
    const onCreated = vi.fn();
    renderDialog({ onCreated });
    fireEvent.change(screen.getByTestId("new-task-name"), { target: { value: "Morning check" } });
    fireEvent.change(screen.getByTestId("new-task-recording"), { target: { value: "rec_1" } });
    fireEvent.click(screen.getByTestId("new-task-save"));
    await waitFor(() =>
      expect(taskState.createRecordingReplay).toHaveBeenCalledWith({
        name: "Morning check",
        agentId: "agent_1",
        recordingId: "rec_1",
      }),
    );
    expect(taskState.scheduleRecordingReplay).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText(/Show the task/i));
    expect(onCreated).toHaveBeenCalledWith("task_new");
  });

  it("creates a local replay task with no AI provider or agent", async () => {
    agentState.agents = [];
    agentState.providers = [];
    renderDialog();
    fireEvent.change(screen.getByTestId("new-task-name"), { target: { value: "Morning check" } });
    fireEvent.change(screen.getByTestId("new-task-recording"), { target: { value: "rec_1" } });
    expect(screen.getByTestId("new-task-save")).toBeEnabled();
    fireEvent.click(screen.getByTestId("new-task-save"));
    await waitFor(() =>
      expect(taskState.createRecordingReplay).toHaveBeenCalledWith(
        expect.objectContaining({ agentId: "local", recordingId: "rec_1" }),
      ),
    );
  });

  it("creates a scheduled task when a schedule is set", async () => {
    renderDialog();
    fireEvent.change(screen.getByTestId("new-task-name"), { target: { value: "Morning check" } });
    fireEvent.change(screen.getByTestId("new-task-recording"), { target: { value: "rec_1" } });
    fireEvent.click(screen.getByRole("switch", { name: "Run on a schedule" }));
    fireEvent.click(screen.getByTestId("new-task-save"));
    await waitFor(() => expect(taskState.scheduleRecordingReplay).toHaveBeenCalled());
    const call = taskState.scheduleRecordingReplay.mock.calls[0][0];
    expect(call.name).toBe("Morning check");
    expect(call.recordingId).toBe("rec_1");
    expect(call.schedule).toMatchObject({ kind: "daily" });
    expect(taskState.createRecordingReplay).not.toHaveBeenCalled();
  });

  it("carries the recorder watch into task creation and arms it", async () => {
    const watch: WatchTrigger = {
      watcherId: "watch_draft_1",
      profileId: "profile_1",
      pageUrl: "https://example.test/feed",
      target: { selector: "ul.feed" },
      event: "child_added",
      filter: null,
      cooldownMs: 1_500,
      alertIncludeText: true,
      health: { reloadAfterMinutes: 0, watchdogMinutes: 0 },
      attribute: "class",
      itemKeyAttribute: "href",
    };
    useHumanRecorderDraft.setState({
      watchDraft: watch,
      watchDraftRecordingId: "rec_1",
      dynamicNextClick: false,
    });
    renderDialog();
    fireEvent.change(screen.getByTestId("new-task-name"), { target: { value: "Morning check" } });
    fireEvent.change(screen.getByTestId("new-task-recording"), { target: { value: "rec_1" } });
    expect(await screen.findByTestId("new-task-watch")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("new-task-save"));
    await waitFor(() =>
      expect(taskState.createRecordingReplay).toHaveBeenCalledWith(
        expect.objectContaining({
          recordingId: "rec_1",
          watches: [
            expect.objectContaining({
              target: { selector: "ul.feed" },
              itemKeyAttribute: "href",
            }),
          ],
        }),
      ),
    );
    expect(watchState.arm).toHaveBeenCalledWith("task_new");
  });

  it("hands recording to the parent instead of closing silently", () => {
    const onRecordNew = vi.fn();
    renderDialog({ onRecordNew });
    fireEvent.click(screen.getByTestId("new-task-record"));
    expect(onRecordNew).toHaveBeenCalled();
  });
});
