import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  CalendarClock,
  ChevronDown,
  ChevronRight,
  CircleCheck,
  Copy,
  History,
  Play,
  Trash2,
  Loader2,
  ScrollText,
  Video,
} from "lucide-react";

import { Badge, Button, Card, ConfirmDialog, Modal, toast } from "./ui";
import { EmptyState } from "./EmptyState";
import { ReplayBadge, ReplayPathBreakdown } from "./ReplayPathBreakdown";
import { ReplayProgressLog } from "./ReplayProgressLog";
import { NewTaskDialog } from "./NewTaskDialog";
import { WorkflowHistoryDialog } from "./WorkflowHistoryDialog";
import {
  adoptReplayFinalPage,
  promoteApply,
  promotePreview,
  REPLAY_STOPPED_MESSAGE,
} from "../services/humanRecording";
import { listSessions } from "../services/session";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";

import { describeReplaySpend } from "../lib/cost";
import { KIND_LABEL, formatLocator } from "../lib/humanFlow";
import { renderWorkflowPlan } from "../lib/workflowPlan";
import { useProfileStore } from "../stores/profileStore";
import type { HumanRecording, PromotedCandidate } from "../types";

function formatDuration(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${ms}ms`;
}

export function HumanRecordingsPanel({ filterProfileId }: { filterProfileId?: string | null }) {
  const { recordings, loaded, load, error } = useHumanRecordingStore();
  const [deleteTarget, setDeleteTarget] = useState<HumanRecording | null>(null);
  const [planRecording, setPlanRecording] = useState<HumanRecording | null>(null);

  useEffect(() => {
    void load();
  }, [load]);

  const visible = filterProfileId
    ? recordings.filter((r) => r.profileId === filterProfileId)
    : recordings;

  // Capture starts in Task Studio, where the profile is chosen explicitly.
  const navigate = useNavigate();
  const handleRecord = () => navigate("/create");

  // Spinner only before the first fetch settles — an empty list renders
  // its empty state below, never a stuck "Loading...".
  if (!loaded) {
    return <p className="px-1 text-sm text-muted">Loading tasks...</p>;
  }

  return (
    <div className="space-y-4" data-testid="human-recordings-panel">
      <div className="flex items-center justify-between gap-2 px-1">
        <p className="text-xs text-muted">
          {visible.length === 0
            ? "No captures yet"
            : `${visible.length} task${visible.length === 1 ? "" : "s"}`}
        </p>
        <Button
          size="sm"
          onClick={handleRecord}
          data-testid="record-flow"
          title="Create a task and capture steps in the browser"
        >
          <Video size={12} aria-hidden="true" /> Capture
        </Button>
      </div>
      {error ? (
        <p className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger-strong dark:text-danger">
          {error}
        </p>
      ) : null}

      {visible.length === 0 ? (
        <EmptyState
          icon={<Copy size={20} aria-hidden="true" />}
          title="No recorded tasks yet"
          description="Record a flow by using the browser — clicks, typing, and extracts are saved and replayable without the AI."
          action={
            <Button
              size="sm"
              variant="primary"
              onClick={handleRecord}
              data-testid="record-flow-empty"
            >
              <Video size={12} aria-hidden="true" /> Capture steps
            </Button>
          }
        />
      ) : (
        <ul className="space-y-2">
          {visible.map((recording) => (
            <HumanRecordingRow
              key={recording.recordingId}
              recording={recording}
              onDelete={() => setDeleteTarget(recording)}
              onPlan={() => setPlanRecording(recording)}
            />
          ))}
        </ul>
      )}

      <ConfirmDialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (deleteTarget) void useHumanRecordingStore.getState().remove(deleteTarget.recordingId);
          setDeleteTarget(null);
        }}
        title="Delete task?"
        confirmLabel="Delete"
        message={<>The recorded task and its steps will be removed.</>}
      />

      <Modal
        open={planRecording !== null}
        onClose={() => setPlanRecording(null)}
        title={planRecording ? `Execution plan � ${planRecording.name}` : "Execution plan"}
        wide
      >
        <div className="space-y-3">
          <p className="text-xs text-muted">
            This is the exact plan Keres will follow. Native actions run directly; Smart steps run
            as verified Rhai. It is a preview, not a standalone script.
          </p>
          <pre className="max-h-[60vh] overflow-auto rounded-xl border border-line bg-surface2 p-3 text-[11px] leading-relaxed text-text">
            {planRecording ? renderWorkflowPlan(planRecording) : ""}
          </pre>
        </div>
      </Modal>
    </div>
  );
}

function HumanRecordingRow({
  recording,
  onDelete,
  onPlan,
}: {
  recording: HumanRecording;
  onDelete: () => void;
  onPlan: () => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [showSchedule, setShowSchedule] = useState(false);
  const [showHistory, setShowHistory] = useState(false);
  const busy = useHumanRecordingStore((s) => s.busyId) === recording.recordingId;
  const compiled = useHumanRecordingStore((s) => s.compiledById[recording.recordingId]);
  const compiledLoading =
    useHumanRecordingStore((s) => s.compiledLoadingId) === recording.recordingId;

  function toggleExpanded() {
    const next = !expanded;
    setExpanded(next);
    if (next && !compiled && !compiledLoading) {
      void useHumanRecordingStore.getState().loadCompiled(recording.recordingId);
    }
  }
  const [replayResult, setReplayResult] = useState<null | {
    completed: number;
    total: number;
    error: string | null;
    output: string | null;
    assists: Array<{ kind: string; detail: string; stepSeq: number }>;
    usage: import("../types").UsageSlice[];
    costMicroUsd: number | null;
    costExact: boolean;
    promotableAiSteps: number[];
  }>(null);
  // Run id stashed at replay start so the live log below follows this row's
  // run (the store sets it synchronously inside replay(), before we await).
  const [runId, setRunId] = useState<string | null>(null);
  const [showCopy, setShowCopy] = useState(false);
  const [copyTarget, setCopyTarget] = useState<string>("");
  const profiles = useProfileStore((s) => s.profiles);

  const handleCopy = async () => {
    if (!copyTarget) {
      toast("error", "Pick a target profile first");
      return;
    }
    const now = Date.now();
    const copy: HumanRecording = {
      ...recording,
      recordingId: `hrec_${now}_${Math.floor(Math.random() * 1000)}`,
      profileId: copyTarget,
      name: `${recording.name} (copy)`,
      createdAtMs: now,
      updatedAtMs: now,
    };
    const saved = await useHumanRecordingStore.getState().save(copy);
    if (saved) {
      toast("success", `Copied "${saved.name}" to ${copyTarget}`);
      setShowCopy(false);
      setCopyTarget("");
    } else toast("error", useHumanRecordingStore.getState().error ?? "Copy failed");
  };

  // After a replay the recorder adopts the run's final tab, so opening
  // the recorder continues on the right page with fresh values — no
  // tab-switch step needed just to keep working.
  const adoptContinuation = async (result: {
    finalPageId?: string | null;
    variables?: Record<string, string> | null;
  }) => {
    try {
      const draft = useHumanRecorderDraft.getState();
      const runtimeId =
        profiles.find((profile) => profile.id === recording.profileId)?.runtimeId ?? null;
      let sessionId: string | null = null;
      if (runtimeId) {
        const sessions = await listSessions();
        sessionId =
          sessions.find(
            (session) =>
              session.runtimeId === runtimeId &&
              session.state !== "CLOSED" &&
              session.state !== "FAILED",
          )?.sessionId ?? null;
      }
      const adopted = await adoptReplayFinalPage({
        sessionId,
        finalPageId: result.finalPageId ?? null,
        variables: result.variables ?? null,
        varValues: draft.varValues,
        tabNames: draft.tabNames,
        registerTab: (pageId, tag) => draft.registerTab(pageId, tag),
        setActivePageId: (id) => draft.setActivePageId(id),
        setVarValues: (map) => draft.setVarValues(map),
      });
      if (adopted) {
        toast("info", `Recorder will continue on “${adopted}” — no extra steps added.`);
      }
    } catch {
      /* adopt is best-effort; the replay result below stands */
    }
  };

  const handleReplay = async () => {
    setReplayResult(null);
    setRunId(null);
    const pending = useHumanRecordingStore.getState().replay(recording.recordingId);
    setRunId(useHumanRecordingStore.getState().activeRun?.runId ?? null);
    const result = await pending;
    if (!result) {
      toast("error", useHumanRecordingStore.getState().error ?? "Replay failed");
      return;
    }
    await adoptContinuation(result);
    // A user-stopped run is not a failure — say so plainly.
    if (result.error === REPLAY_STOPPED_MESSAGE && !result.failedStep) {
      toast("info", "Replay stopped.");
      setReplayResult({
        completed: result.completed,
        total: result.total,
        error: "Stopped by you.",
        output: null,
        assists: [],
        usage: result.usage ?? [],
        costMicroUsd: result.costMicroUsd ?? null,
        costExact: result.costExact ?? true,
        promotableAiSteps: result.promotableAiSteps ?? [],
      });
      return;
    }
    // Only interventions belong in the summary (repaired selectors, skips,
    // jumps) — the per-action AI calls already streamed through the live log.
    // Wire data is never fully trusted in render: a malformed assist entry
    // must not blank the app (boundary + console carry the report instead).
    const assists = (result.aiFixes ?? [])
      .filter((f) => !!f && (f.kind === "repaired" || f.kind === "skipped" || f.kind === "goto"))
      .map((f) => ({
        kind: f.kind,
        detail: f.detail,
        stepSeq: f.stepSeq,
      }));
    const repaired = assists.filter((a) => a.kind === "repaired").length;
    const skipped = assists.filter((a) => a.kind === "skipped").length;
    const suffix = [
      repaired ? `AI fixed ${repaired} step${repaired === 1 ? "" : "s"}` : "",
      skipped ? `skipped ${skipped} optional step${skipped === 1 ? "" : "s"}` : "",
    ]
      .filter(Boolean)
      .join("; ");
    // The saved answer (e.g. a sheet link) proves the run produced
    // something — surface it instead of a bare "completed".
    const output = result.variables?.output?.trim() ? result.variables.output.trim() : null;
    if (result.failedStep) {
      toast(
        "error",
        `Stopped at step ${result.failedStep}: ${result.error ?? "unknown"}${suffix ? ` (${suffix})` : ""}`,
      );
      setReplayResult({
        completed: result.completed,
        total: result.total,
        error: result.error,
        output,
        assists,
        usage: result.usage ?? [],
        costMicroUsd: result.costMicroUsd ?? null,
        costExact: result.costExact ?? true,
        promotableAiSteps: result.promotableAiSteps ?? [],
      });
    } else {
      const local = !result.finalPageId;
      toast(
        "success",
        `Replay finished ${local ? "locally — no browser opened" : ""} — ${result.completed}/${result.total} steps${suffix ? ` (${suffix})` : ""}.`,
      );
      setReplayResult({
        completed: result.completed,
        total: result.total,
        error: null,
        output,
        assists,
        usage: result.usage ?? [],
        costMicroUsd: result.costMicroUsd ?? null,
        costExact: result.costExact ?? true,
        promotableAiSteps: result.promotableAiSteps ?? [],
      });
    }
  };

  return (
    <li>
      <Card data-testid={`human-recording-row-${recording.recordingId}`}>
        <div className="px-4 py-3">
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                {compiled ? (
                  <ReplayBadge idPrefix={recording.recordingId} compiled={compiled} />
                ) : null}
                {(recording.warnings?.length ?? 0) > 0 ? (
                  <span title={(recording.warnings ?? []).join("\n")}>
                    <Badge tone="warning">partial capture</Badge>
                  </span>
                ) : null}
                <p className="truncate text-sm font-medium text-text">{recording.name}</p>
              </div>
              <p className="mt-1 truncate text-xs text-muted">
                {profiles.find((profile) => profile.id === recording.profileId)?.name ??
                  "Unknown profile"}{" "}
                · {recording.steps.length} step{recording.steps.length === 1 ? "" : "s"} ·{" "}
                {formatDuration(recording.durationMs)} ·{" "}
                {new Date(recording.createdAtMs).toLocaleString()}
              </p>
              {(recording.warnings?.length ?? 0) > 0 ? (
                <p className="mt-1 text-[11px] text-warning">
                  Replay may diverge: {(recording.warnings ?? []).slice(0, 2).join("; ")}
                  {(recording.warnings ?? []).length > 2
                    ? ` (+${(recording.warnings ?? []).length - 2} more)`
                    : ""}
                </p>
              ) : null}
              {replayResult ? (
                <>
                  <p
                    className={`mt-1 text-xs ${replayResult.error ? "text-danger" : "text-success"}`}
                  >
                    {replayResult.completed}/{replayResult.total} —{" "}
                    {replayResult.error ?? "completed"}
                    <span className="text-muted">
                      {" · "}
                      {describeReplaySpend(
                        replayResult.usage,
                        replayResult.costMicroUsd,
                        replayResult.costExact,
                      )}
                    </span>
                  </p>
                  {replayResult.output ? (
                    <p className="mt-0.5 break-all text-[11px] text-muted">
                      Result: {replayResult.output}
                    </p>
                  ) : null}
                  {replayResult.assists.map((a) => (
                    <p key={`${a.stepSeq}-${a.kind}`} className="mt-0.5 text-[11px] text-muted">
                      Step {a.stepSeq}:{" "}
                      {a.kind === "repaired"
                        ? "AI found a new selector after the recorded one broke."
                        : a.kind === "goto"
                          ? "AI jumped to another step."
                          : "Optional step skipped — its target wasn't on the page."}
                    </p>
                  ))}
                  {!replayResult.error &&
                  (replayResult.promotableAiSteps.length > 0 || replayResult.usage.length > 0) ? (
                    <PromoteBox recordingId={recording.recordingId} />
                  ) : null}
                </>
              ) : null}
              <ReplayProgressLog runId={runId} />
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <button
                type="button"
                onClick={() => void handleReplay()}
                disabled={busy}
                title={
                  compiled && compiled.stats.intelligenceCount === 0
                    ? "Run without the AI — no model calls"
                    : compiled
                      ? `Replay — uses the AI for ${compiled.stats.intelligenceCount} step${compiled.stats.intelligenceCount === 1 ? "" : "s"}`
                      : "Replay this workflow"
                }
                aria-label={
                  compiled && compiled.stats.intelligenceCount === 0
                    ? "Run free without the AI"
                    : "Replay"
                }
                data-testid={`human-replay-${recording.recordingId}`}
                className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition-colors disabled:opacity-40 ${
                  compiled && compiled.stats.intelligenceCount === 0
                    ? "border-success/40 bg-success/10 text-success-strong hover:bg-success/20 dark:text-success"
                    : "border-line text-text hover:bg-surface2"
                }`}
              >
                {busy ? (
                  <Loader2 size={13} className="animate-spin" aria-hidden="true" />
                ) : (
                  <Play size={13} aria-hidden="true" />
                )}
                {compiled && compiled.stats.intelligenceCount === 0 ? "Run free" : "Replay"}
              </button>
              <button
                type="button"
                onClick={() => setShowSchedule(true)}
                disabled={busy}
                className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                aria-label="New schedule"
                title="New schedule"
                data-testid={`human-schedule-${recording.recordingId}`}
              >
                <CalendarClock size={14} />
              </button>
              <button
                type="button"
                onClick={() => setShowHistory(true)}
                disabled={busy}
                className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                aria-label="Workflow history"
                title="Workflow history"
                data-testid={`human-history-${recording.recordingId}`}
              >
                <History size={14} />
              </button>
              <button
                type="button"
                onClick={onPlan}
                disabled={busy}
                className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                aria-label="Execution plan"
                title="View the execution plan"
                data-testid={`human-plan-${recording.recordingId}`}
              >
                <ScrollText size={14} />
              </button>
              <button
                type="button"
                onClick={() => {
                  setShowCopy((v) => !v);
                  if (!showCopy) setCopyTarget("");
                }}
                disabled={busy}
                className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                aria-label="Copy to profile"
                data-testid={`human-copy-${recording.recordingId}`}
              >
                <Copy size={14} />
              </button>
              <button
                type="button"
                onClick={onDelete}
                disabled={busy}
                className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-danger disabled:opacity-40"
                aria-label="Delete"
              >
                <Trash2 size={14} />
              </button>
              <button
                type="button"
                onClick={toggleExpanded}
                className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text"
                aria-label={expanded ? "Hide steps" : "Show steps"}
                data-testid={`human-steps-toggle-${recording.recordingId}`}
              >
                {expanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
              </button>
            </div>
          </div>
          {showCopy ? (
            <div className="mt-3 flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface2/50 p-3">
              <span className="text-xs font-medium text-text">Copy workflow to profile</span>
              <select
                value={copyTarget}
                onChange={(e) => setCopyTarget(e.target.value)}
                className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
              >
                <option value="">Choose profile…</option>
                {profiles
                  .filter((p) => p.id !== recording.profileId)
                  .map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
              </select>
              <Button
                size="sm"
                variant="primary"
                onClick={() => void handleCopy()}
                disabled={!copyTarget}
              >
                Copy
              </Button>
            </div>
          ) : null}
          {expanded ? (
            <div
              className="mt-3 space-y-1 border-t border-line pt-3"
              data-testid={`human-steps-${recording.recordingId}`}
            >
              <ReplayPathBreakdown
                idPrefix={recording.recordingId}
                steps={recording.steps.map((step) => ({
                  seq: step.seq,
                  tool: KIND_LABEL[step.kind] ?? step.kind,
                }))}
                compiled={compiled}
                loading={compiledLoading}
              />
              {recording.steps.map((step) => (
                <div key={step.seq} className="flex items-start gap-2 text-xs">
                  <CircleCheck size={13} className="mt-0.5 shrink-0 text-success" />
                  <div className="min-w-0 flex-1">
                    <p className="font-medium text-text">
                      {step.seq}. {KIND_LABEL[step.kind] ?? step.kind}
                      {step.variable ? (
                        <span className="ml-2 rounded-full bg-clay-500/10 px-2 py-0.5 text-[11px] text-clay-600 dark:text-clay-300">
                          {step.variable}
                        </span>
                      ) : null}
                    </p>
                    <p className="mt-0.5 line-clamp-2 font-mono text-[11px] text-muted">
                      {step.transform
                        ? `${step.transform.op}(${step.transform.args.join(", ")})`
                        : (step.url ??
                          (step.locator || step.selector ? formatLocator(step) : null) ??
                          step.value ??
                          step.key ??
                          (step.condition ? `If ${step.condition.expected}` : ""))}
                    </p>
                  </div>
                </div>
              ))}
            </div>
          ) : null}
        </div>
      </Card>
      <WorkflowHistoryDialog
        recordingId={recording.recordingId}
        open={showHistory}
        onClose={() => setShowHistory(false)}
      />
      <NewTaskDialog
        open={showSchedule}
        startScheduled
        initialRecordingId={recording.recordingId}
        onClose={() => setShowSchedule(false)}
        onCreated={() => setShowSchedule(false)}
        onRecordNew={() => setShowSchedule(false)}
      />
    </li>
  );
}

