import { useEffect, useState } from "react";
import { Download, RefreshCw, Sparkles } from "lucide-react";

import { useUpdateStore } from "../stores/updateStore";

/**
 * Settings card for application updates (Stage 17). The feed URL is
 * user configuration: empty means updates are disabled and Keres contacts no
 * host. Checking and installing run through the Rust update manager, which
 * verifies the minisign signature of any artifact before staging it.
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

  useEffect(() => {
    if (status && draft === "" && status.feedUrlConfigured === false) {
      setDraft("");
    }
  }, [status, draft]);

  if (loading && !status) {
    return (
      <div className="rounded-lg border border-line bg-surface p-5 shadow-sm">
        <p className="text-sm text-muted">Loading update settings...</p>
      </div>
    );
  }

  const available = lastCheck?.kind === "available" ? lastCheck.info : null;

  async function handleSave() {
    const ok = await saveFeedUrl(draft.trim());
    if (ok) {
      await load();
    }
  }

  async function handleCheck() {
    await checkNow();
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
            Keres version {status?.currentVersion ?? "…"} · channel {status?.channel ?? "stable"}.
            Update artifacts are cryptographically verified before they run; no update traffic
            happens until a feed URL is configured.
          </p>
        </div>
      </header>

      <div
        className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs"
        data-testid="updates-status"
      >
        <span
          className={`rounded-full px-2 py-0.5 font-medium ${
            status?.feedUrlConfigured ? "bg-surface2 text-text" : "bg-surface2 text-muted"
          }`}
        >
          {status?.feedUrlConfigured ? "Feed configured" : "Update checking disabled"}
        </span>
        {available ? (
          <span className="rounded-full bg-success/10 px-2 py-0.5 font-medium text-success-strong dark:text-success">
            Update {available.availableVersion} available
          </span>
        ) : null}
      </div>

      <div className="space-y-2">
        <label htmlFor="updates-feed-url" className="block text-xs font-medium text-muted">
          Update feed URL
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
            onClick={() => void handleSave()}
            disabled={saving}
            className="rounded-md border border-line px-3 py-2 text-sm hover:bg-surface2 disabled:opacity-50"
          >
            Save
          </button>
        </div>
        <p className="text-xs text-faint">
          Leave empty to disable update checking. HTTPS is required; plain HTTP is accepted only for
          loopback test servers. When set, startup checks send nothing but the version number.
        </p>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={() => void handleCheck()}
          disabled={checking || !status?.feedUrlConfigured}
          className="flex items-center gap-1.5 rounded-md border border-line px-3 py-2 text-sm hover:bg-surface2 disabled:opacity-50"
          data-testid="updates-check-now"
        >
          <RefreshCw size={13} className={checking ? "animate-spin" : ""} aria-hidden="true" />
          {checking ? "Checking…" : "Check now"}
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
            {installing ? "Preparing…" : "Download & install"}
          </button>
        ) : null}
        {installed ? (
          <span className="text-xs text-success-strong dark:text-success">
            Installer launched; Keres will close to finish updating.
          </span>
        ) : null}
      </div>

      {lastCheck && !available ? (
        <p className="text-xs text-muted">
          {lastCheck.kind === "upToDate"
            ? `You are up to date (${lastCheck.currentVersion}).`
            : `Checked at ${new Date(status?.lastCheck?.checkedAtMs ?? Date.now()).toLocaleTimeString()}.`}
        </p>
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
