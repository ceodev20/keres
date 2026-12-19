import { useState } from "react";
import { CalendarPlus, Pause, Play, Power, PowerOff, Trash2 } from "lucide-react";

import { useTaskStore } from "../stores/taskStore";
import { scheduleSummary } from "../lib/scheduleFormat";
import type { TaskDefinition } from "../types";
import { Button } from "./ui";
import { ScheduleDialog } from "./ScheduleDialog";

const ACTIVE_STATUSES = new Set([
  "queued",
  "running",
  "paused",
  "cancelling",
  "retrying",
]);

const FINISHED_STATUSES = new Set(["completed", "failed", "cancelled", "expired"]);

function IconButton({
  label,
  onClick,
  disabled,
  testId,
  children,
}: {
  label: string;
  onClick: () => void;
  disabled?: boolean;
  testId?: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      data-testid={testId}
      onClick={onClick}
      disabled={disabled}
      className="rounded-lg p-1.5 text-faint transition-colors hover:bg-surface hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500 disabled:opacity-40"
    >
      {children}
    </button>
  );
}

/**
 * The "When" control for a task row. Unscheduled tasks show a single
 * status-aware action ("Add schedule" / "Schedule again") that opens the
 * shared schedule dialog; scheduled tasks show one summary line (repeats +
 * next run) with pause / switch-off / change / remove actions. With
 * `allowEdit` off (compact rows) only the summary shows.
 */
export function ScheduleEditor({
  task,
  allowEdit = true,
}: {
  task: TaskDefinition;
  allowEdit?: boolean;
}) {
  const [dialogOpen, setDialogOpen] = useState(false);

  const schedule = task.schedule ?? null;
  const busy = useTaskStore((s) => s.busyId) === task.id;
  const active = ACTIVE_STATUSES.has(task.status);
  const finished = FINISHED_STATUSES.has(task.status);

  if (!schedule) {
    if (!allowEdit) return null;
    const label = finished ? "Schedule again" : "Add schedule";
    return (
      <div className="mt-1.5">
        <Button
          variant="ghost"
          size="sm"
          onClick={() => setDialogOpen(true)}
          disabled={active || busy}
          title={active ? "Stop the task before scheduling it" : undefined}
          data-testid={`schedule-open-${task.id}`}
        >
          <CalendarPlus size={13} aria-hidden="true" /> {label}
        </Button>
        {dialogOpen ? (
          <ScheduleDialog task={task} onClose={() => setDialogOpen(false)} />
        ) : null}
      </div>
    );
  }

  const summary = scheduleSummary(task);
  const nextRun = schedule.nextRunAtMs ?? null;
  const store = useTaskStore.getState();

  return (
    <div
      className="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 rounded-lg bg-surface2 px-3 py-1.5 text-xs"
      data-testid={`schedule-${task.id}`}
    >
      <p className="min-w-0 flex-1 font-medium text-text" title={summary ?? undefined}>
        {summary}
        {schedule.paused ? " - paused" : ""}
        {task.status === "disabled" ? " - switched off" : ""}
        {task.status === "expired" ? " - ended" : ""}
        {nextRun && task.status === "scheduled" && !schedule.paused ? (
          <span className="font-normal text-muted">
            {" "}
            · Next{" "}
            {new Date(nextRun).toLocaleString(undefined, {
              weekday: "short",
              hour: "2-digit",
              minute: "2-digit",
              month: "short",
              day: "numeric",
            })}
          </span>
        ) : null}
      </p>
      {allowEdit && active ? (
        <span className="shrink-0 text-faint">
          Running - schedule actions return when it finishes
        </span>
      ) : null}
      {allowEdit && !active ? (
        <div className="flex shrink-0 items-center">
          {task.status === "scheduled" && !schedule.paused ? (
            <IconButton
              label="Pause schedule"
              testId={`schedule-pause-${task.id}`}
              onClick={() => void store.pauseSchedule(task.id)}
              disabled={busy}
            >
              <Pause size={13} aria-hidden="true" />
            </IconButton>
          ) : null}
          {task.status === "scheduled" && schedule.paused ? (
            <IconButton
              label="Resume schedule"
              testId={`schedule-resume-${task.id}`}
              onClick={() => void store.resumeSchedule(task.id)}
              disabled={busy}
            >
              <Play size={13} aria-hidden="true" />
            </IconButton>
          ) : null}
          {task.status === "scheduled" ? (
            <>
              <IconButton
                label="Change schedule"
                testId={`schedule-change-${task.id}`}
                onClick={() => setDialogOpen(true)}
                disabled={busy}
              >
                <CalendarPlus size={13} aria-hidden="true" />
              </IconButton>
              <IconButton
                label="Switch schedule off"
                testId={`schedule-disable-${task.id}`}
                onClick={() => void store.disableSchedule(task.id)}
                disabled={busy}
              >
                <PowerOff size={13} aria-hidden="true" />
              </IconButton>
            </>
          ) : null}
          {task.status === "disabled" ? (
            <IconButton
              label="Switch schedule on"
              testId={`schedule-enable-${task.id}`}
              onClick={() => void store.enableSchedule(task.id)}
              disabled={busy}
            >
              <Power size={13} aria-hidden="true" />
            </IconButton>
          ) : null}
          {task.status === "expired" ? (
            <IconButton
              label="Schedule again"
              testId={`schedule-again-${task.id}`}
              onClick={() => setDialogOpen(true)}
              disabled={busy}
            >
              <CalendarPlus size={13} aria-hidden="true" />
            </IconButton>
          ) : null}
          {task.status === "scheduled" ||
          task.status === "disabled" ||
          task.status === "expired" ? (
            <IconButton
              label="Remove schedule"
              testId={`schedule-clear-${task.id}`}
              onClick={() => void store.clearSchedule(task.id)}
              disabled={busy}
            >
              <Trash2 size={13} aria-hidden="true" />
            </IconButton>
          ) : null}
        </div>
      ) : null}
      {dialogOpen ? (
        <ScheduleDialog task={task} onClose={() => setDialogOpen(false)} />
      ) : null}
    </div>
  );
}
