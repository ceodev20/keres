import { Badge } from "./ui";
import type { CompiledTask, StepMode } from "../types";

const MODE_LABELS: Record<StepMode, string> = {
  deterministic: "Runs free",
  query: "Re-reads live",
  intelligence: "Needs AI",
  skipped_planning_read: "Skipped",
};

const MODE_TONES: Record<StepMode, "success" | "info" | "warning" | "neutral"> = {
  deterministic: "success",
  query: "info",
  intelligence: "warning",
  skipped_planning_read: "neutral",
};

/**
 * How a recording replays without the AI: per-step behavior (free, live
 * re-read, needs AI, skipped discovery) plus where each value came from
 * (you, the page, or invented by the model).
 */
export function ReplayPathBreakdown({
  idPrefix,
  steps,
  compiled,
  loading,
  firstRunLine,
}: {
  /** Unique prefix for test ids (the recording id). */
  idPrefix: string;
  /** Recorded steps (seq + tool name) for labeling. */
  steps: { seq: number; tool: string }[];
  compiled: CompiledTask | undefined;
  loading: boolean;
  /** Optional "First run cost …" line (agent recordings). */
  firstRunLine?: string | null;
}) {
  if (loading && !compiled) {
    return <p className="px-1 py-2 text-xs text-faint">Compiling replay plan…</p>;
  }
  if (!compiled) return null;

  const toolOf = (seq: number) => steps.find((step) => step.seq === seq)?.tool;
  const invented = compiled.provenance.filter((entry) => entry.provenance === "model_invented");
  const fromYou = compiled.provenance.filter(
    (entry) => entry.provenance === "user_provided",
  ).length;

  return (
    <div
      className="mb-2 space-y-2 rounded-xl bg-surface2/60 px-3 py-2.5"
      data-testid={`replaypath-${idPrefix}`}
    >
      <p className="text-xs text-muted">
        Replay plan:{" "}
        <span className="font-medium text-text">
          {compiled.stats.intelligenceCount === 0
            ? "runs fully free — no AI calls"
            : `${compiled.stats.intelligenceCount} step${compiled.stats.intelligenceCount === 1 ? "" : "s"} need${compiled.stats.intelligenceCount === 1 ? "s" : ""} the AI`}
        </span>
        {` · ${compiled.stats.edgeCount} live value flow${compiled.stats.edgeCount === 1 ? "" : "s"}`}
        {` · ${fromYou} value${fromYou === 1 ? "" : "s"} from you`}
        {firstRunLine ? ` · first run: ${firstRunLine}` : ""}
      </p>
      <details data-testid={`stepdetails-${idPrefix}`}>
        <summary className="cursor-pointer text-xs text-muted hover:text-text">
          Step details · {compiled.stepModes.length} steps
        </summary>
        <ul className="mt-1 space-y-1">
          {compiled.stepModes.map((entry) => (
            <li
              key={entry.seq}
              className="flex flex-wrap items-center gap-2 text-xs"
              data-testid={`stepmode-${idPrefix}-${entry.seq}`}
            >
              <span className="font-mono text-faint">{entry.seq}.</span>
              <span className="font-medium text-text">{toolOf(entry.seq) ?? "step"}</span>
              <Badge tone={MODE_TONES[entry.mode]}>{MODE_LABELS[entry.mode]}</Badge>
              {entry.mode === "intelligence" ? (
                <span className="text-muted">
                  {invented
                    .filter((provenance) => provenance.seq === entry.seq)
                    .map((provenance) =>
                      provenance.role === "password" || provenance.role === "code"
                        ? `regenerates fresh ${provenance.role}`
                        : `AI re-derives the ${provenance.role ?? "value"}`,
                    )
                    .join("; ") || "AI judgment on replay"}
                </span>
              ) : null}
            </li>
          ))}
        </ul>
      </details>
    </div>
  );
}

/** Row badge: free replay vs needs-AI, once the compiled plan is known. */
export function ReplayBadge({ idPrefix, compiled }: { idPrefix: string; compiled: CompiledTask }) {
  const count = compiled.stats.intelligenceCount;
  return count === 0 ? (
    <Badge tone="success" testId={`freereplay-${idPrefix}`}>
      Free replay
    </Badge>
  ) : (
    <Badge tone="warning" testId={`aisteps-${idPrefix}`}>
      Uses AI for {count}
    </Badge>
  );
}
