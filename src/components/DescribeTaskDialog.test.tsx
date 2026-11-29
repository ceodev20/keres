import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { DescribeTaskDialog } from "./DescribeTaskDialog";

const mocks = vi.hoisted(() => ({
  providers: [
    { providerId: "openai", displayName: "OpenAI", configured: true, error: null, models: [] },
  ] as Array<Record<string, unknown>>,
  profiles: [{ id: "p1", name: "Client A" }],
  activity: [] as Array<{ id: string; executionId: string; atMs: number; message: string }>,
  runAgent: vi.fn(),
  runningExecutions: vi.fn(),
  getExecution: vi.fn(),
  cancelAgent: vi.fn(),
  listRecordings: vi.fn(),
  createTask: vi.fn(),
  activateTask: vi.fn(),
  resolveAgentForProfile: vi.fn(),
  ensureWorkflow: vi.fn(),
  taskLoad: vi.fn(),
}));

vi.mock("../stores/agentStore", () => {
  const loadProviders = vi.fn();
  const initAgentEvents = vi.fn();
  const loadApprovals = vi.fn();
  const decideApproval = vi.fn();
  const state = () => ({
    providers: mocks.providers,
    providersLoaded: true,
    activity: mocks.activity,
    loadProviders,
    initAgentEvents,
    approvals: [],
    loadApprovals,
    decideApproval,
  });
  const hook = (selector: (value: ReturnType<typeof state>) => unknown) => selector(state());
  hook.getState = state;
  return { useAgentStore: hook };
});

vi.mock("../stores/profileStore", () => {
  const state = { profiles: mocks.profiles, load: vi.fn() };
  const hook = (selector: (value: typeof state) => unknown) => selector(state);
  hook.getState = () => state;
  return { useProfileStore: hook };
});

vi.mock("../stores/taskStore", () => ({
  useTaskStore: { getState: () => ({ load: mocks.taskLoad }) },
}));

vi.mock("../services/agent", () => ({
  runAgent: mocks.runAgent,
  runningExecutions: mocks.runningExecutions,
  getExecution: mocks.getExecution,
  cancelAgent: mocks.cancelAgent,
}));

vi.mock("../services/recording", () => ({
  listRecordings: mocks.listRecordings,
}));

vi.mock("../services/recordingTask", () => ({
  resolveAgentForProfile: mocks.resolveAgentForProfile,
}));

vi.mock("../services/task", () => ({
  createTask: mocks.createTask,
  activateTask: mocks.activateTask,
}));

vi.mock("../services/workflow", () => ({
  ensureWorkflow: mocks.ensureWorkflow,
}));

function recording() {
  return {
    schemaVersion: 1,
    recordingId: "rec_1",
    sourceExecutionId: "exec_1",
    agentId: "agent_1",
    agentName: "Keres",
    profileId: "p1",
    goal: "Download the invoice",
    status: "completed",
    recordedAtMs: 1,
    startedAtMs: 1,
    finishedAtMs: 2,
    durationMs: 1,
    steps: [
      { seq: 1, tool: "navigate", status: "completed", durationMs: 10 },
      { seq: 2, tool: "click", status: "completed", durationMs: 10 },
    ],
  };
}

function execution() {
  return {
    executionId: "exec_1",
    agentId: "agent_1",
    status: "completed",
    failure: null,
    usage: {},
  };
}

beforeEach(() => {
  vi.resetAllMocks();
  mocks.providers = [
    { providerId: "openai", displayName: "OpenAI", configured: true, error: null, models: [] },
  ];
  mocks.runAgent.mockResolvedValue({ executionId: "exec_1" });
  mocks.runningExecutions.mockResolvedValueOnce([{ executionId: "exec_1" }]).mockResolvedValue([]);
  mocks.getExecution.mockResolvedValue(execution());
  mocks.listRecordings.mockResolvedValue([recording()]);
  mocks.cancelAgent.mockResolvedValue(undefined);
  mocks.resolveAgentForProfile.mockResolvedValue("agent_1");
  mocks.createTask.mockResolvedValue({ id: "task_1", name: "Invoice task" });
  mocks.activateTask.mockResolvedValue({});
  mocks.ensureWorkflow.mockResolvedValue({ workflowId: "rec_1" });
  mocks.taskLoad.mockResolvedValue(undefined);
});

function renderDialog(onCreated = vi.fn()) {
  return render(
    <DescribeTaskDialog open onClose={() => undefined} onCreated={onCreated} pollMs={5} />,
  );
}

describe("DescribeTaskDialog", () => {
  it("runs the agent once and saves the captured steps as a replay task", async () => {
    const created = vi.fn();
    renderDialog(created);

    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Download the invoice and email it" },
    });
    fireEvent.click(screen.getByTestId("describe-start"));

    const save = await screen.findByTestId("describe-save");
    expect(screen.getByText(/2 captured steps/i)).toBeInTheDocument();
    fireEvent.click(save);

    await waitFor(() =>
      expect(mocks.createTask).toHaveBeenCalledWith(
        expect.objectContaining({
          executionTarget: "recording",
          recordingId: "rec_1",
          agentId: "agent_1",
        }),
      ),
    );
    expect(mocks.activateTask).toHaveBeenCalledWith("task_1");
    expect(created).toHaveBeenCalled();
  });

  it("fills the prompt from a template", () => {
    renderDialog();
    fireEvent.click(screen.getByTestId("describe-template-collect-list"));
    expect((screen.getByTestId("describe-prompt") as HTMLTextAreaElement).value).toContain(
      "collect every item",
    );
  });

  it("blocks Start when no AI provider is connected", async () => {
    mocks.providers = [];
    renderDialog();

    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Do something" },
    });
    expect(screen.getByTestId("describe-start")).toBeDisabled();
    expect(screen.getByText(/No AI provider is connected/i)).toBeInTheDocument();
  });

  it("shows the failure and never offers Save when the run fails", async () => {
    mocks.getExecution.mockResolvedValue({
      executionId: "exec_1",
      status: "failed",
      failure: { category: "model", code: "X", message: "The model failed." },
      usage: {},
    });
    renderDialog();

    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Do something" },
    });
    fireEvent.click(screen.getByTestId("describe-start"));

    expect(await screen.findByTestId("describe-try-again")).toBeInTheDocument();
    expect(screen.getByText("The model failed.")).toBeInTheDocument();
    expect(screen.queryByTestId("describe-save")).not.toBeInTheDocument();
  });
});
