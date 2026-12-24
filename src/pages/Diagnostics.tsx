import { useEffect, useState } from "react";
import {
  Activity,
  CheckCircle2,
  Copy,
  Cpu,
  Download,
  HardDrive,
  RotateCcw,
  TriangleAlert,
} from "lucide-react";

import { AuditLog } from "../components/AuditLog";
import { profileBrowserLabel } from "../lib/engines";
import { SessionSection } from "../components/SessionSection";
import {
  Badge,
  Button,
  Card,
  CardBody,
  Field,
  Input,
  SectionHeader,
  Select,
  Switch,
  type BadgeTone,
} from "../components/ui";
import { getConfig, updateConfig } from "../services/ipc";
import { listProfiles, sweepProfileCaches, type HousekeepingReport } from "../services/profile";
import { getMetricsSnapshot, getRuntimeBidiStatus, getRuntimeCdpStatus } from "../services/runtime";
import { useIsKnownFree } from "../lib/entitlement";
import { useUpgradeStore } from "../stores/upgradeStore";
import { useEngineStore } from "../stores/engineStore";
import { initRuntimeEvents, useRuntimeStore } from "../stores/runtimeStore";
import type {
  Engine,
  EngineSource,
  EngineUpdateInfo,
  LogLevel,
  MetricsSnapshot,
  ProfileDescriptor,
  ProtocolStatus,
  RuntimeDescriptor,
  RuntimeEndpoint,
  RuntimeState,
} from "../types";

const LOG_LEVELS: LogLevel[] = ["error", "warn", "info", "debug", "trace"];

const ENGINES: Engine[] = ["chromium", "gecko", "camoufox"];

const ENGINE_LABELS: Record<Engine, string> = {
  chromium: "Chromium",
  gecko: "Firefox",
  camoufox: "Camoufox",
};

