import { useEffect, useState } from "react";

import { rotateGatewayToken } from "../services/gateway";
import { useGatewayStore } from "../stores/gatewayStore";

const PACKAGE_SNIPPET = `import { keres } from "@keres/playwright";

const browser = await keres.connect({
  profile: "my-profile",
  endpoint: "ws://127.0.0.1:9379/gateway",
  token: "<token>",
});
const page = await browser.newPage();
await page.goto("https://example.com");
await browser.close(); // disconnects; the profile stays alive in Keres`;

/**
 * Settings card for the Automation Gateway (Stage 12): the loopback surface
 * Playwright-compatible clients drive. Authorization reuses the AI access
 * preset — one choice governs both interfaces.
 */
export function GatewayCard() {
  const {
    status,
    revealedToken,
    showEndpoints,
    loading,
    saving,
    error,
    load,
    save,
    reveal,
    hideToken,
    setShowEndpoints,
    clearError,
  } = useGatewayStore();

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
        <p className="text-sm text-slate-500">Loading developer automation settings...</p>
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

  async function applyPort() {
    const port = Number.parseInt(portDraft, 10);
    if (!Number.isFinite(port)) return;
    await save({ port });
  }

  async function handleRotate() {
    await rotateGatewayToken();
    // The previous token is dead either way; stop showing it.
    hideToken();
  }

  return (
    <section
      className="space-y-4 rounded-lg border border-slate-200 bg-white p-5 shadow-sm"
      data-testid="gateway-card"
    >
      <header className="flex items-start justify-between gap-4">
        <div>
          <h2 className="text-base font-semibold text-slate-900">
            Developer automation (Playwright)
          </h2>
          <p className="mt-1 text-xs text-slate-500">
            Lets existing Playwright scripts drive Keres browsers through the local automation
            gateway. Connections stay on this computer and follow the AI access permission choice
            above.
          </p>
        </div>
        <label className="flex cursor-pointer select-none items-center gap-2 text-sm text-slate-700">
          <input
            type="checkbox"
            checked={status?.enabled ?? false}
            onChange={(event) => void toggleEnabled(event.target.checked)}
            disabled={saving}
            aria-label="Enable developer automation"
            className="h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
          />
          Enabled
        </label>
      </header>

      <div
        className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs"
        data-testid="gateway-status"
      >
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

      <details className="text-sm text-slate-700">
        <summary className="cursor-pointer select-none">Advanced</summary>
        <div className="mt-3 space-y-4">
          <div className="flex items-end gap-2">
            <div>
              <label
                htmlFor="gateway-port"
                className="mb-1 block text-xs font-medium text-slate-600"
              >
                Local port
              </label>
              <input
                id="gateway-port"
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
                data-testid="revealed-gateway-token"
              >
                {revealedToken}
              </code>
            ) : (
              <p className="mt-1 text-xs text-slate-400">
                Set as KERES_GATEWAY_TOKEN for scripts; never placed in URLs or logs.
              </p>
            )}
          </div>

          <div>
            <p className="mb-1 text-xs font-medium text-slate-600">
              Example script (npm install @keres/playwright)
            </p>
            <pre className="overflow-x-auto rounded bg-slate-50 p-2 text-xs text-slate-600">
              {PACKAGE_SNIPPET}
            </pre>
            <button
              type="button"
              onClick={() => void copy(PACKAGE_SNIPPET, "snippet")}
              className="mt-1 rounded-md border border-slate-300 px-3 py-1.5 text-xs hover:bg-slate-50"
            >
              {copied === "snippet" ? "Copied!" : "Copy example"}
            </button>
          </div>

          <div className="rounded-md border border-slate-200 p-3" data-testid="dev-access-section">
            <label className="flex cursor-pointer select-none items-center gap-2 text-sm font-medium text-slate-800">
              <input
                type="checkbox"
                checked={showEndpoints}
                onChange={(event) => void setShowEndpoints(event.target.checked)}
                aria-label="Show raw protocol endpoints on runtimes"
                className="h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
              />
              Show raw CDP/BiDi endpoints on the Runtimes page
            </label>
            <p className="mt-2 text-xs text-slate-500">
              Raw protocol connections bypass Keres sessions, permissions, and audit. They are
              reachable by any process on this computer while a browser is running; the loopback
              bind is the only boundary.
            </p>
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
