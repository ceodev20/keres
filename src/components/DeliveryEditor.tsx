import { useEffect, useState } from "react";

import { useIntegrationStore } from "../stores/integrationStore";
import { useTaskStore } from "../stores/taskStore";
import type { DeliveryChannel, TaskDefinition } from "../types";
import { Badge, Button, Field, Input, Select, Textarea } from "./ui";

const STATUS_TONES: Record<string, "neutral" | "success" | "warning" | "danger"> = {
  pending: "neutral",
  delivered: "success",
  failed: "danger",
  skipped: "warning",
};

function newChannelId(): string {
  return `del_${Date.now().toString(36)}_${Math.floor(Math.random() * 1e6).toString(36)}`;
}

/**
 * Per-task external delivery (Stage 25): where a finished attempt's result
 * goes outside Keres. Plain choice-first UI — service, action, optional
 * account, optional message template — with raw JSON escaping only for the
 * static arguments advanced users need.
 */
export function DeliveryEditor({ task }: { task: TaskDefinition }) {
  const updateDelivery = useTaskStore((state) => state.updateDelivery);
  const busy = useTaskStore((state) => state.busyId) === task.id;
  const deliveries = useTaskStore((state) => state.deliveriesByTask[task.id]);
  const loadDeliveries = useTaskStore((state) => state.loadDeliveries);
  const accounts = useIntegrationStore((state) => state.accounts);
  const loadIntegrations = useIntegrationStore((state) => state.load);

  const [toolkit, setToolkit] = useState("");
  const [toolSlug, setToolSlug] = useState("");
  const [accountId, setAccountId] = useState("");
  const [message, setMessage] = useState("{task} {status}: {summary}");
  const [extraArgs, setExtraArgs] = useState("");
  const [formError, setFormError] = useState<string | null>(null);
  // The destination form stays tucked away until asked for — most tasks
  // never notify anywhere, and the form is the tallest thing on the row.
  const [adding, setAdding] = useState(false);

  const channels = task.delivery?.channels ?? [];

  useEffect(() => {
    void loadDeliveries(task.id);
    void loadIntegrations();
  }, [task.id, loadDeliveries, loadIntegrations]);

  const editable =
    !busy &&
    (task.status === "draft" ||
      task.status === "ready" ||
      task.status === "scheduled" ||
      task.status === "disabled" ||
      task.status === "expired") &&
    task.executionTarget !== "recording";

  async function handleAdd(event: React.FormEvent) {
    event.preventDefault();
    setFormError(null);
    const cleanToolkit = toolkit.trim().toLowerCase();
    const cleanSlug = toolSlug.trim().toUpperCase();
    if (!cleanToolkit || !cleanSlug) {
      setFormError("Choose a service and an action.");
      return;
    }
    let args: Record<string, unknown> = {};
    if (extraArgs.trim()) {
      try {
        const parsed: unknown = JSON.parse(extraArgs);
        if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
          setFormError("Extra arguments must be a JSON object.");
          return;
        }
        args = parsed as Record<string, unknown>;
      } catch {
        setFormError("Extra arguments must be valid JSON.");
        return;
      }
    }
    if (message.trim() && args["text"] === undefined) args["text"] = message.trim();
    const channel: DeliveryChannel = {
      id: newChannelId(),
      toolkit: cleanToolkit,
      toolSlug: cleanSlug,
      connectedAccountId: accountId.trim() || null,
      arguments: args,
    };
    const ok = await updateDelivery(task.id, { channels: [...channels, channel] });
    if (ok) {
      setToolkit("");
      setToolSlug("");
      setAccountId("");
      setExtraArgs("");
      setAdding(false);
    } else {
      setFormError(useTaskStore.getState().error ?? "Could not save delivery.");
    }
  }

  async function handleRemove(channelId: string) {
    setFormError(null);
    const ok = await updateDelivery(task.id, {
      channels: channels.filter((channel) => channel.id !== channelId),
    });
    if (!ok) setFormError(useTaskStore.getState().error ?? "Could not save delivery.");
  }

  const matchingAccounts = accounts.filter(
    (account) => !toolkit.trim() || account.toolkit.toLowerCase() === toolkit.trim().toLowerCase(),
  );

  return (
    <div className="mt-2 space-y-2" data-testid={`delivery-editor-${task.id}`}>
      <p className="text-xs font-medium text-text">
        Notify on finish
        <span className="ml-1 font-normal text-muted">
          {channels.length === 0
            ? "— Keres only"
            : `— ${channels.length} destination(s) in addition to Keres`}
        </span>
      </p>

      {channels.length > 0 ? (
        <ul className="space-y-1">
          {channels.map((channel) => (
            <li
              key={channel.id}
              className="flex flex-wrap items-center gap-2 rounded-lg bg-surface2 px-3 py-1.5 text-xs"
              data-testid={`delivery-channel-${channel.id}`}
            >
              <span className="font-medium text-text">{channel.toolkit}</span>
              <span className="font-mono text-muted">{channel.toolSlug}</span>
              {editable ? (
                <button
                  type="button"
                  className="ml-auto text-danger-strong hover:underline disabled:opacity-40 dark:text-danger"
                  disabled={busy}
                  onClick={() => void handleRemove(channel.id)}
                >
                  Remove
                </button>
              ) : null}
            </li>
          ))}
        </ul>
      ) : null}

      {editable && !adding ? (
        <Button variant="ghost" size="sm" onClick={() => setAdding(true)}>
          + Notify somewhere else
        </Button>
      ) : null}
      {editable && adding ? (
        <form onSubmit={handleAdd} className="space-y-2 rounded-lg border border-line p-3">
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Service" htmlFor={`del-toolkit-${task.id}`}>
              <Input
                id={`del-toolkit-${task.id}`}
                value={toolkit}
                onChange={(event) => setToolkit(event.target.value)}
                placeholder="slack"
                autoComplete="off"
              />
            </Field>
            <Field label="Action" htmlFor={`del-action-${task.id}`}>
              <Input
                id={`del-action-${task.id}`}
                value={toolSlug}
                onChange={(event) => setToolSlug(event.target.value)}
                placeholder="SLACK_SEND_MESSAGE"
                autoComplete="off"
                className="font-mono"
              />
            </Field>
          </div>
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Account (optional)" htmlFor={`del-account-${task.id}`}>
              <Select
                id={`del-account-${task.id}`}
                value={accountId}
                onChange={(event) => setAccountId(event.target.value)}
              >
                <option value="">Default account</option>
                {matchingAccounts.map((account) => (
                  <option key={account.id} value={account.id}>
                    {account.toolkit} · {account.status}
                  </option>
                ))}
              </Select>
            </Field>
            <Field
              label="Message"
              htmlFor={`del-message-${task.id}`}
              hint="{task}, {status} and {summary} fill in per run. Sent as text."
            >
              <Textarea
                id={`del-message-${task.id}`}
                value={message}
                onChange={(event) => setMessage(event.target.value)}
                rows={2}
              />
            </Field>
          </div>
          <Field
            label="Extra arguments (JSON, optional)"
            htmlFor={`del-args-${task.id}`}
            hint='For actions needing more than text, e.g. {"channel": "#ops"}. Same placeholders apply.'
          >
            <Textarea
              id={`del-args-${task.id}`}
              value={extraArgs}
              onChange={(event) => setExtraArgs(event.target.value)}
              rows={2}
              className="font-mono"
              placeholder='{"channel": "#ops"}'
            />
          </Field>
          {formError ? (
            <p className="text-xs text-danger-strong dark:text-danger" role="alert">
              {formError}
            </p>
          ) : null}
          <div className="flex gap-1.5">
            <Button type="submit" disabled={busy}>
              Add destination
            </Button>
            <Button variant="ghost" type="button" onClick={() => setAdding(false)}>
              Cancel
            </Button>
          </div>
        </form>
      ) : null}

      {(deliveries ?? []).length > 0 ? (
        <ul className="space-y-1" data-testid={`delivery-history-${task.id}`}>
          {deliveries?.map((delivery) => (
            <li key={delivery.deliveryId} className="flex items-center gap-2 text-xs text-muted">
              <Badge tone={STATUS_TONES[delivery.status] ?? "neutral"}>{delivery.status}</Badge>
              <span className="font-mono">{delivery.toolSlug}</span>
              {delivery.errorCode ? <span>· {delivery.errorCode}</span> : null}
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
