import { useEffect, useRef, useState, type ReactNode } from "react";
import { Link } from "react-router-dom";
import {
  CheckCircle2,
  Download,
  Globe,
  Loader2,
  Pause,
  Play,
  RefreshCw,
  TerminalSquare,
  TriangleAlert,
} from "lucide-react";

import { Badge, Button, Card, CardBody, CardHeader, SectionHeader, toast } from "../components/ui";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { BROWSER_CHOICES, RUNTIME_ENGINE_LABELS } from "../lib/engines";
import { useEngineStore } from "../stores/engineStore";
import type { Engine, EngineInstallProgress } from "../types";

const ENGINES: Engine[] = ["chromium", "gecko", "camoufox"];

function choiceFor(engine: Engine) {
  return BROWSER_CHOICES.find((choice) => choice.id === engine);
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 MB";
  const mb = bytes / (1024 * 1024);
  if (mb < 1) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  const whole = Math.round(mb);
  if (mb < 100) return Math.abs(mb - whole) < 0.05 ? `${whole} MB` : `${mb.toFixed(1)} MB`;
  return `${whole} MB`;
}

function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "";
  if (seconds < 60) return `about ${Math.ceil(seconds)}s left`;
  const minutes = Math.ceil(seconds / 60);
  return `about ${minutes} min left`;
}

