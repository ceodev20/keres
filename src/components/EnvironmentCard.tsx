import { useEffect, useState } from "react";

import { useEnvironmentStore } from "../stores/environmentStore";
import { Badge, Button, type BadgeTone } from "./ui";
import type { CanvasPolicy, EnvironmentAudit, EnvironmentDescriptor } from "../types";

const CANVAS_LABELS: Record<CanvasPolicy, string> = {
  native: "Native canvas",
  seededNoise: "Seeded noise",
  disabled: "Disabled canvas",
};

function auditSummary(audit: EnvironmentAudit | undefined): string {
  if (!audit) return "Audit not available.";
  const unsupported = audit.checks.filter((check) => check.status === "unsupported");
  const warnings = audit.checks.filter((check) => check.status === "warning");
  if (unsupported.length === 0 && warnings.length === 0) {
    return "Consistent with the resolved engine.";
  }
  const parts: string[] = [];
  if (unsupported.length > 0) {
    parts.push(`Needs a hardened runtime: ${unsupported.map((check) => check.name).join(", ")}`);
  }
  if (warnings.length > 0) {
    parts.push(`Warnings: ${warnings.map((check) => check.name).join(", ")}`);
  }
  const behavior = audit.checks.find((check) => check.name === "behavior");
  if (behavior && behavior.detail) {
    parts.push(behavior.detail);
  }
  return parts.join(" · ");
}

function auditTone(audit: EnvironmentAudit | undefined): BadgeTone {
  if (!audit) return "neutral";
  const statuses = audit.checks.map((check) => check.status);
  if (statuses.includes("unsupported")) return "warning";
  if (statuses.includes("warning")) return "warning";
  return "success";
}

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0">
      <dt className="text-[11px] uppercase tracking-wide text-faint">{label}</dt>
      <dd className="mt-0.5 truncate text-xs font-medium text-text">{value}</dd>
    </div>
  );
}

function capitalize(value: string): string {
  return value.length === 0 ? value : value.charAt(0).toUpperCase() + value.slice(1);
}

export function EnvironmentSummary({ environment }: { environment: EnvironmentDescriptor }) {
  const pinned = environment.os.targetOs !== undefined && environment.os.targetOs !== "host";
  return (
    <dl className="grid grid-cols-2 gap-x-4 gap-y-2.5 sm:grid-cols-3">
      <Fact
        label="Browser identity"
        value={`${environment.browser.family} ${environment.browser.version}`}
      />
      <Fact label="System" value={`${environment.os.platform} · ${environment.os.architecture}`} />
      <Fact label="Device" value={capitalize(environment.os.deviceClass)} />
      {pinned && environment.os.targetOs ? (
        <Fact label="Appears as" value={capitalize(environment.os.targetOs)} />
      ) : null}
      <Fact
        label="Screen"
        value={`${environment.display.width}×${environment.display.height} @${environment.display.devicePixelRatio}`}
      />
      <Fact label="Locale" value={environment.locale.language} />
      <Fact label="Timezone" value={environment.timezone} />
      <Fact label="Canvas" value={CANVAS_LABELS[environment.canvas]} />
    </dl>
  );
}

export function EnvironmentCard({
  profileId,
  embedded = false,
}: {
  profileId: string;
  embedded?: boolean;
}) {
  const {
    environments,
    audits,
    loading,
    busyProfileId,
    error,
    loadForProfile,
    auditForProfile,
    regenerate,
    clearError,
  } = useEnvironmentStore();

  const [confirming, setConfirming] = useState(false);

  const environment = environments[profileId];
  const audit = audits[profileId];
  const busy = busyProfileId === profileId;
  const missing = !loading && environment === undefined && error === null;

  useEffect(() => {
    void loadForProfile(profileId);
    void auditForProfile(profileId);
  }, [profileId, loadForProfile, auditForProfile]);

  async function handleRegenerate() {
    const ok = await regenerate(profileId);
    if (ok) setConfirming(false);
  }

  return (
    <section
      className={embedded ? "" : "mt-3 border-t border-line pt-3"}
      data-testid="environment-card"
      aria-label="Browser environment"
    >
      {!embedded ? (
        <div className="flex items-center justify-between gap-3">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-faint">
            Browser environment
          </h3>
        </div>
      ) : null}

      {missing ? (
        <p className="mt-2 text-xs text-muted" data-testid="environment-missing">
          No identity yet — launching this profile creates one automatically.
        </p>
      ) : null}

      {environment ? (
        <>
          <div className="mt-2">
            <EnvironmentSummary environment={environment} />
          </div>
          <div className="mt-3 flex items-start justify-between gap-3 rounded-xl bg-surface2 px-3 py-2.5">
            <div className="min-w-0">
              <Badge tone={auditTone(audit)}>
                {audit
                  ? `Identity ${audit.checks.some((check) => check.status === "unsupported") ? "notes" : "consistent"}`
                  : "Identity audit"}
              </Badge>
              <p
                className="mt-1 text-xs leading-relaxed text-muted"
                data-testid="environment-audit"
              >
                {auditSummary(audit)}
              </p>
            </div>
            {!confirming ? (
              <Button
                variant="ghost"
                size="sm"
                disabled={busy}
                onClick={() => setConfirming(true)}
                data-testid="environment-regenerate"
                className="shrink-0"
              >
                New identity
              </Button>
            ) : null}
          </div>
        </>
      ) : null}

      {confirming && environment ? (
        <div
          className="mt-2 flex flex-wrap items-center gap-2 rounded-xl border border-warning/40 bg-warning/10 px-3 py-2.5"
          data-testid="environment-regenerate-confirm"
        >
          <p className="min-w-0 flex-1 text-xs text-warning-strong dark:text-warning">
            A new random identity replaces this one permanently.
          </p>
          <Button
            variant="danger"
            size="sm"
            disabled={busy}
            onClick={() => void handleRegenerate()}
          >
            {busy ? "Generating..." : "Generate new"}
          </Button>
          <Button variant="ghost" size="sm" onClick={() => setConfirming(false)}>
            Keep
          </Button>
        </div>
      ) : null}

      {error ? (
        <div className="mt-2 flex items-center justify-between rounded-xl border border-danger/40 bg-danger/10 px-3 py-2">
          <p
            className="text-xs text-danger-strong dark:text-danger"
            role="alert"
            data-testid="environment-error"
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
