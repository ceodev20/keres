import { useEffect, useMemo, useRef, useState } from "react";
import {
  BellRing,
  Check,
  Copy,
  Globe2,
  Loader2,
  Lock,
  Pause,
  Play,
  Plus,
  RefreshCw,
  Trash2,
  Webhook,
} from "lucide-react";

import { Badge, Button, Card, ConfirmDialog, Field, Input, Modal, Select, toast } from "./ui";
import { EmptyState } from "./EmptyState";
import { copyText, tryOpenExternalUrl } from "../services/opener";
import { connectService, listAccounts } from "../services/integrations";
import {
  createTaskTrigger,
  deleteTaskTrigger,
  getTriggerStatus,
  listTaskTriggers,
  listTriggerCatalog,
  sampleTaskTrigger,
  updateTaskTrigger,
  type TriggerStatus,
} from "../services/triggers";
import { useTaskStore } from "../stores/taskStore";
import type {
  ConnectedAccount,
  TaskTrigger,
  TriggerCatalogEvent,
  TriggerSampleField,
} from "../types";

function friendlyService(slug: string): string {
  const known: Record<string, string> = {
    gmail: "Gmail",
    slack: "Slack",
    hubspot: "HubSpot",
    googlesheets: "Google Sheets",
    googlecalendar: "Google Calendar",
    github: "GitHub",
    notion: "Notion",
    stripe: "Stripe",
    outlook: "Outlook",
    discord: "Discord",
    typeform: "Typeform",
  };
  return (
    known[slug] ??
    slug
      .replace(/[_-]+/g, " ")
      .replace(/\b\w/g, (character) => character.toUpperCase())
  );
}

function configProperties(schema: Record<string, unknown>): Array<{
  name: string;
  label: string;
  required: boolean;
  options: string[];
}> {
  const properties =
    schema.properties && typeof schema.properties === "object"
      ? (schema.properties as Record<string, Record<string, unknown>>)
      : {};
  const required = Array.isArray(schema.required) ? (schema.required as unknown[]).map(String) : [];
  return Object.entries(properties).map(([name, value]) => {
    const enumValues = Array.isArray(value?.enum) ? (value.enum as unknown[]).map(String) : [];
    return {
      name,
      label: name
        .replace(/[_-]+/g, " ")
        .replace(/\b\w/g, (character) => character.toUpperCase()),
      required: required.includes(name),
      options: enumValues,
    };
  });
}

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
      setError(cause instanceof Error ? cause.message : "Could not load app events.");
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
  const pauseOrResume = async (trigger: TaskTrigger) => {
    setBusyId(trigger.triggerId);
    try {
      await updateTaskTrigger(trigger.triggerId, { enabled: !trigger.enabled });
      await refresh();
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not update the trigger.");
    } finally {
      setBusyId("");
    }
  };

  if (loading && triggers.length === 0) {
    return (
      <div className="flex items-center gap-2 px-1 py-6 text-sm text-muted">
        <Loader2 size={14} className="animate-spin" /> Loading app events...
      </div>
    );
  }

  return (
    <div className="space-y-4" data-testid="triggers-tab">
      <div className="flex flex-wrap items-start justify-between gap-3 px-1">
        <div>
          <h3 className="text-xs font-semibold uppercase tracking-wide text-muted">
            Webhooks &amp; app events
          </h3>
          <p className="mt-1 text-xs text-muted">
            Run a task when something happens in a connected app, or send events to your own
            webhook. Event tasks run in Cloud.
          </p>
          {status ? (
            <p className="mt-1 text-[11px] text-faint">
              {status.webhookReceiverConfigured ? "Webhook receiver ready" : "Webhook receiver not configured"}
              {" · "}
              {status.activeTriggers} active
              {" · "}
              {status.customWebhooks} custom webhook{status.customWebhooks === 1 ? "" : "s"}
            </p>
          ) : null}
        </div>
        <Button
          size="sm"
          variant="secondary"
          onClick={() => void refresh()}
          disabled={loading}
          title="Refresh app events"
        >
          <RefreshCw size={12} className={loading ? "animate-spin" : ""} /> Refresh
        </Button>
      </div>

      {error ? (
        <p role="alert" className="rounded-xl border border-danger/40 bg-danger/10 px-4 py-3 text-sm text-danger">
          {error}
        </p>
      ) : null}

      {triggers.length === 0 ? (
        <EmptyState
          icon={<Webhook size={20} aria-hidden="true" />}
          title="No app events yet"
          description="Choose an app like Gmail or Slack, pick an event, then use its sample fields in your recorded steps."
          action={
            <Button
              size="sm"
              variant="secondary"
              onClick={() => setBuilderOpen(true)}
              disabled={localTasks.length === 0}
              data-testid="new-trigger"
            >
              <Plus size={12} /> New app event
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
            <Plus size={12} /> New app event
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
                    {trigger.kind === "webhook" ? (
                      <Webhook size={15} aria-hidden="true" />
                    ) : (
                      <BellRing size={15} aria-hidden="true" />
                    )}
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
                      {trigger.kind === "webhook"
                        ? "Custom webhook"
                        : `${friendlyService(trigger.providerSlug.split("_")[0]?.toLowerCase() ?? "")} · ${trigger.providerEventName || trigger.name}`}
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
                      title="Delete trigger"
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
        <TriggerBuilder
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
              toast("error", cause instanceof Error ? cause.message : "Could not delete trigger."),
            );
        }}
        title={`Delete "${deleting?.name ?? "trigger"}"?`}
        message="This stops future app events for this trigger and removes its webhook registration. Existing task history stays."
        confirmLabel="Delete trigger"
      />
    </div>
  );
}

