import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { ArrowUpRight, Bot, KeyRound, Play, Trash2 } from "lucide-react";

import { AgentWizard } from "../components/AgentWizard";
import { BuiltInAiCard } from "../components/BuiltInAiCard";
import { ConnectProviderModal } from "../components/ProviderConnect";
import { Badge, Button, Card, ConfirmDialog, SectionHeader, StatusDot } from "../components/ui";
import { EmptyState } from "../components/EmptyState";
import { LoadingState } from "../components/LoadingState";
import { catalogEntry } from "../lib/providers";
import { useAgentStore } from "../stores/agentStore";
import type { AgentProviderKind, AgentSummary, ApprovalPreset, McpAccessPreset } from "../types";

const PRESET_LABELS: Record<McpAccessPreset, string> = {
  observe_only: "Observe only",
  browse_and_interact: "Browse & interact",
  fully_automate: "Fully automate",
};

/** Stage 22 human-readable approval-policy labels. */
const APPROVAL_LABELS: Record<ApprovalPreset, string> = {
  safe: "Asks before page actions",
  balanced: "Asks about powerful actions",
  autonomous: "Runs without asking",
};

/** Chips shown in the page header: one per provider the user has connected,
 *  plus a connect button. Clicking a chip manages that provider. */
function ProviderChips({ onManage }: { onManage: (kind: AgentProviderKind) => void }) {
  const providers = useAgentStore((state) => state.providers);
  const connected = providers.filter((provider) => provider.configured);

  return (
    <div className="flex flex-wrap items-center gap-1.5" data-testid="provider-chips">
      {connected.map((provider) => (
        <button
          key={provider.providerId}
          type="button"
          onClick={() => onManage(provider.providerId)}
          className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-line bg-surface px-3 py-1 text-xs font-medium text-text transition-colors hover:border-brand-500/40 hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
          data-testid={`chip-${provider.providerId}`}
        >
          <StatusDot state="ok" />
          {catalogEntry(provider.providerId).label}
        </button>
      ))}
      <Button
        variant={connected.length === 0 ? "primary" : "secondary"}
        size="sm"
        onClick={() => onManage(connected.length === 0 ? "openai" : connected[0].providerId)}
        data-testid="add-provider"
      >
        <KeyRound size={12} aria-hidden="true" />
        {connected.length === 0 ? "Connect AI provider" : "Add provider"}
      </Button>
    </div>
  );
}

