import { useCallback, useEffect, useState } from "react";
import { Check, Cpu, Loader2 } from "lucide-react";

import { Badge, Button, Card } from "./ui";
import {
  errorText,
  installSidecar,
  sidecarStatus,
  startSidecar,
  stopSidecar,
  type SidecarStatus,
} from "../services/agent";

function sizeLabel(bytes: number): string {
  const gb = bytes / 1_000_000_000;
  if (gb >= 1) return `~${gb.toFixed(1)} GB`;
  return `~${Math.round(bytes / 1_000_000)} MB`;
}

/**
 * The Built-in AI card (ADR-023): one optional download turns Keres into its
 * own AI provider. Size-honest copy; no quality over-promises.
 */
export function BuiltInAiCard() {
  const [status, setStatus] = useState<SidecarStatus | null>(null);
  const [busyTarget, setBusyTarget] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => {
    void sidecarStatus()
      .then(setStatus)
      .catch((err) => setError(errorText(err)));
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  async function install(target: string) {
    setBusyTarget(target);
    setError(null);
    try {
      setStatus(await installSidecar(target));
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusyTarget(null);
    }
  }

  async function toggleRuntime() {
    setBusyTarget("runtime");
    setError(null);
    try {
      if (status?.runtimeState === "ready") {
        await stopSidecar();
        refresh();
      } else {
        await startSidecar();
        refresh();
      }
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusyTarget(null);
    }
  }

  const binaryReady = Boolean(status?.binaryInstalled);
  const anyModel = status?.models.some((model) => model.installed) ?? false;
  const running = status?.runtimeState === "ready";

  return (
    <Card data-testid="builtin-ai-card">
      <div className="space-y-3 px-5 py-4">
        <div className="flex flex-wrap items-center gap-3">
          <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-gradient text-white shadow-glow-sm">
            <Cpu size={16} aria-hidden="true" />
          </span>
          <div className="min-w-0 flex-1">
            <p className="flex items-center gap-2 text-sm font-medium text-text">
              Keres Local
              {binaryReady && anyModel ? (
                <Badge tone="success">ready</Badge>
              ) : (
                <Badge tone="neutral">optional</Badge>
              )}
            </p>
            <p className="mt-0.5 text-xs text-muted">
              A small built-in model for simple offline tasks — no API key. For serious work,
              connect a cloud provider.
            </p>
          </div>
          {binaryReady && anyModel ? (
            <Button
              variant={running ? "ghost" : "primary"}
              size="sm"
              disabled={busyTarget !== null}
              onClick={() => void toggleRuntime()}
              data-testid="sidecar-toggle"
            >
              {busyTarget === "runtime" ? (
                <Loader2 size={12} className="animate-spin" aria-hidden="true" />
              ) : null}
              {running ? "Stop" : "Start"}
            </Button>
          ) : null}
        </div>

        {!binaryReady ? (
          <div className="flex items-center justify-between gap-2 rounded-xl border border-line bg-surface2 px-3 py-2">
            <div className="min-w-0 text-xs text-muted">
              Runtime
              <span className="block text-faint">Runs the model on this machine</span>
            </div>
            <Button
              size="sm"
              disabled={busyTarget !== null}
              onClick={() => void install("binary")}
              data-testid="install-sidecar-binary"
            >
              {busyTarget === "binary" ? (
                <Loader2 size={12} className="animate-spin" aria-hidden="true" />
              ) : null}
              Install (~60 MB)
            </Button>
          </div>
        ) : null}

        {(status?.models ?? []).map((model) => (
          <div
            key={model.id}
            className="flex items-center justify-between gap-2 rounded-xl border border-line bg-surface2 px-3 py-2"
            data-testid={`model-row-${model.id}`}
          >
            <div className="min-w-0 text-xs text-muted">
              {model.label}
              <span className="block text-faint">{sizeLabel(model.sizeBytes)}</span>
            </div>
            {model.installed ? (
              <Badge tone="success" testId={`model-installed-${model.id}`}>
                <Check size={10} aria-hidden="true" /> Installed
              </Badge>
            ) : (
              <Button
                size="sm"
                disabled={busyTarget !== null || !binaryReady}
                onClick={() => void install(`model:${model.id}`)}
                data-testid={`model-install-${model.id}`}
              >
                {busyTarget === `model:${model.id}` ? (
                  <Loader2 size={12} className="animate-spin" aria-hidden="true" />
                ) : null}
                Download
              </Button>
            )}
          </div>
        ))}

        {running ? (
          <p
            className="text-xs text-success-strong dark:text-success"
            role="status"
            data-testid="sidecar-running-note"
          >
            Running on this machine — agents can use “Keres Local” now.
          </p>
        ) : null}
        {error ? <p className="text-xs text-danger-strong dark:text-danger">{error}</p> : null}
      </div>
    </Card>
  );
}
