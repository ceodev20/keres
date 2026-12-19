import { catalogEntry, preferredProvider } from "../lib/providers";
import { useAuthStore } from "../stores/authStore";
import { useWorkspaceStore } from "../stores/workspaceStore";
import { useAgentStore } from "../stores/agentStore";
import { useTaskStore } from "../stores/taskStore";
import type { AdapterStatus, AgentProviderKind, HumanRecording, TaskDefinition } from "../types";
import { createAgent } from "./agent";
import { moveTaskToCloud } from "./cloud";

function chosenRunner(
  providers: readonly AdapterStatus[],
): { providerId: AdapterStatus["providerId"]; model: string } | null {
  const provider = preferredProvider(providers);
  const model = provider?.selectedModel?.trim() || provider?.models[0]?.id;
  return provider && model ? { providerId: provider.providerId, model } : null;
}

export interface AgentRoute {
  mode: "managed" | "byok";
  providerId: AgentProviderKind;
  providerLabel: string;
  model?: string;
  agentId?: string;
  available: boolean;
  reason?: string;
}

function workspaceRouteMode(signedIn: boolean): "managed" | "byok" {
  if (!signedIn) return "byok";
  const { orgs, selectedWorkspaceId } = useWorkspaceStore.getState();
  for (const org of orgs) {
    const workspace = org.workspaces.find((item) => item.workspaceId === selectedWorkspaceId);
    if (workspace) return workspace.llmRoutingMode === "byok" ? "byok" : "managed";
  }
  return "managed";
}

/** Public preview of the route Build with AI will use. Managed stays a black
 * box: no provider or model is exposed. */
export async function resolveAgentRoutePreview(): Promise<AgentRoute> {
  const auth = useAuthStore.getState();
  if (!auth.status) await auth.load();
  const status = useAuthStore.getState().status;
  const mode = workspaceRouteMode(status?.signedIn === true);
  if (mode === "managed") {
    if (!status?.signedIn) {
      return {
        mode: "managed",
        providerId: "managed",
        providerLabel: "Managed AI",
        available: false,
        reason: "Sign in to use Managed AI.",
      };
    }
    return {
      mode: "managed",
      providerId: "managed",
      providerLabel: "Managed AI",
      available: true,
      reason: "Uses your plan's AI credits",
    };
  }
  const store = useAgentStore.getState();
  if (store.providers.length === 0) await store.loadProviders();
  const selection = chosenRunner(useAgentStore.getState().providers);
  if (!selection) {
    return {
      mode: "byok",
      providerId: "openai_compatible",
      providerLabel: "Your provider key",
      available: false,
      reason: "Connect an AI provider first.",
    };
  }
  return {
    mode: "byok",
    providerId: selection.providerId,
    providerLabel: catalogEntry(selection.providerId).label,
    model: selection.model,
    available: true,
  };
}

async function ensureManagedRunner(profileId: string, name: string): Promise<string> {
  const store = useAgentStore.getState();
  if (store.agents.length === 0) await store.load();
  const current = useAgentStore.getState();
  const match = current.agents.find(
    (agent) => agent.profileId === profileId && agent.providerId === "managed",
  );
  if (match) return match.id;
  try {
    const created = await createAgent({
      name,
      profileId,
      providerId: "managed",
      model: "auto",
      permissionPreset: "browse_and_interact",
    });
    await current.load();
    return created.id;
  } catch {
    return "";
  }
}

async function ensureRunner(profileId: string, name: string): Promise<string> {
  const store = useAgentStore.getState();
  if (store.agents.length === 0) await store.load();
  if (store.providers.length === 0) await store.loadProviders();
  const current = useAgentStore.getState();
  const selection = chosenRunner(current.providers);
  if (!selection) {
    return current.agents.find((agent) => agent.profileId === profileId)?.id ?? "";
  }
  const match = current.agents.find(
    (agent) =>
      agent.profileId === profileId &&
      agent.providerId === selection.providerId &&
      agent.model === selection.model,
  );
  if (match) return match.id;
  try {
    const created = await createAgent({
      name,
      profileId,
      providerId: selection.providerId,
      model: selection.model,
      permissionPreset: "browse_and_interact",
    });
    await current.load();
    return created.id;
  } catch {
    return "";
  }
}

/** Reserved owner for deterministic replays that need no AI agent. Mirrors
 * the Rust sentinel; the profile travels with the recording. */
export const LOCAL_REPLAY_AGENT_ID = "local";

/** Quiet replay owner: an existing runner on the recording profile, else one
 * created from the first connected provider. Shared by task creation and the
 * recorded-task cloud action. */
export async function resolveRecordingOwner(recording: HumanRecording): Promise<string> {
  const owner = await ensureRunner(recording.profileId, `${recording.name} runner`);
  return owner || LOCAL_REPLAY_AGENT_ID;
}

/** Find or create an AI agent bound to one profile. Used by "Describe it"
 * so the authoring run happens in the profile the user chose. A runner is
 * reused only when it uses the current default provider + selected model;
 * otherwise a new runner is created so a stale Google binding can never
 * silently override the user's chosen default. */
export async function resolveAgentRouteForProfile(
  profileId: string,
  label: string,
): Promise<AgentRoute> {
  const auth = useAuthStore.getState();
  if (!auth.status) await auth.load();
  const status = useAuthStore.getState().status;
  const mode = workspaceRouteMode(status?.signedIn === true);
  if (mode === "managed") {
    if (!status?.signedIn) {
      throw new Error("Sign in to use Managed AI.");
    }
    const agentId = await ensureManagedRunner(profileId, `${label || "Keres"} runner`);
    if (!agentId) throw new Error("Keres could not create a Managed AI runner.");
    return {
      mode: "managed",
      providerId: "managed",
      providerLabel: "Managed AI",
      agentId,
      available: true,
    };
  }
  const store = useAgentStore.getState();
  if (store.providers.length === 0) await store.loadProviders();
  const selection = chosenRunner(useAgentStore.getState().providers);
  if (!selection) throw new Error("Connect an AI provider first, then try again.");
  const agentId = await ensureRunner(profileId, `${label || "Keres"} runner`);
  if (!agentId) throw new Error("Keres could not create an AI runner.");
  return {
    mode: "byok",
    providerId: selection.providerId,
    providerLabel: catalogEntry(selection.providerId).label,
    model: selection.model,
    agentId,
    available: true,
  };
}

export async function resolveAgentForProfile(profileId: string, label: string): Promise<string> {
  const route = await resolveAgentRouteForProfile(profileId, label);
  return route.agentId ?? "";
}

/** Copy a recorded flow into a cloud task and sync its catalog entry. */
export async function copyRecordingToCloud(recording: HumanRecording): Promise<TaskDefinition> {
  const ownerId = await resolveRecordingOwner(recording);
  if (!ownerId) {
    throw new Error("Connect an AI provider or create an agent for this profile first.");
  }
  const tasks = useTaskStore.getState();
  const task = await tasks.createRecordingReplay({
    name: recording.name,
    agentId: ownerId,
    recordingId: recording.recordingId,
  });
  if (!task) throw new Error(useTaskStore.getState().error ?? "Could not create the task.");
  const moved = await useTaskStore.getState().updateExecutionTarget(task.id, "cloud");
  if (!moved) {
    throw new Error(useTaskStore.getState().error ?? "Could not copy the task to the cloud.");
  }
  await moveTaskToCloud(task.id, false);
  return useTaskStore.getState().tasks.find((item) => item.id === task.id) ?? task;
}
