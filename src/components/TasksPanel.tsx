import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  ChevronDown,
  ChevronRight,
  CircleCheck,
  CircleX,
  Copy,
  ListChecks,
  Pause,
  Play,
  Square,
  Trash2,
} from "lucide-react";

import { Badge, Card, ConfirmDialog } from "./ui";
import { DeliveryEditor } from "./DeliveryEditor";
import { EmptyState } from "./EmptyState";
import { ScheduleEditor } from "./ScheduleEditor";
import { useTaskStore } from "../stores/taskStore";
import type { AgentSummary, TaskDefinition, TaskStatus } from "../types";

const STATUS_LABELS: Record<TaskStatus, string> = {
  draft: "Draft",
  ready: "Ready",
  scheduled: "Scheduled",
  disabled: "Off",
  expired: "Ended",
  queued: "Queued",
  running: "Running",
  paused: "Paused",
  cancelling: "Cancelling",
  retrying: "Retrying",
  completed: "Completed",
  failed: "Failed",
  cancelled: "Cancelled",
};

const STATUS_TONES: Record<TaskStatus, "neutral" | "brand" | "success" | "warning" | "danger"> = {
  draft: "neutral",
  ready: "brand",
  scheduled: "brand",
  disabled: "neutral",
  expired: "neutral",
  queued: "brand",
  running: "success",
  paused: "warning",
  cancelling: "warning",
  retrying: "warning",
  completed: "success",
  failed: "danger",
  cancelled: "neutral",
};

function isActive(status: TaskStatus): boolean {
  return (
    status === "queued" ||
    status === "running" ||
    status === "paused" ||
    status === "cancelling" ||
    status === "retrying"
  );
}

/**
 * History-only view: an agent is the single entity the user configures; its
 * runs/jobs live here. There is intentionally NO second prompt input here —
 * the one prompt lives on the agent's run panel (AgentDetail + quick run on
 * the card). This resolves the "two prompts doing the same thing" confusion.
 */
export function TasksPanel({
  agents,
  filterAgentId,
  compact = false,
}: {
  agents: AgentSummary[];
  /** When set, show only tasks for this agent. */
  filterAgentId?: string | null;
  compact?: boolean;
}) {
  const { tasks, loading, load, initTaskEvents } = useTaskStore();
  const [deleteTarget, setDeleteTarget] = useState<TaskDefinition | null>(null);

  useEffect(() => {
    void initTaskEvents();
    void load();
  }, [initTaskEvents, load]);

  const visible = useMemo(
    () => (filterAgentId ? tasks.filter((t) => t.agentId === filterAgentId) : tasks),
    [tasks, filterAgentId],
  );

  const { active, scheduled, drafts, finished } = useMemo(() => {
    const activeTasks = visible.filter((task) => isActive(task.status));
    const scheduledTasks = visible.filter(
      (task) => task.status === "scheduled" || task.status === "disabled",
    );
    const draftTasks = visible.filter((task) => task.status === "draft" || task.status === "ready");
    const finishedTasks = visible.filter(
      (task) =>
        task.status === "completed" ||
        task.status === "failed" ||
        task.status === "cancelled" ||
        task.status === "expired",
    );
    return {
      active: activeTasks,
      scheduled: scheduledTasks,
      finished: finishedTasks,
      drafts: draftTasks,
    };
  }, [visible]);

  const agentName = (id: string) => agents.find((agent) => agent.id === id)?.name ?? "agent";

  if (loading && visible.length === 0) {
    return <p className="px-1 text-sm text-muted">Loading history...</p>;
  }

  // Compact inline usage (inside an agent card / detail): no section headers for empty groups.
  if (compact && visible.length === 0) {
    return (
      <p className="rounded-lg bg-surface2 px-3 py-2 text-xs text-muted">
        No jobs yet — run this agent with a goal and history will appear here.
      </p>
    );
  }

  return (
    <div className="space-y-4" data-testid="tasks-panel">
      {filterAgentId ? null : (
        <p className="px-1 text-xs text-muted">
          Jobs are runs of an agent. Give an agent a goal on its page — Keres keeps retries and
          history here.
        </p>
      )}

      {active.length > 0 ? (
        <section className="space-y-2">
          <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">Active</h3>
          <ul className="space-y-2">
            {active.map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                agentName={agentName(task.agentId)}
                onDelete={() => setDeleteTarget(task)}
                compact={compact}
              />
            ))}
          </ul>
        </section>
      ) : null}

      {scheduled.length > 0 ? (
        <section className="space-y-2">
          <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">Scheduled</h3>
          <ul className="space-y-2">
            {scheduled.map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                agentName={agentName(task.agentId)}
                onDelete={() => setDeleteTarget(task)}
                compact={compact}
              />
            ))}
          </ul>
        </section>
      ) : null}

      {drafts.length > 0 ? (
        <section className="space-y-2">
          <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">Saved</h3>
          <ul className="space-y-2">
            {drafts.map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                agentName={agentName(task.agentId)}
                onDelete={() => setDeleteTarget(task)}
                compact={compact}
              />
            ))}
          </ul>
        </section>
      ) : null}

      {finished.length > 0 ? (
        <section className="space-y-2">
          <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">History</h3>
          <ul className="space-y-2">
            {finished.map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                agentName={agentName(task.agentId)}
                onDelete={() => setDeleteTarget(task)}
                compact={compact}
              />
            ))}
          </ul>
        </section>
      ) : null}

      {visible.length === 0 ? (
        <EmptyState
          icon={<ListChecks size={20} aria-hidden="true" />}
          title={filterAgentId ? "No jobs for this agent yet" : "No jobs yet"}
          description={
            filterAgentId
              ? "Run this agent with a goal — Keres keeps retries and history here."
              : "Runs of your agents will appear here with retries and history."
          }
        />
      ) : null}

      <ConfirmDialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (deleteTarget) void useTaskStore.getState().remove(deleteTarget.id);
          setDeleteTarget(null);
        }}
        title={`Delete "${deleteTarget?.name ?? "job"}"?`}
        confirmLabel="Delete job"
        message={<>The job and its attempt history will be removed. Agents are not touched.</>}
      />
    </div>
  );
}

