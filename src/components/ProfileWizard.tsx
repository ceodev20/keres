import { useEffect, useState } from "react";
import { Check } from "lucide-react";

import {
  APPEARANCE_CHOICES,
  BROWSER_CHOICES,
  DEVICE_CHOICES,
  ENGINE_LABELS,
  chromiumBrowserLabel,
} from "../lib/engines";
import { useIsKnownFree } from "../lib/entitlement";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { useUpgradeStore } from "../stores/upgradeStore";
import { useEngineStore } from "../stores/engineStore";
import { useProfileStore } from "../stores/profileStore";
import { Button, Field, Input, Modal, toast } from "./ui";
import type { Engine, PinnedOs, ProfileDevice, ProfileEngine, ProfileEnvironment } from "../types";

type WizardStep = "name" | "browser" | "device" | "system" | "review";

/**
 * Agency-first creation flow (ADR-070):
 *   Name → Browser → Review
 * Device and System are advanced controls, shown only in Developer Mode.
 * The browser choice resolves the environment automatically (Camoufox →
 * Private, otherwise Standard), so there is no separate identity question.
 */
export function ProfileWizard({ open, onClose }: { open: boolean; onClose: () => void }) {
  const create = useProfileStore((state) => state.create);
  const descriptors = useEngineStore((state) => state.descriptors);
  const chromiumCandidates = useEngineStore((state) => state.chromiumCandidates) ?? [];
  const loadEngines = useEngineStore((state) => state.loadAll);
  const developerMode = useDeveloperMode();

  const [step, setStep] = useState(0);
  const [name, setName] = useState("");
  const [engine, setEngine] = useState<ProfileEngine | null>(null);
  const [chromiumBrowser, setChromiumBrowser] = useState("");
  const [device, setDevice] = useState<ProfileDevice>("desktop");
  const [appearance, setAppearance] = useState<PinnedOs>("host");
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const steps: Array<{ id: WizardStep; label: string }> = [
    { id: "name", label: "Name" },
    { id: "browser", label: "Browser" },
    ...(developerMode
      ? [
          { id: "device" as const, label: "Device" },
          { id: "system" as const, label: "System" },
        ]
      : []),
    { id: "review", label: "Review" },
  ];
  const current = steps[Math.min(step, steps.length - 1)]?.id ?? "name";

  // The browser is the only identity decision the user makes (ADR-070).
  const environment: ProfileEnvironment = engine === "camoufox" ? "private" : "standard";
  const selectedChromium =
    chromiumBrowser ||
    chromiumCandidates.find((candidate) => candidate.recommended)?.id ||
    chromiumCandidates[0]?.id ||
    "";
  const selectedBrowserLabel =
    engine === "chromium"
      ? (chromiumCandidates.find((candidate) => candidate.id === selectedChromium)?.label ??
        chromiumBrowserLabel(selectedChromium))
      : engine === null
        ? "Not chosen"
        : ENGINE_LABELS[engine];

  useEffect(() => {
    if (!open) return;
    void Promise.resolve(loadEngines(true)).catch(() => undefined);
  }, [open, loadEngines]);

  // ADR-038: Camoufox is Pro. The option stays visible for everyone; picking
  // it without Pro (and without a confirmed installed runtime, which
  // grandfathers) opens the upgrade moment instead of selecting. Unknown
  // engine state gates the click — the backend verdict is final anyway.
  const isFree = useIsKnownFree();
  const openUpgrade = useUpgradeStore((state) => state.open);
  const camoufoxSource = descriptors["camoufox"]?.source;
  const camoufoxInstalled = camoufoxSource !== undefined && camoufoxSource !== "none";
  function pickEngine(id: ProfileEngine) {
    if (id === "camoufox" && isFree && !camoufoxInstalled) {
      openUpgrade("Camoufox hardened browser");
      return;
    }
    setEngine(id);
    // Camoufox is a desktop browser variant: a Mobile handheld would force a
    // mobile OS pin the variant cannot present, so the device yields visibly.
    if (id === "camoufox" && device === "mobile") {
      setDevice("desktop");
    }
  }

  // Device and OS stay coherent visibly (the backend refuses incoherent
  // pairs): picking Mobile selects Android until iOS is chosen, and picking
  // a mobile OS selects Mobile until Tablet is chosen.
  function pickDevice(id: ProfileDevice) {
    if (id === "mobile" && engine === "camoufox") return;
    setDevice(id);
    if (id === "mobile" && appearance !== "android" && appearance !== "ios") {
      setAppearance("android");
    }
    if (
      (id === "desktop" || id === "laptop") &&
      (appearance === "android" || appearance === "ios")
    ) {
      setAppearance("host");
    }
  }

  function pickAppearance(id: PinnedOs) {
    setAppearance(id);
    if ((id === "android" || id === "ios") && device !== "mobile" && device !== "tablet") {
      setDevice("mobile");
    }
    if (
      (id === "host" || id === "windows" || id === "macos" || id === "linux") &&
      device === "mobile"
    ) {
      setDevice("desktop");
    }
  }

  const chosenEngineMissing = engine !== null && descriptors[engine as Engine]?.source === "none";

  function reset() {
    setStep(0);
    setName("");
    setEngine(null);
    setChromiumBrowser("");
    setDevice("desktop");
    setAppearance("host");
    setError(null);
  }

  function close() {
    reset();
    onClose();
  }

  async function handleCreate() {
    if (engine === null) return;
    setCreating(true);
    setError(null);
    try {
      const created = await create({
        name: name.trim(),
        engine,
        environment,
        // Only non-defaults travel: the backend mirrors the machine and draws
        // a desktop screen unless told otherwise. These controls are
        // Developer Mode only (ADR-070).
        appearance: developerMode && appearance !== "host" ? appearance : undefined,
        device: developerMode && device !== "desktop" ? device : undefined,
        network: { mode: "direct", proxy: null, dnsMode: "automatic" },
        chromiumBrowser: engine === "chromium" && selectedChromium ? selectedChromium : undefined,
      });
      if (created === null) {
        // Null with no store error means the upgrade funnel opened (over-cap
        // Free creation) — nothing to report. Any other failure shows the
        // backend's own message so the user knows what actually happened.
        const reason = useProfileStore.getState().error;
        if (reason) setError(reason);
        return;
      }
      toast("success", `${created.name} is ready.`);
      close();
    } finally {
      setCreating(false);
    }
  }

  const canAdvance =
    current === "name"
      ? name.trim().length > 0
      : current === "browser"
        ? engine !== null && (engine !== "chromium" || Boolean(selectedChromium))
        : true;

  return (
    <Modal open={open} onClose={close} title="Create a profile" wide>
      <ol className="mb-5 flex items-center gap-1.5" aria-label="Progress">
        {steps.map((item, index) => (
          <li key={item.id} className="flex flex-1 items-center gap-1.5">
            <button
              type="button"
              onClick={() => index < step && setStep(index)}
              aria-current={index === step ? "step" : undefined}
              className={`flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-brand-500 ${
                index === step
                  ? "bg-brand-gradient text-white"
                  : index < step
                    ? "bg-brand-500/10 text-brand-600 dark:text-brand-300"
                    : "bg-surface2 text-faint"
              }`}
            >
              {index < step ? <Check size={11} aria-hidden="true" /> : <span>{index + 1}</span>}
              <span className="hidden sm:inline">{item.label}</span>
            </button>
            {index < steps.length - 1 ? (
              <span aria-hidden="true" className="h-px flex-1 bg-line" />
            ) : null}
          </li>
        ))}
      </ol>

      {current === "name" ? (
        <div data-testid="wizard-step-name">
          <Field label="Profile name" htmlFor="wizard-name">
            <Input
              id="wizard-name"
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder="e.g. Personal"
              data-testid="wizard-name"
            />
          </Field>
        </div>
      ) : null}

      {current === "browser" ? (
        <div className="space-y-5" data-testid="wizard-step-browser">
          <div>
            <p className="mb-3 text-sm text-muted">Which browser should this profile use?</p>
            <div className="grid gap-2.5">
              {BROWSER_CHOICES.map((choice) => {
                const missing =
                  choice.id !== "automatic" && descriptors[choice.id as Engine]?.source === "none";
                const gated = choice.id === "camoufox" && isFree && !camoufoxInstalled;
                return (
                  <ChoiceCard
                    key={choice.id}
                    selected={engine === choice.id}
                    onClick={() => pickEngine(choice.id)}
                    title={choice.label}
                    tagline={choice.tagline}
                    description={choice.description}
                    badge={gated ? "Pro" : undefined}
                    warning={
                      missing ? "Not installed yet — install it from the Browsers page." : undefined
                    }
                    testId={`browser-${choice.id}`}
                  />
                );
              })}
            </div>
          </div>
          {engine === "chromium" ? (
            <div className="rounded-xl border border-line bg-surface2/60 p-3">
              <p className="mb-1 text-xs font-semibold uppercase tracking-wide text-faint">
                Which Chromium browser?
              </p>
              <p className="mb-2.5 text-xs text-muted">
                Keres uses a separate profile folder for either choice, so your everyday browser
                tabs and logins stay untouched.
              </p>
              {chromiumCandidates.length > 0 ? (
                <div className="grid gap-2">
                  {chromiumCandidates.map((candidate) => (
                    <ChoiceCard
                      key={candidate.id}
                      selected={selectedChromium === candidate.id}
                      onClick={() => setChromiumBrowser(candidate.id)}
                      title={candidate.label}
                      description={`Version ${candidate.version}`}
                      badge={candidate.recommended ? "Recommended" : undefined}
                      hint={
                        candidate.recommended
                          ? "Managed by Keres for consistent profiles."
                          : "Uses your installed browser. Updates independently."
                      }
                      testId={`chromium-browser-${candidate.id}`}
                    />
                  ))}
                </div>
              ) : (
                <p className="rounded-lg border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-warning-strong">
                  No Chromium browser was detected. Install Keres Chromium from the Browsers page,
                  or install Chrome, Edge, Brave or Chromium, then reopen this window.
                </p>
              )}
            </div>
          ) : null}
        </div>
      ) : null}

      {current === "device" ? (
        <div data-testid="wizard-step-device">
          <p className="mb-3 text-sm text-muted">
            What kind of device should this browser replicate?
          </p>
          <div className="grid gap-2.5 sm:grid-cols-2">
            {DEVICE_CHOICES.map((choice) => {
              const unavailable = choice.id === "mobile" && engine === "camoufox";
              return (
                <ChoiceCard
                  key={choice.id}
                  selected={device === choice.id}
                  disabled={unavailable}
                  onClick={() => pickDevice(choice.id)}
                  title={choice.label}
                  description={choice.description}
                  hint={
                    unavailable
                      ? "Camoufox is a desktop browser — Mobile needs Android or iOS."
                      : undefined
                  }
                  testId={`device-${choice.id}`}
                />
              );
            })}
          </div>
        </div>
      ) : null}

      {current === "system" ? (
        <div data-testid="wizard-step-appearance">
          <p className="mb-3 text-sm text-muted">Which operating system should websites see?</p>
          <div className="grid gap-2.5 sm:grid-cols-2">
            {APPEARANCE_CHOICES.map((choice) => (
              <ChoiceCard
                key={choice.id}
                selected={appearance === choice.id}
                onClick={() => pickAppearance(choice.id)}
                title={choice.label}
                description={choice.description}
                testId={`appearance-${choice.id}`}
              />
            ))}
          </div>
        </div>
      ) : null}

      {current === "review" ? (
        <div className="space-y-4" data-testid="wizard-step-review">
          <p className="text-sm text-muted">Ready to create. Here is the summary:</p>
          <dl className="grid grid-cols-2 gap-3 rounded-xl border border-line bg-surface2 p-4 text-sm">
            <div>
              <dt className="text-xs text-faint">Name</dt>
              <dd className="font-medium text-text">{name.trim()}</dd>
            </div>
            <div>
              <dt className="text-xs text-faint">Browser</dt>
              <dd className="font-medium text-text">{selectedBrowserLabel}</dd>
            </div>
            {developerMode ? (
              <>
                <div>
                  <dt className="text-xs text-faint">Device</dt>
                  <dd
                    className="font-medium capitalize text-text"
                    data-testid="wizard-review-device"
                  >
                    {device}
                  </dd>
                </div>
                <div>
                  <dt className="text-xs text-faint">Appears as</dt>
                  <dd
                    className="font-medium capitalize text-text"
                    data-testid="wizard-review-appearance"
                  >
                    {appearance === "host" ? "This device" : appearance}
                  </dd>
                </div>
              </>
            ) : null}
          </dl>

          {chosenEngineMissing ? (
            <p
              className="rounded-xl border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-warning-strong dark:text-warning"
              data-testid="wizard-engine-missing"
            >
              {engine === "camoufox"
                ? "Camoufox is not installed yet. Create the profile now and install it from the Browsers page before launching."
                : "This browser is not installed yet. Create the profile now and install it from the Browsers page before launching."}
            </p>
          ) : null}

          {error ? (
            <p
              role="alert"
              className="rounded-xl border border-danger/40 bg-danger/10 px-3 py-2 text-xs text-danger-strong dark:text-danger"
            >
              {error}
            </p>
          ) : null}
        </div>
      ) : null}

      <div className="mt-6 flex items-center justify-between">
        <Button variant="ghost" size="sm" onClick={close}>
          Cancel
        </Button>
        <div className="flex items-center gap-2">
          {step > 0 ? (
            <Button variant="secondary" size="sm" onClick={() => setStep((value) => value - 1)}>
              Back
            </Button>
          ) : null}
          {step < steps.length - 1 ? (
            <Button size="sm" disabled={!canAdvance} onClick={() => setStep((value) => value + 1)}>
              Continue
            </Button>
          ) : (
            <Button size="sm" disabled={creating} onClick={() => void handleCreate()}>
              {creating ? "Creating..." : "Create profile"}
            </Button>
          )}
        </div>
      </div>
    </Modal>
  );
}

