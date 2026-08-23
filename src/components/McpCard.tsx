import { useCallback, useEffect, useMemo, useState } from "react";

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

const STDIO_SNIPPET = `{
  "mcpServers": {
    "keres": {
      "command": "keres",
      "args": ["--mcp-stdio"]
    }
  }
}`;

function presetLabel(preset: McpAccessPreset | undefined): string {
  return PRESETS.find((item) => item.value === preset)?.label ?? "Browse & interact";
}

/** Settings card for the local MCP (AI access) server (Stage 11).
 * Stage 14 adds the guided "Connect your AI" assistant: one path hands a
 * ready-made prompt to the user's own AI agent; the other spells out manual
 * steps with copyable values. */
export function McpCard() {
  const {
    status,
    revealedToken,
    loading,
    saving,
    error,
    load,
    save,
    reveal,
    hideToken,
    clearError,
  } = useMcpStore();

  const [portDraft, setPortDraft] = useState("");
  const [copied, setCopied] = useState<string | null>(null);
  const [setupTab, setSetupTab] = useState<"agent" | "manual">("agent");

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (status && portDraft === "") {
      setPortDraft(String(status.port ?? ""));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status]);

  const serverUrl = status?.url ?? `http://127.0.0.1:${status?.port ?? 9378}/mcp`;
  const accessLevel = presetLabel(status?.defaultPreset);

  /** Built from the token known *now* — used for the live preview and for the
   * clipboard content at copy time (the copy click may reveal the token). */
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
      window.setTimeout(() => setCopied(null), 2000);
    } catch {
      setCopied(null);
    }
  }

  /** Copying the prompt is an explicit user action, so fetching (and thereby
   * revealing) the token into the clipboard content is authorized here. */
  async function copySetupPrompt() {
    let token = useMcpStore.getState().revealedToken;
    if (token === null) {
      await reveal();
      token = useMcpStore.getState().revealedToken;
    }
    await copy(buildPrompt(token), "prompt");
  }

  async function toggleEnabled(enabled: boolean) {
    await save({ enabled });
  }

  async function changePreset(preset: McpAccessPreset) {
    await save({ preset });
  }

  async function applyPort() {
    const port = Number.parseInt(portDraft, 10);
    if (!Number.isFinite(port)) return;
    await save({ port });
  }

  async function handleRotate() {
    await rotateMcpToken();
    // The previous token is dead either way; stop showing it.
    hideToken();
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

      {/* Guided assistant — visible whenever AI access is on, before Advanced. */}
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
            className="mt-3 flex gap-1 rounded-lg border border-line bg-surface2 p-0.5"
            role="tablist"
          >
            <button
              type="button"
              role="tab"
              aria-selected={setupTab === "agent"}
              onClick={() => setSetupTab("agent")}
              className="flex-1 rounded-md px-3 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-brand-500"
              data-testid="mcp-tab-agent"
            >
              Let your AI do it (easiest)
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={setupTab === "manual"}
              onClick={() => setSetupTab("manual")}
              className="flex-1 rounded-md px-3 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-brand-500"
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
                onClick={() => void copySetupPrompt()}
                className="mt-2 rounded-lg bg-brand-gradient px-3.5 py-2 text-xs font-semibold text-white shadow-glow-sm transition-all hover:brightness-110 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-brand-500"
                data-testid="mcp-copy-prompt"
              >
                {copied === "prompt" ? "Copied! Now paste it into your AI." : "Copy setup prompt"}
              </button>
              <p className="mt-2 text-xs text-faint">
                Your access token is included so your AI can connect immediately. Treat the copied
                message like a password — share it only with tools you trust.
              </p>
            </div>
          ) : (
            <div className="mt-3 space-y-3" data-testid="mcp-manual-pane">
              <ol className="list-inside list-decimal space-y-1.5 text-xs leading-relaxed text-muted">
                <li>
                  Give your client the server URL{" "}
                  <code className="rounded bg-surface2 px-1 py-0.5">{serverUrl}</code>
                </li>
                <li>Reveal and copy your access token below.</li>
                <li>Add this configuration to your MCP client (e.g. Claude Desktop, Cursor):</li>
              </ol>
              <pre
                className="overflow-x-auto rounded-lg bg-surface2 p-3 text-xs text-muted"
                data-testid="mcp-http-snippet"
              >
                {httpSnippet}
              </pre>
              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => void copy(httpSnippet, "http-snippet")}
                  className="rounded-lg border border-line px-3 py-1.5 text-xs hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
                >
                  {copied === "http-snippet" ? "Copied!" : "Copy config"}
                </button>
                <span className="text-xs text-faint">Stdio clients don't need any of this:</span>
                <button
                  type="button"
                  onClick={() => void copy(STDIO_SNIPPET, "snippet")}
                  className="rounded-lg border border-line px-3 py-1.5 text-xs hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
                >
                  {copied === "snippet" ? "Copied!" : "Copy stdio JSON"}
                </button>
              </div>
              <details className="text-xs">
                <summary className="cursor-pointer select-none text-muted">
                  Show stdio configuration
                </summary>
                <pre className="mt-2 overflow-x-auto rounded-lg bg-surface2 p-3 text-xs text-muted">
                  {STDIO_SNIPPET}
                </pre>
              </details>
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
              className={`rounded-md border px-3 py-2 text-left transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${
                status?.defaultPreset === preset.value
                  ? "border-brand-500 bg-brand-500/10 ring-1 ring-brand-500"
                  : "border-line hover:border-line"
              }`}
            >
              <span className="block text-sm font-medium text-text">{preset.label}</span>
              <span className="mt-0.5 block text-xs text-muted">{preset.hint}</span>
            </button>
          ))}
        </div>
      </div>

      <details className="text-sm text-text">
        <summary className="cursor-pointer select-none">Advanced</summary>
        <div className="mt-3 space-y-3">
          <div className="flex items-end gap-2">
            <div>
              <label htmlFor="mcp-port" className="mb-1 block text-xs font-medium text-muted">
                Local port
              </label>
              <input
                id="mcp-port"
                type="number"
                min={1024}
                max={65535}
                value={portDraft}
                onChange={(event) => setPortDraft(event.target.value)}
                className="w-32 rounded-md border border-line px-3 py-2 text-sm focus:border-brand-500 focus:outline-none"
              />
            </div>
            <button
              type="button"
              onClick={() => void applyPort()}
              disabled={saving || !portDraft}
              className="rounded-md border border-line px-3 py-2 text-sm hover:bg-surface2 disabled:opacity-50"
            >
              Apply
            </button>
          </div>

          <div>
            <p className="mb-1 text-xs font-medium text-muted">Access token</p>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => void reveal()}
                className="rounded-md border border-line px-3 py-1.5 text-xs hover:bg-surface2"
              >
                Show token
              </button>
              <button
                type="button"
                onClick={() => revealedToken && void copy(revealedToken, "token")}
                disabled={!revealedToken}
                className="rounded-md border border-line px-3 py-1.5 text-xs hover:bg-surface2 disabled:opacity-50"
              >
                Copy
              </button>
              <button
                type="button"
                onClick={() => void handleRotate()}
                className="rounded-md border border-red-200 px-3 py-1.5 text-xs text-danger-strong dark:text-danger hover:bg-red-50"
              >
                Rotate
              </button>
            </div>
            {revealedToken ? (
              <code
                className="mt-2 block break-all rounded bg-surface2 p-2 text-xs text-muted"
                data-testid="revealed-token"
              >
                {revealedToken}
              </code>
            ) : (
              <p className="mt-1 text-xs text-faint">
                Required by HTTP clients; stdio clients fetch it automatically.
              </p>
            )}
          </div>
        </div>
      </details>

      {copied === "token" || copied === "prompt" || copied === "http-snippet" ? (
        <p className="sr-only" role="status">
          Copied.
        </p>
      ) : null}

      {copied === "token" ? (
        <p className="text-xs text-success-strong dark:text-success">Token copied.</p>
      ) : null}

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
