import { useEffect, useRef, useState } from "react";
import { Check, Copy, Loader2, Pause, Play, Plus, RefreshCw, Trash2, Webhook } from "lucide-react";

import { Badge, Button, Card, ConfirmDialog, Field, Input, Modal, Select, toast } from "./ui";
import { EmptyState } from "./EmptyState";
import { copyText } from "../services/opener";
import {
  createTaskTrigger,
  deleteTaskTrigger,
  getTriggerStatus,
  listTaskTriggers,
  sampleTaskTrigger,
  updateTaskTrigger,
  type TriggerStatus,
} from "../services/triggers";
import { useTaskStore } from "../stores/taskStore";
import type { TaskTrigger, TriggerSampleField } from "../types";

export function TriggersTab({
  initialTaskId,
  openBuilder = false,
}: {
  initialTaskId?: string;
  openBuilder?: boolean;
} = {}) {
  const tasks = useTaskStore((state) => state.tasks);
  const loadTasks = useTaskStore((state) => state.load);
  const [triggers, setTriggers] = useState<TaskTrigger[]>([]);
  const [status, setStatus] = useState<TriggerStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [builderOpen, setBuilderOpen] = useState(openBuilder);
  const [busyId, setBusyId] = useState("");
  const [checkingId, setCheckingId] = useState("");
  const [deleting, setDeleting] = useState<TaskTrigger | null>(null);

  const refresh = async () => {
    setLoading(true);
    setError("");
    try {
      const [nextTriggers, nextStatus] = await Promise.all([
        listTaskTriggers(),
        getTriggerStatus().catch(() => null),
      ]);
      setTriggers(nextTriggers);
      setStatus(nextStatus);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not load webhooks.");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (tasks.length === 0) void loadTasks();
    void refresh();
  }, [loadTasks, tasks.length]);

  useEffect(() => {
    if (openBuilder) setBuilderOpen(true);
  }, [openBuilder]);

  const localTasks = tasks.filter((task) => task.executionTarget !== "cloud");

  const checkTriggerSample = async (trigger: TaskTrigger) => {
    setCheckingId(trigger.triggerId);
    try {
      const sample = await sampleTaskTrigger(trigger.triggerId);
      setTriggers((current) =>
        current.map((item) =>
          item.triggerId === trigger.triggerId
            ? {
                ...item,
                sampleFields: sample.fields,
                sampleAtMs: sample.sampleAtMs || item.sampleAtMs,
              }
            : item,
        ),
      );
      if (sample.fields.length > 0) {
        toast("success", `Event received: ${sample.fields.length} field(s) ready.`);
      } else {
        toast("info", "No event received yet. Send one to the webhook URL, then check again.");
      }
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not check the webhook.");
    } finally {
      setCheckingId("");
    }
  };

  const pauseOrResume = async (trigger: TaskTrigger) => {
    setBusyId(trigger.triggerId);
    try {
      await updateTaskTrigger(trigger.triggerId, { enabled: !trigger.enabled });
      await refresh();
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not update the webhook.");
    } finally {
      setBusyId("");
    }
  };

  if (loading && triggers.length === 0) {
    return (
      <div className="flex items-center gap-2 px-1 py-6 text-sm text-muted">
        <Loader2 size={14} className="animate-spin" /> Loading webhooks...
      </div>
    );
  }

  return (
    <div className="space-y-4" data-testid="triggers-tab">
      <div className="flex flex-wrap items-start justify-between gap-3 px-1">
        <div>
          <h3 className="text-xs font-semibold uppercase tracking-wide text-muted">Webhooks</h3>
          <p className="mt-1 text-xs text-muted">
            Run a task when your app or service sends a webhook. Webhook tasks run in Cloud. Print
            fields with <code>{"{{trigger.field}}"}</code> in recorded steps.
          </p>
          {status ? (
            <p className="mt-1 text-[11px] text-faint">
              {status.activeTriggers} active · {status.customWebhooks} webhook
              {status.customWebhooks === 1 ? "" : "s"}
            </p>
          ) : null}
        </div>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => void refresh()}
          disabled={loading}
          title="Refresh webhooks"
        >
          <RefreshCw size={12} className={loading ? "animate-spin" : ""} /> Refresh
        </Button>
      </div>

      {error ? (
        <p
          role="alert"
          className="rounded-xl border border-danger/40 bg-danger/10 px-4 py-3 text-sm text-danger"
        >
          {error}
        </p>
      ) : null}

      {triggers.length === 0 ? (
        <EmptyState
          icon={<Webhook size={20} aria-hidden="true" />}
          title="No webhooks yet"
          description="Create a webhook URL and point your app or service at it. Use the first event to map its fields into your recorded steps."
          action={
            <Button
              size="sm"
              variant="secondary"
              onClick={() => setBuilderOpen(true)}
              disabled={localTasks.length === 0}
              data-testid="new-trigger"
            >
              <Plus size={12} /> New webhook
            </Button>
          }
        />
      ) : (
        <div className="flex justify-end">
          <Button
            size="sm"
            variant="secondary"
            onClick={() => setBuilderOpen(true)}
            disabled={localTasks.length === 0}
            data-testid="new-trigger"
          >
            <Plus size={12} /> New webhook
          </Button>
        </div>
      )}

      {triggers.length > 0 ? (
        <ul className="space-y-2">
          {triggers.map((trigger) => (
            <li key={trigger.triggerId}>
              <Card data-testid={`trigger-row-${trigger.triggerId}`}>
                <div className="flex flex-wrap items-center gap-3 px-4 py-3">
                  <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-surface2 text-muted">
                    <Webhook size={15} aria-hidden="true" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <p className="truncate text-sm font-medium text-text">{trigger.name}</p>
                      <Badge
                        tone={
                          trigger.state === "active"
                            ? "success"
                            : trigger.state === "error"
                              ? "danger"
                              : trigger.state === "paused"
                                ? "neutral"
                                : "warning"
                        }
                      >
                        {trigger.state === "draft" ? "Setup" : trigger.state}
                      </Badge>
                      <Badge tone="neutral">{trigger.taskName || "Task"}</Badge>
                    </div>
                    <p className="mt-0.5 truncate text-xs text-muted">
                      Custom webhook
                      {trigger.lastEventAtMs > 0
                        ? ` · last event ${new Date(trigger.lastEventAtMs).toLocaleString()}`
                        : ""}
                    </p>
                    {trigger.lastError ? (
                      <p className="mt-1 text-xs text-danger">{trigger.lastError}</p>
                    ) : null}
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={checkingId === trigger.triggerId}
                      onClick={() => void checkTriggerSample(trigger)}
                      title="Check for a received event"
                    >
                      {checkingId === trigger.triggerId ? (
                        <Loader2 size={12} className="animate-spin" />
                      ) : (
                        <RefreshCw size={12} />
                      )}
                      Check
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={busyId === trigger.triggerId || trigger.state === "draft"}
                      onClick={() => void pauseOrResume(trigger)}
                    >
                      {trigger.enabled ? <Pause size={12} /> : <Play size={12} />}
                      {trigger.enabled ? "Pause" : "Activate"}
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => setDeleting(trigger)}
                      title="Delete webhook"
                    >
                      <Trash2 size={13} />
                    </Button>
                  </div>
                </div>
              </Card>
            </li>
          ))}
        </ul>
      ) : null}

      {builderOpen ? (
        <WebhookBuilder
          tasks={localTasks}
          initialTaskId={initialTaskId}
          onClose={() => setBuilderOpen(false)}
          onCreated={() => {
            setBuilderOpen(false);
            void refresh();
          }}
        />
      ) : null}

      <ConfirmDialog
        open={deleting !== null}
        onClose={() => setDeleting(null)}
        onConfirm={() => {
          const target = deleting;
          setDeleting(null);
          if (!target) return;
          void deleteTaskTrigger(target.triggerId)
            .then(() => refresh())
            .catch((cause) =>
              toast("error", cause instanceof Error ? cause.message : "Could not delete webhook."),
            );
        }}
        title={`Delete "${deleting?.name ?? "webhook"}"?`}
        message="This URL will stop working for future events. Existing task history stays."
        confirmLabel="Delete webhook"
      />
    </div>
  );
}

