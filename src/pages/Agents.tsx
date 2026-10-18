import { useEffect, useState } from "react";
import { Bot, KeyRound, ListPlus } from "lucide-react";

import { ConnectProviderModal } from "../components/ProviderConnect";
import { HumanRecordingsPanel } from "../components/HumanRecordingsPanel";
import { NewTaskDialog } from "../components/NewTaskDialog";
import { SchedulesTab } from "../components/SchedulesTab";
import { TasksPanel } from "../components/TasksPanel";
import { Button, Card, SectionHeader, StatusDot, Tabs, toast } from "../components/ui";
import { catalogEntry, isProviderLive } from "../lib/providers";
import { useAgentStore } from "../stores/agentStore";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";
import type { AgentProviderKind } from "../types";

function ProviderChips({ onManage }: { onManage: (kind: AgentProviderKind | null) => void }) {
  const providers = useAgentStore((state) => state.providers);
  const providersLoaded = useAgentStore((state) => state.providersLoaded);
  // Every saved provider stays visible: a saved-but-unreachable runtime
  // (Ollama not running, a rejected key) wears an honest error dot with
  // the probe failure as its title — it must never vanish as if unconfigured.
  const configured = providers.filter((provider) => provider.configured);

  if (!providersLoaded) {
    return <p className="text-xs text-faint">Checking providers…</p>;
  }

  return (
    <div className="flex flex-wrap items-center gap-1.5" data-testid="provider-chips">
      {configured.map((provider) => {
        const live = isProviderLive(provider);
        return (
          <button
            key={provider.providerId}
            type="button"
            onClick={() => onManage(provider.providerId)}
            title={live ? undefined : (provider.error ?? "Saved but unreachable — select to fix.")}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-line bg-surface px-3 py-1 text-xs font-medium text-text transition-colors hover:border-brand-500/40 hover:bg-surface2 focus-visible:outline-2 focus-visible:outline-brand-500"
            data-testid={`chip-${provider.providerId}`}
          >
            <StatusDot state={live ? "ok" : "error"} />
            {catalogEntry(provider.providerId).label}
          </button>
        );
      })}
      <Button
        variant={configured.length === 0 ? "primary" : "secondary"}
        size="sm"
        onClick={() => onManage(null)}
        data-testid="add-provider"
      >
        <KeyRound size={12} aria-hidden="true" />
        {configured.length === 0 ? "Connect AI provider" : "Add provider"}
      </Button>
    </div>
  );
}

/**
 * Workflows page (route stays `/agents` for existing links).
 *
 * Three tabs, one word each: Tasks are the runnable units (run now or on a
 * schedule), Schedules is every task that runs on its own, Recordings are
 * the raw captures tasks replay. Connected AI providers fuel AI-decide steps
 * and the quiet replay runners; agents still exist under the hood (a task
 * needs an owner) but are created automatically and never shown here.
 */
export function Agents() {
  const openRecorder = useHumanRecorderOverlay((s) => s.openFor);
  const agents = useAgentStore((state) => state.agents);
  const loadAgents = useAgentStore((state) => state.load);
  const loadProviders = useAgentStore((state) => state.loadProviders);
  const providers = useAgentStore((state) => state.providers);
  const tasksLoaded = useTaskStore((state) => state.loaded);
  const initTaskEvents = useTaskStore((state) => state.initTaskEvents);
  const loadTasks = useTaskStore((state) => state.load);
  const [manageKind, setManageKind] = useState<AgentProviderKind | null>(null);
  const [providerModalOpen, setProviderModalOpen] = useState(false);
  const [tab, setTab] = useState("tasks");
  const [newTaskOpen, setNewTaskOpen] = useState(false);
  // Opens the provider modal: the kind (or null for the full list) selects
  // the starting stage, while the modal's visibility is owned separately so
  // "Add provider" can always show the chooser.
  const openProviderModal = (kind: AgentProviderKind | null) => {
    setManageKind(kind);
    setProviderModalOpen(true);
  };
  const anyConnected = providers.some(isProviderLive);

  useEffect(() => {
    void loadAgents();
    void loadProviders();
    void initTaskEvents();
    void loadTasks();
    // The record flow needs the profile registry; without this a user coming
    // straight to Workflows sees an empty profile list downstream.
    void useProfileStore.getState().load();
  }, [loadAgents, loadProviders, initTaskEvents, loadTasks]);

  return (
    <div className="space-y-5">
      <SectionHeader
        title="Workflows"
        description="Tasks do the work — run one now or put it on a schedule. Recordings are the raw captures tasks replay."
        actions={
          <div className="flex items-center gap-2">
            <Button
              size="sm"
              onClick={() => setNewTaskOpen(true)}
              data-testid="new-task-link"
              title="Name a task, attach a recording, optionally schedule it"
            >
              <ListPlus size={12} aria-hidden="true" /> New task
            </Button>
          </div>
        }
      />

      {/* 1 — AI providers first: they fuel AI-decide steps and scheduled replays. */}
      <section className="space-y-2" data-testid="providers-section">
        <h2 className="text-xs font-semibold uppercase tracking-wide text-faint">AI providers</h2>
        <Card data-testid="provider-setup">
          <div className="flex flex-wrap items-center gap-3 px-5 py-4">
            <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-brand-gradient text-white shadow-glow-sm">
              <Bot size={16} aria-hidden="true" />
            </span>
            {/* min-w-52: the copy never squeezes into a sliver beside the
                chips — when the row can't fit both, the chips wrap below. */}
            <div className="min-w-52 flex-1">
              <p className="text-sm font-medium text-text">
                {anyConnected ? "AI is connected" : "Connect an AI to unlock smart replays"}
              </p>
              <p className="mt-0.5 text-xs text-muted">
                {anyConnected
                  ? "Connected providers handle AI steps when a page changes. Select one to update its key."
                  : "Pick a provider and paste its API key — that's it. Keys stay in this machine's credential vault."}
              </p>
            </div>
            <ProviderChips onManage={openProviderModal} />
          </div>
        </Card>
      </section>

      {/* 2 — Tasks, schedules, recordings: one tab each, one word each. */}
      <Tabs
        testId="workflows-tabs"
        active={tab}
        onChange={setTab}
        items={[
          {
            id: "tasks",
            label: "Tasks",
            // Spinner only before the first fetch settles: an empty task
            // list shows its empty state, never a perpetual "Loading...".
            content: !tasksLoaded ? (
              <p className="text-sm text-muted">Loading tasks...</p>
            ) : (
              <TasksPanel agents={agents} compact={false} />
            ),
          },
          {
            id: "schedules",
            label: "Schedules",
            content: <SchedulesTab onNewTask={() => setNewTaskOpen(true)} />,
          },
          {
            id: "recordings",
            label: "Recordings",
            content: <HumanRecordingsPanel />,
          },
        ]}
      />

      <NewTaskDialog
        open={newTaskOpen}
        onClose={() => setNewTaskOpen(false)}
        onCreated={() => {
          // Stay where the user is: the dialog already says where to find
          // the task, and every tab refreshes itself. No tab jumps.
          setNewTaskOpen(false);
          toast("success", "Task created.");
        }}
        onRecordNew={() => {
          setNewTaskOpen(false);
          openRecorder(null);
        }}
      />

      <ConnectProviderModal
        open={providerModalOpen}
        onClose={() => {
          setProviderModalOpen(false);
          setManageKind(null);
        }}
        initialKind={manageKind}
      />
    </div>
  );
}
