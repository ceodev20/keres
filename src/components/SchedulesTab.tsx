import { useMemo, useState } from "react";
import { CalendarClock, Cloud, ListPlus, Play, Trash2 } from "lucide-react";

import { formatRun, scheduleSummary } from "../lib/scheduleFormat";
import { useTaskStore } from "../stores/taskStore";
import { cloudCopyFor, copyTaskToCloud } from "../services/cloud";
import type { TaskDefinition } from "../types";
import { Badge, Button, Card, ConfirmDialog, toast } from "./ui";
import { EmptyState } from "./EmptyState";
import { ScheduleEditor } from "./ScheduleEditor";

/**
 * Schedules view: every task that runs on a schedule, one row each. This is a
 * projection over tasks (schedules live inside their task) — no separate
 * schedule objects, and nothing here jumps to another tab: editing happens
 * inline in the row, and creating starts the task dialog in place.
 */
export function SchedulesTab({ onNewTask }: { onNewTask: () => void }) {
  const tasks = useTaskStore((state) => state.tasks);
  const busyId = useTaskStore((state) => state.busyId);
  const [deleteTarget, setDeleteTarget] = useState<TaskDefinition | null>(null);

  const scheduled = useMemo(() => tasks.filter((task) => task.schedule != null), [tasks]);

  if (scheduled.length === 0) {
    return (
      <EmptyState
        icon={<CalendarClock size={20} aria-hidden="true" />}
        title="No schedules yet"
        description="Create a task with a schedule — daily, weekly, or once — right here."
        action={
          <Button size="sm" variant="secondary" onClick={onNewTask}>
            <ListPlus size={12} aria-hidden="true" /> New schedule
          </Button>
        }
      />
    );
  }

  return (
    <div className="space-y-3" data-testid="schedules-tab">
      <p className="px-1 text-xs text-muted">
        Your schedules on this computer. Pause one, run it now, or change when it fires. Delete
        removes the schedule only.
      </p>
      <ul className="space-y-2">
        {scheduled.map((task) => (
          <ScheduleRow
            key={task.id}
            task={task}
            busy={busyId === task.id}
            onDelete={() => setDeleteTarget(task)}
          />
        ))}
      </ul>
      <ConfirmDialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => {
          const target = deleteTarget;
          setDeleteTarget(null);
          if (!target) return;
          void useTaskStore
            .getState()
            .remove(target.id)
            .then((ok) => {
              if (!ok) {
                toast("error", useTaskStore.getState().error ?? "Could not delete the task.");
              }
            });
        }}
        title={`Delete "${deleteTarget?.name ?? "task"}"?`}
        confirmLabel="Delete task"
        message={<>The task and its schedule will be removed. This cannot be undone.</>}
      />
    </div>
  );
}

function ScheduleRow({
  task,
  busy,
  onDelete,
}: {
  task: TaskDefinition;
  busy: boolean;
  onDelete: () => void;
}) {
  const store = useTaskStore.getState();
  const allTasks = useTaskStore((state) => state.tasks);
  const [cloudBusy, setCloudBusy] = useState(false);
  const inCloud =
    task.executionTarget === "cloud" || cloudCopyFor(allTasks, task.id, "schedule") !== undefined;
  const copyCloud = async () => {
    setCloudBusy(true);
    try {
      await copyTaskToCloud(task, "schedule");
      await useTaskStore.getState().load();
      toast(
        "success",
        `"${task.name}" copied to the cloud. The local schedule is off — start the cloud copy in Cloud → Schedules.`,
      );
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not copy to the cloud.");
    } finally {
      setCloudBusy(false);
    }
  };
  const [editing, setEditing] = useState(false);
  const paused = task.schedule?.paused ?? false;
  const nextRun = task.schedule?.nextRunAtMs ?? null;

  const toggle = () => {
    if (paused) void store.resumeSchedule(task.id);
    else void store.pauseSchedule(task.id);
  };

  return (
    <li>
      <Card data-testid={`schedule-row-${task.id}`}>
        <div className="flex flex-wrap items-center gap-3 px-4 py-3">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <p className="truncate text-sm font-medium text-text">{task.name}</p>
              {paused ? <Badge tone="neutral">Off</Badge> : <Badge tone="success">On</Badge>}
            </div>
            <p className="mt-1 truncate text-xs text-muted">
              {scheduleSummary(task) ?? "Custom schedule"}
              {nextRun && !paused ? ` · next ${formatRun(nextRun)}` : ""}
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              onClick={toggle}
              data-testid={`schedule-toggle-${task.id}`}
              title={paused ? "Switch this schedule back on" : "Switch this schedule off"}
            >
              {paused ? "Switch on" : "Switch off"}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              onClick={() => void store.run(task.id)}
              data-testid={`schedule-run-${task.id}`}
              title="Run now, outside the schedule"
            >
              <Play size={12} aria-hidden="true" /> Run now
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || cloudBusy || inCloud}
              onClick={() => void copyCloud()}
              data-testid={`schedule-cloud-${task.id}`}
              title={inCloud ? "Already copied to the cloud" : "Copy this schedule to the cloud"}
            >
              <Cloud size={12} aria-hidden="true" /> {inCloud ? "In cloud" : "Copy to cloud"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setEditing((value) => !value)}
              aria-expanded={editing}
              data-testid={`schedule-edit-${task.id}`}
              title="Change when this runs, right here"
            >
              <CalendarClock size={12} aria-hidden="true" /> {editing ? "Done" : "Change"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              disabled={busy}
              onClick={onDelete}
              data-testid={`schedule-delete-${task.id}`}
              title="Delete this task and schedule"
            >
              <Trash2 size={12} aria-hidden="true" /> Delete
            </Button>
          </div>
        </div>
        {editing ? (
          <div
            className="border-t border-line px-4 py-3"
            data-testid={`schedule-editor-${task.id}`}
          >
            <ScheduleEditor task={task} />
          </div>
        ) : null}
      </Card>
    </li>
  );
}
