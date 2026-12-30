import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useNavigate } from "react-router-dom";
import {
  ChevronDown,
  ChevronRight,
  CircleCheck,
  CircleX,
  Cloud,
  Eye,
  Plus,
  Copy,
  ListChecks,
  Loader2,
  Pause,
  Play,
  Square,
  SquarePen,
  Trash2,
  Webhook,
} from "lucide-react";

import { Badge, Button, Card, ConfirmDialog, toast } from "./ui";
import { EmptyState } from "./EmptyState";
import { LiveWatchSheet } from "./LiveWatchSheet";
import { WatchStatusBadge } from "./WatchStatusBadge";
import { useWatchStore } from "../stores/watchStore";
import { RunCost } from "./RunCost";
import { useTaskStore } from "../stores/taskStore";
import { CloudRunSheet } from "./cloud/CloudRunSheet";
import { ScheduleEditor } from "./ScheduleEditor";
import { LOCAL_REPLAY_AGENT_ID } from "../services/recordingTask";
import {
  getAttemptFailureArtifact,
  openAttemptFailurePage,
  type AttemptFailureArtifact,
} from "../services/task";
import type { AgentSummary, AttemptRecord, TaskDefinition, TaskStatus } from "../types";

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

function formatTaskCreated(ms: number | null | undefined): string {
  if (!ms || ms <= 0) return "Creation time unavailable";
  return new Date(ms).toLocaleString([], {
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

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
  scope = "history",
  onCreate,
}: {
  agents: AgentSummary[];
  /** When set, show only tasks for this agent. */
  filterAgentId?: string | null;
  compact?: boolean;
  /** all = every local task (including scheduled); history = latest runs only. */
  scope?: "all" | "history";
  onCreate?: () => void;
}) {
  const { tasks, loaded, load, initTaskEvents } = useTaskStore();
  const [deleteTarget, setDeleteTarget] = useState<TaskDefinition | null>(null);
  const [clearHistoryOpen, setClearHistoryOpen] = useState(false);
  const [cloudTask, setCloudTask] = useState<TaskDefinition | null>(null);
  const [watchTask, setWatchTask] = useState<TaskDefinition | null>(null);
  const watchStatuses = useWatchStore((state) => state.statuses);
  const loadWatches = useWatchStore((state) => state.loadAll);
  const initWatchEvents = useWatchStore((state) => state.initEvents);

  useEffect(() => {
    void initTaskEvents();
    void load();
    void initWatchEvents();
    void loadWatches();
  }, [initTaskEvents, load, initWatchEvents, loadWatches]);

  const visible = useMemo(() => {
    const scoped = filterAgentId ? tasks.filter((t) => t.agentId === filterAgentId) : tasks;
    // Cloud copies live in Cloud. The Tasks page shows every local task;
    // Schedules is the focused subset with schedule controls.
    if (scope === "all") return scoped.filter((task) => task.executionTarget !== "cloud");
    return scoped.filter((task) => !task.schedule && task.executionTarget !== "cloud");
  }, [tasks, filterAgentId, scope]);

  const finished = useMemo(
    () =>
      visible.filter(
        (task) =>
          task.status === "completed" ||
          task.status === "failed" ||
          task.status === "cancelled" ||
          task.status === "expired",
      ),
    [visible],
  );

  const agentFor = (id: string) => agents.find((agent) => agent.id === id);

  // Spinner only before the first fetch settles — an empty list renders
  // its empty state below, never a stuck "Loading...".
  if (!loaded) {
    return <p className="px-1 text-sm text-muted">Loading tasks...</p>;
  }

  // Compact inline usage (detail views): no section headers for empty groups.
  if (compact && visible.length === 0) {
    return (
      <p className="rounded-lg bg-surface2 px-3 py-2 text-xs text-muted">
        No runs yet — schedule this task and history will appear here.
      </p>
    );
  }

  return (
    <div className="space-y-4" data-testid="tasks-panel">
      {filterAgentId ? null : (
        <p className="px-1 text-xs text-muted">
          {scope === "all"
            ? "Every local task. Run it now, adjust its schedule, or manage its live watch. Schedules is the focused view."
            : "Your tasks and their latest run. Scheduled work lives in Schedules."}
        </p>
      )}

      {visible.length > 0 ? (
        <section className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-xs font-semibold tracking-wide text-muted uppercase">
              {filterAgentId ? "History" : scope === "all" ? "All tasks" : "Recent tasks"}
            </h3>
            {finished.length > 0 ? (
              <button
                type="button"
                className="text-[11px] font-medium text-muted hover:text-danger"
                onClick={() => setClearHistoryOpen(true)}
              >
                Clear history
              </button>
            ) : null}
          </div>
          <ul className="space-y-2">
            {visible.map((task) => (
              <TaskRow
                key={task.id}
                task={task}
                agentName={
                  task.agentId === LOCAL_REPLAY_AGENT_ID
                    ? "This computer"
                    : (agentFor(task.agentId)?.name ?? "agent")
                }
                onDelete={() => setDeleteTarget(task)}
                onCloud={() => setCloudTask(task)}
                onWatch={() => setWatchTask(task)}
                watchStatus={watchStatuses[task.id]}
                compact={compact}
                historyOnly={scope !== "all"}
              />
            ))}
          </ul>
        </section>
      ) : null}

      {visible.length === 0 ? (
        <EmptyState
          icon={<ListChecks size={20} aria-hidden="true" />}
          title={filterAgentId ? "No runs here yet" : "No tasks yet"}
          description={
            filterAgentId
              ? "Schedule this task — Keres keeps every run and its history here."
              : "Describe a task, capture your own steps, or use a saved capture. Schedules live in the Schedules tab."
          }
          action={
            !filterAgentId && onCreate ? (
              <Button size="sm" variant="secondary" onClick={onCreate}>
                <Plus size={12} aria-hidden="true" /> New task
              </Button>
            ) : undefined
          }
        />
      ) : null}

      <ConfirmDialog
        open={clearHistoryOpen}
        onClose={() => setClearHistoryOpen(false)}
        onConfirm={() => {
          setClearHistoryOpen(false);
          void (async () => {
            for (const task of finished) {
              const ok = await useTaskStore.getState().remove(task.id);
              if (!ok) {
                toast("error", useTaskStore.getState().error ?? "Could not clear history.");
                return;
              }
            }
            toast("success", "Task history cleared.");
          })();
        }}
        title="Clear task history?"
        confirmLabel="Clear history"
        message={
          <>Finished tasks and their run history will be removed. Active tasks are not touched.</>
        }
      />

      <ConfirmDialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => {
          // A refusal (a run started a heartbeat ago) must be loud — the
          // dialog closes either way, so a silent failure looks exactly
          // like a stale row that "didn't delete".
          const target = deleteTarget;
          setDeleteTarget(null);
          if (target) {
            void useTaskStore
              .getState()
              .remove(target.id)
              .then((ok) => {
                if (!ok) {
                  toast(
                    "error",
                    useTaskStore.getState().error ?? `Could not delete "${target.name}".`,
                  );
                }
              });
          }
        }}
        title={`Delete "${deleteTarget?.name ?? "task"}"?`}
        confirmLabel="Delete task"
        message={<>The task and its run history will be removed. Other tasks are not touched.</>}
      />
      <CloudRunSheet
        task={cloudTask}
        open={cloudTask !== null}
        onClose={() => setCloudTask(null)}
        onComplete={() => void useTaskStore.getState().load()}
      />
      <LiveWatchSheet
        task={watchTask}
        open={watchTask !== null}
        onClose={() => setWatchTask(null)}
      />
    </div>
  );
}

