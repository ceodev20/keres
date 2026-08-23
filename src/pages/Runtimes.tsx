import { useEffect, useState } from "react";

import { LoadingState } from "../components/LoadingState";
import { SessionSection } from "../components/SessionSection";
import { getConfig } from "../services/ipc";
import { listProfiles } from "../services/profile";
import { getRuntimeBidiStatus, getRuntimeCdpStatus } from "../services/runtime";
import { useEngineStore } from "../stores/engineStore";
import { initRuntimeEvents, useRuntimeStore } from "../stores/runtimeStore";
import type {
  Engine,
  EngineSource,
  ProfileDescriptor,
  ProtocolStatus,
  RuntimeDescriptor,
  RuntimeEndpoint,
  RuntimeState,
} from "../types";

const ENGINES: Engine[] = ["chromium", "gecko", "camoufox"];

const STATE_STYLES: Record<RuntimeState, string> = {
  CREATED: "bg-slate-100 text-slate-700",
  STARTING: "bg-amber-100 text-amber-700",
  RUNNING: "bg-emerald-100 text-emerald-700",
  STOPPING: "bg-amber-100 text-amber-700",
  STOPPED: "bg-slate-100 text-slate-700",
  FAILED: "bg-red-100 text-red-700",
  CRASHED: "bg-red-100 text-red-700",
};

function StateBadge({ state }: { state: RuntimeState }) {
  return (
    <span
      className={`rounded-full px-2 py-0.5 text-xs font-medium ${STATE_STYLES[state]}`}
      data-testid="state-badge"
    >
      {state}
    </span>
  );
}

function formatUptime(ms: number | null): string {
  if (ms === null) return "-";
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  if (hours > 0) return `${hours}h ${minutes % 60}m`;
  if (minutes > 0) return `${minutes}m ${seconds % 60}s`;
  return `${seconds}s`;
}

