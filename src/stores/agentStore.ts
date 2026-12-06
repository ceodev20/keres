import { create } from "zustand";

import { toKeresError } from "../lib/errors";
import * as api from "../services/agent";
import type {
  AdapterStatus,
  AgentCreateRequest,
  AgentEventPayload,
  AgentSummary,
  ApprovalRequest,
  ExecutionDescriptor,
  MemoryImportance,
  MemoryItem,
  MemoryKind,
} from "../types";

export interface AgentActivityEntry {
  id: string;
  executionId: string;
  atMs: number;
  message: string;
}

interface AgentStore {
  agents: AgentSummary[];
  loading: boolean;
  busyId: string | null;
  error: string | null;

  running: ExecutionDescriptor[];
  activity: AgentActivityEntry[];

  providers: AdapterStatus[];
  providersLoading: boolean;
  /** True after the first provider-status fetch settles: the chips never
   * flash a "Connect AI provider" CTA while the real list is in flight. */
  providersLoaded: boolean;
  providerBusyId: string | null;

  /** Stage 21: per-agent long-term memory, loaded on demand. */
  memoryByAgent: Record<string, MemoryItem[]>;
  memoryLoadingId: string | null;

  /** Stage 22: pending approval requests, oldest first. */
  approvals: ApprovalRequest[];
  approvalBusyId: string | null;

  load: () => Promise<void>;
  loadProviders: () => Promise<void>;
  create: (request: AgentCreateRequest) => Promise<boolean>;
  remove: (agentId: string) => Promise<boolean>;
  run: (agentId: string, goal: string) => Promise<boolean>;
  cancel: (executionId: string) => Promise<boolean>;
  clearError: () => void;

  loadMemory: (agentId: string) => Promise<void>;
  addMemoryNote: (
    agentId: string,
    content: string,
    kind?: MemoryKind,
    importance?: MemoryImportance,
  ) => Promise<boolean>;
  removeMemory: (agentId: string, memoryId: string) => Promise<boolean>;
  clearMemory: (agentId: string) => Promise<boolean>;

  loadApprovals: () => Promise<void>;
  decideApproval: (approvalId: string, approve: boolean) => Promise<boolean>;
  pauseExecution: (executionId: string) => Promise<boolean>;
  resumeExecution: (executionId: string) => Promise<boolean>;

  configureProvider: (providerId: AdapterStatus["providerId"], apiKey: string) => Promise<boolean>;
  disconnectProvider: (providerId: AdapterStatus["providerId"]) => Promise<boolean>;
  testProvider: (providerId: AdapterStatus["providerId"]) => Promise<string | null>;
  setProviderBaseUrl: (
    providerId: AdapterStatus["providerId"],
    baseUrl: string | null,
  ) => Promise<boolean>;
  setProviderModel: (
    providerId: AdapterStatus["providerId"],
    model: string | null,
  ) => Promise<boolean>;
  setProviderDefault: (providerId: AdapterStatus["providerId"] | null) => Promise<boolean>;
  /** One-shot connect: save key (+ optional URL), auto-test, refresh. Returns
   * a success line or null (error lands in store state). */
  connectProvider: (
    providerId: AdapterStatus["providerId"],
    apiKey: string,
    baseUrl?: string | null,
  ) => Promise<string | null>;

  initAgentEvents: () => Promise<void>;
}

let activityCounter = 0;
/** Module-level subscribe-once guard (see initAgentEvents). */
let agentEventsInitialized = false;
function nextActivityId(): string {
  activityCounter += 1;
  return `activity_${Date.now()}_${activityCounter}`;
}

function describeEvent(event: AgentEventPayload, agents: AgentSummary[]): string {
  switch (event.type) {
    case "EXECUTION_STARTED": {
      const name = agents.find((agent) => agent.id === event.agentId)?.name ?? event.agentId;
      return `${name} started.`;
    }
    case "PHASE_CHANGED":
      return `Phase: ${event.phase.replace(/_/g, " ")}.`;
    case "TURN_STARTED":
      return `Thinking (step ${event.seq}).`;
    case "OBSERVATION_CREATED":
      return event.level === "minimal" ? "Observed the page (minimal)." : "Observed the page.";
    case "MODEL_COMPLETED":
      return `Model answered (${event.durationMs} ms).`;
    case "TOOL_REQUESTED":
      return `Wants to ${event.tool.replace(/_/g, " ")}.`;
    case "STEP_FINISHED":
      if (event.status === "denied") {
        return `${event.tool} denied by permissions.`;
      }
      return `${event.tool} ${event.status === "completed" ? "done" : `failed (${event.status})`} · ${event.durationMs} ms`;
    case "RECOVERY_STARTED":
      return `Recovering (attempt ${event.attempt})...`;
    case "RECOVERY_COMPLETED":
      return event.outcome === "recovered" ? "Recovered." : "Recovery failed.";
    case "EXECUTION_FINISHED":
      return `Finished: ${event.status.replace("_", " ")}`;
    case "MEMORY_SAVED":
      return event.created ? "Remembered something new." : "Reinforced existing memory.";
    case "MEMORY_DENIED": {
      const reason = event.reasonCode.replace("AGENT_MEMORY_", "").replace(/_/g, " ").toLowerCase();
      return `Memory save refused (${reason}).`;
    }
    case "MEMORY_DELETED":
      return "Deleted a memory item.";
    case "MEMORY_CLEARED":
      return `Forgot ${event.count} memory item${event.count === 1 ? "" : "s"}.`;
    case "APPROVAL_REQUESTED": {
      const name = agents.find((agent) => agent.id === event.agentId)?.name ?? event.agentId;
      return `${name} needs approval to ${event.tool.replace(/_/g, " ")} (${event.risk}).`;
    }
    case "APPROVAL_RESOLVED":
      return `Approval ${event.outcome}.`;
    case "EXECUTION_PAUSED":
      return "Paused by the user.";
    case "EXECUTION_RESUMED":
      return "Resumed.";
  }
}

