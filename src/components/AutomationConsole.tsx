import { useState } from "react";

import { initAutomationEvents, useAutomationStore } from "../stores/automationStore";
import type {
  ActionResult,
  PageModel,
  PageSnapshot,
  ScreenshotData,
  SessionDescriptor,
  SnapshotElement,
} from "../types";

/** Renders a flat, actionable view of a snapshot's elements. */
function flattenElements(elements: SnapshotElement[]): SnapshotElement[] {
  const out: SnapshotElement[] = [];
  const walk = (list: SnapshotElement[]) => {
    for (const element of list) {
      out.push(element);
      walk(element.children);
    }
  };
  walk(elements);
  return out;
}

function elementLabel(element: SnapshotElement): string {
  const role = element.role ? `[${element.role}] ` : "";
  const name = element.name ? `${element.name} ` : "";
  const text = element.text && element.text !== element.name ? `"${element.text}"` : "";
  const value = element.value ? `="${element.value}"` : "";
  return `${role}${name}${text}${value} ${element.tag}`.trim();
}

function resultSummary(result: ActionResult | null): string {
  if (!result) return "No actions yet.";
  if (result.status === "COMPLETED") {
    return `${result.actionId} completed in ${result.durationMs}ms`;
  }
  return `${result.actionId} ${result.status.toLowerCase()}: ${result.error?.message ?? "failed"}`;
}

