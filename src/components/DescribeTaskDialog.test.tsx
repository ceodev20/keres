import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { DescribeTaskDialog } from "./DescribeTaskDialog";

const mocks = vi.hoisted(() => ({
  providers: [
    { providerId: "openai", displayName: "OpenAI", configured: true, error: null, models: [] },
  ] as Array<Record<string, unknown>>,
  profiles: [{ id: "p1", name: "Client A" }],
  resolveAgentRouteForProfile: vi.fn(),
  resolveAgentRoutePreview: vi.fn(),
  navigate: vi.fn(),
  importWorkflow: vi.fn(),
  planWorkflow: vi.fn(),
  saveWorkflow: vi.fn(),
  subscribeWorkflowPlanProgress: vi.fn(async () => () => undefined),
  createWorkflowTask: vi.fn(),
  taskLoad: vi.fn(),
}));

vi.mock("../stores/agentStore", () => {
  const loadProviders = vi.fn();
  const initAgentEvents = vi.fn();
  const state = () => ({
    providers: mocks.providers,
    providersLoaded: true,
    loadProviders,
    initAgentEvents,
  });
  const hook = (selector: (value: ReturnType<typeof state>) => unknown) => selector(state());
  hook.getState = state;
  return { useAgentStore: hook };
});

vi.mock("../stores/integrationStore", () => {
  const state = () => ({ status: { configured: false }, accounts: [], load: vi.fn() });
  const hook = (selector: (value: ReturnType<typeof state>) => unknown) => selector(state());
  hook.getState = state;
  return { useIntegrationStore: hook };
});

vi.mock("../stores/profileStore", () => {
  const state = { profiles: mocks.profiles, load: vi.fn() };
  const hook = (selector: (value: typeof state) => unknown) => selector(state);
  hook.getState = () => state;
  return { useProfileStore: hook };
});

vi.mock("../stores/taskStore", () => ({
  useTaskStore: {
    getState: () => ({
      load: mocks.taskLoad,
      createWorkflowTask: mocks.createWorkflowTask,
      error: null,
    }),
  },
}));

vi.mock("../services/recordingTask", () => ({
  resolveAgentRouteForProfile: mocks.resolveAgentRouteForProfile,
  resolveAgentRoutePreview: mocks.resolveAgentRoutePreview,
}));

vi.mock("react-router-dom", async (importOriginal) => {
  const actual = await importOriginal<typeof import("react-router-dom")>();
  return { ...actual, useNavigate: () => mocks.navigate };
});

vi.mock("../services/workflow", () => ({
  importWorkflow: mocks.importWorkflow,
  planWorkflow: mocks.planWorkflow,
  saveWorkflow: mocks.saveWorkflow,
  subscribeWorkflowPlanProgress: mocks.subscribeWorkflowPlanProgress,
}));

vi.mock("../lib/workflowFile", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../lib/workflowFile")>();
  return { ...actual, downloadWorkflowPlan: vi.fn() };
});

beforeEach(() => {
  vi.resetAllMocks();
  mocks.providers = [
    { providerId: "openai", displayName: "OpenAI", configured: true, error: null, models: [] },
  ];
  mocks.resolveAgentRoutePreview.mockResolvedValue({
    mode: "byok",
    providerId: "openai",
    providerLabel: "OpenAI",
    model: "gpt-test",
    available: true,
  });
  mocks.resolveAgentRouteForProfile.mockResolvedValue({
    mode: "byok",
    providerId: "openai",
    providerLabel: "OpenAI",
    model: "gpt-test",
    agentId: "agent_1",
    available: true,
  });
  mocks.createWorkflowTask.mockResolvedValue({ id: "task_1", name: "Invoice task" });
  mocks.saveWorkflow.mockImplementation(async (workflow) => ({
    ...workflow,
    workflowId: "wf_saved",
    revision: 1,
  }));
  mocks.planWorkflow.mockResolvedValue({
    schemaVersion: 1,
    knowledgeVersion: 1,
    goal: "Download the invoice and email it",
    rules: ["Use the newest invoice"],
    steps: ["Open invoices", "Download the newest invoice"],
    expectedOutput: "An invoice file",
    variables: [],
    workflow: {
      schemaVersion: 1,
      workflowId: "wf_1",
      revision: 1,
      name: "Invoice task",
      goal: "Download the invoice and email it",
      source: { kind: "template" },
      steps: [{ seq: 1, kind: "navigate", meta: {}, url: "https://example.com" }],
      variables: [],
      settings: {},
      requirements: {},
      defaultProfileId: "p1",
      warnings: ["Ground the invoice button during the run"],
      createdAtMs: 1,
      updatedAtMs: 1,
    },
    warnings: ["Ground the invoice button during the run"],
    model: "gpt-test",
    provider: "openai",
    managed: false,
    visionUsed: false,
    target: "browser",
    apps: [],
    recon: [],
  });
  mocks.taskLoad.mockResolvedValue(undefined);
});