function TaskRow({
  task,
  agentName,
  onDelete,
  compact = false,
}: {
  task: TaskDefinition;
  agentName: string;
  onDelete: () => void;
  compact?: boolean;
}) {
  const busy = useTaskStore((state) => state.busyId) === task.id;
  const attempts = useTaskStore((state) => state.attemptsByTask[task.id]);
  const loadAttempts = useTaskStore((state) => state.loadAttempts);
  const [expanded, setExpanded] = useState(false);

  useEffect(() => {
    if (expanded) void loadAttempts(task.id, true);
  }, [expanded, task.id, loadAttempts]);

  const terminal =
    task.status === "completed" ||
    task.status === "failed" ||
    task.status === "cancelled" ||
    task.status === "expired";

  const scheduleable =
    task.status === "draft" ||
    task.status === "ready" ||
    task.status === "scheduled" ||
    task.status === "disabled" ||
    task.status === "expired";

  const isReplay = task.executionTarget === "recording";

  return (
    <li>
      <Card data-testid={`task-row-${task.id}`}>
        <div className={compact ? "px-3 py-2.5" : "px-4 py-3"}>
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <Badge tone={STATUS_TONES[task.status]} testId={`task-status-${task.id}`}>
                  {STATUS_LABELS[task.status]}
                </Badge>
                {isReplay ? <Badge tone="neutral">Replay</Badge> : null}
                <p className="truncate text-sm font-medium text-text">{task.name}</p>
              </div>
              <p className="mt-1 truncate text-xs text-muted" title={`${agentName} · ${task.goal}`}>
                {agentName}
                {isReplay ? " · recorded replay" : ""}
                {task.instructions ? " · with instructions" : ""}
                {task.retry.maxAttempts > 1 ? ` · up to ${task.retry.maxAttempts} attempts` : ""}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              {task.status === "running" ? (
                <>
                  <IconAction
                    label="Pause"
                    onClick={() => void useTaskStore.getState().pause(task.id)}
                    disabled={busy}
                  >
                    <Pause size={14} aria-hidden="true" />
                  </IconAction>
                  <IconAction
                    label="Cancel"
                    onClick={() => void useTaskStore.getState().cancel(task.id)}
                    disabled={busy}
                  >
                    <Square size={14} aria-hidden="true" />
                  </IconAction>
                </>
              ) : null}
              {task.status === "paused" ? (
                <>
                  <IconAction
                    label="Resume"
                    onClick={() => void useTaskStore.getState().resume(task.id)}
                    disabled={busy}
                  >
                    <Play size={14} aria-hidden="true" />
                  </IconAction>
                  <IconAction
                    label="Cancel"
                    onClick={() => void useTaskStore.getState().cancel(task.id)}
                    disabled={busy}
                  >
                    <Square size={14} aria-hidden="true" />
                  </IconAction>
                </>
              ) : null}
              {terminal ||
              task.status === "ready" ||
              task.status === "draft" ||
              task.status === "scheduled" ? (
                <IconAction
                  label="Run again"
                  onClick={() => void useTaskStore.getState().run(task.id)}
                  disabled={busy}
                >
                  <Play size={14} aria-hidden="true" />
                </IconAction>
              ) : null}
              <IconAction
                label="Duplicate"
                onClick={() => void useTaskStore.getState().duplicate(task.id)}
                disabled={busy}
              >
                <Copy size={14} aria-hidden="true" />
              </IconAction>
              {!isActive(task.status) ? (
                <IconAction label="Delete job" onClick={onDelete} disabled={busy}>
                  <Trash2 size={14} aria-hidden="true" />
                </IconAction>
              ) : null}
              <IconAction
                label={expanded ? "Hide history" : "Show history"}
                onClick={() => setExpanded((value) => !value)}
                testId={`task-history-toggle-${task.id}`}
              >
                {expanded ? (
                  <ChevronDown size={14} aria-hidden="true" />
                ) : (
                  <ChevronRight size={14} aria-hidden="true" />
                )}
              </IconAction>
            </div>
          </div>

          {scheduleable ? <ScheduleEditor task={task} allowEdit={!compact} /> : null}

          {!compact ? <DeliveryEditor task={task} /> : null}

          {expanded ? (
            <div
              className="mt-3 space-y-1.5 border-t border-line pt-3"
              data-testid={`task-history-${task.id}`}
            >
              {(attempts ?? []).length === 0 ? (
                <p className="text-xs text-muted">No attempts recorded yet.</p>
              ) : (
                (attempts ?? []).map((attempt) => (
                  <div
                    key={attempt.attemptId}
                    className="flex items-start gap-2 text-xs"
                    data-testid={`task-attempt-${attempt.attemptNumber}`}
                  >
                    {attempt.status === "completed" ? (
                      <CircleCheck
                        size={13}
                        className="mt-0.5 shrink-0 text-success"
                        aria-hidden="true"
                      />
                    ) : (
                      <CircleX
                        size={13}
                        className="mt-0.5 shrink-0 text-danger"
                        aria-hidden="true"
                      />
                    )}
                    <div className="min-w-0 flex-1">
                      <p className="font-medium text-text">
                        Attempt {attempt.attemptNumber} · {attempt.status.replace("_", " ")}
                        {attempt.trigger?.source === "scheduled" ? " · scheduled" : ""}
                        {attempt.startedAtMs
                          ? ` · ${new Date(attempt.startedAtMs).toLocaleTimeString()}`
                          : ""}
                      </p>
                      {attempt.resultSummary ? (
                        <p className="mt-0.5 line-clamp-2 text-muted">{attempt.resultSummary}</p>
                      ) : null}
                      {attempt.error?.message ? (
                        <p className="mt-0.5 line-clamp-2 text-danger-strong dark:text-danger">
                          {attempt.error.message}
                        </p>
                      ) : null}
                    </div>
                  </div>
                ))
              )}
            </div>
          ) : null}
        </div>
      </Card>
    </li>
  );
}

function IconAction({
  label,
  onClick,
  disabled,
  children,
  testId,
}: {
  label: string;
  onClick: () => void;
  disabled?: boolean;
  children: ReactNode;
  testId?: string;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      data-testid={testId}
      onClick={onClick}
      disabled={disabled}
      className="rounded-lg p-1.5 text-faint transition-colors hover:bg-surface2 hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500 disabled:opacity-40"
    >
      {children}
    </button>
  );
}
