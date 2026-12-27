import { useEffect, useMemo, useRef, useState } from "react";
import { Bell, Check, Eye, MousePointer2, Play, Plus, Video } from "lucide-react";

import { PageOutlinePicker } from "./PageOutlinePicker";
import { ScheduleAlertEditor } from "./ScheduleAlertEditor";
import { defaultWatchCsv, WatchCsvOptions, type WatchCsvConfig } from "./WatchCsvOptions";
import { Button, Field, Input, Modal, Select, toast } from "./ui";
import { createAlertOnlyWatchTask } from "../services/watchTask";
import { openWatchPreview, pickWatchArea, releaseWatchPreview } from "../services/watch";
import { pickElement } from "../services/pagePicker";
import { profileBrowserLabel } from "../lib/engines";
import { toKeresError } from "../lib/errors";
import { normalizeWatchUrl } from "../lib/url";

import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";
import { useWatchStore } from "../stores/watchStore";
import type { DeliveryChannel, PageOutlineNode, WatchField, WatchTrigger } from "../types";

type Action = "notify" | "task" | "record";

function makeWatch(
  profileId: string,
  pageUrl: string,
  area: PageOutlineNode,
  fields: WatchField[],
  pageMode: "spa" | "static",
): WatchTrigger {
  return {
    watcherId: `watch_${Date.now()}`,
    profileId,
    pageUrl,
    target: { selector: area.selector },
    event: area.itemSelector ? "child_added" : "text_changed",
    filter: null,
    cooldownMs: 1_500,
    alertIncludeText: true,
    health: { reloadAfterMinutes: pageMode === "spa" ? 0 : 5, watchdogMinutes: 0 },
    attribute: "class",
    itemKeyAttribute: "href",
    openMode: "same_tab",
    itemSelector: area.itemSelector ?? null,
    listEdge: "any",
    ignoreScrollMs: 0,
    fields,
  };
}

const WATCH_TOKENS = [
  {
    label: "New item text",
    token: "{{event_text}}",
    description: "The text inside the new row, comment, card, or item.",
  },
  { label: "Link", token: "{{event_href}}", description: "The new item's link, when it has one." },
  {
    label: "Page title",
    token: "{{event_title}}",
    description: "The browser tab title when the change was detected.",
  },
  {
    label: "When",
    token: "{{event_time}}",
    description: "The local date and time Keres detected the change.",
  },
] as const;

