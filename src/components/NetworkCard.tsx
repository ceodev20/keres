import { useEffect, useState } from "react";

import { useNetworkStore } from "../stores/networkStore";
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
      <p className="mt-2 text-xs text-slate-500" data-testid="network-status">
        No connection has been tested yet.
      </p>
    );
  }
  return (
    <div className="mt-2 text-xs" data-testid="network-status">
      <span
        className={`rounded-full px-2 py-0.5 text-xs font-medium ${
          status.state === "CONNECTED"
            ? "bg-emerald-100 text-emerald-700"
            : status.state === "CHECKING"
              ? "bg-amber-100 text-amber-700"
              : status.state === "UNKNOWN"
                ? "bg-slate-100 text-slate-700"
                : "bg-red-100 text-red-700"
        }`}
      >
        {STATE_LABELS[status.state]}
      </span>
      {status.connection ? <span className="ml-2 text-slate-500">{status.connection}</span> : null}
      {status.latencyMs !== null ? (
        <span className="ml-2 text-slate-500">{status.latencyMs} ms</span>
      ) : null}
      {status.error ? <span className="ml-2 text-red-600">{status.error}</span> : null}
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
        // Auth was toggled on without new credentials; the existing profile has
        // no credential reference yet, so ask the user to fill the fields.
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

  // The probe runs against the persisted profile (the Rust side owns the
  // authoritative config), so "Test connection" first persists the current
  // form and then tests. This keeps the result consistent with what the user
  // is looking at instead of silently probing a stale saved configuration.
  async function handleTest() {
    const saved = await handleSave();
    if (saved) void test(profile.id);
  }

  return (
    <section
      className="mt-4 border-t border-slate-200 pt-4"
      data-testid="network-card"
      aria-label="Network"
    >
      <div className="flex items-center justify-between gap-3">
        <h3 className="text-sm font-semibold text-slate-700">Network</h3>
        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleTest()}
            className="rounded-md border border-slate-300 px-3 py-1 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
            data-testid="network-test"
          >
            {testingProfileId === profile.id ? "Testing…" : "Test connection"}
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleSave()}
            className="rounded-md bg-indigo-600 px-3 py-1 text-xs font-medium text-white hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
            data-testid="network-save"
          >
            {savingConfigFor === profile.id ? "Saving…" : "Save"}
          </button>
        </div>
      </div>

      <div className="mt-3 grid grid-cols-2 gap-3 sm:grid-cols-4">
        <label className="block">
          <span className="mb-1 block text-xs font-medium text-slate-700">Mode</span>
          <select
            value={mode}
            onChange={(event) => setMode(event.target.value as ProfileNetwork["mode"])}
            className="w-full rounded-md border border-slate-300 px-3 py-1.5 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
            data-testid="network-mode"
          >
            <option value="direct">Direct</option>
            <option value="proxy">Proxy</option>
          </select>
        </label>

        {isProxy ? (
          <>
            <label className="block">
              <span className="mb-1 block text-xs font-medium text-slate-700">Type</span>
              <select
                value={protocol}
                onChange={(event) => setProtocol(event.target.value as ProxyProtocol)}
                className="w-full rounded-md border border-slate-300 px-3 py-1.5 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
                data-testid="network-protocol"
              >
                <option value="http">HTTP</option>
                <option value="https">HTTPS</option>
                <option value="socks5">SOCKS5</option>
              </select>
            </label>
            <label className="block">
              <span className="mb-1 block text-xs font-medium text-slate-700">Host</span>
              <input
                type="text"
                value={host}
                onChange={(event) => setHost(event.target.value)}
                placeholder="proxy.example.com"
                className="w-full rounded-md border border-slate-300 px-3 py-1.5 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
                data-testid="network-host"
              />
            </label>
            <label className="block">
              <span className="mb-1 block text-xs font-medium text-slate-700">Port</span>
              <input
                type="number"
                min={1}
                max={65535}
                value={port}
                onChange={(event) => setPort(event.target.value)}
                className="w-full rounded-md border border-slate-300 px-3 py-1.5 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
                data-testid="network-port"
              />
            </label>
          </>
        ) : null}
      </div>

      {isProxy ? (
        <div className="mt-3">
          <label className="flex items-center gap-2 text-sm text-slate-700">
            <input
              type="checkbox"
              checked={authEnabled}
              onChange={(event) => setAuthEnabled(event.target.checked)}
              className="rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
              data-testid="network-auth"
            />
            Requires username and password
          </label>

          {authEnabled ? (
            <div className="mt-2 grid grid-cols-2 gap-3 sm:grid-cols-4">
              <label className="block">
                <span className="mb-1 block text-xs font-medium text-slate-700">Username</span>
                <input
                  type="text"
                  value={username}
                  onChange={(event) => setUsername(event.target.value)}
                  autoComplete="off"
                  className="w-full rounded-md border border-slate-300 px-3 py-1.5 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
                  data-testid="network-username"
                />
              </label>
              <label className="block">
                <span className="mb-1 block text-xs font-medium text-slate-700">Password</span>
                <input
                  type="password"
                  value={password}
                  onChange={(event) => setPassword(event.target.value)}
                  autoComplete="new-password"
                  className="w-full rounded-md border border-slate-300 px-3 py-1.5 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
                  data-testid="network-password"
                />
              </label>
              <p
                className="col-span-2 self-end text-xs text-slate-500"
                data-testid="network-credential-note"
              >
                Stored in your system keyring; the profile only keeps a reference.
              </p>
            </div>
          ) : null}

          {geckoAuthRefused ? (
            <p className="mt-2 text-xs text-amber-700" data-testid="network-gecko-auth-warning">
              Gecko engines support authenticated SOCKS5 proxies, but not authenticated HTTP/HTTPS
              proxies — this profile will refuse to launch with these settings.
            </p>
          ) : null}
        </div>
      ) : null}

      <StatusLine status={status} />
      {lastResult ? (
        <p
          className={`mt-1 text-xs ${lastResult.ok ? "text-emerald-600" : "text-red-600"}`}
          data-testid="network-last-test"
        >
          {lastResult.detail}
        </p>
      ) : null}

      {error ? (
        <div className="mt-2 flex items-center justify-between rounded-md border border-red-200 bg-red-50 px-3 py-2">
          <p className="text-xs text-red-700" role="alert" data-testid="network-error">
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
    </section>
  );
}
