import { useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronRight,
  LayoutList,
  Loader2,
  MousePointer2,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";

import { Button, Modal, toast } from "./ui";
import { pickWatchArea, releaseWatchPreview, watchOutline } from "../services/watch";
import { toKeresError } from "../lib/errors";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import type { PageOutline, PageOutlineNode, PickedTarget } from "../types";

function stabilityLabel(value: string): string {
  if (value === "stable") return "Stable";
  if (value === "good") return "Good";
  return "May change";
}

function nodeFromPick(target: PickedTarget): PageOutlineNode {
  const count = target.itemCount ?? 0;
  const label =
    target.text.trim().replace(/\s+/g, " ").slice(0, 48) ||
    target.name ||
    (target.tag ? `${target.tag} area` : "Selected area");
  return {
    id: `picked_${Date.now()}`,
    label,
    description: count > 0 ? `${count} item${count === 1 ? "" : "s"} found here` : "Selected area",
    selector: target.selector,
    itemSelector: target.itemSelector ?? null,
    itemCount: count,
    stability: "good",
    role: target.role ?? "",
    tag: target.tag,
    sample: target.samples?.[0] ?? target.sampleKey ?? target.text,
    depth: 1,
    suggested: true,
  };
}

function NodeRow({
  node,
  onChoose,
}: {
  node: PageOutlineNode;
  onChoose: (node: PageOutlineNode, pageMode?: "spa" | "static") => void;
}) {
  return (
    <div
      className="flex flex-wrap items-start gap-2 rounded-xl border border-line bg-surface px-3 py-2.5"
      style={{ marginLeft: `${Math.max(0, node.depth - 1) * 14}px` }}
    >
      <span className="mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-brand-500/10 text-brand-500">
        <LayoutList size={14} aria-hidden="true" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <p className="truncate text-sm font-medium text-text">{node.label}</p>
          <span className="rounded-full border border-line px-2 py-0.5 text-[10px] text-muted">
            {stabilityLabel(node.stability)}
          </span>
        </div>
        <p className="mt-0.5 text-[11px] text-muted">{node.description}</p>
        {node.sample ? (
          <p className="mt-1 line-clamp-1 text-[11px] text-faint">“{node.sample}”</p>
        ) : null}
      </div>
      <Button
        size="sm"
        variant="secondary"
        onClick={() => onChoose(node)}
        data-testid={`outline-choose-${node.id}`}
      >
        Watch this
      </Button>
    </div>
  );
}

export function PageOutlinePicker({
  open,
  onClose,
  profileId,
  pageUrl,
  onChoose,
}: {
  open: boolean;
  onClose: () => void;
  profileId: string;
  pageUrl: string;
  onChoose: (node: PageOutlineNode, pageMode?: "spa" | "static") => void;
}) {
  const developerMode = useDeveloperMode();
  const [outline, setOutline] = useState<PageOutline | null>(null);
  const [loading, setLoading] = useState(false);
  const [picking, setPicking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showAll, setShowAll] = useState(false);
  const chosenRef = useRef(false);

  const load = async () => {
    if (!profileId || !pageUrl.trim()) return;
    setLoading(true);
    setError(null);
    try {
      setOutline(await watchOutline(profileId, pageUrl.trim()));
    } catch (cause) {
      setError(toKeresError(cause).message || "Could not read the page structure.");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    setOutline(null);
    setShowAll(false);
    setError(null);
    chosenRef.current = false;
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, profileId, pageUrl]);

  const cancel = async () => {
    if (!chosenRef.current && profileId && pageUrl.trim()) {
      await releaseWatchPreview(profileId, pageUrl.trim());
    }
    onClose();
  };

  const finish = async (node: PageOutlineNode, pageMode?: "spa" | "static") => {
    chosenRef.current = true;
    try {
      await releaseWatchPreview(profileId, pageUrl.trim());
    } catch {
      /* the preview may already be closed */
    }
    toast("success", `Selected ${node.label}.`);
    onChoose(node, pageMode);
    onClose();
  };

  const pick = async () => {
    if (!profileId || !pageUrl.trim() || picking) return;
    setPicking(true);
    setError(null);
    try {
      const target = await pickWatchArea(profileId, pageUrl.trim());
      if (!target) return;
      const node = nodeFromPick(target);
      await finish(node, target.pageMode === "spa" ? "spa" : "static");
    } catch (cause) {
      setError(toKeresError(cause).message || "Could not pick an area.");
    } finally {
      setPicking(false);
    }
  };

  const suggested = useMemo(
    () => (outline ? outline.nodes.filter((node) => outline.suggestions.includes(node.id)) : []),
    [outline],
  );

  const choose = (node: PageOutlineNode) => {
    void finish(node);
  };

  return (
    <Modal
      open={open}
      onClose={() => void cancel()}
      title="Choose an area"
      wide
      footer={
        <div className="flex w-full items-center justify-between gap-2">
          <div className="flex gap-2">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => void load()}
              disabled={loading || picking}
            >
              <RefreshCw size={12} className={loading ? "animate-spin" : ""} /> Refresh
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void pick()}
              disabled={picking || !profileId || !pageUrl.trim()}
              data-testid="outline-pick-on-page"
            >
              <MousePointer2 size={12} /> {picking ? "Click in the browser..." : "Pick on page"}
            </Button>
          </div>
          <Button size="sm" variant="ghost" onClick={() => void cancel()}>
            Cancel
          </Button>
        </div>
      }
    >
      <div className="space-y-3" data-testid="page-outline">
        <p className="text-xs text-muted">
          Start with an area Keres recognizes, or click the part of the page that changes. You can
          refine the exact items next.
        </p>

        {loading ? (
          <p className="flex items-center gap-2 rounded-xl bg-surface2 px-3 py-4 text-sm text-muted">
            <Loader2 size={14} className="animate-spin" /> Reading the page…
          </p>
        ) : error ? (
          <div className="rounded-xl border border-danger/40 bg-danger/5 px-3 py-3 text-xs text-danger">
            {error}
          </div>
        ) : outline ? (
          <>
            <div className="space-y-2">
              <div className="flex items-center gap-2">
                <p className="text-xs font-semibold uppercase tracking-wide text-muted">
                  Suggested areas
                </p>
                <ShieldCheck size={12} className="text-success" aria-hidden="true" />
                <span className="text-[11px] text-faint">Safe choices first</span>
              </div>
              {suggested.length > 0 ? (
                suggested.map((node) => <NodeRow key={node.id} node={node} onChoose={choose} />)
              ) : (
                <p className="rounded-xl bg-surface2 px-3 py-2 text-xs text-muted">
                  No obvious areas found. Browse the page structure below.
                </p>
              )}
            </div>

            {developerMode ? (
              <button
                type="button"
                onClick={() => setShowAll((value) => !value)}
                className="flex w-full items-center gap-2 rounded-xl border border-line px-3 py-2 text-left text-xs font-medium text-text hover:bg-surface2"
                data-testid="outline-browse-all"
              >
                <ChevronRight
                  size={13}
                  className={showAll ? "rotate-90 transition-transform" : "transition-transform"}
                />
                {showAll ? "Hide technical page structure" : "Technical: show page structure"}
              </button>
            ) : null}

            {developerMode && showAll ? (
              <div className="space-y-1.5" data-testid="outline-tree">
                {outline.nodes.map((node) => (
                  <NodeRow key={node.id} node={node} onChoose={choose} />
                ))}
              </div>
            ) : null}
          </>
        ) : null}
      </div>
    </Modal>
  );
}
