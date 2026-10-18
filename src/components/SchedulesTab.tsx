import { useMemo, useState } from "react";
import { CalendarClock, ListPlus, Play } from "lucide-react";

import { formatRun, scheduleSummary } from "../lib/scheduleFormat";
import { useTaskStore } from "../stores/taskStore";
import type { TaskDefinition } from "../types";
import { Badge, Button, Card } from "./ui";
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

  const scheduled = useMemo(
    () => tasks.filter((task) => task.schedule != null),
    [tasks],
  );

  if (scheduled.length === 0) {
    return (
      <EmptyState
        icon={<CalendarClock size={20} aria-hidden="true" />}
        title="No schedules yet"
        description="Create a task with a schedule — daily, weekly, or once — right here."
        action={
          <Button size="sm" variant="secondary" onClick={onNewTask}>
            <ListPlus size={12} aria-hidden="true" /> New task
          </Button>
        }
      />
    );
  }

  return (
    <div className="space-y-3" data-testid="schedules-tab">
      <p className="px-1 text-xs text-muted">
        Every task that runs on its own. Switch one off, run it now, or change when it fires
        right here.
      </p>
      <ul className="space-y-2">
        {scheduled.map((task) => (
          <ScheduleRow key={task.id} task={task} busy={busyId === task.id} />
        ))}
      </ul>
    </div>
  );
}

function ScheduleRow({
  task,
  busy,
}: {
  task: TaskDefinition;
  busy: boolean;
}) {
  const store = useTaskStore.getState();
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
              {paused ? (
                <Badge tone="neutral">Off</Badge>
              ) : (
                <Badge tone="success">On</Badge>
              )}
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
              variant="ghost"
              size="sm"
              onClick={() => setEditing((value) => !value)}
              aria-expanded={editing}
              data-testid={`schedule-edit-${task.id}`}
              title="Change when this runs, right here"
            >
              <CalendarClock size={12} aria-hidden="true" /> {editing ? "Done" : "Change"}
            </Button>
          </div>
        </div>
        {editing ? (
          <div className="border-t border-line px-4 py-3" data-testid={`schedule-editor-${task.id}`}>
            <ScheduleEditor task={task} />
          </div>
        ) : null}
      </Card>
    </li>
  );
}
