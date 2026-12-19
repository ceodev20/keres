import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  openFor: vi.fn(),
  saveWorkflow: vi.fn(),
  createWorkflowTask: vi.fn(),
  generateScriptSource: vi.fn(),
  aiRun: vi.fn(),
  pickElement: vi.fn(),
  runAutomation: vi.fn(),
  armWatch: vi.fn(),
  runTask: vi.fn(),
  getTask: vi.fn(),
  updateTask: vi.fn(),
  getWorkflow: vi.fn(),
  previewPromotion: vi.fn(),
  applyPromotion: vi.fn(),
  taskState: {
    tasks: [] as Array<Record<string, unknown>>,
    load: vi.fn(),
    createWorkflowTask: vi.fn(),
    run: vi.fn(),
    error: null as string | null,
  },
  developerMode: false,
  launchProfile: vi.fn(),
  draft: {
    profileId: "profile_1" as string | null,
    name: "Invoice task",
    steps: [] as Array<{ seq: number; kind: string; meta: Record<string, string>; value?: string }>,
    aiFixBudget: 5 as number | null,
    varValues: {} as Record<string, string>,
    setName: vi.fn(),
    setProfile: vi.fn(),
    setSteps: vi.fn(),
    setVarValues: vi.fn(),
    setVarValue: vi.fn(),
    addStep: vi.fn(),
    clear: vi.fn(),
    watchDraft: null as Record<string, unknown> | null,
    updateStep: vi.fn(),
    removeStep: vi.fn(),
  },
}));

vi.mock("../stores/humanRecorderOverlayStore", () => ({
  useHumanRecorderOverlay: (selector: (state: { openFor: typeof mocks.openFor }) => unknown) =>
    selector({ openFor: mocks.openFor }),
}));

vi.mock("../stores/profileStore", () => {
  const state = {
    profiles: [
      { id: "profile_1", name: "Client A", status: "RUNNING", runtimeId: "runtime_1" },
      { id: "profile_2", name: "Client B", status: "STOPPED", runtimeId: null },
    ],
    load: vi.fn(),
    launch: mocks.launchProfile,
  };
  const hook = (selector: (value: typeof state) => unknown) => selector(state);
  hook.getState = () => state;
  return { useProfileStore: hook };
});

vi.mock("../hooks/useRecorderSession", () => ({
  useRecorderSession: () => ({ sessionId: "session_1", pageId: "page_1", loading: false }),
}));

vi.mock("../components/HumanRecorder", () => ({
  HumanRecorder: () => <div data-testid="hidden-recorder" />,
}));

vi.mock("../stores/humanRecorderDraftStore", () => ({
  useHumanRecorderDraft: () => mocks.draft,
}));

vi.mock("../stores/taskStore", () => {
  const state = mocks.taskState;
  state.createWorkflowTask = mocks.createWorkflowTask;
  state.run = mocks.runTask;
  const hook = (selector: (value: typeof state) => unknown) => selector(state);
  hook.getState = () => state;
  return { useTaskStore: hook };
});

vi.mock("../services/task", () => ({
  getTask: mocks.getTask,
  updateTask: mocks.updateTask,
}));

vi.mock("../stores/watchStore", () => ({
  useWatchStore: {
    getState: () => ({
      arm: mocks.armWatch,
      error: null,
    }),
  },
}));

vi.mock("../services/workflow", () => ({
  saveWorkflow: mocks.saveWorkflow,
  getWorkflow: mocks.getWorkflow,
  ensureWorkflow: mocks.getWorkflow,
  previewWorkflowPromotion: mocks.previewPromotion,
  applyWorkflowPromotion: mocks.applyPromotion,
  importWorkflow: vi.fn(),
}));

vi.mock("../services/humanRecording", () => ({
  generateScriptSource: mocks.generateScriptSource,
  aiRun: mocks.aiRun,
}));

vi.mock("../hooks/useDeveloperMode", () => ({
  useDeveloperMode: () => mocks.developerMode,
}));

vi.mock("../services/automation", () => ({
  runAutomationSoon: mocks.runAutomation,
}));

