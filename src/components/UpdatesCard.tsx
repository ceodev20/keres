import { useEffect, useState } from "react";
import { Download, RefreshCw, Sparkles } from "lucide-react";

import { useUpdateStore } from "../stores/updateStore";
import { Switch } from "./ui";

/**
 * Settings card for application updates (Stage 17).
 *
 * Straightforward by default: updates are ON with the built-in feed, so
 * "Check for updates" works with zero configuration. The custom-feed field
 * lives under Advanced; turning the toggle off stops all update traffic.
 */
export function UpdatesCard() {
  const {
    status,
    loading,
    checking,
    installing,
    saving,
    error,
    lastCheck,
    load,
    setAutoEnabled,
    saveFeedUrl,
    checkNow,
    install,
    clearError,
  } = useUpdateStore();

  const [draft, setDraft] = useState("");
  const [installed, setInstalled] = useState(false);

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (loading && !status) {
    return (
      <div className="rounded-lg border border-line bg-surface p-5 shadow-sm">
        <p className="text-sm text-muted">Loading update settings...</p>
      </div>
    );
  }

  const available = lastCheck?.kind === "available" ? lastCheck.info : null;
  const enabled = status?.enabled ?? true;

  async function handleSaveFeed() {
    const ok = await saveFeedUrl(draft.trim());
    if (ok) await load();
  }

  async function handleInstall() {
    const ok = await install();
    if (ok) setInstalled(true);
  }

  return (
    <section
      className="space-y-4 rounded-lg border border-line bg-surface p-5 shadow-sm"
      data-testid="updates-card"
    >
      <header className="flex items-start justify-between gap-4">
        <div>
          <h2 className="flex items-center gap-2 text-base font-semibold text-text">
            <Sparkles size={14} className="text-brand-500" aria-hidden="true" />
            Updates
          </h2>
          <p className="mt-1 text-xs text-muted">
            Keres {status?.currentVersion ?? "…"} · channel {status?.channel ?? "stable"}. Every
            download is cryptographically verified before it runs.
          </p>
        </div>
        <label className="flex cursor-pointer select-none items-center gap-2 text-sm text-text">
          <Switch
            checked={enabled}
            onChange={(on) => void setAutoEnabled(on)}
            label="Automatic updates"
          />
          {enabled ? "On" : "Off"}
        </label>
      </header>

      <div
        className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs"
        data-testid="updates-status"
      >
        {!enabled ? (
          <span className="rounded-full bg-surface2 px-2 py-0.5 font-medium text-muted">
            Update checking off
          </span>
        ) : available ? (
          <span className="rounded-full bg-success/10 px-2 py-0.5 font-medium text-success-strong dark:text-success">
            Update {available.availableVersion} available
          </span>
        ) : lastCheck?.kind === "upToDate" ? (
          <span className="rounded-full bg-success/10 px-2 py-0.5 font-medium text-success-strong dark:text-success">
            Up to date
          </span>
        ) : (
          <span className="rounded-full bg-surface2 px-2 py-0.5 font-medium text-muted">
            {status?.usesDefaultFeed === false ? "Custom feed" : "Built-in feed"}
          </span>
        )}
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => void checkNow()}
          disabled={checking || !enabled}
          className="flex items-center gap-1.5 rounded-md border border-line px-3 py-2 text-sm hover:bg-surface2 disabled:opacity-50"
          data-testid="updates-check-now"
        >
          <RefreshCw size={13} className={checking ? "animate-spin" : ""} aria-hidden="true" />
          {checking ? "Checking…" : "Check for updates"}
        </button>
        {available ? (
          <button
            type="button"
            onClick={() => void handleInstall()}
            disabled={installing}
            className="flex items-center gap-1.5 rounded-md bg-brand-600 px-3 py-2 text-sm font-medium text-white hover:bg-brand-700 disabled:opacity-50"
            data-testid="updates-install"
          >
            <Download size={13} aria-hidden="true" />
            {installing ? "Preparing…" : `Download & install ${available.availableVersion}`}
          </button>
        ) : null}
        {installed ? (
          <span className="text-xs text-success-strong dark:text-success">
            Installer launched; Keres will close to finish updating.
          </span>
        ) : null}
      </div>

      <details className="text-sm text-text">
        <summary className="cursor-pointer select-none text-xs font-medium text-muted">
          Advanced: custom update feed
        </summary>
        <div className="mt-3 space-y-2">
          <label htmlFor="updates-feed-url" className="block text-xs font-medium text-muted">
            Feed URL (leave empty to use the built-in default)
          </label>
          <div className="flex items-end gap-2">
            <input
              id="updates-feed-url"
              type="url"
              value={draft}
              placeholder="https://example.com/latest.json"
              onChange={(event) => setDraft(event.target.value)}
              className="w-full max-w-md rounded-md border border-line px-3 py-2 text-sm focus:border-brand-500 focus:outline-none"
            />
            <button
              type="button"
              onClick={() => void handleSaveFeed()}
              disabled={saving}
              className="rounded-md border border-line px-3 py-2 text-sm hover:bg-surface2 disabled:opacity-50"
            >
              Save
            </button>
          </div>
          <p className="text-xs text-faint">
            HTTPS is required; plain HTTP is accepted only for loopback test servers. Checks send
            nothing but the version number.
          </p>
        </div>
      </details>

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
