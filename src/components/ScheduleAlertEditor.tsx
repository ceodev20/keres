import { useEffect, useState } from "react";
import { Bell, Plus, Trash2 } from "lucide-react";

import { useIntegrationStore } from "../stores/integrationStore";
import type { DeliveryChannel } from "../types";
import {
  NOTIFICATION_SERVICES,
  newChannelId,
  type NotificationService,
} from "../lib/notificationServices";
import { Button, Field, Input, Select } from "./ui";

const MESSAGE = "{task} {status}: {summary}";

export function ScheduleAlertEditor({
  remote,
  onRemoteChange,
  channels,
  onChannelsChange,
}: {
  remote: boolean;
  onRemoteChange: (value: boolean) => void;
  channels: DeliveryChannel[];
  onChannelsChange: (channels: DeliveryChannel[]) => void;
}) {
  const accounts = useIntegrationStore((state) => state.accounts);
  const load = useIntegrationStore((state) => state.load);
  const [serviceKey, setServiceKey] = useState("");
  const [destination, setDestination] = useState("");
  const [adding, setAdding] = useState(false);

  useEffect(() => {
    void load();
  }, [load]);

  const connected = Array.from(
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

  const add = () => {
    if (!selectedService || !destination.trim()) return;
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
      arguments: selectedService.buildArguments(destination.trim(), MESSAGE),
    };
    onChannelsChange([...channels, channel]);
    setServiceKey("");
    setDestination("");
    setAdding(false);
  };

  const destinationFor = (channel: DeliveryChannel): string => {
    const service = NOTIFICATION_SERVICES[channel.toolkit.toLowerCase()];
    if (!service) return "";
    const value = channel.arguments[service.destinationKey];
    return typeof value === "string" ? value : "";
  };

  return (
    <div
      className="space-y-2 rounded-lg border border-line bg-surface2 p-3"
      data-testid="schedule-alert-editor"
    >
      <div className="flex items-start gap-2">
        <input
          id="schedule-remote-alert"
          type="checkbox"
          checked={remote}
          onChange={(event) => onRemoteChange(event.target.checked)}
          className="mt-0.5 h-4 w-4 accent-brand-600"
        />
        <label htmlFor="schedule-remote-alert" className="min-w-0 flex-1 cursor-pointer">
          <span className="flex items-center gap-1.5 text-xs font-medium text-text">
            <Bell size={13} className="text-brand-500" aria-hidden="true" /> Keres Remote &amp;
            Alerts
          </span>
          <span className="mt-0.5 block text-[11px] text-muted">
            Push and in-app alerts for every run: success, failure, missed runs, and anything that
            needs your attention. Recommended.
          </span>
        </label>
      </div>

      {channels.length > 0 ? (
        <ul className="space-y-1">
          {channels.map((channel) => {
            const service = NOTIFICATION_SERVICES[channel.toolkit.toLowerCase()];
            return (
              <li
                key={channel.id}
                className="flex items-center gap-2 rounded-md bg-surface px-2.5 py-1.5 text-xs"
              >
                <span className="font-medium text-text">{service?.label ?? channel.toolkit}</span>
                <span className="truncate text-muted">{destinationFor(channel)}</span>
                <button
                  type="button"
                  className="ml-auto text-danger hover:underline"
                  onClick={() =>
                    onChannelsChange(channels.filter((item) => item.id !== channel.id))
                  }
                  aria-label={`Remove ${service?.label ?? channel.toolkit} alert`}
                >
                  <Trash2 size={12} />
                </button>
              </li>
            );
          })}
        </ul>
      ) : null}

      {adding ? (
        <div className="space-y-2 rounded-md border border-line bg-surface p-2.5">
          <div className="grid gap-2 sm:grid-cols-2">
            <Field label="Connected app" htmlFor="schedule-alert-service">
              <Select
                id="schedule-alert-service"
                value={serviceKey}
                onChange={(event) => setServiceKey(event.target.value)}
              >
                <option value="">Choose...</option>
                {connected.map((service) => (
                  <option key={service.key} value={service.key}>
                    {service.label}
                  </option>
                ))}
              </Select>
            </Field>
            <Field
              label={selectedService?.destinationLabel ?? "Destination"}
              htmlFor="schedule-alert-destination"
            >
              <Input
                id="schedule-alert-destination"
                value={destination}
                onChange={(event) => setDestination(event.target.value)}
                placeholder={selectedService?.placeholder ?? "Choose an app first"}
                disabled={!selectedService}
              />
            </Field>
          </div>
          <div className="flex gap-2">
            <Button size="sm" onClick={add} disabled={!selectedService || !destination.trim()}>
              Add destination
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setAdding(false)}>
              Cancel
            </Button>
          </div>
        </div>
      ) : (
        <Button
          size="sm"
          variant="ghost"
          onClick={() => setAdding(true)}
          disabled={connected.length === 0}
        >
          <Plus size={12} /> Add a connected app
        </Button>
      )}
      {connected.length === 0 ? (
        <p className="text-[11px] text-faint">
          Connect Slack, Discord, Telegram, Gmail, or Outlook in Integrations to send alerts there
          too.
        </p>
      ) : null}
    </div>
  );
}
