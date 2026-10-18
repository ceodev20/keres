import { useEffect, useState } from "react";
import { ListPlus, Video } from "lucide-react";

import { useAgentStore } from "../stores/agentStore";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useTaskStore } from "../stores/taskStore";
import { isProviderLive, preferredProvider } from "../lib/providers";
import type { HumanRecording, ScheduleRequest } from "../types";
import { Button, Field, Input, Modal, Select, Switch } from "./ui";
import { WhenPicker } from "./WhenPicker";

/**
 * One dialog for making a task: name it, attach the recording it replays
 * (pick one or record one now), optionally put it on a schedule. Every task
 * is runnable from birth — recordings are required, never optional.
 */
export function NewTaskDialog({
  open,
  onClose,
  onCreated,
  onRecordNew,
}: {
  open: boolean;
  onClose: () => void;
  /** The new task exists: the parent shows it on the Tasks tab. */
  onCreated: (taskId: string) => void;
  /** The user wants to record first: the parent opens the recorder. */
  onRecordNew: () => void;
}) {
  const recordings = useHumanRecordingStore((state) => state.recordings);
  const loadRecordings = useHumanRecordingStore((state) => state.load);
  const agents = useAgentStore((state) => state.agents);
  const providers = useAgentStore((state) => state.providers);
  const loadAgents = useAgentStore((state) => state.load);
  const loadProviders = useAgentStore((state) => state.loadProviders);

  const [name, setName] = useState("");
  const [recordingId, setRecordingId] = useState("");
  const [scheduled, setScheduled] = useState(false);
  const [when, setWhen] = useState<ScheduleRequest | null>(null);
  const [saving, setSaving] = useState(false);
  const [doneId, setDoneId] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      void loadRecordings();
      void loadAgents();
      void loadProviders();
      setName("");
      setRecordingId("");
      setScheduled(false);
      setSaving(false);
      setDoneId(null);
    }
  }, [open, loadRecordings, loadAgents, loadProviders]);

  const recording: HumanRecording | undefined = recordings.find(
    (entry) => entry.recordingId === recordingId,
  );
  // A saved-but-unreachable provider (Ollama not running, a rejected key)
  // can't mint the quiet runner: require a live one, and auto-pick the
  // live one first.
  const needsProvider = agents.length === 0 && !providers.some(isProviderLive);
  const canSave =
    name.trim().length > 0 && recording !== undefined && !saving && !needsProvider;
  const error = useTaskStore((state) => state.error);

  // Quiet replay owner: an existing runner on the recording's profile, else
  // set one up from the first connected provider.
  const resolveOwnerId = async (entry: HumanRecording): Promise<string> => {
    const store = useAgentStore.getState();
    const existing =
      store.agents.find((agent) => agent.profileId === entry.profileId) ?? store.agents[0];
    if (existing) return existing.id;
    const provider = preferredProvider(store.providers);
    const model = provider?.models[0]?.id;
    if (!provider || !model) return "";
    const created = await store.create({
      name: `${entry.name} runner`,
      profileId: entry.profileId,
      providerId: provider.providerId,
      model,
      permissionPreset: "browse_and_interact",
    });
    if (!created) return "";
    return (
      useAgentStore.getState().agents.find((agent) => agent.profileId === entry.profileId)?.id ??
      ""
    );
  };

  const save = async () => {
    if (!recording || !canSave) return;
    setSaving(true);
    try {
      const ownerId = await resolveOwnerId(recording);
      if (!ownerId) return;
      const tasks = useTaskStore.getState();
      const task =
        scheduled && when
          ? await tasks.scheduleRecordingReplay({
              name: name.trim(),
              agentId: ownerId,
              recordingId: recording.recordingId,
              schedule: when,
            })
          : await tasks.createRecordingReplay({
              name: name.trim(),
              agentId: ownerId,
              recordingId: recording.recordingId,
            });
      if (task) setDoneId(task.id);
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={
        <span className="flex items-center gap-2">
          <ListPlus size={15} className="text-brand-500" aria-hidden="true" />
          New task
        </span>
      }
      footer={
        doneId ? (
          <Button size="sm" onClick={() => onCreated(doneId)}>
            Show the task
          </Button>
        ) : (
          <div className="flex gap-2">
            <Button variant="ghost" size="sm" onClick={onClose}>
              Cancel
            </Button>
            <Button
              size="sm"
              disabled={!canSave || (scheduled && !when)}
              onClick={() => void save()}
              data-testid="new-task-save"
            >
              {saving ? "Creating..." : "Create task"}
            </Button>
          </div>
        )
      }
    >
      <div className="space-y-3" data-testid="new-task-dialog">
        {doneId ? (
          <p className="text-sm text-text">
            Task created. Find it under Tasks — run it now or change when it fires.
          </p>
        ) : (
          <>
            <Field label="Name" htmlFor="new-task-name">
              <Input
                id="new-task-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder="e.g. Morning price check"
                data-testid="new-task-name"
              />
            </Field>
            <Field
              label="Recording to replay"
              htmlFor="new-task-recording"
              hint="A task replays a recording. Pick one, or record a new one first."
            >
              <div className="flex gap-2">
                <Select
                  id="new-task-recording"
                  value={recordingId}
                  onChange={(event) => setRecordingId(event.target.value)}
                  data-testid="new-task-recording"
                >
                  <option value="">Choose a recording...</option>
                  {recordings.map((entry) => (
                    <option key={entry.recordingId} value={entry.recordingId}>
                      {entry.name} · {entry.steps.length} steps
                    </option>
                  ))}
                </Select>
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={onRecordNew}
                  data-testid="new-task-record"
                  title="Record using a browser, then come back and pick it here"
                >
                  <Video size={12} aria-hidden="true" /> Record new
                </Button>
              </div>
            </Field>
            <div className="flex items-center gap-3">
              <Switch
                checked={scheduled}
                onChange={setScheduled}
                label="Run on a schedule"
              />
              <span className="text-sm text-text">Run on a schedule</span>
            </div>
            {scheduled ? (
              <div>
                <p className="mb-1 block text-xs font-medium text-muted">When</p>
                <WhenPicker onChange={setWhen} testIdPrefix="new-task" />
              </div>
            ) : null}
            {needsProvider ? (
              <p className="text-xs text-muted">
                Connect an AI provider first (Workflows → AI providers), then create the task.
              </p>
            ) : null}
            {error ? <p className="text-xs text-danger">{error}</p> : null}
          </>
        )}
      </div>
    </Modal>
  );
}
