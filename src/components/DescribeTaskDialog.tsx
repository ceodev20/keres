import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { AlertCircle, FileUp, Loader2, Sparkles } from "lucide-react";

import { Button, Field, Input, Modal, Select, Textarea, toast } from "./ui";
import { WorkspaceFilePicker } from "./WorkspaceFilePicker";
import { profileBrowserLabel } from "../lib/engines";
import { isProviderLive } from "../lib/providers";
import { DESCRIBE_TEMPLATES } from "../lib/describeTemplates";
import { useAgentStore } from "../stores/agentStore";
import { useIntegrationStore } from "../stores/integrationStore";
import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";
import { resolveAgentRoutePreview } from "../services/recordingTask";
import { resolveAgentRouteForProfile, type AgentRoute } from "../services/recordingTask";
import { readTextFile } from "../services/files";
import {
  importWorkflow,
  planWorkflow,
  saveWorkflow,
  subscribeWorkflowPlanProgress,
} from "../services/workflow";
import { toKeresError } from "../lib/errors";
import { extractPromptUrls, workflowExportFromFile } from "../lib/workflowFile";
import type { WorkflowDefinition, WorkflowPlan } from "../types";

type Phase = "form" | "planning" | "plan" | "failed";

function planFromWorkflow(workflow: WorkflowDefinition): WorkflowPlan {
  return {
    schemaVersion: 1,
    knowledgeVersion: 1,
    goal: workflow.goal,
    rules: [],
    steps: workflow.steps.map((step) => step.label || step.kind),
    expectedOutput: undefined,
    variables: workflow.variables ?? [],
    workflow,
    warnings: workflow.warnings ?? [],
    model: "",
    provider: "",
    managed: false,
    visionUsed: false,
    target: "browser",
    apps: [],
    recon: [],
  };
}

function defaultName(prompt: string): string {
  const line = prompt.trim().split("\n")[0] ?? "";
  return line.slice(0, 70) || "New task";
}

/**
 * "Describe it" authoring: turn a description into a reviewed workflow, then
 * save it as a task. The task is run from Task Studio, never from this dialog.
 */