export function Runtimes() {
  const { runtimes, loading, busyId, error, load, create, start, stop, restart, clearError } =
    useRuntimeStore();

  const {
    descriptors,
    installing,
    error: engineError,
    loadAll,
    install,
    clearError: clearEngineError,
  } = useEngineStore();

  const [engine, setEngine] = useState<Engine>("chromium");
  const [profileId, setProfileId] = useState("");
  const [headless, setHeadless] = useState(true);
  const [startupUrl, setStartupUrl] = useState("");
  const [profiles, setProfiles] = useState<ProfileDescriptor[]>([]);
  const [showEndpoints, setShowEndpoints] = useState(false);

  useEffect(() => {
    initRuntimeEvents();
    void load();
    void loadAll();
    void listProfiles()
      .then(setProfiles)
      .catch(() => {
        setProfiles([]);
      });
    void getConfig()
      .then((config) => setShowEndpoints(config.developerAccess.showEndpoints))
      .catch(() => setShowEndpoints(false));
  }, [load, loadAll]);

  const selectedProfile = profiles.find((profile) => profile.id === profileId) ?? null;

  async function handleCreate(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    await create({
      engine,
      profileId: profileId.trim() === "" ? null : profileId.trim(),
      headless,
      startupUrl: startupUrl.trim() === "" ? null : startupUrl.trim(),
    });
  }

  function handleProfileChange(value: string) {
    setProfileId(value);
    const profile = profiles.find((candidate) => candidate.id === value);
    if (profile && profile.engine !== "automatic") {
      setEngine(profile.engine);
    }
  }

  if (loading && runtimes.length === 0) {
    return <LoadingState label="Loading runtimes..." />;
  }

  return (
    <div className="space-y-5">
      <header>
        <h1 className="text-2xl font-semibold text-slate-900">Runtimes</h1>
        <p className="text-sm text-slate-500">
          Managed browser runtime instances. Each runtime is an isolated browser environment.
        </p>
      </header>

      {engineError ? (
        <div className="flex items-center justify-between rounded-md border border-red-200 bg-red-50 px-4 py-3">
          <p className="text-sm text-red-700" role="alert">
            {engineError}
          </p>
          <button
            type="button"
            onClick={clearEngineError}
            className="text-sm font-medium text-red-700 underline"
          >
            Dismiss
          </button>
        </div>
      ) : null}

      <div className="space-y-3">
        {ENGINES.map((engine) => (
          <EngineBanner
            key={engine}
            engine={engine}
            source={descriptors[engine]?.source ?? null}
            version={descriptors[engine]?.version ?? null}
            compatible={descriptors[engine]?.compatibility.compatible ?? null}
            installing={installing === engine}
            onInstall={() => void install(engine)}
          />
        ))}
      </div>

      {error ? (
        <div className="flex items-center justify-between rounded-md border border-red-200 bg-red-50 px-4 py-3">
          <p className="text-sm text-red-700" role="alert">
            {error}
          </p>
          <button
            type="button"
            onClick={clearError}
            className="text-sm font-medium text-red-700 underline"
          >
            Dismiss
          </button>
        </div>
      ) : null}

      <form
        onSubmit={handleCreate}
        className="space-y-4 rounded-lg border border-slate-200 bg-white p-5 shadow-sm"
      >
        <div>
          <label htmlFor="engine" className="mb-1 block text-sm font-medium text-slate-700">
            Engine
          </label>
          <select
            id="engine"
            value={engine}
            onChange={(event) => setEngine(event.target.value as Engine)}
            disabled={selectedProfile !== null}
            className="rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none disabled:bg-slate-100 disabled:text-slate-500"
          >
            <option value="chromium">Chromium</option>
            <option value="gecko">Gecko</option>
            <option value="camoufox">Camoufox</option>
          </select>
        </div>

        <div>
          <label htmlFor="profileId" className="mb-1 block text-sm font-medium text-slate-700">
            Profile (optional)
          </label>
          <select
            id="profileId"
            value={profileId}
            onChange={(event) => handleProfileChange(event.target.value)}
            className="rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
          >
            <option value="">None — temporary runtime</option>
            {profiles.map((profile) => (
              <option key={profile.id} value={profile.id}>
                {profile.name} ({profile.id})
              </option>
            ))}
          </select>
          <p className="mt-1 text-xs text-slate-500">
            {selectedProfile
              ? "Engine follows the selected profile."
              : "Binds this runtime to a profile's persistent browser data."}
          </p>
        </div>

        <div>
          <label htmlFor="startupUrl" className="mb-1 block text-sm font-medium text-slate-700">
            Start page (optional)
          </label>
          <input
            id="startupUrl"
            type="text"
            value={startupUrl}
            onChange={(event) => setStartupUrl(event.target.value)}
            className="rounded-md border border-slate-300 px-3 py-2 text-sm text-slate-900 focus:border-indigo-500 focus:outline-none"
            placeholder="https://example.com"
          />
        </div>

        <label className="flex items-center gap-2 text-sm text-slate-700">
          <input
            type="checkbox"
            checked={headless}
            onChange={(event) => setHeadless(event.target.checked)}
            className="rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
          />
          Headless
        </label>

        <div>
          <button
            type="submit"
            disabled={busyId !== null}
            className="rounded-md bg-indigo-600 px-4 py-2 text-sm font-medium text-white transition-colors hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
          >
            {busyId === "new" ? "Creating..." : "Create runtime"}
          </button>
        </div>
      </form>

      <section>
        <h2 className="mb-2 text-lg font-semibold text-slate-900">Instances</h2>
        {runtimes.length === 0 ? (
          <p className="text-sm text-slate-500">No runtimes yet.</p>
        ) : (
          <ul className="space-y-3">
            {runtimes.map((runtime) => (
              <RuntimeRow
                key={runtime.runtimeId}
                runtime={runtime}
                busy={busyId === runtime.runtimeId}
                showEndpoints={showEndpoints}
                onStart={() => void start(runtime.runtimeId)}
                onStop={() => void stop(runtime.runtimeId)}
                onRestart={() => void restart(runtime.runtimeId)}
              />
            ))}
          </ul>
        )}
      </section>

      <SessionSection runtimes={runtimes} />
    </div>
  );
}

const ENGINE_LABELS: Record<Engine, string> = {
  chromium: "Chromium",
  gecko: "Gecko",
  camoufox: "Camoufox",
};

function EngineBanner({
  engine,
  source,
  version,
  compatible,
  installing,
  onInstall,
}: {
  engine: Engine;
  source: EngineSource | null;
  version: string | null;
  compatible: boolean | null;
  installing: boolean;
  onInstall: () => void;
}) {
  const notCompatible = compatible === false;
  return (
    <div className="flex items-center justify-between gap-3 rounded-md border border-slate-200 bg-white px-4 py-3">
      <p className="text-sm text-slate-700" data-testid="engine-banner">
        <span className="font-medium">{ENGINE_LABELS[engine]} runtime</span>
        {source === null
          ? " — checking availability..."
          : source === "none"
            ? " — not installed"
            : ` — ${source}${version ? ` ${version}` : ""}${notCompatible ? " (incompatible)" : ""}`}
      </p>
      {source === "none" ? (
        <button
          type="button"
          disabled={installing}
          onClick={onInstall}
          className="rounded-md bg-indigo-600 px-3 py-1.5 text-sm font-medium text-white transition-colors hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
        >
          {installing ? "Installing..." : "Install"}
        </button>
      ) : null}
    </div>
  );
}

