import { useCallback, useEffect, useState } from "react";
import { Brain, Plus, Trash2 } from "lucide-react";

import { Badge, Button, Card, CardBody, CardHeader, ConfirmDialog } from "./ui";
import { useAgentStore } from "../stores/agentStore";
import type { AgentDefinition, MemoryItem } from "../types";

const RETENTION_LABELS: Record<string, string> = {
  days_30: "kept for 30 days",
  days_90: "kept for 90 days",
  permanent: "kept until deleted",
};

function expiryLabel(item: MemoryItem): string | null {
  if (!item.expiresAtMs) return null;
  const days = Math.ceil((item.expiresAtMs - Date.now()) / 86_400_000);
  if (days <= 0) return "expires today";
  return `expires in ${days} day${days === 1 ? "" : "s"}`;
}

/**
 * Stage 21 inspection surface: what does this agent remember? Users can add
 * explicit notes, delete single items, or clear everything. The model cannot
 * delete — deletion is a user capability until Stage 22 approvals exist.
 */
export function MemoryCard({ agent }: { agent: AgentDefinition }) {
  const { memoryByAgent, memoryLoadingId, loadMemory, removeMemory, clearMemory } = useAgentStore();
  const [adding, setAdding] = useState(false);
  const [note, setNote] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);
  const enabled = agent.memoryPolicy?.enabled ?? false;
  const items = memoryByAgent[agent.id];

  useEffect(() => {
    void loadMemory(agent.id);
  }, [agent.id, loadMemory]);

  const submitNote = useCallback(async () => {
    if (!note.trim()) return;
    const ok = await useAgentStore.getState().addMemoryNote(agent.id, note.trim());
    if (ok) {
      setNote("");
      setAdding(false);
    }
  }, [agent.id, note]);

  return (
    <Card data-testid="memory-card">
      <CardHeader
        title={
          <span className="flex items-center gap-2">
            <Brain size={13} className="text-brand-500" aria-hidden="true" />
            Memory
          </span>
        }
        actions={
          enabled ? (
            <div className="flex items-center gap-1.5">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => setAdding((value) => !value)}
                data-testid="memory-add-toggle"
              >
                <Plus size={12} aria-hidden="true" /> Add note
              </Button>
              {items && items.length > 0 ? (
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => setConfirmClear(true)}
                  data-testid="memory-clear"
                >
                  <Trash2 size={12} aria-hidden="true" /> Forget all
                </Button>
              ) : null}
            </div>
          ) : undefined
        }
      />
      <CardBody className="space-y-3">
        {!enabled ? (
          <p className="text-sm text-muted" data-testid="memory-disabled-note">
            Memory is off. This agent starts every run fresh. Turn it on in the agent settings to
            let it remember facts across runs.
          </p>
        ) : adding ? (
          <div className="space-y-2">
            <label className="sr-only" htmlFor={`memory-note-${agent.id}`}>
              New memory note
            </label>
            <textarea
              id={`memory-note-${agent.id}`}
              value={note}
              onChange={(event) => setNote(event.target.value)}
              rows={2}
              placeholder="e.g. Always use the concise reply style with this client."
              className="w-full resize-none rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text placeholder:text-faint focus-visible:outline-2 focus-visible:outline-brand-500"
              data-testid="memory-note-input"
            />
            <div className="flex justify-end gap-2">
              <Button variant="secondary" size="sm" onClick={() => setAdding(false)}>
                Cancel
              </Button>
              <Button size="sm" disabled={!note.trim()} onClick={() => void submitNote()}>
                Save
              </Button>
            </div>
          </div>
        ) : memoryLoadingId === agent.id && !items ? (
          <p className="text-sm text-muted">Loading memory...</p>
        ) : !items || items.length === 0 ? (
          <p className="text-sm text-muted" data-testid="memory-empty">
            Nothing remembered yet (
            {RETENTION_LABELS[agent.memoryPolicy.retention] ?? "policy-managed retention"}
            ). The agent saves what it learns during runs here.
          </p>
        ) : (
          <ul className="space-y-2" data-testid="memory-list">
            {items.map((item) => (
              <li
                key={item.id}
                className="group flex items-start gap-2 rounded-lg border border-line bg-surface px-3 py-2"
                data-testid={`memory-item-${item.id}`}
              >
                <div className="min-w-0 flex-1">
                  <p className="break-words text-sm text-text">{item.content}</p>
                  <p className="mt-0.5 flex flex-wrap items-center gap-1.5 text-xs text-faint">
                    <Badge tone="neutral">{item.kind}</Badge>
                    <span>
                      source: {item.source} · {item.confidence}
                    </span>
                    {expiryLabel(item) ? <span>· {expiryLabel(item)}</span> : null}
                  </p>
                </div>
                <button
                  type="button"
                  className="cursor-pointer rounded-md p-1 text-faint transition-colors hover:bg-danger/10 hover:text-danger-strong dark:hover:text-danger"
                  aria-label="Delete memory item"
                  onClick={() => void removeMemory(agent.id, item.id)}
                  data-testid={`memory-delete-${item.id}`}
                >
                  <Trash2 size={13} aria-hidden="true" />
                </button>
              </li>
            ))}
          </ul>
        )}
      </CardBody>
      <ConfirmDialog
        open={confirmClear}
        title="Forget everything?"
        message="This permanently deletes every saved memory for this agent. It cannot be undone."
        confirmLabel="Forget all"
        onConfirm={() => {
          void clearMemory(agent.id);
          setConfirmClear(false);
        }}
        onClose={() => setConfirmClear(false)}
      />
    </Card>
  );
}
