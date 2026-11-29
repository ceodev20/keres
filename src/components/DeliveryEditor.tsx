import { useEffect, useState } from "react";
import {
  DEFAULT_MESSAGE,
  NOTIFICATION_SERVICES,
  newChannelId,
  type NotificationService,
} from "../lib/notificationServices";

import { useIntegrationStore } from "../stores/integrationStore";
import { useTaskStore } from "../stores/taskStore";
import type { DeliveryChannel, TaskDefinition } from "../types";
import { Badge, Button, Field, Input, Select } from "./ui";

const STATUS_TONES: Record<string, "neutral" | "success" | "warning" | "danger"> = {
  pending: "neutral",
  delivered: "success",
  failed: "danger",
  skipped: "warning",
};

function serviceLabel(toolkit: string): string {
  return NOTIFICATION_SERVICES[toolkit.toLowerCase()]?.label ?? toolkit;
}

function channelDestination(channel: DeliveryChannel): string {
  const service = NOTIFICATION_SERVICES[channel.toolkit.toLowerCase()];
  if (!service) return "";
  const value = channel.arguments[service.destinationKey];
  return typeof value === "string" ? value : "";
}

/** Human name for a delivery record without exposing its tool slug (ADR-070). */
function serviceFromSlug(toolSlug: string): string {
  const prefix = toolSlug.split("_")[0]?.toLowerCase() ?? "";
  return NOTIFICATION_SERVICES[prefix]?.label ?? "Destination";
}

/**
 * Per-task external delivery. The user only chooses a connected notification
 * service and its destination; the action, account, and arguments are resolved
 * from the connected account so there is no tool/JSON configuration.
 */
export function DeliveryEditor({ task }: { task: TaskDefinition }) {
  const updateDelivery = useTaskStore((state) => state.updateDelivery);
  const busy = useTaskStore((state) => state.busyId) === task.id;
  const deliveries = useTaskStore((state) => state.deliveriesByTask[task.id]);
  const loadDeliveries = useTaskStore((state) => state.loadDeliveries);
  const accounts = useIntegrationStore((state) => state.accounts);
  const loadIntegrations = useIntegrationStore((state) => state.load);

  const [serviceKey, setServiceKey] = useState("");
  const [destination, setDestination] = useState("");
  const [formError, setFormError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  const channels = task.delivery?.channels ?? [];
  const connectedServices = Array.from(
    new Map(
      accounts
        .filter((account) => !account.disabled && account.status === "active")
        .map((account) => {
          const service = NOTIFICATION_SERVICES[account.toolkit.toLowerCase()];
          return service ? [service.key, service] : null;
        })
        .filter((entry): entry is [string, NotificationService] => entry !== null),
    ).values(),
  );
  const selectedService = serviceKey ? NOTIFICATION_SERVICES[serviceKey] : null;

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
    task.executionTarget !== "recording" &&
    task.executionTarget !== "workflow";

  async function handleAdd(event: React.FormEvent) {
    event.preventDefault();
    setFormError(null);
    if (!selectedService) {
      setFormError("Choose a connected notification service.");
      return;
    }
    const cleanDestination = destination.trim();
    if (!cleanDestination) {
      setFormError(`Enter the ${selectedService.destinationLabel.toLowerCase()}.`);
      return;
    }
    const account = accounts.find(
      (candidate) =>
        !candidate.disabled &&
        candidate.status === "active" &&
        candidate.toolkit.toLowerCase() === selectedService.key,
    );
    const channel: DeliveryChannel = {
      id: newChannelId(),
      toolkit: selectedService.key,
      toolSlug: selectedService.toolSlug,
      connectedAccountId: account?.id ?? null,
      arguments: selectedService.buildArguments(cleanDestination, DEFAULT_MESSAGE),
    };
    const ok = await updateDelivery(task.id, {
      channels: [...channels, channel],
      remote: task.delivery?.remote ?? false,
    });
    if (ok) {
      setServiceKey("");
      setDestination("");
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
          {channels.map((channel) => {
            const destinationValue = channelDestination(channel);
            return (
              <li
                key={channel.id}
                className="flex flex-wrap items-center gap-2 rounded-lg bg-surface2 px-3 py-1.5 text-xs"
                data-testid={`delivery-channel-${channel.id}`}
              >
                <span className="font-medium text-text">{serviceLabel(channel.toolkit)}</span>
                {destinationValue ? (
                  <span className="text-muted">{destinationValue}</span>
                ) : (
                  <span className="text-muted italic">No destination set</span>
                )}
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
            );
          })}
        </ul>
      ) : null}

      {editable && !adding ? (
        <Button
          variant="ghost"
          size="sm"
          onClick={() => setAdding(true)}
          disabled={connectedServices.length === 0}
        >
          + Notify somewhere else
        </Button>
      ) : null}

      {editable && adding ? (
        <form onSubmit={handleAdd} className="space-y-2 rounded-lg border border-line p-3">
          {connectedServices.length === 0 ? (
            <p className="text-xs text-muted">
              Connect Slack, Discord, Telegram, Gmail, or Outlook in Integrations first.
            </p>
          ) : (
            <>
              <div className="grid gap-2 sm:grid-cols-2">
                <Field label="Service" htmlFor={`del-service-${task.id}`}>
                  <Select
                    id={`del-service-${task.id}`}
                    value={serviceKey}
                    onChange={(event) => {
                      setServiceKey(event.target.value);
                      setDestination("");
                      setFormError(null);
                    }}
                  >
                    <option value="">Choose a connected service</option>
                    {connectedServices.map((service) => (
                      <option key={service.key} value={service.key}>
                        {service.label}
                      </option>
                    ))}
                  </Select>
                </Field>
                <Field
                  label={selectedService?.destinationLabel ?? "Destination"}
                  htmlFor={`del-destination-${task.id}`}
                  hint="Only the destination is needed. Keres sends a standard finish message."
                >
                  <Input
                    id={`del-destination-${task.id}`}
                    value={destination}
                    onChange={(event) => setDestination(event.target.value)}
                    placeholder={selectedService?.placeholder ?? "Choose a service first"}
                    autoComplete="off"
                    disabled={!selectedService}
                  />
                </Field>
              </div>
            </>
          )}
          {formError ? (
            <p className="text-xs text-danger-strong dark:text-danger" role="alert">
              {formError}
            </p>
          ) : null}
          <div className="flex gap-1.5">
            <Button type="submit" disabled={busy || connectedServices.length === 0}>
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
          {deliveries?.map((delivery) => {
            const channel = channels.find((entry) => entry.id === delivery.channelId);
            return (
              <li key={delivery.deliveryId} className="flex items-center gap-2 text-xs text-muted">
                <Badge tone={STATUS_TONES[delivery.status] ?? "neutral"}>{delivery.status}</Badge>
                <span>
                  {channel ? serviceLabel(channel.toolkit) : serviceFromSlug(delivery.toolSlug)}
                </span>
                {delivery.errorCode ? <span>· {delivery.errorCode}</span> : null}
              </li>
            );
          })}
        </ul>
      ) : null}
    </div>
  );
}
