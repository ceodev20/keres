import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useParams } from "react-router-dom";
import {
  ArrowLeft,
  Bot,
  ChevronDown,
  ChevronRight,
  Pause,
  Play,
  Square,
  Trash2,
} from "lucide-react";

import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  ConfirmDialog,
  SectionHeader,
  StatusDot,
} from "../components/ui";
import { ApprovalsCard } from "../components/ApprovalsCard";
import { EmptyState } from "../components/EmptyState";
import { LoadingState } from "../components/LoadingState";
import { MemoryCard } from "../components/MemoryCard";
import { RecordingsPanel } from "../components/RecordingsPanel";
import { RunCost } from "../components/RunCost";
import { TasksPanel } from "../components/TasksPanel";
import { catalogEntry } from "../lib/providers";
import { useAgentStore } from "../stores/agentStore";
import {
  getAgent,
  getExecutionTrace,
  listExecutions,
  deleteExecution,
  clearExecutions,
} from "../services/agent";
import type { AgentDefinition, ExecutionRecord, TraceEvent } from "../types";

const STATUS_DOT: Record<string, "ok" | "busy" | "error" | "idle"> = {
  completed: "ok",
  partial_success: "busy",
  failed: "error",
  cancelled: "idle",
  limit_reached: "error",
  timed_out: "error",
};

const STATUS_LABELS: Record<string, string> = {
  completed: "Completed",
  partial_success: "Partial success",
  failed: "Failed",
  cancelled: "Cancelled",
  limit_reached: "Limit reached",
  timed_out: "Timed out",
};

const PHASE_LABELS: Record<string, string> = {
  initializing: "Starting",
  running: "Running",
  waiting_for_model: "Thinking",
  waiting_for_permission: "Waiting for approval",
  executing_tool: "Acting",
  processing_result: "Reading result",
  recovering: "Recovering",
  paused: "Paused",
};

const TRACE_DOT: Record<string, "ok" | "busy" | "error" | "idle"> = {
  tool_completed: "ok",
  completed: "ok",
  recovered: "ok",
  tool_failed: "error",
  failed: "error",
  tool_denied: "error",
  started: "busy",
  phase: "idle",
  observation: "idle",
  model_completed: "busy",
  tool_requested: "busy",
  recovery_started: "busy",
  recovery_completed: "busy",
  approval_requested: "busy",
  approval_resolved: "busy",
  paused: "idle",
  resumed: "busy",
  finished: "ok",
};

/** Shown before the full definition loads; mirrors runtime defaults. */
const definitionFallbackLimits = {
  maxSteps: 25,
  maxToolCalls: 100,
  maxRuntimeMs: 600_000,
  maxRetries: 2,
  retryDelayMs: 1_000,
};
const definitionFallbackObservationLevel = "standard" as const;
/** Memory is opt-in; a stale summary without the field means disabled. */
const definitionFallbackMemoryPolicy = { enabled: false, retention: "days_30" } as const;

