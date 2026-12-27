import { useEffect, useState } from "react";

import { toKeresError } from "../../lib/errors";
import { getCloudStatus, pauseCloudSchedule, syncCloudSchedule } from "../../services/cloud";
import { useTaskStore } from "../../stores/taskStore";
import type { ScheduleRequest, TaskDefinition } from "../../types";
import { Button, Modal } from "../ui";
import { WhenPicker } from "../WhenPicker";

/**
 * Schedule editor for a Cloud task copy. Saves the local copy first (the
 * desktop scheduler ignores Cloud-target tasks), then syncs the authoritative
 * server schedule. Keeping the dialog open on failure prevents silent empty
 * schedules and makes the exact error visible.
 */
export function CloudScheduleDialog({
  task,
  startPaused = false,
  onClose,
  onSaved,
}: {
  task: TaskDefinition;
  startPaused?: boolean;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [when, setWhen] = useState<ScheduleRequest | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const storeError = useTaskStore((state) => state.error);

  useEffect(() => {
    const store = useTaskStore.getState();
    if (typeof store.clearError === "function") store.clearError();
  }, [task.id]);

  const save = async () => {
    if (!when) return;
    setSaving(true);
    setError("");
    try {
      const store = useTaskStore.getState();
      const ok = await store.setSchedule(task.id, when);
      if (!ok) {
        setError(store.error ?? "Could not save the schedule.");
        return;
      }
      await syncCloudSchedule(task.id);
      if (startPaused) {
        const status = await getCloudStatus();
        const schedule = (status.schedules ?? []).find((item) => item.taskId === task.id);
        if (schedule) await pauseCloudSchedule(schedule.scheduleId);
      }
      onSaved();
      onClose();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setSaving(false);
    }
  };

  const changing = task.schedule != null;
  const message = error || storeError;

  return (
    <Modal
      open
      onClose={onClose}
      title={
        changing ? `Change Cloud schedule for "${task.name}"` : `Schedule "${task.name}" in Cloud`
      }
      footer={
        <>
          <Button variant="secondary" size="sm" onClick={onClose} disabled={saving}>
            Cancel
          </Button>
          <Button
            size="sm"
            onClick={() => void save()}
            disabled={!when || saving}
            data-testid={`cloud-schedule-save-${task.id}`}
          >
            {saving ? "Saving..." : changing ? "Save schedule" : "Schedule in Cloud"}
          </Button>
        </>
      }
    >
      <div data-testid={`cloud-schedule-dialog-${task.id}`}>
        {message ? (
          <p
            role="alert"
            className="mb-3 rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger"
          >
            {message}
          </p>
        ) : null}
        <WhenPicker
          initial={task.schedule ?? null}
          onChange={setWhen}
          testIdPrefix={`cloud-schedule-${task.id}`}
        />
      </div>
    </Modal>
  );
}
