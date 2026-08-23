import { useEffect, useState } from "react";

import { useNetworkStore } from "../stores/networkStore";
import { Badge } from "./ui";
import type { NetworkStatus, ProfileDescriptor, ProfileNetwork, ProxyProtocol } from "../types";

const STATE_LABELS: Record<NetworkStatus["state"], string> = {
  UNKNOWN: "Not checked",
  CHECKING: "Checking…",
  CONNECTED: "Connected",
  DEGRADED: "Degraded",
  DISCONNECTED: "Disconnected",
  ERROR: "Configuration error",
};

function StatusLine({ status }: { status: NetworkStatus | undefined }) {
  if (!status) {
    return (
      <p className="mt-2 text-xs text-muted" data-testid="network-status">
        No connection has been tested yet.
      </p>
    );
  }
  const tone =
    status.state === "CONNECTED"
      ? "success"
      : status.state === "CHECKING"
        ? "warning"
        : status.state === "UNKNOWN"
          ? "neutral"
          : "danger";
  return (
    <div className="mt-3 flex flex-wrap items-center gap-2 text-xs" data-testid="network-status">
      <Badge tone={tone}>{STATE_LABELS[status.state]}</Badge>
      {status.connection ? <span className="text-muted">{status.connection}</span> : null}
      {status.latencyMs !== null ? <span className="text-muted">{status.latencyMs} ms</span> : null}
      {status.error ? (
        <span className="text-danger-strong dark:text-danger">{status.error}</span>
      ) : null}
    </div>
  );
}

