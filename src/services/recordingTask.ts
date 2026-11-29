import { preferredProvider } from "../lib/providers";
import { useAgentStore } from "../stores/agentStore";
import { useTaskStore } from "../stores/taskStore";
import type { AdapterStatus, HumanRecording, TaskDefinition } from "../types";
import { createAgent } from "./agent";
import { moveTaskToCloud } from "./cloud";

function chosenRunner(
  providers: readonly AdapterStatus[],
): { providerId: AdapterStatus["providerId"]; model: string } | null {
  const provider = preferredProvider(providers);
  const model = provider?.selectedModel?.trim() || provider?.models[0]?.id;
  return provider && model ? { providerId: provider.providerId, model } : null;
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
export async function resolveAgentForProfile(profileId: string, label: string): Promise<string> {
  return ensureRunner(profileId, `${label || "Keres"} runner`);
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
