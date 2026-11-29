import { useEffect, useState } from "react";
import { History, Loader2, RotateCcw } from "lucide-react";

import { Button, Modal, toast } from "./ui";
import {
  ensureWorkflow,
  getWorkflowRevision,
  listWorkflowRevisions,
  saveWorkflow,
} from "../services/workflow";
import type { WorkflowDefinition } from "../types";

/**
 * Canonical workflow revision history (ADR-074). Restoring copies the chosen
 * revision forward as a NEW revision, so history is never rewritten.
 */
export function WorkflowHistoryDialog({
  recordingId,
  open,
  onClose,
}: {
  recordingId: string;
  open: boolean;
  onClose: () => void;
}) {
  const [revisions, setRevisions] = useState<number[]>([]);
  const [selected, setSelected] = useState<WorkflowDefinition | null>(null);
  const [loading, setLoading] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    setSelected(null);
    (async () => {
      try {
        let available = await listWorkflowRevisions(recordingId);
        if (available.length === 0) {
          // Legacy recording: canonicalize it once, then show revision 1.
          await ensureWorkflow(recordingId);
          available = await listWorkflowRevisions(recordingId);
        }
        if (cancelled) return;
        setRevisions(available);
        if (available.length > 0) {
          const latest = await getWorkflowRevision(recordingId, available[0]);
          if (!cancelled) setSelected(latest);
        }
      } catch (cause) {
        if (!cancelled) {
          setError(cause instanceof Error ? cause.message : "Could not load history.");
        }
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [open, recordingId]);

  async function pick(revision: number) {
    setLoading(true);
    setError(null);
    try {
      setSelected(await getWorkflowRevision(recordingId, revision));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not load that revision.");
    } finally {
      setLoading(false);
    }
  }

  async function restore() {
    if (!selected || restoring) return;
    setRestoring(true);
    setError(null);
    try {
      const latest = revisions[0] ?? selected.revision;
      const restored = await saveWorkflow({
        ...selected,
        revision: latest + 1,
        updatedAtMs: 0,
      });
      toast("success", `Restored revision ${selected.revision} as revision ${restored.revision}.`);
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not restore that revision.");
    } finally {
      setRestoring(false);
    }
  }

  return (
    <Modal open={open} onClose={onClose} title="Workflow history" wide>
      <div className="space-y-4" data-testid="workflow-history">
        <p className="text-xs text-muted">
          Revisions are immutable. Restoring copies the chosen version forward as a new revision.
        </p>
        {loading ? (
          <p className="flex items-center gap-2 text-sm text-muted">
            <Loader2 size={14} className="animate-spin" aria-hidden="true" />
            Loading history…
          </p>
        ) : revisions.length === 0 ? (
          <p className="text-sm text-muted">No saved revisions yet.</p>
        ) : (
          <div className="grid gap-3 sm:grid-cols-[180px_1fr]">
            <ul className="space-y-1">
              {revisions.map((revision) => (
                <li key={revision}>
                  <button
                    type="button"
                    onClick={() => void pick(revision)}
                    className={`flex w-full items-center gap-2 rounded-lg border px-2.5 py-1.5 text-left text-xs ${
                      selected?.revision === revision
                        ? "border-brand-500/50 bg-brand-500/10 text-text"
                        : "border-line text-muted hover:bg-surface2 hover:text-text"
                    }`}
                    data-testid={`workflow-revision-${revision}`}
                  >
                    <History size={12} aria-hidden="true" />
                    Revision {revision}
                  </button>
                </li>
              ))}
            </ul>
            {selected ? (
              <div className="rounded-xl border border-line bg-surface2/50 p-3">
                <p className="text-sm font-medium text-text">{selected.name}</p>
                <p className="mt-0.5 text-xs text-muted">
                  {selected.steps.length} step{selected.steps.length === 1 ? "" : "s"} ·{" "}
                  {selected.source.kind} · saved{" "}
                  {selected.updatedAtMs
                    ? new Date(selected.updatedAtMs).toLocaleString()
                    : "unknown"}
                </p>
                <p className="mt-1 text-xs text-muted">{selected.goal || "No goal recorded."}</p>
                <div className="mt-3 flex justify-end">
                  <Button
                    size="sm"
                    onClick={() => void restore()}
                    disabled={restoring}
                    data-testid="workflow-history-restore"
                  >
                    {restoring ? (
                      <Loader2 size={12} className="animate-spin" aria-hidden="true" />
                    ) : (
                      <RotateCcw size={12} aria-hidden="true" />
                    )}
                    Restore this revision
                  </Button>
                </div>
              </div>
            ) : null}
          </div>
        )}
        {error ? (
          <p
            className="rounded-lg border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger"
            role="alert"
          >
            {error}
          </p>
        ) : null}
      </div>
    </Modal>
  );
}