vi.mock("../services/pagePicker", () => ({
  pickElement: mocks.pickElement,
}));

vi.mock("../components/NewTaskDialog", () => ({
  NewTaskDialog: () => null,
}));

vi.mock("../components/DescribeTaskDialog", () => ({
  DescribeTaskDialog: ({ open, initialPrompt }: { open: boolean; initialPrompt: string }) =>
    open ? <div data-testid="describe-dialog">Describe: {initialPrompt}</div> : null,
}));

import { TaskStudio } from "./TaskStudio";

function renderPage() {
  return render(
    <MemoryRouter initialEntries={["/create"]}>
      <TaskStudio />
    </MemoryRouter>,
  );
}

function renderTaskPage() {
  return render(
    <MemoryRouter initialEntries={["/tasks/task_1/studio"]}>
      <Routes>
        <Route path="/tasks/:taskId/studio" element={<TaskStudio />} />
      </Routes>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  mocks.openFor.mockReset();
  mocks.saveWorkflow.mockReset();
  mocks.createWorkflowTask.mockReset();
  mocks.generateScriptSource.mockReset();
  mocks.aiRun.mockReset();
  mocks.pickElement.mockReset();
  mocks.runAutomation.mockReset();
  mocks.armWatch.mockReset();
  mocks.runTask.mockReset();
  mocks.getTask.mockReset();
  mocks.updateTask.mockReset();
  mocks.getWorkflow.mockReset();
  mocks.previewPromotion.mockReset();
  mocks.applyPromotion.mockReset();
  mocks.taskState.tasks = [];
  mocks.taskState.load.mockReset();
  mocks.taskState.run = mocks.runTask;
  mocks.taskState.error = null;
  mocks.developerMode = false;
  mocks.launchProfile.mockReset();
  mocks.draft.setProfile.mockReset();
  mocks.draft.setSteps.mockReset();
  mocks.draft.setName.mockReset();
  mocks.draft.addStep.mockReset();
  mocks.draft.setVarValues.mockReset();
  mocks.draft.setVarValue.mockReset();
  mocks.draft.updateStep.mockReset();
  mocks.draft.removeStep.mockReset();
  mocks.draft.clear.mockReset();
  mocks.draft.watchDraft = null;
  mocks.draft.varValues = {};
  mocks.draft.name = "Invoice task";
  mocks.draft.steps = [];
  mocks.draft.profileId = "profile_1";
});

function savedTask(status: "ready" | "completed" | "failed" = "ready") {
  return {
    id: "task_1",
    name: "Invoice task",
    description: "",
    agentId: "local",
    goal: "Download the invoice",
    instructions: "",
    priority: "normal",
    outputPolicy: "save_result",
    executionTarget: "workflow",
    workflowId: "wf_1",
    workflowRevision: 1,
    constraints: {},
    retry: { maxAttempts: 1, backoffMs: 5000 },
    dependsOn: [],
    recordingId: null,
    schedule: null,
    watches: [],
    status,
    version: 1,
    createdAtMs: Date.UTC(2026, 8, 4, 10, 42),
    updatedAtMs: Date.UTC(2026, 8, 4, 10, 43),
    schemaVersion: 1,
  };
}

function savedWorkflow(revision = 1) {
  return {
    schemaVersion: 1,
    workflowId: "wf_1",
    revision,
    name: "Invoice task",
    goal: "Download the invoice",
    source: { kind: "template" },
    steps: [
      { seq: 1, kind: "navigate", meta: {}, url: "https://example.com" },
      { seq: 2, kind: "ai", meta: {}, value: "Choose the newest invoice", variable: "choice" },
    ],
    variables: [],
    settings: {},
    requirements: {},
    defaultProfileId: "profile_1",
    warnings: [],
    createdAtMs: 1,
    updatedAtMs: 1,
  };
}

