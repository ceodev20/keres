import { useEffect, useMemo, useRef, useState } from "react";
import { AlertCircle, CheckCircle2, Loader2, Play, Sparkles, Square } from "lucide-react";

import { Button, Field, Input, Modal, Select, Textarea, toast } from "./ui";
import { isProviderLive } from "../lib/providers";
import { toolLabel } from "../lib/toolLabels";
import { DESCRIBE_TEMPLATES } from "../lib/describeTemplates";
import { useAgentStore } from "../stores/agentStore";
import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";
import { cancelAgent, getExecution, runningExecutions, runAgent } from "../services/agent";
import { listRecordings } from "../services/recording";
import { resolveAgentForProfile } from "../services/recordingTask";
import { openTaskRecordingAsWorkflow } from "../services/taskRecordingToWorkflow";
import { activateTask, createTask } from "../services/task";
import { ensureWorkflow } from "../services/workflow";
import { toKeresError } from "../lib/errors";
import type { ExecutionRecord, TaskRecording } from "../types";

type Phase = "form" | "running" | "review" | "failed";

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function defaultName(prompt: string): string {
  const line = prompt.trim().split("\n")[0] ?? "";
  return line.slice(0, 70) || "New task";
}

/**
 * "Describe it" authoring (ADR-073): run an agent once in the chosen profile,
 * let it work visibly, then save the captured steps as a replayable task.
 * The first run uses the model; later replays run the compiled recording.
 */
