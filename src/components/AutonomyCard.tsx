import { useEffect, useMemo, useState } from "react";

import { Button, Card, CardBody, CardHeader } from "./ui";
import { toKeresError } from "../lib/errors";
import { updateConfig } from "../services/ipc";
import { listIntegrationTools } from "../services/integrations";
import { logError, logInfo } from "../services/logger";
import { useAppStore } from "../stores/appStore";
import { useIntegrationStore } from "../stores/integrationStore";
import type { AutonomyPreset, ReportChannel } from "../types";

const PRESETS: { id: AutonomyPreset; title: string; description: string }[] = [
  {
    id: "automatic",
    title: "Automatic",
    description: "Runs end-to-end. Anything needing approval is skipped and listed in the report.",
  },
  {
    id: "supervised",
    title: "Supervised",
    description: "Pauses for important decisions — sending, writing, buying. The rest runs free.",
  },
  {
    id: "ask_always",
    title: "Ask on everything",
    description: "Pauses before any action that changes something, even small ones.",
  },
];

interface ChannelDraft {
  accountId: string;
  toolkit: string;
  toolSlug: string;
  destination: string;
  enabled: boolean;
}

function pickSendSlug(slugs: string[]): string | null {
  const upper = slugs.map((slug) => ({ slug, name: slug.toUpperCase() }));
  return (
    upper.find(({ name }) => name.includes("SEND_MESSAGE") || name.includes("SEND_EMAIL"))?.slug ??
    upper.find(({ name }) => name.includes("SEND"))?.slug ??
    null
  );
}