function renderDialog(onCreated = vi.fn()) {
  return render(
    <DescribeTaskDialog open onClose={() => undefined} onCreated={onCreated} pollMs={5} />,
  );
}

describe("DescribeTaskDialog", () => {
  it("creates a workflow task from the reviewed plan without running an agent", async () => {
    const created = vi.fn();
    renderDialog(created);

    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Download the invoice and email it" },
    });
    fireEvent.click(screen.getByTestId("describe-start"));

    expect(await screen.findByTestId("describe-plan")).toBeInTheDocument();
    expect(screen.getByText(/Ground the invoice button/)).toBeInTheDocument();
    expect(screen.queryByTestId("describe-run-plan")).not.toBeInTheDocument();

    fireEvent.click(screen.getByTestId("describe-create-task"));

    await waitFor(() =>
      expect(mocks.saveWorkflow).toHaveBeenCalledWith(
        expect.objectContaining({
          name: "Invoice task",
          defaultProfileId: "p1",
          steps: [expect.objectContaining({ kind: "navigate" })],
        }),
      ),
    );
    expect(mocks.createWorkflowTask).toHaveBeenCalledWith(
      expect.objectContaining({
        workflowId: "wf_saved",
        workflowRevision: 1,
        goal: "Download the invoice and email it",
      }),
    );
    expect(mocks.navigate).toHaveBeenCalledWith("/tasks/task_1/studio");
    expect(created).toHaveBeenCalled();
  });

  it("switches to an external-app target without a browser recon form", () => {
    renderDialog();
    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Send a Slack message to the team" },
    });
    fireEvent.click(screen.getByTestId("describe-use-apps"));
    fireEvent.change(screen.getByTestId("describe-target"), { target: { value: "apps" } });
    expect(screen.queryByTestId("describe-urls")).not.toBeInTheDocument();
    expect(screen.getByText("External app plan")).toBeInTheDocument();
    expect(screen.getByTestId("describe-start")).toBeEnabled();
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
    mocks.resolveAgentRoutePreview.mockResolvedValue({
      mode: "byok",
      providerId: "openai_compatible",
      providerLabel: "Your provider key",
      available: false,
      reason: "Connect an AI provider first.",
    });
    renderDialog();

    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Do something" },
    });
    await waitFor(() => expect(screen.getByTestId("describe-start")).toBeDisabled());
    expect(await screen.findByText(/No AI provider is connected/i)).toBeInTheDocument();
  });

  it("shows Managed AI without exposing a provider or model", async () => {
    mocks.providers = [];
    mocks.resolveAgentRoutePreview.mockResolvedValue({
      mode: "managed",
      providerId: "managed",
      providerLabel: "Managed AI",
      available: true,
      reason: "Uses your plan's AI credits",
    });
    renderDialog();

    expect(await screen.findByTestId("describe-ai-route")).toHaveTextContent(/Managed AI/i);
    expect(screen.getByTestId("describe-ai-route")).toHaveTextContent(/AI credits/i);
    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Do something" },
    });
    expect(screen.getByTestId("describe-start")).toBeEnabled();
    expect(screen.queryByText(/No AI provider is connected/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/OpenAI/)).not.toBeInTheDocument();
    expect(screen.queryByText(/gpt-test/)).not.toBeInTheDocument();
  });

  it("continues a failed plan with the same plan id to resume its checkpoint", async () => {
    const planned = await mocks.planWorkflow();
    mocks.planWorkflow.mockReset();
    mocks.planWorkflow
      .mockRejectedValueOnce(
        new Error("Planning workflow steps batch 2 timed out after retrying with smaller batches."),
      )
      .mockResolvedValueOnce(planned);
    renderDialog();

    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Download the invoice and email it" },
    });
    fireEvent.click(screen.getByTestId("describe-start"));
    expect(await screen.findByTestId("describe-continue-plan")).toBeInTheDocument();
    const firstPlanId = mocks.planWorkflow.mock.calls[0][0].planId;

    fireEvent.click(screen.getByTestId("describe-continue-plan"));
    await waitFor(() => expect(mocks.planWorkflow).toHaveBeenCalledTimes(2));
    expect(mocks.planWorkflow.mock.calls[1][0].planId).toBe(firstPlanId);
    expect(await screen.findByTestId("describe-plan")).toBeInTheDocument();
  });

  it("shows a planning failure and never offers to run or save", async () => {
    mocks.planWorkflow.mockRejectedValue(new Error("The model failed."));
    renderDialog();

    fireEvent.change(screen.getByTestId("describe-prompt"), {
      target: { value: "Do something" },
    });
    fireEvent.click(screen.getByTestId("describe-start"));

    expect(await screen.findByTestId("describe-try-again")).toBeInTheDocument();
    expect(screen.getByText("The model failed.")).toBeInTheDocument();
    expect(screen.queryByTestId("describe-create-task")).not.toBeInTheDocument();
  });
});
