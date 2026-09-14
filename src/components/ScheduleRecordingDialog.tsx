import { useEffect, useState } from "react";
import { CalendarClock } from "lucide-react";

import { useAgentStore } from "../stores/agentStore";
import { useTaskStore } from "../stores/taskStore";
import type { HumanRecording, ScheduleRequest } from "../types";
import { Button, Field, Modal, Select } from "./ui";
import { WhenPicker } from "./WhenPicker";

/**
 * Turns a human recording into a scheduled replay task: pick the agent that
 * owns the run (its profile anchors permissions), pick when it repeats, and
 * Keres creates + arms the replay task in one step. Replays run LLM-free
 * through the recording runner — no AI reasoning per run.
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
  const loadAgents = useAgentStore((s) => s.load);
  const providers = useAgentStore((s) => s.providers);
  const loadProviders = useAgentStore((s) => s.loadProviders);
  const [agentId, setAgentId] = useState("");
  const [when, setWhen] = useState<ScheduleRequest | null>(null);
  const [saving, setSaving] = useState(false);
  const [done, setDone] = useState(false);

  useEffect(() => {
    if (open) {
      void loadAgents();
      void loadProviders();
      setAgentId("");
      // No setWhen(null) here: the picker remounts with the dialog and
      // emits its fresh value; resetting after the child emits (child
      // effects run first) would wipe it and strand the save button.
      setSaving(false);
      setDone(false);
    }
  }, [open, loadAgents, loadProviders]);

  // Default to agents bound to the recording's own profile — the replay
  // touches that profile's browser, so its agents are the sane choice.
  const compatible = agents.filter((agent) => agent.profileId === recording.profileId);
  const options = compatible.length > 0 ? compatible : agents;
  useEffect(() => {
    if (open && !agentId && options.length > 0) {
      setAgentId(options[0]!.id);
    }
  }, [open, agentId, options]);

  // No agent exists yet (creation UI is gone by design): set up a quiet
  // replay runner on save — one click, no agent concept to learn. Needs a
  // connected AI provider for the runner's model.
  const autoProvider = providers.find((provider) => provider.configured) ?? null;
  const canAutoProvision = options.length === 0 && !!autoProvider?.models[0];

  const save = async () => {
    if (!when) return;
    let id = agentId;
    if (!id) {
      const provider = autoProvider;
      const model = provider?.models[0]?.id;
      if (!provider || !model) return;
      setSaving(true);
      try {
        const created = await useAgentStore.getState().create({
          name: `${recording.name} runner`,
          profileId: recording.profileId,
          providerId: provider.providerId,
          model,
          permissionPreset: "browse_and_interact",
        });
        if (!created) return;
        id =
          useAgentStore.getState().agents.find((agent) => agent.profileId === recording.profileId)
            ?.id ?? "";
        if (!id) return;
      } finally {
        setSaving(false);
      }
    }
    setSaving(true);
    try {
      const task = await useTaskStore.getState().scheduleRecordingReplay({
        name: recording.name,
        agentId: id,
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
              disabled={(!agentId && !canAutoProvision) || !when || saving}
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
            Scheduled. The replay runs on its own from here — watch it under Jobs, where you can
            pause or change the schedule any time.
          </p>
        ) : (
          <>
            <p className="text-xs text-muted">
              {recording.steps.length} recorded steps · replays without the AI, exactly as captured.
            </p>
            {options.length > 0 ? (
              <Field
                label="Run as"
                hint={
                  compatible.length > 0
                    ? "Agents on this recording's browser profile."
                    : "No agent uses this recording's profile yet — any agent works, but prefer one bound to it."
                }
              >
                <Select value={agentId} onChange={(event) => setAgentId(event.target.value)}>
                  {options.map((agent) => (
                    <option key={agent.id} value={agent.id}>
                      {agent.name}
                    </option>
                  ))}
                </Select>
              </Field>
            ) : (
              <p className="text-xs text-muted">
                {canAutoProvision
                  ? "No runner yet — Keres will set one up automatically when you schedule."
                  : "Connect an AI provider first (Workflows → Connect AI provider), then schedule."}
              </p>
            )}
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