function stateBadgeTone(state: RuntimeState): BadgeTone {
  switch (state) {
    case "RUNNING":
      return "success";
    case "STARTING":
    case "STOPPING":
      return "warning";
    case "FAILED":
    case "CRASHED":
      return "danger";
    default:
      return "neutral";
  }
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

function formatBytes(bytes: number): string {
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  let value = bytes;
  let unit = units[0];
  for (const next of units.slice(1)) {
    if (value < 1024) break;
    value /= 1024;
    unit = next;
  }
  return unit === "B" ? `${bytes} B` : `${value.toFixed(1)} ${unit}`;
}

/**
 * Browser-data cache housekeeping. Browsers accumulate gigabytes of
 * regenerable caches while running; the sweep removes allowlisted cache
 * names only — cookies, storage, sessions, and preferences are never
 * touched. Also runs automatically at startup.
 */
function StorageCard() {
  const [busy, setBusy] = useState(false);
  const [report, setReport] = useState<HousekeepingReport | null>(null);
  const [failed, setFailed] = useState(false);

  async function handleSweep() {
    setBusy(true);
    setFailed(false);
    try {
      setReport(await sweepProfileCaches());
    } catch {
      setFailed(true);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card data-testid="storage-card">
      <CardBody className="flex flex-wrap items-center gap-3 py-3.5">
        <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-surface2 text-muted">
          <HardDrive size={16} aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1">
          <p className="text-sm font-medium text-text">Browser caches</p>
          <p className="mt-0.5 text-xs text-muted" data-testid="storage-result">
            {failed
              ? "Cleanup failed — try again."
              : report
                ? report.entriesRemoved === 0
                  ? `Checked ${report.profilesScanned} profile${report.profilesScanned === 1 ? "" : "s"} — nothing to clean.`
                  : `Reclaimed ${formatBytes(report.bytesReclaimed)} from ${report.profilesScanned} profile${report.profilesScanned === 1 ? "" : "s"}.`
                : "Remove regenerable browser caches. Logins, history, and settings are kept."}
          </p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          disabled={busy}
          onClick={() => void handleSweep()}
          data-testid="storage-sweep"
        >
          <RotateCcw size={12} aria-hidden="true" />
          {busy ? "Cleaning…" : "Clean now"}
        </Button>
      </CardBody>
    </Card>
  );
}

/**
 * Log verbosity (moved here from the retired Settings → General card — a
 * log level is a diagnostic control, not a preference). Quieter levels keep
 * the log files smaller on disk.
 */
function LoggingCard() {
  const [level, setLevel] = useState<LogLevel>("info");
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    void getConfig()
      .then((config) => setLevel(config.logging.level))
      .catch(() => undefined);
  }, []);

  async function handleApply() {
    setSaving(true);
    setNotice(null);
    try {
      const config = await updateConfig({ logLevel: level });
      setLevel(config.logging.level);
      setNotice(`Log level is ${config.logging.level}.`);
    } catch {
      setNotice("Couldn't save — try again.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <Card data-testid="logging-card">
      <CardBody className="flex flex-wrap items-center gap-3 py-3.5">
        <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-surface2 text-muted">
          <Activity size={16} aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1">
          <p className="text-sm font-medium text-text">Logging</p>
          <p className="mt-0.5 text-xs text-muted">
            Verbosity of the app log. Quieter levels stay smaller on disk.
          </p>
        </div>
        <Select
          id="log-level"
          aria-label="Log level"
          value={level}
          onChange={(event) => {
            setLevel(event.target.value as LogLevel);
            setNotice(null);
          }}
          className="max-w-36"
          data-testid="log-level-select"
        >
          {LOG_LEVELS.map((option) => (
            <option key={option} value={option}>
              {option.toUpperCase()}
            </option>
          ))}
        </Select>
        <Button
          variant="secondary"
          size="sm"
          disabled={saving}
          onClick={() => void handleApply()}
          data-testid="log-level-apply"
        >
          {saving ? "Saving…" : "Apply"}
        </Button>
      </CardBody>
      {notice ? (
        <p className="px-4 pb-3 text-xs text-muted" role="status">
          {notice}
        </p>
      ) : null}
    </Card>
  );
}

export function Diagnostics() {
  const { runtimes, busyId, error, load, create, start, stop, restart, recover, clearError } =
    useRuntimeStore();

  const {
    descriptors,
    installing,
    error: engineError,
    loadAll,
    install,
    checkUpdate,
    rollback,
    clearUpdate,
    updates,
    checking,
    rollingBack,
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

  // ADR-038: installing Camoufox is Pro. Updates to an installed runtime are
  // maintenance, not new installs, so only a missing runtime gates.
  const isFree = useIsKnownFree();
  const openUpgrade = useUpgradeStore((state) => state.open);
  function handleInstall(item: Engine) {
    if (item === "camoufox" && isFree && (descriptors[item]?.source ?? "none") === "none") {
      openUpgrade("Camoufox hardened browser");
      return;
    }
    void install(item);
  }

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

  return (
    <div className="space-y-5">
      <SectionHeader
        title="Diagnostics"
        description="Browser engines, live runtimes and protocol-level status for technical inspection."
      />

      <div className="space-y-3">
        {ENGINES.map((item) => (
          <EngineBanner
            key={item}
            engine={item}
            source={descriptors[item]?.source ?? null}
            version={descriptors[item]?.version ?? null}
            compatible={descriptors[item]?.compatibility.compatible ?? null}
            installing={installing === item}
            onInstall={() => handleInstall(item)}
            updateInfo={updates[item] ?? null}
            checking={checking[item] ?? false}
            rollingBack={rollingBack[item] ?? false}
            onCheckUpdate={() => void checkUpdate(item)}
            onUpdate={() => void install(item)}
            onRollback={() => void rollback(item)}
            onDismissUpdate={() => clearUpdate(item)}
          />
        ))}
      </div>

      {engineError ? <Banner message={engineError} onDismiss={clearEngineError} /> : null}
      {error ? <Banner message={error} onDismiss={clearError} /> : null}

      <StorageCard />

      <LoggingCard />

      <Card data-testid="runtime-launcher">
        <CardBody>
          <form onSubmit={handleCreate} className="space-y-4">
            <p className="text-sm font-medium text-text">Launch a temporary runtime</p>
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <Field label="Engine" htmlFor="engine">
                <Select
                  id="engine"
                  value={engine}
                  onChange={(event) => setEngine(event.target.value as Engine)}
                  disabled={selectedProfile !== null}
                >
                  <option value="chromium">Chromium</option>
                  <option value="gecko">Firefox</option>
                  <option value="camoufox">Camoufox</option>
                </Select>
              </Field>

              <Field
                label="Profile (optional)"
                htmlFor="profileId"
                hint={
                  selectedProfile
                    ? "Engine follows the selected profile."
                    : "Binds this runtime to a profile's persistent browser data."
                }
              >
                <Select
                  id="profileId"
                  value={profileId}
                  onChange={(event) => handleProfileChange(event.target.value)}
                >
                  <option value="">None — temporary runtime</option>
                  {profiles.map((profile) => (
                    <option key={profile.id} value={profile.id}>
                      {profile.name} · {profileBrowserLabel(profile)} ({profile.id})
                    </option>
                  ))}
                </Select>
              </Field>
            </div>
            <Field label="Start page (optional)" htmlFor="startupUrl">
              <Input
                id="startupUrl"
                value={startupUrl}
                onChange={(event) => setStartupUrl(event.target.value)}
                placeholder="https://example.com"
              />
            </Field>
            <div className="flex items-center justify-between rounded-xl border border-line bg-surface2 px-3 py-2.5">
              <span className="text-sm text-muted">Headless (no visible window)</span>
              <Switch checked={headless} onChange={setHeadless} label="Headless" />
            </div>
            <Button type="submit" disabled={busyId !== null}>
              {busyId === "new" ? "Creating..." : "Create runtime"}
            </Button>
          </form>
        </CardBody>
      </Card>

      <section className="space-y-3">
        <h2 className="text-base font-semibold text-text">Live instances</h2>
        {runtimes.length === 0 ? (
          <p className="text-sm text-muted">
            No runtimes yet. Launch a profile or create a temporary runtime above.
          </p>
        ) : (
          <ul className="space-y-3">
            {runtimes.map((runtime) => (
              <li key={runtime.runtimeId}>
                <RuntimeRow
                  runtime={runtime}
                  busy={busyId === runtime.runtimeId}
                  showEndpoints={showEndpoints}
                  onStart={() => void start(runtime.runtimeId)}
                  onStop={() => void stop(runtime.runtimeId)}
                  onRestart={() => void restart(runtime.runtimeId)}
                  onRecover={() => void recover(runtime.runtimeId)}
                />
              </li>
            ))}
          </ul>
        )}
      </section>

      <PerformanceSection />

      <SessionSection runtimes={runtimes} />

      <AuditLog />
    </div>
  );
}

function Banner({ message, onDismiss }: { message: string; onDismiss: () => void }) {
  return (
    <div
      className="flex items-center justify-between rounded-xl border border-danger/40 bg-danger/10 px-4 py-3"
      role="alert"
    >
      <p className="text-sm text-danger-strong dark:text-danger">{message}</p>
      <button
        type="button"
        onClick={onDismiss}
        className="text-sm font-medium underline text-danger-strong dark:text-danger"
      >
        Dismiss
      </button>
    </div>
  );
}

const SOURCE_TONE: Record<EngineSource, BadgeTone> = {
  managed: "brand",
  system: "info",
  env: "warning",
  none: "neutral",
};

function EngineBanner({
  engine,
  source,
  version,
  compatible,
  installing,
  onInstall,
  updateInfo,
  checking,
  rollingBack,
  onCheckUpdate,
  onUpdate,
  onRollback,
  onDismissUpdate,
}: {
  engine: Engine;
  source: EngineSource | null;
  version: string | null;
  compatible: boolean | null;
  installing: boolean;
  onInstall: () => void;
  updateInfo: EngineUpdateInfo | null;
  checking: boolean;
  rollingBack: boolean;
  onCheckUpdate: () => void;
  onUpdate: () => void;
  onRollback: () => void;
  onDismissUpdate: () => void;
}) {
  const notCompatible = compatible === false;
  const missing = source === "none";
  const managed = source === "managed";
  const updateAvailable = updateInfo?.updateAvailable === true;
  return (
    <Card data-testid={`engine-banner-card-${engine}`}>
      <CardBody className="flex flex-wrap items-center gap-3 py-3.5">
        <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-500/10 text-brand-500">
          <Cpu size={16} aria-hidden="true" />
        </span>
        <p className="min-w-0 flex-1 text-sm" data-testid="engine-banner">
          <span className="font-medium text-text">{ENGINE_LABELS[engine]} runtime</span>
          <span className="ml-2 inline-flex items-center gap-2 align-middle">
            {source === null ? (
              <span className="text-xs text-faint">checking availability...</span>
            ) : missing ? (
              <Badge tone="neutral">not installed</Badge>
            ) : (
              <>
                <Badge tone={SOURCE_TONE[source]}>{source}</Badge>
                {version ? <span className="text-xs text-muted">{version}</span> : null}
                {notCompatible ? <Badge tone="danger">incompatible</Badge> : null}
              </>
            )}
          </span>
          {updateInfo ? (
            updateInfo.updateAvailable ? (
              <span className="flex items-center gap-2" data-testid="engine-update-banner">
                <Badge tone="warning">update {updateInfo.latestVersion} available</Badge>
                <button
                  type="button"
                  onClick={onDismissUpdate}
                  className="text-xs text-faint underline hover:text-muted"
                >
                  Dismiss
                </button>
              </span>
            ) : (
              <span className="text-xs text-muted" data-testid="engine-up-to-date">
                up to date
              </span>
            )
          ) : null}
        </p>
        {missing ? (
          <Button size="sm" disabled={installing} onClick={onInstall}>
            <Download size={13} aria-hidden="true" />
            {installing ? "Installing..." : "Install"}
          </Button>
        ) : managed ? (
          <>
            {updateAvailable ? (
              <Button
                size="sm"
                disabled={installing || checking}
                onClick={onUpdate}
                data-testid="engine-update"
              >
                <Download size={13} aria-hidden="true" />
                {installing ? "Updating..." : `Update to ${updateInfo?.latestVersion}`}
              </Button>
            ) : null}
            <Button
              size="sm"
              variant="secondary"
              disabled={checking}
              onClick={onCheckUpdate}
              data-testid="engine-check-update"
            >
              {checking ? "Checking..." : "Check for update"}
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={rollingBack || checking}
              onClick={onRollback}
              data-testid="engine-rollback"
            >
              {rollingBack ? "Rolling back..." : "Rollback"}
            </Button>
          </>
        ) : null}
      </CardBody>
    </Card>
  );
}

function RuntimeRow({
  runtime,
  busy,
  showEndpoints,
  onStart,
  onStop,
  onRestart,
  onRecover,
}: {
  runtime: RuntimeDescriptor;
  busy: boolean;
  showEndpoints: boolean;
  onStart: () => void;
  onStop: () => void;
  onRestart: () => void;
  onRecover: () => void;
}) {
  const running = runtime.state === "RUNNING";
  const transition = runtime.state === "STARTING" || runtime.state === "STOPPING";
  const recoverable = runtime.state === "CRASHED" || runtime.state === "FAILED";

  return (
    <Card data-testid="runtime-row">
      <CardBody>
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <p className="font-medium capitalize text-text">{runtime.engine} runtime</p>
              <Badge tone={stateBadgeTone(runtime.state)} testId="state-badge">
                {runtime.state}
              </Badge>
            </div>
            <p className="mt-1 truncate font-mono text-xs text-faint">
              {runtime.runtimeId}
              {" · "}
              {runtime.providerId}
              {runtime.version ? ` ${runtime.version}` : ""}
              {runtime.profileId ? ` · profile ${runtime.profileId}` : ""}
            </p>
            <p className="text-xs text-muted">
              PID {runtime.processId ?? "-"} · Uptime {formatUptime(runtime.health.uptimeMs)}
              {runtime.startupDurationMs !== null
                ? ` · Started in ${(runtime.startupDurationMs / 1000).toFixed(1)}s`
                : ""}
              {runtime.endpoint ? ` · ${runtime.endpoint.address}` : ""}
            </p>
            {recoverable ? (
              <p className="mt-1 text-xs text-warning-strong dark:text-warning" role="status">
                The browser ended unexpectedly. Keres can attempt a fresh relaunch; sessions are not
                restored.
              </p>
            ) : null}
            {running ? (
              <EndpointProbe runtimeId={runtime.runtimeId} endpoint={runtime.endpoint} />
            ) : null}
            {running && showEndpoints && runtime.endpoint ? (
              <DevAccessHint endpoint={runtime.endpoint} />
            ) : null}
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {recoverable ? (
              <Button
                variant="primary"
                size="sm"
                disabled={busy}
                onClick={onRecover}
                data-testid="recover-button"
              >
                <RotateCcw size={13} aria-hidden="true" />
                {busy ? "Recovering..." : "Recover"}
              </Button>
            ) : null}
            {running ? (
              <Button variant="secondary" size="sm" disabled={busy} onClick={onRestart}>
                {busy ? "Restarting..." : "Restart"}
              </Button>
            ) : null}
            {!recoverable && !transition ? (
              <Button
                variant={running ? "secondary" : "primary"}
                size="sm"
                disabled={busy}
                onClick={running ? onStop : onStart}
              >
                {busy ? "Working..." : running ? "Stop" : "Start"}
              </Button>
            ) : null}
          </div>
        </div>
      </CardBody>
    </Card>
  );
}

/**
 * In-memory reliability & performance aggregates (Stage 15). Measured locally,
 * aggregates only — nothing here leaves the machine.
 */
export function PerformanceSection() {
  const [snapshot, setSnapshot] = useState<MetricsSnapshot | null>(null);
  const [loadingMetrics, setLoadingMetrics] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function refresh() {
    setLoadingMetrics(true);
    setError(null);
    try {
      setSnapshot(await getMetricsSnapshot());
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setLoadingMetrics(false);
    }
  }

  useEffect(() => {
    void refresh();
  }, []);

  return (
    <section className="space-y-3" data-testid="performance-section">
      <div className="flex items-center justify-between">
        <h2 className="text-base font-semibold text-text">Performance</h2>
        <Button variant="ghost" size="sm" disabled={loadingMetrics} onClick={() => void refresh()}>
          <Activity size={13} aria-hidden="true" />
          {loadingMetrics ? "Refreshing..." : "Refresh"}
        </Button>
      </div>
      {error ? <Banner message={error} onDismiss={() => setError(null)} /> : null}
      {snapshot === null ? (
        <Card>
          <CardBody>
            <p className="text-sm text-muted">
              No measurements recorded yet this session. Launch a browser to collect startup and
              health timings.
            </p>
          </CardBody>
        </Card>
      ) : (
        <>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
            {(snapshot.launches.length > 0 ? snapshot.launches : snapshot.starts).length === 0 ? (
              <MetricTile label="Launches" value="-" detail="no launches yet" />
            ) : (
              (snapshot.launches.length > 0 ? snapshot.launches : snapshot.starts).map(
                (aggregate) => (
                  <MetricTile
                    key={`launch-${aggregate.key}`}
                    label={`${aggregate.key} start`}
                    value={`${(aggregate.lastMs / 1000).toFixed(1)}s`}
                    detail={`${aggregate.count} run${aggregate.count === 1 ? "" : "s"} · min ${formatMs(aggregate.minMs)} · max ${formatMs(aggregate.maxMs)}`}
                  />
                ),
              )
            )}
            <MetricTile
              label="Health pass"
              value={snapshot.healthPass ? formatMs(snapshot.healthPass.lastMs) : "-"}
              detail={snapshot.healthPass ? `${snapshot.healthPass.count} passes` : "monitor idle"}
            />
          </div>
          {snapshot.operations.length > 0 ? (
            <Card data-testid="operation-latency">
              <CardBody className="py-3.5">
                <p className="mb-2 text-xs font-semibold uppercase tracking-wide text-faint">
                  Automation latency
                </p>
                <ul className="space-y-1">
                  {snapshot.operations.map((aggregate) => (
                    <li
                      key={`op-${aggregate.key}`}
                      className="flex items-center justify-between text-xs"
                    >
                      <span className="font-mono text-muted">{aggregate.key}</span>
                      <span className="text-text">
                        last {formatMs(aggregate.lastMs)} · max {formatMs(aggregate.maxMs)} ·{" "}
                        {aggregate.count} call{aggregate.count === 1 ? "" : "s"}
                      </span>
                    </li>
                  ))}
                </ul>
              </CardBody>
            </Card>
          ) : null}
          <SecurityReadout snapshot={snapshot} />
          <AgentsReadout snapshot={snapshot} />
        </>
      )}
    </section>
  );
}

/**
 * Agent-execution counters (Stage 20). Counts and token sums only — never
 * goals, identifiers, or page content. Zero rows mean no agent has run yet.
 */
function AgentsReadout({ snapshot }: { snapshot: MetricsSnapshot }) {
  const { agents } = snapshot;
  const finished =
    agents.completed +
    agents.partialSuccess +
    agents.failed +
    agents.cancelled +
    agents.timedOut +
    agents.limitReached;
  if (agents.started === 0) {
    return (
      <Card data-testid="agents-counters">
        <CardBody className="py-3.5">
          <p className="mb-2 text-xs font-semibold uppercase tracking-wide text-faint">Agents</p>
          <p className="text-xs text-muted">No agent executions this session.</p>
        </CardBody>
      </Card>
    );
  }
  return (
    <Card data-testid="agents-counters">
      <CardBody className="py-3.5">
        <p className="mb-2 text-xs font-semibold uppercase tracking-wide text-faint">Agents</p>
        <ul className="space-y-1 text-xs">
          <li className="flex items-center justify-between" data-testid="agent-runs">
            <span className="text-muted">Executions (finished / started)</span>
            <span className="text-text">
              {finished} / {agents.started}
            </span>
          </li>
          <li className="flex items-center justify-between" data-testid="agent-outcomes">
            <span className="text-muted">Completed · partial · failed</span>
            <span className="text-text">
              {agents.completed} · {agents.partialSuccess} · {agents.failed}
            </span>
          </li>
          <li className="flex items-center justify-between" data-testid="agent-stopped">
            <span className="text-muted">Cancelled · timed out · limit reached</span>
            <span className="text-text">
              {agents.cancelled} · {agents.timedOut} · {agents.limitReached}
            </span>
          </li>
          <li className="flex items-center justify-between" data-testid="agent-work">
            <span className="text-muted">Model calls · tool calls · retries</span>
            <span className="text-text">
              {agents.modelCalls} · {agents.toolCalls} · {agents.retries}
            </span>
          </li>
          {(agents.approvalsRequested > 0 || agents.pauses > 0 || agents.emergencyStops > 0) && (
            <li className="flex items-center justify-between" data-testid="agent-approvals">
              <span className="text-muted">Approvals asked · granted · denied</span>
              <span className="text-text">
                {agents.approvalsRequested} · {agents.approvalsGranted} · {agents.approvalsDenied}
              </span>
            </li>
          )}
        </ul>
        <p className="mt-2 text-[11px] text-faint">
          Counted locally; page content and prompts are never recorded.
        </p>
      </CardBody>
    </Card>
  );
}

/**
 * Authorization-enforcement counters (Stage 16). Counts only — no identifiers
 * or token material is ever recorded. Zero everywhere is the healthy state;
 * growth means something is being refused, which deserves attention.
 */
function SecurityReadout({ snapshot }: { snapshot: MetricsSnapshot }) {
  const { security } = snapshot;
  const total =
    security.mcpAuthFailures + security.gatewayAuthFailures + security.permissionDenials;
  return (
    <Card data-testid="security-counters">
      <CardBody className="py-3.5">
        <p className="mb-2 text-xs font-semibold uppercase tracking-wide text-faint">Security</p>
        <ul className="space-y-1 text-xs">
          <li className="flex items-center justify-between" data-testid="security-mcp-auth">
            <span className="text-muted">AI access — rejected connections</span>
            <span
              className={security.mcpAuthFailures > 0 ? "text-warning font-medium" : "text-text"}
            >
              {security.mcpAuthFailures}
            </span>
          </li>
          <li className="flex items-center justify-between" data-testid="security-gateway-auth">
            <span className="text-muted">Developer access — rejected connections</span>
            <span
              className={
                security.gatewayAuthFailures > 0 ? "text-warning font-medium" : "text-text"
              }
            >
              {security.gatewayAuthFailures}
            </span>
          </li>
          <li className="flex items-center justify-between" data-testid="security-denials">
            <span className="text-muted">Permission denials</span>
            <span
              className={security.permissionDenials > 0 ? "text-warning font-medium" : "text-text"}
            >
              {security.permissionDenials}
            </span>
          </li>
        </ul>
        <p className="mt-2 text-[11px] text-faint">
          {total === 0
            ? "No rejected access attempts this session."
            : "Refused attempts are counted locally and never leave this machine."}
        </p>
      </CardBody>
    </Card>
  );
}

function formatMs(ms: number): string {
  return ms >= 1000 ? `${(ms / 1000).toFixed(1)}s` : `${ms}ms`;
}

function MetricTile({ label, value, detail }: { label: string; value: string; detail: string }) {
  return (
    <Card data-testid={`metric-${label.replace(/\s+/g, "-").toLowerCase()}`}>
      <CardBody className="py-3.5">
        <p className="text-xs font-semibold uppercase tracking-wide text-faint">{label}</p>
        <p className="mt-1 text-lg font-semibold text-text">{value}</p>
        <p className="text-xs text-muted">{detail}</p>
      </CardBody>
    </Card>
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
    <div className="mt-2 flex items-center gap-2 text-xs">
      {status ? (
        <p className="text-muted" data-testid="endpoint-info">
          <CheckCircle2 size={12} aria-hidden="true" className="mr-1 inline text-success" />
          {protocol} {status.version}
          {pages > 0 ? ` · ${pages} context${pages === 1 ? "" : "s"}` : ""}
        </p>
      ) : error ? (
        <p className="text-danger-strong dark:text-danger" role="alert">
          {protocol} probe failed: {error}
        </p>
      ) : (
        <p className="text-faint">{protocol} not probed</p>
      )}
      <button
        type="button"
        disabled={probing}
        onClick={() => void probe()}
        className="font-medium text-brand-600 underline-offset-2 hover:underline disabled:cursor-not-allowed disabled:opacity-50 dark:text-brand-300 focus-visible:outline-2 focus-visible:outline-brand-500"
      >
        {probing ? "Probing..." : `Probe ${protocol}`}
      </button>
    </div>
  );
}

/**
 * Raw protocol connection details, disclosed only when the user enabled the
 * developer-access toggle (Settings → Developer access). Honest framing per
 * ADR-012: this is a disclosure of what already exists at loopback level.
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
      className="mt-2 flex max-w-full flex-wrap items-center gap-2 rounded-lg border border-warning/40 bg-warning/10 px-2 py-1.5 text-xs text-warning-strong dark:text-warning"
      data-testid="dev-access-hint"
    >
      <TriangleAlert size={12} aria-hidden="true" className="shrink-0" />
      <span className="font-semibold">{endpoint.protocol === "bidi" ? "BiDi" : "CDP"}</span>
      <code className="truncate">{url}</code>
      <button
        type="button"
        onClick={() => void copy()}
        className="inline-flex shrink-0 items-center gap-1 underline focus-visible:outline-2 focus-visible:outline-brand-500"
      >
        <Copy size={11} aria-hidden="true" />
        {copied ? "Copied!" : "Copy"}
      </button>
      <span>bypasses Keres permissions</span>
    </div>
  );
}
