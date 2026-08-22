import { useEffect, useState } from "react";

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

/** Settings card for the local MCP (AI access) server (Stage 11). */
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

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (status && portDraft === "") {
      setPortDraft(String(status.port ?? ""));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status]);

  if (loading && !status) {
    return (
      <div className="rounded-lg border border-slate-200 bg-white p-5 shadow-sm">
        <p className="text-sm text-slate-500">Loading AI access settings...</p>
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
      className="space-y-4 rounded-lg border border-slate-200 bg-white p-5 shadow-sm"
      data-testid="mcp-card"
    >
      <header className="flex items-start justify-between gap-4">
        <div>
          <h2 className="text-base font-semibold text-slate-900">AI access (MCP)</h2>
          <p className="mt-1 text-xs text-slate-500">
            Lets AI agents drive Keres browsers through the local Model Context Protocol server.
            Connections stay on this computer.
          </p>
        </div>
        <label className="flex cursor-pointer select-none items-center gap-2 text-sm text-slate-700">
          <input
            type="checkbox"
            checked={status?.enabled ?? false}
            onChange={(event) => void toggleEnabled(event.target.checked)}
            disabled={saving}
            aria-label="Enable AI access"
            className="h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
          />
          Enabled
        </label>
      </header>

      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs" data-testid="mcp-status">
        <span
          className={`rounded-full px-2 py-0.5 font-medium ${
            status?.running ? "bg-emerald-100 text-emerald-700" : "bg-slate-100 text-slate-700"
          }`}
        >
          {status?.running ? "Running" : status?.enabled ? "Starting…" : "Off"}
        </span>
        {status?.url ? <code className="text-slate-600">{status.url}</code> : null}
        {status ? (
          <span className="text-slate-500">
            {status.connections} active connection{status.connections === 1 ? "" : "s"}
          </span>
        ) : null}
      </div>

      <div>
        <p className="mb-2 block text-sm font-medium text-slate-700">What may agents do?</p>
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
                  ? "border-indigo-500 bg-indigo-50 ring-1 ring-indigo-500"
                  : "border-slate-200 hover:border-slate-300"
              }`}
            >
              <span className="block text-sm font-medium text-slate-900">{preset.label}</span>
              <span className="mt-0.5 block text-xs text-slate-500">{preset.hint}</span>
            </button>
          ))}
        </div>
      </div>

      <details className="text-sm text-slate-700">
        <summary className="cursor-pointer select-none">Advanced</summary>
        <div className="mt-3 space-y-3">
          <div className="flex items-end gap-2">
            <div>
              <label htmlFor="mcp-port" className="mb-1 block text-xs font-medium text-slate-600">
                Local port
              </label>
              <input
                id="mcp-port"
                type="number"
                min={1024}
                max={65535}
                value={portDraft}
                onChange={(event) => setPortDraft(event.target.value)}
                className="w-32 rounded-md border border-slate-300 px-3 py-2 text-sm focus:border-indigo-500 focus:outline-none"
              />
            </div>
            <button
              type="button"
              onClick={() => void applyPort()}
              disabled={saving || !portDraft}
              className="rounded-md border border-slate-300 px-3 py-2 text-sm hover:bg-slate-50 disabled:opacity-50"
            >
              Apply
            </button>
          </div>

          <div>
            <p className="mb-1 text-xs font-medium text-slate-600">Access token</p>
            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => void reveal()}
                className="rounded-md border border-slate-300 px-3 py-1.5 text-xs hover:bg-slate-50"
              >
                Show token
              </button>
              <button
                type="button"
                onClick={() => revealedToken && void copy(revealedToken, "token")}
                disabled={!revealedToken}
                className="rounded-md border border-slate-300 px-3 py-1.5 text-xs hover:bg-slate-50 disabled:opacity-50"
              >
                Copy
              </button>
              <button
                type="button"
                onClick={() => void handleRotate()}
                className="rounded-md border border-red-200 px-3 py-1.5 text-xs text-red-700 hover:bg-red-50"
              >
                Rotate
              </button>
            </div>
            {revealedToken ? (
              <code
                className="mt-2 block break-all rounded bg-slate-50 p-2 text-xs text-slate-600"
                data-testid="revealed-token"
              >
                {revealedToken}
              </code>
            ) : (
              <p className="mt-1 text-xs text-slate-400">
                Required by HTTP clients; stdio clients fetch it automatically.
              </p>
            )}
          </div>

          <div>
            <p className="mb-1 text-xs font-medium text-slate-600">Stdio client configuration</p>
            <pre className="overflow-x-auto rounded bg-slate-50 p-2 text-xs text-slate-600">
              {STDIO_SNIPPET}
            </pre>
            <button
              type="button"
              onClick={() => void copy(STDIO_SNIPPET, "snippet")}
              className="mt-1 rounded-md border border-slate-300 px-3 py-1.5 text-xs hover:bg-slate-50"
            >
              {copied === "snippet" ? "Copied!" : "Copy JSON"}
            </button>
          </div>
        </div>
      </details>

      {copied === "token" ? <p className="text-xs text-emerald-600">Token copied.</p> : null}

      {error ? (
        <div className="flex items-center justify-between gap-3 rounded-md bg-red-50 p-2 text-xs text-red-700">
          <span role="alert">{error}</span>
          <button type="button" onClick={clearError} className="underline">
            Dismiss
          </button>
        </div>
      ) : null}
    </section>
  );
}