export function AutonomyCard() {
  const config = useAppStore((state) => state.config);
  const load = useAppStore((state) => state.load);
  const accounts = useIntegrationStore((state) => state.accounts);
  const loadAccounts = useIntegrationStore((state) => state.load);

  const [preset, setPreset] = useState<AutonomyPreset>(config?.autonomy.preset ?? "automatic");
  const [notifyOnCompletion, setNotifyOnCompletion] = useState(
    config?.autonomy.notifyOnCompletion ?? true,
  );
  const [notifyOnFailure, setNotifyOnFailure] = useState(config?.autonomy.notifyOnFailure ?? true);
  const [channels, setChannels] = useState<ChannelDraft[]>(() =>
    (config?.autonomy.reportChannels ?? []).map((channel) => ({
      accountId: channel.accountId,
      toolkit: "",
      toolSlug: channel.toolSlug,
      destination: channel.destination,
      enabled: true,
    })),
  );
  const [resolving, setResolving] = useState(false);
  const [saving, setSaving] = useState(false);
  const [status, setStatus] = useState<{ kind: "success" | "error"; message: string } | null>(null);

  useEffect(() => {
    void loadAccounts();
  }, [loadAccounts]);

  const usableAccounts = useMemo(
    () => accounts.filter((account) => account.status === "active" && !account.disabled),
    [accounts],
  );

  async function toggleChannel(accountId: string, toolkit: string, on: boolean) {
    if (!on) {
      setChannels((current) => current.filter((channel) => channel.accountId !== accountId));
      return;
    }
    setResolving(true);
    try {
      const tools = await listIntegrationTools(toolkit);
      const slug = pickSendSlug(tools.map((tool) => tool.slug));
      if (slug === null) {
        setStatus({
          kind: "error",
          message: `No send action found for ${toolkit} — connect a messaging toolkit instead.`,
        });
        return;
      }
      setChannels((current) => [
        ...current.filter((channel) => channel.accountId !== accountId),
        { accountId, toolkit, toolSlug: slug, destination: "", enabled: true },
      ]);
    } catch (cause) {
      const error = toKeresError(cause);
      setStatus({ kind: "error", message: error.message });
      logError("failed to resolve report send action", error.code);
    } finally {
      setResolving(false);
    }
  }

  async function handleSave() {
    const reportChannels: ReportChannel[] = [];
    for (const channel of channels) {
      const destination = channel.destination.trim();
      if (destination === "") {
        setStatus({
          kind: "error",
          message: "Every report channel needs a destination (email address or channel).",
        });
        return;
      }
      reportChannels.push({
        accountId: channel.accountId,
        toolSlug: channel.toolSlug,
        destination,
      });
    }
    setSaving(true);
    setStatus(null);
    try {
      await updateConfig({
        autonomyPreset: preset,
        notifyOnCompletion,
        notifyOnFailure,
        reportChannels,
      });
      await load();
      setStatus({ kind: "success", message: "Automation preferences saved." });
      logInfo("autonomy preferences saved");
    } catch (cause) {
      const error = toKeresError(cause);
      setStatus({ kind: "error", message: error.message });
      logError("failed to save autonomy preferences", error.code);
    } finally {
      setSaving(false);
    }
  }

  return (
    <Card>
      <CardHeader
        title="Automation"
        description="How much Keres asks before acting, and where run reports go."
      />
      <CardBody className="space-y-5">
        <div role="radiogroup" aria-label="Autonomy" className="space-y-2">
          {PRESETS.map((option) => (
            <label
              key={option.id}
              className={`flex cursor-pointer items-start gap-3 rounded-xl border px-3 py-2.5 transition-colors ${
                preset === option.id
                  ? "border-brand-500/50 bg-brand-500/5"
                  : "border-line hover:border-brand-500/30"
              }`}
            >
              <input
                type="radio"
                name="autonomy-preset"
                value={option.id}
                checked={preset === option.id}
                onChange={() => setPreset(option.id)}
                className="mt-1 accent-brand-500"
              />
              <span>
                <span className="block text-sm font-medium text-text">{option.title}</span>
                <span className="block text-xs text-muted">{option.description}</span>
              </span>
            </label>
          ))}
        </div>

        <div className="space-y-2">
          <p className="text-xs font-semibold uppercase tracking-wide text-faint">
            Keres reports (always on in-app)
          </p>
          <label className="flex cursor-pointer items-center gap-2.5 text-sm text-text">
            <input
              type="checkbox"
              checked={notifyOnCompletion}
              onChange={(event) => setNotifyOnCompletion(event.target.checked)}
              className="accent-brand-500"
            />
            Report finished runs
          </label>
          <label className="flex cursor-pointer items-center gap-2.5 text-sm text-text">
            <input
              type="checkbox"
              checked={notifyOnFailure}
              onChange={(event) => setNotifyOnFailure(event.target.checked)}
              className="accent-brand-500"
            />
            Report failed or blocked runs
          </label>
        </div>

        <div className="space-y-2">
          <p className="text-xs font-semibold uppercase tracking-wide text-faint">
            Also send reports to
          </p>
          {usableAccounts.length === 0 ? (
            <p className="text-xs text-faint">
              No connected messaging services. Connect Gmail or Slack under Integrations to get
              reports there.
            </p>
          ) : (
            usableAccounts.map((account) => {
              const draft = channels.find((channel) => channel.accountId === account.id);
              return (
                <div
                  key={account.id}
                  className="space-y-2 rounded-xl border border-line px-3 py-2.5"
                >
                  <label className="flex cursor-pointer items-center gap-2.5 text-sm text-text">
                    <input
                      type="checkbox"
                      checked={draft !== undefined}
                      disabled={resolving}
                      onChange={(event) =>
                        void toggleChannel(account.id, account.toolkit, event.target.checked)
                      }
                      className="accent-brand-500"
                    />
                    <span className="font-medium">{account.toolkit}</span>
                    {draft ? (
                      <span className="text-xs text-faint">via {draft.toolSlug}</span>
                    ) : null}
                  </label>
                  {draft ? (
                    <input
                      type="text"
                      value={draft.destination}
                      onChange={(event) =>
                        setChannels((current) =>
                          current.map((channel) =>
                            channel.accountId === account.id
                              ? { ...channel, destination: event.target.value }
                              : channel,
                          ),
                        )
                      }
                      placeholder="Destination — email address or #channel"
                      aria-label={`Report destination for ${account.toolkit}`}
                      className="w-full rounded-lg border border-line bg-surface px-2.5 py-1.5 text-sm text-text placeholder:text-faint focus-visible:outline-2 focus-visible:outline-brand-500"
                    />
                  ) : null}
                </div>
              );
            })
          )}
        </div>

        {status ? (
          <p
            role={status.kind === "error" ? "alert" : "status"}
            className={`text-xs font-medium ${status.kind === "error" ? "text-danger" : "text-success-strong dark:text-success"}`}
          >
            {status.message}
          </p>
        ) : null}

        <Button onClick={() => void handleSave()} disabled={saving || resolving} size="sm">
          {saving ? "Saving…" : "Save automation preferences"}
        </Button>
      </CardBody>
    </Card>
  );
}