export function DescribeTaskDialog({
  open,
  onClose,
  onCreated,
  pollMs = 1200,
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
  const profiles = useProfileStore((state) => state.profiles);
  const loadProfiles = useProfileStore((state) => state.load);
  const providers = useAgentStore((state) => state.providers);
  const providersLoaded = useAgentStore((state) => state.providersLoaded);
  const loadProviders = useAgentStore((state) => state.loadProviders);
  const activity = useAgentStore((state) => state.activity);
  const approvals = useAgentStore((state) => state.approvals);
  const loadApprovals = useAgentStore((state) => state.loadApprovals);
  const decideApproval = useAgentStore((state) => state.decideApproval);

  const [phase, setPhase] = useState<Phase>("form");
  const [prompt, setPrompt] = useState("");
  const [name, setName] = useState("");
  const [nameTouched, setNameTouched] = useState(false);
  const [profileId, setProfileId] = useState("");
  const [executionId, setExecutionId] = useState<string | null>(null);
  const [agentId, setAgentId] = useState<string | null>(null);
  const [record, setRecord] = useState<TaskRecording | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const cancelled = useRef(false);

  useEffect(() => {
    if (!open) return;
    void useAgentStore.getState().initAgentEvents();
    void loadProfiles();
    void loadProviders();
    void loadApprovals();
    setPhase("form");
    setError(null);
    setRecord(null);
    setExecutionId(null);
    cancelled.current = false;
    if (initialPrompt.trim()) {
      setPrompt(initialPrompt);
      if (!nameTouched) setName(defaultName(initialPrompt));
    }
  }, [open, initialPrompt, loadProfiles, loadProviders, loadApprovals]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!profileId && profiles.length > 0) setProfileId(profiles[0].id);
  }, [profileId, profiles]);

  const providerReady = (providers ?? []).some((provider) => isProviderLive(provider));
  const selectedProfile = profiles.find((profile) => profile.id === profileId);
  const timeline = useMemo(() => {
    if (!executionId) return [];
    return (activity ?? [])
      .filter((entry) => entry.executionId === executionId)
      .slice(0, 12)
      .reverse();
  }, [activity, executionId]);
  const pendingApprovals = useMemo(
    () => (approvals ?? []).filter((approval) => approval.executionId === executionId),
    [approvals, executionId],
  );

  function updatePrompt(next: string) {
    setPrompt(next);
    if (!nameTouched) setName(defaultName(next));
  }

  function close() {
    if (phase === "running" && executionId) {
      cancelled.current = true;
      void cancelAgent(executionId).catch(() => undefined);
    }
    onClose();
  }

  async function waitForFinish(agent: string, execution: string): Promise<TaskRecording | null> {
    const deadline = Date.now() + 15 * 60 * 1000;
    let finished = false;
    while (Date.now() < deadline) {
      await sleep(pollMs);
      if (cancelled.current) return null;
      try {
        const running = await runningExecutions();
        if (!running.some((entry) => entry.executionId === execution)) {
          finished = true;
          break;
        }
      } catch {
        // Transient read; retry on the next tick.
      }
    }
    if (cancelled.current) return null;
    if (!finished) throw new Error("The run is taking too long. Stop it and try again.");

    let result: ExecutionRecord | null = null;
    for (let attempt = 0; attempt < 5; attempt += 1) {
      try {
        result = await getExecution(agent, execution);
        break;
      } catch {
        await sleep(pollMs);
      }
    }
    if (!result) throw new Error("Keres finished but could not read the run result.");
    if (result.status !== "completed") {
      throw new Error(
        result.failure?.message ?? `The run ${String(result.status).replace(/_/g, " ")}.`,
      );
    }

    for (let attempt = 0; attempt < 10; attempt += 1) {
      const recordings = await listRecordings();
      const found = recordings.find((candidate) => candidate.sourceExecutionId === execution);
      if (found) {
        if (found.status !== "completed") {
          throw new Error("The run was only partly captured, so it cannot be replayed yet.");
        }
        return found;
      }
      await sleep(pollMs);
    }
    throw new Error("The run finished but its steps were not saved. Try again.");
  }

  async function start() {
    if (!prompt.trim() || !profileId) return;
    setError(null);
    setRecord(null);
    setExecutionId(null);
    setAgentId(null);
    cancelled.current = false;
    setPhase("running");
    try {
      const agent = await resolveAgentForProfile(profileId, name || defaultName(prompt));
      if (!agent) {
        throw new Error("Connect an AI provider first (Workflows → AI providers), then try again.");
      }
      setAgentId(agent);
      const started = await runAgent(agent, prompt.trim());
      setExecutionId(started.executionId);
      const captured = await waitForFinish(agent, started.executionId);
      if (!captured) return;
      setRecord(captured);
      setPhase("review");
    } catch (cause) {
      setError(toKeresError(cause).message);
      setPhase("failed");
    }
  }

  async function stop() {
    if (!executionId) return;
    cancelled.current = true;
    try {
      await cancelAgent(executionId);
    } catch {
      // Best effort; the dialog still releases.
    }
    setError("Stopped. Nothing was saved.");
    setPhase("failed");
  }

  async function save() {
    if (!record || !agentId) return;
    setSaving(true);
    try {
      // Populate the canonical store before the task is created. Agent Script
      // steps (rhai_step) replay through the canonical workflow, while legacy
      // recordings stay on compiled playback.
      let workflow = null;
      try {
        workflow = await ensureWorkflow(record.recordingId);
      } catch {
        /* legacy recording remains usable */
      }
      const hasScriptStep = record.steps.some((step) => step.tool === "rhai_step");
      const useWorkflow = Boolean(hasScriptStep && workflow);
      const task = await createTask({
        name: name.trim() || defaultName(prompt),
        description: "",
        agentId,
        goal: prompt.trim(),
        instructions: "",
        executionTarget: useWorkflow ? "workflow" : "recording",
        recordingId: useWorkflow ? null : record.recordingId,
        workflowId: useWorkflow ? workflow!.workflowId : null,
        workflowRevision: useWorkflow ? workflow!.revision : null,
      });
      await activateTask(task.id);
      if (!workflow) {
        toast("info", `Task "${task.name}" was created, but its workflow copy could not be saved.`);
      }
      await useTaskStore.getState().load();
      toast(
        "success",
        `Task "${task.name}" created. It will replay without the AI where possible.`,
      );
      onCreated?.();
      onClose();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setSaving(false);
    }
  }

  function editSteps() {
    if (!record) return;
    try {
      const conversion = openTaskRecordingAsWorkflow(record);
      toast(
        "success",
        conversion.skipped > 0
          ? `Opened the steps in the recorder � ${conversion.skipped} planning steps were skipped.`
          : "Opened the steps in the recorder.",
      );
      onClose();
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not open the steps.");
    }
  }

  if (!open) return null;

  return (
    <Modal open onClose={close} title="Describe it" wide>
      {phase === "form" ? (
        <div className="space-y-4">
          <p className="text-xs text-muted">
            Tell Keres what you want. It does it once in the browser, then saves the steps so future
            runs are fast and cheap.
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
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="Name" htmlFor="describe-name">
              <Input
                id="describe-name"
                value={name}
                onChange={(event) => {
                  setNameTouched(true);
                  setName(event.target.value);
                }}
                placeholder="e.g. Verify the Nairaland email"
                data-testid="describe-name"
              />
            </Field>
            <Field label="Run it on" htmlFor="describe-profile">
              <Select
                id="describe-profile"
                value={profileId}
                onChange={(event) => setProfileId(event.target.value)}
                data-testid="describe-profile"
              >
                {profiles.length === 0 ? <option value="">No profiles yet</option> : null}
                {profiles.map((profile) => (
                  <option key={profile.id} value={profile.id}>
                    {profile.name}
                  </option>
                ))}
              </Select>
            </Field>
          </div>
          <p className="text-[11px] text-faint">
            {providersLoaded && !providerReady
              ? "No AI provider is connected. Connect one under Workflows → AI providers; the other task modes still work without AI."
              : "Keres does one AI run now. Saved replays use the AI only for steps that genuinely need judgment."}
          </p>
          {error ? (
            <p
              className="rounded-lg border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger"
              role="alert"
            >
              {error}
            </p>
          ) : null}
          <div className="flex items-center justify-between">
            <Button variant="ghost" onClick={close}>
              Cancel
            </Button>
            <Button
              onClick={() => void start()}
              disabled={!prompt.trim() || !profileId || !providerReady}
              data-testid="describe-start"
            >
              <Play size={13} aria-hidden="true" /> Start
            </Button>
          </div>
        </div>
      ) : null}

      {phase === "running" ? (
        <div className="space-y-4">
          <div className="flex items-center gap-2 text-sm font-medium text-text">
            <Loader2 size={15} className="animate-spin text-brand-500" aria-hidden="true" />
            Working in {selectedProfile?.name ?? "the browser"}…
          </div>
          <p className="text-xs text-muted">
            Watch the browser. You can stop at any time — nothing is saved until you approve it.
          </p>
          <ul className="max-h-52 space-y-1.5 overflow-y-auto" data-testid="describe-timeline">
            {timeline.length === 0 ? (
              <li className="text-xs text-faint">Starting…</li>
            ) : (
              timeline.map((entry) => (
                <li key={entry.id} className="flex items-start gap-2 text-xs text-muted">
                  <span
                    aria-hidden="true"
                    className="mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full bg-brand-500"
                  />
                  <span>{entry.message}</span>
                </li>
              ))
            )}
          </ul>
          {pendingApprovals.map((approval) => (
            <div
              key={approval.id}
              className="space-y-2 rounded-lg border border-warning/40 bg-warning/10 p-3"
              data-testid={`describe-approval-${approval.id}`}
            >
              <p className="text-xs font-medium text-text">
                Keres needs approval to {toolLabel(approval.tool).toLowerCase()} ({approval.risk})
              </p>
              <p className="text-xs text-muted">{approval.reason}</p>
              <div className="flex gap-2">
                <Button
                  size="sm"
                  onClick={() => void decideApproval(approval.id, true)}
                  data-testid={`describe-approve-${approval.id}`}
                >
                  Approve
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => void decideApproval(approval.id, false)}
                >
                  Deny
                </Button>
              </div>
            </div>
          ))}
          <div className="flex justify-end">
            <Button variant="secondary" onClick={() => void stop()} data-testid="describe-stop">
              <Square size={12} aria-hidden="true" /> Stop
            </Button>
          </div>
        </div>
      ) : null}

      {phase === "review" && record ? (
        <div className="space-y-4">
          <div className="flex items-center gap-2 text-sm font-medium text-text">
            <CheckCircle2 size={16} className="text-success" aria-hidden="true" />
            Done — here’s what Keres did
          </div>
          <ul className="max-h-48 space-y-1.5 overflow-y-auto text-xs text-muted">
            {record.steps.slice(0, 8).map((step) => (
              <li key={`${step.seq}-${step.tool}`} className="flex items-start gap-2">
                <span
                  aria-hidden="true"
                  className={`mt-1.5 h-1.5 w-1.5 shrink-0 rounded-full ${
                    step.status === "completed" ? "bg-success" : "bg-warning"
                  }`}
                />
                <span>
                  {toolLabel(step.tool)}
                  {step.status !== "completed" ? ` (${step.status})` : ""}
                </span>
              </li>
            ))}
            {record.steps.length > 8 ? (
              <li className="text-faint">+ {record.steps.length - 8} more</li>
            ) : null}
          </ul>
          <p className="text-xs text-muted">
            {record.steps.length} captured steps. Future runs replay this recording; only steps that
            need judgment call the AI.
          </p>
          <Field label="Task name" htmlFor="describe-review-name">
            <Input
              id="describe-review-name"
              value={name}
              onChange={(event) => setName(event.target.value)}
              data-testid="describe-review-name"
            />
          </Field>
          {error ? (
            <p
              className="rounded-lg border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger"
              role="alert"
            >
              {error}
            </p>
          ) : null}
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex gap-2">
              <Button variant="ghost" onClick={() => setPhase("form")}>
                Try again
              </Button>
              <Button
                variant="secondary"
                onClick={editSteps}
                data-testid="describe-edit-steps"
                title="Open the captured steps in the recorder to review and edit them"
              >
                Edit steps
              </Button>
            </div>
            <div className="flex gap-2">
              <Button variant="ghost" onClick={close}>
                Discard
              </Button>
              <Button
                onClick={() => void save()}
                disabled={saving || !name.trim()}
                data-testid="describe-save"
              >
                {saving ? "Saving…" : "Save as task"}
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
              {error ?? "The run did not finish."}
            </p>
          </div>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={close}>
              Close
            </Button>
            <Button onClick={() => setPhase("form")} data-testid="describe-try-again">
              <Sparkles size={12} aria-hidden="true" /> Try again
            </Button>
          </div>
        </div>
      ) : null}
    </Modal>
  );
}
