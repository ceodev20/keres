import { useEffect, useState } from "react";
import { Bell, Eye, Video } from "lucide-react";

import { Button, Field, Input, Modal, toast } from "./ui";
import { createAlertOnlyWatchTask } from "../services/watchTask";
import { pickWatchField, releaseWatchPreview } from "../services/watch";
import type { PickedContainer } from "../services/pagePicker";
import type { TaskDefinition, WatchField, WatchTrigger } from "../types";
import { useDeveloperMode } from "../hooks/useDeveloperMode";
import { defaultWatchCsv, WatchCsvOptions, type WatchCsvConfig } from "./WatchCsvOptions";

type PillAction = "notify" | "record";

const WATCH_TOKENS = [
  { label: "New item text", token: "{{event_text}}", description: "The text inside the new item." },
  { label: "Link", token: "{{event_href}}", description: "The item's link, when it has one." },
  { label: "Page title", token: "{{event_title}}", description: "The browser tab title." },
  { label: "When", token: "{{event_time}}", description: "When Keres detected the change." },
] as const;

function buildWatch(
  profileId: string,
  area: PickedContainer,
  developerMode: boolean,
  fields: WatchField[],
): WatchTrigger {
  return {
    watcherId: `watch_${Date.now()}`,
    profileId,
    pageUrl: area.pageUrl ?? "",
    target: { selector: area.selector },
    event: area.itemSelector ? "child_added" : "text_changed",
    filter: null,
    cooldownMs: 1_500,
    alertIncludeText: true,
    health: { reloadAfterMinutes: developerMode ? 0 : 5, watchdogMinutes: 0 },
    attribute: "class",
    itemKeyAttribute: area.keyAttribute || "href",
    openMode: "same_tab",
    itemSelector: area.itemSelector ?? null,
    listEdge: "any",
    ignoreScrollMs: 0,
    fields,
  };
}

/**
 * The pill's actionable watch setup. Browser and page are already known from
 * the live recorder, so this dialog never asks for them again.
 */