export function NetworkCard({ profile }: { profile: ProfileDescriptor }) {
  const {
    statuses,
    lastTest,
    testingProfileId,
    savingCredentialsFor,
    savingConfigFor,
    error,
    loadForProfile,
    test,
    saveCredentials,
    removeCredentials,
    saveNetwork,
    clearError,
  } = useNetworkStore();

  const status = statuses[profile.id];
  const lastResult = lastTest[profile.id];
  const busy =
    testingProfileId === profile.id ||
    savingCredentialsFor === profile.id ||
    savingConfigFor === profile.id;

  const [mode, setMode] = useState<ProfileNetwork["mode"]>(profile.network.mode);
  const [protocol, setProtocol] = useState<ProxyProtocol>(
    profile.network.proxy?.protocol ?? "socks5",
  );
  const [host, setHost] = useState(profile.network.proxy?.host ?? "");
  const [port, setPort] = useState(
    profile.network.proxy?.port ? String(profile.network.proxy.port) : "1080",
  );
  const [authEnabled, setAuthEnabled] = useState(
    profile.network.proxy?.auth.type === "credentials",
  );
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");

  useEffect(() => {
    void loadForProfile(profile.id);
  }, [profile.id, loadForProfile]);

  // Keep the form in sync when the profile changes externally (e.g. an edit).
  useEffect(() => {
    setMode(profile.network.mode);
    setProtocol(profile.network.proxy?.protocol ?? "socks5");
    setHost(profile.network.proxy?.host ?? "");
    setPort(profile.network.proxy?.port ? String(profile.network.proxy.port) : "1080");
    setAuthEnabled(profile.network.proxy?.auth.type === "credentials");
  }, [profile.id, profile.network]);

  const isProxy = mode === "proxy";
  const geckoAuthRefused =
    isProxy &&
    authEnabled &&
    (profile.engine === "gecko" || profile.engine === "camoufox") &&
    protocol !== "socks5";

  async function handleSave(): Promise<boolean> {
    const parsedPort = Number.parseInt(port, 10);
    const network: ProfileNetwork = {
      mode,
      proxy: isProxy
        ? {
            protocol,
            host: host.trim(),
            port: Number.isFinite(parsedPort) ? parsedPort : 0,
            auth: profile.network.proxy?.auth ?? { type: "none" },
          }
        : null,
      dnsMode: "automatic",
    };
    const saved = await saveNetwork(profile.id, network);
    if (!saved) return false;

    if (isProxy && authEnabled) {
      if (username.trim() !== "" && password !== "") {
        const credentialsSaved = await saveCredentials(profile.id, { username, password });
        return credentialsSaved;
      } else if (profile.network.proxy?.auth.type !== "credentials") {
        useNetworkStore.setState({
          error: "Enter a username and password for the authenticated proxy.",
        });
        return false;
      }
    }
    if (isProxy && !authEnabled && profile.network.proxy?.auth.type === "credentials") {
      await removeCredentials(profile.id);
    }
    return true;
  }

  async function handleTest() {
    const saved = await handleSave();
    if (saved) void test(profile.id);
  }

  const fieldClasses =
    "w-full rounded-lg border border-line bg-surface px-2.5 py-1.5 text-sm text-text placeholder:text-faint transition-colors focus:border-brand-500 focus:outline-none focus:ring-2 focus:ring-brand-500/30";

  return (
    <section
      className="mt-3 border-t border-line pt-3"
      data-testid="network-card"
      aria-label="Network"
    >
      <div className="flex items-center justify-between gap-3">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-faint">Network</h3>
        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleTest()}
            className="rounded-lg border border-line bg-surface px-2.5 py-1 text-xs font-medium text-muted transition-colors hover:bg-surface2 hover:text-text disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-brand-500"
            data-testid="network-test"
          >
            {testingProfileId === profile.id ? "Testing…" : "Test connection"}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleSave()}
            className="rounded-lg bg-brand-gradient px-2.5 py-1 text-xs font-medium text-white shadow-glow-sm transition-all hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-brand-500"
            data-testid="network-save"
          >
            {savingConfigFor === profile.id ? "Saving…" : "Save"}
          </button>
        </div>
      </div>

      <div className="mt-3 grid grid-cols-2 gap-3 sm:grid-cols-4">
        <label className="block">
          <span className="mb-1 block text-xs font-medium text-muted">Mode</span>
          <select
            value={mode}
            onChange={(event) => setMode(event.target.value as ProfileNetwork["mode"])}
            className={fieldClasses}
            data-testid="network-mode"
          >
            <option value="direct">Direct</option>
            <option value="proxy">Proxy</option>
          </select>
        </label>

        {isProxy ? (
          <>
            <label className="block">
              <span className="mb-1 block text-xs font-medium text-muted">Type</span>
              <select
                value={protocol}
                onChange={(event) => setProtocol(event.target.value as ProxyProtocol)}
                className={fieldClasses}
                data-testid="network-protocol"
              >
                <option value="http">HTTP</option>
                <option value="https">HTTPS</option>
                <option value="socks5">SOCKS5</option>
              </select>
            </label>
            <label className="block">
              <span className="mb-1 block text-xs font-medium text-muted">Host</span>
              <input
                type="text"
                value={host}
                onChange={(event) => setHost(event.target.value)}
                placeholder="proxy.example.com"
                className={fieldClasses}
                data-testid="network-host"
              />
            </label>
            <label className="block">
              <span className="mb-1 block text-xs font-medium text-muted">Port</span>
              <input
                type="number"
                min={1}
                max={65535}
                value={port}
                onChange={(event) => setPort(event.target.value)}
                className={fieldClasses}
                data-testid="network-port"
              />
            </label>
          </>
        ) : null}
      </div>

      {isProxy ? (
        <div className="mt-3">
          <label className="flex cursor-pointer items-center gap-2 text-sm text-muted">
            <input
              type="checkbox"
              checked={authEnabled}
              onChange={(event) => setAuthEnabled(event.target.checked)}
              className="h-4 w-4 rounded border-line text-brand-600 accent-brand-600 focus-visible:outline-2 focus-visible:outline-brand-500"
              data-testid="network-auth"
            />
            Requires username and password
          </label>

          {authEnabled ? (
            <div className="mt-2 grid grid-cols-2 gap-3 sm:grid-cols-4">
              <label className="block">
                <span className="mb-1 block text-xs font-medium text-muted">Username</span>
                <input
                  type="text"
                  value={username}
                  onChange={(event) => setUsername(event.target.value)}
                  autoComplete="off"
                  className={fieldClasses}
                  data-testid="network-username"
                />
              </label>
              <label className="block">
                <span className="mb-1 block text-xs font-medium text-muted">Password</span>
                <input
                  type="password"
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  autoComplete="new-password"
                  className={fieldClasses}
                  data-testid="network-password"
                />
              </label>
              <p
                className="col-span-2 self-end text-xs text-faint"
                data-testid="network-credential-note"
              >
                Stored in your system keyring; the profile only keeps a reference.
              </p>
            </div>
          ) : null}

          {geckoAuthRefused ? (
            <p
              className="mt-2 rounded-lg border border-warning/40 bg-warning/10 px-2.5 py-1.5 text-xs text-warning-strong dark:text-warning"
              data-testid="network-gecko-auth-warning"
            >
              Firefox-family engines support authenticated SOCKS5 proxies, but not authenticated
              HTTP/HTTPS proxies — this profile will refuse to launch with these settings.
            </p>
          ) : null}
        </div>
      ) : null}

      <StatusLine status={status} />
      {lastResult ? (
        <p
          className={`mt-1 text-xs ${
            lastResult.ok
              ? "text-success-strong dark:text-success"
              : "text-danger-strong dark:text-danger"
          }`}
          data-testid="network-last-test"
        >
          {lastResult.detail}
        </p>
      ) : null}

      {error ? (
        <div className="mt-2 flex items-center justify-between rounded-xl border border-danger/40 bg-danger/10 px-3 py-2">
          <p
            className="text-xs text-danger-strong dark:text-danger"
            role="alert"
            data-testid="network-error"
          >
            {error}
          </p>
          <button
            type="button"
            onClick={clearError}
            className="text-xs font-medium underline text-danger-strong dark:text-danger"
          >
            Dismiss
          </button>
        </div>
      ) : null}
    </section>
  );
}
