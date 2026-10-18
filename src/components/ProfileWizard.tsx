import { useState } from "react";
import { Check } from "lucide-react";

import { APPEARANCE_CHOICES, BROWSER_CHOICES, DEVICE_CHOICES, IDENTITY_PRESETS } from "../lib/engines";
import { useIsKnownFree } from "../lib/entitlement";
import { useUpgradeStore } from "../stores/upgradeStore";
import { useEngineStore } from "../stores/engineStore";
import { useProfileStore } from "../stores/profileStore";
import { Button, Field, Input, Modal, toast } from "./ui";
import type {
  Engine,
  PinnedOs,
  ProfileDevice,
  ProfileEngine,
  ProfileEnvironment,
} from "../types";

const STEPS = ["Name", "Browser", "Identity", "Device", "System", "Review"] as const;

export function ProfileWizard({ open, onClose }: { open: boolean; onClose: () => void }) {
  const create = useProfileStore((state) => state.create);
  const descriptors = useEngineStore((state) => state.descriptors);

  const [step, setStep] = useState(0);
  const [name, setName] = useState("");
  const [engine, setEngine] = useState<ProfileEngine>("automatic");
  const [environment, setEnvironment] = useState<ProfileEnvironment>("standard");
  const [device, setDevice] = useState<ProfileDevice>("desktop");
  const [appearance, setAppearance] = useState<PinnedOs>("host");
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);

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

  const chosenEngineMissing =
    engine !== "automatic" && descriptors[engine as Engine]?.source === "none";

  function reset() {
    setStep(0);
    setName("");
    setEngine("automatic");
    setEnvironment("standard");
    setDevice("desktop");
    setAppearance("host");
    setError(null);
  }

  function close() {
    reset();
    onClose();
  }

  async function handleCreate() {
    setCreating(true);
    setError(null);
    try {
      const created = await create({
        name: name.trim(),
        engine,
        environment,
        // Only non-defaults travel: the backend mirrors the machine and draws
        // a desktop screen unless told otherwise.
        appearance: appearance === "host" ? undefined : appearance,
        device: device === "desktop" ? undefined : device,
        network: { mode: "direct", proxy: null, dnsMode: "automatic" },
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

  const canAdvance = step !== 0 || name.trim().length > 0;

  return (
    <Modal open={open} onClose={close} title="Create a profile" wide>
      <ol className="mb-5 flex items-center gap-1.5" aria-label="Progress">
        {STEPS.map((label, index) => (
          <li key={label} className="flex flex-1 items-center gap-1.5">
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
              <span className="hidden sm:inline">{label}</span>
            </button>
            {index < STEPS.length - 1 ? (
              <span aria-hidden="true" className="h-px flex-1 bg-line" />
            ) : null}
          </li>
        ))}
      </ol>

      {step === 0 ? (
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

      {step === 1 ? (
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
                      missing
                        ? "Not installed yet — Keres can install it from Diagnostics."
                        : undefined
                    }
                    testId={`browser-${choice.id}`}
                  />
                );
              })}
            </div>
          </div>
        </div>
      ) : null}

      {step === 2 ? (
        <div data-testid="wizard-step-identity">
          <p className="mb-3 text-sm text-muted">
            How should this browser present itself to websites?
          </p>
          <div className="grid gap-2.5">
            {IDENTITY_PRESETS.map((preset) => (
              <ChoiceCard
                key={preset.id}
                selected={environment === preset.id}
                onClick={() => setEnvironment(preset.id)}
                title={preset.label}
                description={preset.description}
                hint={
                  preset.id === "private" && engine !== "camoufox"
                    ? "Tip: pairing this with the Camoufox browser gives the most coherent identity."
                    : undefined
                }
                testId={`identity-${preset.id}`}
              />
            ))}
          </div>
        </div>
      ) : null}

      {step === 3 ? (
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

      {step === 4 ? (
        <div data-testid="wizard-step-appearance">
          <p className="mb-3 text-sm text-muted">
            Which operating system should websites see?
          </p>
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

      {step === 5 ? (
        <div className="space-y-4" data-testid="wizard-step-review">
          <p className="text-sm text-muted">Ready to create. Here is the summary:</p>
          <dl className="grid grid-cols-2 gap-3 rounded-xl border border-line bg-surface2 p-4 text-sm">
            <div>
              <dt className="text-xs text-faint">Name</dt>
              <dd className="font-medium text-text">{name.trim()}</dd>
            </div>
            <div>
              <dt className="text-xs text-faint">Browser</dt>
              <dd className="font-medium capitalize text-text">{engine}</dd>
            </div>
            <div>
              <dt className="text-xs text-faint">Identity</dt>
              <dd className="font-medium capitalize text-text">{environment}</dd>
            </div>
            <div>
              <dt className="text-xs text-faint">Device</dt>
              <dd className="font-medium capitalize text-text" data-testid="wizard-review-device">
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
            <div>
              <dt className="text-xs text-faint">Connection</dt>
              <dd className="font-medium text-text">Direct connection</dd>
            </div>
          </dl>

          {chosenEngineMissing ? (
            <p
              className="rounded-xl border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-warning-strong dark:text-warning"
              data-testid="wizard-engine-missing"
            >
              {engine === "camoufox"
                ? "Camoufox is not installed yet. Create the profile now and install it from Diagnostics before launching."
                : "This browser is not installed yet. Create the profile now and install it from Diagnostics before launching."}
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
          {step < STEPS.length - 1 ? (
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