function WebhookBuilder({
  tasks,
  initialTaskId,
  onClose,
  onCreated,
}: {
  tasks: Array<{ id: string; name: string }>;
  initialTaskId?: string;
  onClose: () => void;
  onCreated: () => void;
}) {
  const [step, setStep] = useState(1);
  const [taskId, setTaskId] = useState(
    initialTaskId && tasks.some((task) => task.id === initialTaskId)
      ? initialTaskId
      : (tasks[0]?.id ?? ""),
  );
  const [name, setName] = useState("Custom webhook");
  const [signing, setSigning] = useState(false);
  const [trigger, setTrigger] = useState<TaskTrigger | null>(null);
  const [hookUrl, setHookUrl] = useState("");
  const [signingSecret, setSigningSecret] = useState("");
  const [fields, setFields] = useState<TriggerSampleField[]>([]);
  const [, setWaiting] = useState(false);
  const [checking, setChecking] = useState(false);
  const [lastCheckedAt, setLastCheckedAt] = useState(0);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState("");
  const cancelled = useRef(false);

  useEffect(() => {
    return () => {
      cancelled.current = true;
    };
  }, []);

  const checkSample = async (manual = false) => {
    if (!trigger) return;
    if (manual) setChecking(true);
    try {
      const sample = await sampleTaskTrigger(trigger.triggerId);
      if (cancelled.current) return;
      if (sample.fields.length > 0) {
        setFields(sample.fields);
        setWaiting(false);
      } else {
        setWaiting(true);
        if (manual) {
          toast("info", "No event received yet. Send one to the webhook URL, then check again.");
        }
      }
      setLastCheckedAt(Date.now());
    } catch (cause) {
      if (!cancelled.current) {
        setWaiting(true);
        if (manual) {
          setError(cause instanceof Error ? cause.message : "Could not check the webhook.");
        }
      }
    } finally {
      if (manual) setChecking(false);
    }
  };

  useEffect(() => {
    if (!trigger || fields.length > 0) return;
    void checkSample(false);
    const handle = window.setInterval(() => void checkSample(false), 2500);
    return () => window.clearInterval(handle);
  }, [trigger, fields.length]); // eslint-disable-line react-hooks/exhaustive-deps

  const selectedTask = tasks.find((task) => task.id === taskId);

  const create = async () => {
    if (!selectedTask) return;
    setCreating(true);
    setError("");
    try {
      const created = await createTaskTrigger({
        taskId: selectedTask.id,
        taskName: selectedTask.name,
        name: name.trim() || "Custom webhook",
        signing,
      });
      setTrigger(created);
      setHookUrl(created.hookUrl ?? "");
      setSigningSecret(created.signingSecret ?? "");
      setStep(2);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not create the webhook.");
    } finally {
      setCreating(false);
    }
  };

  const activate = async () => {
    if (!trigger) return;
    setCreating(true);
    try {
      await updateTaskTrigger(trigger.triggerId, { enabled: true });
      toast("success", "Webhook is active.");
      onCreated();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not activate the webhook.");
    } finally {
      setCreating(false);
    }
  };

  const curlExample = hookUrl
    ? signing
      ? `curl -X POST "${hookUrl}" \\\n  -H "Content-Type: application/json" \\\n  -H "X-Keres-Event-Id: evt-demo-1" \\\n  -H "X-Keres-Timestamp: $(date +%s)" \\\n  -H "X-Keres-Signature: v1=<hmac>" \\\n  -d '{"email":"ada@example.com","subject":"Hello"}'`
      : `curl -X POST "${hookUrl}" \\\n  -H "Content-Type: application/json" \\\n  -H "X-Keres-Event-Id: evt-demo-1" \\\n  -d '{"email":"ada@example.com","subject":"Hello"}'`
    : "";

  return (
    <Modal open onClose={onClose} title="New webhook">
      <div className="space-y-4">
        <div className="flex items-center gap-2 text-[11px] font-medium uppercase tracking-wide text-faint">
          <span className={step === 1 ? "text-brand-500" : ""}>1 Task</span>
          <span>›</span>
          <span className={step === 2 ? "text-brand-500" : ""}>2 URL &amp; sample</span>
          <span>›</span>
          <span className={step === 3 ? "text-brand-500" : ""}>3 Fields &amp; activate</span>
        </div>

        {error ? (
          <p
            role="alert"
            className="rounded-lg border border-danger/40 bg-danger/10 px-3 py-2 text-xs text-danger"
          >
            {error}
          </p>
        ) : null}

        {step === 1 ? (
          <div className="space-y-3">
            <Field label="Which task should run?">
              <Select value={taskId} onChange={(event) => setTaskId(event.target.value)}>
                {tasks.map((task) => (
                  <option key={task.id} value={task.id}>
                    {task.name}
                  </option>
                ))}
              </Select>
            </Field>
            <Field label="Webhook name">
              <Input value={name} onChange={(event) => setName(event.target.value)} />
            </Field>
            <label className="flex cursor-pointer items-start gap-2 text-xs text-muted">
              <input
                type="checkbox"
                checked={signing}
                onChange={(event) => setSigning(event.target.checked)}
                className="mt-0.5 h-4 w-4 accent-brand-600"
              />
              <span>
                Require signed requests (HMAC-SHA256). You will get a signing secret once and must
                send <code>X-Keres-Timestamp</code> and <code>X-Keres-Signature</code> headers.
              </span>
            </label>
            <div className="flex justify-end gap-2">
              <Button variant="ghost" size="sm" onClick={onClose}>
                Cancel
              </Button>
              <Button size="sm" disabled={!taskId || creating} onClick={() => void create()}>
                {creating ? <Loader2 size={12} className="animate-spin" /> : <Webhook size={12} />}
                Create webhook
              </Button>
            </div>
          </div>
        ) : null}

        {step === 2 && trigger ? (
          <div className="space-y-3">
            <div className="rounded-xl border border-line bg-surface2/50 p-3">
              <p className="text-xs font-medium text-text">Webhook URL</p>
              <div className="mt-2 flex items-center gap-2">
                <code className="min-w-0 flex-1 truncate rounded-lg bg-surface px-2 py-1.5 text-[11px] text-text">
                  {hookUrl}
                </code>
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() =>
                    void copyText(hookUrl).then(() => toast("success", "Webhook URL copied."))
                  }
                >
                  <Copy size={12} /> Copy
                </Button>
              </div>
              <p className="mt-2 text-[11px] text-muted">
                Paste this into the app or service that sends events. Keep Developer Mode on while
                receiving events.
              </p>
            </div>
            {signingSecret ? (
              <div className="rounded-xl border border-warning/40 bg-warning/5 p-3">
                <p className="text-xs font-medium text-text">Signing secret — shown once</p>
                <div className="mt-2 flex items-center gap-2">
                  <code className="min-w-0 flex-1 break-all rounded-lg bg-surface px-2 py-1.5 text-[11px] text-text">
                    {signingSecret}
                  </code>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() =>
                      void copyText(signingSecret).then(() =>
                        toast("success", "Signing secret copied."),
                      )
                    }
                  >
                    <Copy size={12} /> Copy
                  </Button>
                </div>
                <p className="mt-2 text-[11px] text-muted">
                  HMAC-SHA256 over <code>timestamp.body</code>; signature header{" "}
                  <code>v1=&lt;base64&gt;</code>.
                </p>
              </div>
            ) : null}
            <div className="rounded-xl border border-line bg-surface p-3">
              <div className="flex items-center justify-between">
                <p className="text-xs font-medium text-text">Send a test event</p>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() =>
                    void copyText(curlExample).then(() => toast("success", "Example copied."))
                  }
                >
                  <Copy size={12} /> Copy example
                </Button>
              </div>
              <pre className="mt-2 overflow-x-auto rounded-lg bg-surface2 p-2 text-[11px] text-muted">
                {curlExample}
              </pre>
              <div className="mt-2 flex flex-wrap items-center justify-between gap-2">
                <p className="flex items-center gap-2 text-xs text-muted">
                  {fields.length > 0 ? (
                    <>
                      <Check size={13} className="text-success" /> First event received.
                    </>
                  ) : (
                    <>
                      <span className="relative flex h-2 w-2">
                        <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-brand-400 opacity-60" />
                        <span className="relative inline-flex h-2 w-2 rounded-full bg-brand-500" />
                      </span>
                      Waiting for the first event...
                    </>
                  )}
                </p>
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={checking}
                  onClick={() => void checkSample(true)}
                  data-testid="webhook-check-now"
                >
                  {checking ? (
                    <Loader2 size={12} className="animate-spin" />
                  ) : (
                    <RefreshCw size={12} />
                  )}
                  Check now
                </Button>
              </div>
              <p className="mt-1 text-[11px] text-faint">
                Events during setup are saved as samples only; they do not run the task until you
                activate.
                {lastCheckedAt > 0
                  ? ` Last checked ${new Date(lastCheckedAt).toLocaleTimeString()}.`
                  : ""}
              </p>
            </div>
            <div className="flex justify-end gap-2">
              <Button variant="ghost" size="sm" onClick={onClose}>
                Later
              </Button>
              <Button size="sm" onClick={() => setStep(3)}>
                {fields.length > 0 ? "Use sample fields" : "Skip sample"}
              </Button>
            </div>
          </div>
        ) : null}

        {step === 3 && trigger ? (
          <div className="space-y-3">
            <p className="text-sm font-medium text-text">Use webhook data in your recorded steps</p>
            <p className="text-xs text-muted">
              Paste a token where a step should use a value from the event. In Task Studio you can
              also click an event field from the “Insert event data” panel.
            </p>
            {fields.length === 0 ? (
              <p className="rounded-lg border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-warning-strong">
                No sample fields yet. You can activate now and add tokens after the first event.
              </p>
            ) : (
              <div className="max-h-56 space-y-1.5 overflow-auto pr-1">
                {fields.map((field) => (
                  <div
                    key={field.token}
                    className="flex items-center justify-between gap-2 rounded-lg border border-line bg-surface px-3 py-2"
                  >
                    <div className="min-w-0">
                      <p className="text-xs font-medium text-text">{field.label}</p>
                      <code className="block truncate text-[11px] text-muted">{`{{${field.token}}}`}</code>
                    </div>
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => {
                        void copyText(`{{${field.token}}}`).then(() =>
                          toast("success", "Field token copied."),
                        );
                      }}
                    >
                      <Copy size={12} /> Copy
                    </Button>
                  </div>
                ))}
              </div>
            )}
            <div className="flex justify-end gap-2">
              <Button size="sm" variant="secondary" onClick={() => setStep(2)}>
                Back
              </Button>
              <Button size="sm" disabled={creating} onClick={() => void activate()}>
                {creating ? <Loader2 size={12} className="animate-spin" /> : <Play size={12} />}
                Activate webhook
              </Button>
            </div>
          </div>
        ) : null}
      </div>
    </Modal>
  );
}