/**
 * Post-replay promotion ("Save actions as steps"). The run just proved each
 * AI action works on the live page, so convertible steps become a "(cached)"
 * copy that replays free. Data provenance is shown per step — constants the
 * human drove, values re-read live, cleanups recomputed — never frozen
 * model output. The original workflow is never modified.
 */
export function PromoteBox({ recordingId }: { recordingId: string }) {
  const [candidates, setCandidates] = useState<PromotedCandidate[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [applying, setApplying] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadPreview = async () => {
    setLoading(true);
    setError(null);
    try {
      setCandidates(await promotePreview(recordingId));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setLoading(false);
    }
  };

  const apply = async (stepSeq: number) => {
    setApplying(stepSeq);
    setError(null);
    try {
      const copy = await promoteApply(recordingId, stepSeq);
      toast(
        "success",
        `Saved "${copy.name}" (${copy.steps} steps) — replay it once to confirm a free run.`,
      );
      setCandidates(null);
      void useHumanRecordingStore.getState().load();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setApplying(null);
    }
  };

  if (!candidates) {
    return (
      <div className="mt-2">
        <button
          type="button"
          onClick={() => void loadPreview()}
          disabled={loading}
          className="rounded-lg border border-success/40 bg-success/10 px-2.5 py-1.5 text-xs font-medium text-success-strong hover:bg-success/20 disabled:opacity-40 dark:text-success"
          data-testid={`promote-preview-${recordingId}`}
        >
          {loading ? "Checking…" : "Save this run's AI work as reusable steps"}
        </button>
        {error ? <p className="mt-1 text-[11px] text-danger">{error}</p> : null}
      </div>
    );
  }

  return (
    <div
      className="mt-2 space-y-2 rounded-xl border border-line bg-surface2/50 p-3"
      data-testid={`promote-preview-box-${recordingId}`}
    >
      {candidates.map((candidate) => (
        <div key={candidate.stepSeq}>
          {candidate.convertible ? (
            <>
              <p className="text-xs font-medium text-text">
                AI step {candidate.stepSeq} → {candidate.steps.length} reusable step
                {candidate.steps.length === 1 ? "" : "s"}
              </p>
              {candidate.note ? (
                <p className="mt-0.5 text-[11px] text-muted">Note: {candidate.note}</p>
              ) : null}
              {candidate.residualAi ? (
                <p className="mt-0.5 text-[11px] text-muted">
                  …then the original AI step continues from the current page (anchored against
                  redoing the steps above) for the judgment calls.
                </p>
              ) : null}
              <ul className="mt-1 space-y-1">
                {candidate.steps
                  .filter((promoted) => !!promoted?.step?.kind)
                  .map((promoted, index) => (
                    <li
                      key={index}
                      className="flex flex-wrap items-center gap-2 text-[11px] text-muted"
                    >
                      <span className="font-medium text-text">
                        {promoted.transform
                          ? `Clean up → ${promoted.step.variable ?? "value"}`
                          : `${promoted.step.kind}${promoted.step.variable ? ` → ${promoted.step.variable}` : ""}`}
                      </span>
                      <span
                        className="rounded-full bg-clay-500/10 px-2 py-0.5 text-clay-600 dark:text-clay-300"
                        title="Where this step's data comes from on the next replay"
                      >
                        {promoted.origin}
                      </span>
                    </li>
                  ))}
              </ul>
              <button
                type="button"
                onClick={() => void apply(candidate.stepSeq)}
                disabled={applying !== null}
                className="mt-2 rounded-lg border border-success/40 bg-success/10 px-2.5 py-1.5 text-xs font-medium text-success-strong hover:bg-success/20 disabled:opacity-40 dark:text-success"
                data-testid={`promote-apply-${recordingId}-${candidate.stepSeq}`}
              >
                {applying === candidate.stepSeq
                  ? "Saving…"
                  : `Save ${candidate.steps.length} steps (keeps the original)`}
              </button>
            </>
          ) : (
            <p className="text-[11px] text-muted">
              AI step {candidate.stepSeq} stays AI-driven: {candidate.reason}
            </p>
          )}
        </div>
      ))}
      {error ? <p className="mt-1 text-[11px] text-danger">{error}</p> : null}
    </div>
  );
}
