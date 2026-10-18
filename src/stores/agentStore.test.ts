import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetAgentStore, useAgentStore } from "./agentStore";
import type { AgentEventPayload } from "../types";

// The store module imports the service layer; mock it wholesale so tests
// never touch Tauri IPC.
const service = vi.hoisted(() => ({
  listAgents: vi.fn(),
  runningExecutions: vi.fn(),
  providerStatus: vi.fn(),
  createAgent: vi.fn(),
  deleteAgent: vi.fn(),
  runAgent: vi.fn(),
  cancelAgent: vi.fn(),
  configureProvider: vi.fn(),
  disconnectProvider: vi.fn(),
  testProvider: vi.fn(),
  setProviderBaseUrl: vi.fn(),
  listMemory: vi.fn(),
  addMemoryNote: vi.fn(),
  deleteMemory: vi.fn(),
  clearMemory: vi.fn(),
  listApprovals: vi.fn(),
  decideApproval: vi.fn(),
  pauseExecution: vi.fn(),
  resumeExecution: vi.fn(),
  subscribeAgentEvents: vi.fn<(handler: (event: AgentEventPayload) => void) => Promise<() => void>>(
    async () => () => undefined,
  ),
}));

vi.mock("../services/agent", () => service);

function eventOf(
  partial: Extract<AgentEventPayload, { type: "STEP_FINISHED" }>,
): AgentEventPayload {
  return partial;
}