function formatDuration(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${ms} ms`;
}

/** Plain-language rendering of one sanitized trace event. Never throws on
 * malformed wire data — a bad trace line must not blank the app. */
function describeTrace(event: TraceEvent): string {
  if (!event?.kind) return "Noted.";

  const duration = event.durationMs !== undefined ? ` · ${formatDuration(event.durationMs)}` : "";
  const tool = event.tool ? `${event.tool.replace(/_/g, " ")}` : null;
  switch (event.kind) {
    case "started":
      return "Run started.";
    case "phase":
      return PHASE_LABELS[event.phase ?? ""] ?? event.phase;
    case "observation":
      return event.status === "minimal" ? "Observed (minimal)." : "Observed the page.";
    case "model_completed":
      return `Model answered${duration}.`;
    case "tool_requested":
      return `Wants to ${tool}.`;
    case "tool_completed":
      return `${tool} done${duration}.`;
    case "tool_failed":
      return `${tool} failed${duration}${event.errorCode ? ` (${event.errorCode})` : ""}.`;
    case "tool_denied":
      return `${tool} denied by permissions.`;
    case "recovery_started":
      return "Recovering...";
    case "recovery_completed":
      return event.status === "recovered" ? "Recovered." : "Recovery failed.";
    case "approval_requested":
      return `Needs approval to ${tool} (${event.status}).`;
    case "approval_resolved":
      return event.status === "approved"
        ? "Approved — continuing."
        : `Approval ${event.status ?? "closed"}.`;
    case "paused":
      return "Paused.";
    case "resumed":
      return "Resumed.";
    case "finished":
      return `Finished: ${STATUS_LABELS[event.status ?? ""] ?? event.status}`;
    default:
      return (event.kind ?? "event").replace(/_/g, " ");
  }
}

export function AgentDetail() {
  const { agentId } = useParams<{ agentId: string }>();
  const {
    agents,
    running,
    activity,
    loading,
    load,
    run,
    cancel,
    initAgentEvents,
    busyId,
    pauseExecution,
    resumeExecution,
  } = useAgentStore();
  const [goal, setGoal] = useState("");
  const [definition, setDefinition] = useState<AgentDefinition | null>(null);
  const [history, setHistory] = useState<ExecutionRecord[]>([]);
  const [loadingHistory, setLoadingHistory] = useState(true);
  const [expandedRun, setExpandedRun] = useState<string | null>(null);
  const [trace, setTrace] = useState<TraceEvent[] | null>(null);
  const [traceLoading, setTraceLoading] = useState(false);
  const [deleteRunTarget, setDeleteRunTarget] = useState<ExecutionRecord | null>(null);
  const [clearConfirmOpen, setClearConfirmOpen] = useState(false);
  // The store starts with `loading: false` and an empty list, so the first
  // paint must not read "Agent not found" while the list is still being
  // fetched. This flips only once the initial load has settled.
  const [storeSettled, setStoreSettled] = useState(false);
  const activityRef = useRef<HTMLUListElement>(null);

  const agent = useMemo<AgentDefinition | null>(
    () =>
      definition ??
      (() => {
        const summary = agents.find((entry) => entry.id === agentId);
        if (!summary) return null;
        // Summary until the full definition arrives; limits render as defaults.
        return {
          ...summary,
          limits: definitionFallbackLimits,
          observationLevel: definitionFallbackObservationLevel,
          memoryPolicy: definitionFallbackMemoryPolicy,
        } satisfies AgentDefinition;
      })(),
    [agents, definition, agentId],
  );
  const liveRun = useMemo(
    () => running.find((entry) => entry.agentId === agentId),
    [running, agentId],
  );

  const refreshHistory = useCallback(async () => {
    if (!agentId) return;
    setLoadingHistory(true);
    try {
      setHistory(await listExecutions(agentId));
    } catch {
      // History is best-effort; live activity still works.
      setHistory([]);
    } finally {
      setLoadingHistory(false);
    }
  }, [agentId]);

  useEffect(() => {
    void load().finally(() => setStoreSettled(true));
    void initAgentEvents();
  }, [load, initAgentEvents]);

  useEffect(() => {
    if (!agentId) return;
    let cancelled = false;
    getAgent(agentId)
      .then((full) => {
        if (!cancelled) setDefinition(full);
      })
      .catch(() => {
        // Fall back to the summary from the list; limits display degrades.
      });
    return () => {
      cancelled = true;
    };
  }, [agentId]);

  useEffect(() => {
    void refreshHistory();
  }, [refreshHistory]);

  // Reload history when a run finishes so the result lands in the table.
  const lastFinished = [...activity]
    .reverse()
    .find((entry) => entry.message.startsWith("Finished:"));
  useEffect(() => {
    if (lastFinished) void refreshHistory();
    // Depend on the event's identity only; the derived object is recreated
    // per activity update but the effect must fire once per finish.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lastFinished?.id, refreshHistory]);

  useEffect(() => {
    activityRef.current?.scrollTo({ top: 0 });
  }, [activity.length]);

  const toggleRun = useCallback(
    async (executionId: string) => {
      if (expandedRun === executionId) {
        setExpandedRun(null);
        setTrace(null);
        return;
      }
      setExpandedRun(executionId);
      setTrace(null);
      if (!agentId) return;
      setTraceLoading(true);
      try {
        setTrace(await getExecutionTrace(agentId, executionId));
      } catch {
        // A missing trace (older run or crash) renders as an honest note.
        setTrace([]);
      } finally {
        setTraceLoading(false);
      }
    },
    [agentId, expandedRun],
  );

  async function handleStart() {
    if (!agentId || !goal.trim()) return;
    const ok = await run(agentId, goal.trim());
    if (ok) setGoal("");
  }

  async function handleDeleteRun(record: ExecutionRecord) {
    if (!agentId) return;
    try {
      await deleteExecution(agentId, record.executionId);
    } catch {
      // Best-effort: refresh anyway so a torn record still disappears if
      // the backend already removed what it could.
    } finally {
      if (expandedRun === record.executionId) {
        setExpandedRun(null);
        setTrace(null);
      }
      setDeleteRunTarget(null);
      await refreshHistory();
    }
  }

  async function handleClearHistory() {
    if (!agentId) return;
    try {
      await clearExecutions(agentId);
    } catch {
      // Best-effort; the refresh below shows what actually remains.
    } finally {
      setClearConfirmOpen(false);
      setExpandedRun(null);
      setTrace(null);
      await refreshHistory();
    }
  }

  if (loading || (!agent && !storeSettled)) {
    return <LoadingState label="Loading agent..." />;
  }
  if (!agent) {
    return (
      <EmptyState
        icon={<Bot size={20} aria-hidden="true" />}
        title="Agent not found"
        description="It may have been deleted."
        action={
          <Link to="/agents" className="text-sm font-medium text-brand-600 dark:text-brand-300">
            Back to workflows
          </Link>
        }
      />
    );
  }

  const relevantActivity = activity.filter(
    (entry) =>
      !liveRun || entry.executionId === liveRun.executionId || entry.message.startsWith("Finished"),
  );

  return (
    <div className="space-y-5">
      <Link
        to="/agents"
        className="inline-flex items-center gap-1.5 text-sm text-muted transition-colors hover:text-text"
      >
        <ArrowLeft size={14} aria-hidden="true" /> Workflows
      </Link>

      <SectionHeader title={agent.name} description={agent.description || undefined} />

      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        <Card data-testid="run-panel">
          <CardHeader
            title={
              <span className="flex items-center gap-2">
                <Play size={13} className="text-brand-500" aria-hidden="true" />
                Run
              </span>
            }
          />
          <CardBody className="space-y-3">
            <label className="sr-only" htmlFor="agent-goal">
              Goal
            </label>
            <textarea
              id="agent-goal"
              value={goal}
              onChange={(event) => setGoal(event.target.value)}
              rows={3}
              placeholder="Give this agent a goal, e.g. “Check today's top story on Hacker News and summarise it.”"
              disabled={liveRun !== undefined}
              className="w-full resize-none rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text placeholder:text-faint focus-visible:outline-2 focus-visible:outline-brand-500 disabled:opacity-50"
              data-testid="goal-input"
            />
            <div className="flex items-center justify-between gap-2">
              <p className="text-xs text-faint">
                AI: {catalogEntry(agent.providerId).label} · {agent.model} · Limits:{" "}
                {agent.limits.maxSteps} steps · {Math.round(agent.limits.maxRuntimeMs / 60_000)} min
                · {agent.limits.maxRetries} retr{agent.limits.maxRetries === 1 ? "y" : "ies"}
              </p>
              <div className="flex items-center gap-2">
                {liveRun ? (
                  <>
                    <Badge tone="info" testId="live-phase">
                      {PHASE_LABELS[liveRun.phase] ?? liveRun.phase}
                    </Badge>
                    {liveRun.phase === "paused" ? (
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => void resumeExecution(liveRun.executionId)}
                        data-testid="resume-run"
                      >
                        <Play size={12} aria-hidden="true" /> Resume
                      </Button>
                    ) : (
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => void pauseExecution(liveRun.executionId)}
                        data-testid="pause-run"
                      >
                        <Pause size={12} aria-hidden="true" /> Pause
                      </Button>
                    )}
                    <Button
                      variant="secondary"
                      size="sm"
                      onClick={() => void cancel(liveRun.executionId)}
                      data-testid="stop-run"
                    >
                      <Square size={12} aria-hidden="true" /> Stop
                    </Button>
                  </>
                ) : (
                  <Button
                    size="sm"
                    disabled={!goal.trim() || busyId === agent.id}
                    onClick={() => void handleStart()}
                    data-testid="start-run"
                  >
                    <Play size={12} aria-hidden="true" /> Start
                  </Button>
                )}
              </div>
            </div>
          </CardBody>
        </Card>

        <Card>
          <CardHeader title="Live activity" />
          <CardBody>
            <ul
              ref={activityRef}
              className="max-h-44 space-y-1.5 overflow-y-auto text-xs"
              data-testid="live-activity"
            >
              {relevantActivity.length === 0 ? (
                <li className="text-muted">Nothing yet — start a run to see progress here.</li>
              ) : null}
              {relevantActivity.map((entry) => (
                <li key={entry.id} className="flex items-baseline gap-2">
                  <span className="shrink-0 tabular-nums text-faint">
                    {new Date(entry.atMs).toLocaleTimeString()}
                  </span>
                  <span className="text-text">{entry.message}</span>
                </li>
              ))}
            </ul>
          </CardBody>
        </Card>
      </div>

      <ApprovalsCard agentId={agent.id} />

      <MemoryCard agent={agent} />

      <Card>
        <CardHeader title="Jobs for this agent" />
        <CardBody>
          <p className="mb-3 text-xs text-muted">
            Every run becomes a job with retries and history — no separate task prompt to manage.
          </p>
          <TasksPanel agents={agents} filterAgentId={agent.id} compact />
        </CardBody>
      </Card>

      <Card>
        <CardHeader
          title="Compiled tasks"
          description="Every run is captured as a recording. Replay one to re-run it without the AI — no tokens, deterministic."
        />
        <CardBody>
          <RecordingsPanel agents={agents} filterAgentId={agent.id} />
        </CardBody>
      </Card>

      <Card>
        <CardHeader
          title="Past runs"
          actions={
            history.length > 0 ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setClearConfirmOpen(true)}
                data-testid="clear-history"
              >
                <Trash2 size={12} aria-hidden="true" /> Clear
              </Button>
            ) : undefined
          }
        />
        <CardBody>
          {loadingHistory ? (
            <p className="text-sm text-muted">Loading history...</p>
          ) : history.length === 0 ? (
            <p className="text-sm text-muted">No runs yet.</p>
          ) : (
            <ul className="divide-y divide-line" data-testid="run-history">
              {history.slice(0, 20).map((record) => {
                const expanded = expandedRun === record.executionId;
                return (
                  <li key={record.executionId} className="py-3 first:pt-0 last:pb-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <StatusDot state={STATUS_DOT[record.status] ?? "idle"} />
                      <span className="text-sm font-medium text-text">
                        {STATUS_LABELS[record.status] ?? record.status}
                      </span>
                      <span className="text-xs text-faint">
                        {new Date(record.startedAtMs).toLocaleString()} · {record.steps.length} step
                        {record.steps.length === 1 ? "" : "s"}
                        {record.usage ? (
                          <RunCost
                            usage={record.usage}
                            costMicroUsd={record.costMicroUsd}
                            costExact={record.costExact}
                            model={record.model === "auto" ? undefined : record.model}
                          />
                        ) : null}
                      </span>
                      {record.limitHit ? (
                        <Badge tone="warning">hit {record.limitHit} limit</Badge>
                      ) : null}
                      <button
                        type="button"
                        className="ml-auto inline-flex cursor-pointer items-center gap-1 rounded-md px-1.5 py-1 text-xs text-muted transition-colors hover:bg-surface2 hover:text-text"
                        onClick={() => void toggleRun(record.executionId)}
                        aria-expanded={expanded}
                        data-testid={`trace-toggle-${record.executionId}`}
                      >
                        {expanded ? (
                          <ChevronDown size={12} aria-hidden="true" />
                        ) : (
                          <ChevronRight size={12} aria-hidden="true" />
                        )}
                        Steps
                      </button>
                      <button
                        type="button"
                        aria-label={`Delete run from ${new Date(record.startedAtMs).toLocaleString()}`}
                        title="Delete this run"
                        className="inline-flex cursor-pointer items-center rounded-md px-1.5 py-1 text-faint transition-colors hover:bg-surface2 hover:text-danger-strong dark:hover:text-danger"
                        onClick={() => setDeleteRunTarget(record)}
                        data-testid={`delete-run-${record.executionId}`}
                      >
                        <Trash2 size={12} aria-hidden="true" />
                      </button>
                    </div>
                    {record.goal ? (
                      <p className="mt-0.5 truncate text-xs text-muted">“{record.goal}”</p>
                    ) : null}
                    {record.resultSummary ? (
                      <p
                        className="mt-1 rounded-lg bg-surface2 px-2.5 py-1.5 text-xs text-text"
                        data-testid="result-summary"
                      >
                        {record.resultSummary}
                      </p>
                    ) : null}
                    {record.failure ? (
                      <p className="mt-1 rounded-lg bg-danger/10 px-2.5 py-1.5 text-xs text-danger-strong dark:text-danger">
                        {record.failure.message}
                      </p>
                    ) : null}
                    {expanded ? (
                      <div
                        className="mt-2 max-h-56 overflow-y-auto rounded-lg border border-line bg-surface px-3 py-2"
                        data-testid={`trace-panel-${record.executionId}`}
                      >
                        {traceLoading ? (
                          <p className="text-xs text-muted">Loading steps...</p>
                        ) : !trace || trace.length === 0 ? (
                          <p className="text-xs text-muted">
                            No step trace was recorded for this run.
                          </p>
                        ) : (
                          <ol className="space-y-1">
                            {trace
                              .filter((event) => !!event?.kind)
                              .map((event) => (
                                <li key={event.seq} className="flex items-baseline gap-2 text-xs">
                                  <StatusDot state={TRACE_DOT[event.kind] ?? "idle"} />
                                  <span className="shrink-0 tabular-nums text-faint">
                                    {new Date(event.tsMs).toLocaleTimeString()}
                                  </span>
                                  <span className="text-text">{describeTrace(event)}</span>
                                </li>
                              ))}
                          </ol>
                        )}
                      </div>
                    ) : null}
                  </li>
                );
              })}
            </ul>
          )}
        </CardBody>
      </Card>

      <ConfirmDialog
        open={deleteRunTarget !== null}
        onClose={() => setDeleteRunTarget(null)}
        onConfirm={() => {
          if (deleteRunTarget) void handleDeleteRun(deleteRunTarget);
        }}
        title="Delete this run?"
        confirmLabel="Delete run"
        message={
          <>
            The run record and its step trace will be removed. Compiled replay tasks are kept —
            delete those separately if you no longer need them.
          </>
        }
      />

      <ConfirmDialog
        open={clearConfirmOpen}
        onClose={() => setClearConfirmOpen(false)}
        onConfirm={() => void handleClearHistory()}
        title={`Clear ${history.length} past run${history.length === 1 ? "" : "s"}?`}
        confirmLabel="Clear history"
        message={
          <>
            Every finished run for this agent will be removed. This cannot be undone. Compiled
            replay tasks are kept.
          </>
        }
      />
    </div>
  );
}
