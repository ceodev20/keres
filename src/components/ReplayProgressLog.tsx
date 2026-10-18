import { useEffect, useRef } from "react";
import { Square } from "lucide-react";

import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { Button } from "./ui";

/**
 * Live replay log + Stop button. While a replay runs it streams the
 * backend's plain-language lines (each step, each AI action) so the user
 * watches the work instead of a spinner; after the run it stays for review.
 * `runId` scopes the view to the run this panel started — parallel panels
 * never show each other's runs.
 */
export function ReplayProgressLog({ runId }: { runId: string | null }) {
  const run = useHumanRecordingStore((s) => s.activeRun);
  const stopReplay = useHumanRecordingStore((s) => s.stopReplay);
  const clearReplayLog = useHumanRecordingStore((s) => s.clearReplayLog);
  const endRef = useRef<HTMLDivElement>(null);

  const visible = run && runId && run.runId === runId ? run : null;

  useEffect(() => {
    // Optional call: jsdom (unit tests) has no scrollIntoView.
    endRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [visible?.log.length, visible?.active]);

  if (!visible) return null;
  if (!visible.active && visible.log.length === 0) return null;

  return (
    <div
      className="mt-2 rounded-xl border border-line bg-surface2/50 p-3"
      data-testid="replay-progress-log"
    >
      <div className="flex items-center justify-between gap-2">
        <p className="text-xs font-medium text-text">
          {visible.active ? "Replaying — live progress" : "Replay log"}
        </p>
        {visible.active ? (
          <Button
            size="sm"
            variant="secondary"
            onClick={() => void stopReplay()}
            data-testid="replay-stop"
            title="Stop the replay at the next safe point"
          >
            <Square size={12} /> Stop
          </Button>
        ) : (
          <button
            type="button"
            onClick={() => clearReplayLog()}
            className="text-[11px] text-faint hover:text-text"
            data-testid="replay-log-dismiss"
          >
            Dismiss
          </button>
        )}
      </div>
      {visible.log.length === 0 ? (
        <p className="mt-1 text-xs text-muted">Starting…</p>
      ) : (
        <ul className="mt-1 max-h-40 space-y-0.5 overflow-y-auto text-xs text-muted">
          {visible.log.map((line, i) => (
            <li
              // Lines are append-only backend messages; index keys are stable.
              // eslint-disable-next-line react/no-array-index-key
              key={`${i}-${line.slice(0, 24)}`}
              className={i === visible.log.length - 1 && visible.active ? "text-text" : undefined}
            >
              {line}
            </li>
          ))}
        </ul>
      )}
      <div ref={endRef} />
    </div>
  );
}
