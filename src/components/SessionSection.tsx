import { useEffect, useState } from "react";

import { initSessionEvents, useSessionStore } from "../stores/sessionStore";
import type {
  Engine,
  PageModel,
  RuntimeDescriptor,
  SessionCapabilities,
  SessionDescriptor,
  SessionOwner,
  SessionState,
} from "../types";
import { AutomationConsole } from "./AutomationConsole";

const SESSION_STATE_STYLES: Record<SessionState, string> = {
  CREATED: "bg-surface2 text-text",
  STARTING: "bg-warning/10 text-warning-strong dark:text-warning",
  READY: "bg-success/10 text-success-strong dark:text-success",
  ACTIVE: "bg-success/10 text-success-strong dark:text-success",
  IDLE: "bg-surface2 text-text",
  CLOSING: "bg-warning/10 text-warning-strong dark:text-warning",
  CLOSED: "bg-surface2 text-text",
  FAILED: "bg-danger/10 text-danger-strong dark:text-danger",
  INTERRUPTED: "bg-danger/10 text-danger-strong dark:text-danger",
  RECOVERING: "bg-warning/10 text-warning-strong dark:text-warning",
};

const ENGINE_LABELS: Record<Engine, string> = {
  chromium: "Chromium",
  gecko: "Firefox",
  camoufox: "Camoufox",
};

function ownerLabel(owner: SessionOwner): string {
  switch (owner.type) {
    case "user":
      return owner.id ? `user ${owner.id}` : "user (local)";
    case "agent":
      return `agent ${owner.id}`;
    case "task":
      return `task ${owner.id}`;
    case "system":
      return "system";
    case "apiClient":
      return `api client ${owner.id}`;
  }
}

function webdriverNote(capabilities: SessionCapabilities): string {
  const value = capabilities.webdriverValue ? "true" : "false";
  if (capabilities.webdriverDisclosure) {
    return `navigator.webdriver = ${value}`;
  }
  if (capabilities.engine === "camoufox") {
    return `navigator.webdriver = ${value} (fixed by the engine)`;
  }
  if (capabilities.engine === "chromium") {
    return `navigator.webdriver = ${value} (clean browser default)`;
  }
  return `navigator.webdriver = ${value} (fixed by the engine's remote control)`;
}