function ChoiceCard({
  selected,
  disabled,
  onClick,
  title,
  tagline,
  description,
  badge,
  warning,
  hint,
  testId,
}: {
  selected: boolean;
  disabled?: boolean;
  onClick: () => void;
  title: string;
  tagline?: string;
  description?: string;
  badge?: string;
  warning?: string;
  hint?: string;
  testId?: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={selected}
      disabled={disabled}
      data-testid={testId}
      className={`relative rounded-xl border p-3.5 text-left transition-all duration-150 focus-visible:outline-2 focus-visible:outline-brand-500 ${
        disabled
          ? "cursor-not-allowed border-line bg-surface opacity-60"
          : selected
            ? "border-brand-500 bg-brand-500/5 shadow-glow-sm"
            : "border-line bg-surface hover:border-brand-500/40"
      }`}
    >
      {selected ? (
        <span
          aria-hidden="true"
          className="absolute right-2.5 top-2.5 flex h-4.5 w-4.5 items-center justify-center rounded-full bg-brand-gradient p-0.5 text-white"
        >
          <Check size={11} />
        </span>
      ) : null}
      <p className="pr-6 text-sm font-medium text-text">
        {title}{" "}
        {badge ? (
          <span className="rounded-full bg-brand-500/10 px-2 py-0.5 align-middle text-[11px] font-semibold text-brand-600 dark:text-brand-300">
            {badge}
          </span>
        ) : null}
      </p>
      {tagline ? (
        <p className="mt-0.5 text-xs font-medium text-brand-600 dark:text-brand-300">{tagline}</p>
      ) : null}
      {description ? (
        <p className="mt-1 text-xs leading-relaxed text-muted">{description}</p>
      ) : null}
      {warning ? <p className="mt-1 text-xs font-medium text-warning">{warning}</p> : null}
      {hint ? (
        <p className="mt-1 text-xs italic text-brand-600 dark:text-brand-300">{hint}</p>
      ) : null}
    </button>
  );
}