export function WatchWizard({
  open,
  onClose,
  onCreated,
  onRecord,
}: {
  open: boolean;
  onClose: () => void;
  onCreated?: (taskId: string) => void;
  onRecord?: (watch: WatchTrigger) => void;
}) {
  const profiles = useProfileStore((state) => state.profiles);
  const loadProfiles = useProfileStore((state) => state.load);
  const tasks = useTaskStore((state) => state.tasks);
  const loadTasks = useTaskStore((state) => state.load);
  const [profileId, setProfileId] = useState("");
  const [pageUrl, setPageUrl] = useState("");
  const [area, setArea] = useState<PageOutlineNode | null>(null);
  const [action, setAction] = useState<Action>("notify");
  const [taskId, setTaskId] = useState("");
  const [outlineOpen, setOutlineOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [picking, setPicking] = useState(false);
  const [pickError, setPickError] = useState("");
  const [watchFields, setWatchFields] = useState<WatchField[]>([]);
  const [pickingField, setPickingField] = useState(false);
  const [startError, setStartError] = useState("");
  const [watchName, setWatchName] = useState("");
  const createdTaskIdRef = useRef<string | null>(null);
  const [alertTitle, setAlertTitle] = useState("New item");
  const [alertMessage, setAlertMessage] = useState("New item: {{event_text}}");
  const [csv, setCsv] = useState<WatchCsvConfig>(defaultWatchCsv());
  const [pageMode, setPageMode] = useState<"spa" | "static">("static");
  const [remote, setRemote] = useState(true);
  const [channels, setChannels] = useState<DeliveryChannel[]>([]);
  const [stopOnFailure, setStopOnFailure] = useState(false);

  useEffect(() => {
    if (!open) return;
    void loadProfiles();
    void loadTasks();
    setArea(null);
    setAction("notify");
    setTaskId("");
    setSaving(false);
    setAlertTitle("New item");
    setAlertMessage("New item: {{event_text}}");
    setCsv(defaultWatchCsv());
    setWatchFields([]);
    setStartError("");
    setWatchName("");
    createdTaskIdRef.current = null;
    setPageMode("static");
    setRemote(true);
    setStopOnFailure(false);
    try {
      const raw = localStorage.getItem("keres_alert_channels");
      setChannels(raw ? (JSON.parse(raw) as DeliveryChannel[]) : []);
    } catch {
      setChannels([]);
    }
  }, [open, loadProfiles, loadTasks]);

  const availableTasks = useMemo(
    () =>
      tasks.filter(
        (task) => task.executionTarget !== "cloud" && (task.workflowId || task.recordingId),
      ),
    [tasks],
  );
  const selectedTask = availableTasks.find((task) => task.id === taskId);

  const resolvedPageUrl = normalizeWatchUrl(pageUrl);
  const canStart = Boolean(profileId && resolvedPageUrl && area && (action !== "task" || taskId));

  function commitPageUrl(): string {
    const normalized = normalizeWatchUrl(pageUrl);
    if (normalized !== pageUrl) setPageUrl(normalized);
    return normalized;
  }

  async function pickDirect() {
    const page = commitPageUrl();
    if (!profileId || !page || picking) return;
    setPicking(true);
    setPickError("");
    try {
      const target = await pickWatchArea(profileId, page);
      if (!target) {
        setPickError("Nothing was selected. Click the area in the browser and try again.");
        return;
      }
      const count = target.itemCount ?? 0;
      const label =
        target.text.trim().replace(/\s+/g, " ").slice(0, 48) ||
        target.name ||
        (target.tag ? `${target.tag} area` : "Selected area");
      setPageMode(target.pageMode === "spa" ? "spa" : "static");
      setArea({
        id: `picked_${Date.now()}`,
        label,
        description:
          count > 0 ? `${count} item${count === 1 ? "" : "s"} found here` : "Selected area",
        selector: target.selector,
        itemSelector: target.itemSelector ?? null,
        itemCount: count,
        stability: "good",
        role: target.role ?? "",
        tag: target.tag,
        sample: target.samples?.[0] ?? target.sampleKey ?? target.text,
        depth: 1,
        suggested: true,
      });
      toast(
        "success",
        count > 0
          ? `Found ${count} item${count === 1 ? "" : "s"} in this area.`
          : "Area selected. Pick another area if this is not the list.",
      );
    } catch (cause) {
      const message = toKeresError(cause).message || "Could not pick an area from the page.";
      setPickError(message);
      toast("error", message);
    } finally {
      try {
        await releaseWatchPreview(profileId, page);
      } catch {
        /* the preview may already be closed */
      }
      setPicking(false);
    }
  }

  async function createAlertWatch() {
    if (!area) return null;
    return createAlertOnlyWatchTask({
      profileId,
      name: watchName,
      label: area.label,
      watch: makeWatch(profileId, resolvedPageUrl, area, watchFields, pageMode),
      title: alertTitle,
      message: alertMessage,
      csv,
      remote,
      channels,
      stopOnFailure,
      onCreated: (created) => {
        createdTaskIdRef.current = created.id;
      },
    });
  }

  async function retryCreatedTask() {
    const taskId = createdTaskIdRef.current;
    if (!taskId) return null;
    const armed = await useWatchStore.getState().arm(taskId);
    if (!armed) {
      throw new Error(useWatchStore.getState().error ?? "Could not start watching.");
    }
    return useTaskStore.getState().tasks.find((task) => task.id === taskId) ?? null;
  }

  async function runSavedTask(watch: WatchTrigger) {
    const saved = await useWatchStore.getState().configure(taskId, [watch]);
    if (!saved) throw new Error(useWatchStore.getState().error ?? "Could not start the watch.");
    const armed = await useWatchStore.getState().arm(taskId);
    if (!armed) {
      throw new Error(useWatchStore.getState().error ?? "Could not start watching.");
    }
    return selectedTask;
  }

  async function cancel() {
    const page = normalizeWatchUrl(pageUrl);
    if (!saving && profileId && page) {
      await releaseWatchPreview(profileId, page);
    }
    onClose();
  }

  async function addPageValue() {
    const page = commitPageUrl();
    if (!profileId || !page || pickingField) return;
    setPickingField(true);
    setPickError("");
    try {
      const preview = await openWatchPreview(profileId, page);
      if (!preview) throw new Error("Could not open the page for picking.");
      const target = await pickElement(preview.sessionId, preview.pageId);
      if (!target) {
        setPickError("No value was selected. Click the text on the page and try again.");
        return;
      }
      const base =
        (target.name || target.text)
          .trim()
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "_")
          .replace(/^_+|_+$/g, "")
          .slice(0, 28) || `value_${watchFields.length + 1}`;
      let name = base;
      let suffix = 2;
      while (watchFields.some((field) => field.name === name)) name = `${base}_${suffix++}`;
      const attribute =
        target.href && target.tag === "a"
          ? "href"
          : target.tag === "input" || target.tag === "textarea"
            ? "value"
            : "text";
      setWatchFields((current) => [
        ...current,
        {
          name,
          label: target.text.trim().slice(0, 60) || target.name || name,
          selector: target.selector,
          attribute,
          scope: "page",
        },
      ]);
      setAlertMessage((current) => `${current}${current.trim() ? " " : ""}{{${name}}}`);
      toast("success", `Added {{${name}}} to this alert.`);
    } catch (cause) {
      const message = toKeresError(cause).message || "Could not capture that value.";
      setPickError(message);
      toast("error", message);
    } finally {
      try {
        await releaseWatchPreview(profileId, page);
      } catch {
        /* the preview may already be closed */
      }
      setPickingField(false);
    }
  }
  async function start() {
    if (!canStart || !area) return;
    const page = commitPageUrl();
    if (!page) return;
    setSaving(true);
    setStartError("");
    try {
      const watch = makeWatch(profileId, page, area, watchFields, pageMode);
      if (action === "record") {
        onRecord?.(watch);
        onClose();
        return;
      }
      const task =
        action === "notify"
          ? createdTaskIdRef.current
            ? await retryCreatedTask()
            : await createAlertWatch()
          : await runSavedTask(watch);
      if (task) {
        toast("success", `Watching ${area.label}.`);
        onCreated?.(task.id);
      }
      onClose();
    } catch (cause) {
      const message = toKeresError(cause).message || "Could not start watching.";
      setStartError(message);
      toast("error", message);
    } finally {
      setSaving(false);
    }
  }

  return (
    <Modal
      open={open}
      onClose={() => void cancel()}
      title={
        <span className="flex items-center gap-2">
          <Eye size={15} className="text-brand-500" />
          Watch a page
        </span>
      }
      wide
      footer={
        <div className="flex w-full items-center justify-between gap-2">
          <Button variant="ghost" size="sm" onClick={() => void cancel()}>
            Cancel
          </Button>
          <Button size="sm" disabled={!canStart || saving} onClick={() => void start()}>
            {saving ? "Starting..." : startError ? "Retry start" : "Start watching"}
          </Button>
        </div>
      }
    >
      <div className="space-y-4" data-testid="watch-wizard">
        <p className="text-xs text-muted">
          Choose what changes on the page, then choose what Keres should do. You can change this
          later.
        </p>

        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="Browser" htmlFor="watch-wizard-profile">
            <Select
              id="watch-wizard-profile"
              value={profileId}
              onChange={(event) => setProfileId(event.target.value)}
            >
              <option value="">Choose a browser...</option>
              {profiles.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {profile.name} · {profileBrowserLabel(profile)}
                </option>
              ))}
            </Select>
          </Field>
          <Field
            label="Page"
            htmlFor="watch-wizard-page"
            hint="A domain is enough — Keres adds https://."
          >
            <Input
              id="watch-wizard-page"
              value={pageUrl}
              onChange={(event) => setPageUrl(event.target.value)}
              onBlur={() => setPageUrl((value) => normalizeWatchUrl(value))}
              placeholder="example.com/inbox"
            />
          </Field>
        </div>

        <Field
          label="Task name"
          htmlFor="watch-wizard-name"
          hint="This is the name shown in Tasks."
        >
          <Input
            id="watch-wizard-name"
            value={watchName}
            onChange={(event) => setWatchName(event.target.value)}
            placeholder={area ? `Watch: ${area.label}` : "Watch: Latest news"}
          />
        </Field>

        <div className="rounded-xl border border-line p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <p className="text-sm font-medium text-text">What should Keres watch?</p>
              <p className="mt-0.5 text-xs text-muted">
                Pick the area that changes. Keres will show you the areas it recognizes.
              </p>
            </div>
            <div className="flex flex-wrap gap-2">
              <Button
                size="sm"
                variant="secondary"
                disabled={!profileId || !resolvedPageUrl || picking}
                onClick={() => void pickDirect()}
                data-testid="watch-wizard-pick-page"
              >
                <MousePointer2 size={12} />
                {picking
                  ? "Click the area in the browser..."
                  : area
                    ? "Pick another area"
                    : "Pick on page"}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={!profileId || !pageUrl.trim() || picking}
                onClick={() => {
                  if (commitPageUrl()) setOutlineOpen(true);
                }}
                data-testid="watch-wizard-browse"
              >
                <Eye size={12} /> Suggested areas
              </Button>
            </div>
          </div>
          {pickError ? <p className="mt-1 text-xs text-danger">{pickError}</p> : null}
          {startError ? <p className="mt-1 text-xs text-danger">{startError}</p> : null}
          {area ? (
            <div className="mt-2 rounded-lg bg-brand-500/5 px-3 py-2 text-xs text-text">
              <p className="font-medium">
                {area.label}
                {area.itemCount > 0
                  ? ` · ${area.itemCount} item${area.itemCount === 1 ? "" : "s"}`
                  : ""}
              </p>
              <p className="mt-0.5 text-muted">{area.description}</p>
              <p className="mt-1 text-[11px] text-faint">
                {pageMode === "spa"
                  ? "Keres will follow this page while it updates itself."
                  : "Keres will check this page every 5 minutes."}
              </p>
            </div>
          ) : (
            <p className="mt-2 text-xs text-faint">No area selected yet.</p>
          )}
        </div>

        <div className="space-y-2">
          <p className="text-sm font-medium text-text">What should happen?</p>
          {(
            [
              ["notify", Bell, "Notify me", "Send a Keres alert when it changes."],
              ["task", Play, "Run a saved task", "Run a task you already saved."],
              ["record", Video, "Record what to do", "Show Keres the steps after the change."],
            ] as const
          ).map(([value, Icon, label, hint]) => (
            <button
              key={value}
              type="button"
              onClick={() => setAction(value)}
              className={`flex w-full items-start gap-3 rounded-xl border px-3 py-2.5 text-left transition-colors ${
                action === value
                  ? "border-brand-500 bg-brand-500/10"
                  : "border-line bg-surface hover:bg-surface2"
              }`}
              data-testid={`watch-wizard-action-${value}`}
            >
              <Icon size={15} className="mt-0.5 shrink-0 text-brand-500" />
              <span className="min-w-0 flex-1">
                <span className="block text-sm font-medium text-text">{label}</span>
                <span className="mt-0.5 block text-[11px] text-muted">{hint}</span>
              </span>
              {action === value ? <Check size={14} className="text-brand-500" /> : null}
            </button>
          ))}
        </div>

        {action === "task" ? (
          <Field label="Task" htmlFor="watch-wizard-task">
            <Select
              id="watch-wizard-task"
              value={taskId}
              onChange={(event) => setTaskId(event.target.value)}
            >
              <option value="">Choose a saved task...</option>
              {availableTasks.map((task) => (
                <option key={task.id} value={task.id}>
                  {task.name}
                </option>
              ))}
            </Select>
          </Field>
        ) : null}

        {action === "notify" ? (
          <div className="space-y-3 rounded-xl border border-line bg-surface2/40 p-3">
            <div>
              <p className="text-sm font-medium text-text">Your alert</p>
              <p className="mt-0.5 text-xs text-muted">
                Write anything. Tap a value to place it in the message.
              </p>
            </div>
            <Field label="Title" htmlFor="watch-wizard-alert-title">
              <Input
                id="watch-wizard-alert-title"
                value={alertTitle}
                onChange={(event) => setAlertTitle(event.target.value)}
                placeholder="New item"
              />
            </Field>
            <Field label="Message" htmlFor="watch-wizard-alert-message">
              <textarea
                id="watch-wizard-alert-message"
                value={alertMessage}
                onChange={(event) => setAlertMessage(event.target.value)}
                rows={3}
                placeholder="New item: {{event_text}}"
                className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text placeholder:text-faint transition-colors focus:border-brand-500 focus:outline-none focus:ring-2 focus:ring-brand-500/30"
              />
            </Field>
            <div className="flex flex-wrap gap-1.5">
              {WATCH_TOKENS.map(({ label, token, description }) => (
                <button
                  key={token}
                  type="button"
                  title={description}
                  aria-label={`${label}: ${description}`}
                  onClick={() => setAlertMessage((current) => `${current}${token}`)}
                  className="rounded-full border border-line bg-surface px-2 py-1 text-[11px] text-muted hover:border-brand-500/40 hover:text-text"
                >
                  + {label}
                </button>
              ))}
              {watchFields.map((field) => {
                const token =
                  field.scope === "page" ? `{{${field.name}}}` : `{{item_${field.name}}}`;
                return (
                  <button
                    key={token}
                    type="button"
                    title={
                      field.scope === "page"
                        ? `The ${field.label || field.name} read from this page.`
                        : `The ${field.label || field.name} captured from each new item.`
                    }
                    aria-label={`${field.label || field.name}: the value captured for this alert`}
                    onClick={() => setAlertMessage((current) => `${current}${token}`)}
                    className="rounded-full border border-brand-500/30 bg-brand-500/5 px-2 py-1 text-[11px] text-brand-700 dark:text-brand-300"
                  >
                    + {field.label || field.name}
                  </button>
                );
              })}
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                disabled={!profileId || !resolvedPageUrl || pickingField}
                onClick={() => void addPageValue()}
                data-testid="watch-wizard-add-value"
              >
                <Plus size={12} />
                {pickingField ? "Click the value in the browser..." : "Add a value"}
              </Button>
              <span className="text-[11px] text-faint">
                Pick any text on the page and name it for this message.
              </span>
            </div>
            <div className="rounded-xl border border-line bg-surface2/40 p-3">
              <p className="mb-2 text-xs font-medium text-text">Also send to an app (optional)</p>
              <ScheduleAlertEditor
                remote={remote}
                onRemoteChange={setRemote}
                channels={channels}
                onChannelsChange={setChannels}
              />
            </div>
            <WatchCsvOptions
              value={csv}
              onChange={setCsv}
              variables={[
                "event_time",
                "event_text",
                "event_href",
                "event_url",
                "event_title",
                ...watchFields.map((field) =>
                  field.scope === "page" ? field.name : `item_${field.name}`,
                ),
              ]}
            />
            <p className="text-[11px] text-muted">
              {alertMessage.includes("{{event_text}}")
                ? "Preview: the actual new-item text is inserted when it happens."
                : "Tip: add New item text so each alert says what changed."}
            </p>
          </div>
        ) : null}

        <PageOutlinePicker
          open={outlineOpen}
          onClose={() => setOutlineOpen(false)}
          profileId={profileId}
          pageUrl={resolvedPageUrl}
          onChoose={(node, mode) => {
            setArea(node);
            setPageMode(mode === "spa" ? "spa" : "static");
            setOutlineOpen(false);
          }}
        />
      </div>
    </Modal>
  );
}
