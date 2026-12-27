import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import {
  AppWindow,
  ArrowLeft,
  Bell,
  ChevronDown,
  ChevronRight,
  Eye,
  ListChecks,
  Loader2,
  MousePointer2,
  Pencil,
  Play,
  Sparkles,
  Square,
  Trash2,
  Upload,
  Wand2,
  Zap,
} from "lucide-react";

import { AlertStepDialog } from "../components/AlertStepDialog";
import { CaptureSetupDialog } from "../components/CaptureSetupDialog";
import { DescribeTaskDialog } from "../components/DescribeTaskDialog";
import { HumanRecorder, type HumanRecorderHandle } from "../components/HumanRecorder";
import { NewTaskDialog } from "../components/NewTaskDialog";
import { StepComposerDialog } from "../components/StepComposerDialog";
import { TaskStepEditor } from "../components/TaskStepEditor";
import { WatchWizard } from "../components/WatchWizard";
import { WorkspaceFilePicker } from "../components/WorkspaceFilePicker";
import { Button, Card, CardBody, Input, Modal, Switch, toast } from "../components/ui";
import { toKeresError } from "../lib/errors";
import { workflowFromDownloadedFile } from "../lib/workflowFile";
import {
  collectStepVariables,
  findUnresolvedStepVariables,
  KIND_LABEL,
  newStep,
} from "../lib/humanFlow";
import { actionGroupSummary, groupTimelineSteps } from "../lib/taskTimeline";
import type { TimelineStep } from "../lib/taskTimeline";
import { useRecorderSession } from "../hooks/useRecorderSession";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { useAuthoringBridge } from "../stores/authoringBridgeStore";
import { controlAuthoringCapture, updateAuthoringDraft } from "../services/authoring";
import { useProfileStore } from "../stores/profileStore";
import { useHumanRecordingStore } from "../stores/humanRecordingStore";
import { useTaskStore } from "../stores/taskStore";
import { useWatchStore } from "../stores/watchStore";
import type {
  HumanStep,
  PromotedCandidate,
  TaskDefinition,
  TriggerSampleField,
  WorkflowDefinition,
} from "../types";
import { runAutomationSoon } from "../services/automation";
import { getTask, updateTask } from "../services/task";
import { listTaskTriggers } from "../services/triggers";
import {
  applyWorkflowPromotion,
  ensureWorkflow,
  getWorkflow,
  importWorkflow,
  previewWorkflowPromotion,
  saveWorkflow,
} from "../services/workflow";
import { readTextFile } from "../services/files";
import { createAlertOnlyWatchTask } from "../services/watchTask";

const BROWSER_KINDS = new Set<HumanStep["kind"]>([
  "navigate",
  "click",
  "doubleClick",
  "hover",
  "fill",
  "type",
  "select",
  "press",
  "scroll",
  "extract",
  "upload",
  "screenshot",
  "tabOpen",
  "tabSwitch",
  "tabClose",
  "clipboardCopy",
  "clipboardPaste",
]);

function stepsNeedBrowser(steps: HumanStep[]): boolean {
  return steps.some((step) => {
    if (BROWSER_KINDS.has(step.kind)) return true;
    if (step.kind === "script") {
      return /browser_|page_source|page_html|http_get_sniffed/i.test(step.script?.source ?? "");
    }
    if (step.kind === "ai") {
      return /https?:\/\/|web ?page|website|browser|navigate|click/i.test(step.value ?? "");
    }
    return false;
  });
}

function firstLine(text: string): string {
  return (
    text
      .split("\n")
      .map((line) => line.trim())
      .find(Boolean) ?? ""
  );
}