export function WatchAreaDialog({
  open,
  profileId,
  pageUrl,
  area,
  onClose,
  onStarted,
  onRecord,
}: {
  open: boolean;
  profileId: string;
  pageUrl: string;
  area: PickedContainer | null;
  onClose: () => void;
  onStarted?: (task: TaskDefinition) => void;
  onRecord?: (watch: WatchTrigger) => void;
}) {
  const developerMode = useDeveloperMode();
  const [action, setAction] = useState<PillAction>("notify");
  const [title, setTitle] = useState("New item");
  const [message, setMessage] = useState("New item: {{event_text}}");
  const [csv, setCsv] = useState<WatchCsvConfig>(defaultWatchCsv());
  const [saving, setSaving] = useState(false);
  const [fields, setFields] = useState<WatchField[]>([]);
  const [fieldBusy, setFieldBusy] = useState(false);

  useEffect(() => {
    if (!open) return;
    setAction("notify");
    setTitle("New item");
    setMessage("New item: {{event_text}}");
    setCsv(defaultWatchCsv());
    setSaving(false);
  }, [open, area?.selector]);

  if (!area) return null;
  const count = area.itemCount ?? 0;
  const label = area.text.trim().replace(/\s+/g, " ").slice(0, 60) || "this area";
  const watch = buildWatch(
    profileId,
    { ...area, pageUrl: area.pageUrl ?? pageUrl },
    developerMode,
    fields,
  );

  async function addField() {
    if (!area || fieldBusy) return;
    setFieldBusy(true);
    try {
      const target = await pickWatchField(
        profileId,
        area.pageUrl ?? pageUrl,
        area.selector,
        area.itemSelector,
      );
      const base =
        target.text
          .trim()
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "_")
          .replace(/^_+|_+$/g, "")
          .slice(0, 28) || `value_${fields.length + 1}`;
      let name = base;
      let suffix = 2;
      while (fields.some((field) => field.name === name)) name = `${base}_${suffix++}`;
      setFields((current) => [
        ...current,
        {
          name,
          label: target.text.trim().slice(0, 60) || name,
          selector: target.selector,
          attribute: target.attribute || "text",
        },
      ]);
      toast("success", `Added ${name}.`);
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not capture that value.");
    } finally {
      try {
        await releaseWatchPreview(profileId, area.pageUrl ?? pageUrl);
      } catch {
        /* the preview may already be closed */
      }
      setFieldBusy(false);
    }
  }
  const start = async () => {
    if (saving) return;
    setSaving(true);
    try {
      if (action === "record") {
        onRecord?.(watch);
        onClose();
        return;
      }
      const task = await createAlertOnlyWatchTask({
        profileId,
        label,
        watch,
        title,
        message,
        csv,
      });
      toast("success", `Watching ${label}.`);
      onStarted?.(task);
      onClose();
    } catch (cause) {
      toast("error", cause instanceof Error ? cause.message : "Could not start watching.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={
        <span className="flex items-center gap-2">
          <Eye size={15} className="text-brand-500" />
          Watch this area
        </span>
      }
      wide
      footer={
        <div className="flex w-full items-center justify-between gap-2">
          <Button variant="ghost" size="sm" onClick={onClose}>
            Cancel
          </Button>
          <Button size="sm" disabled={saving} onClick={() => void start()}>
            {saving ? "Starting..." : action === "record" ? "Continue to record" : "Start watching"}
          </Button>
        </div>
      }
    >
      <div className="space-y-4" data-testid="watch-area-dialog">
        <div className="rounded-xl border border-brand-500/30 bg-brand-500/5 px-3 py-2.5">
          <p className="text-sm font-medium text-text">{label}</p>
          <p className="mt-0.5 text-xs text-muted">
            {count > 0
              ? `${count} item${count === 1 ? "" : "s"} found here. Keres will watch this area.`
              : "This looks like a single element. Keres will watch it for changes."}
          </p>
          {area.samples?.length ? (
            <p className="mt-1 line-clamp-2 text-[11px] text-faint">
              For example: {area.samples.join(" · ")}
            </p>
          ) : null}
        </div>

        <div className="space-y-1.5 rounded-xl border border-line p-3">
          <div className="flex items-center justify-between gap-2">
            <p className="text-xs font-medium text-text">Details from each new item</p>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              disabled={fieldBusy}
              onClick={() => void addField()}
            >
              + {fieldBusy ? "Click the value..." : "Add a value"}
            </Button>
          </div>
          {fields.length === 0 ? (
            <p className="text-[11px] text-muted">
              Optional. Pick a title, price, author, or link inside one item and reuse it for every
              new item.
            </p>
          ) : (
            fields.map((field, index) => (
              <div key={field.name} className="flex items-center gap-2 text-[11px]">
                <Input
                  value={field.label || field.name}
                  onChange={(event) =>
                    setFields((current) =>
                      current.map((item, position) =>
                        position === index ? { ...item, label: event.target.value } : item,
                      ),
                    )
                  }
                  aria-label={`Name for ${field.name}`}
                />
                <span className="shrink-0 text-faint">{`{{item_${field.name}}}`}</span>
                <button
                  type="button"
                  aria-label={`Remove ${field.name}`}
                  className="shrink-0 text-faint hover:text-danger"
                  onClick={() =>
                    setFields((current) => current.filter((_, position) => position !== index))
                  }
                >
                  ×
                </button>
              </div>
            ))
          )}
        </div>

        <div className="grid gap-2 sm:grid-cols-2">
          {(
            [
              ["notify", Bell, "Notify me", "Send a Keres alert when a new item appears."],
              ["record", Video, "Record what to do", "Show Keres what to do with each new item."],
            ] as const
          ).map(([value, Icon, actionLabel, hint]) => (
            <button
              key={value}
              type="button"
              onClick={() => setAction(value)}
              className={`flex items-start gap-3 rounded-xl border px-3 py-2.5 text-left transition-colors ${
                action === value
                  ? "border-brand-500 bg-brand-500/10"
                  : "border-line bg-surface hover:bg-surface2"
              }`}
            >
              <Icon size={15} className="mt-0.5 shrink-0 text-brand-500" />
              <span>
                <span className="block text-sm font-medium text-text">{actionLabel}</span>
                <span className="mt-0.5 block text-[11px] text-muted">{hint}</span>
              </span>
            </button>
          ))}
        </div>

        {action === "notify" ? (
          <div className="space-y-3 rounded-xl border border-line bg-surface2/40 p-3">
            <Field label="Title" htmlFor="pill-watch-title">
              <Input
                id="pill-watch-title"
                value={title}
                onChange={(event) => setTitle(event.target.value)}
                placeholder="New item"
              />
            </Field>
            <Field label="Message" htmlFor="pill-watch-message">
              <textarea
                id="pill-watch-message"
                value={message}
                onChange={(event) => setMessage(event.target.value)}
                rows={3}
                className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text placeholder:text-faint transition-colors focus:border-brand-500 focus:outline-none focus:ring-2 focus:ring-brand-500/30"
              />
            </Field>
            <div className="flex flex-wrap gap-1.5">
              {WATCH_TOKENS.map(({ label: tokenLabel, token, description }) => (
                <button
                  key={token}
                  type="button"
                  title={description}
                  aria-label={`${tokenLabel}: ${description}`}
                  onClick={() => setMessage((current) => `${current}${token}`)}
                  className="rounded-full border border-line bg-surface px-2 py-1 text-[11px] text-muted hover:border-brand-500/40 hover:text-text"
                >
                  + {tokenLabel}
                </button>
              ))}
              {fields.map((field) => {
                const token = `{{item_${field.name}}}`;
                return (
                  <button
                    key={token}
                    type="button"
                    title={`The ${field.label || field.name} captured from each new item.`}
                    onClick={() => setMessage((current) => `${current}${token}`)}
                    className="rounded-full border border-brand-500/30 bg-brand-500/5 px-2 py-1 text-[11px] text-brand-700 dark:text-brand-300"
                  >
                    + {field.label || field.name}
                  </button>
                );
              })}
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
                ...fields.map((field) => `item_${field.name}`),
              ]}
            />
            <p className="text-[11px] text-muted">
              Use the buttons to put the new item's text, link, page title, or time into the
              message.
            </p>
          </div>
        ) : (
          <p className="rounded-xl border border-line bg-surface2/40 px-3 py-2 text-xs text-muted">
            After you finish recording, Keres will create the task and start watching this area.
          </p>
        )}
      </div>
    </Modal>
  );
}
