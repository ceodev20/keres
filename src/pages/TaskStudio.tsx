import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import {
  AppWindow,
  ArrowLeft,
  ChevronDown,
  ChevronRight,
  ListChecks,
  Loader2,
  MousePointer2,
  Play,
  Sparkles,
  Trash2,
  Wand2,
  Zap,
} from "lucide-react";

import { CaptureSetupDialog } from "../components/CaptureSetupDialog";
import { DescribeTaskDialog } from "../components/DescribeTaskDialog";
import { HumanRecorder, type HumanRecorderHandle } from "../components/HumanRecorder";
import { NewTaskDialog } from "../components/NewTaskDialog";
import { StepComposerDialog } from "../components/StepComposerDialog";
import { Button, Card, CardBody, Input, toast } from "../components/ui";
import { toKeresError } from "../lib/errors";
import { collectStepVariables, KIND_LABEL, newStep } from "../lib/humanFlow";
import { actionGroupSummary, groupTimelineSteps } from "../lib/taskTimeline";
import type { TimelineStep } from "../lib/taskTimeline";
import { useRecorderSession } from "../hooks/useRecorderSession";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { useProfileStore } from "../stores/profileStore";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useTaskStore } from "../stores/taskStore";
import type { WorkflowDefinition } from "../types";
import { runAutomationSoon } from "../services/automation";
import { generateScriptSource } from "../services/humanRecording";
import { saveWorkflow } from "../services/workflow";

function firstLine(text: string): string {
  return (
    text
      .split("\n")
      .map((line) => line.trim())
      .find(Boolean) ?? ""
  );
}

/**
 * Outcome-first task authoring (ADR-073/074).
 *
 * This is deliberately not a recorder. The primary action is "Ask Keres";
 * capturing browser steps is an optional shortcut, and building manually uses
 * the same draft. The richer timeline/Finish surfaces land on top of this
 * start screen.
 */
