import { useEffect, useState } from "react";
import {
  CalendarClock,
  ChevronDown,
  ChevronRight,
  CircleCheck,
  Copy,
  Play,
  Trash2,
  Loader2,
} from "lucide-react";

import { Badge, Button, Card, ConfirmDialog, toast } from "./ui";
import { EmptyState } from "./EmptyState";
import { ScheduleRecordingDialog } from "./ScheduleRecordingDialog";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";

import { KIND_LABEL, formatLocator } from "../lib/humanFlow";
import { useProfileStore } from "../stores/profileStore";
import type { HumanRecording } from "../types";

function formatDuration(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${ms}ms`;
}

export function HumanRecordingsPanel({ filterProfileId }: { filterProfileId?: string | null }) {
  const { recordings, loading, load, error } = useHumanRecordingStore();
  const [deleteTarget, setDeleteTarget] = useState<HumanRecording | null>(null);

  useEffect(() => {
    void load();
  }, [load]);

  const visible = filterProfileId
    ? recordings.filter((r) => r.profileId === filterProfileId)
    : recordings;

  if (loading && visible.length === 0) {
    return <p className="px-1 text-sm text-muted">Loading human recordings...</p>;
  }

  return (
    <div className="space-y-4" data-testid="human-recordings-panel">
      {error ? (
        <p className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger-strong dark:text-danger">
          {error}
        </p>
      ) : null}

      {visible.length === 0 ? (
        <EmptyState
          icon={<Copy size={20} aria-hidden="true" />}
          title="No human recordings yet"
          description="Record a flow by using the browser — clicks, typing, and extracts are saved and replayable without the AI."
        />
      ) : (
        <ul className="space-y-2">
          {visible.map((recording) => (
            <HumanRecordingRow
              key={recording.recordingId}
              recording={recording}
              onDelete={() => setDeleteTarget(recording)}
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
        title="Delete recording?"
        confirmLabel="Delete"
        message={<>The human recording and its steps will be removed.</>}
      />
    </div>
  );
}

function HumanRecordingRow({
  recording,
  onDelete,
}: {
  recording: HumanRecording;
  onDelete: () => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [showSchedule, setShowSchedule] = useState(false);
  const busy = useHumanRecordingStore((s) => s.busyId) === recording.recordingId;
  const [replayResult, setReplayResult] = useState<null | {
    completed: number;
    total: number;
    error: string | null;
    assists: Array<{ kind: string; detail: string; stepSeq: number }>;
  }>(null);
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

  const handleReplay = async () => {
    setReplayResult(null);
    const result = await useHumanRecordingStore.getState().replay(recording.recordingId);
    if (!result) {
      toast("error", useHumanRecordingStore.getState().error ?? "Replay failed");
      return;
    }
    const assists = (result.aiFixes ?? []).map((f) => ({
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
    if (result.failedStep) {
      toast(
        "error",
        `Stopped at step ${result.failedStep}: ${result.error ?? "unknown"}${suffix ? ` (${suffix})` : ""}`,
      );
      setReplayResult({
        completed: result.completed,
        total: result.total,
        error: result.error,
        assists,
      });
    } else {
      toast(
        "success",
        `Replay finished — ${result.completed}/${result.total} steps${suffix ? ` (${suffix})` : ""}.`,
      );
      setReplayResult({ completed: result.completed, total: result.total, error: null, assists });
    }
  };

  return (
    <li>
      <Card data-testid={`human-recording-row-${recording.recordingId}`}>
        <div className="px-4 py-3">
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2">
                <Badge tone="brand">{recording.steps.length} steps</Badge>
                {(recording.warnings?.length ?? 0) > 0 ? (
                  <span title={(recording.warnings ?? []).join("\n")}>
                    <Badge tone="warning">partial capture</Badge>
                  </span>
                ) : null}
                <p className="truncate text-sm font-medium text-text">{recording.name}</p>
              </div>
              <p className="mt-1 truncate text-xs text-muted">
                {recording.profileId} · {formatDuration(recording.durationMs)} ·{" "}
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
                  </p>
                  {replayResult.assists.map((a) => (
                    <p key={`${a.stepSeq}-${a.kind}`} className="mt-0.5 text-[11px] text-muted">
                      Step {a.stepSeq}:{" "}
                      {a.kind === "repaired"
                        ? "AI found a new selector after the recorded one broke."
                        : "Optional step skipped — its target wasn't on the page."}
                    </p>
                  ))}
                </>
              ) : null}
            </div>
            <div className="flex shrink-0 items-center gap-1">
              <button
                type="button"
                onClick={() => void handleReplay()}
                disabled={busy}
                className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                aria-label="Replay"
                data-testid={`human-replay-${recording.recordingId}`}
              >
                {busy ? <Loader2 size={14} className="animate-spin" /> : <Play size={14} />}
              </button>
              <button
                type="button"
                onClick={() => setShowSchedule(true)}
                disabled={busy}
                className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                aria-label="Schedule replays"
                title="Schedule replays"
                data-testid={`human-schedule-${recording.recordingId}`}
              >
                <CalendarClock size={14} />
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
                onClick={() => setExpanded((v) => !v)}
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
              {recording.steps.map((step) => (
                <div key={step.seq} className="flex items-start gap-2 text-xs">
                  <CircleCheck size={13} className="mt-0.5 shrink-0 text-success" />
                  <div className="min-w-0 flex-1">
                    <p className="font-medium text-text">
                      {step.seq}. {KIND_LABEL[step.kind] ?? step.kind}
                      {step.variable ? (
                        <span className="ml-2 rounded-full bg-brand-500/10 px-2 py-0.5 text-[11px] text-brand-600">
                          {step.variable}
                        </span>
                      ) : null}
                    </p>
                    <p className="mt-0.5 line-clamp-2 font-mono text-[11px] text-muted">
                      {step.url ??
                        (step.locator || step.selector ? formatLocator(step) : null) ??
                        step.value ??
                        step.key ??
                        (step.condition ? `If ${step.condition.expected}` : "")}
                    </p>
                  </div>
                </div>
              ))}
            </div>
          ) : null}
        </div>
      </Card>
      <ScheduleRecordingDialog
        recording={recording}
        open={showSchedule}
        onClose={() => setShowSchedule(false)}
      />
    </li>
  );
}
