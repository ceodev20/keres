import { useEffect, useMemo, useState } from "react";
import { Bell, MousePointer2, Plus, X } from "lucide-react";

import { Button, Field, Input, Modal, Switch, toast } from "./ui";
import { ScheduleAlertEditor } from "./ScheduleAlertEditor";
import { newStep } from "../lib/humanFlow";
import { pickElement } from "../services/pagePicker";
import { testAlert } from "../services/alert";
import type { DeliveryChannel } from "../types";

type AlertDraftStep = ReturnType<typeof newStep>;
type PickedValue = {
  name: string;
  label: string;
  selector: string;
  attribute: string;
};

const CORE_TOKENS = [
  { label: "Task name", token: "{{task_name}}", description: "The saved task name." },
  { label: "Checkpoint", token: "{{step}}", description: "The workflow step number." },
] as const;

function unknownTokens(message: string, allowed: Set<string>): string[] {
  const found: string[] = [];
  const re = /\{\{\s*([^},]+?)\s*\}\}/g;
  let match: RegExpExecArray | null = null;
  while ((match = re.exec(message))) {
    for (const name of match[1].split(",").map((value) => value.trim())) {
      if (name && !allowed.has(name)) found.push(name);
    }
  }
  return Array.from(new Set(found));
}

/** One calm screen for a workflow alert: message, Keres, optional app. */
export function AlertStepDialog({
  open,
  onClose,
  onAdd,
  variables = [],
  sessionId = null,
  pageId = null,
}: {
  open: boolean;
  onClose: () => void;
  onAdd: (step: AlertDraftStep | AlertDraftStep[]) => void;
  variables?: string[];
  sessionId?: string | null;
  pageId?: string | null;
}) {
  const [title, setTitle] = useState("Keres alert");
  const [message, setMessage] = useState("Checkpoint reached in this workflow.");
  const [channels, setChannels] = useState<DeliveryChannel[]>([]);
  const [remote, setRemoteState] = useState(true);
  const [stopOnFailure, setStopOnFailure] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [picked, setPicked] = useState<PickedValue[]>([]);
  const [picking, setPicking] = useState(false);
  const allowed = useMemo(
    () =>
      new Set([
        ...CORE_TOKENS.map(({ token }) => token.replace(/[{}]/g, "").trim()),
        ...variables.map((name) => name.trim()).filter(Boolean),
        ...picked.map((value) => value.name),
      ]),
    [variables, picked],
  );
  const badTokens = useMemo(() => unknownTokens(message, allowed), [message, allowed]);

  useEffect(() => {
    if (!open) return;
    try {
      const raw = localStorage.getItem("keres_alert_channels");
      if (raw) setChannels(JSON.parse(raw) as DeliveryChannel[]);
    } catch {
      /* ignore corrupt memory */
    }
  }, [open]);

  function reset() {
    setTitle("Keres alert");
    setMessage("Checkpoint reached in this workflow.");
    setRemoteState(true);
    setChannels([]);
    setStopOnFailure(false);
    setError(null);
    setPicked([]);
    setPicking(false);
  }

  function close() {
    reset();
    onClose();
  }

  async function test() {
    setTesting(true);
    setError(null);
    try {
      await testAlert({
        title: title.trim(),
        message: message.trim(),
        remote,
        channels,
        stopOnFailure,
      });
      toast("success", "Test alert sent.");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not send the test alert.");
    } finally {
      setTesting(false);
    }
  }

  async function addValue() {
    if (!sessionId || !pageId) {
      setError("Open this task's browser first, then add a value from the page.");
      return;
    }
    setPicking(true);
    setError(null);
    try {
      const target = await pickElement(sessionId, pageId);
      if (!target) {
        setError("No value was selected. Click the value in the page and try again.");
        return;
      }
      const base =
        (target.name || target.text)
          .trim()
          .toLowerCase()
          .replace(/[^a-z0-9]+/g, "_")
          .replace(/^_+|_+$/g, "")
          .slice(0, 28) || `value_${picked.length + 1}`;
      let name = base;
      let suffix = 2;
      while (
        variables.includes(name) ||
        picked.some((value) => value.name === name) ||
        CORE_TOKENS.some(({ token }) => token.replace(/[{}]/g, "") === name)
      ) {
        name = `${base}_${suffix++}`;
      }
      const attribute =
        target.href && target.tag === "a"
          ? "href"
          : target.tag === "input" || target.tag === "textarea"
            ? "value"
            : "text";
      setPicked((current) => [
        ...current,
        {
          name,
          label: target.text.trim().slice(0, 60) || target.name || name,
          selector: target.selector,
          attribute,
        },
      ]);
      setMessage((current) => `${current}${current.trim() ? " " : ""}{{${name}}}`);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Could not read that value from the page.");
    } finally {
      setPicking(false);
    }
  }

  function add() {
    if (!message.trim() || (!remote && channels.length === 0)) {
      setError("Write a message and choose Keres or a connected app.");
      return;
    }
    if (badTokens.length > 0) {
      setError(
        `This message uses values this task does not provide: ${badTokens.join(", ")}. Remove them or add the step that creates them.`,
      );
      return;
    }
    try {
      localStorage.setItem("keres_alert_channels", JSON.stringify(channels));
    } catch {
      /* memory is optional */
    }
    const steps: AlertDraftStep[] = picked.map((value) =>
      newStep("extract", {
        label: `Read ${value.label}`,
        selector: value.selector,
        variable: value.name,
        attribute: value.attribute,
      }),
    );
    steps.push(
      newStep("notify", {
        label: channels.length > 0 ? `Alert via ${channels[0].toolkit}` : "Alert me in Keres",
        alert: {
          title: title.trim(),
          message: message.trim(),
          remote,
          channels,
          stopOnFailure,
        },
      }),
    );
    onAdd(steps.length === 1 ? steps[0] : steps);
    close();
  }

  return (
    <Modal open={open} onClose={close} title="Send an alert">
      <div className="space-y-4" data-testid="alert-step-dialog">
        <p className="text-xs text-muted">
          Keres sends this alert when this step is reached during replay. No AI is used at replay.
        </p>
        <Field label="Title" htmlFor="alert-step-title">
          <Input
            id="alert-step-title"
            value={title}
            onChange={(event) => setTitle(event.target.value)}
            placeholder="Keres alert"
            data-testid="alert-step-title"
          />
        </Field>
        <Field label="Message" htmlFor="alert-step-message">
          <textarea
            id="alert-step-message"
            value={message}
            onChange={(event) => setMessage(event.target.value)}
            rows={3}
            className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text placeholder:text-faint transition-colors focus:border-brand-500 focus:outline-none focus:ring-2 focus:ring-brand-500/30"
            placeholder="Checkpoint reached in this workflow."
            data-testid="alert-step-message"
          />
        </Field>
        <div className="flex flex-wrap gap-1.5">
          {[
            ...CORE_TOKENS,
            ...variables.map((name) => ({
              label: name,
              token: `{{${name}}}`,
              description: "A value produced by an earlier step in this task.",
            })),
          ].map(({ label, token, description }) => (
            <button
              key={token}
              type="button"
              title={description}
              aria-label={`${label}: ${description}`}
              onClick={() => setMessage((current) => `${current}${token}`)}
              className="rounded-full border border-line bg-surface px-2 py-1 text-[11px] text-muted hover:border-brand-500/40 hover:text-text"
            >
              + {label}
            </button>
          ))}
        </div>
        {variables.length > 0 ? (
          <p className="text-[11px] text-muted">
            These values come from earlier steps. An AI summary or extracted value can be inserted
            the same way.
          </p>
        ) : null}
        {badTokens.length > 0 ? (
          <p className="text-xs text-danger">Not available here: {badTokens.join(", ")}.</p>
        ) : null}
        <div className="rounded-xl border border-line bg-surface2/50 p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <p className="text-xs font-medium text-text">Values from this page</p>
              <p className="mt-0.5 text-[11px] text-muted">
                Pick anything on the page. Keres reads it when this step is reached.
              </p>
            </div>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void addValue()}
              disabled={picking || !sessionId || !pageId}
              title={
                sessionId && pageId
                  ? "Pick a value from the open browser page"
                  : "Open the task's browser first"
              }
              data-testid="alert-step-pick-value"
            >
              <MousePointer2 size={12} />
              {picking ? "Click the value..." : "Add a value"}
            </Button>
          </div>
          {picked.length > 0 ? (
            <div className="mt-2 flex flex-wrap gap-1.5">
              {picked.map((value) => (
                <span
                  key={value.name}
                  className="inline-flex items-center gap-1 rounded-full border border-brand-500/30 bg-brand-500/5 px-2 py-1 text-[11px] text-brand-700 dark:text-brand-300"
                >
                  {value.label}
                  <code className="text-[10px]">{`{{${value.name}}}`}</code>
                  <button
                    type="button"
                    aria-label={`Remove ${value.name}`}
                    className="text-brand-700/70 hover:text-danger dark:text-brand-300/70"
                    onClick={() =>
                      setPicked((current) => current.filter((item) => item.name !== value.name))
                    }
                  >
                    <X size={10} />
                  </button>
                </span>
              ))}
            </div>
          ) : null}
        </div>
        <div className="rounded-xl border border-line bg-surface2/50 p-3">
          <p className="mb-2 flex items-center gap-2 text-xs font-medium text-text">
            <Bell size={13} className="text-brand-500" aria-hidden="true" /> Where should it go?
          </p>
          <ScheduleAlertEditor
            remote={remote}
            onRemoteChange={setRemoteState}
            channels={channels}
            onChannelsChange={setChannels}
          />
        </div>
        <label className="flex items-start gap-2 text-xs text-muted">
          <Switch checked={stopOnFailure} onChange={setStopOnFailure} label="Stop if alert fails" />
          <span className="pt-1">Advanced: stop the workflow when no destination accepts it.</span>
        </label>
        {error ? <p className="text-xs text-danger">{error}</p> : null}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={close}>
            Cancel
          </Button>
          <Button
            size="sm"
            variant="secondary"
            onClick={() => void test()}
            disabled={testing || (!remote && channels.length === 0)}
            data-testid="alert-step-test"
          >
            {testing ? "Sending..." : "Send test"}
          </Button>
          <Button size="sm" onClick={add} data-testid="alert-step-add">
            <Plus size={12} /> Add alert
          </Button>
        </div>
      </div>
    </Modal>
  );
}
