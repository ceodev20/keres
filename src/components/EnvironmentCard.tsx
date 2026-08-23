import { useEffect, useState } from "react";

import { useEnvironmentStore } from "../stores/environmentStore";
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
    parts.push(`Requires a patched runtime: ${unsupported.map((check) => check.name).join(", ")}`);
  }
  if (warnings.length > 0) {
    parts.push(`Warnings: ${warnings.map((check) => check.name).join(", ")}`);
  }
  const behavior = audit.checks.find((check) => check.name === "behavior");
  if (behavior && behavior.detail) {
    parts.push(`behavior: ${behavior.detail}`);
  }
  return parts.join(" · ");
}

function EnvironmentSummary({ environment }: { environment: EnvironmentDescriptor }) {
  return (
    <dl className="grid grid-cols-2 gap-x-4 gap-y-1 text-xs text-slate-600 sm:grid-cols-3">
      <div>
        <dt className="text-slate-400">Browser identity</dt>
        <dd>
          {environment.browser.family} {environment.browser.version}
        </dd>
      </div>
      <div>
        <dt className="text-slate-400">System</dt>
        <dd>
          {environment.os.platform} · {environment.os.architecture}
        </dd>
      </div>
      <div>
        <dt className="text-slate-400">Screen</dt>
        <dd>
          {environment.display.width}×{environment.display.height} @
          {environment.display.devicePixelRatio}
        </dd>
      </div>
      <div>
        <dt className="text-slate-400">Locale</dt>
        <dd>{environment.locale.language}</dd>
      </div>
      <div>
        <dt className="text-slate-400">Timezone</dt>
        <dd>{environment.timezone}</dd>
      </div>
      <div>
        <dt className="text-slate-400">Canvas</dt>
        <dd>{CANVAS_LABELS[environment.canvas]}</dd>
      </div>
    </dl>
  );
}

export function EnvironmentCard({ profileId }: { profileId: string }) {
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
      className="mt-4 border-t border-slate-200 pt-4"
      data-testid="environment-card"
      aria-label="Browser environment"
    >
      <div className="flex items-center justify-between gap-3">
        <h3 className="text-sm font-semibold text-slate-700">Browser environment</h3>
        {environment ? (
          <button
            type="button"
            disabled={busy}
            onClick={() => setConfirming((value) => !value)}
            className="rounded-md border border-slate-300 px-3 py-1 text-xs font-medium text-slate-700 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50"
            data-testid="environment-regenerate"
          >
            {busy ? "Regenerating..." : "Regenerate"}
          </button>
        ) : null}
      </div>

      {missing ? (
        <p className="mt-2 text-xs text-slate-500" data-testid="environment-missing">
          No environment yet — launching this profile creates one.
        </p>
      ) : null}

      {environment ? (
        <>
          <div className="mt-2">
            <EnvironmentSummary environment={environment} />
          </div>
          <p
            className={`mt-2 text-xs ${
              audit && audit.checks.some((check) => check.status === "unsupported")
                ? "text-amber-700"
                : "text-slate-500"
            }`}
            data-testid="environment-audit"
          >
            {auditSummary(audit)}
          </p>
        </>
      ) : null}

      {confirming && environment ? (
        <div
          className="mt-3 rounded-md border border-amber-200 bg-amber-50 px-3 py-2"
          data-testid="environment-regenerate-confirm"
        >
          <p className="text-xs text-amber-800">
            Regenerating replaces this profile's browser identity with a new one.
          </p>
          <div className="mt-2 flex items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleRegenerate()}
              className="rounded-md bg-amber-600 px-3 py-1 text-xs font-medium text-white hover:bg-amber-700 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {busy ? "Regenerating..." : "Regenerate identity"}
            </button>
            <button
              type="button"
              onClick={() => setConfirming(false)}
              className="rounded-md border border-slate-300 px-3 py-1 text-xs font-medium text-slate-700 hover:bg-slate-50"
            >
              Cancel
            </button>
          </div>
        </div>
      ) : null}

      {error ? (
        <div className="mt-2 flex items-center justify-between rounded-md border border-red-200 bg-red-50 px-3 py-2">
          <p className="text-xs text-red-700" role="alert" data-testid="environment-error">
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