function TriggerBuilder({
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
  const [catalog, setCatalog] = useState<TriggerCatalogEvent[]>([]);
  const [accounts, setAccounts] = useState<ConnectedAccount[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [toolkit, setToolkit] = useState("");
  const [event, setEvent] = useState<TriggerCatalogEvent | null>(null);
  const [config, setConfig] = useState<Record<string, string>>({});
  const [connectedAccountId, setConnectedAccountId] = useState("");
  const [trigger, setTrigger] = useState<TaskTrigger | null>(null);
  const [fields, setFields] = useState<TriggerSampleField[]>([]);
  const [sampleState, setSampleState] = useState<"idle" | "ready" | "waiting" | "loading">("idle");
  const [creating, setCreating] = useState(false);
  const [connecting, setConnecting] = useState(false);

  const firstSearch = useRef(true);
  useEffect(() => {
    setLoading(true);
    Promise.all([
      listTriggerCatalog().catch(() => []),
      listAccounts().catch(() => []),
    ])
      .then(([types, accountList]) => {
        setCatalog(types);
        setAccounts(accountList);
      })
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    if (firstSearch.current) {
      firstSearch.current = false;
      return;
    }
    const trimmed = query.trim();
    let cancelled = false;
    const handle = window.setTimeout(
      () => {
        setLoading(true);
        listTriggerCatalog(trimmed ? { query: trimmed } : {})
          .then((types) => {
            if (!cancelled) setCatalog(types);
          })
          .catch(() => {
            if (!cancelled) setCatalog([]);
          })
          .finally(() => {
            if (!cancelled) setLoading(false);
          });
      },
      trimmed ? 300 : 0,
    );
    return () => {
      cancelled = true;
      window.clearTimeout(handle);
    };
  }, [query]);

  const apps = useMemo(() => {
    const map = new Map<string, { slug: string; name: string; events: TriggerCatalogEvent[] }>();
    for (const item of catalog) {
      if (!map.has(item.toolkit)) {
        map.set(item.toolkit, {
          slug: item.toolkit,
          name: friendlyService(item.toolkit),
          events: [],
        });
      }
      map.get(item.toolkit)!.events.push(item);
    }
    return [...map.values()].sort((a, b) => a.name.localeCompare(b.name));
  }, [catalog]);

  const visibleApps = apps.filter((app) => {
    if (!query.trim()) return true;
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const haystack = `${app.name} ${app.events.map((item) => `${item.name} ${item.description}`).join(" ")}`.toLowerCase();
    return words.some((word) => haystack.includes(word));
  });
  const app = apps.find((item) => item.slug === toolkit);
  const appAccounts = accounts.filter(
    (account) =>
      account.toolkit.toLowerCase() === toolkit &&
      account.status === "active" &&
      !account.disabled,
  );
  const properties = event ? configProperties(event.configSchema) : [];
  const selectedTask = tasks.find((task) => task.id === taskId);

  const connect = async () => {
    if (!toolkit) return;
    setConnecting(true);
    setError("");
    try {
      const link = await connectService(toolkit);
      const opened = await tryOpenExternalUrl(link.redirectUrl);
      if (!opened.ok) setError("Could not open the sign-in window. Try again.");
      else {
        toast("info", "Finish signing in, then return and refresh.");
        const refreshed = await listAccounts().catch(() => accounts);
        setAccounts(refreshed);
      }
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not start the connection.");
    } finally {
      setConnecting(false);
    }
  };

  const createDraft = async () => {
    if (!event || !selectedTask) return;
    if (appAccounts.length === 0) {
      setError("Connect the app account first.");
      return;
    }
    const accountId = connectedAccountId || appAccounts[0].id;
    setCreating(true);
    setError("");
    try {
      const created = await createTaskTrigger({
        taskId: selectedTask.id,
        taskName: selectedTask.name,
        name: event.name,
        kind: "app_event",
        providerSlug: event.slug,
        providerEventName: event.name,
        connectedAccountId: accountId,
        config: Object.fromEntries(
          Object.entries(config).filter(([, value]) => value.trim() !== ""),
        ),
      });
      setTrigger(created);
      setStep(3);
      setSampleState("loading");
      const sample = await sampleTaskTrigger(created.triggerId);
      setFields(sample.fields);
      setSampleState(sample.state === "ready" ? "ready" : "waiting");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not create this app event.");
    } finally {
      setCreating(false);
    }
  };

  const createCustom = async () => {
    if (!selectedTask) return;
    setCreating(true);
    setError("");
    try {
      const created = await createTaskTrigger({
        taskId: selectedTask.id,
        taskName: selectedTask.name,
        name: "Custom webhook",
        kind: "webhook",
      });
      setTrigger(created);
      setStep(3);
      setSampleState("waiting");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not create the webhook.");
    } finally {
      setCreating(false);
    }
  };

  const refreshSample = async () => {
    if (!trigger) return;
    setSampleState("loading");
    try {
      const sample = await sampleTaskTrigger(trigger.triggerId);
      setFields(sample.fields);
      setSampleState(sample.state === "ready" ? "ready" : "waiting");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not fetch a sample.");
      setSampleState("idle");
    }
  };

  const activate = async () => {
    if (!trigger) return;
    setCreating(true);
    try {
      await updateTaskTrigger(trigger.triggerId, { enabled: true });
      toast("success", "App event is active.");
      onCreated();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not activate this trigger.");
    } finally {
      setCreating(false);
    }
  };

  return (
    <Modal open onClose={onClose} title="When this happens → Do this">
      <div className="space-y-4">
        <div className="flex items-center gap-2 text-[11px] font-medium uppercase tracking-wide text-faint">
          <span className={step === 1 ? "text-brand-500" : ""}>1 App</span>
          <span>›</span>
          <span className={step === 2 ? "text-brand-500" : ""}>2 Event</span>
          <span>›</span>
          <span className={step === 3 ? "text-brand-500" : ""}>3 Sample</span>
          <span>›</span>
          <span className={step === 4 ? "text-brand-500" : ""}>4 Steps</span>
        </div>

        {error ? (
          <p role="alert" className="rounded-lg border border-danger/40 bg-danger/10 px-3 py-2 text-xs text-danger">
            {error}
          </p>
        ) : null}

        {step === 1 ? (
          <div className="space-y-3">
            <Field label="Which task should run?">
              <Select value={taskId} onChange={(eventTarget) => setTaskId(eventTarget.target.value)}>
                {tasks.map((task) => (
                  <option key={task.id} value={task.id}>
                    {task.name}
                  </option>
                ))}
              </Select>
            </Field>
            <Input
              value={query}
              onChange={(eventTarget) => setQuery(eventTarget.target.value)}
              placeholder="Search apps or describe what should happen..."
            />
            {loading ? (
              <p className="text-xs text-muted">Loading apps...</p>
            ) : (
              <div className="grid max-h-72 gap-2 overflow-auto pr-1 sm:grid-cols-2">
                {visibleApps.map((item) => (
                  <button
                    key={item.slug}
                    type="button"
                    onClick={() => {
                      setToolkit(item.slug);
                      setEvent(null);
                      setConnectedAccountId("");
                      setStep(2);
                    }}
                    className="flex items-center gap-3 rounded-xl border border-line bg-surface px-3 py-2.5 text-left hover:border-brand-500/40 hover:bg-surface2"
                  >
                    <span className="flex h-8 w-8 items-center justify-center rounded-lg bg-surface2 text-brand-500">
                      <Globe2 size={15} />
                    </span>
                    <span className="min-w-0">
                      <span className="block truncate text-sm font-medium text-text">{item.name}</span>
                      <span className="block truncate text-[11px] text-muted">
                        {item.events.length} event{item.events.length === 1 ? "" : "s"}
                      </span>
                    </span>
                  </button>
                ))}
                <button
                  type="button"
                  onClick={() => void createCustom()}
                  disabled={!taskId || creating}
                  className="flex items-center gap-3 rounded-xl border border-dashed border-line bg-surface px-3 py-2.5 text-left hover:border-brand-500/40 hover:bg-surface2 sm:col-span-2"
                >
                  <span className="flex h-8 w-8 items-center justify-center rounded-lg bg-surface2 text-muted">
                    <Webhook size={15} />
                  </span>
                  <span>
                    <span className="block text-sm font-medium text-text">Custom webhook</span>
                    <span className="block text-[11px] text-muted">
                      For tools not listed above. You get a copyable URL and can test the first event.
                    </span>
                  </span>
                </button>
              </div>
            )}
          </div>
        ) : null}

        {step === 2 && app ? (
          <div className="space-y-3">
            <div className="flex items-center justify-between gap-2">
              <p className="text-sm font-medium text-text">{app.name} — choose an event</p>
              <Button size="sm" variant="ghost" onClick={() => setStep(1)}>
                Back
              </Button>
            </div>
            <div className="max-h-56 space-y-2 overflow-auto pr-1">
              {app.events.map((item) => (
                <button
                  key={item.slug}
                  type="button"
                  onClick={() => setEvent(item)}
                  className={`flex w-full items-start gap-3 rounded-xl border px-3 py-2.5 text-left ${
                    event?.slug === item.slug
                      ? "border-brand-500/60 bg-brand-500/5"
                      : "border-line bg-surface hover:bg-surface2"
                  }`}
                >
                  <span className="mt-0.5 text-brand-500">
                    {event?.slug === item.slug ? <Check size={14} /> : <BellRing size={14} />}
                  </span>
                  <span className="min-w-0">
                    <span className="block text-sm font-medium text-text">{item.name}</span>
                    <span className="block text-xs text-muted">{item.description}</span>
                  </span>
                </button>
              ))}
            </div>
            {event ? (
              <div className="space-y-3 rounded-xl border border-line bg-surface2/50 p-3">
                {appAccounts.length === 0 ? (
                  <div className="space-y-2">
                    <p className="text-xs text-muted">
                      Connect your {app.name} account. You sign in on {app.name}; Keres receives
                      the event automatically.
                    </p>
                    <Button size="sm" onClick={() => void connect()} disabled={connecting}>
                      {connecting ? <Loader2 size={12} className="animate-spin" /> : <Lock size={12} />}
                      Connect {app.name}
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => void listAccounts().then(setAccounts)}>
                      I finished signing in
                    </Button>
                  </div>
                ) : (
                  <Field label={`${app.name} account`}>
                    <Select
                      value={connectedAccountId || appAccounts[0].id}
                      onChange={(eventTarget) => setConnectedAccountId(eventTarget.target.value)}
                    >
                      {appAccounts.map((account) => (
                        <option key={account.id} value={account.id}>
                          {app.name} account {account.id.slice(-6)}
                        </option>
                      ))}
                    </Select>
                  </Field>
                )}
                {properties.map((property) => (
                  <Field key={property.name} label={`${property.label}${property.required ? " *" : ""}`}>
                    {property.options.length > 0 ? (
                      <Select
                        value={config[property.name] ?? ""}
                        onChange={(eventTarget) =>
                          setConfig((previous) => ({
                            ...previous,
                            [property.name]: eventTarget.target.value,
                          }))
                        }
                      >
                        <option value="">Choose...</option>
                        {property.options.map((option) => (
                          <option key={option} value={option}>
                            {option}
                          </option>
                        ))}
                      </Select>
                    ) : (
                      <Input
                        value={config[property.name] ?? ""}
                        onChange={(eventTarget) =>
                          setConfig((previous) => ({
                            ...previous,
                            [property.name]: eventTarget.target.value,
                          }))
                        }
                        placeholder={property.required ? "Required" : "Optional"}
                      />
                    )}
                  </Field>
                ))}
              </div>
            ) : null}
            <div className="flex justify-end gap-2">
              <Button variant="ghost" size="sm" onClick={onClose}>
                Cancel
              </Button>
              <Button
                size="sm"
                disabled={!event || !taskId || creating || appAccounts.length === 0}
                onClick={() => void createDraft()}
              >
                {creating ? <Loader2 size={12} className="animate-spin" /> : null}
                Continue to sample
              </Button>
            </div>
          </div>
        ) : null}

        {step === 3 && trigger ? (
          <div className="space-y-3">
            <div className="flex items-center justify-between gap-2">
              <p className="text-sm font-medium text-text">Test with a real event</p>
              <Button size="sm" variant="ghost" onClick={() => setStep(2)}>
                Back
              </Button>
            </div>
            {trigger.kind === "webhook" && trigger.hookUrl ? (
              <div className="rounded-xl border border-line bg-surface2/50 p-3">
                <p className="text-xs text-muted">
                  Copy this URL into the app that sends events. Keres is waiting for the first
                  event — it will only be used as a sample until you activate the trigger.
                </p>
                <div className="mt-2 flex items-center gap-2">
                  <code className="min-w-0 flex-1 truncate rounded-lg bg-surface px-2 py-1.5 text-[11px] text-text">
                    {trigger.hookUrl}
                  </code>
                  <Button
                    size="sm"
                    variant="secondary"
                    onClick={() => {
                      void copyText(trigger.hookUrl!).then(() => toast("success", "Webhook URL copied."));
                    }}
                  >
                    <Copy size={12} /> Copy
                  </Button>
                </div>
              </div>
            ) : null}
            {sampleState === "loading" ? (
              <p className="flex items-center gap-2 text-xs text-muted">
                <Loader2 size={13} className="animate-spin" /> Fetching a sample event...
              </p>
            ) : null}
            {sampleState === "waiting" ? (
              <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line bg-surface2/50 px-3 py-2 text-xs text-muted">
                <span className="relative flex h-2 w-2">
                  <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-brand-400 opacity-60" />
                  <span className="relative inline-flex h-2 w-2 rounded-full bg-brand-500" />
                </span>
                Waiting for the first event...
                <Button size="sm" variant="ghost" onClick={() => void refreshSample()}>
                  Check again
                </Button>
              </div>
            ) : null}
            {fields.length > 0 ? (
              <div className="grid gap-2 sm:grid-cols-2">
                {fields.slice(0, 24).map((field) => (
                  <div key={field.token} className="rounded-lg border border-line bg-surface px-3 py-2">
                    <p className="text-[11px] text-faint">{field.label}</p>
                    <p className="truncate text-xs text-text">{field.value}</p>
                  </div>
                ))}
              </div>
            ) : null}
            <div className="flex justify-end gap-2">
              {fields.length === 0 ? (
                <Button size="sm" variant="secondary" onClick={() => setStep(4)}>
                  Skip sample
                </Button>
              ) : null}
              <Button size="sm" onClick={() => setStep(4)} disabled={fields.length === 0}>
                Use these fields
              </Button>
            </div>
          </div>
        ) : null}

        {step === 4 && trigger ? (
          <div className="space-y-3">
            <p className="text-sm font-medium text-text">Use event data in your recorded steps</p>
            <p className="text-xs text-muted">
              In your task&apos;s recorded steps, paste a token where a value should come from the
              event. For example, put <code className="rounded bg-surface2 px-1">{"{{trigger.sender.email}}"}</code>{" "}
              into an Email field.
            </p>
            {fields.length === 0 ? (
              <p className="rounded-lg border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-warning-strong">
                No sample fields yet. You can still activate the trigger and add tokens after the
                first event is captured.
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
              <Button variant="ghost" size="sm" onClick={onClose}>
                Later
              </Button>
              <Button size="sm" disabled={creating} onClick={() => void activate()}>
                {creating ? <Loader2 size={12} className="animate-spin" /> : <Play size={12} />}
                Activate app event
              </Button>
            </div>
          </div>
        ) : null}
      </div>
    </Modal>
  );
}
