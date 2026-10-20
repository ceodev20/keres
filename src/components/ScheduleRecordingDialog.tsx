import { useEffect, useState } from "react";
import { CalendarClock } from "lucide-react";

import { useAgentStore } from "../stores/agentStore";
import { useTaskStore } from "../stores/taskStore";
import { isProviderLive, preferredProvider } from "../lib/providers";
import type { HumanRecording, ScheduleRequest } from "../types";
import { Button, Modal } from "./ui";
import { WhenPicker } from "./WhenPicker";

/**
 * Turns a human recording into a scheduled replay task: pick when it
 * repeats, and Keres creates + arms the replay task in one step. The replay
 * quietly reuses a runner on the recording's profile (or sets one up — no
 * agent concept to learn). Replays run LLM-free through the recording
 * runner — no AI reasoning per run.
 */
export function ScheduleRecordingDialog({
  recording,
  open,
  onClose,
}: {
  recording: HumanRecording;
  open: boolean;
  onClose: () => void;
}) {
  const agents = useAgentStore((s) => s.agents);
  const providers = useAgentStore((s) => s.providers);
  const loadAgents = useAgentStore((s) => s.load);
  const loadProviders = useAgentStore((s) => s.loadProviders);
  // A saved-but-unreachable provider (Ollama not running, a rejected key)
  // can't mint the quiet runner: require a live one, and auto-pick the
  // live one first.
  const needsProvider = agents.length === 0 && !providers.some(isProviderLive);
  const [when, setWhen] = useState<ScheduleRequest | null>(null);
  const [saving, setSaving] = useState(false);
  const [done, setDone] = useState(false);

  useEffect(() => {
    if (open) {
      void loadAgents();
      void loadProviders();
      // No setWhen(null) here: the picker remounts with the dialog and
      // emits its fresh value; resetting after the child emits (child
      // effects run first) would wipe it and strand the save button.
      setSaving(false);
      setDone(false);
    }
  }, [open, loadAgents, loadProviders]);

  // Resolve the quiet replay owner on save: prefer an existing runner on the
  // recording's profile, else set one up from the first connected provider.
  const resolveOwnerId = async (): Promise<string> => {
    const store = useAgentStore.getState();
    const existing =
      store.agents.find((agent) => agent.profileId === recording.profileId) ?? store.agents[0];
    if (existing) return existing.id;
    const provider = preferredProvider(store.providers);
    const model = provider?.models[0]?.id;
    if (!provider || !model) return "";
    const created = await store.create({
      name: `${recording.name} runner`,
      profileId: recording.profileId,
      providerId: provider.providerId,
      model,
      permissionPreset: "browse_and_interact",
    });
    if (!created) return "";
    return (
      useAgentStore.getState().agents.find((agent) => agent.profileId === recording.profileId)
        ?.id ?? ""
    );
  };

  const save = async () => {
    if (!when) return;
    setSaving(true);
    try {
      const ownerId = await resolveOwnerId();
      if (!ownerId) return;
      const task = await useTaskStore.getState().scheduleRecordingReplay({
        name: recording.name,
        agentId: ownerId,
        recordingId: recording.recordingId,
        schedule: when,
      });
      if (task) {
        setDone(true);
      }
    } finally {
      setSaving(false);
    }
  };

  const error = useTaskStore((s) => s.error);

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={
        <span className="flex items-center gap-2">
          <CalendarClock size={15} className="text-brand-500" aria-hidden="true" />
          Schedule replays · {recording.name}
        </span>
      }
      footer={
        done ? (
          <Button size="sm" onClick={onClose}>
            Done
          </Button>
        ) : (
          <div className="flex gap-2">
            <Button variant="ghost" size="sm" onClick={onClose}>
              Cancel
            </Button>
            <Button
              size="sm"
              disabled={!when || saving || needsProvider}
              onClick={() => void save()}
            >
              {saving ? "Scheduling..." : "Schedule replays"}
            </Button>
          </div>
        )
      }
    >
      <div className="space-y-3" data-testid={`schedule-recording-${recording.recordingId}`}>
        {done ? (
          <p className="text-sm text-text">
            Scheduled. The replay runs on its own from here — watch it under Schedules, where you
            can change when it fires.
          </p>
        ) : (
          <>
            <p className="text-xs text-muted">
              {recording.steps.length} recorded steps · replays without the AI, exactly as captured.
            </p>
            {needsProvider ? (
              <p className="text-xs text-muted">
                Connect an AI provider first (Workflows → AI providers), then schedule.
              </p>
            ) : null}
            <div>
              <p className="mb-1 block text-xs font-medium text-muted">When</p>
              <WhenPicker onChange={setWhen} testIdPrefix={`recording-${recording.recordingId}`} />
            </div>
            {error ? <p className="text-xs text-danger">{error}</p> : null}
          </>
        )}
      </div>
    </Modal>
  );
}