export function SessionSection({ runtimes }: { runtimes: RuntimeDescriptor[] }) {
  const {
    sessions,
    pages,
    loading,
    busy,
    error,
    load,
    loadPages,
    create,
    close,
    createPage,
    closePage,
    clearError,
  } = useSessionStore();
  const [expanded, setExpanded] = useState<string | null>(null);

  useEffect(() => {
    initSessionEvents();
    void load();
  }, [load]);

  const runningRuntimes = runtimes.filter((runtime) => runtime.state === "RUNNING");
  const hasSession = (runtimeId: string) =>
    sessions.some(
      (session) =>
        session.runtimeId === runtimeId && session.state !== "CLOSED" && session.state !== "FAILED",
    );

  function handleExpand(sessionId: string) {
    if (expanded === sessionId) {
      setExpanded(null);
      return;
    }
    setExpanded(sessionId);
    void loadPages(sessionId);
  }

  return (
    <section data-testid="session-section">
      <h2 className="mb-2 text-lg font-semibold text-text">Sessions</h2>

      {error ? (
        <div className="mb-3 flex items-center justify-between rounded-md border border-danger/40 bg-danger/10 px-4 py-3">
          <p className="text-sm text-danger-strong dark:text-danger" role="alert">
            {error}
          </p>
          <button
            type="button"
            onClick={clearError}
            className="text-sm font-medium text-danger-strong dark:text-danger underline"
          >
            Dismiss
          </button>
        </div>
      ) : null}

      {runningRuntimes.length > 0 ? (
        <div className="mb-3 rounded-md border border-line bg-surface px-4 py-3">
          <p className="mb-2 text-sm font-medium text-text">
            Create a session for a running runtime
          </p>
          <ul className="space-y-1">
            {runningRuntimes.map((runtime) => (
              <li key={runtime.runtimeId} className="flex items-center justify-between gap-3">
                <p className="text-sm text-text">
                  <span className="font-medium">{ENGINE_LABELS[runtime.engine]}</span>{" "}
                  <span className="font-mono text-xs text-muted">{runtime.runtimeId}</span>
                </p>
                {hasSession(runtime.runtimeId) ? (
                  <span className="text-xs text-muted">Session active</span>
                ) : (
                  <button
                    type="button"
                    disabled={busy !== null}
                    onClick={() => void create(runtime.runtimeId, { type: "user", id: null })}
                    className="rounded-md bg-brand-gradient shadow-glow-sm px-3 py-1.5 text-sm font-medium text-white transition-colors hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50"
                  >
                    {busy === `create:${runtime.runtimeId}` ? "Creating..." : "Create session"}
                  </button>
                )}
              </li>
            ))}
          </ul>
        </div>
      ) : null}

      {loading && sessions.length === 0 ? (
        <p className="text-sm text-muted">Loading sessions...</p>
      ) : sessions.length === 0 ? (
        <p className="text-sm text-muted">No sessions yet.</p>
      ) : (
        <ul className="space-y-3">
          {sessions.map((session) => (
            <SessionCard
              key={session.sessionId}
              session={session}
              pages={pages[session.sessionId] ?? []}
              expanded={expanded === session.sessionId}
              busy={busy === `close:${session.sessionId}` || busy === `page:${session.sessionId}`}
              onToggle={() => handleExpand(session.sessionId)}
              onClose={() => void close(session.sessionId)}
              onNewPage={() => void createPage(session.sessionId)}
              onClosePage={(pageId) => void closePage(session.sessionId, pageId)}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

function SessionCard({
  session,
  pages,
  expanded,
  busy,
  onToggle,
  onClose,
  onNewPage,
  onClosePage,
}: {
  session: SessionDescriptor;
  pages: PageModel[];
  expanded: boolean;
  busy: boolean;
  onToggle: () => void;
  onClose: () => void;
  onNewPage: () => void;
  onClosePage: (pageId: string) => void;
}) {
  return (
    <li className="rounded-lg border border-line bg-surface p-4 shadow-sm">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <p className="font-medium text-text">{ENGINE_LABELS[session.engine]} session</p>
            <span
              className={`rounded-full px-2 py-0.5 text-xs font-medium ${SESSION_STATE_STYLES[session.state]}`}
              data-testid="session-state-badge"
            >
              {session.state}
            </span>
          </div>
          <p className="mt-0.5 truncate text-xs text-muted">
            <span className="font-mono">{session.sessionId}</span>
            {" · "}
            {ownerLabel(session.owner)}
            {session.profileId ? ` · profile ${session.profileId}` : ""}
          </p>
          <p className="text-xs text-muted">
            {session.capabilities.protocol.toUpperCase()} · {webdriverNote(session.capabilities)} ·{" "}
            {session.pageCount} page{session.pageCount === 1 ? "" : "s"}
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={onToggle}
            className="rounded-md border border-line px-3 py-1.5 text-sm font-medium text-text hover:bg-surface2 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {expanded ? "Hide pages" : "Pages"}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={onClose}
            className="rounded-md border border-line px-3 py-1.5 text-sm font-medium text-text hover:bg-surface2 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {busy ? "Closing..." : "Close"}
          </button>
        </div>
      </div>

      {expanded ? (
        <div className="mt-3 border-t border-line pt-3">
          <div className="mb-2 flex items-center justify-between">
            <p className="text-sm font-medium text-text">Pages</p>
            <button
              type="button"
              disabled={busy}
              onClick={onNewPage}
              className="rounded-md bg-brand-gradient shadow-glow-sm px-3 py-1.5 text-sm font-medium text-white transition-colors hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {busy ? "Working..." : "New page"}
            </button>
          </div>
          {pages.length === 0 ? (
            <p className="text-sm text-muted">No pages in this session.</p>
          ) : (
            <ul className="space-y-1">
              {pages.map((page) => (
                <li
                  key={page.pageId}
                  data-testid="page-row"
                  className="rounded-md border border-line bg-surface2 px-3 py-2"
                >
                  <div className="flex items-center justify-between gap-3">
                    <div className="min-w-0">
                      <p className="truncate text-sm text-text" data-testid="page-title">
                        {page.title || "(untitled)"}
                      </p>
                      <p className="truncate text-xs text-muted">
                        <span className="font-mono">{page.pageId}</span> · {page.url} ·{" "}
                        <span className="text-faint">{page.state}</span>
                      </p>
                    </div>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => onClosePage(page.pageId)}
                      className="shrink-0 rounded-md border border-line px-2.5 py-1 text-xs font-medium text-text hover:bg-surface2 disabled:cursor-not-allowed disabled:opacity-50"
                    >
                      Close
                    </button>
                  </div>
                  <AutomationConsole session={session} page={page} />
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : null}
    </li>
  );
}