export function TaskStudio() {
  const navigate = useNavigate();
  const developerMode = useDeveloperMode();
  const openRecorder = useHumanRecorderOverlay((state) => state.openFor);
  const draft = useHumanRecorderDraft();
  const prompt = "";
  const [mode, setMode] = useState<"choose" | "describe" | "capture" | "saved">("choose");
  const [savedOpen, setSavedOpen] = useState(false);
  const [askOpen, setAskOpen] = useState(false);
  const [creating, setCreating] = useState(false);
  const [replaying, setReplaying] = useState(false);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [showRouter, setShowRouter] = useState(false);
  const [freeBusy, setFreeBusy] = useState<number | null>(null);
  const [captureMode, setCaptureMode] = useState(false);
  const [captureProfileId, setCaptureProfileId] = useState<string | null>(null);
  const [captureStartUrl, setCaptureStartUrl] = useState<string | null>(null);
  const [captureSetupOpen, setCaptureSetupOpen] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const recorderRef = useRef<HumanRecorderHandle | null>(null);
  const captureStartedRef = useRef(false);
  const profiles = useProfileStore((state) => state.profiles);
  const {
    sessionId,
    pageId,
    loading: sessionLoading,
  } = useRecorderSession(captureMode ? captureProfileId : null);
  const {
    sessionId: authorSessionId,
    pageId: authorPageId,
  } = useRecorderSession(showRouter ? draft.profileId : null);
  const captureProfile = profiles.find((profile) => profile.id === captureProfileId) ?? null;

  useEffect(() => {
    void useProfileStore.getState().load();
  }, []);

  const hasDraft = draft.steps.length > 0;
  const grouped = useMemo(() => groupTimelineSteps(draft.steps as TimelineStep[]), [draft.steps]);
  const variables = useMemo(() => collectStepVariables(draft.steps), [draft.steps]);

  function beginCapture(profileId: string, startUrl: string | null, taskName: string) {
    const profile = profiles.find((candidate) => candidate.id === profileId) ?? null;
    if (!profile) return;
    setCaptureSetupOpen(false);
    setActionError(null);
    captureStartedRef.current = false;
    setCaptureStartUrl(startUrl);
    draft.setProfile(profile.id);
    draft.setName(taskName.trim() || firstLine(prompt) || `Capture - ${profile.name}`);
    setCaptureProfileId(profile.id);
    setCaptureMode(true);
    if (!profile.runtimeId) {
      void useProfileStore.getState().launch(profile.id);
    }
  }

  function finishCapture() {
    recorderRef.current?.stop();
    setCaptureMode(false);
    setCaptureStartUrl(null);
    setMode("choose");
    toast("success", "Capture finished - review the timeline and create the task.");
  }

  useEffect(() => {
    if (!captureMode || !sessionId || !pageId || captureStartedRef.current) return;
    captureStartedRef.current = true;
    void (async () => {
      try {
        if (captureStartUrl) {
          const result = await runAutomationSoon(
            sessionId,
            {
              type: "navigate",
              pageId,
              url: captureStartUrl,
              waitUntil: "LOAD",
            },
            30000,
          );
          if (result.status !== "COMPLETED") {
            throw new Error(result.error?.message ?? "Could not open the start URL.");
          }
          if (draft.steps.length === 0) {
            draft.addStep(
              newStep("navigate", {
                url: captureStartUrl,
                label: `Open ${captureStartUrl}`,
                pageUrl: captureStartUrl,
              }),
            );
          } else {
            toast("info", "Start URL opened; your existing draft steps were kept unchanged.");
          }
        }
        recorderRef.current?.start();
      } catch (cause) {
        const message = toKeresError(cause).message;
        setActionError(message);
        toast("error", message);
        setCaptureMode(false);
      }
    })();
  }, [captureMode, sessionId, pageId, captureStartUrl, draft]);

  async function makeFree(seq: number) {
    const step = draft.steps.find((item) => item.seq === seq);
    const task = step?.value?.trim() || step?.label?.trim();
    if (!step || !task || freeBusy !== null) return;
    setFreeBusy(seq);
    try {
      const result = await generateScriptSource(
        task,
        draft.varValues,
        null,
        null,
        draft.profileId,
        { mode: "create" },
      );
      if (result.error || !result.source || !result.hash) {
        toast(
          "error",
          result.error ??
            "This step still needs judgment, so it will keep using AI. No fake free step was added.",
        );
        return;
      }
      draft.updateStep(seq, {
        kind: "script",
        label: task.slice(0, 120),
        script: {
          source: result.source,
          version: 1,
          verifiedOutputHash: result.hash,
          batch: null,
        },
        variable: step.variable?.trim() || `smart_${seq}`,
      });
      toast("success", "This step was proved and now runs free.");
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setFreeBusy(null);
    }
  }

  async function runDraft() {
    if (!draft.profileId || replaying) return;
    setReplaying(true);
    setActionError(null);
    try {
      const result = await useHumanRecordingStore
        .getState()
        .replayDraft(draft.profileId, draft.steps, draft.name, draft.aiFixBudget);
      if (!result) {
        throw new Error(useHumanRecordingStore.getState().error ?? "Replay failed.");
      }
      if (result.error) {
        setActionError(result.error);
        toast("error", result.error);
      } else {
        toast("success", `Ran ${result.completed}/${result.total} steps.`);
      }
    } catch (cause) {
      const message = toKeresError(cause).message || "Replay failed.";
      setActionError(message);
      toast("error", message);
    } finally {
      setReplaying(false);
    }
  }

  async function finishDraft() {
    if (!hasDraft || creating) return;
    const name = draft.name.trim() || firstLine(prompt) || "New task";
    const goal = prompt.trim() || name;
    setCreating(true);
    setActionError(null);
    try {
      const workflow: WorkflowDefinition = {
        schemaVersion: 1,
        workflowId: "",
        revision: 1,
        name,
        goal,
        source: { kind: "human" },
        steps: draft.steps,
        variables: [],
        settings: { aiFixBudget: draft.aiFixBudget ?? null },
        requirements: {},
        defaultProfileId: draft.profileId,
        warnings: [],
        createdAtMs: 0,
        updatedAtMs: 0,
      };
      const saved = await saveWorkflow(workflow);
      const task = await useTaskStore.getState().createWorkflowTask({
        name,
        workflowId: saved.workflowId,
        workflowRevision: saved.revision,
        goal,
      });
      if (!task) {
        throw new Error(useTaskStore.getState().error ?? "Could not create the task.");
      }
      toast("success", `Task "${task.name}" created.`);
      navigate("/agents");
    } catch (cause) {
      const message = toKeresError(cause).message || "Could not create the task.";
      setActionError(message);
      toast("error", message);
    } finally {
      setCreating(false);
    }
  }

  return (
    <div className="mx-auto max-w-4xl space-y-6" data-testid="task-studio">
      <div className="flex items-center justify-between gap-3">
        <Link
          to="/agents"
          className="inline-flex items-center gap-1.5 text-sm font-medium text-muted transition-colors hover:text-text"
        >
          <ArrowLeft size={14} aria-hidden="true" />
          Tasks
        </Link>
        <span className="text-xs text-faint">Everything stays on this machine.</span>
      </div>

      <div>
        <p className="text-sm font-medium text-brand-600 dark:text-brand-300">New task</p>
        <h1 className="mt-1 text-2xl font-semibold tracking-tight text-text">New task</h1>
        <p className="mt-1 max-w-2xl text-sm text-muted">
          Choose how Keres should learn this task. One method at a time, then review before saving.
        </p>
      </div>

      {mode === "choose" && !hasDraft ? (
        <div className="space-y-3" data-testid="task-studio-methods">
          <div className="grid gap-3 sm:grid-cols-2">
            <button
              type="button"
              onClick={() => {
                setMode("describe");
                setAskOpen(true);
              }}
              data-testid="task-studio-describe"
              className="rounded-2xl border border-brand-500/40 bg-gradient-to-b from-brand-500/10 to-surface p-4 text-left transition-colors hover:border-brand-500"
            >
              <span className="flex items-center gap-2 text-sm font-semibold text-text">
                <Sparkles size={15} className="text-brand-500" aria-hidden="true" />
                Describe the outcome
                <span className="ml-auto rounded-full bg-brand-500/10 px-2 py-0.5 text-[10px] font-medium text-brand-600 dark:text-brand-300">
                  Recommended
                </span>
              </span>
              <span className="mt-1.5 block text-xs leading-relaxed text-muted">
                Tell Keres what to do. It runs once in a real browser, then saves the steps as a
                reusable task.
              </span>
            </button>
            <button
              type="button"
              onClick={() => {
                setMode("capture");
                setCaptureSetupOpen(true);
              }}
              data-testid="task-studio-capture"
              className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500/40 hover:bg-surface2"
            >
              <span className="flex items-center gap-2 text-sm font-semibold text-text">
                <MousePointer2 size={15} className="text-brand-500" aria-hidden="true" />
                Capture it yourself
              </span>
              <span className="mt-1.5 block text-xs leading-relaxed text-muted">
                Record your own clicks in a browser you control. Best when you already know the
                exact path.
              </span>
            </button>
            <button
              type="button"
              onClick={() => {
                setMode("saved");
                setSavedOpen(true);
              }}
              data-testid="task-studio-saved"
              className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500/40 hover:bg-surface2"
            >
              <span className="flex items-center gap-2 text-sm font-semibold text-text">
                <ListChecks size={15} className="text-brand-500" aria-hidden="true" />
                Use a saved capture
              </span>
              <span className="mt-1.5 block text-xs leading-relaxed text-muted">
                Start from a browser flow you already recorded, then name it and save it as a task.
              </span>
            </button>
            {developerMode ? (
              <button
                type="button"
                onClick={() => openRecorder(null)}
                data-testid="task-studio-build"
                className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500/40 hover:bg-surface2"
              >
                <span className="flex items-center gap-2 text-sm font-semibold text-text">
                  <ListChecks size={15} className="text-brand-500" aria-hidden="true" />
                  Open the full recorder
                </span>
                <span className="mt-1.5 block text-xs leading-relaxed text-muted">
                  Developer Mode: use the complete recorder and step editor.
                </span>
              </button>
            ) : null}
          </div>
          <p className="text-xs text-faint">
            Pick one method. You can always add steps, test, and schedule the task after it is
            saved.
          </p>
        </div>
      ) : null}

      {mode !== "choose" && !hasDraft ? (
        <div className="flex items-center gap-3" data-testid="task-studio-method-header">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              setAskOpen(false);
              setCaptureSetupOpen(false);
              setSavedOpen(false);
              setMode("choose");
            }}
          >
            <ArrowLeft size={13} aria-hidden="true" /> Change method
          </Button>
          <span className="text-xs text-muted">
            {mode === "describe"
              ? "Describe the outcome"
              : mode === "capture"
                ? "Capture your own steps"
                : "Use a saved capture"}
          </span>
        </div>
      ) : null}

      {captureMode ? (
        <div
          className="flex flex-wrap items-center gap-x-2 gap-y-1 rounded-xl border border-brand-500/30 bg-brand-500/5 px-3 py-2 text-xs"
          data-testid="task-studio-capture-mode"
        >
          <span className="h-2 w-2 rounded-full bg-brand-500" aria-hidden="true" />
          <span className="font-medium text-text">
            Capture is live in {captureProfile?.name ?? "the browser"}.
          </span>
          <span className="text-muted">
            {sessionId && pageId
              ? "Use the Keres pill in the browser to pause or finish."
              : sessionLoading
                ? "Starting the browser..."
                : "Waiting for the browser to be ready..."}
          </span>
        </div>
      ) : null}

      {actionError ? (
        <p
          className="rounded-xl border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger"
          role="alert"
          data-testid="task-studio-error"
        >
          {actionError}
        </p>
      ) : null}

      {captureMode && sessionId && pageId && captureProfileId ? (
        <HumanRecorder
          ref={recorderRef}
          captureOnly
          profileId={captureProfileId}
          sessionId={sessionId}
          pageId={pageId}
          onSaved={() => undefined}
          onClose={finishCapture}
          onStopped={() => {
            setCaptureMode(false);
            setCaptureStartUrl(null);
          }}
        />
      ) : null}

      {hasDraft ? (
        <Card data-testid="task-studio-draft">
          <CardBody className="space-y-3">
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <p className="text-sm font-semibold text-text">Draft ready</p>
                <p className="mt-0.5 text-xs text-muted">
                  {draft.steps.length} step{draft.steps.length === 1 ? "" : "s"} captured. Review,
                  test, then create the task.
                </p>
              </div>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  variant="primary"
                  size="sm"
                  onClick={() => setShowRouter(true)}
                  data-testid="task-studio-add-step"
                >
                  <Wand2 size={12} aria-hidden="true" />
                  Add step
                </Button>
                {developerMode ? (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => openRecorder(draft.profileId)}
                    data-testid="task-studio-open-draft"
                  >
                    Open in recorder
                  </Button>
                ) : null}
              </div>
            </div>
            <Input
              value={draft.name}
              onChange={(event) => draft.setName(event.target.value)}
              placeholder="Task name"
              data-testid="task-studio-draft-name"
            />

            <div className="space-y-2" data-testid="task-studio-timeline">
              {grouped.map((item) => {
                if (item.type === "actions") {
                  const open = expanded[item.key] ?? item.steps.length <= 3;
                  return (
                    <div
                      key={item.key}
                      className="overflow-hidden rounded-xl border border-line bg-surface2/50"
                    >
                      <button
                        type="button"
                        onClick={() => setExpanded((prev) => ({ ...prev, [item.key]: !open }))}
                        className="flex w-full items-center gap-2 px-3 py-2 text-left transition-colors hover:bg-surface2"
                        data-testid={`timeline-group-${item.key}`}
                      >
                        {open ? (
                          <ChevronDown size={13} className="text-faint" aria-hidden="true" />
                        ) : (
                          <ChevronRight size={13} className="text-faint" aria-hidden="true" />
                        )}
                        <MousePointer2 size={13} className="text-brand-500" aria-hidden="true" />
                        <span className="min-w-0 flex-1 truncate text-xs font-medium text-text">
                          {actionGroupSummary(item.steps, (kind) => KIND_LABEL[kind])}
                        </span>
                        <span className="text-[11px] text-faint">
                          {item.steps.length} action{item.steps.length === 1 ? "" : "s"}
                        </span>
                      </button>
                      {open ? (
                        <ul className="divide-y divide-line border-t border-line">
                          {item.steps.map((step, index) => (
                            <li key={step.seq} className="flex items-center gap-2 px-3 py-1.5">
                              <span className="w-5 shrink-0 text-[10px] text-faint">
                                {index + 1}
                              </span>
                              <span className="min-w-0 flex-1 truncate text-xs text-muted">
                                {step.label?.trim() || KIND_LABEL[step.kind]}
                              </span>
                              <button
                                type="button"
                                onClick={() => draft.removeStep(step.seq)}
                                className="rounded p-1 text-faint hover:bg-surface2 hover:text-danger"
                                aria-label="Remove step"
                              >
                                <Trash2 size={12} />
                              </button>
                            </li>
                          ))}
                        </ul>
                      ) : null}
                    </div>
                  );
                }
                const step = item.step;
                const Icon =
                  step.kind === "ai"
                    ? Sparkles
                    : step.kind === "script"
                      ? Zap
                      : step.kind === "app"
                        ? AppWindow
                        : ListChecks;
                return (
                  <div
                    key={item.key}
                    className="flex items-start gap-2 rounded-xl border border-line bg-surface px-3 py-2"
                    data-testid={`timeline-step-${step.seq}`}
                  >
                    <span className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-lg bg-brand-500/10 text-brand-500">
                      <Icon size={13} aria-hidden="true" />
                    </span>
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-xs font-medium text-text">
                        {step.label?.trim() || KIND_LABEL[step.kind]}
                      </p>
                      <p className="mt-0.5 text-[11px] text-muted">
                        {KIND_LABEL[step.kind]}
                        {step.kind === "script"
                          ? " - runs free"
                          : step.kind === "ai"
                            ? " - uses AI"
                            : step.kind === "app"
                              ? " - uses your app"
                              : ""}
                        {step.variable ? ` - ${step.variable}` : ""}
                      </p>
                    </div>
                    <div className="flex items-center gap-1">
                      {step.kind === "ai" ? (
                        <button
                          type="button"
                          onClick={() => void makeFree(step.seq)}
                          disabled={freeBusy !== null}
                          className="inline-flex items-center gap-1 rounded-lg border border-line px-2 py-1 text-[11px] font-medium text-muted hover:bg-surface2 hover:text-text disabled:opacity-50"
                          data-testid={`timeline-make-free-${step.seq}`}
                          title="Try to replace this AI step with a verified Smart step that runs free"
                        >
                          {freeBusy === step.seq ? (
                            <Loader2 size={11} className="animate-spin" aria-hidden="true" />
                          ) : (
                            <Wand2 size={11} aria-hidden="true" />
                          )}
                          Make free
                        </button>
                      ) : null}
                      <button
                        type="button"
                        onClick={() => draft.removeStep(step.seq)}
                        className="rounded p-1 text-faint hover:bg-surface2 hover:text-danger"
                        aria-label="Remove step"
                      >
                        <Trash2 size={12} />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>

            {!draft.profileId ? (
              <p className="text-xs text-warning-strong dark:text-warning">
                This draft has no profile yet. Open it in the recorder and choose the browser it
                should run in.
              </p>
            ) : null}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-[11px] text-faint">
                {draft.steps.length} step{draft.steps.length === 1 ? "" : "s"}
              </span>
              <div className="flex items-center gap-2">
                <Button
                  variant="secondary"
                  onClick={() => void runDraft()}
                  disabled={!draft.profileId || replaying}
                  data-testid="task-studio-try-draft"
                >
                  {replaying ? (
                    <Loader2 size={14} className="animate-spin" aria-hidden="true" />
                  ) : (
                    <Play size={14} aria-hidden="true" />
                  )}
                  {replaying ? "Running..." : "Try it"}
                </Button>
                <Button
                  onClick={() => void finishDraft()}
                  disabled={creating}
                  data-testid="task-studio-create-draft"
                >
                  {creating ? "Creating..." : "Create task"}
                </Button>
              </div>
            </div>
          </CardBody>
        </Card>
      ) : null}

      <CaptureSetupDialog
        open={captureSetupOpen}
        profiles={profiles}
        initialProfileId={draft.profileId}
        onClose={() => {
          setCaptureSetupOpen(false);
          if (!captureMode) setMode("choose");
        }}
        onStart={beginCapture}
        onCreateProfile={() => navigate("/profiles?new=1")}
      />

      <StepComposerDialog
        open={showRouter}
        onClose={() => setShowRouter(false)}
        profileId={draft.profileId}
        sessionId={authorSessionId}
        pageId={authorPageId}
        variables={variables}
        varValues={draft.varValues}
        nextSeq={draft.steps.length + 1}
        onAdd={(steps, produced) => {
          if (produced && Object.keys(produced).length) {
            draft.setVarValues({ ...draft.varValues, ...produced });
          }
          for (const step of steps) draft.addStep(step);
        }}
      />

      <DescribeTaskDialog
        open={askOpen}
        initialPrompt={prompt}
        onClose={() => {
          setAskOpen(false);
          if (!hasDraft) setMode("choose");
        }}
        onCreated={() => {
          setAskOpen(false);
          navigate("/agents");
        }}
      />

      <NewTaskDialog
        open={savedOpen}
        allowSchedule={false}
        onClose={() => {
          setSavedOpen(false);
          setMode("choose");
        }}
        onCreated={() => {
          setSavedOpen(false);
          setMode("choose");
          navigate("/agents");
        }}
        onRecordNew={() => {
          setSavedOpen(false);
          setMode("capture");
          setCaptureSetupOpen(true);
        }}
      />
    </div>
  );
}
