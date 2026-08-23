import { useMemo, useState } from "react";
import { Check } from "lucide-react";

import { BROWSER_CHOICES, IDENTITY_PRESETS } from "../lib/engines";
import { useEngineStore } from "../stores/engineStore";
import { useProfileStore } from "../stores/profileStore";
import { Button, Field, Input, Modal, Select, Switch, toast } from "./ui";
import type {
  Engine,
  ProfileEngine,
  ProfileEnvironment,
  ProfileNetwork,
  ProxyProtocol,
} from "../types";

type Purpose = "work" | "personal" | "client" | "automation" | "custom";

const PURPOSES: {
  id: Purpose;
  label: string;
  emoji: string;
  defaults: { environment: ProfileEnvironment; engine: ProfileEngine };
}[] = [
  {
    id: "work",
    label: "Work",
    emoji: "💼",
    defaults: { environment: "standard", engine: "automatic" },
  },
  {
    id: "personal",
    label: "Personal",
    emoji: "🏠",
    defaults: { environment: "standard", engine: "automatic" },
  },
  {
    id: "client",
    label: "Client project",
    emoji: "🤝",
    defaults: { environment: "private", engine: "camoufox" },
  },
  {
    id: "automation",
    label: "Automation",
    emoji: "🛠️",
    defaults: { environment: "automation", engine: "automatic" },
  },
  {
    id: "custom",
    label: "Something else",
    emoji: "✨",
    defaults: { environment: "standard", engine: "automatic" },
  },
];

const STEPS = ["Purpose", "Browser", "Identity", "Connection", "Review"] as const;