function InstallProgressPanel({
  progress,
  error,
  pausing,
  onPause,
  onResume,
}: {
  progress: EngineInstallProgress;
  error?: string;
  pausing: boolean;
  onPause: () => void;
  onResume: () => void;
}) {
  const [now, setNow] = useState(Date.now());
  const started = useRef<{ at: number; bytes: number } | null>(null);
  const paused = progress.stage === "paused";

  useEffect(() => {
    started.current = { at: Date.now(), bytes: progress.resumedFromBytes };
  }, [progress.engine, progress.resumedFromBytes, paused]);

  useEffect(() => {
    if (paused || error || progress.stage === "installed") return;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [paused, error, progress.stage]);

  const total = progress.totalBytes ?? 0;
  const percent = total > 0 ? Math.min(100, (progress.downloadedBytes / total) * 100) : null;
  const elapsed = started.current ? Math.max(0, (now - started.current.at) / 1000) : 0;
  const moved = started.current ? Math.max(0, progress.downloadedBytes - started.current.bytes) : 0;
  const speed = elapsed > 1 ? moved / elapsed : 0;
  const eta =
    speed > 0 && total > progress.downloadedBytes ? (total - progress.downloadedBytes) / speed : 0;
  const slow = !paused && !error && elapsed >= 8 && speed > 0 && speed < 200 * 1024;
  const canPause = progress.stage === "downloading" && !pausing && !error && !paused;

  return (
    <div
      className="space-y-2 rounded-xl border border-line bg-surface2/60 p-3"
      data-testid={`browser-progress-${progress.engine}`}
    >
      <div className="flex items-center justify-between gap-2 text-xs">
        <span className="flex items-center gap-1.5 font-medium text-text">
          {paused ? <Pause size={12} /> : <Loader2 size={12} className="animate-spin" />}
          {error ? "Download interrupted" : paused ? "Download paused" : progress.message}
        </span>
        {percent != null ? <span className="text-muted">{Math.round(percent)}%</span> : null}
      </div>
      <div
        className="h-1.5 w-full overflow-hidden rounded-full bg-surface"
        role="progressbar"
        aria-valuenow={percent ?? undefined}
      >
        <div
          className={`h-full rounded-full transition-[width] duration-300 ${paused ? "bg-warning" : "bg-brand-gradient"}`}
          style={{ width: percent == null ? "35%" : `${Math.max(2, percent)}%` }}
        />
      </div>
      <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 text-[11px] text-muted">
        <span>
          {formatBytes(progress.downloadedBytes)}
          {total > 0 ? ` of ${formatBytes(total)}` : " downloaded"}
          {speed > 0 && !paused ? ` ? ${formatBytes(speed)}/s` : ""}
          {eta > 0 && !paused ? ` ? ${formatDuration(eta)}` : ""}
        </span>
        {progress.resumedFromBytes > 0 ? (
          <span className="text-brand-600 dark:text-brand-300">
            Resumed from {formatBytes(progress.resumedFromBytes)}
          </span>
        ) : null}
      </div>
      {error ? (
        <p className="text-xs text-danger">{error}</p>
      ) : (
        <p className="text-[11px] text-faint">
          {paused
            ? "The partial download is saved. Resume whenever you are ready."
            : progress.stage === "downloading"
              ? "Keep Keres open. You can keep using the app while this downloads."
              : "Finishing up. This part is quick."}
        </p>
      )}
      {slow ? (
        <p className="flex items-start gap-1.5 text-[11px] text-warning-strong">
          <TriangleAlert size={12} className="mt-0.5 shrink-0" />
          Your connection is slow. Keres will keep trying; a retry resumes where this one stops.
        </p>
      ) : null}
      <div className="flex flex-wrap gap-2">
        {canPause ? (
          <Button
            size="sm"
            variant="secondary"
            disabled={pausing}
            onClick={onPause}
            data-testid={`browser-pause-${progress.engine}`}
          >
            <Pause size={12} /> {pausing ? "Pausing?" : "Pause"}
          </Button>
        ) : null}
        {paused ? (
          <Button size="sm" onClick={onResume} data-testid={`browser-resume-${progress.engine}`}>
            <Play size={12} /> Resume
          </Button>
        ) : null}
        {error ? (
          <Button size="sm" onClick={onResume} data-testid={`browser-retry-${progress.engine}`}>
            <RefreshCw size={12} /> Try again
          </Button>
        ) : null}
      </div>
    </div>
  );
}

export function Browsers() {
  const descriptors = useEngineStore((state) => state.descriptors);
  const loading = useEngineStore((state) => state.loading);
  const installing = useEngineStore((state) => state.installing);
  const installProgress = useEngineStore((state) => state.installProgress);
  const installErrors = useEngineStore((state) => state.installErrors);
  const pausing = useEngineStore((state) => state.pausing);
  const error = useEngineStore((state) => state.error);
  const updates = useEngineStore((state) => state.updates);
  const updatesChecked = useEngineStore((state) => state.updatesChecked);
  const checking = useEngineStore((state) => state.checking);
  const loadAll = useEngineStore((state) => state.loadAll);
  const install = useEngineStore((state) => state.install);
  const pauseInstall = useEngineStore((state) => state.pauseInstall);
  const refreshUpdates = useEngineStore((state) => state.refreshUpdates);
  const initEvents = useEngineStore((state) => state.initEvents);
  const checkUpdate = useEngineStore((state) => state.checkUpdate);
  const clearError = useEngineStore((state) => state.clearError);
  const developerMode = useDeveloperMode();

  useEffect(() => {
    void loadAll();
    void initEvents();
  }, [loadAll, initEvents]);

  useEffect(() => {
    if (Object.keys(descriptors).length > 0) void refreshUpdates();
  }, [descriptors, refreshUpdates]);

  const installedCount = ENGINES.filter(
    (engine) => descriptors[engine]?.source !== undefined && descriptors[engine]?.source !== "none",
  ).length;

  async function startInstall(engine: Engine, updating: boolean) {
    const result = await install(engine);
    if (result) {
      toast(
        "success",
        updating
          ? `Updated ${RUNTIME_ENGINE_LABELS[engine]}.`
          : `${RUNTIME_ENGINE_LABELS[engine]} is ready.`,
      );
    }
  }

  return (
    <div className="space-y-5" data-testid="browsers-page">
      <SectionHeader
        title="Browser engines"
        description="Install and update the browser engines your profiles run in. Every profile can use any installed engine."
        actions={
          developerMode ? (
            <Link
              to="/diagnostics"
              className="inline-flex items-center gap-1.5 text-xs font-medium text-brand-600 hover:text-brand-700 dark:text-brand-300"
            >
              <TerminalSquare size={13} aria-hidden="true" />
              Diagnostics
            </Link>
          ) : undefined
        }
      />

      {loading && installedCount === 0 ? (
        <Card>
          <CardBody>
            <p className="text-sm text-muted">Checking which browsers are installed?</p>
            <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-surface2">
              <div className="h-full w-1/3 animate-pulse rounded-full bg-brand-gradient" />
            </div>
          </CardBody>
        </Card>
      ) : null}

      {error ? (
        <Card className="border-danger/40 bg-danger/5" data-testid="browsers-error">
          <CardBody className="flex items-center gap-3 py-3">
            <p className="flex-1 text-sm text-text">{error}</p>
            <Button variant="ghost" size="sm" onClick={clearError}>
              Dismiss
            </Button>
          </CardBody>
        </Card>
      ) : null}

      <div className="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
        {ENGINES.map((engine) => {
          const descriptor = descriptors[engine];
          const choice = choiceFor(engine);
          const available = descriptor?.source !== undefined && descriptor.source !== "none";
          const managed = descriptor?.source === "managed";
          const partial = descriptor?.download ?? null;
          const progress = installProgress[engine];
          const installError = installErrors[engine];
          const update = updates[engine];
          const updateAvailable = update?.updateAvailable === true;
          const isChecking = checking[engine] === true;
          const upToDate = managed && updatesChecked[engine] && Boolean(update) && !updateAvailable;
          const busy = installing === engine;
          const paused = progress?.stage === "paused";
          const showProgress = Boolean(progress && (busy || paused || installError));
          const versionLabel = updateAvailable
            ? `${update.currentVersion} ? ${update.latestVersion}`
            : descriptor?.version
              ? `Version ${descriptor.version}`
              : available
                ? "Ready to use"
                : "Not installed";
          const canPauseAnother = installing !== null && installing !== engine;

          let action: ReactNode;
          if (showProgress && progress) {
            action = null;
          } else if (!available) {
            action = (
              <Button
                size="sm"
                disabled={installing !== null}
                onClick={() => void startInstall(engine, false)}
                data-testid={`browser-install-${engine}`}
              >
                <Download size={13} aria-hidden="true" /> {partial ? "Resume" : "Install"}
              </Button>
            );
          } else if (updateAvailable) {
            action = (
              <Button
                size="sm"
                disabled={canPauseAnother || busy}
                onClick={() => void startInstall(engine, true)}
                data-testid={`browser-update-${engine}`}
              >
                <Download size={13} aria-hidden="true" /> Update
              </Button>
            );
          } else if (managed && isChecking) {
            action = (
              <Button size="sm" variant="secondary" disabled>
                <Loader2 size={13} className="animate-spin" /> Checking?
              </Button>
            );
          } else if (upToDate || (managed && partial)) {
            action =
              partial && !upToDate ? (
                <Button
                  size="sm"
                  disabled={installing !== null}
                  onClick={() => void startInstall(engine, true)}
                  data-testid={`browser-resume-${engine}`}
                >
                  <Play size={13} aria-hidden="true" /> Resume update
                </Button>
              ) : (
                <Button
                  size="sm"
                  variant="secondary"
                  disabled
                  data-testid={`browser-updated-${engine}`}
                >
                  <CheckCircle2 size={13} aria-hidden="true" /> Up to date
                </Button>
              );
          } else if (managed && updatesChecked[engine] && !update) {
            action = (
              <Button
                size="sm"
                variant="secondary"
                disabled={isChecking}
                onClick={() => void checkUpdate(engine)}
                data-testid={`browser-check-update-${engine}`}
              >
                <RefreshCw size={13} aria-hidden="true" />{" "}
                {isChecking ? "Checking?" : "Check again"}
              </Button>
            );
          } else {
            action = (
              <Button
                size="sm"
                variant="secondary"
                disabled
                data-testid={`browser-updated-${engine}`}
              >
                <CheckCircle2 size={13} aria-hidden="true" /> Installed
              </Button>
            );
          }

          return (
            <Card key={engine} data-testid={`browser-card-${engine}`}>
              <CardHeader
                title={
                  <span className="flex items-center gap-2">
                    <Globe size={15} className="text-brand-500" aria-hidden="true" />
                    {RUNTIME_ENGINE_LABELS[engine]}
                    {updateAvailable ? (
                      <Badge tone="warning">Update available</Badge>
                    ) : available ? (
                      <Badge tone="success">
                        <CheckCircle2 size={11} aria-hidden="true" />{" "}
                        {upToDate ? "Up to date" : "Installed"}
                      </Badge>
                    ) : null}
                  </span>
                }
                description={choice?.tagline}
              />
              <CardBody className="space-y-4">
                <p className="text-sm leading-relaxed text-muted">{choice?.description}</p>
                {showProgress && progress ? (
                  <InstallProgressPanel
                    progress={progress}
                    error={installError}
                    pausing={Boolean(pausing[engine])}
                    onPause={() => void pauseInstall(engine)}
                    onResume={() => void startInstall(engine, Boolean(updateAvailable))}
                  />
                ) : (
                  <div className="flex items-center justify-between gap-3">
                    <p className="text-xs text-faint">
                      {versionLabel}
                      {partial && !updateAvailable
                        ? ` ? ${formatBytes(partial.downloadedBytes)} already downloaded`
                        : ""}
                    </p>
                    {action}
                  </div>
                )}
              </CardBody>
            </Card>
          );
        })}
      </div>

      <Card>
        <CardBody className="text-xs leading-relaxed text-muted">
          Browsers download once and are shared by every profile. Profiles stay separate ? cookies,
          logins, and storage never cross between them. Camoufox is part of Pro; installing it on a
          free plan shows the upgrade options.
        </CardBody>
      </Card>
    </div>
  );
}
