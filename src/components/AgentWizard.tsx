import { useEffect, useState } from "react";

import { Bot, Check, ChevronDown, ChevronLeft, ShieldCheck } from "lucide-react";

import { Badge, Button, Field, Input, Modal, Switch, Textarea } from "./ui";
import { ConnectProviderFields, ProviderGrid } from "./ProviderConnect";
import { GoalTemplatePicker } from "./AgentTemplates";
import { catalogEntry } from "../lib/providers";
import { useAgentStore } from "../stores/agentStore";
import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";
import type {
  AgentCreateRequest,
  AgentProviderKind,
  ApprovalPreset,
  ClassOverrides,
  McpAccessPreset,
  PermissionDecision,
  RetentionPreset,
} from "../types";

/** Searchable model picker: provider model lists can be hundreds long, so a
 * native select is unusable. A toggle button opens a listbox with a search
 * field; typing filters by model id. Remount per provider via `key`. */
export function ModelPicker({
  models,
  value,
  onChange,
}: {
  models: { id: string }[];
  value: string;
  onChange: (id: string) => void;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const filtered = needle
    ? models.filter((model) => model.id.toLowerCase().includes(needle))
    : models;

  if (models.length === 0) {
    return (
      <Field label="Model" htmlFor="agent-model-select">
        <button
          type="button"
          id="agent-model-select"
          disabled
          data-testid="agent-model-select"
          className="w-full cursor-not-allowed rounded-xl border border-line bg-surface px-3 py-2 text-left text-sm text-faint"
        >
          No models yet — save a key above first.
        </button>
      </Field>
    );
  }

  return (
    <Field label="Model" htmlFor={open ? "agent-model-search" : "agent-model-select"}>
      <div className="relative">
        <button
          type="button"
          id="agent-model-select"
          onClick={() => {
            setOpen((was) => !was);
            setQuery("");
          }}
          aria-expanded={open}
          aria-haspopup="listbox"
          data-testid="agent-model-select"
          className="flex w-full items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-left text-sm text-text focus-visible:outline-2 focus-visible:outline-brand-500"
        >
          <span className="min-w-0 flex-1 truncate">
            {value || `Choose a model… (${models.length})`}
          </span>
          <ChevronDown
            size={14}
            aria-hidden="true"
            className={`shrink-0 text-faint transition-transform ${open ? "rotate-180" : ""}`}
          />
        </button>
        {open ? (
          <div className="absolute inset-x-0 top-full z-20 mt-1 overflow-hidden rounded-xl border border-line bg-surface shadow-lg">
            {models.length > 6 ? (
              <div className="border-b border-line p-1.5">
                <Input
                  id="agent-model-search"
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  placeholder={`Search ${models.length} models…`}
                  data-testid="agent-model-search"
                />
              </div>
            ) : null}
            <ul
              role="listbox"
              className="max-h-48 overflow-y-auto p-1"
              data-testid="agent-model-list"
            >
              {filtered.map((model) => (
                <li key={model.id}>
                  <button
                    type="button"
                    role="option"
                    aria-selected={value === model.id}
                    onClick={() => {
                      onChange(model.id);
                      setOpen(false);
                      setQuery("");
                    }}
                    data-testid={`agent-model-option-${model.id}`}
                    className={`flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-surface2 ${
                      value === model.id ? "font-medium text-text" : "text-muted"
                    }`}
                  >
                    <span className="min-w-0 flex-1 truncate">{model.id}</span>
                    {value === model.id ? (
                      <Check size={13} aria-hidden="true" className="shrink-0 text-brand-500" />
                    ) : null}
                  </button>
                </li>
              ))}
              {filtered.length === 0 ? (
                <li className="px-2.5 py-2 text-xs text-muted">No models match “{query}”.</li>
              ) : null}
            </ul>
          </div>
        ) : null}
      </div>
    </Field>
  );
}

const PRESET_CHOICES: { value: McpAccessPreset; title: string; hint: string }[] = [
  {
    value: "observe_only",
    title: "Observe only",
    hint: "Reads pages and takes screenshots. Never clicks or types.",
  },
  {
    value: "browse_and_interact",
    title: "Browse & interact",
    hint: "Navigates, clicks and fills forms. No code execution.",
  },
  {
    value: "fully_automate",
    title: "Fully automate",
    hint: "Everything, including running JavaScript in the page.",
  },
];

/** Stage 22: when should the agent ask before acting? */
const APPROVAL_CHOICES: { value: ApprovalPreset; title: string; hint: string }[] = [
  {
    value: "safe",
    title: "Ask about page actions",
    hint: "Reads and navigates freely; clicks, typing, or scripts need your approval.",
  },
  {
    value: "balanced",
    title: "Ask about powerful actions",
    hint: "Browses and fills forms freely; scripts need your approval. Recommended.",
  },
  {
    value: "autonomous",
    title: "Run without asking",
    hint: "Everything within the access level above runs on its own.",
  },
];

const PURPOSE_SUGGESTIONS = [
  { name: "Page watcher", preset: "observe_only" as McpAccessPreset },
  { name: "Form assistant", preset: "browse_and_interact" as McpAccessPreset },
  { name: "Automation worker", preset: "fully_automate" as McpAccessPreset },
];

const STEPS = ["Purpose", "AI", "Browser", "Permissions", "Review"] as const;
/** Goal is per-run, not baked into the automation — we optionally seed the first job. */

export function AgentWizard({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { agents, providers, loadProviders, create, busyId } = useAgentStore();
  const profiles = useProfileStore((state) => state.profiles);

  const [step, setStep] = useState(0);
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  // Default to the first CONNECTED provider so the wizard opens ready-to-go
  // when the user already connected one; otherwise OpenAI (the common case).
  const [providerId, setProviderId] = useState<AgentProviderKind>("openai");
  const [model, setModel] = useState("");
  const [profileId, setProfileId] = useState("");
  const [preset, setPreset] = useState<McpAccessPreset>("browse_and_interact");
  const [approvalPreset, setApprovalPreset] = useState<ApprovalPreset>("balanced");
  const [advanced, setAdvanced] = useState(false);
  const [permissionAdvanced, setPermissionAdvanced] = useState(false);
  const [overrideObserve, setOverrideObserve] = useState<PermissionDecision | "default">("default");
  const [overrideNavigate, setOverrideNavigate] = useState<PermissionDecision | "default">(
    "default",
  );
  const [overrideInteract, setOverrideInteract] = useState<PermissionDecision | "default">(
    "default",
  );
  const [overrideScript, setOverrideScript] = useState<PermissionDecision | "default">("default");
  const [overrideFile, setOverrideFile] = useState<PermissionDecision | "default">("default");
  const [overrideClipboard, setOverrideClipboard] = useState<PermissionDecision | "default">(
    "default",
  );
  const [overrideOsInput, setOverrideOsInput] = useState<PermissionDecision | "default">("default");
  const [allowedDomains, setAllowedDomains] = useState("");
  const [blockedDomains, setBlockedDomains] = useState("");
  const [maxSteps, setMaxSteps] = useState(50);
  const [maxRetries, setMaxRetries] = useState(2);
  const [observationLevel, setObservationLevel] = useState<"standard" | "minimal">("standard");
  const [memoryEnabled, setMemoryEnabled] = useState(false);
  const [memoryRetention, setMemoryRetention] = useState<RetentionPreset>("days_30");
  const [firstGoal, setFirstGoal] = useState("");
  const [firstInstructions, setFirstInstructions] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open) {
      setStep(0);
      setName("");
      setDescription("");
      setProviderId("openai_compatible");
      setModel("");
      setProfileId("");
      setPreset("browse_and_interact");
      setApprovalPreset("balanced");
      setAdvanced(false);
      setPermissionAdvanced(false);
      setOverrideObserve("default");
      setOverrideNavigate("default");
      setOverrideInteract("default");
      setOverrideScript("default");
      setOverrideFile("default");
      setOverrideClipboard("default");
      setOverrideOsInput("default");
      setAllowedDomains("");
      setBlockedDomains("");
      setMemoryEnabled(false);
      setMemoryRetention("days_30");
      setFirstGoal("");
      setFirstInstructions("");
      setError(null);
      void loadProviders().then(() => {
        // Open on an already-connected provider when one exists so the user
        // can go straight to model choice.
        const firstConnected = useAgentStore
          .getState()
          .providers.find((entry_) => entry_.configured);
        setProviderId(firstConnected ? firstConnected.providerId : "openai");
      });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  function choosePurpose(suggestedName: string, suggestedPreset: McpAccessPreset) {
    if (!name) setName(suggestedName);
    setPreset(suggestedPreset);
    setStep(1);
  }

  function canAdvance(): boolean {
    switch (step) {
      case 0:
        return name.trim().length > 0;
      case 1:
        return model.trim().length > 0;
      case 2:
        return profileId.length > 0;
      default:
        return true;
    }
  }

  function buildOverrides(): ClassOverrides | undefined {
    const pick = (value: PermissionDecision | "default"): PermissionDecision | undefined =>
      value === "default" ? undefined : value;
    const overrides: ClassOverrides = {
      observe: pick(overrideObserve),
      navigate: pick(overrideNavigate),
      interact: pick(overrideInteract),
      script: pick(overrideScript),
      file: pick(overrideFile),
      clipboard: pick(overrideClipboard),
      os_input: pick(overrideOsInput),
    };
    const any =
      overrides.observe ??
      overrides.navigate ??
      overrides.interact ??
      overrides.script ??
      overrides.file ??
      overrides.clipboard ??
      overrides.os_input;
    return any ? overrides : undefined;
  }

  function splitDomains(value: string): string[] {
    return value
      .split(/[,\s]+/)
      .map((entry) => entry.trim())
      .filter(Boolean);
  }

  function hasPermissionAdvanced(): boolean {
    return (
      permissionAdvanced ||
      overrideObserve !== "default" ||
      overrideNavigate !== "default" ||
      overrideInteract !== "default" ||
      overrideScript !== "default" ||
      overrideFile !== "default" ||
      overrideClipboard !== "default" ||
      overrideOsInput !== "default" ||
      allowedDomains.trim().length > 0 ||
      blockedDomains.trim().length > 0
    );
  }

  async function submit() {
    setError(null);
    const request: AgentCreateRequest = {
      name: name.trim(),
      description: description.trim(),
      profileId,
      providerId,
      model: model.trim(),
      permissionPreset: preset,
      approvalPolicy: {
        preset: approvalPreset,
        ...(hasPermissionAdvanced()
          ? {
              overrides: buildOverrides(),
              domains: {
                allowed: splitDomains(allowedDomains),
                blocked: splitDomains(blockedDomains),
              },
            }
          : {}),
      },
      observationLevel,
      memoryPolicy: { enabled: memoryEnabled, retention: memoryRetention },
      limits: advanced
        ? {
            maxSteps,
            maxToolCalls: Math.max(maxSteps * 4, 20),
            maxRuntimeMs: 600_000,
            maxRetries,
            retryDelayMs: 1_000,
          }
        : undefined,
    };
    const ok = await create(request);
    if (!ok) {
      setError(useAgentStore.getState().error ?? "Could not create the automation.");
      return;
    }
    // Couple as single entity: if the user typed a first goal, seed the
    // first job under the newly created automation so the flow feels like
    // one object. Failure to seed is non-fatal — the automation exists.
    const goalTrimmed = firstGoal.trim();
    if (goalTrimmed) {
      const agentsAfter = useAgentStore.getState().agents;
      const created =
        agentsAfter.find((a) => a.name === name.trim()) ?? agentsAfter[agentsAfter.length - 1];
      if (created) {
        try {
          const task = await useTaskStore.getState().create({
            name: goalTrimmed.length > 48 ? `${goalTrimmed.slice(0, 48)}…` : goalTrimmed,
            description: "",
            agentId: created.id,
            goal: goalTrimmed,
            instructions: firstInstructions.trim(),
            retry: { maxAttempts: 1, backoffMs: 5000 },
            dependsOn: [],
          });
          if (task) await useTaskStore.getState().run(task.id);
        } catch {
          // Job seeding is best-effort; the automation was already created.
        }
      }
    }
    onClose();
  }

  return (
    <Modal
      open={open}
      onClose={onClose}
      wide
      title={
        <span className="flex items-center gap-2">
          <Bot size={15} className="text-brand-500" aria-hidden="true" />
          New automation · step {step + 1} of {STEPS.length} — {STEPS[step]}
        </span>
      }
      footer={
        <div className="flex items-center justify-between">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => setStep((value) => Math.max(0, value - 1))}
            disabled={step === 0}
          >
            <ChevronLeft size={13} aria-hidden="true" /> Back
          </Button>
          <div className="flex gap-2">
            <Button variant="ghost" size="sm" onClick={onClose}>
              Cancel
            </Button>
            {step < STEPS.length - 1 ? (
              <Button size="sm" disabled={!canAdvance()} onClick={() => setStep((v) => v + 1)}>
                Continue
              </Button>
            ) : (
              <Button size="sm" disabled={busyId === "new"} onClick={() => void submit()}>
                {busyId === "new" ? "Creating..." : "Create automation"}
              </Button>
            )}
          </div>
        </div>
      }
    >
      <div className="space-y-4" data-testid="agent-wizard">
        {error ? (
          <p
            role="alert"
            className="rounded-lg bg-danger/10 px-3 py-2 text-sm text-danger-strong dark:text-danger"
          >
            {error}
          </p>
        ) : null}

        {step === 0 ? (
          <div className="space-y-4">
            <Field label="What is this automation for?" htmlFor="agent-name">
              <Input
                id="agent-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
                placeholder="e.g. Price watcher"
                data-testid="agent-name-input"
              />
            </Field>
            <Field label="Short description (optional)" htmlFor="agent-description">
              <Textarea
                id="agent-description"
                value={description}
                onChange={(event) => setDescription(event.target.value)}
                rows={2}
                placeholder="One line about what it should do."
              />
            </Field>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3" data-testid="purpose-choices">
              {PURPOSE_SUGGESTIONS.map((choice) => (
                <button
                  key={choice.name}
                  type="button"
                  onClick={() => choosePurpose(choice.name, choice.preset)}
                  className="rounded-xl border border-line bg-surface p-3 text-left transition-all hover:border-brand-500/40 hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
                >
                  <p className="text-sm font-medium text-text">{choice.name}</p>
                  <p className="mt-0.5 text-xs text-muted">
                    Suggests “{PRESET_CHOICES.find((entry) => entry.value === choice.preset)?.title}
                    ”
                  </p>
                </button>
              ))}
            </div>
            <GoalTemplatePicker
              onPick={(template) => {
                setName(template.name);
                setPreset(template.preset);
                setFirstGoal(template.goal);
              }}
            />
          </div>
        ) : null}

        {step === 1 ? (
          <div className="space-y-3" data-testid="wizard-ai-step">
            <p className="text-xs text-muted">
              Choose where the agent's intelligence comes from. You only need an API key — models
              load automatically once connected.
            </p>
            <ProviderGrid
              compact
              selected={providerId === "mock" ? null : providerId}
              onSelect={(id) => {
                setProviderId(id);
                setModel("");
                void loadProviders();
              }}
              detail={(kind) => (
                <div className="space-y-3 rounded-xl border border-line bg-surface2 px-3 py-3">
                  {kind !== "mock" &&
                  !providers.find((entry_) => entry_.providerId === kind)?.configured ? (
                    <ConnectProviderFields kind={kind} />
                  ) : null}
                  {kind !== "mock" ? (
                    <>
                      <ModelPicker
                        key={kind}
                        models={
                          providers.find((entry_) => entry_.providerId === kind)?.models ?? []
                        }
                        value={model}
                        onChange={setModel}
                      />
                      {agents.some(
                        (agent) => agent.model === model && agent.providerId === providerId,
                      ) ? (
                        <p className="text-xs text-faint">Another agent already uses this model.</p>
                      ) : null}
                    </>
                  ) : null}
                </div>
              )}
            />
          </div>
        ) : null}

        {step === 2 ? (
          <div className="space-y-2" data-testid="profile-choices">
            {profiles.length === 0 ? (
              <p className="text-sm text-muted">Create a browser profile first.</p>
            ) : null}
            {profiles.map((profile) => (
              <button
                key={profile.id}
                type="button"
                onClick={() => setProfileId(profile.id)}
                className={`flex w-full items-center justify-between rounded-xl border p-3 text-left transition-all focus-visible:outline-2 focus-visible:outline-brand-500 ${
                  profileId === profile.id
                    ? "border-brand-500 bg-surface2"
                    : "border-line bg-surface hover:border-brand-500/40"
                }`}
              >
                <span className="text-sm font-medium text-text">{profile.name}</span>
                <Badge tone="brand">{profile.engine}</Badge>
              </button>
            ))}
          </div>
        ) : null}

        {step === 3 ? (
          <div className="space-y-4" data-testid="preset-choices">
            <div>
              <p className="mb-2 text-xs font-medium uppercase tracking-wide text-faint">
                What can it do at most?
              </p>
              <div className="grid grid-cols-1 gap-2">
                {PRESET_CHOICES.map((choice) => (
                  <button
                    key={choice.value}
                    type="button"
                    onClick={() => setPreset(choice.value)}
                    className={`flex items-start gap-3 rounded-xl border p-3 text-left transition-all focus-visible:outline-2 focus-visible:outline-brand-500 ${
                      preset === choice.value
                        ? "border-brand-500 bg-surface2"
                        : "border-line bg-surface hover:border-brand-500/40"
                    }`}
                  >
                    <ShieldCheck
                      size={16}
                      className="mt-0.5 shrink-0 text-brand-500"
                      aria-hidden="true"
                    />
                    <span>
                      <span className="block text-sm font-medium text-text">{choice.title}</span>
                      <span className="mt-0.5 block text-xs text-muted">{choice.hint}</span>
                    </span>
                    {preset === choice.value ? (
                      <Check
                        size={14}
                        className="ml-auto mt-0.5 text-brand-500"
                        aria-hidden="true"
                      />
                    ) : null}
                  </button>
                ))}
              </div>
            </div>
            <div data-testid="approval-choices">
              <p className="mb-2 text-xs font-medium uppercase tracking-wide text-faint">
                When should it ask you first?
              </p>
              <div className="grid grid-cols-1 gap-2">
                {APPROVAL_CHOICES.map((choice) => (
                  <button
                    key={choice.value}
                    type="button"
                    onClick={() => setApprovalPreset(choice.value)}
                    className={`flex items-start gap-3 rounded-xl border p-3 text-left transition-all focus-visible:outline-2 focus-visible:outline-brand-500 ${
                      approvalPreset === choice.value
                        ? "border-brand-500 bg-surface2"
                        : "border-line bg-surface hover:border-brand-500/40"
                    }`}
                  >
                    <Check
                      size={16}
                      className={`mt-0.5 shrink-0 ${
                        approvalPreset === choice.value ? "text-brand-500" : "text-faint"
                      }`}
                      aria-hidden="true"
                    />
                    <span>
                      <span className="block text-sm font-medium text-text">{choice.title}</span>
                      <span className="mt-0.5 block text-xs text-muted">{choice.hint}</span>
                    </span>
                  </button>
                ))}
              </div>
            </div>
            <details
              onToggle={(event) => setPermissionAdvanced((event.target as HTMLDetailsElement).open)}
            >
              <summary
                className="cursor-pointer text-xs font-medium text-brand-600 dark:text-brand-300"
                data-testid="permission-advanced-toggle"
              >
                Advanced permission rules
              </summary>
              <div className="mt-2 space-y-3">
                <p className="text-xs text-muted">
                  Fine-tune individual action types or restrict which websites this agent may open.
                  Blocked sites are always refused.
                </p>
                <div className="grid grid-cols-2 gap-2">
                  {(
                    [
                      ["Read pages", overrideObserve, setOverrideObserve],
                      ["Open websites", overrideNavigate, setOverrideNavigate],
                      ["Click & type", overrideInteract, setOverrideInteract],
                      ["Run scripts", overrideScript, setOverrideScript],
                      ["Use files", overrideFile, setOverrideFile],
                      ["Clipboard", overrideClipboard, setOverrideClipboard],
                      ["Keyboard & mouse (OS)", overrideOsInput, setOverrideOsInput],
                    ] as const
                  ).map(([label, value, setter]) => (
                    <Field key={label} label={label} htmlFor={`override-${label}`}>
                      <select
                        id={`override-${label}`}
                        value={value}
                        onChange={(event) =>
                          setter(event.target.value as PermissionDecision | "default")
                        }
                        className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text focus-visible:outline-2 focus-visible:outline-brand-500"
                      >
                        <option value="default">Follow the choices above</option>
                        <option value="allow">Always allow</option>
                        <option value="ask">Always ask first</option>
                        <option value="deny">Never allow</option>
                      </select>
                    </Field>
                  ))}
                </div>
                <Field label="Only these websites (optional)" htmlFor="agent-domains-allowed">
                  <Input
                    id="agent-domains-allowed"
                    value={allowedDomains}
                    onChange={(event) => setAllowedDomains(event.target.value)}
                    placeholder="example.com, shop.example.org"
                    data-testid="agent-domains-allowed"
                  />
                </Field>
                <Field label="Never visit (optional)" htmlFor="agent-domains-blocked">
                  <Input
                    id="agent-domains-blocked"
                    value={blockedDomains}
                    onChange={(event) => setBlockedDomains(event.target.value)}
                    placeholder="bank.example"
                    data-testid="agent-domains-blocked"
                  />
                </Field>
                <p className="text-xs text-faint">
                  Subdomains count as the same site. If you list allowed sites, everything else is
                  refused.
                </p>
              </div>
            </details>
          </div>
        ) : null}

        {step === 4 ? (
          <div className="space-y-3 text-sm" data-testid="review-summary">
            <Review label="Name" value={name || "—"} />
            <Review
              label="AI"
              value={`${catalogEntry(providerId).label}${providerId === "mock" ? "" : ` · ${model}`}`}
            />
            <Review
              label="Browser"
              value={profiles.find((profile) => profile.id === profileId)?.name ?? "—"}
            />
            <Review
              label="Permissions"
              value={`${PRESET_CHOICES.find((choice) => choice.value === preset)?.title ?? preset} · ${
                APPROVAL_CHOICES.find((choice) => choice.value === approvalPreset)?.title ??
                approvalPreset
              }`}
            />
            <div
              className="rounded-xl border border-line bg-surface px-3 py-3"
              data-testid="first-goal-section"
            >
              <Field
                label="First goal (optional)"
                htmlFor="wizard-first-goal"
                hint="If you fill this, Keres creates the first job and runs it right away — no second prompt to remember."
              >
                <Textarea
                  id="wizard-first-goal"
                  value={firstGoal}
                  onChange={(event) => setFirstGoal(event.target.value)}
                  rows={2}
                  placeholder={'e.g. "Check today\'s top stories and summarise them."'}
                  data-testid="wizard-first-goal"
                />
              </Field>
              {firstGoal.trim() ? (
                <div className="mt-2">
                  <Field
                    label="Extra instructions for this first run (optional)"
                    htmlFor="wizard-first-instructions"
                  >
                    <Input
                      id="wizard-first-instructions"
                      value={firstInstructions}
                      onChange={(event) => setFirstInstructions(event.target.value)}
                      placeholder={'e.g. "Only public pages. Don\'t submit forms."'}
                      data-testid="wizard-first-instructions"
                    />
                  </Field>
                </div>
              ) : null}
              <p className="mt-2 text-xs text-faint">
                An automation's goal is per-run — you can give it a different goal every time from
                its page.
              </p>
            </div>
            <div className="rounded-lg bg-surface2 px-3 py-2.5" data-testid="memory-choice">
              <div className="flex items-center justify-between gap-3">
                <span className="text-xs font-medium uppercase tracking-wide text-faint">
                  Memory
                </span>
                <Switch
                  checked={memoryEnabled}
                  onChange={setMemoryEnabled}
                  label="Let this agent remember facts across runs"
                />
              </div>
              {memoryEnabled ? (
                <div className="mt-2 space-y-1.5">
                  <Field
                    label="How long should memories be kept?"
                    htmlFor="wizard-memory-retention"
                  >
                    <select
                      id="wizard-memory-retention"
                      value={memoryRetention}
                      onChange={(event) =>
                        setMemoryRetention(event.target.value as RetentionPreset)
                      }
                      className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text focus-visible:outline-2 focus-visible:outline-brand-500"
                      data-testid="wizard-memory-retention"
                    >
                      <option value="days_30">30 days</option>
                      <option value="days_90">90 days</option>
                      <option value="permanent">Until deleted</option>
                    </select>
                  </Field>
                  <p className="text-xs text-faint">
                    The agent saves only what it decides is durable, you can inspect and delete
                    everything it remembers at any time.
                  </p>
                </div>
              ) : (
                <p className="mt-1 text-xs text-faint">Off — every run starts fresh.</p>
              )}
            </div>
            <details
              className="border-t border-line pt-3"
              onToggle={(event) => setAdvanced((event.target as HTMLDetailsElement).open)}
            >
              <summary className="cursor-pointer text-xs font-medium text-brand-600 dark:text-brand-300">
                Advanced execution limits
              </summary>
              <div className="mt-2 max-w-[260px] space-y-3">
                <Field label={`Max steps (${maxSteps})`} htmlFor="agent-max-steps">
                  <input
                    id="agent-max-steps"
                    type="range"
                    min={5}
                    max={100}
                    value={maxSteps}
                    onChange={(event) => setMaxSteps(Number(event.target.value))}
                    className="w-full"
                  />
                </Field>
                <Field label="Retry budget" htmlFor="agent-max-retries">
                  <select
                    id="agent-max-retries"
                    value={maxRetries}
                    onChange={(event) => setMaxRetries(Number(event.target.value))}
                    className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text focus-visible:outline-2 focus-visible:outline-brand-500"
                  >
                    <option value={0}>No retries — fail fast</option>
                    <option value={1}>1 retry</option>
                    <option value={2}>2 retries (default)</option>
                    <option value={4}>4 retries</option>
                    <option value={8}>8 retries</option>
                  </select>
                </Field>
                <Field label="Observation detail" htmlFor="agent-observation-level">
                  <select
                    id="agent-observation-level"
                    value={observationLevel}
                    onChange={(event) =>
                      setObservationLevel(event.target.value as "standard" | "minimal")
                    }
                    className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text focus-visible:outline-2 focus-visible:outline-brand-500"
                  >
                    <option value="standard">Standard — full page structure</option>
                    <option value="minimal">Minimal — URL and title digest</option>
                  </select>
                </Field>
                <p className="text-xs text-faint">
                  Keres stops the run at the step limit regardless of what the model asks, and
                  shares the retry budget between AI hiccups and interrupted browser sessions.
                </p>
              </div>
            </details>
          </div>
        ) : null}
      </div>
    </Modal>
  );
}

function Review({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-center justify-between gap-4 rounded-lg bg-surface2 px-3 py-2">
      <span className="text-xs font-medium uppercase tracking-wide text-faint">{label}</span>
      <span
        className="truncate font-medium text-text"
        data-testid={`review-${label.toLowerCase()}`}
      >
        {value}
      </span>
    </div>
  );
}
