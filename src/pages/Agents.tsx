import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { ArrowUpRight, Bot, KeyRound, Play, Trash2 } from "lucide-react";

import { AgentWizard } from "../components/AgentWizard";
import { ConnectProviderModal } from "../components/ProviderConnect";
import { HumanRecordingsPanel } from "../components/HumanRecordingsPanel";
import { RecordingsPanel } from "../components/RecordingsPanel";
import { TasksPanel } from "../components/TasksPanel";
import { Badge, Button, Card, ConfirmDialog, SectionHeader, StatusDot } from "../components/ui";
import { EmptyState } from "../components/EmptyState";
import { LoadingState } from "../components/LoadingState";
import { catalogEntry } from "../lib/providers";
import { useAgentStore } from "../stores/agentStore";
import { useTaskStore } from "../stores/taskStore";
import type { AgentProviderKind, AgentSummary, ApprovalPreset, McpAccessPreset } from "../types";

const PRESET_LABELS: Record<McpAccessPreset, string> = {
  observe_only: "Observe only",
  browse_and_interact: "Browse & interact",
  fully_automate: "Fully automate",
};

const APPROVAL_LABELS: Record<ApprovalPreset, string> = {
  safe: "Asks before page actions",
  balanced: "Asks about powerful actions",
  autonomous: "Runs without asking",
};

function ProviderChips({ onManage }: { onManage: (kind: AgentProviderKind | null) => void }) {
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
        onClick={() => onManage(null)}
        data-testid="add-provider"
      >
        <KeyRound size={12} aria-hidden="true" />
        {connected.length === 0 ? "Connect AI provider" : "Add provider"}
      </Button>
    </div>
  );
}

/**
 * Unified Automations page.
 *
 * Previously this was two confusing tabs — Agents and Tasks — each with its
 * own goal prompt. Now there is ONE entity: an automation = (AI + profile +
 * permissions). You give it a goal when you run it (in its detail page).
 * Tasks are just that automation's job history, surfaced inline and in detail,
 * with no duplicate prompt.
 */