export function DescribeTaskDialog({
  open,
  onClose,
  onCreated,
  initialPrompt = "",
}: {
  open: boolean;
  onClose: () => void;
  onCreated?: () => void;
  /** Test seam: shorter polling. */
  pollMs?: number;
  /** Prefill from Task Studio / a template. */
  initialPrompt?: string;
}) {
  const navigate = useNavigate();
  const profiles = useProfileStore((state) => state.profiles);
  const loadProfiles = useProfileStore((state) => state.load);
  const providers = useAgentStore((state) => state.providers);
  const providersLoaded = useAgentStore((state) => state.providersLoaded);
  const loadProviders = useAgentStore((state) => state.loadProviders);
  const integrationStatus = useIntegrationStore((state) => state.status);
  const integrationAccounts = useIntegrationStore((state) => state.accounts);

  const [phase, setPhase] = useState<Phase>("form");
  const [prompt, setPrompt] = useState("");
  const [name, setName] = useState("");
  const [nameTouched, setNameTouched] = useState(false);
  const [profileId, setProfileId] = useState("");
  const [target, setTarget] = useState<"auto" | "browser" | "apps">("auto");
  const [useConnectedApps, setUseConnectedApps] = useState(false);
  const [planLog, setPlanLog] = useState<string[]>([]);
  const planLogRef = useRef<HTMLUListElement>(null);
  const [planElapsed, setPlanElapsed] = useState(0);
  const [plan, setPlan] = useState<WorkflowPlan | null>(null);
  const [route, setRoute] = useState<AgentRoute | null>(null);
  const [pageUrls, setPageUrls] = useState("");
  const [urlsTouched, setUrlsTouched] = useState(false);
  const [allowVision, setAllowVision] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [failedPlanId, setFailedPlanId] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importPickerOpen, setImportPickerOpen] = useState(false);

  useEffect(() => {
    if (!open) return;
    void useAgentStore.getState().initAgentEvents();
    void loadProfiles();
    void loadProviders();
    void useIntegrationStore.getState().load();
    setPhase("form");
    setError(null);
    setPlan(null);
    setRoute(null);
    setFailedPlanId(null);
    setUrlsTouched(false);
    setAllowVision(true);
    setTarget("auto");
    setUseConnectedApps(false);
    setPlanLog([]);
    void resolveAgentRoutePreview()
      .then((next) => setRoute(next))
      .catch(() => setRoute(null));
    if (initialPrompt.trim()) {
      setPrompt(initialPrompt);
      setPageUrls(extractPromptUrls(initialPrompt).join(", "));
      if (!nameTouched) setName(defaultName(initialPrompt));
    }
  }, [open, initialPrompt, loadProfiles, loadProviders]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (phase !== "planning") return;
    const started = Date.now();
    setPlanElapsed(0);
    const timer = window.setInterval(
      () => setPlanElapsed(Math.floor((Date.now() - started) / 1000)),
      1000,
    );
    return () => window.clearInterval(timer);
  }, [phase]);

  useEffect(() => {
    const list = planLogRef.current;
    if (list) list.scrollTop = list.scrollHeight;
  }, [planLog]);

  useEffect(() => {
    if (!profileId && profiles.length > 0) setProfileId(profiles[0].id);
  }, [profileId, profiles]);

  const providerReady = (providers ?? []).some((provider) => isProviderLive(provider));

  function updatePrompt(next: string) {
    setPrompt(next);
    if (!urlsTouched) setPageUrls(extractPromptUrls(next).join(", "));
    if (!nameTouched) setName(defaultName(next));
  }

  function close() {
    onClose();
  }

  async function createPlan(resumePlanId?: string) {
    if (!prompt.trim() || !profileId) return;
    setError(null);
    setPlan(null);
    setPhase("planning");
    const planId = resumePlanId || `plan_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
    setPlanLog([]);
    let unlisten: (() => void) | undefined;
    try {
      unlisten = await subscribeWorkflowPlanProgress((event) => {
        if (event.planId !== planId) return;
        setPlanLog((current) => [...current, event.message].slice(-60));
      });
      const planningProfile = profileId || profiles[0]?.id || "";
      if (!planningProfile) {
        throw new Error("Create a browser profile first so Keres can host the planner.");
      }
      const resolved = await resolveAgentRouteForProfile(
        planningProfile,
        name || defaultName(prompt),
      );
      setRoute(resolved);
      const agent = resolved.agentId;
      if (!agent) {
        throw new Error(resolved.reason ?? "Connect an AI provider first, then try again.");
      }
      const urls =
        target !== "apps"
          ? pageUrls
              .split(/[,\n]/)
              .map((url) => url.trim())
              .filter(Boolean)
              .slice(0, 4)
          : [];
      const planned = await planWorkflow({
        prompt: prompt.trim(),
        agentId: agent,
        profileId: planningProfile,
        urls,
        allowVision: target !== "apps" && allowVision,
        target,
        planId,
        useConnectedApps,
      });
      setPlan(planned);
      setFailedPlanId(null);
      if (!nameTouched || !name.trim()) setName(planned.workflow.name);
      setPhase("plan");
    } catch (cause) {
      setError(toKeresError(cause).message);
      setFailedPlanId(planId);
      setPhase("failed");
    } finally {
      unlisten?.();
    }
  }

  async function importPlanText(text: string) {
    setImporting(true);
    setError(null);
    try {
      const parsed = JSON.parse(text) as unknown;
      const exported = workflowExportFromFile(parsed);
      const workflow = await importWorkflow(exported.workflow);
      const nextPlan = exported.plan ? { ...exported.plan, workflow } : planFromWorkflow(workflow);
      setPlan(nextPlan);
      setTarget(
        nextPlan.target === "apps" || nextPlan.target === "mixed"
          ? "apps"
          : nextPlan.target === "auto"
            ? "auto"
            : "browser",
      );
      setPrompt(nextPlan.goal);
      setName(workflow.name);
      setPageUrls("");
      setProfileId(workflow.defaultProfileId || profileId || profiles[0]?.id || "");
      setPhase("plan");
      toast("success", "Plan imported. Review it, then create a task.");
    } catch (cause) {
      setError(toKeresError(cause).message || "Could not import this plan.");
      setPhase("form");
    } finally {
      setImporting(false);
      setImportPickerOpen(false);
    }
  }

  async function createPlanTask() {
    if (!plan || saving) return;
    setSaving(true);
    setError(null);
    try {
      await useIntegrationStore.getState().load();
      const usable = new Set(
        useIntegrationStore
          .getState()
          .accounts.filter((account) => account.status === "active" && !account.disabled)
          .map((account) => account.toolkit),
      );
      const missing = plan.apps.filter((app) => !usable.has(app.toolkit));
      if (missing.length > 0) {
        throw new Error(
          `Connect ${missing.map((app) => app.name).join(", ")} under Settings -> External integrations first.`,
        );
      }
      const needsBrowser =
        plan.target === "browser" ||
        plan.target === "mixed" ||
        Boolean(plan.workflow.defaultProfileId);
      const workflowProfile = plan.workflow.defaultProfileId || profileId || profiles[0]?.id || "";
      if (needsBrowser && !workflowProfile) {
        throw new Error("Choose a browser profile before creating this task.");
      }
      const saved = await saveWorkflow({
        ...plan.workflow,
        name: name.trim() || plan.workflow.name || defaultName(prompt),
        goal: plan.goal,
        variables:
          plan.variables.length > 0
            ? plan.variables.map((variable) => ({
                name: variable.name,
                description: variable.description ?? "",
                secret: Boolean(variable.secret),
              }))
            : (plan.workflow.variables ?? []),
        defaultProfileId: needsBrowser ? workflowProfile : null,
        warnings: [...(plan.workflow.warnings ?? []), ...plan.warnings],
      });
      const task = await useTaskStore.getState().createWorkflowTask({
        name: saved.name,
        workflowId: saved.workflowId,
        workflowRevision: saved.revision,
        goal: plan.goal,
      });
      if (!task) {
        throw new Error(useTaskStore.getState().error ?? "Keres could not create the task.");
      }
      toast("success", `Task "${task.name}" created. Review and run it in Task Studio.`);
      onCreated?.();
      onClose();
      navigate(`/tasks/${task.id}/studio`);
    } catch (cause) {
      setError(toKeresError(cause).message);
      setPhase("plan");
    } finally {
      setSaving(false);
    }
  }

  if (!open) return null;

  return (
    <Modal open onClose={close} title="Build with AI" wide>
      {phase === "form" ? (
        <div className="space-y-4">
          <p className="text-xs text-muted">
            Describe the outcome. Keres plans first, shows you the steps, then creates a task you
            can review and run in Task Studio. Choose a browser profile or an external app target.
          </p>
          <Field label="What should Keres do?" htmlFor="describe-prompt">
            <Textarea
              id="describe-prompt"
              value={prompt}
              onChange={(event) => updatePrompt(event.target.value)}
              rows={3}
              placeholder="e.g. Download last month’s invoice and email it to accounting@agency.com"
              data-testid="describe-prompt"
            />
          </Field>
          <div
            className={`flex items-center justify-between gap-3 rounded-xl border px-3 py-2 text-xs ${
              route?.available ? "border-line bg-surface2/60" : "border-warning/40 bg-warning/5"
            }`}
            data-testid="describe-ai-route"
          >
            <span className="min-w-0">
              <span className="block font-medium text-text">
                {route?.mode === "managed"
                  ? "Managed AI"
                  : route?.mode === "byok"
                    ? `${route.providerLabel}${route.model ? ` · ${route.model}` : ""}`
                    : "Checking AI route..."}
              </span>
              <span className="mt-0.5 block text-[11px] text-muted">
                {route?.mode === "managed"
                  ? route.available
                    ? "Uses your plan's AI credits"
                    : (route.reason ?? "Sign in to use Managed AI.")
                  : route?.mode === "byok"
                    ? route.available
                      ? "Your key stays on this machine"
                      : (route.reason ?? "Connect an AI provider first.")
                    : "Keres is checking the AI route."}
              </span>
            </span>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => {
                onClose();
                navigate("/settings");
              }}
            >
              Change
            </Button>
          </div>
          <div className="space-y-2" data-testid="describe-templates">
            <p className="text-xs font-medium text-muted">Or start from a template</p>
            <div className="grid gap-2 sm:grid-cols-2">
              {DESCRIBE_TEMPLATES.map((template) => (
                <button
                  key={template.id}
                  type="button"
                  onClick={() => updatePrompt(template.prompt)}
                  data-testid={`describe-template-${template.id}`}
                  className="rounded-xl border border-line bg-surface2/60 px-3 py-2 text-left transition-colors hover:border-brand-500/40 hover:bg-brand-500/5"
                >
                  <span className="block text-sm font-medium text-text">{template.title}</span>
                  <span className="mt-0.5 block text-[11px] text-muted">
                    {template.description}
                  </span>
                </button>
              ))}
            </div>
          </div>
          {target !== "apps" ? (
            <div className="grid gap-3 sm:grid-cols-2">
              <Field
                label="Pages to read (optional)"
                htmlFor="describe-urls"
                hint="Comma-separated. Keres reads them without submitting forms."
              >
                <Input
                  id="describe-urls"
                  value={pageUrls}
                  onChange={(event) => {
                    setUrlsTouched(true);
                    setPageUrls(event.target.value);
                  }}
                  placeholder="emailnator.com, nairaland.com/register"
                  data-testid="describe-urls"
                />
              </Field>
              <div className="flex items-end pb-2">
                <label className="flex items-start gap-2 text-xs text-muted">
                  <input
                    type="checkbox"
                    checked={allowVision}
                    onChange={(event) => setAllowVision(event.target.checked)}
                    className="mt-0.5"
                    data-testid="describe-allow-vision"
                  />
                  <span>
                    Let the model read page screenshots when it supports vision. Page structure is
                    still used first.
                  </span>
                </label>
              </div>
            </div>
          ) : (
            <div className="rounded-xl border border-line bg-surface2/60 p-3">
              <p className="text-sm font-medium text-text">External app plan</p>
              <p className="mt-1 text-xs text-muted">
                {!useConnectedApps
                  ? "Enable the external-app checkbox to plan with Composio apps."
                  : integrationStatus?.configured
                    ? `${integrationAccounts.filter((account) => account.status === "active" && !account.disabled).length} connected actions available. Keres will show every app that must be connected before running.`
                    : "External integrations are not configured yet. Keres will still plan the workflow and show the setup steps."}
              </p>
              <Button
                size="sm"
                variant="secondary"
                className="mt-2"
                onClick={() => {
                  onClose();
                  navigate("/settings");
                }}
              >
                Manage external apps
              </Button>
            </div>
          )}
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Name" htmlFor="describe-name">
              <Input
                id="describe-name"
                value={name}
                onChange={(event) => {
                  setNameTouched(true);
                  setName(event.target.value);
                }}
                placeholder="e.g. Verify the account email"
                data-testid="describe-name"
              />
            </Field>
            <Field label="Run it on" htmlFor="describe-target">
              <Select
                id="describe-target"
                value={target}
                onChange={(event) => setTarget(event.target.value as "auto" | "browser" | "apps")}
                data-testid="describe-target"
              >
                <option value="auto">Auto detect (recommended)</option>
                <option value="browser">Browser profile</option>
                <option value="apps" disabled={!useConnectedApps}>
                  External app
                </option>
              </Select>
            </Field>
          </div>
          <label
            className="flex items-start gap-2 rounded-xl border border-line bg-surface2/60 px-3 py-2.5 text-xs text-muted"
            title="Uses your connected external apps from Composio. Only app and action names are shared with the AI, never credentials or messages."
          >
            <input
              type="checkbox"
              checked={useConnectedApps}
              onChange={(event) => {
                setUseConnectedApps(event.target.checked);
                if (!event.target.checked && target === "apps") setTarget("auto");
              }}
              className="mt-0.5"
              data-testid="describe-use-apps"
            />
            <span>
              <span className="block font-medium text-text">
                Use my connected external apps (Composio)
              </span>
              <span className="mt-0.5 block text-[11px]">
                When on, Keres can plan actions for connected apps like Slack or Gmail and suggest
                other apps to connect. Only app and action names are shared with the AI ? never
                credentials or messages. Off keeps this plan browser-only.
              </span>
            </span>
          </label>
          {target !== "apps" ? (
            <Field label="Browser profile" htmlFor="describe-profile">
              <Select
                id="describe-profile"
                value={profileId}
                onChange={(event) => setProfileId(event.target.value)}
                data-testid="describe-profile"
              >
                {profiles.length === 0 ? <option value="">No profiles yet</option> : null}
                {profiles.map((profile) => (
                  <option key={profile.id} value={profile.id}>
                    {profile.name} · {profileBrowserLabel(profile)}
                  </option>
                ))}
              </Select>
            </Field>
          ) : null}
          <p className="text-[11px] text-faint">
            {route?.mode !== "managed" && providersLoaded && !providerReady
              ? "No AI provider is connected. Connect one under Workflows → AI providers; the other task modes still work without AI."
              : "Keres plans first. Nothing is submitted or changed until you review and run the plan."}
          </p>
          {error ? (
            <p
              className="rounded-lg border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger"
              role="alert"
            >
              {error}
            </p>
          ) : null}
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Button variant="ghost" onClick={close}>
                Cancel
              </Button>
              <Button
                variant="secondary"
                onClick={() => setImportPickerOpen(true)}
                disabled={importing}
                data-testid="describe-import"
              >
                <FileUp size={13} aria-hidden="true" />
                {importing ? "Importing..." : "Import plan"}
              </Button>
            </div>
            <Button
              onClick={() => void createPlan()}
              disabled={
                !prompt.trim() ||
                (target === "browser" && !profileId) ||
                (target === "apps" && !useConnectedApps) ||
                (route ? !route.available : !providerReady)
              }
              data-testid="describe-start"
            >
              <Sparkles size={13} aria-hidden="true" /> Create plan
            </Button>
          </div>
        </div>
      ) : null}

      {phase === "planning" ? (
        <div className="space-y-4">
          <div className="flex items-center gap-2 text-sm font-medium text-text">
            <Loader2 size={15} className="animate-spin text-brand-500" aria-hidden="true" />
            Planning the workflow...{" "}
            {planElapsed > 0 ? `(${Math.floor(planElapsed / 60)}m ${planElapsed % 60}s)` : ""}
          </div>
          <p className="text-xs text-muted">
            {target === "apps"
              ? "Keres is checking your external apps and building a reviewed plan."
              : pageUrls.trim()
                ? "Keres is reading the pages without submitting forms, then building a reviewed plan."
                : "Keres is turning your description into a reviewed workflow plan."}
            {planElapsed > 15 ? " The AI can retry up to 3 times; Keres is still working." : ""}
          </p>
          {planLog.length > 0 ? (
            <ul
              ref={planLogRef}
              className="max-h-48 space-y-1 overflow-y-auto rounded-xl border border-line bg-surface2/50 p-3 text-[11px] text-muted"
              data-testid="describe-plan-log"
            >
              {planLog.map((line, index) => (
                <li key={`${index}-${line}`} className="flex gap-2">
                  <span className="text-faint">{index + 1}.</span>
                  <span>{line}</span>
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ) : null}

      {phase === "plan" && plan ? (
        <div className="space-y-4" data-testid="describe-plan">
          <div className="flex items-start justify-between gap-3">
            <div>
              <p className="text-sm font-semibold text-text">{plan.workflow.name}</p>
              <p className="mt-1 text-xs text-muted">
                {plan.managed ? "Managed AI" : `${plan.provider} / ${plan.model}`}
                {plan.managed
                  ? ""
                  : plan.visionUsed
                    ? " / visual page reading on"
                    : " / page structure only"}
              </p>
            </div>
          </div>

          {plan.recon.length > 0 ? (
            <div className="space-y-2 rounded-xl border border-line bg-surface2/60 p-3">
              <p className="text-xs font-semibold text-text">Pages read</p>
              <div className="flex gap-2 overflow-x-auto">
                {plan.recon.map((page) => (
                  <div
                    key={page.url}
                    className="min-w-36 flex-1 rounded-lg border border-line bg-surface p-2 text-[11px]"
                  >
                    <p className="truncate font-medium text-text">{page.title || page.url}</p>
                    <p className="truncate text-faint">{page.url}</p>
                    {page.error ? (
                      <p className="mt-1 text-danger">{page.error}</p>
                    ) : page.screenshot ? (
                      <img
                        src={`data:${page.screenshot.mime};base64,${page.screenshot.base64}`}
                        alt={`Page preview for ${page.url}`}
                        className="mt-1 h-20 w-full rounded object-cover"
                      />
                    ) : null}
                  </div>
                ))}
              </div>
            </div>
          ) : null}

          {plan.apps.length > 0 ? (
            <div className="space-y-2 rounded-xl border border-line bg-surface2/60 p-3">
              <p className="text-xs font-semibold text-text">External apps</p>
              {plan.apps.map((app) => (
                <div key={app.toolkit} className="rounded-lg border border-line bg-surface p-2.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-sm font-medium text-text">{app.name}</span>
                    <span
                      className={app.connected ? "text-xs text-success" : "text-xs text-warning"}
                    >
                      {app.connected ? "Connected" : "Needs connection"}
                    </span>
                  </div>
                  {app.actions.length > 0 ? (
                    <p className="mt-1 text-[11px] text-faint">{app.actions.join(", ")}</p>
                  ) : null}
                  {!app.connected ? (
                    <>
                      <ul className="mt-1 space-y-0.5 text-[11px] text-muted">
                        {app.setup.map((line) => (
                          <li key={line}>{line}</li>
                        ))}
                      </ul>
                      <Button
                        size="sm"
                        variant="secondary"
                        className="mt-2"
                        onClick={() => {
                          onClose();
                          navigate("/settings");
                        }}
                      >
                        Connect {app.name}
                      </Button>
                    </>
                  ) : null}
                </div>
              ))}
            </div>
          ) : null}

          <div className="space-y-2">
            <p className="text-xs font-semibold uppercase tracking-wide text-muted">Goal</p>
            <p className="text-sm text-text">{plan.goal}</p>
          </div>

          {plan.rules.length > 0 ? (
            <div className="space-y-1">
              <p className="text-xs font-semibold uppercase tracking-wide text-muted">Rules</p>
              <ul className="space-y-1 text-xs text-muted">
                {plan.rules.map((rule) => (
                  <li key={rule}>- {rule}</li>
                ))}
              </ul>
            </div>
          ) : null}

          <div className="space-y-2">
            <p className="text-xs font-semibold uppercase tracking-wide text-muted">Subtasks</p>
            <ol className="space-y-2">
              {plan.workflow.steps.map((step, index) => (
                <li
                  key={`${index}-${step.seq}`}
                  className="rounded-lg border border-line bg-surface2/60 px-3 py-2"
                >
                  <p className="text-xs font-medium text-text">
                    {index + 1}. {step.label?.trim() || step.value || step.kind}
                  </p>
                  <p className="mt-0.5 text-[11px] text-muted">
                    {step.kind === "ai"
                      ? "AI subtask"
                      : step.kind === "script"
                        ? "Smart step"
                        : step.kind}
                    {step.variable ? ` ? outputs ${step.variable}` : ""}
                  </p>
                  {step.meta?.doneWhen ? (
                    <p className="mt-1 text-[11px] text-faint">Done when: {step.meta.doneWhen}</p>
                  ) : null}
                  {step.kind === "script" && step.script?.source ? (
                    <div className="mt-1.5 space-y-1">
                      {step.meta?.capabilities ? (
                        <p className="text-[10px] uppercase tracking-wide text-faint">
                          Capabilities: {step.meta.capabilities}
                        </p>
                      ) : null}
                      <pre className="max-h-28 overflow-auto rounded bg-surface px-2 py-1.5 text-[10px] leading-relaxed text-muted">
                        {step.script.source}
                      </pre>
                    </div>
                  ) : null}
                </li>
              ))}
            </ol>
          </div>

          {plan.variables.length > 0 ? (
            <div className="space-y-1">
              <p className="text-xs font-semibold uppercase tracking-wide text-muted">Inputs</p>
              <ul className="space-y-1 text-xs text-muted">
                {plan.variables.map((variable) => (
                  <li key={variable.name}>
                    {variable.name}: {variable.description || "required"}
                    {variable.secret ? " (secret)" : ""}
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          {plan.warnings.length > 0 ? (
            <div className="space-y-1 rounded-xl border border-warning/40 bg-warning/5 p-3">
              <p className="text-xs font-semibold text-warning-strong">Review before running</p>
              <ul className="space-y-1 text-xs text-muted">
                {plan.warnings.map((warning) => (
                  <li key={warning}>- {warning}</li>
                ))}
              </ul>
            </div>
          ) : null}

          <Field label="Task name" htmlFor="describe-task-name">
            <Input
              id="describe-task-name"
              value={name}
              onChange={(event) => setName(event.target.value)}
              data-testid="describe-task-name"
            />
          </Field>

          <p className="rounded-lg border border-line bg-surface2/60 px-3 py-2 text-xs text-muted">
            Creating the task saves these steps. Nothing runs yet ? review and run it in Task
            Studio.
          </p>

          {error ? (
            <p
              className="rounded-lg border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger"
              role="alert"
            >
              {error}
            </p>
          ) : null}

          <div className="flex flex-wrap items-center justify-between gap-2">
            <Button variant="ghost" onClick={() => setPhase("form")}>
              Change brief
            </Button>
            <div className="flex gap-2">
              <Button
                variant="secondary"
                onClick={() => void createPlan()}
                disabled={!prompt.trim()}
              >
                <Sparkles size={12} aria-hidden="true" /> Regenerate
              </Button>
              <Button
                onClick={() => void createPlanTask()}
                disabled={saving || !name.trim()}
                data-testid="describe-create-task"
              >
                {saving ? <Loader2 size={13} className="animate-spin" aria-hidden="true" /> : null}
                {saving ? "Creating task..." : "Create task"}
              </Button>
            </div>
          </div>
        </div>
      ) : null}

      {phase === "failed" ? (
        <div className="space-y-4">
          <div className="flex items-start gap-2 rounded-lg border border-danger/40 bg-danger/5 p-3">
            <AlertCircle size={15} className="mt-0.5 shrink-0 text-danger" aria-hidden="true" />
            <p className="text-xs text-danger" role="alert">
              {error ?? "The plan did not finish."}
            </p>
          </div>
          {planLog.length > 0 ? (
            <ul
              ref={planLogRef}
              className="max-h-48 space-y-1 overflow-y-auto rounded-xl border border-line bg-surface2/50 p-3 text-[11px] text-muted"
            >
              {planLog.map((line, index) => (
                <li key={`failed-${index}-${line}`}>{line}</li>
              ))}
            </ul>
          ) : null}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={close}>
              Close
            </Button>
            {plan ? (
              <Button onClick={() => setPhase("plan")} data-testid="describe-back-to-plan">
                Back to plan
              </Button>
            ) : null}
            {failedPlanId ? (
              <Button
                variant="secondary"
                onClick={() => void createPlan(failedPlanId)}
                data-testid="describe-continue-plan"
              >
                <Sparkles size={12} aria-hidden="true" /> Continue planning
              </Button>
            ) : null}
            <Button onClick={() => setPhase("form")} data-testid="describe-try-again">
              <Sparkles size={12} aria-hidden="true" /> Start over
            </Button>
          </div>
        </div>
      ) : null}
      {importPickerOpen ? (
        <WorkspaceFilePicker
          title="Import plan from workspace"
          onClose={() => setImportPickerOpen(false)}
          onPick={() => undefined}
          entryFilter={(entry) =>
            entry.name.endsWith(".keres-workflow.json") || entry.name.endsWith(".json")
          }
          onPickRel={(rel) => {
            void readTextFile(rel)
              .then((file) => importPlanText(file.content))
              .catch((cause) => setError(toKeresError(cause).message));
          }}
        />
      ) : null}
    </Modal>
  );
}
