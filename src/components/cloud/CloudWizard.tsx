import { useState } from "react";
import {
  ArrowLeft,
  Check,
  Clock,
  CloudCog,
  Loader2,
  Server,
  Smartphone,
  Zap,
} from "lucide-react";

import { CLOUD_PACKS, PLAN_CLOUD_FILES_GB, formatCredits, hoursForCredits } from "../../lib/cloudPacks";
import type {
  CloudConnectionMode,
  CloudEnrollResult,
  CloudLocation,
  CloudPack,
} from "../../types";
import { Badge, Button, Card, CardBody, CardHeader } from "../ui";

export type CloudPurpose = "on_demand" | "always_on";
export type CloudWizardStage =
  | "choosePurpose"
  | "chooseRunner"
  | "configure"
  | "review"
  | "byoConnect";

export interface CloudWizardProps {
  stage: CloudWizardStage;
  purpose: CloudPurpose;
  onPurpose: (purpose: CloudPurpose) => void;
  onStage: (stage: CloudWizardStage) => void;
  planSku: string;
  planCredits: number;
  cloudPack: CloudPack;
  onCloudPack: (pack: CloudPack) => void;
  cloudLocation: string;
  onCloudLocation: (location: string) => void;
  cloudLocations: CloudLocation[];
  connectionMode: CloudConnectionMode;
  onConnectionMode: (mode: CloudConnectionMode) => void;
  pendingAction: string | null;
  enroll: CloudEnrollResult | null;
  onEnable: () => void;
  onEnroll: () => void;
}

function locationText(location: CloudLocation | undefined, fallback: string): string {
  if (!location) return fallback.toUpperCase();
  return `${location.country ? `${location.country} - ` : ""}${location.name}`;
}

