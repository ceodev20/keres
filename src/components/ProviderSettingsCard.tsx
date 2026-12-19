import { useEffect, useMemo, useState } from "react";
import { Check, KeyRound, Loader2, Settings2, Sparkles } from "lucide-react";

import { ConnectProviderModal } from "./ProviderConnect";
import { Button, Card, CardBody, StatusDot, toast } from "./ui";
import { catalogEntry, isProviderLive } from "../lib/providers";
import { toKeresError } from "../lib/errors";
import { updateWorkspaceSettings } from "../services/tenancy";
import { useAgentStore } from "../stores/agentStore";
import { useAuthStore } from "../stores/authStore";
import { useWorkspaceStore } from "../stores/workspaceStore";
import type { AgentProviderKind } from "../types";

type AiMode = "managed" | "byok";

/**
 * One AI surface. Managed AI needs no key and never shows a model name. Your
 * own key opens the provider picker and key form in place, so choosing it is
 * never a dead end. Routing is saved for the current workspace.
 */
export function ProviderSettingsCard() {
  const providers = useAgentStore((state) => state.providers);
  const providersLoaded = useAgentStore((state) => state.providersLoaded);
  const orgs = useWorkspaceStore((state) => state.orgs);
  const selectedWorkspaceId = useWorkspaceStore((state) => state.selectedWorkspaceId);
  const loadWorkspaces = useWorkspaceStore((state) => state.load);
  const loadProviders = useAgentStore((state) => state.loadProviders);
  const authStatus = useAuthStore((state) => state.status);
  const loadAuth = useAuthStore((state) => state.load);

  const [mode, setMode] = useState<AiMode>("managed");
  const [saving, setSaving] = useState(false);
  const [openManage, setOpenManage] = useState(false);
  const [initialKind, setInitialKind] = useState<AgentProviderKind | null>(null);

  const configured = useMemo(
    () => providers.filter((provider) => provider.configured),
    [providers],
  );

  const workspace = useMemo(() => {
    for (const org of orgs) {
      const found = org.workspaces.find((item) => item.workspaceId === selectedWorkspaceId);
      if (found) return { org, workspace: found };
    }
    return null;
  }, [orgs, selectedWorkspaceId]);

  useEffect(() => {
    if (!workspace) return;
    setMode(workspace.workspace.llmRoutingMode === "byok" ? "byok" : "managed");
  }, [workspace?.workspace.workspaceId, workspace?.workspace.llmRoutingMode, workspace]);

  useEffect(() => {
    void loadProviders();
  }, [loadProviders]);

  useEffect(() => {
    if (orgs.length === 0) void loadWorkspaces();
  }, [orgs.length, loadWorkspaces]);

  useEffect(() => {
    if (!authStatus) void loadAuth();
  }, [authStatus, loadAuth]);

  const managedAvailable = Boolean(authStatus?.signedIn);

  const persist = async (next: AiMode) => {
    if (!workspace) return true;
    setSaving(true);
    try {
      await updateWorkspaceSettings(workspace.org.org.orgId, workspace.workspace.workspaceId, {
        llmRoutingMode: next,
      });
      await loadWorkspaces();
      return true;
    } catch (error) {
      toast("error", toKeresError(error).message);
      return false;
    } finally {
      setSaving(false);
    }
  };

  async function choose(next: AiMode) {
    if (next === "managed" && !managedAvailable) {
      toast("info", "Sign in to use Managed AI. Free includes 2,000 AI credits each month.");
      return;
    }
    setMode(next);
    if (next === "managed") {
      await persist("managed");
      return;
    }
    if (configured.length === 0) {
      setMode("byok");
      setInitialKind(null);
      setOpenManage(true);
      return;
    }
    await persist("byok");
  }

  async function closeManage() {
    setOpenManage(false);
    setInitialKind(null);
    await loadProviders();
    const live = useAgentStore.getState().providers.some((provider) => provider.configured);
    if (mode === "byok" && !live) {
      setMode("managed");
      return;
    }
    if (mode === "byok" && live) await persist("byok");
  }

  return (
    <>
      <Card data-testid="provider-settings-card">
        <CardBody className="space-y-4">
          <div>
            <p className="text-sm font-medium text-text">How should AI run?</p>
            <p className="mt-0.5 text-xs text-muted">
              {workspace
                ? `Applies to ${workspace.workspace.name}. Managed AI uses your plan; your own key is billed by your provider.`
                : "Choose managed AI with a Keres account, or connect your own provider key."}
            </p>
          </div>

          <div className="grid gap-2 sm:grid-cols-2" role="radiogroup" aria-label="AI mode">
            <button
              type="button"
              role="radio"
              aria-checked={mode === "managed"}
              onClick={() => void choose("managed")}
              disabled={saving}
              className={`rounded-xl border p-3 text-left transition-colors ${
                mode === "managed"
                  ? "border-brand-500 bg-brand-500/5"
                  : "border-line bg-surface hover:border-brand-500/40"
              }`}
              data-testid="ai-mode-managed"
            >
              <span className="flex items-center gap-2 text-sm font-medium text-text">
                <Sparkles size={14} className="text-brand-500" aria-hidden="true" />
                Managed AI
                {mode === "managed" ? (
                  <Check size={13} className="ml-auto text-brand-500" aria-hidden="true" />
                ) : null}
              </span>
              <span className="mt-1 block text-xs text-muted">
                {managedAvailable
                  ? "Uses your plan's AI credits. No key needed, no setup."
                  : "Sign in to use Managed AI. Free includes 2,000 AI credits each month."}
              </span>
            </button>
            <button
              type="button"
              role="radio"
              aria-checked={mode === "byok"}
              onClick={() => void choose("byok")}
              disabled={saving}
              className={`rounded-xl border p-3 text-left transition-colors ${
                mode === "byok"
                  ? "border-brand-500 bg-brand-500/5"
                  : "border-line bg-surface hover:border-brand-500/40"
              }`}
              data-testid="ai-mode-byok"
            >
              <span className="flex items-center gap-2 text-sm font-medium text-text">
                <KeyRound size={14} className="text-brand-500" aria-hidden="true" />
                My own key
                {mode === "byok" ? (
                  <Check size={13} className="ml-auto text-brand-500" aria-hidden="true" />
                ) : null}
              </span>
              <span className="mt-1 block text-xs text-muted">
                Use your provider account. Keys stay on this device.
              </span>
            </button>
          </div>

          {mode === "managed" ? (
            <div
              className="rounded-xl border border-line bg-surface2/50 p-3"
              data-testid="ai-managed-note"
            >
              <div className="flex items-center gap-2 text-sm text-text">
                <StatusDot state={managedAvailable ? "ok" : "error"} />
                {managedAvailable ? "Ready with Managed AI" : "Sign in to use Managed AI"}
              </div>
              <p className="mt-1 text-xs text-muted">
                {managedAvailable
                  ? configured.length > 0
                    ? "Your saved provider keys stay on this device but are not used while Managed AI is selected."
                    : "No provider key, account, or model setup is needed."
                  : authStatus?.signedIn
                    ? "Managed AI is included on every account. Free gets 2,000 credits/month; upgrade for more."
                    : "Sign in with a Pro account, or choose My own key."}
              </p>
            </div>
          ) : !providersLoaded ? (
            <div className="space-y-2" aria-label="Loading AI providers">
              {[0, 1].map((row) => (
                <div key={row} className="h-11 animate-pulse rounded-xl bg-surface2" />
              ))}
            </div>
          ) : (
            <div className="space-y-3" data-testid="ai-byok-panel">
              {configured.length === 0 ? (
                <p className="text-xs text-muted">
                  No provider connected yet. Connect one below to finish this choice.
                </p>
              ) : (
                <ul className="space-y-1.5">
                  {configured.map((provider) => {
                    const live = isProviderLive(provider);
                    const label = catalogEntry(provider.providerId).label;
                    return (
                      <li key={provider.providerId}>
                        <button
                          type="button"
                          onClick={() => {
                            setInitialKind(provider.providerId);
                            setOpenManage(true);
                          }}
                          className="flex w-full items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2.5 text-left transition-colors hover:border-brand-500/40 hover:bg-surface2"
                          data-testid={`setting-provider-${provider.providerId}`}
                        >
                          <StatusDot state={live ? "ok" : "error"} />
                          <span className="min-w-0 flex-1">
                            <span className="block text-sm font-medium text-text">{label}</span>
                            <span className="block text-xs text-muted">
                              {live ? "Connected and ready" : (provider.error ?? "Needs attention")}
                            </span>
                          </span>
                          <Settings2 size={13} className="text-faint" aria-hidden="true" />
                        </button>
                      </li>
                    );
                  })}
                </ul>
              )}

              <Button
                size="sm"
                variant={configured.length === 0 ? "primary" : "secondary"}
                onClick={() => {
                  setInitialKind(null);
                  setOpenManage(true);
                }}
                data-testid="setting-add-provider"
              >
                <KeyRound size={12} aria-hidden="true" />
                {configured.length === 0 ? "Connect AI provider" : "Add provider"}
              </Button>

              {configured.length === 0 ? (
                <p className="text-xs text-faint">
                  Your own key becomes active only after it connects successfully.
                </p>
              ) : null}
            </div>
          )}

          {saving ? (
            <p className="flex items-center gap-1.5 text-xs text-muted" role="status">
              <Loader2 size={12} className="animate-spin" aria-hidden="true" />
              Saving AI choice&hellip;
            </p>
          ) : null}
        </CardBody>
      </Card>

      <ConnectProviderModal
        open={openManage}
        onClose={() => void closeManage()}
        initialKind={initialKind}
      />
    </>
  );
}
