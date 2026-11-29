import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  AdapterStatus,
  AgentCreateRequest,
  AgentDefinition,
  AgentEventPayload,
  AgentProviderKind,
  AgentSummary,
  ApprovalRequest,
  ExecutionDescriptor,
  ExecutionRecord,
  MemoryImportance,
  MemoryItem,
  MemoryKind,
  TraceEvent,
} from "../types";

export const AGENT_EVENT_CHANNEL = "agent://event";

export function listAgents(): Promise<AgentSummary[]> {
  return invoke("agent_list");
}

export function getAgent(agentId: string): Promise<AgentDefinition> {
  return invoke("agent_get", { agentId });
}

export function createAgent(request: AgentCreateRequest): Promise<AgentDefinition> {
  return invoke("agent_create", { request });
}

export function updateAgent(
  agentId: string,
  request: AgentCreateRequest,
): Promise<AgentDefinition> {
  return invoke("agent_update", { agentId, request });
}

export function deleteAgent(agentId: string): Promise<void> {
  return invoke("agent_delete", { agentId });
}

export function runAgent(agentId: string, goal: string): Promise<ExecutionDescriptor> {
  return invoke("agent_run", { agentId, goal });
}

export function cancelAgent(executionId: string): Promise<void> {
  return invoke("agent_cancel", { executionId });
}

export function runningExecutions(): Promise<ExecutionDescriptor[]> {
  return invoke("agent_running");
}

export function listExecutions(agentId: string): Promise<ExecutionRecord[]> {
  return invoke("agent_executions", { agentId });
}

/** One finished execution record (stage20.md §25 getExecution). */
export function getExecution(agentId: string, executionId: string): Promise<ExecutionRecord> {
  return invoke("agent_execution_get", { agentId, executionId });
}

/** Sanitized step-level trace for one execution (tolerates torn lines). */
export function getExecutionTrace(agentId: string, executionId: string): Promise<TraceEvent[]> {
  return invoke("agent_execution_trace", { agentId, executionId });
}

/** Deletes one finished execution (record + trace). Unknown ids → false. */
export function deleteExecution(agentId: string, executionId: string): Promise<boolean> {
  return invoke("agent_execution_delete", { agentId, executionId });
}

/** Deletes every finished execution for one agent. Returns the count removed. */
export function clearExecutions(agentId: string): Promise<number> {
  return invoke("agent_executions_clear", { agentId });
}

// --- Agent memory (Stage 21) ---------------------------------------------------

export function listMemory(agentId: string): Promise<MemoryItem[]> {
  return invoke("agent_memory_list", { agentId });
}

export function addMemoryNote(
  agentId: string,
  content: string,
  kind?: MemoryKind,
  importance?: MemoryImportance,
): Promise<MemoryItem> {
  return invoke("agent_memory_add", {
    agentId,
    request: { content, kind: kind ?? null, importance: importance ?? null },
  });
}

export function deleteMemory(agentId: string, memoryId: string): Promise<boolean> {
  return invoke("agent_memory_delete", { agentId, memoryId });
}

export function clearMemory(agentId: string): Promise<number> {
  return invoke("agent_memory_clear", { agentId });
}

// --- Stage 22: permissions & human-in-the-loop ---------------------------------

/** Pending approval requests across all executions, oldest first. */
export function listApprovals(): Promise<ApprovalRequest[]> {
  return invoke("agent_approvals_list");
}

/** Delivers the first human decision (single-use; replays are errors). */
export function decideApproval(approvalId: string, approve: boolean): Promise<ApprovalRequest> {
  return invoke("agent_approval_decide", { request: { approvalId, approve } });
}

/** Pauses one running execution at its next safe point. */
export function pauseExecution(executionId: string): Promise<void> {
  return invoke("agent_pause", { executionId });
}

/** Resumes a paused execution. */
export function resumeExecution(executionId: string): Promise<void> {
  return invoke("agent_resume", { executionId });
}

export function providerStatus(): Promise<AdapterStatus[]> {
  return invoke("ai_provider_status");
}

/** Tauri rejects IPC errors as serialized DTO objects; surface the message. */
export function errorText(err: unknown): string {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) {
    const message = (err as { message?: unknown }).message;
    if (typeof message === "string" && message.trim().length > 0) return message;
  }
  return String(err);
}

// --- Built-in local model sidecar (ADR-023) ------------------------------------

export interface SidecarStatus {
  binaryInstalled: boolean;
  sidecarTag: string | null;
  models: { id: string; label: string; installed: boolean; sizeBytes: number }[];
  runtimeState: "idle" | "starting" | "ready" | "unhealthy";
  port: number | null;
  loadedModel: string | null;
}

export function sidecarStatus(): Promise<SidecarStatus> {
  return invoke("sidecar_status");
}

/** target: `"binary"` or `"model:<id>"`. Resolves with the fresh status. */
export function installSidecar(target: string): Promise<SidecarStatus> {
  return invoke("sidecar_install", { request: { target } });
}

export function startSidecar(): Promise<string> {
  return invoke("sidecar_start");
}

export function stopSidecar(): Promise<void> {
  return invoke("sidecar_stop");
}

export function configureProvider(providerId: AgentProviderKind, apiKey: string): Promise<void> {
  return invoke("ai_provider_configure", { request: { providerId, apiKey } });
}

export function disconnectProvider(providerId: AgentProviderKind): Promise<void> {
  return invoke("ai_provider_disconnect", { providerId });
}

export function testProvider(providerId: AgentProviderKind): Promise<string[]> {
  return invoke("ai_provider_test", { providerId });
}

export function setProviderBaseUrl(
  providerId: AgentProviderKind,
  baseUrl: string | null,
): Promise<void> {
  return invoke("ai_provider_set_base_url", { request: { providerId, baseUrl } });
}

/** Stores the user's model choice for a provider. `null` clears it, which
 * returns the runtime to catalog-driven selection. */
export function setProviderModel(
  providerId: AgentProviderKind,
  model: string | null,
): Promise<void> {
  return invoke("ai_provider_set_model", { request: { providerId, model } });
}

/** Marks a provider as the default fallback target (null clears it). */
export function setProviderDefault(providerId: AgentProviderKind | null): Promise<void> {
  return invoke("ai_provider_set_default", { providerId });
}

/** Subscribes to `agent://event`; returns an unsubscribe function. */
export async function subscribeAgentEvents(
  handler: (event: AgentEventPayload) => void,
): Promise<() => void> {
  const unlisten = await listen<AgentEventPayload>(AGENT_EVENT_CHANNEL, (event) => {
    handler(event.payload);
  });
  return unlisten;
}
