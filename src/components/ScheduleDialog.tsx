import { useEffect, useState } from "react";

import { useTaskStore } from "../stores/taskStore";
import type { ScheduleRequest, TaskDefinition } from "../types";
import { Button, Modal } from "./ui";
import { WhenPicker } from "./WhenPicker";

/**
 * Shared schedule editor used by task rows, the Schedules tab, and anywhere
 * else that needs to attach or change a task's WHEN. Mounted only while open
 * so the picker starts fresh and a failed save keeps the dialog (and its
 * error) visible instead of collapsing.
 */
export function ScheduleDialog({
  task,
  onClose,
}: {
  task: TaskDefinition;
  onClose: () => void;
}) {
  const [when, setWhen] = useState<ScheduleRequest | null>(null);
  const [saving, setSaving] = useState(false);
  const error = useTaskStore((state) => state.error);

  useEffect(() => {
    const store = useTaskStore.getState();
    if (typeof store.clearError === "function") store.clearError();
  }, [task.id]);

  const save = async () => {
    if (!when) return;
    setSaving(true);
    try {
      const ok = await useTaskStore.getState().setSchedule(task.id, when);
      if (ok) onClose();
    } finally {
      setSaving(false);
    }
  };

  const changing = task.schedule != null;

  return (
    <Modal
      open
      onClose={onClose}
      title={changing ? `Change schedule for "${task.name}"` : `Schedule "${task.name}"`}
      footer={
        <>
          <Button variant="secondary" size="sm" onClick={onClose} disabled={saving}>
            Cancel
          </Button>
          <Button
            size="sm"
            onClick={() => void save()}
            disabled={!when || saving}
            data-testid={`schedule-save-${task.id}`}
          >
            {saving ? "Saving..." : changing ? "Save schedule" : "Schedule task"}
          </Button>
        </>
      }
    >
      <div data-testid={`schedule-dialog-${task.id}`}>
        {error ? (
          <p
            role="alert"
            data-testid={`schedule-error-${task.id}`}
            className="mb-3 rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger"
          >
            {error}
          </p>
        ) : null}
        <div data-testid={`schedule-form-${task.id}`}>
          <WhenPicker
            initial={task.schedule ?? null}
            onChange={setWhen}
            testIdPrefix={`schedule-${task.id}`}
          />
        </div>
      </div>
    </Modal>
  );
}
