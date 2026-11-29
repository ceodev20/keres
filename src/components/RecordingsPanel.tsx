import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  ChevronDown,
  ChevronRight,
  CircleCheck,
  CircleX,
  Loader2,
  Play,
  Trash2,
  Workflow,
} from "lucide-react";

import { Badge, Card, ConfirmDialog, toast } from "./ui";
import { EmptyState } from "./EmptyState";
import { ReplayBadge, ReplayPathBreakdown } from "./ReplayPathBreakdown";
import { describeRunCost } from "../lib/cost";
import { getExecution, subscribeAgentEvents } from "../services/agent";
import { useRecordingStore } from "../stores/recordingStore";
import { openTaskRecordingAsWorkflow } from "../services/taskRecordingToWorkflow";
import type { AgentSummary, ExecutionRecord, RecordingStatus, TaskRecording } from "../types";

const STATUS_LABELS: Record<RecordingStatus, string> = {
  completed: "Compiled",
  partial: "Partial",
};

const STATUS_TONES: Record<RecordingStatus, "success" | "warning"> = {
  completed: "success",
  partial: "warning",
};

function formatDuration(ms: number): string {
  return ms >= 1_000 ? `${(ms / 1000).toFixed(1)}s` : `${ms}ms`;
}

function formatToolArgs(args: unknown): string {
  if (args === undefined || args === null) return "";
  const text = JSON.stringify(args);
  return text.length > 220 ? `${text.slice(0, 217)}…` : text;
}

/**
 * The compiled tasks: every agent run is captured as a replayable recording.
 * Shows the step stream (tool + arguments + outcome) and offers an LLM-free
 * replay — a deterministic re-run that costs no model tokens.
 */
export function RecordingsPanel({
  agents,
  filterAgentId,
}: {
  agents: AgentSummary[];
  /** When set, show only recordings for this agent. */
  filterAgentId?: string | null;
}) {
  const { recordings, loading, load, error, activeReplays } = useRecordingStore();
  const [deleteTarget, setDeleteTarget] = useState<TaskRecording | null>(null);

  useEffect(() => {
    void load();
  }, [load]);

  // Watch for the terminal outcome of replays we started and toast it — a
  // replay runs in a background worker with no browser window, so without
  // this the user would see "nothing happen".
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void subscribeAgentEvents((event) => {
      if (event.type !== "EXECUTION_FINISHED") return;
      const recordingId = useRecordingStore.getState().activeReplays[event.executionId];
      if (!recordingId) return;
      useRecordingStore.getState().clearReplay(event.executionId);
      const spend = describeRunCost({
        usage: event.usage,
        costMicroUsd: event.costMicroUsd,
        costExact: event.costExact,
      });
      if (event.status === "completed") {
        toast("success", `Replay finished — ${spend.line}.`);
      } else {
        const detail = event.errorCode ? `: ${event.errorCode}` : "";
        toast(
          "error",
          `Replay failed (${event.status.replace("_", " ")}${detail}) — ${spend.line}.`,
        );
      }
      void useRecordingStore.getState().load();
    }).then((unsub) => {
      unlisten = unsub;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  const visible = useMemo(
    () => (filterAgentId ? recordings.filter((r) => r.agentId === filterAgentId) : recordings),
    [recordings, filterAgentId],
  );

  const agentName = (id: string) => agents.find((agent) => agent.id === id)?.name ?? "agent";

  if (loading && visible.length === 0) {
    return <p className="px-1 text-sm text-muted">Loading recordings...</p>;
  }

  return (
    <div className="space-y-4" data-testid="recordings-panel">
      {error ? (
        <p className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger-strong dark:text-danger">
          {error}
        </p>
      ) : null}

      {visible.length === 0 ? (
        <EmptyState
          icon={<Play size={20} aria-hidden="true" />}
          title={filterAgentId ? "No compiled tasks yet" : "No compiled tasks yet"}
          description={
            filterAgentId
              ? "Run this agent with a goal — its recorded steps are compiled here and can be replayed without the AI."
              : "Every run of an agent is compiled into a replayable recording here."
          }
        />
      ) : (
        <ul className="space-y-2">
          {visible.map((recording) => (
            <RecordingRow
              key={recording.recordingId}
              recording={recording}
              agentName={agentName(recording.agentId)}
              replaying={Object.values(activeReplays).includes(recording.recordingId)}
              onDelete={() => setDeleteTarget(recording)}
            />
          ))}
        </ul>
      )}

      <ConfirmDialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (deleteTarget) {
            void useRecordingStore.getState().remove(deleteTarget.recordingId);
          }
          setDeleteTarget(null);
        }}
        title={`Delete compiled task?`}
        confirmLabel="Delete recording"
        message={
          <>The recorded steps for this run will be removed. Agent history is not touched.</>
        }
      />
    </div>
  );
}