export function Agents() {
  const { agents, running, loading, load, initAgentEvents, loadProviders, providersLoading } =
    useAgentStore();
  const tasks = useTaskStore((state) => state.tasks);
  const tasksLoading = useTaskStore((state) => state.loading);
  const initTaskEvents = useTaskStore((state) => state.initTaskEvents);
  const loadTasks = useTaskStore((state) => state.load);
  const [wizardOpen, setWizardOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<AgentSummary | null>(null);
  const [manageKind, setManageKind] = useState<AgentProviderKind | null>(null);
  const [providerModalOpen, setProviderModalOpen] = useState(false);
  // Opens the provider modal: the kind (or null for the full list) selects
  // the starting stage, while the modal's visibility is owned separately so
  // "Add provider" can always show the chooser.
  const openProviderModal = (kind: AgentProviderKind | null) => {
    setManageKind(kind);
    setProviderModalOpen(true);
  };
  const providers = useAgentStore((state) => state.providers);
  const anyConnected = useMemo(
    () => providers.some((provider) => provider.configured),
    [providers],
  );
  const [expandedId, setExpandedId] = useState<string | null>(null);

  const jobsByAgent = useMemo(() => {
    const map = new Map<string, number>();
    for (const t of tasks) map.set(t.agentId, (map.get(t.agentId) ?? 0) + 1);
    return map;
  }, [tasks]);

  useEffect(() => {
    void initAgentEvents();
    void load();
    void loadProviders();
    void initTaskEvents();
    void loadTasks();
  }, [load, initAgentEvents, loadProviders, initTaskEvents, loadTasks]);

  if (loading && agents.length === 0) {
    return <LoadingState label="Loading automations..." />;
  }

  const hasAny = agents.length > 0;
  const showNudge = !providersLoading && !anyConnected && !hasAny;

  return (
    <div className="space-y-5">
      <SectionHeader
        title="Automations"
        description="An automation is one AI + one browser profile + what it's allowed to do. Open it, give it a goal, run — Keres keeps the history and retries."
        actions={
          <Button size="sm" onClick={() => setWizardOpen(true)} data-testid="open-agent-wizard">
            New automation
          </Button>
        }
      />

      {showNudge ? (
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
            <ProviderChips onManage={openProviderModal} />
          </div>
        </Card>
      ) : null}

      {hasAny || anyConnected ? (
        <div className="flex items-center justify-between gap-2">
          <ProviderChips onManage={openProviderModal} />
          {tasks.length > 0 ? (
            <span className="text-xs text-faint" data-testid="jobs-count">
              {tasks.length} job{tasks.length === 1 ? "" : "s"} total
            </span>
          ) : null}
        </div>
      ) : null}

      {hasAny ? (
        <ul className="grid grid-cols-1 gap-4 lg:grid-cols-2" data-testid="agent-grid">
          {agents.map((agent) => {
            const isRunning = running.some((entry) => entry.agentId === agent.id);
            const jobCount = jobsByAgent.get(agent.id) ?? 0;
            const expanded = expandedId === agent.id;
            return (
              <li key={agent.id} className="flex flex-col gap-2">
                <AgentCard
                  agent={agent}
                  running={isRunning}
                  jobCount={jobCount}
                  expanded={expanded}
                  onToggleHistory={() => setExpandedId(expanded ? null : agent.id)}
                  onDelete={() => setDeleteTarget(agent)}
                />
                {expanded ? (
                  <div className="rounded-xl border border-line bg-surface2/50 p-3">
                    <p className="mb-2 text-xs font-medium uppercase tracking-wide text-faint">
                      Jobs for {agent.name}
                    </p>
                    <TasksPanel agents={agents} filterAgentId={agent.id} compact />
                    <p className="mb-2 mt-4 text-xs font-medium uppercase tracking-wide text-faint">
                      Compiled tasks for {agent.name}
                    </p>
                    <RecordingsPanel agents={agents} filterAgentId={agent.id} />
                  </div>
                ) : null}
              </li>
            );
          })}
        </ul>
      ) : (
        <EmptyState
          icon={<Bot size={20} aria-hidden="true" />}
          title="No automations yet"
          description="Create one — choose the AI, the browser profile, and what it may do. You'll give it a goal each time you run it."
          action={
            <Button size="sm" onClick={() => setWizardOpen(true)}>
              Create your first automation
            </Button>
          }
        />
      )}

      {/* Single global history (no prompt) — useful once the user has many automations. */}
      {hasAny && tasks.length > 0 ? (
        <section className="space-y-3 pt-1">
          <h2 className="text-xs font-semibold uppercase tracking-wide text-faint">Recent jobs</h2>
          {tasksLoading ? (
            <p className="text-sm text-muted">Loading history...</p>
          ) : (
            <TasksPanel agents={agents} compact={false} />
          )}
        </section>
      ) : null}

      {/* Compiled tasks: every run is captured and replayable without the AI. */}
      {hasAny ? (
        <section className="space-y-3 pt-1">
          <h2 className="text-xs font-semibold uppercase tracking-wide text-faint">
            Compiled tasks
          </h2>
          <RecordingsPanel agents={agents} />
        </section>
      ) : null}

      <section className="space-y-3 pt-1">
        <h2 className="text-xs font-semibold uppercase tracking-wide text-faint">Human recordings</h2>
        <p className="text-xs text-muted">
          Flows you recorded by using a browser — Extract saves text as {"{{var}}"}, If waits for content, replay works without the AI.
        </p>
        <HumanRecordingsPanel />
      </section>

      <section className="pt-2">
        <Card>
          <div className="flex items-start gap-3 px-5 py-4">
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-surface2 text-muted">
              <Bot size={16} aria-hidden="true" />
            </span>
            <div>
              <p className="text-sm font-medium text-text">One prompt, one place</p>
              <p className="mt-0.5 text-xs text-muted">
                Each run starts from the automation's detail page — type the goal there and watch it
                happen. History and retries live with that same automation, so there's no second
                prompt to wonder about.
              </p>
            </div>
          </div>
        </Card>
      </section>

      <AgentWizard open={wizardOpen} onClose={() => setWizardOpen(false)} />

      <ConnectProviderModal
        open={providerModalOpen}
        onClose={() => {
          setProviderModalOpen(false);
          setManageKind(null);
        }}
        initialKind={manageKind}
      />

      <ConfirmDialog
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        onConfirm={() => {
          if (deleteTarget) void useAgentStore.getState().remove(deleteTarget.id);
          setDeleteTarget(null);
        }}
        title={`Delete ${deleteTarget?.name ?? "automation"}?`}
        confirmLabel="Delete automation"
        message={<>The automation and its run history will be removed. Profiles are not touched.</>}
      />
    </div>
  );
}

function AgentCard({
  agent,
  running,
  jobCount,
  expanded,
  onToggleHistory,
  onDelete,
}: {
  agent: AgentSummary;
  running: boolean;
  jobCount: number;
  expanded: boolean;
  onToggleHistory: () => void;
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
              {jobCount > 0 ? (
                <>
                  <span aria-hidden="true">·</span>
                  <span className="text-faint">
                    {jobCount} job{jobCount === 1 ? "" : "s"}
                  </span>
                </>
              ) : null}
            </p>
          </div>
          <button
            type="button"
            aria-label={`Delete ${agent.name}`}
            onClick={onDelete}
            disabled={running}
            className="shrink-0 rounded-lg p-1.5 text-faint transition-colors hover:bg-surface2 hover:text-danger-strong focus-visible:outline-2 focus-visible:outline-brand-500 disabled:opacity-40 dark:hover:text-danger"
          >
            <Trash2 size={15} aria-hidden="true" />
          </button>
        </div>
      </div>
      <div className="flex items-center justify-between gap-2 px-5 pb-4 pt-3">
        <div className="flex items-center gap-2">
          <span className={`text-xs font-medium ${running ? "text-success" : "text-faint"}`}>
            {running ? "Running" : "Idle"}
          </span>
          {jobCount > 0 ? (
            <button
              type="button"
              onClick={onToggleHistory}
              className="rounded-full border border-line bg-surface px-2 py-0.5 text-xs text-muted hover:border-brand-500/40 hover:text-text"
              data-testid={`toggle-history-${agent.id}`}
              aria-expanded={expanded}
            >
              {expanded ? "Hide jobs" : "Jobs"}
            </button>
          ) : null}
        </div>
        <Link
          to={`/agents/${agent.id}`}
          className="inline-flex items-center gap-1.5 rounded-xl bg-brand-gradient px-3 py-1.5 text-xs font-medium text-white shadow-glow-sm transition-all hover:brightness-110"
        >
          <Play size={11} aria-hidden="true" /> Open &amp; run
        </Link>
      </div>
    </Card>
  );
}