describe("TaskStudio", () => {
  it("starts with a method chooser instead of merging describe and capture", () => {
    renderPage();
    expect(screen.getByRole("heading", { name: "New task" })).toBeInTheDocument();
    expect(screen.getByTestId("task-studio-describe")).toBeInTheDocument();
    expect(screen.getByTestId("task-studio-capture")).toBeInTheDocument();
    expect(screen.getByTestId("task-studio-saved")).toBeInTheDocument();
    expect(screen.queryByTestId("task-studio-prompt")).not.toBeInTheDocument();
    expect(screen.queryByTestId("task-studio-ask")).not.toBeInTheDocument();
    expect(screen.queryByTestId("task-studio-build")).toBeNull();
  });

  it("opens the describe flow as its own method", () => {
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-describe"));
    expect(screen.getByTestId("describe-dialog")).toHaveTextContent("Describe:");
    expect(screen.queryByTestId("task-studio-capture")).not.toBeInTheDocument();
  });

  it("reveals the full recorder only in Developer Mode", () => {
    mocks.developerMode = true;
    renderPage();
    expect(screen.getByTestId("task-studio-capture")).toBeInTheDocument();
    expect(screen.getByTestId("task-studio-build")).toBeInTheDocument();
  });
  it("lets the user choose the capture profile inside capture setup", () => {
    mocks.developerMode = true;
    renderPage();
    expect(screen.queryByTestId("task-studio-profile")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("task-studio-capture"));
    expect(screen.getByTestId("capture-setup")).toBeInTheDocument();
    fireEvent.change(screen.getByTestId("capture-setup-profile"), {
      target: { value: "profile_2" },
    });
    fireEvent.change(screen.getByTestId("capture-setup-name"), {
      target: { value: "Verify account email" },
    });
    fireEvent.click(screen.getByTestId("capture-setup-start"));
    expect(mocks.draft.setProfile).toHaveBeenCalledWith("profile_2");
    expect(mocks.draft.setName).toHaveBeenCalledWith("Verify account email");
    expect(mocks.launchProfile).toHaveBeenCalledWith("profile_2");
    expect(screen.getByText(/Capture is live in Client B/)).toBeInTheDocument();
  });

  it("opens the optional start URL and records it as the first step", async () => {
    mocks.developerMode = true;
    mocks.runAutomation.mockResolvedValue({ status: "COMPLETED", data: null, error: null });
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-capture"));
    fireEvent.change(screen.getByTestId("capture-setup-url"), {
      target: { value: "example.com/login" },
    });
    fireEvent.click(screen.getByTestId("capture-setup-start"));
    await waitFor(() =>
      expect(mocks.runAutomation).toHaveBeenCalledWith(
        "session_1",
        expect.objectContaining({
          type: "navigate",
          url: "https://example.com/login",
          pageId: "page_1",
        }),
        30000,
      ),
    );
    expect(mocks.draft.addStep).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "navigate",
        url: "https://example.com/login",
      }),
    );
  });

  it("starts Task Studio capture mode instead of the floating recorder", () => {
    mocks.developerMode = true;
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-capture"));
    fireEvent.click(screen.getByTestId("capture-setup-start"));
    expect(screen.getByTestId("task-studio-capture-mode")).toBeInTheDocument();
    expect(screen.getByText(/Capture is live in Client A/)).toBeInTheDocument();
    expect(screen.getByTestId("hidden-recorder")).toBeInTheDocument();
    expect(screen.queryByTestId("task-studio-capture-pause")).toBeNull();
    expect(screen.queryByTestId("task-studio-capture-finish")).toBeNull();
    expect(mocks.openFor).not.toHaveBeenCalled();
  });

  it("uses one clean composer without page or manual app categories", () => {
    mocks.draft.steps = [{ seq: 1, kind: "navigate", meta: {} }];
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-add-step"));
    expect(screen.getByTestId("step-composer")).toBeInTheDocument();
    expect(screen.getByTestId("step-composer-scope-page")).toBeInTheDocument();
    expect(screen.getByTestId("step-composer-scope-element")).toBeInTheDocument();
    expect(screen.queryByTestId("step-router-app-slug")).toBeNull();
    expect(screen.queryByText("Do something on the page")).toBeNull();
  });

  it("adds a proved Smart step from the composer", async () => {
    mocks.draft.steps = [{ seq: 1, kind: "navigate", meta: {} }];
    mocks.generateScriptSource.mockResolvedValue({
      source: '"ok"',
      syntaxOk: true,
      hash: "proof_hash",
      verified: true,
      output: "ok",
    });
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-add-step"));
    fireEvent.change(screen.getByTestId("step-composer-prompt"), {
      target: { value: "Clean the rows" },
    });
    fireEvent.click(screen.getByTestId("step-composer-generate"));
    await screen.findByTestId("step-composer-preview");
    expect(screen.getByTestId("step-composer-request")).toHaveClass("hidden");
    expect(screen.getByTestId("step-composer-edit")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("step-composer-add"));
    expect(mocks.draft.addStep).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "script",
        script: expect.objectContaining({ verifiedOutputHash: "proof_hash" }),
      }),
    );
    expect(mocks.draft.setVarValues).toHaveBeenCalledWith(
      expect.objectContaining({ items: "ok" }),
    );
  });

  it("sends the picked element snapshot to Smart authoring", async () => {
    mocks.draft.steps = [{ seq: 1, kind: "navigate", meta: {} }];
    mocks.pickElement.mockResolvedValue({
      selector: "main h3",
      tag: "h3",
      text: "Welcome to the Example Forum",
      role: null,
      name: null,
      href: null,
      html: "<h3>Welcome to the Example Forum</h3>",
      pageUrl: "https://example.test/",
    });
    mocks.generateScriptSource.mockResolvedValue({
      source: 'browser_get_text("main h3")',
      syntaxOk: true,
      hash: "picked_hash",
      verified: true,
      output: "Welcome to the Example Forum",
    });
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-add-step"));
    fireEvent.click(screen.getByTestId("step-composer-scope-element"));
    fireEvent.click(screen.getByTestId("step-composer-pick"));
    await screen.findByText("Welcome to the Example Forum");
    fireEvent.change(screen.getByTestId("step-composer-prompt"), {
      target: { value: "give me the text of this" },
    });
    fireEvent.click(screen.getByTestId("step-composer-generate"));
    await screen.findByTestId("step-composer-target");
    await waitFor(() =>
      expect(mocks.generateScriptSource).toHaveBeenCalledWith(
        "give me the text of this",
        {},
        "session_1",
        "page_1",
        "profile_1",
        expect.objectContaining({
          targetSelector: "main h3",
          targetScope: "element",
          targetSnapshot: expect.objectContaining({
            selector: "main h3",
            text: "Welcome to the Example Forum",
          }),
          liveBrowser: true,
        }),
      ),
    );
    expect(mocks.aiRun).not.toHaveBeenCalled();
  });

  it("refines a proved step before adding it", async () => {
    mocks.draft.steps = [{ seq: 1, kind: "navigate", meta: {} }];
    mocks.generateScriptSource
      .mockResolvedValueOnce({ source: '"one"', hash: "hash_one", verified: true })
      .mockResolvedValueOnce({ source: '"two"', hash: "hash_two", verified: true });
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-add-step"));
    fireEvent.change(screen.getByTestId("step-composer-prompt"), {
      target: { value: "Wait for the link, then click it" },
    });
    fireEvent.click(screen.getByTestId("step-composer-generate"));
    await screen.findByTestId("step-composer-preview");
    fireEvent.change(screen.getByTestId("step-composer-refine"), {
      target: { value: "Use only the newest link" },
    });
    fireEvent.click(screen.getByTestId("step-composer-refine-submit"));
    await waitFor(() => expect(mocks.generateScriptSource).toHaveBeenCalledTimes(2));
    fireEvent.click(screen.getByTestId("step-composer-add"));
    expect(mocks.draft.addStep).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "script",
        script: expect.objectContaining({ verifiedOutputHash: "hash_two" }),
      }),
    );
  });
  it("forces an AI step every run when the checkbox is selected", async () => {
    mocks.draft.steps = [{ seq: 1, kind: "navigate", meta: {} }];
    mocks.aiRun.mockResolvedValue({
      output: "Live AI answer",
      vars: { answer: "Live AI answer" },
      materializedSteps: [],
      connectorCalls: [],
      pageAttached: false,
    });
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-add-step"));
    fireEvent.change(screen.getByTestId("step-composer-prompt"), {
      target: { value: "choose the best invoice" },
    });
    fireEvent.click(screen.getByTestId("step-composer-ai-every-run"));
    fireEvent.click(screen.getByTestId("step-composer-generate"));
    await screen.findByText("Live AI answer");
    fireEvent.click(screen.getByTestId("step-composer-add"));
    expect(mocks.generateScriptSource).not.toHaveBeenCalled();
    expect(mocks.draft.addStep).toHaveBeenCalledWith(
      expect.objectContaining({ kind: "ai", value: "choose the best invoice" }),
    );
  });

  it("undoes a refinement and restores the previous preview", async () => {
    mocks.draft.steps = [{ seq: 1, kind: "navigate", meta: {} }];
    mocks.generateScriptSource
      .mockResolvedValueOnce({
        source: '"first"',
        syntaxOk: true,
        hash: "hash_one",
        verified: true,
        output: "first",
      })
      .mockResolvedValueOnce({
        source: '"second"',
        syntaxOk: true,
        hash: "hash_two",
        verified: true,
        output: "second",
      });
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-add-step"));
    fireEvent.change(screen.getByTestId("step-composer-prompt"), {
      target: { value: "get the title" },
    });
    fireEvent.click(screen.getByTestId("step-composer-generate"));
    await screen.findByTestId("step-composer-preview");
    fireEvent.change(screen.getByTestId("step-composer-refine"), {
      target: { value: "use the second title" },
    });
    fireEvent.click(screen.getByTestId("step-composer-refine-submit"));
    await waitFor(() => expect(mocks.generateScriptSource).toHaveBeenCalledTimes(2));
    fireEvent.click(screen.getByTestId("step-composer-undo"));
    await screen.findByText('"first"');
    fireEvent.click(screen.getByTestId("step-composer-add"));
    expect(mocks.draft.addStep).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "script",
        script: expect.objectContaining({ verifiedOutputHash: "hash_one" }),
      }),
    );
  });

  it("shows an AI judgment result before adding an AI step", async () => {
    mocks.draft.steps = [{ seq: 1, kind: "navigate", meta: {} }];
    mocks.generateScriptSource.mockResolvedValue({
      source: "",
      hash: null,
      error: "needs judgment",
    });
    mocks.aiRun.mockResolvedValue({
      output: "Chose invoice 3",
      vars: {},
      materializedSteps: [],
      connectorCalls: [],
    });
    renderPage();
    fireEvent.click(screen.getByTestId("task-studio-add-step"));
    fireEvent.change(screen.getByTestId("step-composer-prompt"), {
      target: { value: "Choose the best invoice" },
    });
    fireEvent.click(screen.getByTestId("step-composer-generate"));
    await screen.findByText("Chose invoice 3");
    fireEvent.click(screen.getByTestId("step-composer-add"));
    expect(mocks.draft.addStep).toHaveBeenCalledWith(
      expect.objectContaining({ kind: "ai", value: "Choose the best invoice" }),
    );
  });

  it("creates a canonical workflow task from a captured draft", async () => {
    mocks.draft.steps = [
      { seq: 1, kind: "navigate", meta: {} },
      { seq: 2, kind: "click", meta: {} },
    ];
    mocks.saveWorkflow.mockResolvedValue({
      workflowId: "wf_1",
      revision: 1,
      name: "Invoice task",
    });
    mocks.createWorkflowTask.mockResolvedValue({ name: "Invoice task" });

    renderPage();
    expect(screen.getByTestId("task-studio-draft")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("task-studio-create-draft"));

    await waitFor(() => expect(mocks.saveWorkflow).toHaveBeenCalled());
    expect(mocks.createWorkflowTask).toHaveBeenCalledWith({
      name: "Invoice task",
      workflowId: "wf_1",
      workflowRevision: 1,
      goal: "Invoice task",
    });
  });

  it("creates a workflow task that watches the captured area", async () => {
    mocks.draft.steps = [{ seq: 1, kind: "click", meta: {} }];
    mocks.draft.watchDraft = {
      watcherId: "draft_watch",
      profileId: "profile_1",
      pageUrl: "https://example.com/feed",
      target: { selector: "ul.feed" },
      event: "child_added",
      filter: null,
      cooldownMs: 1500,
      alertIncludeText: true,
      health: { reloadAfterMinutes: 0, watchdogMinutes: 0 },
      attribute: "class",
      itemKeyAttribute: "data-id",
      openMode: "same_tab",
    };
    mocks.saveWorkflow.mockResolvedValue({ workflowId: "wf_1", revision: 1 });
    mocks.createWorkflowTask.mockResolvedValue({ id: "task_1", name: "Invoice task" });
    mocks.armWatch.mockResolvedValue(true);
    renderPage();
    expect(screen.getByTestId("task-studio-watch")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("task-studio-create-draft"));
    await waitFor(() =>
      expect(mocks.createWorkflowTask).toHaveBeenCalledWith(
        expect.objectContaining({
          watches: [
            expect.objectContaining({
              target: { selector: "ul.feed" },
              openMode: "same_tab",
            }),
          ],
        }),
      ),
    );
    expect(mocks.armWatch).toHaveBeenCalledWith("task_1");
  });

  it("runs the saved task from Studio instead of a draft replay", async () => {
    const task = savedTask("ready");
    mocks.draft.steps = savedWorkflow().steps;
    mocks.taskState.tasks = [task];
    mocks.getTask.mockResolvedValue(task);
    mocks.getWorkflow.mockResolvedValue(savedWorkflow());
    mocks.runTask.mockResolvedValue(true);

    renderTaskPage();
    expect(await screen.findByRole("heading", { name: "Invoice task" })).toBeInTheDocument();
    expect(screen.getByText(/Created /)).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("task-studio-run-task"));
    await waitFor(() => expect(mocks.runTask).toHaveBeenCalledWith("task_1"));
  });

  it("keeps completed AI subtasks reviewable after a later failure", async () => {
    const task = savedTask("failed");
    mocks.draft.steps = savedWorkflow().steps;
    mocks.taskState.tasks = [task];
    mocks.getTask.mockResolvedValue(task);
    mocks.getWorkflow.mockResolvedValue(savedWorkflow());
    mocks.previewPromotion.mockResolvedValue([
      {
        stepSeq: 2,
        convertible: true,
        reason: "",
        note: "",
        residualAi: false,
        steps: [
          {
            step: { kind: "click", selector: "#newest", locator: null },
            origin: "Runs free",
          },
        ],
      },
    ]);

    renderTaskPage();
    expect(await screen.findByTestId("task-studio-make-deterministic-2")).toBeInTheDocument();
    expect(screen.getByText(/Partial run/i)).toBeInTheDocument();
  });

  it("offers per-step deterministic promotion after a completed run", async () => {
    const task = savedTask("completed");
    mocks.draft.steps = savedWorkflow().steps;
    mocks.taskState.tasks = [task];
    mocks.getTask.mockResolvedValue(task);
    mocks.getWorkflow.mockResolvedValue(savedWorkflow());
    mocks.previewPromotion.mockResolvedValue([
      {
        stepSeq: 2,
        convertible: true,
        reason: "",
        note: "",
        residualAi: false,
        steps: [
          {
            step: { kind: "click", selector: "#newest", locator: null },
            origin: "Runs free",
          },
        ],
      },
    ]);
    mocks.applyPromotion.mockResolvedValue(savedWorkflow(2));
    mocks.updateTask.mockImplementation(async (_id, request) => ({
      ...task,
      ...request,
      workflowRevision: 2,
    }));

    renderTaskPage();
    const action = await screen.findByTestId("task-studio-make-deterministic-2");
    fireEvent.click(action);
    expect(await screen.findByText("Make this AI step deterministic?")).toBeInTheDocument();
    fireEvent.click(screen.getByTestId("task-studio-apply-promotion"));

    await waitFor(() => expect(mocks.applyPromotion).toHaveBeenCalledWith("wf_1", 2));
    expect(mocks.updateTask).toHaveBeenCalledWith(
      "task_1",
      expect.objectContaining({ workflowId: "wf_1", workflowRevision: 2 }),
    );
  });
});