export function ProfileWizard({ open, onClose }: { open: boolean; onClose: () => void }) {
  const create = useProfileStore((state) => state.create);
  const descriptors = useEngineStore((state) => state.descriptors);

  const [step, setStep] = useState(0);
  const [purpose, setPurpose] = useState<Purpose>("personal");
  const [name, setName] = useState("");
  const [engine, setEngine] = useState<ProfileEngine>("automatic");
  const [environment, setEnvironment] = useState<ProfileEnvironment>("standard");
  const [networkMode, setNetworkMode] = useState<"direct" | "proxy">("direct");
  const [proxyProtocol, setProxyProtocol] = useState<ProxyProtocol>("socks5");
  const [proxyHost, setProxyHost] = useState("");
  const [proxyPort, setProxyPort] = useState("1080");
  const [proxyUsername, setProxyUsername] = useState("");
  const [proxyPassword, setProxyPassword] = useState("");
  const [startupUrl, setStartupUrl] = useState("");
  const [headless, setHeadless] = useState(false);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const selectedPurpose = PURPOSES.find((item) => item.id === purpose) ?? PURPOSES[1];
  const chosenEngineMissing =
    engine !== "automatic" && descriptors[engine as Engine]?.source === "none";

  const network: ProfileNetwork = useMemo(
    () => ({
      mode: networkMode,
      proxy:
        networkMode === "proxy"
          ? {
              protocol: proxyProtocol,
              host: proxyHost.trim(),
              port: Number.parseInt(proxyPort, 10) || 0,
              auth:
                proxyUsername.trim() === ""
                  ? { type: "none" }
                  : { type: "credentials", credentialId: "" },
            }
          : null,
      dnsMode: "automatic",
    }),
    [networkMode, proxyProtocol, proxyHost, proxyPort, proxyUsername],
  );

  function reset() {
    setStep(0);
    setName("");
    setEngine("automatic");
    setEnvironment("standard");
    setNetworkMode("direct");
    setProxyHost("");
    setProxyPort("1080");
    setProxyUsername("");
    setProxyPassword("");
    setStartupUrl("");
    setHeadless(false);
    setError(null);
  }

  function close() {
    reset();
    onClose();
  }

  function choosePurpose(id: Purpose) {
    const choice = PURPOSES.find((item) => item.id === id);
    setPurpose(id);
    if (choice) {
      setEnvironment(choice.defaults.environment);
      setEngine(choice.defaults.engine);
      if (choice.id === "client" && name.trim() === "") {
        setName("Client A");
      }
    }
  }

  function suggestedName(): string {
    return `${selectedPurpose.label}`;
  }

  async function handleCreate() {
    setCreating(true);
    setError(null);
    try {
      const created = await create({
        name: name.trim() === "" ? suggestedName() : name.trim(),
        engine,
        environment,
        network,
        startupUrl: startupUrl.trim() === "" ? undefined : startupUrl.trim(),
        headless,
      });
      if (created === null) {
        setError("The profile could not be created. Adjust the details and try again.");
        return;
      }
      if (proxyUsername.trim() !== "" && proxyPassword !== "") {
        const { setCredentials } = await import("../services/network");
        try {
          await setCredentials(created.id, {
            username: proxyUsername.trim(),
            password: proxyPassword,
          });
          toast("success", `${created.name} is ready.`);
        } catch {
          toast(
            "warning",
            `${created.name} was created, but saving proxy credentials failed. Add them from the profile's Network tab.`,
          );
        }
      } else {
        toast("success", `${created.name} is ready.`);
      }
      close();
    } finally {
      setCreating(false);
    }
  }

  const canAdvance =
    step !== 3 ||
    networkMode === "direct" ||
    (proxyHost.trim() !== "" &&
      Number.parseInt(proxyPort, 10) > 0 &&
      Number.parseInt(proxyPort, 10) <= 65535);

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
        <div data-testid="wizard-step-purpose">
          <p className="mb-3 text-sm text-muted">What will this profile be for?</p>
          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
            {PURPOSES.map((item) => (
              <ChoiceCard
                key={item.id}
                selected={purpose === item.id}
                onClick={() => choosePurpose(item.id)}
                title={`${item.emoji} ${item.label}`}
                testId={`purpose-${item.id}`}
              />
            ))}
          </div>
          <div className="mt-4">
            <Field label="Profile name" htmlFor="wizard-name">
              <Input
                id="wizard-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder={suggestedName()}
                data-testid="wizard-name"
              />
            </Field>
          </div>
        </div>
      ) : null}

      {step === 1 ? (
        <div data-testid="wizard-step-browser">
          <p className="mb-3 text-sm text-muted">Which browser should this profile use?</p>
          <div className="grid gap-2.5">
            {BROWSER_CHOICES.map((choice) => {
              const missing =
                choice.id !== "automatic" && descriptors[choice.id as Engine]?.source === "none";
              return (
                <ChoiceCard
                  key={choice.id}
                  selected={engine === choice.id}
                  onClick={() => setEngine(choice.id)}
                  title={choice.label}
                  tagline={choice.tagline}
                  description={choice.description}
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
                    ? "Tip: pairing this preset with the Camoufox browser gives the most coherent identity."
                    : undefined
                }
                testId={`identity-${preset.id}`}
              />
            ))}
          </div>
        </div>
      ) : null}

      {step === 3 ? (
        <div className="space-y-4" data-testid="wizard-step-connection">
          <p className="text-sm text-muted">How should this browser reach the internet?</p>
          <div className="grid grid-cols-2 gap-2.5">
            <ChoiceCard
              selected={networkMode === "direct"}
              onClick={() => setNetworkMode("direct")}
              title="Direct"
              description="Use the computer's normal connection."
              testId="connection-direct"
            />
            <ChoiceCard
              selected={networkMode === "proxy"}
              onClick={() => setNetworkMode("proxy")}
              title="Proxy"
              description="Route traffic through your own proxy server."
              testId="connection-proxy"
            />
          </div>
          {networkMode === "proxy" ? (
            <div className="space-y-3 rounded-xl border border-line bg-surface2 p-4">
              <div className="grid grid-cols-3 gap-3">
                <Field label="Type" htmlFor="wizard-proxy-type">
                  <Select
                    id="wizard-proxy-type"
                    value={proxyProtocol}
                    onChange={(event) => setProxyProtocol(event.target.value as ProxyProtocol)}
                    data-testid="wizard-proxy-type"
                  >
                    <option value="socks5">SOCKS5</option>
                    <option value="http">HTTP</option>
                    <option value="https">HTTPS</option>
                  </Select>
                </Field>
                <Field label="Host" htmlFor="wizard-proxy-host">
                  <Input
                    id="wizard-proxy-host"
                    value={proxyHost}
                    onChange={(event) => setProxyHost(event.target.value)}
                    placeholder="proxy.example.com"
                    data-testid="wizard-proxy-host"
                  />
                </Field>
                <Field label="Port" htmlFor="wizard-proxy-port">
                  <Input
                    id="wizard-proxy-port"
                    type="number"
                    min={1}
                    max={65535}
                    value={proxyPort}
                    onChange={(event) => setProxyPort(event.target.value)}
                    data-testid="wizard-proxy-port"
                  />
                </Field>
              </div>
              <p className="text-xs text-faint">
                SOCKS5 proxies support saved logins. HTTP and HTTPS proxies connect without
                authentication.
              </p>
            </div>
          ) : null}
        </div>
      ) : null}

      {step === 4 ? (
        <div className="space-y-4" data-testid="wizard-step-review">
          <p className="text-sm text-muted">Ready to create. Here is the summary:</p>
          <dl className="grid grid-cols-2 gap-3 rounded-xl border border-line bg-surface2 p-4 text-sm">
            <div>
              <dt className="text-xs text-faint">Name</dt>
              <dd className="font-medium text-text">
                {name.trim() === "" ? suggestedName() : name.trim()}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-faint">Purpose</dt>
              <dd className="font-medium text-text">{selectedPurpose.label}</dd>
            </div>
            <div>
              <dt className="text-xs text-faint">Browser</dt>
              <dd className="font-medium capitalize text-text">{engine}</dd>
            </div>
            <div>
              <dt className="text-xs text-faint">Identity</dt>
              <dd className="font-medium capitalize text-text">{environment}</dd>
            </div>
            <div className="col-span-2">
              <dt className="text-xs text-faint">Connection</dt>
              <dd className="font-medium text-text">
                {networkMode === "direct"
                  ? "Direct connection"
                  : `${proxyProtocol.toUpperCase()} proxy at ${proxyHost.trim()}:${proxyPort}`}
              </dd>
            </div>
          </dl>

          <details data-testid="wizard-advanced">
            <summary className="cursor-pointer select-none text-sm font-medium text-brand-600 dark:text-brand-300">
              More options
            </summary>
            <div className="mt-3 space-y-3">
              <Field label="Start page (optional)" htmlFor="wizard-startup-url">
                <Input
                  id="wizard-startup-url"
                  value={startupUrl}
                  onChange={(event) => setStartupUrl(event.target.value)}
                  placeholder="https://example.com"
                  data-testid="wizard-startup-url"
                />
              </Field>
              <div className="flex items-center gap-2.5">
                <Switch
                  checked={headless}
                  onChange={setHeadless}
                  label="Run without a visible window"
                />
                <span className="text-sm text-muted">Run without a visible window</span>
              </div>
            </div>
          </details>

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
  onClick,
  title,
  tagline,
  description,
  warning,
  hint,
  testId,
}: {
  selected: boolean;
  onClick: () => void;
  title: string;
  tagline?: string;
  description?: string;
  warning?: string;
  hint?: string;
  testId?: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={selected}
      data-testid={testId}
      className={`relative rounded-xl border p-3.5 text-left transition-all duration-150 focus-visible:outline-2 focus-visible:outline-brand-500 ${
        selected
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
      <p className="pr-6 text-sm font-medium text-text">{title}</p>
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
