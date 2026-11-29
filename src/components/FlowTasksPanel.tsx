import { useEffect, useState } from "react";
import { CalendarClock, CloudUpload, Loader2, Play, Trash2, Video } from "lucide-react";

import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";
import { copyRecordingToCloud } from "../services/recordingTask";
import type { HumanRecording } from "../types";
import { Badge, Button, Card, ConfirmDialog, toast } from "./ui";
import { NewTaskDialog } from "./NewTaskDialog";

/**
 * Recordings are tasks: a saved browser flow is a runnable task even before
 * someone adds a schedule. This section lists flows that do not yet have a
 * TaskDefinition, with the same two actions every task has: run now or
 * schedule. Creating a schedule promotes the flow into the normal task list.
 */
export function FlowTasksPanel() {
  const recordings = useHumanRecordingStore((state) => state.recordings);
  const loaded = useHumanRecordingStore((state) => state.loaded);
  const loadRecordings = useHumanRecordingStore((state) => state.load);
  const tasks = useTaskStore((state) => state.tasks);
  const profiles = useProfileStore((state) => state.profiles);
  const loadProfiles = useProfileStore((state) => state.load);
  const [scheduling, setScheduling] = useState<HumanRecording | null>(null);
  const [deleting, setDeleting] = useState<HumanRecording | null>(null);
  const [movingId, setMovingId] = useState<string | null>(null);

  useEffect(() => {
    void loadRecordings();
    void loadProfiles();
  }, [loadRecordings, loadProfiles]);

  const linked = new Set(
    tasks.map((task) => task.recordingId).filter((id): id is string => Boolean(id)),
  );
  const ready = recordings.filter((recording) => !linked.has(recording.recordingId));

  if (!loaded || ready.length === 0) return null;

  const profileName = (id: string) =>
    profiles.find((profile) => profile.id === id)?.name ?? "Profile";

  const removeRecording = async (recording: HumanRecording) => {
    setDeleting(null);
    const ok = await useHumanRecordingStore.getState().remove(recording.recordingId);
    if (!ok)
      toast("error", useHumanRecordingStore.getState().error ?? "Could not delete the task.");
  };

  const copyToCloud = async (recording: HumanRecording) => {
    setMovingId(recording.recordingId);
    try {
      await copyRecordingToCloud(recording);
      toast("success", `"${recording.name}" copied to the cloud.`);
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not copy to cloud.");
    } finally {
      setMovingId(null);
    }
  };

  const runNow = async (recording: HumanRecording) => {
    try {
      await useHumanRecordingStore.getState().replay(recording.recordingId);
    } catch (cause) {
      toast("error", String((cause as Error)?.message ?? cause).slice(0, 160));
    }
  };

  return (
    <section className="space-y-2" data-testid="flow-tasks">
      <div className="flex items-center justify-between gap-2 px-1">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-muted">Captured tasks</h3>
        <span className="text-xs text-muted">{ready.length} ready to schedule</span>
      </div>
      <ul className="space-y-2">
        {ready.map((recording) => (
          <li key={recording.recordingId}>
            <Card data-testid={`flow-task-${recording.recordingId}`}>
              <div className="flex flex-wrap items-center gap-3 px-4 py-3">
                <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-surface2 text-muted">
                  <Video size={15} aria-hidden="true" />
                </span>
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <p className="truncate text-sm font-medium text-text">{recording.name}</p>
                    <Badge tone="warning">Ready</Badge>
                  </div>
                  <p className="mt-0.5 truncate text-xs text-muted">
                    {profileName(recording.profileId)} · {recording.steps.length} steps · not
                    scheduled
                  </p>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => void runNow(recording)}
                    title="Run this browser flow now"
                  >
                    <Play size={12} aria-hidden="true" /> Run now
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={movingId === recording.recordingId}
                    onClick={() => void copyToCloud(recording)}
                    title="Copy this recorded task to the cloud"
                  >
                    {movingId === recording.recordingId ? (
                      <Loader2 size={12} className="animate-spin" aria-hidden="true" />
                    ) : (
                      <CloudUpload size={12} aria-hidden="true" />
                    )}
                    Copy to cloud
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => setScheduling(recording)}
                    title="Add a schedule to this task"
                  >
                    <CalendarClock size={12} aria-hidden="true" /> Schedule
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => setDeleting(recording)}
                    title="Delete this recorded task"
                    aria-label={`Delete ${recording.name}`}
                  >
                    <Trash2 size={13} aria-hidden="true" />
                  </Button>
                </div>
              </div>
            </Card>
          </li>
        ))}
      </ul>
      {scheduling ? (
        <NewTaskDialog
          open
          startScheduled
          initialRecordingId={scheduling.recordingId}
          onClose={() => setScheduling(null)}
          onCreated={() => setScheduling(null)}
          onRecordNew={() => setScheduling(null)}
        />
      ) : null}
      <ConfirmDialog
        open={deleting !== null}
        onClose={() => setDeleting(null)}
        onConfirm={() => {
          if (deleting) void removeRecording(deleting);
        }}
        title={`Delete "${deleting?.name ?? "task"}"?`}
        confirmLabel="Delete task"
        message={
          <>The recorded task and its saved steps will be removed. Scheduled copies are separate.</>
        }
      />
    </section>
  );
}
