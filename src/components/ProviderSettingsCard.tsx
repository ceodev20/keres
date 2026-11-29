import { useState } from "react";
import { KeyRound } from "lucide-react";

import { ConnectProviderModal } from "./ProviderConnect";
import { Button, Card, StatusDot } from "./ui";
import { catalogEntry, isProviderLive } from "../lib/providers";
import { useAgentStore } from "../stores/agentStore";
import type { AgentProviderKind } from "../types";

/** AI provider setup lives in Settings, not on the Tasks page. */
export function ProviderSettingsCard() {
  const providers = useAgentStore((state) => state.providers);
  const providersLoaded = useAgentStore((state) => state.providersLoaded);
  const [open, setOpen] = useState(false);
  const [initialKind, setInitialKind] = useState<AgentProviderKind | null>(null);
  const configured = providers.filter((provider) => provider.configured);

  return (
    <>
      <Card data-testid="provider-settings-card">
        <div className="flex flex-wrap items-center gap-3 px-5 py-4">
          <div className="min-w-52 flex-1">
            <p className="text-sm font-medium text-text">
              {configured.length > 0 ? "AI is connected" : "Connect an AI"}
            </p>
            <p className="mt-0.5 text-xs text-muted">
              AI providers power Smart step generation, judgment steps, and repairs. Keys stay in
              this machine's credential vault.
            </p>
          </div>
          {!providersLoaded ? (
            <p className="text-xs text-faint">Checking providers…</p>
          ) : (
            <div className="flex flex-wrap items-center gap-1.5">
              {configured.map((provider) => {
                const live = isProviderLive(provider);
                return (
                  <button
                    key={provider.providerId}
                    type="button"
                    onClick={() => {
                      setInitialKind(provider.providerId);
                      setOpen(true);
                    }}
                    title={
                      live
                        ? undefined
                        : (provider.error ?? "Saved but unreachable — select to fix.")
                    }
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-line bg-surface px-3 py-1 text-xs font-medium text-text transition-colors hover:border-brand-500/40 hover:bg-surface2"
                    data-testid={`setting-provider-${provider.providerId}`}
                  >
                    <StatusDot state={live ? "ok" : "error"} />
                    {catalogEntry(provider.providerId).label}
                  </button>
                );
              })}
              <Button
                variant={configured.length === 0 ? "primary" : "secondary"}
                size="sm"
                onClick={() => {
                  setInitialKind(null);
                  setOpen(true);
                }}
                data-testid="setting-add-provider"
              >
                <KeyRound size={12} aria-hidden="true" />
                {configured.length === 0 ? "Connect AI provider" : "Add provider"}
              </Button>
            </div>
          )}
        </div>
      </Card>
      <ConnectProviderModal
        open={open}
        onClose={() => {
          setOpen(false);
          setInitialKind(null);
        }}
        initialKind={initialKind}
      />
    </>
  );
}