describe("agentStore", () => {
  beforeEach(() => {
    resetAgentStore();
    Object.values(service).forEach((fn) => (fn as ReturnType<typeof vi.fn>).mockReset());
  });

  it("loads agents and running executions together", async () => {
    const agent = {
      id: "agent_1",
      name: "Watcher",
      description: "",
      profileId: "profile_1",
      providerId: "anthropic" as const,
      model: "claude-sonnet-4-5",
      approvalPolicy: { preset: "balanced" },
      permissionPreset: "observe_only" as const,
      createdAtMs: 0,
      updatedAtMs: 0,
    };
    service.listAgents.mockResolvedValue([agent]);
    service.runningExecutions.mockResolvedValue([
      { executionId: "exec_1", agentId: "agent_1", status: "running", phase: "running" },
    ]);
    await useAgentStore.getState().load();
    const state = useAgentStore.getState();
    expect(state.agents).toHaveLength(1);
    expect(state.running).toHaveLength(1);
    expect(state.error).toBeNull();
  });

  it("records live events into the activity feed and drops finished runs", async () => {
    let handler: ((event: AgentEventPayload) => void) | null = null;
    service.subscribeAgentEvents.mockImplementation(
      async (received: (e: AgentEventPayload) => void) => {
        handler = received;
        return vi.fn();
      },
    );
    useAgentStore.setState({
      running: [
        {
          executionId: "exec_9",
          agentId: "agent_1",
          status: "running",
          phase: "running",
        },
      ],
      agents: [
        {
          id: "agent_1",
          name: "Watcher",
          description: "",
          profileId: "profile_1",
          providerId: "anthropic",
          model: "m",
          approvalPolicy: { preset: "balanced" },
          permissionPreset: "observe_only",
          createdAtMs: 0,
          updatedAtMs: 0,
        },
      ],
    });
    await useAgentStore.getState().initAgentEvents();
    expect(handler).not.toBeNull();
    handler!(
      eventOf({
        type: "STEP_FINISHED",
        executionId: "exec_9",
        seq: 2,
        tool: "navigate",
        status: "completed",
        durationMs: 120,
      }),
    );
    let state = useAgentStore.getState();
    expect(state.activity).toHaveLength(1);
    expect(state.activity[0].message).toContain("navigate done");

    // ExecutionFinished removes the live descriptor.
    handler!({
      type: "EXECUTION_FINISHED",
      executionId: "exec_9",
      agentId: "agent_1",
      status: "completed",
      errorCode: null,
      usage: { inputTokens: 0, outputTokens: 0, modelCalls: 0, unmeasuredCalls: 0 },
      costMicroUsd: null,
      costExact: true,
    });
    state = useAgentStore.getState();
    expect(state.running).toHaveLength(0);
    expect(state.activity[0].message).toMatch(/Finished: completed/i);
  });

  it("keeps the live phase badge in sync and labels denied steps", async () => {
    let handler: ((event: AgentEventPayload) => void) | null = null;
    service.subscribeAgentEvents.mockImplementation(
      async (received: (e: AgentEventPayload) => void) => {
        handler = received;
        return vi.fn();
      },
    );
    useAgentStore.setState({
      running: [
        {
          executionId: "exec_7",
          agentId: "agent_1",
          status: "running",
          phase: "waiting_for_model",
        },
      ],
    });
    await useAgentStore.getState().initAgentEvents();
    handler!({
      type: "PHASE_CHANGED",
      executionId: "exec_7",
      phase: "recovering",
    });
    let state = useAgentStore.getState();
    expect(state.running[0].phase).toBe("recovering");
    expect(state.activity[0].message).toBe("Phase: recovering.");

    handler!({
      type: "STEP_FINISHED",
      executionId: "exec_7",
      seq: 3,
      tool: "evaluate",
      status: "denied",
      durationMs: 4,
    });
    state = useAgentStore.getState();
    expect(state.activity[0].message).toContain("denied by permissions");
  });

  it("surfaces failures from create as errors", async () => {
    service.createAgent.mockRejectedValue({
      code: "PROFILE_NOT_FOUND",
      message: "no such profile",
    });
    const ok = await useAgentStore.getState().create({
      name: "X",
      profileId: "profile_missing",
      providerId: "openai_compatible",
      model: "gpt-4o-mini",
      approvalPolicy: { preset: "balanced" },
      permissionPreset: "observe_only",
    });
    expect(ok).toBe(false);
    expect(useAgentStore.getState().error).toBeTruthy();
  });

  it("reports test connection results and failures distinctly", async () => {
    service.testProvider.mockResolvedValue(["a", "b"]);
    const okLine = await useAgentStore.getState().testProvider("google");
    expect(okLine).toMatch(/2 models/i);
    service.testProvider.mockRejectedValue({ code: "PROVIDER_AUTH_FAILED", message: "bad key" });
    const badLine = await useAgentStore.getState().testProvider("google");
    expect(badLine).toMatch(/bad key/i);
  });

  // --- Stage 21: memory --------------------------------------------------------

  it("loads per-agent memory into a scoped cache", async () => {
    service.listMemory.mockResolvedValue([
      { id: "mem_1", agentId: "agent_1", kind: "preference", content: "concise replies" },
    ]);
    await useAgentStore.getState().loadMemory("agent_1");
    const state = useAgentStore.getState();
    expect(state.memoryByAgent.agent_1).toHaveLength(1);
    expect(state.memoryLoadingId).toBeNull();
    // A different agent's cache stays empty — ownership is visible client-side.
    expect(state.memoryByAgent.agent_2).toBeUndefined();
  });

  it("refreshes memory after adding, deleting and clearing", async () => {
    service.addMemoryNote.mockResolvedValue({ id: "mem_9" });
    service.listMemory
      .mockResolvedValueOnce([{ id: "mem_9" }])
      .mockResolvedValueOnce([{ id: "mem_9" }])
      .mockResolvedValueOnce([])
      .mockResolvedValue([]);
    const added = await useAgentStore.getState().addMemoryNote("agent_1", "note");
    expect(added).toBe(true);
    expect(useAgentStore.getState().memoryByAgent.agent_1).toHaveLength(1);

    service.deleteMemory.mockResolvedValue(true);
    const removed = await useAgentStore.getState().removeMemory("agent_1", "mem_9");
    expect(removed).toBe(true);
    await waitForStore(() => useAgentStore.getState().memoryByAgent.agent_1?.length === 0);
    expect(service.deleteMemory).toHaveBeenCalledWith("agent_1", "mem_9");

    service.clearMemory.mockResolvedValue(0);
    const cleared = await useAgentStore.getState().clearMemory("agent_1");
    expect(cleared).toBe(true);
  });

  it("surfaces admission refusals (secrets, disabled) as store errors", async () => {
    service.addMemoryNote.mockRejectedValue({
      code: "AGENT_MEMORY_SECRET_REJECTED",
      message: "looks like credential material",
    });
    const ok = await useAgentStore.getState().addMemoryNote("agent_1", "password=x");
    expect(ok).toBe(false);
    expect(useAgentStore.getState().error).toMatch(/credential/i);
  });

  it("describes memory events in the activity feed without an execution id", async () => {
    let handler: ((event: AgentEventPayload) => void) | null = null;
    service.subscribeAgentEvents.mockImplementation(
      async (received: (e: AgentEventPayload) => void) => {
        handler = received;
        return vi.fn();
      },
    );
    useAgentStore.setState({
      memoryByAgent: { agent_1: [] },
    });
    await useAgentStore.getState().initAgentEvents();
    handler!({
      type: "MEMORY_SAVED",
      executionId: "exec_5",
      agentId: "agent_1",
      memoryId: "mem_1",
      created: true,
    });
    handler!({ type: "MEMORY_DELETED", agentId: "agent_1", memoryId: "mem_1" });
    handler!({ type: "MEMORY_CLEARED", agentId: "agent_1", count: 4 });
    const state = useAgentStore.getState();
    expect(state.activity[2].message).toBe("Remembered something new.");
    expect(state.activity[1].message).toBe("Deleted a memory item.");
    expect(state.activity[0].message).toContain("Forgot 4 memory items");
  });

  it("re-reads the store when memory events arrive for an open view", async () => {
    let handler: ((event: AgentEventPayload) => void) | null = null;
    service.subscribeAgentEvents.mockImplementation(
      async (received: (e: AgentEventPayload) => void) => {
        handler = received;
        return vi.fn();
      },
    );
    service.listMemory.mockResolvedValue([{ id: "mem_2" }]);
    useAgentStore.setState({ memoryByAgent: { agent_1: [] } });
    await useAgentStore.getState().initAgentEvents();
    handler!({
      type: "MEMORY_SAVED",
      executionId: "e",
      agentId: "agent_1",
      memoryId: "mem_2",
      created: true,
    });
    await waitForStore(() => (useAgentStore.getState().memoryByAgent.agent_1?.length ?? 0) === 1);
    expect(service.listMemory).toHaveBeenCalledWith("agent_1");
  });

  // --- Stage 22: approvals & execution control ---------------------------------

  it("loads pending approvals and decides them", async () => {
    service.listApprovals.mockResolvedValue([
      {
        id: "approval_1",
        executionId: "exec_1",
        agentId: "agent_1",
        profileId: "profile_1",
        tool: "fill",
        actionClass: "interact",
        risk: "medium",
        reason: "safe preset default",
        preview: "Hello John",
        actionHash: "ab12",
        createdAtMs: 0,
        expiresAtMs: 300_000,
      },
    ]);
    await useAgentStore.getState().loadApprovals();
    expect(useAgentStore.getState().approvals).toHaveLength(1);

    service.decideApproval.mockResolvedValue({ id: "approval_1" });
    service.listApprovals.mockResolvedValue([]);
    const ok = await useAgentStore.getState().decideApproval("approval_1", true);
    expect(ok).toBe(true);
    expect(service.decideApproval).toHaveBeenCalledWith("approval_1", true);
    await waitForStore(() => useAgentStore.getState().approvals.length === 0);
    expect(useAgentStore.getState().approvalBusyId).toBeNull();
  });

  it("surfaces replay refusals when deciding an already-resolved approval", async () => {
    service.decideApproval.mockRejectedValue({
      code: "APPROVAL_NOT_FOUND",
      message: "approval approval_9 is not pending",
    });
    const ok = await useAgentStore.getState().decideApproval("approval_9", false);
    expect(ok).toBe(false);
    expect(useAgentStore.getState().error).toMatch(/pending/i);
  });

  it("pause and resume delegate to the service and report failures", async () => {
    service.pauseExecution.mockResolvedValue(undefined);
    service.resumeExecution.mockResolvedValue(undefined);
    expect(await useAgentStore.getState().pauseExecution("exec_1")).toBe(true);
    expect(await useAgentStore.getState().resumeExecution("exec_1")).toBe(true);
    service.resumeExecution.mockRejectedValue({
      code: "EXECUTION_NOT_FOUND",
      message: "gone",
    });
    expect(await useAgentStore.getState().resumeExecution("exec_x")).toBe(false);
    expect(useAgentStore.getState().error).toBeTruthy();
  });

  it("describes approval and pause events and refreshes the approvals list on them", async () => {
    let handler: ((event: AgentEventPayload) => void) | null = null;
    service.subscribeAgentEvents.mockImplementation(
      async (received: (e: AgentEventPayload) => void) => {
        handler = received;
        return vi.fn();
      },
    );
    service.listApprovals.mockResolvedValue([]);
    useAgentStore.setState({
      agents: [
        {
          id: "agent_1",
          name: "Watcher",
          description: "",
          profileId: "profile_1",
          providerId: "anthropic",
          model: "m",
          approvalPolicy: { preset: "balanced" },
          permissionPreset: "observe_only",
          createdAtMs: 0,
          updatedAtMs: 0,
        },
      ],
    });
    await useAgentStore.getState().initAgentEvents();
    handler!({
      type: "APPROVAL_REQUESTED",
      executionId: "exec_2",
      agentId: "agent_1",
      approvalId: "approval_2",
      tool: "evaluate",
      risk: "high",
      reason: "balanced preset default",
    });
    handler!({
      type: "APPROVAL_RESOLVED",
      executionId: "exec_2",
      agentId: "agent_1",
      approvalId: "approval_2",
      outcome: "approved",
    });
    handler!({ type: "EXECUTION_PAUSED", executionId: "exec_2" });
    const state = useAgentStore.getState();
    expect(state.activity[2].message).toContain("Watcher needs approval to evaluate");
    expect(state.activity[1].message).toBe("Approval approved.");
    expect(state.activity[0].message).toBe("Paused by the user.");
    await waitForStore(() => service.listApprovals.mock.calls.length >= 2);
  });
});

async function waitForStore(predicate: () => boolean): Promise<void> {
  for (let attempt = 0; attempt < 50 && !predicate(); attempt += 1) {
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}