function RecordingRow({
  recording,
  agentName,
  replaying,
  onDelete,
}: {
  recording: TaskRecording;
  agentName: string;
  replaying: boolean;
  onDelete: () => void;
}) {
  const busy = useRecordingStore((state) => state.busyId) === recording.recordingId;
  const compiled = useRecordingStore((state) => state.compiledById[recording.recordingId]);
  const compiledLoading =
    useRecordingStore((state) => state.compiledLoadingId) === recording.recordingId;
  const [expanded, setExpanded] = useState(false);
  const [firstRun, setFirstRun] = useState<ExecutionRecord | null>(null);

  const completedSteps = recording.steps.filter((step) => step.status === "completed").length;

  function toggleExpanded() {
    const next = !expanded;
    setExpanded(next);
    if (next && !compiled && !compiledLoading) {
      void useRecordingStore.getState().loadCompiled(recording.recordingId);
    }
    // First-run spend comes from the source execution record (billed once,
    // at finish, with at-the-time prices — never re-priced or estimated).
    if (next && !firstRun) {
      void (async () => {
        try {
          const record = await getExecution(recording.agentId, recording.sourceExecutionId);
          setFirstRun(record);
        } catch {
          // Old or pruned history: the breakdown stands without it.
        }
      })();
    }
  }

  const firstRunLine = firstRun
    ? describeRunCost({
        usage: firstRun.usage,
        costMicroUsd: firstRun.costMicroUsd,
        costExact: firstRun.costExact,
        model: firstRun.model,
      }).line
    : null;

  return (
    <li>
      <Card data-testid={`recording-row-${recording.recordingId}`}>
        <div className="px-4 py-3">
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <Badge
                  tone={STATUS_TONES[recording.status]}
                  testId={`recording-status-${recording.recordingId}`}
                >
                  {STATUS_LABELS[recording.status]}
                </Badge>
                {replaying ? (
                  <Badge tone="info" testId={`recording-replaying-${recording.recordingId}`}>
                    Replaying…
                  </Badge>
                ) : null}
                {compiled ? (
                  <ReplayBadge idPrefix={recording.recordingId} compiled={compiled} />
                ) : null}
                <p className="truncate text-sm font-medium text-text">
                  {recording.goal || "Untitled task"}
                </p>
              </div>
              <p
                className="mt-1 truncate text-xs text-muted"
                title={`${agentName} · ${recording.steps.length} steps`}
              >
                {agentName} · {recording.steps.length} steps · {completedSteps} completed ·{" "}
                {formatDuration(recording.durationMs)} ·{" "}
                {new Date(recording.recordedAtMs).toLocaleString()}
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <button
                type="button"
                aria-label={
                  compiled && compiled.stats.intelligenceCount === 0
                    ? "Run free without the AI"
                    : "Replay without the AI"
                }
                title={
                  compiled && compiled.stats.intelligenceCount === 0
                    ? "Run without the AI — no model calls"
                    : compiled
                      ? `Replay — uses the AI for ${compiled.stats.intelligenceCount} step${compiled.stats.intelligenceCount === 1 ? "" : "s"}`
                      : "Replay without the AI"
                }
                onClick={() => {
                  void (async () => {
                    const id = await useRecordingStore.getState().replay(recording.recordingId);
                    if (id) {
                      toast("success", "Replay started — running in the background.");
                    } else {
                      toast(
                        "error",
                        `Could not start replay: ${
                          useRecordingStore.getState().error ?? "unknown error"
                        }`,
                      );
                    }
                  })();
                }}
                disabled={busy || replaying}
                data-testid={`recording-replay-${recording.recordingId}`}
                className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition-colors disabled:opacity-40 ${
                  compiled && compiled.stats.intelligenceCount === 0
                    ? "border-success/40 bg-success/10 text-success-strong hover:bg-success/20 dark:text-success"
                    : "border-line text-text hover:bg-surface2"
                }`}
              >
                {replaying ? (
                  <Loader2 size={13} className="animate-spin" aria-hidden="true" />
                ) : (
                  <Play size={13} aria-hidden="true" />
                )}
                {compiled && compiled.stats.intelligenceCount === 0 ? "Run free" : "Replay"}
              </button>
              <IconAction
                label="Edit as a workflow"
                data-testid={`recording-to-workflow-${recording.recordingId}`}
                onClick={() => {
                  try {
                    const conversion = openTaskRecordingAsWorkflow(recording);
                    toast(
                      "success",
                      conversion.skipped > 0
                        ? `Opened as a workflow � ${conversion.steps.length} steps converted, ${conversion.skipped} planning steps skipped.`
                        : "Opened as a workflow � review and save it in the recorder.",
                    );
                  } catch (cause) {
                    toast("error", cause instanceof Error ? cause.message : "Could not convert.");
                  }
                }}
                disabled={busy}
              >
                <Workflow size={14} aria-hidden="true" />
              </IconAction>
              <IconAction label="Delete compiled task" onClick={onDelete} disabled={busy}>
                <Trash2 size={14} aria-hidden="true" />
              </IconAction>
              <IconAction
                label={expanded ? "Hide steps" : "Show steps"}
                onClick={toggleExpanded}
                testId={`recording-steps-toggle-${recording.recordingId}`}
              >
                {expanded ? (
                  <ChevronDown size={14} aria-hidden="true" />
                ) : (
                  <ChevronRight size={14} aria-hidden="true" />
                )}
              </IconAction>
            </div>
          </div>

          {expanded ? (
            <div
              className="mt-3 space-y-1 border-t border-line pt-3"
              data-testid={`recording-steps-${recording.recordingId}`}
            >
              <ReplayPathBreakdown
                idPrefix={recording.recordingId}
                steps={recording.steps.map((step) => ({ seq: step.seq, tool: step.tool }))}
                compiled={compiled}
                loading={compiledLoading}
                firstRunLine={firstRunLine}
              />
              {recording.steps.map((step) => (
                <div key={step.seq} className="flex items-start gap-2 text-xs">
                  {step.status === "completed" ? (
                    <CircleCheck
                      size={13}
                      className="mt-0.5 shrink-0 text-success"
                      aria-hidden="true"
                    />
                  ) : (
                    <CircleX size={13} className="mt-0.5 shrink-0 text-danger" aria-hidden="true" />
                  )}
                  <div className="min-w-0 flex-1">
                    <p className="font-medium text-text">
                      {step.seq}. {step.tool}
                      <span className="ml-2 text-faint">
                        {step.durationMs}ms{step.pageUrl ? ` · ${step.pageUrl}` : ""}
                      </span>
                    </p>
                    {step.arguments ? (
                      <p className="mt-0.5 line-clamp-2 font-mono text-[11px] text-muted">
                        {formatToolArgs(step.arguments)}
                      </p>
                    ) : null}
                    {step.errorCode ? (
                      <p className="mt-0.5 text-danger-strong dark:text-danger">{step.errorCode}</p>
                    ) : null}
                  </div>
                </div>
              ))}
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
