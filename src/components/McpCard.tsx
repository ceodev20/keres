import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { rotateMcpToken } from "../services/mcp";
import { useMcpStore } from "../stores/mcpStore";
import type { McpAccessPreset } from "../types";

const PRESETS: Array<{ value: McpAccessPreset; label: string; hint: string }> = [
  {
    value: "observe_only",
    label: "Observe only",
    hint: "The agent can look at pages but never interact.",
  },
  {
    value: "browse_and_interact",
    label: "Browse & interact",
    hint: "Navigate, click, fill forms. No scripts or stored data.",
  },
  {
    value: "fully_automate",
    label: "Fully automate",
    hint: "Everything, including scripts, cookies and storage.",
  },
];

function presetLabel(preset: McpAccessPreset | undefined): string {
  return PRESETS.find((item) => item.value === preset)?.label ?? "Browse & interact";
}

/** Settings card for the local MCP (AI access) server (Stage 11).
 * Deliberately flat: no Advanced drawer. The access token lives on this
 * machine and is shown by default so connecting an AI is copy-and-paste from
 * top to bottom. */
export function McpCard() {
  const { status, revealedToken, loading, saving, error, load, save, reveal, clearError } =
    useMcpStore();

  const [copied, setCopied] = useState<string | null>(null);
  const [setupTab, setSetupTab] = useState<"agent" | "manual">("agent");

  useEffect(() => {
    void load();
  }, [load]);

  // The token belongs to this machine and this user; showing it up front is
  // the product decision (Stage 17 UX round) — hiding it behind a click was
  // friction without a security boundary (the user can always see it anyway).
  useEffect(() => {
    if (status?.enabled && revealedToken === null) {
      void reveal();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status?.enabled]);

  const serverUrl = status?.url ?? `http://127.0.0.1:${status?.port ?? 9378}/mcp`;
  const accessLevel = presetLabel(status?.defaultPreset);

  /** Built from the token known *now* — used for the live preview and for the
   * clipboard content at copy time. */
  const buildPrompt = useCallback(
    (token: string | null) =>
      [
        "Connect to my Keres browser automation server using MCP, then confirm it works.",
        "",
        "How to connect",
        "- Transport: Streamable HTTP",
        `- Server URL: ${serverUrl}`,
        '- Authentication header: "Authorization: Bearer <token>"',
        token !== null
          ? `- Access token: ${token}`
          : '- Access token: <filled in automatically when you press "Copy setup prompt">',
        "",
        "Rules",
        `- My access level is "${accessLevel}" — stay within it.`,
        "- If connecting fails, tell me exactly which step failed instead of retrying silently.",
        "",
        "After connecting",
        "List my available Keres tools as proof of the connection, then stop and summarize what you found.",
      ].join("\n"),
    [serverUrl, accessLevel],
  );

  const setupPrompt = useMemo(() => buildPrompt(revealedToken), [buildPrompt, revealedToken]);

  const httpSnippet = useMemo(() => {
    const authValue =
      revealedToken !== null ? `Bearer ${revealedToken}` : "Bearer PASTE-YOUR-TOKEN-HERE";
    return `{
  "mcpServers": {
    "keres": {
      "url": "${serverUrl}",
      "headers": {
        "Authorization": "${authValue}"
      }
    }
  }
}`;
  }, [serverUrl, revealedToken]);

  const copiedTimer = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
    },
    [],
  );

  if (loading && !status) {
    return (
      <div className="rounded-lg border border-line bg-surface p-5 shadow-sm">
        <p className="text-sm text-muted">Loading AI access settings...</p>
      </div>
    );
  }

  async function copy(text: string, what: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(what);
      if (copiedTimer.current !== null) window.clearTimeout(copiedTimer.current);
      copiedTimer.current = window.setTimeout(() => setCopied(null), 2000);
    } catch {
      setCopied(null);
    }
  }

  async function toggleEnabled(enabled: boolean) {
    await save({ enabled });
  }

  async function changePreset(preset: McpAccessPreset) {
    await save({ preset });
  }

  async function handleRotate() {
    await rotateMcpToken();
    await reveal();
  }

  return (
    <section
      className="space-y-4 rounded-lg border border-line bg-surface p-5 shadow-sm"
      data-testid="mcp-card"
    >
      <header className="flex items-start justify-between gap-4">
        <div>
          <h2 className="text-base font-semibold text-text">AI access (MCP)</h2>
          <p className="mt-1 text-xs text-muted">
            Lets AI agents drive Keres browsers through the local Model Context Protocol server.
            Connections stay on this computer.
          </p>
        </div>
        <label className="flex cursor-pointer select-none items-center gap-2 text-sm text-text">
          <input
            type="checkbox"
            checked={status?.enabled ?? false}
            onChange={(event) => void toggleEnabled(event.target.checked)}
            disabled={saving}
            aria-label="Enable AI access"
            className="h-4 w-4 rounded border-line text-brand-600 accent-brand-600"
          />
          Enabled
        </label>
      </header>

      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs" data-testid="mcp-status">
        <span
          className={`rounded-full px-2 py-0.5 font-medium ${
            status?.running
              ? "bg-success/10 text-success-strong dark:text-success"
              : "bg-surface2 text-text"
          }`}
        >
          {status?.running ? "Running" : status?.enabled ? "Starting…" : "Off"}
        </span>
        {status?.url ? <code className="text-muted">{status.url}</code> : null}
        {status ? (
          <span className="text-muted">
            {status.connections} active connection{status.connections === 1 ? "" : "s"}
          </span>
        ) : null}
      </div>

      {/* Access token: shown by default — it belongs to this machine and is
          required for any HTTP client. */}
      {status?.enabled ? (
        <div data-testid="mcp-token-section">
          <p className="mb-1 text-xs font-medium text-muted">Access token</p>
          {revealedToken ? (
            <code
              className="block break-all rounded bg-surface2 p-2 text-xs text-muted"
              data-testid="revealed-token"
            >
              {revealedToken}
            </code>
          ) : (
            <p className="text-xs text-faint">Loading…</p>
          )}
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => revealedToken && void copy(revealedToken, "token")}
              disabled={!revealedToken}
              className="cursor-pointer rounded-md border border-line px-3 py-1.5 text-xs hover:bg-surface2 disabled:opacity-50"
              data-testid="copy-token"
            >
              {copied === "token" ? "Copied!" : "Copy token"}
            </button>
            <button
              type="button"
              onClick={() => void handleRotate()}
              className="cursor-pointer rounded-md border border-red-200 px-3 py-1.5 text-xs text-danger-strong dark:text-danger hover:bg-red-50"
            >
              New token
            </button>
            <span className="text-xs text-faint">
              Treat it like a password — share only with tools you trust.
            </span>
          </div>
        </div>
      ) : null}

      {/* Guided assistant. */}
      {status?.enabled ? (
        <div
          className="rounded-xl border border-brand-500/30 bg-brand-500/5 p-4"
          data-testid="mcp-setup-assistant"
        >
          <h3 className="flex items-center gap-2 text-sm font-semibold text-text">
            <span
              aria-hidden="true"
              className="flex h-6 w-6 items-center justify-center rounded-lg bg-brand-gradient text-[11px] font-bold text-white"
            >
              AI
            </span>
            Connect your AI to Keres
          </h3>

          <div
            className="mt-3 flex gap-1 rounded-lg border border-line bg-surface2 p-1"
            role="tablist"
          >
            <button
              type="button"
              role="tab"
              aria-selected={setupTab === "agent"}
              onClick={() => setSetupTab("agent")}
              className={`cursor-pointer flex-1 rounded-md px-3 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-brand-500 ${
                setupTab === "agent"
                  ? "bg-surface text-text shadow-sm"
                  : "text-muted hover:text-text"
              }`}
              data-testid="mcp-tab-agent"
            >
              Let your AI do it (easiest)
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={setupTab === "manual"}
              onClick={() => setSetupTab("manual")}
              className={`cursor-pointer flex-1 rounded-md px-3 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-brand-500 ${
                setupTab === "manual"
                  ? "bg-surface text-text shadow-sm"
                  : "text-muted hover:text-text"
              }`}
              data-testid="mcp-tab-manual"
            >
              Set it up myself
            </button>
          </div>

          {setupTab === "agent" ? (
            <div className="mt-3" data-testid="mcp-agent-pane">
              <ol className="mb-3 list-inside list-decimal space-y-1 text-xs leading-relaxed text-muted">
                <li>Copy the message below.</li>
                <li>Paste it into your AI assistant (Claude, ChatGPT desktop, Cursor, …).</li>
                <li>Your AI connects itself and confirms it can see Keres.</li>
              </ol>
              <pre
                className="max-h-56 overflow-auto whitespace-pre-wrap rounded-lg border border-line bg-surface p-3 text-xs leading-relaxed text-muted"
                data-testid="mcp-prompt-preview"
              >
                {setupPrompt}
              </pre>
              <button
                type="button"
                onClick={() => void copy(setupPrompt, "prompt")}
                className="mt-2 cursor-pointer rounded-lg bg-brand-gradient px-3.5 py-2 text-xs font-semibold text-white shadow-glow-sm transition-all hover:brightness-110 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-brand-500"
                data-testid="mcp-copy-prompt"
              >
                {copied === "prompt" ? "Copied! Now paste it into your AI." : "Copy setup prompt"}
              </button>
            </div>
          ) : (
            <div className="mt-3 space-y-3" data-testid="mcp-manual-pane">
              <ol className="list-inside list-decimal space-y-1.5 text-xs leading-relaxed text-muted">
                <li>
                  Give your client the server URL{" "}
                  <code className="rounded bg-surface2 px-1 py-0.5">{serverUrl}</code>
                </li>
                <li>Copy the access token shown above.</li>
                <li>Add this configuration to your MCP client (e.g. Claude Desktop, Cursor):</li>
              </ol>
              <pre
                className="overflow-x-auto rounded-lg bg-surface2 p-3 text-xs text-muted"
                data-testid="mcp-http-snippet"
              >
                {httpSnippet}
              </pre>
              <button
                type="button"
                onClick={() => void copy(httpSnippet, "http-snippet")}
                className="cursor-pointer rounded-lg border border-line px-3 py-1.5 text-xs hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
              >
                {copied === "http-snippet" ? "Copied!" : "Copy config"}
              </button>
            </div>
          )}
        </div>
      ) : null}

      <div>
        <p className="mb-2 block text-sm font-medium text-text">What may agents do?</p>
        <div
          className="grid gap-2 sm:grid-cols-3"
          role="radiogroup"
          aria-label="Agent permission preset"
        >
          {PRESETS.map((preset) => (
            <button
              key={preset.value}
              type="button"
              role="radio"
              aria-checked={status?.defaultPreset === preset.value}
              disabled={saving}
              onClick={() => void changePreset(preset.value)}
              className={`cursor-pointer rounded-md border px-3 py-2 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${
                status?.defaultPreset === preset.value
                  ? "border-brand-500 bg-brand-500/10 ring-1 ring-brand-500"
                  : "border-line hover:border-brand-500/40"
              }`}
            >
              <span className="block text-sm font-medium text-text">{preset.label}</span>
              <span className="mt-0.5 block text-xs text-muted">{preset.hint}</span>
            </button>
          ))}
        </div>
      </div>

      <div
        className="rounded-md border border-line bg-surface2/50 p-3"
        data-testid="mcp-workflow-authoring"
      >
        <label className="flex cursor-pointer select-none items-start gap-2 text-sm text-text">
          <input
            type="checkbox"
            checked={status?.workflowAuthoring ?? false}
            onChange={(event) => void save({ workflowAuthoring: event.target.checked })}
            disabled={saving}
            aria-label="Let agents create and edit workflows and tasks"
            className="mt-0.5 h-4 w-4 rounded border-line text-brand-600 accent-brand-600"
          />
          <span>
            <span className="block font-medium">
              Let agents create and edit workflows and tasks
            </span>
            <span className="mt-0.5 block text-xs text-muted">
              Adds workflow authoring, capture, task, schedule, watch and workspace file tools. Off
              by default; the browser access level above still caps what an agent can build.
            </span>
          </span>
        </label>
      </div>

      {error ? (
        <div className="flex items-center justify-between gap-3 rounded-md bg-red-50 p-2 text-xs text-danger-strong dark:text-danger">
          <span role="alert">{error}</span>
          <button type="button" onClick={clearError} className="underline">
            Dismiss
          </button>
        </div>
      ) : null}
    </section>
  );
}