export function Agents() {
  const { agents, running, loading, load, initAgentEvents, loadProviders, providersLoading } =
    useAgentStore();
  const [wizardOpen, setWizardOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<AgentSummary | null>(null);
  const [manageKind, setManageKind] = useState<AgentProviderKind | null>(null);
  const providers = useAgentStore((state) => state.providers);
  const anyConnected = useMemo(
    () => providers.some((provider) => provider.configured),
    [providers],
  );

  useEffect(() => {
    void initAgentEvents();
    void load();
    void loadProviders();
  }, [load, initAgentEvents, loadProviders]);

  if (loading && agents.length === 0) {
    return <LoadingState label="Loading agents..." />;
  }

  return (
    <div className="space-y-5">
      <SectionHeader
        title="Agents"
        description="Give a browser profile a goal and a permission level. Agents run inside Keres using the same isolated profiles and automation you already use."
        actions={
          <Button size="sm" onClick={() => setWizardOpen(true)} data-testid="open-agent-wizard">
            New Agent
          </Button>
        }
      />

      {!providersLoading && !anyConnected && agents.length === 0 ? (
        <Card data-testid="connect-ai-nudge">
          <div className="flex flex-wrap items-center gap-3 px-5 py-4">
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-gradient text-white shadow-glow-sm">
              <Bot size={16} aria-hidden="true" />
            </span>
            <div className="min-w-0 flex-1">
              <p className="text-sm font-medium text-text">Connect an AI to get started</p>
              <p className="mt-0.5 text-xs text-muted">
                Pick a provider and paste its API key — that's it. Keys stay in this machine's
                credential vault.
              </p>
            </div>
            <ProviderChips onManage={setManageKind} />
          </div>
        </Card>
      ) : null}

      {agents.length > 0 || anyConnected ? (
        <div className="flex items-center justify-between gap-2">
          <ProviderChips onManage={setManageKind} />
        </div>
      ) : null}

      <BuiltInAiCard />

      {agents.length === 0 ? (
        <EmptyState
          icon={<Bot size={20} aria-hidden="true" />}
          title="No agents yet"
          description="Create an agent to run bounded browser tasks on one of your profiles. You choose the AI, the profile and what it may do."
          action={
            <Button size="sm" onClick={() => setWizardOpen(true)}>
              Create your first agent
            </Button>
          }
        />
      ) : (
        <ul className="grid grid-cols-1 gap-4 lg:grid-cols-2" data-testid="agent-grid">
          {agents.map((agent) => (
            <li key={agent.id}>
              <AgentCard
                agent={agent}
                running={running.some((entry) => entry.agentId === agent.id)}
                onDelete={() => setDeleteTarget(agent)}
              />
            </li>
          ))}
        </ul>
      )}

      <section className="pt-2">
        <Card>
          <div className="flex items-start gap-3 px-5 py-4">
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-surface2 text-muted">
              <Bot size={16} aria-hidden="true" />
            </span>
            <div>
              <p className="text-sm font-medium text-text">Agents work inside your rules</p>
              <p className="mt-0.5 text-xs text-muted">
                Every action an agent takes passes the same permission boundary as the rest of
                Keres. Runs are step-limited and can be stopped at any moment.
              </p>
            </div>
          </div>
        </Card>
      </section>

      <AgentWizard open={wizardOpen} onClose={() => setWizardOpen(false)} />

      <ConnectProviderModal
        open={manageKind !== null}
        onClose={() => setManageKind(null)}
        initialKind={manageKind}
      />

      <ConfirmDialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (deleteTarget) void useAgentStore.getState().remove(deleteTarget.id);
          setDeleteTarget(null);
        }}
        title={`Delete ${deleteTarget?.name ?? "agent"}?`}
        confirmLabel="Delete agent"
        message={
          <>The agent definition and its run history will be removed. Profiles are not touched.</>
        }
      />
    </div>
  );
}

function AgentCard({
  agent,
  running,
  onDelete,
}: {
  agent: AgentSummary;
  running: boolean;
  onDelete: () => void;
}) {
  return (
    <Card
      className="h-full transition-all duration-150 hover:border-brand-500/40 hover:shadow-glow-sm"
      data-testid="agent-card"
    >
      <div className="px-5 pt-4">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <Link
                to={`/agents/${agent.id}`}
                className="truncate text-base font-semibold text-text hover:text-brand-600 focus-visible:outline-2 focus-visible:outline-brand-500 dark:hover:text-brand-300"
                data-testid="agent-name-link"
              >
                {agent.name}
              </Link>
              <ArrowUpRight size={13} aria-hidden="true" className="shrink-0 text-faint" />
            </div>
            {agent.description ? (
              <p className="mt-1 line-clamp-2 text-xs text-muted">{agent.description}</p>
            ) : null}
            <p className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted">
              <Badge tone="brand">{catalogEntry(agent.providerId).label}</Badge>
              <span>{agent.model}</span>
              <span aria-hidden="true">·</span>
              <span>{PRESET_LABELS[agent.permissionPreset]}</span>
              <span aria-hidden="true">·</span>
              <span data-testid="agent-card-policy">
                {APPROVAL_LABELS[agent.approvalPolicy.preset]}
              </span>
            </p>
          </div>
          <button
            type="button"
            aria-label={`Actions for ${agent.name}`}
            onClick={onDelete}
            disabled={running}
            className="shrink-0 rounded-lg p-1.5 text-faint transition-colors hover:bg-surface2 hover:text-danger-strong focus-visible:outline-2 focus-visible:outline-brand-500 disabled:opacity-40 dark:hover:text-danger"
          >
            <Trash2 size={15} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="px-5 pb-4 pt-3">
        <div className="flex items-center justify-between">
          <span className={`text-xs font-medium ${running ? "text-success" : "text-faint"}`}>
            {running ? "Running" : "Idle"}
          </span>
          <Link
            to={`/agents/${agent.id}`}
            className="inline-flex items-center gap-1.5 rounded-xl bg-brand-gradient px-3 py-1.5 text-xs font-medium text-white shadow-glow-sm transition-all hover:brightness-110"
          >
            <Play size={11} aria-hidden="true" /> Open &amp; run
          </Link>
        </div>
      </div>
    </Card>
  );
}