export function CloudWizard({
  stage,
  purpose,
  onPurpose,
  onStage,
  planSku,
  planCredits,
  cloudPack,
  onCloudPack,
  cloudLocation,
  onCloudLocation,
  cloudLocations,
  connectionMode,
  onConnectionMode,
  pendingAction,
  enroll,
  onEnable,
  onEnroll,
}: CloudWizardProps) {
  const [publicUrl, setPublicUrl] = useState("");
  const publicUrlSuffix = (() => {
    const value = publicUrl.trim();
    if (!value) return "";
    if (!/^https:\/\/[^\s]+$/i.test(value) || /\s/.test(value)) return "";
    return ` --public-url ${value}`;
  })();
  const selectedLocation = cloudLocations.find((entry) => entry.code === cloudLocation);
  const selectedPack = CLOUD_PACKS.find((pack) => pack.key === cloudPack) ?? CLOUD_PACKS[1]!;
  const hours =
    planCredits > 0 ? hoursForCredits(planCredits, selectedPack.creditsPerHour).toFixed(1) : null;
  const alwaysOnIncluded = planSku === "plan_pro";
  const step = stage === "choosePurpose" ? 1 : stage === "chooseRunner" ? 2 : 3;

  return (
    <Card data-testid="cloud-wizard">
      <CardHeader
        title={
          stage === "choosePurpose"
            ? "Set up Keres Cloud"
            : stage === "chooseRunner"
              ? "Choose where it runs"
              : stage === "byoConnect"
                ? "Connect your server"
                : stage === "review"
                  ? "Review your runner"
                  : "Configure your runner"
        }
        description={`Step ${step} of 3${purpose === "always_on" ? " - Always-On" : " - On-demand"}`}
      />
      <CardBody className="space-y-4">
        {stage === "choosePurpose" ? (
          <>
            <p className="text-sm text-muted">
              How should this workspace runner behave? You can change or remove it later.
            </p>
            <div className="grid gap-3 sm:grid-cols-2">
              <button
                type="button"
                onClick={() => {
                  onPurpose("on_demand");
                  onStage("chooseRunner");
                }}
                data-testid="cloud-purpose-on_demand"
                className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500 hover:bg-brand-500/5"
              >
                <div className="flex items-center gap-2">
                  <span className="flex h-8 w-8 items-center justify-center rounded-xl bg-surface2 text-brand-500">
                    <Clock size={16} aria-hidden="true" />
                  </span>
                  <span className="text-sm font-semibold text-text">On-demand</span>
                </div>
                <p className="mt-2 text-xs text-muted">
                  Runs scheduled tasks and apps. Sleeps between runs so credits last longer.
                </p>
                <ul className="mt-3 space-y-1.5 text-xs text-muted">
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> Wakes
                    automatically when work is due
                  </li>
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> No monthly
                    add-on
                  </li>
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> Uses your plan
                    credits and top-ups
                  </li>
                </ul>
                <span className="mt-4 inline-block text-xs font-semibold text-brand-500">
                  Choose On-demand
                </span>
              </button>
              <button
                type="button"
                onClick={() => {
                  onPurpose("always_on");
                  onStage("chooseRunner");
                }}
                data-testid="cloud-purpose-always_on"
                className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500 hover:bg-brand-500/5"
              >
                <div className="flex items-center gap-2">
                  <span className="flex h-8 w-8 items-center justify-center rounded-xl bg-surface2 text-brand-500">
                    <Zap size={16} aria-hidden="true" />
                  </span>
                  <span className="text-sm font-semibold text-text">Always-On</span>
                  <Badge tone="neutral">24/7</Badge>
                </div>
                <p className="mt-2 text-xs text-muted">
                  Keeps live watches checking while this computer sleeps.
                </p>
                <ul className="mt-3 space-y-1.5 text-xs text-muted">
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> Watches keep
                    running around the clock
                  </li>
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> $19/mo per
                    workspace - one included on Pro
                  </li>
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> Or bring your
                    own server for free
                  </li>
                </ul>
                <span className="mt-4 inline-block text-xs font-semibold text-brand-500">
                  Choose Always-On
                </span>
              </button>
            </div>
          </>
        ) : null}

        {stage === "chooseRunner" ? (
          <>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-sm text-muted">Where should the runner live?</p>
              <Badge tone="neutral">
                {purpose === "always_on" ? "Always-On" : "On-demand"}
              </Badge>
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              <button
                type="button"
                onClick={() => {
                  onStage("configure");
                }}
                data-testid="cloud-runner-managed"
                className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500 hover:bg-brand-500/5"
              >
                <div className="flex items-center gap-2">
                  <span className="flex h-8 w-8 items-center justify-center rounded-xl bg-surface2 text-brand-500">
                    <CloudCog size={16} aria-hidden="true" />
                  </span>
                  <span className="text-sm font-semibold text-text">Keres-managed</span>
                </div>
                <p className="mt-2 text-xs text-muted">
                  Nothing to install. Keres creates and manages a private runner for this
                  workspace.
                </p>
                <ul className="mt-3 space-y-1.5 text-xs text-muted">
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> Uses plan
                    credits for compute
                  </li>
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" />{" "}
                    {purpose === "always_on"
                      ? alwaysOnIncluded
                        ? "Always-On included on Pro"
                        : "Always-On is $19/mo per workspace"
                      : "Wakes only when work is due"}
                  </li>
                </ul>
                <span className="mt-4 inline-block text-xs font-semibold text-brand-500">
                  Choose Keres-managed
                </span>
              </button>
              <button
                type="button"
                onClick={() => {
                  onStage("byoConnect");
                }}
                data-testid="cloud-runner-byo"
                className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500 hover:bg-brand-500/5"
              >
                <div className="flex items-center gap-2">
                  <span className="flex h-8 w-8 items-center justify-center rounded-xl bg-surface2 text-brand-500">
                    <Server size={16} aria-hidden="true" />
                  </span>
                  <span className="text-sm font-semibold text-text">My own server</span>
                  <Badge tone="neutral">Free</Badge>
                </div>
                <p className="mt-2 text-xs text-muted">
                  Use a machine you already pay for. Keres installs the runner with one command.
                </p>
                <ul className="mt-3 space-y-1.5 text-xs text-muted">
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> Free on Plus
                    and Pro - you only pay your VPS provider
                  </li>
                  <li className="flex items-center gap-1.5">
                    <Check size={12} className="text-success" aria-hidden="true" /> Docker
                    installed automatically if needed
                  </li>
                </ul>
                <span className="mt-4 inline-block text-xs font-semibold text-brand-500">
                  Choose my own server
                </span>
              </button>
            </div>
            <div>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => onStage("choosePurpose")}
                data-testid="cloud-wizard-back"
              >
                <ArrowLeft size={13} aria-hidden="true" /> Back
              </Button>
            </div>
          </>
        ) : null}

        {stage === "configure" ? (
          <>
            <div className="space-y-3">
              <div>
                <label
                  className="mb-1 block text-xs font-medium text-muted"
                  htmlFor="cloud-location"
                >
                  Location
                </label>
                <select
                  id="cloud-location"
                  value={cloudLocation}
                  onChange={(event) => onCloudLocation(event.target.value)}
                  className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text focus:outline-none focus:ring-2 focus:ring-brand-500"
                >
                  {cloudLocations.length === 0 ? (
                    <option value="fra">Germany - Frankfurt</option>
                  ) : null}
                  {cloudLocations.map((entry) => (
                    <option key={entry.code} value={entry.code}>
                      {entry.country ? `${entry.country} - ` : ""}
                      {entry.name}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <p className="mb-1 text-xs font-medium text-muted">Connection</p>
                <div className="grid gap-2 sm:grid-cols-2">
                  <button
                    type="button"
                    onClick={() => onConnectionMode("automatic")}
                    data-testid="cloud-connection-automatic"
                    className={`rounded-xl border px-3 py-2 text-left text-xs transition-colors ${
                      connectionMode === "automatic"
                        ? "border-brand-500 bg-brand-500/10"
                        : "border-line bg-surface hover:bg-surface2"
                    }`}
                  >
                    <span className="font-semibold text-text">Automatic</span>
                    <span className="mt-0.5 block text-muted">Free. Your IP may change.</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => onConnectionMode("fixed")}
                    data-testid="cloud-connection-fixed"
                    className={`rounded-xl border px-3 py-2 text-left text-xs transition-colors ${
                      connectionMode === "fixed"
                        ? "border-brand-500 bg-brand-500/10"
                        : "border-line bg-surface hover:bg-surface2"
                    }`}
                  >
                    <span className="font-semibold text-text">Fixed IP</span>
                    <span className="mt-0.5 block text-muted">Keep the same IP. Uses credits.</span>
                  </button>
                </div>
              </div>
              <div>
                <p className="mb-1 text-xs font-medium text-muted">Machine size</p>
                <div className="grid gap-2 sm:grid-cols-3">
                  {CLOUD_PACKS.map((pack) => {
                    const packHours =
                      planCredits > 0
                        ? hoursForCredits(planCredits, pack.creditsPerHour).toFixed(1)
                        : null;
                    return (
                      <button
                        key={pack.key}
                        type="button"
                        onClick={() => onCloudPack(pack.key)}
                        data-testid={`cloud-pack-${pack.key}`}
                        className={`rounded-xl border px-3 py-2.5 text-left text-xs transition-colors ${
                          cloudPack === pack.key
                            ? "border-brand-500 bg-brand-500/10"
                            : "border-line bg-surface hover:bg-surface2"
                        }`}
                      >
                        <span className="font-semibold text-text">{pack.label}</span>
                        <span className="mt-0.5 block text-muted">{pack.machine}</span>
                        <span className="mt-0.5 block text-faint">{pack.bestFor}</span>
                        <span className="mt-1.5 block font-medium text-text">
                          ~{formatCredits(pack.creditsPerHour)} credits/hour
                        </span>
                        <span className="mt-0.5 block text-muted">
                          {packHours ? `~${packHours} h on ${formatCredits(planCredits)} credits` : "Uses your plan credits"}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>
              <p className="text-[11px] leading-relaxed text-faint">
                {locationText(selectedLocation, cloudLocation)}. Fixed IP is private to this
                workspace and can take a moment to allocate. Cloud storage is persistent in R2:{" "}
                {PLAN_CLOUD_FILES_GB} GB included and unchanged by machine size.
              </p>
              {purpose === "always_on" ? (
                <p className="rounded-xl border border-brand-500/25 bg-brand-500/5 px-3 py-2 text-xs text-muted">
                  {alwaysOnIncluded
                    ? "Your Pro plan includes one Always-On workspace. Extra Always-On workspaces are $19/mo each."
                    : "Always-On is $19/mo per workspace. You will only be asked to pay if this workspace does not already have one."}
                </p>
              ) : null}
            </div>
            <div className="flex flex-wrap gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => onStage("chooseRunner")}
                data-testid="cloud-wizard-back"
              >
                <ArrowLeft size={13} aria-hidden="true" /> Back
              </Button>
              <Button
                size="sm"
                onClick={() => onStage("review")}
                data-testid="cloud-review"
              >
                Continue
              </Button>
            </div>
          </>
        ) : null}

        {stage === "review" ? (
          <>
            <dl className="grid gap-x-6 gap-y-3 rounded-xl border border-line bg-surface2/40 px-4 py-3 text-sm sm:grid-cols-2">
              <div>
                <dt className="text-xs text-muted">Purpose</dt>
                <dd className="font-medium text-text">
                  {purpose === "always_on" ? "Always-On (24/7)" : "On-demand"}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted">Runner</dt>
                <dd className="font-medium text-text">Keres-managed</dd>
              </div>
              <div>
                <dt className="text-xs text-muted">Location</dt>
                <dd className="font-medium text-text">
                  {locationText(selectedLocation, cloudLocation)}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted">Connection</dt>
                <dd className="font-medium text-text">
                  {connectionMode === "fixed" ? "Fixed IP (uses credits)" : "Automatic"}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted">Machine size</dt>
                <dd className="font-medium text-text">
                  {selectedPack.label} - {selectedPack.machine}
                </dd>
              </div>
              <div>
                <dt className="text-xs text-muted">Credit rate</dt>
                <dd className="font-medium text-text">
                  ~{formatCredits(selectedPack.creditsPerHour)} credits / hour
                  {hours ? ` - ~${hours} h on ${formatCredits(planCredits)} credits` : ""}
                </dd>
              </div>
              {purpose === "always_on" ? (
                <div>
                  <dt className="text-xs text-muted">Always-On workspace</dt>
                  <dd className="font-medium text-text">
                    {alwaysOnIncluded ? "Included on Pro" : "$19/mo per workspace if needed"}
                  </dd>
                </div>
              ) : null}
              <div>
                <dt className="text-xs text-muted">Persistent cloud storage</dt>
                <dd className="font-medium text-text">{PLAN_CLOUD_FILES_GB} GB included</dd>
              </div>
            </dl>
            <p className="text-xs text-muted">
              {purpose === "always_on"
                ? "The runner stays awake for live watches. Keres Remote alerts still arrive on your phone."
                : "The runner wakes automatically when a scheduled task or cloud app needs it, then sleeps again."}
            </p>
            <div className="flex flex-wrap gap-2">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => onStage("configure")}
                data-testid="cloud-wizard-back"
              >
                <ArrowLeft size={13} aria-hidden="true" /> Back
              </Button>
              <Button
                size="sm"
                onClick={onEnable}
                disabled={pendingAction === "enable"}
                data-testid="cloud-enable-submit"
              >
                {pendingAction === "enable" ? (
                  <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
                ) : (
                  <CloudCog className="h-4 w-4" aria-hidden="true" />
                )}
                {pendingAction === "enable"
                  ? "Starting..."
                  : purpose === "always_on"
                    ? "Start Always-On"
                    : "Turn on Cloud"}
              </Button>
            </div>
          </>
        ) : null}

        {stage === "byoConnect" ? (
          <>
            <p className="text-sm text-muted">
              Run this command once on your {purpose === "always_on" ? "always-on" : "own"} machine.
              Keres installs Docker if needed, pulls the signed runner, and starts it on boot. The
              token is the runner credential; keep it private.
            </p>
            {enroll ? (
              <>
                <pre
                  className="overflow-x-auto rounded-lg bg-surface2 p-3 text-xs text-text"
                  data-testid="cloud-enroll-command"
                >
                  {enroll.runCommand}
                  {publicUrlSuffix}
                </pre>
                <label className="field">
                  <span>Browser address (optional, HTTPS)</span>
                  <input
                    className="input"
                    value={publicUrl}
                    onChange={(event) => setPublicUrl(event.target.value)}
                    placeholder="https://browser.example.com"
                    data-testid="cloud-enroll-public-url"
                  />
                </label>
                <p className="text-xs text-muted">
                  Add a public HTTPS address that reaches this server to open the cloud browser on
                  it. The command above updates as you type. Run it once, then press Refresh here
                  when the server checks in.
                </p>
                <div className="flex flex-wrap gap-2">
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => onStage("chooseRunner")}
                    data-testid="cloud-wizard-back"
                  >
                    <ArrowLeft size={13} aria-hidden="true" /> Back
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={onEnroll}
                    disabled={pendingAction === "enroll"}
                    data-testid="cloud-enroll-generate"
                  >
                    {pendingAction === "enroll" ? (
                      <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
                    ) : null}
                    Generate a new command
                  </Button>
                </div>
              </>
            ) : (
              <>
                <div className="rounded-xl border border-line bg-surface2/40 px-3 py-2 text-xs text-muted">
                  <p className="flex items-center gap-1.5 font-medium text-text">
                    <Smartphone size={13} aria-hidden="true" /> Workspace profiles will sync to
                    this runner
                  </p>
                  <p className="mt-1">
                    Your own server is free on Plus and Pro. You only pay your VPS provider.
                  </p>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => onStage("chooseRunner")}
                    data-testid="cloud-wizard-back"
                  >
                    <ArrowLeft size={13} aria-hidden="true" /> Back
                  </Button>
                  <Button
                    size="sm"
                    onClick={onEnroll}
                    disabled={pendingAction === "enroll"}
                    data-testid="cloud-enroll-generate"
                  >
                    {pendingAction === "enroll" ? (
                      <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" />
                    ) : (
                      <Server className="h-4 w-4" aria-hidden="true" />
                    )}
                    {pendingAction === "enroll" ? "Generating..." : "Generate connection command"}
                  </Button>
                </div>
              </>
            )}
          </>
        ) : null}
      </CardBody>
    </Card>
  );
}
