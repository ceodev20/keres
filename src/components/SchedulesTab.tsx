import { useMemo, useState } from "react";
import { CalendarClock, Cloud, ListPlus, Play, Square, Trash2 } from "lucide-react";

import { formatRun, scheduleSummary } from "../lib/scheduleFormat";
import { useTaskStore } from "../stores/taskStore";
import { cloudCopyFor, moveScheduleToCloudAndStart } from "../services/cloud";
import type { TaskDefinition } from "../types";
import { Badge, Button, Card, ConfirmDialog, toast } from "./ui";
import { EmptyState } from "./EmptyState";
import { ScheduleDialog } from "./ScheduleDialog";

/**
 * Schedules view: every task that runs on a schedule, one row each. This is a
 * projection over tasks (schedules live inside their task) - no separate
 * schedule objects, and nothing here jumps to another tab: editing opens the
 * shared schedule dialog in place, and creating starts the task dialog here.
 */
export function SchedulesTab({ onNewTask }: { onNewTask: () => void }) {
  const tasks = useTaskStore((state) => state.tasks);
  const busyId = useTaskStore((state) => state.busyId);
  const [deleteTarget, setDeleteTarget] = useState<TaskDefinition | null>(null);

  const scheduled = useMemo(
    () => tasks.filter((task) => task.schedule != null && task.executionTarget !== "cloud"),
    [tasks],
  );

  if (scheduled.length === 0) {
    return (
      <EmptyState
        icon={<CalendarClock size={20} aria-hidden="true" />}
        title="No scheduled tasks yet"
        description="Create a task with a schedule - daily, weekly, or once - right here."
        action={
          <Button size="sm" variant="secondary" onClick={onNewTask}>
            <ListPlus size={12} aria-hidden="true" /> New scheduled task
          </Button>
        }
      />
    );
  }

  return (
    <div className="space-y-3" data-testid="schedules-tab">
      <p className="px-1 text-xs text-muted">
        Your schedules on this computer. Pause one, run it now, or change when it fires. Delete
        removes the task and its schedule.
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
  const [editing, setEditing] = useState(false);
  const inCloud =
    task.executionTarget === "cloud" || cloudCopyFor(allTasks, task.id, "schedule") !== undefined;
  const copyCloud = async () => {
    setCloudBusy(true);
    try {
      await moveScheduleToCloudAndStart(task);
      await useTaskStore.getState().load();
      toast(
        "success",
        `"${task.name}" moved to Cloud and started. This computer no longer schedules it.`,
      );
    } catch (cause) {
      toast(
        "error",
        cause instanceof Error ? cause.message : "Could not move the schedule to the cloud.",
      );
    } finally {
      setCloudBusy(false);
    }
  };
  const paused = task.schedule?.paused ?? false;
  const ended = task.status === "expired";
  const off = paused || task.status === "disabled";
  const nextRun = task.schedule?.nextRunAtMs ?? null;

  const toggle = () => {
    if (task.status === "disabled") void store.enableSchedule(task.id);
    else if (paused) void store.resumeSchedule(task.id);
    else void store.pauseSchedule(task.id);
  };

  return (
    <li>
      <Card data-testid={`schedule-row-${task.id}`}>
        <div className="flex flex-wrap items-center gap-3 px-4 py-3">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <p className="truncate text-sm font-medium text-text">{task.name}</p>
              {ended ? (
                <Badge tone="neutral">Ended</Badge>
              ) : off ? (
                <Badge tone="neutral">Off</Badge>
              ) : (
                <Badge tone="success">On</Badge>
              )}
            </div>
            <p className="mt-1 truncate text-xs text-muted">
              {scheduleSummary(task) ?? "Custom schedule"}
              {nextRun && !paused && task.status === "scheduled"
                ? ` · next ${formatRun(nextRun)}`
                : ended
                  ? " · ended"
                  : ""}
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-1">
            {["queued", "running", "paused", "retrying", "cancelling"].includes(task.status) ? (
              <Button
                variant="secondary"
                size="sm"
                disabled={busy || task.status === "cancelling"}
                onClick={() => void store.cancel(task.id)}
                data-testid={`schedule-stop-${task.id}`}
                title="Stop this active run"
              >
                <Square size={12} aria-hidden="true" />{" "}
                {task.status === "cancelling" ? "Stopping..." : "Stop"}
              </Button>
            ) : null}
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || ended}
              onClick={toggle}
              data-testid={`schedule-toggle-${task.id}`}
              title={
                ended
                  ? "This schedule has ended"
                  : off
                    ? "Switch this schedule back on"
                    : "Switch this schedule off"
              }
            >
              {ended ? "Ended" : off ? "Switch on" : "Switch off"}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy}
              onClick={() => {
                void store.run(task.id).then((ok) => {
                  if (ok) toast("success", `"${task.name}" started.`);
                  else {
                    toast(
                      "error",
                      useTaskStore.getState().error ?? `Could not start "${task.name}".`,
                    );
                  }
                });
              }}
              data-testid={`schedule-run-${task.id}`}
              title="Run now, outside the schedule"
            >
              <Play size={12} aria-hidden="true" /> {busy ? "Starting..." : "Run now"}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              disabled={busy || cloudBusy || inCloud}
              onClick={() => void copyCloud()}
              data-testid={`schedule-cloud-${task.id}`}
              title={
                inCloud
                  ? "This schedule is already in the cloud"
                  : "Move and start this schedule in the cloud"
              }
            >
              <Cloud size={12} aria-hidden="true" /> {inCloud ? "In cloud" : "Move & start"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setEditing(true)}
              data-testid={`schedule-edit-${task.id}`}
              title="Change when this runs, right here"
            >
              <CalendarClock size={12} aria-hidden="true" />{" "}
              {ended ? "Schedule again" : "Change"}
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
          <ScheduleDialog task={task} onClose={() => setEditing(false)} />
        ) : null}
      </Card>
    </li>
  );
}