function RuntimeRow({
  runtime,
  busy,
  showEndpoints,
  onStart,
  onStop,
  onRestart,
}: {
  runtime: RuntimeDescriptor;
  busy: boolean;
  showEndpoints: boolean;
  onStart: () => void;
  onStop: () => void;
  onRestart: () => void;
}) {
  const running = runtime.state === "RUNNING";
  const transition = runtime.state === "STARTING" || runtime.state === "STOPPING";

  return (
    <li className="rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <p className="font-medium text-slate-900">
              {runtime.engine[0].toUpperCase() + runtime.engine.slice(1)} runtime
            </p>
            <StateBadge state={runtime.state} />
          </div>
          <p className="mt-0.5 truncate text-xs text-slate-500">
            <span className="font-mono">{runtime.runtimeId}</span>
            {" · "}
            {runtime.providerId}
            {runtime.version ? ` ${runtime.version}` : ""}
            {runtime.profileId ? ` · profile ${runtime.profileId}` : ""}
          </p>
          <p className="text-xs text-slate-500">
            PID {runtime.processId ?? "-"} · Uptime {formatUptime(runtime.health.uptimeMs)}
            {runtime.endpoint ? ` · ${runtime.endpoint.address}` : ""}
          </p>
          {running ? (
            <EndpointProbe runtimeId={runtime.runtimeId} endpoint={runtime.endpoint} />
          ) : null}
          {running && showEndpoints && runtime.endpoint ? (
            <DevAccessHint endpoint={runtime.endpoint} />
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-2">
          {running ? (
            <button
              type="button"
              disabled={busy}
              onClick={onRestart}
              className="rounded-md border border-slate-300 px-3 py-1.5 text-sm font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {busy ? "Restarting..." : "Restart"}
            </button>
          ) : null}
          <button
            type="button"
            disabled={busy || transition}
            onClick={running ? onStop : onStart}
            className={`rounded-md px-3 py-1.5 text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${
              running
                ? "bg-slate-100 text-slate-700 hover:bg-slate-200"
                : "bg-indigo-600 text-white hover:bg-indigo-700"
            }`}
          >
            {busy ? "Working..." : running ? "Stop" : "Start"}
          </button>
        </div>
      </div>
    </li>
  );
}

function EndpointProbe({
  runtimeId,
  endpoint,
}: {
  runtimeId: string;
  endpoint: RuntimeEndpoint | null;
}) {
  const [status, setStatus] = useState<ProtocolStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [probing, setProbing] = useState(false);

  async function probe() {
    if (endpoint === null) return;
    setProbing(true);
    setError(null);
    try {
      const next =
        endpoint.protocol === "bidi"
          ? await getRuntimeBidiStatus(runtimeId)
          : await getRuntimeCdpStatus(runtimeId);
      setStatus(next);
    } catch (cause) {
      setStatus(null);
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setProbing(false);
    }
  }

  const protocol = endpoint?.protocol.toUpperCase() ?? "CDP";
  const pages = status?.pages.length ?? 0;

  return (
    <div className="mt-1 flex items-center gap-2 text-xs text-slate-500">
      {status ? (
        <p data-testid="endpoint-info">
          {protocol} {status.version}
          {pages > 0 ? ` · ${pages} context${pages === 1 ? "" : "s"}` : ""}
        </p>
      ) : error ? (
        <p className="text-red-700" role="alert">
          {protocol} probe failed: {error}
        </p>
      ) : (
        <p>{protocol} not probed</p>
      )}
      <button
        type="button"
        disabled={probing}
        onClick={() => void probe()}
        className="text-indigo-600 underline hover:text-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
      >
        {probing ? "Probing..." : `Probe ${protocol}`}
      </button>
    </div>
  );
}

/**
 * Raw protocol connection details, disclosed only when the user enabled the
 * developer-access toggle (Settings → Developer automation → Advanced).
 * Honest framing per stage12.md Phase F: this is a disclosure of what already
 * exists at loopback level, not a security gate.
 */
function DevAccessHint({ endpoint }: { endpoint: RuntimeEndpoint }) {
  const [copied, setCopied] = useState(false);
  const url =
    endpoint.protocol === "bidi"
      ? `ws://${endpoint.address}/session`
      : `http://${endpoint.address}`;

  async function copy() {
    try {
      await navigator.clipboard.writeText(url);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      setCopied(false);
    }
  }

  return (
    <div
      className="mt-1 flex items-center gap-2 rounded bg-amber-50 px-2 py-1 text-xs text-amber-800"
      data-testid="dev-access-hint"
    >
      <span className="font-medium">{endpoint.protocol === "bidi" ? "BiDi" : "CDP"}</span>
      <code className="truncate">{url}</code>
      <button type="button" onClick={() => void copy()} className="underline hover:text-amber-900">
        {copied ? "Copied!" : "Copy"}
      </button>
      <span title="Raw connections bypass Keres sessions and permissions.">
        ⚠ bypasses Keres permissions
      </span>
    </div>
  );
}