function TaskRow({
  task,
  agentName,
  onDelete,
  onCloud,
  onWatch,
  watchStatus,
  compact = false,
  historyOnly = false,
}: {
  task: TaskDefinition;
  agentName: string;
  onDelete: () => void;
  onCloud: () => void;
  onWatch: () => void;
  watchStatus?: import("../types").WatchStatus;
  compact?: boolean;
  historyOnly?: boolean;
}) {
  const busy = useTaskStore((state) => state.busyId) === task.id;
  const navigate = useNavigate();
  const attempts = useTaskStore((state) => state.attemptsByTask[task.id]);
  const loadAttempts = useTaskStore((state) => state.loadAttempts);
  const loadAttemptTrace = useTaskStore((state) => state.loadAttemptTrace);
  const progressByExecution = useTaskStore((state) => state.progressByExecution) ?? {};
  const [expanded, setExpanded] = useState(false);
  useEffect(() => {
    if (expanded) void loadAttempts(task.id, true);
  }, [expanded, task.id, loadAttempts]);
  useEffect(() => {
    if (!expanded || !attempts?.length) return;
    for (const attempt of attempts.slice(0, 3)) {
      if (!attempt.agentExecutionId) continue;
      if (!progressByExecution[attempt.agentExecutionId] && loadAttemptTrace) {
        void loadAttemptTrace(task.id, attempt.attemptId);
      }
    }
  }, [expanded, attempts, task.id, loadAttemptTrace, progressByExecution]);

  const terminal =
    task.status === "completed" ||
    task.status === "failed" ||
    task.status === "cancelled" ||
    task.status === "expired";

  const isReplay = task.executionTarget === "recording" || task.executionTarget === "workflow";
  const watchOnly = Boolean(task.watches?.length && task.name.startsWith("Watch:"));
  const runningNow = ["queued", "running", "retrying", "cancelling"].includes(task.status);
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
                {watchOnly ? (
                  <Badge tone="brand">Watching</Badge>
                ) : isReplay ? (
                  <Badge tone="neutral">Recorded task</Badge>
                ) : null}
                <WatchStatusBadge status={watchStatus} onClick={onWatch} />
                <p className="truncate text-sm font-medium text-text">{task.name}</p>
              </div>
              <p
                className="mt-1 truncate text-xs text-muted"
                title={isReplay ? `Recorded replay · ${task.goal}` : `${agentName} · ${task.goal}`}
              >
                {/* Replay runners are invisible by design — the row is the
                    recording, not whoever owns it under the hood. */}
                {watchOnly ? "Watching this page" : isReplay ? "Recorded task" : agentName}
                {task.instructions ? " · with instructions" : ""}
                {task.retry.maxAttempts > 1 ? ` · up to ${task.retry.maxAttempts} attempts` : ""}
              </p>
              <p className="mt-0.5 text-[11px] text-faint">
                Created {formatTaskCreated(task.createdAtMs)}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              {historyOnly ? (
                <>
                  {isActive(task.status) ? (
                    <IconAction
                      label="Stop"
                      onClick={() => void useTaskStore.getState().cancel(task.id)}
                      disabled={busy}
                    >
                      <Square size={14} aria-hidden="true" />
                    </IconAction>
                  ) : null}
                  {!isActive(task.status) ? (
                    <IconAction label="Delete task" onClick={onDelete} disabled={busy}>
                      <Trash2 size={14} aria-hidden="true" />
                    </IconAction>
                  ) : null}
                </>
              ) : null}
              {!historyOnly ? (
                <>
                  {/* Replays run synchronously start-to-finish — pause/resume
                  only exist for agent runs, so they stay hidden here instead
                  of erroring. Cancel still works while queued. */}
                  <IconAction
                    label="Open in Studio"
                    onClick={() => navigate(`/tasks/${task.id}/studio`)}
                    disabled={busy}
                    testId={`task-studio-${task.id}`}
                  >
                    <SquarePen size={14} aria-hidden="true" />
                  </IconAction>
                  {isActive(task.status) ? (
                    <IconAction
                      label={task.status === "cancelling" ? "Stopping..." : "Stop"}
                      onClick={() => void useTaskStore.getState().cancel(task.id)}
                      disabled={busy || task.status === "cancelling"}
                      testId={`task-stop-${task.id}`}
                    >
                      <Square size={14} aria-hidden="true" />
                    </IconAction>
                  ) : null}
                  {task.status === "running" && !isReplay ? (
                    <IconAction
                      label="Pause"
                      onClick={() => void useTaskStore.getState().pause(task.id)}
                      disabled={busy}
                    >
                      <Pause size={14} aria-hidden="true" />
                    </IconAction>
                  ) : null}
                  {task.status === "paused" ? (
                    <IconAction
                      label="Resume"
                      onClick={() => void useTaskStore.getState().resume(task.id)}
                      disabled={busy}
                    >
                      <Play size={14} aria-hidden="true" />
                    </IconAction>
                  ) : null}
                  {runningNow ? (
                    <IconAction
                      label="Running until it finishes"
                      onClick={() => undefined}
                      disabled
                    >
                      <Loader2 size={14} className="animate-spin" aria-hidden="true" />
                    </IconAction>
                  ) : terminal ||
                    task.status === "ready" ||
                    task.status === "draft" ||
                    task.status === "scheduled" ? (
                    <IconAction
                      label="Run again"
                      onClick={() => {
                        void useTaskStore
                          .getState()
                          .run(task.id)
                          .then((ok) => {
                            if (ok) toast("success", `"${task.name}" started.`);
                            else {
                              toast(
                                "error",
                                useTaskStore.getState().error ?? `Could not start "${task.name}".`,
                              );
                            }
                          });
                      }}
                      disabled={busy}
                    >
                      <Play size={14} aria-hidden="true" />
                    </IconAction>
                  ) : null}
                  {(task.watches?.length ?? 0) > 0 ? (
                    <IconAction
                      label="Live watch"
                      onClick={onWatch}
                      disabled={busy}
                      testId={`task-watch-${task.id}`}
                    >
                      <Eye size={14} aria-hidden="true" />
                    </IconAction>
                  ) : null}
                  <IconAction
                    label="App events & webhooks"
                    onClick={() =>
                      navigate(
                        `/settings?section=developer&webhookTask=${encodeURIComponent(task.id)}`,
                      )
                    }
                    disabled={busy}
                    testId={`task-trigger-${task.id}`}
                  >
                    <Webhook size={14} aria-hidden="true" />
                  </IconAction>
                  <IconAction
                    label={task.schedule ? "Move schedule to Cloud" : "Run in Cloud"}
                    onClick={onCloud}
                    disabled={busy}
                  >
                    <Cloud size={14} aria-hidden="true" />
                  </IconAction>
                  <IconAction
                    label="Duplicate"
                    onClick={() =>
                      void useTaskStore
                        .getState()
                        .duplicate(task.id)
                        .then((ok) => {
                          if (!ok) {
                            toast(
                              "error",
                              useTaskStore.getState().error ?? `Could not copy "${task.name}".`,
                            );
                          }
                        })
                    }
                    disabled={busy}
                  >
                    <Copy size={14} aria-hidden="true" />
                  </IconAction>
                  {!isActive(task.status) ? (
                    <IconAction label="Delete task" onClick={onDelete} disabled={busy}>
                      <Trash2 size={14} aria-hidden="true" />
                    </IconAction>
                  ) : null}
                </>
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

          {!compact && !historyOnly ? <ScheduleEditor task={task} /> : null}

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
                        {attempt.usage ? (
                          <RunCost
                            usage={attempt.usage}
                            costMicroUsd={attempt.costMicroUsd}
                            costExact={attempt.costExact}
                            model={attempt.model === "auto" ? undefined : attempt.model}
                          />
                        ) : null}
                      </p>
                      {attempt.resultSummary ? (
                        <p className="mt-0.5 line-clamp-2 text-muted">{attempt.resultSummary}</p>
                      ) : null}
                      {attempt.error?.message ? (
                        <p className="mt-0.5 line-clamp-2 text-danger-strong dark:text-danger">
                          {attempt.error.message}
                        </p>
                      ) : null}
                      {attempt.status === "failed" && attempt.agentExecutionId ? (
                        <AttemptFailureInbox task={task} attempt={attempt} />
                      ) : null}
                      {(progressByExecution[attempt.agentExecutionId ?? ""] ?? []).length > 0 ? (
                        <details
                          open={attempt.status === "running"}
                          className="mt-1"
                          data-testid={`task-progress-${attempt.attemptNumber}`}
                        >
                          <summary className="cursor-pointer text-muted hover:text-text">
                            Live progress ?{" "}
                            {(progressByExecution[attempt.agentExecutionId ?? ""] ?? []).length}{" "}
                            events
                          </summary>
                          <ol className="mt-1 max-h-48 space-y-0.5 overflow-y-auto rounded-lg bg-surface2/60 p-2 font-mono text-[11px] leading-relaxed">
                            {(progressByExecution[attempt.agentExecutionId ?? ""] ?? []).map(
                              (item) => (
                                <li key={item.seq} className="break-words text-muted">
                                  {item.summary || item.kind}
                                </li>
                              ),
                            )}
                          </ol>
                        </details>
                      ) : null}
                      {(attempt.runLog ?? []).length > 0 ? (
                        <details
                          className="mt-1"
                          data-testid={`task-runlog-${attempt.attemptNumber}`}
                        >
                          <summary className="cursor-pointer text-muted hover:text-text">
                            Run log · {(attempt.runLog ?? []).length} lines
                          </summary>
                          <ol className="mt-1 max-h-48 space-y-0.5 overflow-y-auto rounded-lg bg-surface2/60 p-2 font-mono text-[11px] leading-relaxed">
                            {(attempt.runLog ?? []).map((line, index) => (
                              <li key={index} className="break-words text-muted">
                                {line}
                              </li>
                            ))}
                          </ol>
                        </details>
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

function AttemptFailureInbox({ task, attempt }: { task: TaskDefinition; attempt: AttemptRecord }) {
  const [artifact, setArtifact] = useState<AttemptFailureArtifact | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const busy = useTaskStore((state) => state.busyId) === task.id;
  const load = async () => {
    setLoading(true);
    setError("");
    try {
      setArtifact(await getAttemptFailureArtifact(task.id, attempt.attemptId));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "No failure screenshot was captured.");
    } finally {
      setLoading(false);
    }
  };
  return (
    <div className="mt-1.5 space-y-1" data-testid={`task-failure-inbox-${attempt.attemptNumber}`}>
      <div className="flex flex-wrap items-center gap-1.5">
        <Button
          size="sm"
          variant="ghost"
          disabled={loading}
          onClick={() => void load()}
          data-testid={`task-failure-shot-${attempt.attemptNumber}`}
        >
          {loading ? "Loading screenshot..." : "Show screenshot"}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          disabled={loading}
          onClick={() => {
            setLoading(true);
            setError("");
            void openAttemptFailurePage(task.id, attempt.attemptId)
              .catch((cause) => {
                setError(
                  cause instanceof Error ? cause.message : "Could not open the failure page.",
                );
              })
              .finally(() => setLoading(false));
          }}
          data-testid={`task-failure-open-${attempt.attemptNumber}`}
        >
          Open page to fix
        </Button>
        <Button
          size="sm"
          variant="secondary"
          disabled={busy}
          onClick={() => void useTaskStore.getState().run(task.id)}
          data-testid={`task-failure-rerun-${attempt.attemptNumber}`}
        >
          <Play size={12} aria-hidden="true" /> Run task again
        </Button>
      </div>
      {artifact ? (
        <div className="space-y-1">
          {artifact.screenshotBase64 ? (
            <a
              href={`data:${artifact.screenshotMime};base64,${artifact.screenshotBase64}`}
              target="_blank"
              rel="noreferrer"
              title="Open failure screenshot"
            >
              <img
                src={`data:${artifact.screenshotMime};base64,${artifact.screenshotBase64}`}
                alt="Failure screenshot"
                className="max-h-56 rounded-lg border border-line"
                data-testid={`task-failure-image-${attempt.attemptNumber}`}
              />
            </a>
          ) : (
            <p className="text-muted">No screenshot was captured.</p>
          )}
          {artifact.failureUrl || artifact.startUrl ? (
            <p className="break-all text-[11px] text-faint">
              {artifact.failureUrl || artifact.startUrl}
            </p>
          ) : null}
        </div>
      ) : null}
      {error ? <p className="text-[11px] text-faint">{error}</p> : null}
    </div>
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
