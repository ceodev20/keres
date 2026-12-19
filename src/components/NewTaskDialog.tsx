import { useEffect, useState } from "react";
import { ListPlus, Video } from "lucide-react";

import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import { useTaskStore } from "../stores/taskStore";
import { useWatchStore } from "../stores/watchStore";
import { resolveRecordingOwner } from "../services/recordingTask";
import type { DeliveryChannel, HumanRecording, ScheduleRequest } from "../types";
import { Button, Field, Input, Modal, Select, Switch } from "./ui";
import { WhenPicker } from "./WhenPicker";
import { ScheduleAlertEditor } from "./ScheduleAlertEditor";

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
  startScheduled = false,
  initialRecordingId = "",
  allowSchedule = true,
}: {
  open: boolean;
  onClose: () => void;
  /** The new task exists: the parent shows it on the Tasks tab. */
  onCreated: (taskId: string) => void;
  /** The user wants to record first: the parent opens the recorder. */
  onRecordNew: () => void;
  /** Opened from Schedules: start with scheduling enabled. */
  startScheduled?: boolean;
  /** When false, scheduling is deferred until after the task exists. */
  allowSchedule?: boolean;
  /** Preselect a task flow when scheduling from an existing recording. */
  initialRecordingId?: string;
}) {
  const recordings = useHumanRecordingStore((state) => state.recordings);
  const loadRecordings = useHumanRecordingStore((state) => state.load);
  const watchDraft = useHumanRecorderDraft((state) => state.watchDraft);
  const watchDraftRecordingId = useHumanRecorderDraft((state) => state.watchDraftRecordingId);

  const [name, setName] = useState("");
  const [recordingId, setRecordingId] = useState("");
  const [scheduled, setScheduled] = useState(false);
  const [when, setWhen] = useState<ScheduleRequest | null>(null);
  const [saving, setSaving] = useState(false);
  const [doneId, setDoneId] = useState<string | null>(null);
  const [remoteAlerts, setRemoteAlerts] = useState(true);
  const [alertChannels, setAlertChannels] = useState<DeliveryChannel[]>([]);
  const [watchAfterCreate, setWatchAfterCreate] = useState(false);
  const [watchError, setWatchError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      void loadRecordings();

      const initial = useHumanRecordingStore
        .getState()
        .recordings.find((entry) => entry.recordingId === initialRecordingId);
      setName(initial?.name ?? "");
      setRecordingId(initial?.recordingId ?? "");
      setScheduled(startScheduled);
      setSaving(false);
      setDoneId(null);
      setRemoteAlerts(true);
      setAlertChannels([]);
    }
  }, [open, startScheduled, initialRecordingId, loadRecordings]);

  useEffect(() => {
    if (!open || !initialRecordingId || recordingId) return;
    const initial = recordings.find((entry) => entry.recordingId === initialRecordingId);
    if (initial) {
      setRecordingId(initial.recordingId);
      setName((current) => current || initial.name);
    }
  }, [open, initialRecordingId, recordingId, recordings]);

  const recording: HumanRecording | undefined = recordings.find(
    (entry) => entry.recordingId === recordingId,
  );
  const availableWatch =
    watchDraft && watchDraftRecordingId === recordingId ? watchDraft : null;
  const watchMatchesRecording = availableWatch !== null;
  useEffect(() => {
    if (!open) return;
    setWatchAfterCreate(watchMatchesRecording);
    setWatchError(null);
  }, [open, recordingId, watchMatchesRecording]);
  // Pure replays need no AI provider: when no agent exists, a local replay
  // owner is used. AI steps inside the workflow still need one at run time.
  const canSave = name.trim().length > 0 && recording !== undefined && !saving;
  const error = useTaskStore((state) => state.error);

  const save = async () => {
    if (!recording || !canSave) return;
    setSaving(true);
    try {
      const ownerId = await resolveRecordingOwner(recording);
      if (!ownerId) return;
      const tasks = useTaskStore.getState();
      const watch =
        watchAfterCreate && availableWatch
          ? { ...availableWatch, watcherId: `watch_${Date.now()}` }
          : null;
      const task =
        scheduled && when
          ? await tasks.scheduleRecordingReplay({
              name: name.trim(),
              agentId: ownerId,
              recordingId: recording.recordingId,
              schedule: when,
              delivery: {
                channels: alertChannels,
                remote: remoteAlerts,
              },
            })
          : await tasks.createRecordingReplay({
              name: name.trim(),
              agentId: ownerId,
              recordingId: recording.recordingId,
              ...(watch ? { watches: [watch] } : {}),
            });
      if (task) {
        setDoneId(task.id);
        if (watch) {
          const armed = await useWatchStore.getState().arm(task.id);
          if (!armed) {
            setWatchError(
              useWatchStore.getState().error ?? "Task created, but the watch could not start.",
            );
          }
        }
      }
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
          {startScheduled ? "New schedule" : "New task"}
        </span>
      }
      footer={
        doneId ? (
          <Button size="sm" onClick={() => onCreated(doneId)}>
            {startScheduled ? "Show the schedule" : "Show the task"}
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
              {saving ? "Creating..." : startScheduled ? "Create schedule" : "Create task"}
            </Button>
          </div>
        )
      }
    >
      <div className="space-y-3" data-testid="new-task-dialog">
        {doneId ? (
          <div className="space-y-2">
            <p className="text-sm text-text">
              {startScheduled
                ? "Schedule created. Find it under Schedules to run it now or change when it fires."
                : watchAfterCreate && availableWatch && !watchError
                  ? "Task created and watching. Find it under Tasks to run it or manage the watch."
                  : "Task created. Find it under Tasks to run it now."}
            </p>
            {watchError ? <p className="text-xs text-danger">{watchError}</p> : null}
          </div>
        ) : (
          <>
            <Field label={startScheduled ? "Schedule name" : "Name"} htmlFor="new-task-name">
              <Input
                id="new-task-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder="e.g. Morning price check"
                data-testid="new-task-name"
              />
            </Field>
            {startScheduled ? (
              <div className="rounded-xl border border-line bg-surface2/60 px-3 py-2.5">
                <p className="text-[11px] font-semibold uppercase tracking-wide text-muted">
                  Schedule summary
                </p>
                <p className="mt-1 text-sm font-medium text-text">
                  {recording?.name ?? "Choose a task flow below"}
                </p>
                <p className="mt-1 text-[11px] leading-relaxed text-muted">
                  {remoteAlerts ? "Keres Remote alerts on" : "Keres Remote alerts off"}
                  {alertChannels.length > 0
                    ? ` · ${alertChannels.length} connected app${alertChannels.length === 1 ? "" : "s"}`
                    : " · no other apps yet"}
                </p>
              </div>
            ) : null}
            <Field
              label="Task flow"
              htmlFor="new-task-recording"
              hint="A task runs a browser flow. Flows can include recorded actions, scripts, and AI decisions."
            >
              <div className="flex gap-2">
                <Select
                  id="new-task-recording"
                  value={recordingId}
                  onChange={(event) => setRecordingId(event.target.value)}
                  data-testid="new-task-recording"
                >
                  <option value="">Choose a saved flow...</option>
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
            {availableWatch ? (
              <div
                className="rounded-xl border border-brand-500/30 bg-brand-500/5 px-3 py-2.5"
                data-testid="new-task-watch"
              >
                <div className="flex items-center gap-3">
                  <Switch
                    checked={watchAfterCreate}
                    onChange={(next) => {
                      setWatchAfterCreate(next);
                      setWatchError(null);
                    }}
                    label="Watch this page"
                  />
                  <div className="min-w-0">
                    <p className="text-sm font-medium text-text">Watch this page</p>
                    <p
                      className="truncate text-[11px] text-muted"
                      
                    >
                      New items in the watched area
                    </p>
                  </div>
                </div>
                {watchError ? <p className="mt-1 text-xs text-danger">{watchError}</p> : null}
              </div>
            ) : null}
            {!startScheduled && allowSchedule ? (
              <div className="flex items-center gap-3">
                <Switch checked={scheduled} onChange={setScheduled} label="Run on a schedule" />
                <span className="text-sm text-text">Run on a schedule</span>
              </div>
            ) : null}
            {scheduled && allowSchedule ? (
              <div className="space-y-3">
                <div>
                  <p className="mb-1 block text-xs font-medium text-muted">When</p>
                  <WhenPicker onChange={setWhen} testIdPrefix="new-task" />
                </div>
                <div>
                  <p className="mb-1 block text-xs font-medium text-muted">Alert destinations</p>
                  <ScheduleAlertEditor
                    remote={remoteAlerts}
                    onRemoteChange={setRemoteAlerts}
                    channels={alertChannels}
                    onChannelsChange={setAlertChannels}
                  />
                </div>
              </div>
            ) : null}
            {error ? <p className="text-xs text-danger">{error}</p> : null}
          </>
        )}
      </div>
    </Modal>
  );
}

