import { useEffect, useMemo, useState } from "react";

import { rotateGatewayToken } from "../services/gateway";
import { useGatewayStore } from "../stores/gatewayStore";

type ExampleLanguage = "javascript" | "python" | "playwright";

function wsEndpoint(url: string | null | undefined, port: number | null | undefined): string {
  const value = url ?? `ws://127.0.0.1:${port ?? 9379}/gateway`;
  if (value.startsWith("http://") || value.startsWith("https://")) {
    try {
      return `ws://${new URL(value).host}/gateway`;
    } catch {
      /* fall through to raw value */
    }
  }
  return value;
}

/** The endpoint a STOCK Playwright client connects to. */
function playwrightEndpoint(
  url: string | null | undefined,
  port: number | null | undefined,
): string {
  const value = url ?? `ws://127.0.0.1:${port ?? 9379}/playwright?profile=YOUR_PROFILE_ID`;
  return value.replace("YOUR_PROFILE_ID", "YOUR_PROFILE_ID");
}

function exampleFor(
  language: ExampleLanguage,
  endpoint: string,
  playwright: string,
): string {
  if (language === "playwright") {
    return `// 1) npm install playwright
import { chromium } from "playwright";

// 2) Connect a STOCK Playwright client to a Keres profile
const browser = await chromium.connect("${playwright}", {
  headers: { Authorization: \`Bearer YOUR_TOKEN\` }, // Settings → Developer automation → Show token
});

// 3) Drive it with plain Playwright
const page = await browser.contexts()[0].newPage();
await page.goto("https://example.com");
console.log(await page.title());
await page.getByRole("button", { name: "Sign in" }).click();

await browser.close(); // disconnects; the profile stays alive in Keres`;
  }
  if (language === "javascript") {
    return `// 1) npm install @keres/playwright
import { keres } from "@keres/playwright";

// 2) Connect to Keres
const browser = await keres.connect({
  profile: "my-profile",          // a profile you created in Keres
  endpoint: "${endpoint}",
  token: "YOUR_TOKEN",            // Settings → Developer automation → Show token
});

// 3) Automate — familiar Playwright calls
const page = await browser.newPage();
await page.goto("https://example.com");
console.log(await page.title());

await browser.close(); // disconnects; the profile stays alive in Keres`;
  }
  return `# 1) pip install keres-playwright
from keres_playwright import keres

# 2) Connect to Keres
browser = keres.connect({
    "profile": "my-profile",       # a profile you created in Keres
    "endpoint": "${endpoint}",
    "token": "YOUR_TOKEN",         # Settings → Developer automation → Show token
})

# 3) Automate — familiar Playwright-style calls
page = browser.new_page()
page.goto("https://example.com")
print(page.title())

browser.close()  # disconnects; the profile stays alive in Keres`;
}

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
  const [exampleLanguage, setExampleLanguage] = useState<ExampleLanguage>("javascript");

  const endpoint = wsEndpoint(status?.url ?? null, status?.port ?? null);
  const stockPlaywrightEndpoint = playwrightEndpoint(
    status?.playwrightUrl ?? null,
    status?.port ?? null,
  );
  const packageExample = useMemo(
    () => exampleFor(exampleLanguage, endpoint, stockPlaywrightEndpoint),
    [exampleLanguage, endpoint, stockPlaywrightEndpoint],
  );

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
      <div className="rounded-lg border border-line bg-surface p-5 shadow-sm">
        <p className="text-sm text-muted">Loading developer automation settings...</p>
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
      className="space-y-4 rounded-lg border border-line bg-surface p-5 shadow-sm"
      data-testid="gateway-card"
    >
      <header className="flex items-start justify-between gap-4">
        <div>
          <h2 className="text-base font-semibold text-text">Developer automation (Playwright)</h2>
          <p className="mt-1 text-xs text-muted">
            Lets existing Playwright scripts drive Keres browsers through the local automation
            gateway. Connections stay on this computer and follow the AI access permission choice
            above.
          </p>
        </div>
        <label className="flex cursor-pointer select-none items-center gap-2 text-sm text-text">
          <input
            type="checkbox"
            checked={status?.enabled ?? false}
            onChange={(event) => void toggleEnabled(event.target.checked)}
            disabled={saving}
            aria-label="Enable developer automation"
            className="h-4 w-4 rounded border-line text-brand-600 accent-brand-600"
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

      <details className="text-sm text-text">
        <summary className="cursor-pointer select-none">Advanced</summary>
        <div className="mt-3 space-y-4">
          <div className="flex items-end gap-2">
            <div>
              <label htmlFor="gateway-port" className="mb-1 block text-xs font-medium text-muted">
                Local port
              </label>
              <input
                id="gateway-port"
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
                data-testid="revealed-gateway-token"
              >
                {revealedToken}
              </code>
            ) : (
              <p className="mt-1 text-xs text-faint">
                Set as KERES_GATEWAY_TOKEN for scripts; never placed in URLs or logs.
              </p>
            )}
          </div>

          <div>
            <p className="mb-2 text-xs font-medium text-muted">Example script</p>
            <div
              className="mb-2 flex gap-1 rounded-lg border border-line bg-surface2 p-0.5"
              role="tablist"
              aria-label="Example language"
            >
              {(
                [
                  ["javascript", "JavaScript"],
                  ["python", "Python"],
                  ["playwright", "Stock Playwright"],
                ] as [ExampleLanguage, string][]
              ).map(([value, label]) => (
                <button
                  key={value}
                  type="button"
                  role="tab"
                  aria-selected={exampleLanguage === value}
                  onClick={() => setExampleLanguage(value)}
                  data-testid={`gateway-example-${value}`}
                  className={`flex-1 cursor-pointer rounded-md px-3 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-brand-500 ${
                    exampleLanguage === value
                      ? "bg-surface text-text shadow-sm"
                      : "text-muted hover:text-text"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>
            <pre
              className="overflow-x-auto rounded-lg bg-surface2 p-3 text-xs leading-relaxed text-muted"
              data-testid="gateway-example-code"
            >
              {packageExample}
            </pre>
            <div className="mt-2 flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => void copy(packageExample, "snippet")}
                className="rounded-lg border border-line px-3 py-1.5 text-xs hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
              >
                {copied === "snippet" ? "Copied!" : "Copy example"}
              </button>
              <span className="text-xs text-faint">
                Replace <code>YOUR_TOKEN</code> with your access token (reveal it above). Never
                commit tokens to shared code.
              </span>
            </div>
          </div>

          <div className="rounded-md border border-line p-3" data-testid="dev-access-section">
            <label className="flex cursor-pointer select-none items-center gap-2 text-sm font-medium text-text">
              <input
                type="checkbox"
                checked={showEndpoints}
                onChange={(event) => void setShowEndpoints(event.target.checked)}
                aria-label="Show raw protocol endpoints on runtimes"
                className="h-4 w-4 rounded border-line text-brand-600 accent-brand-600"
              />
              Show raw CDP/BiDi endpoints on the Runtimes page
            </label>
            <p className="mt-2 text-xs text-muted">
              Raw protocol connections bypass Keres sessions, permissions, and audit. They are
              reachable by any process on this computer while a browser is running; the loopback
              bind is the only boundary.
            </p>
          </div>
        </div>
      </details>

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