function formatCreated(ms: number | null | undefined): string {
  if (!ms || ms <= 0) return "Creation time unavailable";
  return new Date(ms).toLocaleString([], {
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
}

function isTerminalStatus(status: TaskDefinition["status"]): boolean {
  return status === "completed" || status === "failed" || status === "cancelled";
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
  const { taskId } = useParams<{ taskId?: string }>();
  const developerMode = useDeveloperMode();
  const openRecorder = useHumanRecorderOverlay((state) => state.openFor);
  const draft = useHumanRecorderDraft();
  const prompt = "";
  const [mode, setMode] = useState<"choose" | "describe" | "capture" | "saved" | "studio">(() =>
    draft.steps.length > 0 ? "capture" : "choose",
  );
  const [savedOpen, setSavedOpen] = useState(false);
  const [askOpen, setAskOpen] = useState(false);
  const [creating, setCreating] = useState(false);
  const [replaying, setReplaying] = useState(false);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const [showRouter, setShowRouter] = useState(false);
  const [showAlert, setShowAlert] = useState(false);
  const [showWatchWizard, setShowWatchWizard] = useState(false);
  const [alertOnlyBusy, setAlertOnlyBusy] = useState(false);
  const [captureMode, setCaptureMode] = useState(false);
  const [captureProfileId, setCaptureProfileId] = useState<string | null>(null);
  const [captureStartUrl, setCaptureStartUrl] = useState<string | null>(null);
  const [captureSetupOpen, setCaptureSetupOpen] = useState(false);
  const [watchAfterCreate, setWatchAfterCreate] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [editingStep, setEditingStep] = useState<HumanStep | null>(null);
  const [studioTask, setStudioTask] = useState<TaskDefinition | null>(null);
  const [triggerFields, setTriggerFields] = useState<TriggerSampleField[]>([]);
  const [studioWorkflow, setStudioWorkflow] = useState<WorkflowDefinition | null>(null);
  const [studioLoading, setStudioLoading] = useState(false);
  const [savedSnapshot, setSavedSnapshot] = useState("");
  const [runningTask, setRunningTask] = useState(false);
  const [promotions, setPromotions] = useState<PromotedCandidate[]>([]);
  const [promotionLoading, setPromotionLoading] = useState(false);
  const [promotionError, setPromotionError] = useState<string | null>(null);
  const [promotionPreview, setPromotionPreview] = useState<PromotedCandidate | null>(null);
  const [applyingPromotion, setApplyingPromotion] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importPickerOpen, setImportPickerOpen] = useState(false);
  const recorderRef = useRef<HumanRecorderHandle | null>(null);
  const captureStartedRef = useRef(false);
  const skipPromotionReload = useRef(false);
  const profiles = useProfileStore((state) => state.profiles);
  useEffect(() => {
    setWatchAfterCreate(Boolean(draft.watchDraft));
  }, [draft.watchDraft]);
  const externalCapture = useAuthoringBridge((state) =>
    state.capture?.status === "capturing" || state.capture?.status === "paused"
      ? state.capture
      : null,
  );
  const externalDraftId = useAuthoringBridge((state) => state.activeDraftId);
  const externalOwnerKind = useAuthoringBridge((state) => state.draft?.owner?.kind ?? null);
  const lastAuthoringEvent = useAuthoringBridge((state) => state.lastEvent);
  const recorderSession = useRecorderSession(
    externalCapture ? null : captureMode ? captureProfileId : null,
  );
  const sessionId = externalCapture?.sessionId ?? recorderSession.sessionId;
  const pageId = externalCapture?.pageId ?? recorderSession.pageId;
  const sessionLoading = recorderSession.loading;
  const syncedDraftRef = useRef("");
  useEffect(() => {
    if (!externalCapture) return;
    if (externalCapture.profileId) {
      setCaptureProfileId(externalCapture.profileId);
      draft.setProfile(externalCapture.profileId);
    }
    setCaptureStartUrl(externalCapture.startUrl ?? null);
    setCaptureMode(true);
  }, [
    externalDraftId,
    externalCapture?.profileId,
    externalCapture?.sessionId,
    externalCapture?.pageId,
  ]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (lastAuthoringEvent === "capture_stopped") {
      setCaptureMode(false);
      setCaptureStartUrl(null);
    }
  }, [lastAuthoringEvent]);
  useEffect(() => {
    if (!externalDraftId || externalOwnerKind !== "mcp") return;
    const key = JSON.stringify({ name: draft.name, steps: draft.steps });
    if (key === syncedDraftRef.current) return;
    const timer = window.setTimeout(() => {
      syncedDraftRef.current = key;
      const state = useAuthoringBridge.getState();
      void updateAuthoringDraft(externalDraftId, state.draft?.revision ?? null, {
        name: draft.name,
        steps: draft.steps,
      }).catch(() => {
        /* stale revision or read-only draft: the next event refreshes the view */
      });
    }, 800);
    return () => window.clearTimeout(timer);
  }, [draft.name, draft.steps, externalDraftId, externalOwnerKind]);
  const { sessionId: authorSessionId, pageId: authorPageId } = useRecorderSession(
    showRouter || showAlert ? draft.profileId : null,
  );
  const captureProfile = profiles.find((profile) => profile.id === captureProfileId) ?? null;

  useEffect(() => {
    void useProfileStore.getState().load();
  }, []);

  useEffect(() => {
    if (!taskId) {
      setStudioTask(null);
      setStudioWorkflow(null);
      setTriggerFields([]);
      setSavedSnapshot("");
      return;
    }
    let cancelled = false;
    setStudioLoading(true);
    void (async () => {
      try {
        let task = await getTask(taskId);
        if (cancelled) return;
        let workflow: WorkflowDefinition | null = null;
        if (task.workflowId) {
          workflow = await getWorkflow(task.workflowId);
        } else if (task.recordingId) {
          // Older tasks referenced a recording. Canonicalize it once, then
          // point the task at the workflow so Studio and Run use the same
          // steps instead of a compiled recording that Studio cannot open.
          try {
            workflow = await ensureWorkflow(task.recordingId);
            task = await updateTask(task.id, {
              name: task.name,
              description: task.description,
              agentId: task.agentId,
              goal: task.goal,
              instructions: task.instructions,
              priority: task.priority,
              outputPolicy: task.outputPolicy,
              delivery: task.delivery ?? null,
              executionTarget: "workflow",
              constraints: task.constraints,
              retry: task.retry,
              dependsOn: task.dependsOn,
              workflowId: workflow.workflowId,
              workflowRevision: workflow.revision,
              watches: task.watches ?? [],
            });
            toast("info", "This older task was upgraded to the current workflow format.");
          } catch {
            throw new Error(
              "This older task does not have a workflow copy. Recreate it from its recording.",
            );
          }
        }
        if (!workflow) throw new Error("This task has no workflow steps.");
        const steps = workflow.steps as unknown as typeof draft.steps;
        const name = workflow.name || task.name;
        const profileId = workflow.defaultProfileId ?? task.watches?.[0]?.profileId ?? "";
        if (cancelled) return;
        draft.setProfile(profileId || null);
        draft.setName(name);
        draft.setSteps(steps);
        setStudioTask(task);
        void listTaskTriggers(task.id)
          .then((triggers) =>
            setTriggerFields(triggers.flatMap((trigger) => trigger.sampleFields).slice(0, 60)),
          )
          .catch(() => setTriggerFields([]));
        setSavedSnapshot(JSON.stringify({ name, profileId: profileId || null, steps }));
        setMode("studio");
      } catch (cause) {
        if (!cancelled) {
          toast("error", toKeresError(cause).message || "Could not open this task in Studio.");
        }
      } finally {
        if (!cancelled) setStudioLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [taskId]);

  const hasDraft = draft.steps.length > 0;
  const needsBrowser = useMemo(() => stepsNeedBrowser(draft.steps as HumanStep[]), [draft.steps]);
  const liveTask = useTaskStore((state) =>
    studioTask ? state.tasks.find((task) => task.id === studioTask.id) : undefined,
  );
  const draftSnapshot = useMemo(
    () =>
      JSON.stringify({
        name: draft.name,
        profileId: draft.profileId || null,
        steps: draft.steps,
      }),
    [draft.name, draft.profileId, draft.steps],
  );
  const isDirty = Boolean(studioTask && savedSnapshot && draftSnapshot !== savedSnapshot);
  const aiSteps = useMemo(
    () => (draft.steps as HumanStep[]).filter((step) => step.kind === "ai"),
    [draft.steps],
  );
  const liveStatus = liveTask?.status;
  const taskRunning =
    runningTask ||
    ["queued", "running", "retrying", "cancelling"].includes(
      liveStatus ?? studioTask?.status ?? "",
    );

  useEffect(() => {
    if (!studioTask?.workflowId || !liveStatus || !isTerminalStatus(liveStatus)) return;
    if (skipPromotionReload.current) {
      skipPromotionReload.current = false;
      return;
    }
    setRunningTask(false);
    let cancelled = false;
    setPromotionLoading(true);
    setPromotionError(null);
    void previewWorkflowPromotion(studioTask.workflowId)
      .then((candidates) => {
        if (!cancelled) setPromotions(candidates);
      })
      .catch((cause) => {
        if (cancelled) return;
        setPromotions([]);
        const message = toKeresError(cause).message;
        setPromotionError(
          liveStatus === "completed" ? message : "Run the task successfully to review AI steps.",
        );
      })
      .finally(() => {
        if (!cancelled) setPromotionLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [studioTask?.workflowId, liveStatus, liveTask?.updatedAtMs]);

  const grouped = useMemo(() => groupTimelineSteps(draft.steps as TimelineStep[]), [draft.steps]);
  const variables = useMemo(() => collectStepVariables(draft.steps), [draft.steps]);
  const unresolvedVariables = useMemo(
    () => findUnresolvedStepVariables(draft.steps as HumanStep[]),
    [draft.steps],
  );
  const alertVariables = useMemo(
    () =>
      draft.watchDraft
        ? [...variables, "event_text", "event_href", "event_url", "event_title", "event_time"]
        : variables,
    [variables, draft.watchDraft],
  );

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

  function startNewTask() {
    draft.clear();
    setStudioTask(null);
    setStudioWorkflow(null);
    setSavedSnapshot("");
    setPromotions([]);
    setActionError(null);
    setMode("choose");
    navigate("/create");
  }

  function unresolvedMessage(): string {
    const names = [...new Set(unresolvedVariables.map((item) => item.name))];
    const first = unresolvedVariables[0];
    return `Step ${first?.seq ?? "?"} needs ${names
      .map((name) => `{{${name}}}`)
      .join(
        ", ",
      )}, but no earlier step produces them. Add a Smart step before that step to generate these values.`;
  }

  async function runDraft() {
    if (!draft.profileId || replaying) return;
    setReplaying(true);
    setActionError(null);
    try {
      const result = await useHumanRecordingStore
        .getState()
        .replayDraft(draft.profileId ?? "", draft.steps, draft.name, draft.aiFixBudget);
      if (!result) {
        throw new Error(useHumanRecordingStore.getState().error ?? "Replay failed.");
      }
      if (result.error) {
        setActionError(result.error);
        toast("error", result.error);
      } else {
        toast("success", `Ran ${result.completed}/${result.total} steps.`);
        if (!captureMode && draft.profileId) {
          beginCapture(draft.profileId, null, draft.name);
          toast("info", "Pill attached — continue recording from the page.");
        }
      }
    } catch (cause) {
      const message = toKeresError(cause).message || "Replay failed.";
      setActionError(message);
      toast("error", message);
    } finally {
      setReplaying(false);
    }
  }

  async function saveDraft(runAfter = false): Promise<TaskDefinition | null> {
    if (!hasDraft || creating) return null;
    const name = draft.name.trim() || studioTask?.name || firstLine(prompt) || "New task";
    const goal = studioWorkflow?.goal || studioTask?.goal || prompt.trim() || name;
    setCreating(true);
    setActionError(null);
    try {
      const workflow: WorkflowDefinition = {
        schemaVersion: 1,
        workflowId: studioWorkflow?.workflowId ?? studioTask?.workflowId ?? "",
        revision: (studioWorkflow?.revision ?? 0) + 1,
        name,
        goal,
        source: studioWorkflow?.source ?? { kind: "human" },
        steps: draft.steps,
        variables: studioWorkflow?.variables ?? [],
        settings: studioWorkflow?.settings ?? { aiFixBudget: draft.aiFixBudget ?? null },
        requirements: studioWorkflow?.requirements ?? {},
        defaultProfileId: needsBrowser ? draft.profileId : null,
        warnings: studioWorkflow?.warnings ?? [],
        createdAtMs: studioWorkflow?.createdAtMs ?? 0,
        updatedAtMs: 0,
      };
      const saved = await saveWorkflow(workflow);
      setStudioWorkflow(saved);
      if (studioTask) {
        draft.setSteps(saved.steps as unknown as typeof draft.steps);
        const updated = await updateTask(studioTask.id, {
          name,
          description: studioTask.description,
          agentId: studioTask.agentId,
          goal,
          instructions: studioTask.instructions,
          priority: studioTask.priority,
          outputPolicy: studioTask.outputPolicy,
          delivery: studioTask.delivery ?? null,
          executionTarget: "workflow",
          constraints: studioTask.constraints,
          retry: studioTask.retry,
          dependsOn: studioTask.dependsOn,
          workflowId: saved.workflowId,
          workflowRevision: saved.revision,
          watches: studioTask.watches ?? [],
        });
        setStudioTask(updated);
        await useTaskStore.getState().load();
        setSavedSnapshot(
          JSON.stringify({
            name,
            profileId: draft.profileId || null,
            steps: saved.steps,
          }),
        );
        toast("success", `Saved "${name}" as revision ${saved.revision}.`);
        if (runAfter) await runTaskNow(updated);
        return updated;
      }
      const watch =
        watchAfterCreate && draft.watchDraft
          ? { ...draft.watchDraft, watcherId: `watch_${Date.now()}` }
          : null;
      const task = await useTaskStore.getState().createWorkflowTask({
        name,
        workflowId: saved.workflowId,
        workflowRevision: saved.revision,
        goal,
        ...(watch ? { watches: [watch] } : {}),
      });
      if (!task) {
        throw new Error(useTaskStore.getState().error ?? "Could not create the task.");
      }
      if (watch) {
        const armed = await useWatchStore.getState().arm(task.id);
        if (!armed) {
          toast(
            "error",
            useWatchStore.getState().error ??
              "Task created, but the watch could not start. Open the task to start it.",
          );
        }
      }
      draft.clear();
      toast(
        "success",
        watch ? `Task "${task.name}" created and watching.` : `Task "${task.name}" created.`,
      );
      navigate(`/tasks/${task.id}/studio`);
      return task;
    } catch (cause) {
      const message = toKeresError(cause).message || "Could not create the task.";
      setActionError(message);
      toast("error", message);
      return null;
    } finally {
      setCreating(false);
    }
  }

  async function runTaskNow(task: TaskDefinition) {
    setRunningTask(true);
    setPromotions([]);
    setPromotionPreview(null);
    setPromotionError(null);
    const started = await useTaskStore.getState().run(task.id);
    if (!started) {
      setRunningTask(false);
      toast("error", useTaskStore.getState().error ?? "The task could not start.");
      return;
    }
    toast("info", `Running "${task.name}". The result will appear here.`);
  }

  async function runTask() {
    if (!studioTask || taskRunning) return;
    if (isDirty) {
      await saveDraft(true);
      return;
    }
    await runTaskNow(studioTask);
  }

  async function stopTask() {
    if (!studioTask || !taskRunning) return;
    const stopped = await useTaskStore.getState().cancel(studioTask.id);
    if (!stopped) {
      toast("error", useTaskStore.getState().error ?? "Could not stop the task.");
      return;
    }
    toast("info", `Stopping "${studioTask.name}"...`);
  }

  async function applyPromotion() {
    if (!studioTask?.workflowId || !promotionPreview || applyingPromotion) return;
    setApplyingPromotion(true);
    try {
      const saved = await applyWorkflowPromotion(studioTask.workflowId, promotionPreview.stepSeq);
      const updated = await updateTask(studioTask.id, {
        name: studioTask.name,
        description: studioTask.description,
        agentId: studioTask.agentId,
        goal: studioTask.goal,
        instructions: studioTask.instructions,
        priority: studioTask.priority,
        outputPolicy: studioTask.outputPolicy,
        delivery: studioTask.delivery ?? null,
        executionTarget: "workflow",
        constraints: studioTask.constraints,
        retry: studioTask.retry,
        dependsOn: studioTask.dependsOn,
        workflowId: saved.workflowId,
        workflowRevision: saved.revision,
        watches: studioTask.watches ?? [],
      });
      setStudioWorkflow(saved);
      setStudioTask(updated);
      draft.setSteps(saved.steps as unknown as typeof draft.steps);
      setSavedSnapshot(
        JSON.stringify({
          name: saved.name,
          profileId: draft.profileId || null,
          steps: saved.steps,
        }),
      );
      setPromotions((current) =>
        current.filter((candidate) => candidate.stepSeq !== promotionPreview.stepSeq),
      );
      setPromotionPreview(null);
      skipPromotionReload.current = true;
      await useTaskStore.getState().load();
      toast("success", `AI step ${promotionPreview.stepSeq} now runs deterministically.`);
    } catch (cause) {
      toast("error", toKeresError(cause).message);
    } finally {
      setApplyingPromotion(false);
    }
  }

  async function createAlertOnlyTask() {
    const watch = draft.watchDraft;
    if (!watch || !draft.profileId || alertOnlyBusy) return;
    setAlertOnlyBusy(true);
    setActionError(null);
    try {
      const task = await createAlertOnlyWatchTask({
        profileId: draft.profileId,
        label: draft.name.trim() || "this page",
        watch: { ...watch, watcherId: `watch_${Date.now()}` },
      });
      draft.clear();
      toast("success", `Watching ${task.name.replace(/^Watch:\s*/, "")}.`);
      navigate("/agents");
    } catch (cause) {
      const message = toKeresError(cause).message || "Could not start the alert.";
      setActionError(message);
      toast("error", message);
    } finally {
      setAlertOnlyBusy(false);
    }
  }

  async function importWorkflowText(text: string) {
    if (importing) return;
    setImporting(true);
    setActionError(null);
    try {
      const parsed = JSON.parse(text) as unknown;
      const workflow = await importWorkflow(workflowFromDownloadedFile(parsed));
      const task = await useTaskStore.getState().createWorkflowTask({
        name: workflow.name,
        workflowId: workflow.workflowId,
        workflowRevision: workflow.revision,
        goal: workflow.goal,
      });
      if (!task) {
        throw new Error(
          useTaskStore.getState().error ?? "The workflow imported, but no task was created.",
        );
      }
      toast("success", `Imported "${workflow.name}" as a task.`);
      navigate(`/tasks/${task.id}/studio`);
    } catch (cause) {
      const message = toKeresError(cause).message || "Could not import that workflow.";
      setActionError(message);
      toast("error", message);
    } finally {
      setImporting(false);
      setImportPickerOpen(false);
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
        <div className="flex items-center gap-2">
          <span className="hidden text-xs text-faint sm:inline">
            Everything stays on this machine.
          </span>
          <Button
            size="sm"
            variant="secondary"
            disabled={importing}
            onClick={() => setImportPickerOpen(true)}
            data-testid="task-studio-import"
          >
            {importing ? <Loader2 size={12} className="animate-spin" /> : <Upload size={12} />}
            Import
          </Button>
          <Button size="sm" variant="secondary" onClick={startNewTask}>
            <ListChecks size={12} /> New task
          </Button>
        </div>
      </div>

      <div>
        <p className="text-sm font-medium text-brand-600 dark:text-brand-300">
          {studioTask ? "Task Studio" : "New task"}
        </p>
        <h1 className="mt-1 text-2xl font-semibold tracking-tight text-text">
          {studioTask ? studioTask.name : "New task"}
        </h1>
        <p className="mt-1 max-w-2xl text-sm text-muted">
          {studioTask
            ? "Review the steps, run the task, change anything, then save a new revision."
            : "Choose how Keres should learn this task. One method at a time, then review before saving."}
        </p>
        {studioTask ? (
          <p className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted">
            <span>Created {formatCreated(studioTask.createdAtMs)}</span>
            <span>Revision {studioTask.workflowRevision ?? 1}</span>
            {liveTask ? (
              <span className="capitalize">{liveTask.status.replace(/_/g, " ")}</span>
            ) : null}
          </p>
        ) : null}
        {studioLoading ? (
          <p className="mt-2 flex items-center gap-2 text-xs text-muted">
            <Loader2 size={12} className="animate-spin" /> Opening this task...
          </p>
        ) : null}
      </div>

      {mode === "choose" ? (
        <div className="space-y-3" data-testid="task-studio-methods">
          <div className="grid gap-3 sm:grid-cols-2">
            <button
              type="button"
              onClick={() => {
                setMode("describe");
                setAskOpen(true);
              }}
              data-testid="task-studio-describe"
              className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500/40 hover:bg-surface2"
            >
              <span className="flex items-center gap-2 text-sm font-semibold text-text">
                <Sparkles size={15} className="text-brand-500" aria-hidden="true" />
                Build with AI
              </span>
              <span className="mt-1.5 block text-xs leading-relaxed text-muted">
                Describe it. Keres plans the steps and creates a task you can review and run in
                Studio.
              </span>
            </button>
            <button
              type="button"
              onClick={() => {
                setMode("capture");
                setCaptureSetupOpen(true);
              }}
              data-testid="task-studio-capture"
              className="rounded-2xl border border-brand-500/40 bg-gradient-to-b from-brand-500/10 to-surface p-4 text-left transition-colors hover:border-brand-500 sm:order-first"
            >
              <span className="flex items-center gap-2 text-sm font-semibold text-text">
                <MousePointer2 size={15} className="text-brand-500" aria-hidden="true" />
                Capture it yourself
                <span className="ml-auto rounded-full bg-brand-500/10 px-2 py-0.5 text-[10px] font-medium text-brand-600 dark:text-brand-300">
                  Recommended
                </span>
              </span>
              <span className="mt-1.5 block text-xs leading-relaxed text-muted">
                Record your own clicks in a browser you control. Best when you already know the
                exact path.
              </span>
            </button>
            <button
              type="button"
              onClick={() => setShowWatchWizard(true)}
              data-testid="task-studio-watch-page"
              className="rounded-2xl border border-line bg-surface p-4 text-left transition-colors hover:border-brand-500/40 hover:bg-surface2"
            >
              <span className="flex items-center gap-2 text-sm font-semibold text-text">
                <Eye size={15} className="text-brand-500" aria-hidden="true" />
                Watch a page
              </span>
              <span className="mt-1.5 block text-xs leading-relaxed text-muted">
                Get an alert or run a task when a page changes. No recording required.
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
              ? "Build with AI"
              : mode === "capture"
                ? "Capture your own steps"
                : mode === "studio"
                  ? "Task Studio"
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
          suppressCapture={externalCapture?.driver === "agent"}
          onPauseChange={(paused) => {
            if (!externalDraftId || !externalCapture) return;
            void controlAuthoringCapture(externalDraftId, paused ? "pause" : "resume").catch(
              () => undefined,
            );
          }}
          onSaved={() => undefined}
          onClose={finishCapture}
          onStopped={() => {
            if (externalDraftId && externalCapture) {
              void controlAuthoringCapture(externalDraftId, "stop").catch(() => undefined);
            }
            setCaptureMode(false);
            setCaptureStartUrl(null);
          }}
        />
      ) : null}

      {hasDraft && mode !== "choose" ? (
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
                <Button
                  variant="secondary"
                  size="sm"
                  onClick={() => setShowAlert(true)}
                  data-testid="task-studio-alert-step"
                >
                  <Bell size={12} aria-hidden="true" />
                  Alert me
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

            {studioTask && aiSteps.length > 0 && !isTerminalStatus(liveTask?.status ?? "ready") ? (
              <p className="rounded-lg border border-brand-500/25 bg-brand-500/5 px-3 py-2 text-xs text-muted">
                Run this task once to validate it. AI steps keep using AI until you choose Make
                deterministic after a successful run.
              </p>
            ) : null}

            {studioTask && aiSteps.length > 0 ? (
              <div
                className="space-y-2 rounded-xl border border-line bg-surface2/50 p-3"
                data-testid="task-studio-ai-review"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <p className="text-xs font-semibold text-text">AI steps</p>
                  {promotionLoading ? (
                    <span className="flex items-center gap-1 text-[11px] text-muted">
                      <Loader2 size={11} className="animate-spin" /> Checking this run...
                    </span>
                  ) : null}
                </div>
                <p className="text-[11px] text-muted">
                  AI steps are not changed automatically. After a successful run, review the actions
                  Keres proved and make a step deterministic only when it is safe.
                </p>
                {liveStatus === "failed" && promotions.length > 0 ? (
                  <p className="rounded-lg border border-warning/40 bg-warning/5 px-3 py-2 text-[11px] text-warning-strong">
                    Partial run: only subtasks that completed before the failure are shown as
                    promotable. The failed subtask stays AI-driven.
                  </p>
                ) : null}
                <ul className="space-y-2">
                  {aiSteps.map((step) => {
                    const candidate = promotions.find((item) => item.stepSeq === step.seq);
                    return (
                      <li
                        key={step.seq}
                        className="rounded-lg border border-line bg-surface px-3 py-2"
                      >
                        <div className="flex flex-wrap items-start justify-between gap-2">
                          <div className="min-w-0 flex-1">
                            <p className="truncate text-xs font-medium text-text">
                              Step {step.seq}: {step.label?.trim() || step.value || "AI step"}
                            </p>
                            {candidate && !candidate.convertible ? (
                              <p className="mt-1 text-[11px] text-muted">{candidate.reason}</p>
                            ) : !candidate ? (
                              <p className="mt-1 text-[11px] text-faint">
                                {liveTask && isTerminalStatus(liveTask.status)
                                  ? "This run did not prove deterministic actions for this step."
                                  : "Run the task successfully to check this step."}
                              </p>
                            ) : null}
                            {step.meta?.doneWhen ? (
                              <p className="mt-1 text-[11px] text-faint">
                                Done when: {step.meta.doneWhen}
                              </p>
                            ) : null}
                            {candidate?.note ? (
                              <p className="mt-1 text-[11px] text-muted">{candidate.note}</p>
                            ) : null}
                          </div>
                          {candidate?.convertible ? (
                            <Button
                              size="sm"
                              variant="secondary"
                              onClick={() => setPromotionPreview(candidate)}
                              data-testid={`task-studio-make-deterministic-${step.seq}`}
                            >
                              Make deterministic
                            </Button>
                          ) : null}
                        </div>
                      </li>
                    );
                  })}
                </ul>
                {promotionError && liveTask && isTerminalStatus(liveTask.status) ? (
                  <p className="text-[11px] text-muted">{promotionError}</p>
                ) : null}
              </div>
            ) : null}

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
                                onClick={() => setEditingStep(step as HumanStep)}
                                className="rounded p-1 text-faint hover:bg-surface2 hover:text-text"
                                aria-label="Edit step"
                              >
                                <Pencil size={12} />
                              </button>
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
                const step = item.step as HumanStep;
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
                      {step.kind === "ai" && step.value ? (
                        <p className="mt-1 line-clamp-3 rounded-lg bg-surface2/60 px-2 py-1 text-[11px] text-muted">
                          {step.value}
                        </p>
                      ) : null}
                    </div>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        onClick={() => setEditingStep(step as HumanStep)}
                        className="rounded p-1 text-faint hover:bg-surface2 hover:text-text"
                        aria-label="Edit step"
                      >
                        <Pencil size={12} />
                      </button>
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

            {needsBrowser && !draft.profileId ? (
              <p className="text-xs text-warning-strong dark:text-warning">
                This workflow needs a browser profile. Choose one before running it.
              </p>
            ) : null}
            {unresolvedVariables.length > 0 ? (
              <p className="rounded-lg border border-danger/40 bg-danger/5 px-3 py-2 text-xs text-danger">
                {unresolvedMessage()}
              </p>
            ) : null}
            {draft.watchDraft ? (
              <div
                className="rounded-xl border border-brand-500/30 bg-brand-500/5 px-3 py-2.5"
                data-testid="task-studio-watch"
              >
                <div className="flex items-center gap-3">
                  <Switch
                    checked={watchAfterCreate}
                    onChange={setWatchAfterCreate}
                    label="Watch this page"
                  />
                  <div className="min-w-0">
                    <p className="text-sm font-medium text-text">Watch this page</p>
                    <p className="truncate text-[11px] text-muted">New items in the watched area</p>
                  </div>
                </div>
                <div className="mt-2 flex flex-wrap gap-2">
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={(needsBrowser && !draft.profileId) || alertOnlyBusy}
                    onClick={() => void createAlertOnlyTask()}
                    data-testid="task-studio-alert-only"
                  >
                    <Bell size={12} /> Just alert me
                  </Button>
                  <span className="self-center text-[11px] text-muted">
                    or keep recording steps below.
                  </span>
                </div>
              </div>
            ) : null}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-[11px] text-faint">
                {draft.steps.length} step{draft.steps.length === 1 ? "" : "s"}
              </span>
              <div className="flex items-center gap-2">
                {studioTask ? (
                  <>
                    <Button
                      variant="secondary"
                      onClick={() => void saveDraft()}
                      disabled={creating || !isDirty}
                      data-testid="task-studio-save-changes"
                    >
                      {creating ? "Saving..." : "Save changes"}
                    </Button>
                    {taskRunning ? (
                      <Button
                        variant="secondary"
                        onClick={() => void stopTask()}
                        disabled={creating || liveTask?.status === "cancelling"}
                        data-testid="task-studio-stop-task"
                      >
                        <Square size={14} aria-hidden="true" />
                        {liveTask?.status === "cancelling" ? "Stopping..." : "Stop"}
                      </Button>
                    ) : null}
                    <Button
                      onClick={() => void runTask()}
                      disabled={creating || taskRunning || (needsBrowser && !draft.profileId)}
                      data-testid="task-studio-run-task"
                    >
                      {taskRunning ? (
                        <Loader2 size={14} className="animate-spin" aria-hidden="true" />
                      ) : (
                        <Play size={14} aria-hidden="true" />
                      )}
                      {taskRunning ? "Running..." : isDirty ? "Save & run" : "Run task"}
                    </Button>
                  </>
                ) : (
                  <>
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
                      {replaying ? "Running..." : "Try draft"}
                    </Button>
                    <Button
                      onClick={() => void saveDraft()}
                      disabled={creating}
                      data-testid="task-studio-create-draft"
                    >
                      {creating ? "Creating..." : "Create task"}
                    </Button>
                  </>
                )}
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

      <WatchWizard
        open={showWatchWizard}
        onClose={() => setShowWatchWizard(false)}
        onCreated={() => {
          setShowWatchWizard(false);
          navigate("/agents");
        }}
        onRecord={(watch) => {
          setShowWatchWizard(false);
          draft.setProfile(watch.profileId);
          draft.setName("Watch this page");
          draft.setWatchDraft(watch);
          beginCapture(watch.profileId, watch.pageUrl, "Watch this page");
        }}
      />

      <AlertStepDialog
        open={showAlert}
        onClose={() => setShowAlert(false)}
        onAdd={(step) => {
          for (const item of Array.isArray(step) ? step : [step]) draft.addStep(item);
          setShowAlert(false);
        }}
        variables={alertVariables}
        sessionId={authorSessionId}
        pageId={authorPageId}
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

      {importPickerOpen ? (
        <WorkspaceFilePicker
          title="Import workflow from workspace"
          onClose={() => setImportPickerOpen(false)}
          onPick={() => undefined}
          entryFilter={(entry) =>
            entry.name.endsWith(".keres-workflow.json") || entry.name.endsWith(".json")
          }
          onPickRel={(rel) => {
            void readTextFile(rel)
              .then((file) => importWorkflowText(file.content))
              .catch((cause) => setActionError(toKeresError(cause).message));
          }}
        />
      ) : null}

      <TaskStepEditor
        open={editingStep !== null}
        step={editingStep}
        triggerFields={triggerFields}
        onClose={() => setEditingStep(null)}
        onSave={(seq, patch) => draft.updateStep(seq, patch)}
      />

      <Modal
        open={promotionPreview !== null}
        onClose={() => setPromotionPreview(null)}
        title="Make this AI step deterministic?"
      >
        {promotionPreview ? (
          <div className="space-y-3">
            <p className="text-xs text-muted">
              Keres will replace AI step {promotionPreview.stepSeq} with these proved steps. This
              saves a new revision; the current steps stay in history.
            </p>
            <ul className="max-h-64 space-y-1 overflow-y-auto rounded-xl border border-line bg-surface2/50 p-3 text-xs">
              {promotionPreview.steps.map((promoted, index) => (
                <li key={`${index}-${promoted.step.kind}`} className="flex gap-2">
                  <span className="text-faint">{index + 1}.</span>
                  <span className="font-medium text-text">{promoted.step.kind}</span>
                  <span className="text-muted">{promoted.origin}</span>
                </li>
              ))}
            </ul>
            {promotionPreview.residualAi ? (
              <p className="rounded-lg border border-warning/40 bg-warning/5 px-3 py-2 text-xs text-warning-strong">
                Part of this step still needs AI judgment. Keres keeps a smaller AI step after the
                deterministic actions.
              </p>
            ) : null}
            {promotionPreview.note ? (
              <p className="text-[11px] text-muted">{promotionPreview.note}</p>
            ) : null}
            <div className="flex justify-end gap-2">
              <Button variant="ghost" onClick={() => setPromotionPreview(null)}>
                Keep using AI
              </Button>
              <Button
                onClick={() => void applyPromotion()}
                disabled={applyingPromotion}
                data-testid="task-studio-apply-promotion"
              >
                {applyingPromotion ? "Saving..." : "Use these steps"}
              </Button>
            </div>
          </div>
        ) : null}
      </Modal>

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