export function AutomationConsole({
  session,
  page,
}: {
  session: SessionDescriptor;
  page: PageModel;
}) {
  const {
    capabilities,
    snapshots,
    screenshots,
    lastResult,
    busy,
    error,
    loadCapabilities,
    navigate,
    reload,
    snapshot,
    screenshot,
    clickRef,
    fillRef,
    evaluate,
    clearError,
  } = useAutomationStore();
  const [url, setUrl] = useState(page.url || "");
  const [script, setScript] = useState("");
  const [evaluation, setEvaluation] = useState<string | null>(null);
  const [expanded, setExpanded] = useState(false);

  const pageSnapshot = snapshots[page.pageId] ?? null;
  const pageScreenshot = screenshots[page.pageId] ?? null;
  const pageResult =
    lastResult[`navigate:${page.pageId}`] ?? lastResult[`snapshot:${page.pageId}`] ?? null;
  const canSnapshot = capabilities[session.sessionId]?.capabilities.some(
    (c) => c.name === "automation.snapshots" && c.support === "supported",
  );
  const canScreenshot = capabilities[session.sessionId]?.capabilities.some(
    (c) => c.name === "automation.screenshots" && c.support === "supported",
  );

  function handleToggle() {
    const next = !expanded;
    setExpanded(next);
    if (next) {
      initAutomationEvents();
      void loadCapabilities(session.sessionId);
    }
  }

  function handleNavigate() {
    if (url.trim()) void navigate(session.sessionId, page.pageId, url.trim());
  }

  function handleSnapshot() {
    void snapshot(session.sessionId, page.pageId);
  }

  function handleScreenshot() {
    void screenshot(session.sessionId, page.pageId);
  }

  function handleClickRef(refId: string) {
    void clickRef(session.sessionId, page.pageId, refId);
  }

  function handleFillRef(refId: string) {
    const value = window.prompt("Value to fill");
    if (value !== null) void fillRef(session.sessionId, page.pageId, refId, value);
  }

  function handleEvaluate() {
    if (script.trim()) {
      void evaluate(session.sessionId, page.pageId, script.trim()).then((result) => {
        if (result?.status === "COMPLETED") {
          setEvaluation(JSON.stringify(result.data, null, 2));
        }
      });
    }
  }

  return (
    <div
      data-testid="automation-console"
      className="mt-3 rounded-md border border-indigo-100 bg-indigo-50/40 px-3 py-2"
    >
      <div className="flex items-center justify-between gap-2">
        <p className="text-sm font-medium text-slate-700">Automation</p>
        <button
          type="button"
          onClick={handleToggle}
          className="rounded-md border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100"
        >
          {expanded ? "Hide" : "Open"}
        </button>
      </div>

      {expanded ? (
        <div className="mt-2 space-y-2">
          {error ? (
            <div className="flex items-center justify-between rounded-md border border-red-200 bg-red-50 px-3 py-2">
              <p className="text-xs text-red-700" role="alert">
                {error}
              </p>
              <button
                type="button"
                onClick={clearError}
                className="text-xs font-medium text-red-700 underline"
              >
                Dismiss
              </button>
            </div>
          ) : null}

          <div className="flex items-center gap-2">
            <input
              type="text"
              value={url}
              onChange={(event) => setUrl(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") handleNavigate();
              }}
              placeholder="https://example.com"
              aria-label="URL"
              className="w-full rounded-md border border-slate-300 px-2.5 py-1 text-sm text-slate-700"
            />
            <button
              type="button"
              disabled={busy !== null}
              onClick={handleNavigate}
              className="rounded-md bg-indigo-600 px-3 py-1 text-xs font-medium text-white hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
            >
              Go
            </button>
            <button
              type="button"
              disabled={busy !== null}
              onClick={() => void reload(session.sessionId, page.pageId)}
              className="rounded-md border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-50"
            >
              Reload
            </button>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={busy !== null || !canSnapshot}
              onClick={handleSnapshot}
              className="rounded-md border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-50"
            >
              Snapshot
            </button>
            <button
              type="button"
              disabled={busy !== null || !canScreenshot}
              onClick={handleScreenshot}
              className="rounded-md border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-50"
            >
              Screenshot
            </button>
            <p className="text-xs text-slate-500">{resultSummary(pageResult)}</p>
          </div>

          {pageSnapshot ? (
            <SnapshotTree
              snapshot={pageSnapshot}
              onClickRef={handleClickRef}
              onFillRef={handleFillRef}
            />
          ) : null}

          {pageScreenshot ? <ScreenshotPreview data={pageScreenshot} /> : null}

          <div className="space-y-1">
            <textarea
              value={script}
              onChange={(event) => setScript(event.target.value)}
              placeholder="document.title"
              aria-label="Evaluate script"
              rows={2}
              className="w-full rounded-md border border-slate-300 px-2.5 py-1 font-mono text-xs text-slate-700"
            />
            <div className="flex items-center gap-2">
              <button
                type="button"
                disabled={busy !== null || !script.trim()}
                onClick={handleEvaluate}
                className="rounded-md border border-slate-300 px-2.5 py-1 text-xs font-medium text-slate-700 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Evaluate
              </button>
              {evaluation ? (
                <pre className="max-h-40 overflow-auto flex-1 rounded bg-white px-2 py-1 text-xs text-slate-600">
                  {evaluation}
                </pre>
              ) : null}
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}

function SnapshotTree({
  snapshot,
  onClickRef,
  onFillRef,
}: {
  snapshot: PageSnapshot;
  onClickRef: (refId: string) => void;
  onFillRef: (refId: string) => void;
}) {
  const elements = flattenElements(snapshot.elements);
  return (
    <div className="rounded-md border border-slate-200 bg-white px-3 py-2">
      <p className="mb-1 truncate text-xs text-slate-500" data-testid="snapshot-url">
        {snapshot.url} {snapshot.truncated ? "(truncated)" : ""}
      </p>
      {elements.length === 0 ? (
        <p className="text-xs text-slate-500">No interactive elements found.</p>
      ) : (
        <ul className="max-h-48 space-y-1 overflow-auto" data-testid="snapshot-list">
          {elements.map((element) => (
            <li
              key={element.refId || `${element.tag}-${element.selector}`}
              className="flex items-center justify-between gap-2 rounded border border-slate-100 bg-slate-50 px-2 py-1"
            >
              <span className="truncate font-mono text-xs text-slate-600">
                {elementLabel(element)}
              </span>
              <span className="flex shrink-0 items-center gap-1">
                <button
                  type="button"
                  onClick={() => onClickRef(element.refId)}
                  disabled={!element.refId}
                  className="rounded border border-slate-300 px-1.5 py-0.5 text-[10px] text-slate-700 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-40"
                >
                  Click
                </button>
                <button
                  type="button"
                  onClick={() => onFillRef(element.refId)}
                  disabled={!element.refId || !element.states.editable}
                  className="rounded border border-slate-300 px-1.5 py-0.5 text-[10px] text-slate-700 hover:bg-slate-100 disabled:cursor-not-allowed disabled:opacity-40"
                >
                  Fill
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function ScreenshotPreview({ data }: { data: ScreenshotData }) {
  return (
    <div className="rounded-md border border-slate-200 bg-white px-3 py-2">
      <img
        data-testid="screenshot-preview"
        src={`data:${data.mime};base64,${data.base64}`}
        alt="Page screenshot"
        className="max-h-64 w-full rounded object-contain"
      />
    </div>
  );
}
