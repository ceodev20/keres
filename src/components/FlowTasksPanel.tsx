import { useEffect, useState } from "react";
import { ListPlus, Loader2, Play, Trash2, Video } from "lucide-react";

import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";
import type { HumanRecording } from "../types";
import { Badge, Button, Card, ConfirmDialog, toast } from "./ui";
import { NewTaskDialog } from "./NewTaskDialog";

/**
 * Captured flows are drafts, not a third kind of task. They stay visible at
 * the top of Tasks so a recording is never stranded, but the primary action
 * is to review it and save a real task.
 */
export function FlowTasksPanel() {
  const recordings = useHumanRecordingStore((state) => state.recordings);
  const loaded = useHumanRecordingStore((state) => state.loaded);
  const loadRecordings = useHumanRecordingStore((state) => state.load);
  const tasks = useTaskStore((state) => state.tasks);
  const profiles = useProfileStore((state) => state.profiles);
  const loadProfiles = useProfileStore((state) => state.load);
  const [saving, setSaving] = useState<HumanRecording | null>(null);
  const [deleting, setDeleting] = useState<HumanRecording | null>(null);
  const [runningId, setRunningId] = useState<string | null>(null);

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
      toast("error", useHumanRecordingStore.getState().error ?? "Could not delete the capture.");
  };

  const runNow = async (recording: HumanRecording) => {
    setRunningId(recording.recordingId);
    try {
      await useHumanRecordingStore.getState().replay(recording.recordingId);
    } catch (cause) {
      toast("error", String((cause as Error)?.message ?? cause).slice(0, 160));
    } finally {
      setRunningId(null);
    }
  };

  return (
    <section className="space-y-2" data-testid="flow-tasks">
      <div className="px-1">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-muted">Captured flows</h3>
        <p className="mt-1 text-xs text-muted">
          Saved recordings that are not tasks yet. Review one to name it and save it as a task.
        </p>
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
                    <Badge tone="warning">Draft capture</Badge>
                  </div>
                  <p className="mt-0.5 truncate text-xs text-muted">
                    {profileName(recording.profileId)} · {recording.steps.length} steps · not a task
                    yet
                  </p>
                </div>
                <div className="flex shrink-0 items-center gap-1">
                  <Button
                    size="sm"
                    onClick={() => setSaving(recording)}
                    data-testid={`capture-save-${recording.recordingId}`}
                  >
                    <ListPlus size={12} aria-hidden="true" />
                    Review &amp; save
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={runningId === recording.recordingId}
                    onClick={() => void runNow(recording)}
                    title="Run this recording now without saving a task"
                  >
                    {runningId === recording.recordingId ? (
                      <Loader2 size={12} className="animate-spin" aria-hidden="true" />
                    ) : (
                      <Play size={12} aria-hidden="true" />
                    )}
                    Run now
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => setDeleting(recording)}
                    title="Delete this captured flow"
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
      {saving ? (
        <NewTaskDialog
          open
          allowSchedule={false}
          initialRecordingId={saving.recordingId}
          onClose={() => setSaving(null)}
          onCreated={() => setSaving(null)}
          onRecordNew={() => setSaving(null)}
        />
      ) : null}
      <ConfirmDialog
        open={deleting !== null}
        onClose={() => setDeleting(null)}
        onConfirm={() => {
          if (deleting) void removeRecording(deleting);
        }}
        title={`Delete "${deleting?.name ?? "capture"}"?`}
        confirmLabel="Delete capture"
        message={<>The recorded flow and its saved steps will be removed.</>}
      />
    </section>
  );
}