/** True for the subset of events that carry an execution id. */
function hasExecution(
  event: AgentEventPayload,
): event is AgentEventPayload & { executionId: string } {
  return "executionId" in event;
}

export const useAgentStore = create<AgentStore>((set, get) => ({
  agents: [],
  loading: false,
  busyId: null,
  error: null,

  running: [],
  activity: [],

  providers: [],
  providersLoading: false,
  providersLoaded: false,
  providerBusyId: null,

  memoryByAgent: {},
  memoryLoadingId: null,

  approvals: [],
  approvalBusyId: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const [agents, running] = await Promise.all([api.listAgents(), api.runningExecutions()]);
      set({ agents, running, loading: false });
    } catch (cause) {
      set({ error: toKeresError(cause).message, loading: false });
    }
  },

  loadProviders: async () => {
    set({ providersLoading: true });
    try {
      const providers = await api.providerStatus();
      set({ providers, providersLoading: false, providersLoaded: true });
    } catch (cause) {
      set({ error: toKeresError(cause).message, providersLoading: false, providersLoaded: true });
    }
  },

  create: async (request) => {
    set({ busyId: "new", error: null });
    try {
      await api.createAgent(request);
      await get().load();
      set({ busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  remove: async (agentId) => {
    set({ busyId: agentId, error: null });
    try {
      await api.deleteAgent(agentId);
      set((state) => ({
        agents: state.agents.filter((agent) => agent.id !== agentId),
        busyId: null,
      }));
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  run: async (agentId, goal) => {
    set({ busyId: agentId, error: null });
    try {
      await api.runAgent(agentId, goal);
      const running = await api.runningExecutions();
      set({ running, busyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, busyId: null });
      return false;
    }
  },

  cancel: async (executionId) => {
    try {
      await api.cancelAgent(executionId);
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  clearError: () => set({ error: null }),

  // --- Stage 21 memory -------------------------------------------------------

  loadMemory: async (agentId) => {
    set({ memoryLoadingId: agentId });
    try {
      const items = await api.listMemory(agentId);
      set((state) => ({
        memoryByAgent: { ...state.memoryByAgent, [agentId]: items },
        memoryLoadingId: null,
      }));
    } catch (cause) {
      set({ error: toKeresError(cause).message, memoryLoadingId: null });
    }
  },

  addMemoryNote: async (agentId, content, kind, importance) => {
    set({ error: null });
    try {
      await api.addMemoryNote(agentId, content, kind, importance);
      await get().loadMemory(agentId);
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  removeMemory: async (agentId, memoryId) => {
    set({ error: null });
    try {
      await api.deleteMemory(agentId, memoryId);
      await get().loadMemory(agentId);
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  clearMemory: async (agentId) => {
    set({ error: null });
    try {
      await api.clearMemory(agentId);
      await get().loadMemory(agentId);
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  // --- Stage 22: approvals & execution control -------------------------------

  loadApprovals: async () => {
    try {
      const approvals = await api.listApprovals();
      set({ approvals });
    } catch (cause) {
      set({ error: toKeresError(cause).message });
    }
  },

  decideApproval: async (approvalId, approve) => {
    set({ approvalBusyId: approvalId, error: null });
    try {
      await api.decideApproval(approvalId, approve);
      await get().loadApprovals();
      set({ approvalBusyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, approvalBusyId: null });
      return false;
    }
  },

  pauseExecution: async (executionId) => {
    set({ error: null });
    try {
      await api.pauseExecution(executionId);
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  resumeExecution: async (executionId) => {
    set({ error: null });
    try {
      await api.resumeExecution(executionId);
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message });
      return false;
    }
  },

  configureProvider: async (providerId, apiKey) => {
    set({ providerBusyId: providerId, error: null });
    try {
      await api.configureProvider(providerId, apiKey);
      await get().loadProviders();
      set({ providerBusyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, providerBusyId: null });
      return false;
    }
  },

  disconnectProvider: async (providerId) => {
    set({ providerBusyId: providerId, error: null });
    try {
      await api.disconnectProvider(providerId);
      await get().loadProviders();
      set({ providerBusyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, providerBusyId: null });
      return false;
    }
  },

  testProvider: async (providerId) => {
    set({ providerBusyId: providerId, error: null });
    try {
      const models = await api.testProvider(providerId);
      set({ providerBusyId: null });
      return models.length > 0
        ? `Connection ready · ${models.length} model${models.length === 1 ? "" : "s"}`
        : "Connection ready";
    } catch (cause) {
      set({ providerBusyId: null });
      return toKeresError(cause).message;
    }
  },

  setProviderBaseUrl: async (providerId, baseUrl) => {
    set({ providerBusyId: providerId, error: null });
    try {
      await api.setProviderBaseUrl(providerId, baseUrl);
      await get().loadProviders();
      set({ providerBusyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, providerBusyId: null });
      return false;
    }
  },

  setProviderModel: async (providerId, model) => {
    set({ providerBusyId: providerId, error: null });
    try {
      await api.setProviderModel(providerId, model);
      await get().loadProviders();
      set({ providerBusyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, providerBusyId: null });
      return false;
    }
  },

  setProviderDefault: async (providerId) => {
    set({ providerBusyId: providerId ?? "default", error: null });
    try {
      await api.setProviderDefault(providerId);
      await get().loadProviders();
      set({ providerBusyId: null });
      return true;
    } catch (cause) {
      set({ error: toKeresError(cause).message, providerBusyId: null });
      return false;
    }
  },

  // Stage 22 UX round: opencode-style one-shot connect.
  connectProvider: async (providerId, apiKey, baseUrl) => {
    set({ providerBusyId: providerId, error: null });
    try {
      await api.configureProvider(providerId, apiKey);
      if (baseUrl !== undefined) {
        await api.setProviderBaseUrl(providerId, baseUrl);
      }
    } catch (cause) {
      set({ error: toKeresError(cause).message, providerBusyId: null });
      return null;
    }
    try {
      const models = await api.testProvider(providerId);
      await get().loadProviders();
      set({ providerBusyId: null });
      return models.length > 0
        ? `Connected · ${models.length} model${models.length === 1 ? "" : "s"} available`
        : "Connected";
    } catch (cause) {
      // The key IS saved; discovery failed. Surface honestly and refresh so
      // the configured state/error shows everywhere.
      const message = toKeresError(cause).message;
      await get()
        .loadProviders()
        .catch(() => undefined);
      set({ error: message, providerBusyId: null });
      return null;
    }
  },

  initAgentEvents: async () => {
    // ONE pump for the whole webview lifetime: the bus has no unsubscribe
    // (Stage 12 lesson), and both the Agents page and each AgentDetail mount
    // call this — without the guard every navigation stacked another
    // subscriber, so live activity showed every event N times.
    if (agentEventsInitialized) return;
    agentEventsInitialized = true;
    await api.subscribeAgentEvents((event: AgentEventPayload) => {
      const entry: AgentActivityEntry = {
        id: nextActivityId(),
        executionId: hasExecution(event) ? event.executionId : "",
        atMs: Date.now(),
        message: describeEvent(event, get().agents),
      };
      set((state) => ({
        activity: [entry, ...state.activity].slice(0, 200),
      }));
      if (event.type === "PHASE_CHANGED") {
        // Keep the live descriptors' phase in sync for the run panel badge.
        set((state) => ({
          running: state.running.map((descriptor) =>
            descriptor.executionId === event.executionId
              ? { ...descriptor, phase: event.phase }
              : descriptor,
          ),
        }));
      }
      if (event.type === "EXECUTION_FINISHED") {
        // Refresh the finished-execution list lazily per page; the detail
        // page reloads on visibility. Here we only drop the live descriptor.
        set((state) => ({
          running: state.running.filter(
            (descriptor) => descriptor.executionId !== event.executionId,
          ),
        }));
      }
      // Stage 21: keep an already-open memory view in sync (ids only — no
      // content travels on the wire, so we re-read the store).
      if (
        event.type === "MEMORY_SAVED" ||
        event.type === "MEMORY_DELETED" ||
        event.type === "MEMORY_CLEARED"
      ) {
        if (get().memoryByAgent[event.agentId]) {
          void get().loadMemory(event.agentId);
        }
      }
      // Stage 22: approval lifecycle refreshes the pending list (the wire
      // carries ids + policy labels; the authoritative objects live behind
      // the IPC list).
      if (event.type === "APPROVAL_REQUESTED" || event.type === "APPROVAL_RESOLVED") {
        void get().loadApprovals();
      }
    });
  },
}));

/** Test seam: reset transient state between suites. */
export function resetAgentStore(): void {
  agentEventsInitialized = false;
  useAgentStore.setState({
    agents: [],
    loading: false,
    busyId: null,
    error: null,
    running: [],
    activity: [],
    providers: [],
    providersLoading: false,
    providersLoaded: false,
    providerBusyId: null,
    memoryByAgent: {},
    memoryLoadingId: null,
    approvals: [],
    approvalBusyId: null,
  });
}
