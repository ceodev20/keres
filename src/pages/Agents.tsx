import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { ListPlus } from "lucide-react";

import { FlowTasksPanel } from "../components/FlowTasksPanel";
import { NewTaskDialog } from "../components/NewTaskDialog";
import { SchedulesTab } from "../components/SchedulesTab";
import { TasksPanel } from "../components/TasksPanel";
import { TriggersTab } from "../components/TriggersTab";

import { Button, Card, SectionHeader, Tabs, toast } from "../components/ui";
import { useAgentStore } from "../stores/agentStore";
import { useHumanRecorderDraft } from "../stores/humanRecorderDraftStore";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { useProfileStore } from "../stores/profileStore";
import { useTaskStore } from "../stores/taskStore";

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
  const navigate = useNavigate();
  const openRecorder = useHumanRecorderOverlay((s) => s.openFor);
  const agents = useAgentStore((state) => state.agents);
  const loadAgents = useAgentStore((state) => state.load);
  const tasks = useTaskStore((state) => state.tasks);
  const tasksLoaded = useTaskStore((state) => state.loaded);
  const initTaskEvents = useTaskStore((state) => state.initTaskEvents);
  const loadTasks = useTaskStore((state) => state.load);
  const draft = useHumanRecorderDraft();
  const [tab, setTab] = useState("tasks");
  const [newTaskOpen, setNewTaskOpen] = useState(false);
  const [newTaskScheduled, setNewTaskScheduled] = useState(false);

  const localTasks = tasks.filter((task) => task.executionTarget !== "cloud");
  const scheduledCount = tasks.filter((task) => task.schedule != null && task.executionTarget !== "cloud").length;

  useEffect(() => {
    void loadAgents();
    void initTaskEvents();
    void loadTasks();
    // The record flow needs the profile registry; without this a user coming
    // straight to Workflows sees an empty profile list downstream.
    void useProfileStore.getState().load();
  }, [loadAgents, initTaskEvents, loadTasks]);

  return (
    <div className="space-y-5">
      <SectionHeader
        title="Tasks"
        description="Run, schedule, watch a live page, or review local tasks. Cloud work lives under Cloud."
        actions={
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              onClick={() => navigate("/create")}
              data-testid="new-task-link"
              title="Describe the outcome, capture it yourself, or use a saved capture"
            >
              <ListPlus size={12} aria-hidden="true" /> New task
            </Button>
          </div>
        }
      />

      {/* 2 — Tasks, schedules, recordings: one tab each, one word each. */}
      {draft.steps.length > 0 ? (
        <Card data-testid="continue-draft">
          <div className="flex flex-wrap items-center gap-3 px-5 py-4">
            <div className="min-w-0 flex-1">
              <p className="text-sm font-medium text-text">Continue draft</p>
              <p className="mt-0.5 text-xs text-muted">
                {draft.name.trim() || "Untitled task"} · {draft.steps.length} step
                {draft.steps.length === 1 ? "" : "s"}
              </p>
            </div>
            <Button size="sm" onClick={() => navigate("/create")}>
              Continue
            </Button>
            <Button size="sm" variant="ghost" onClick={() => draft.clear()}>
              Discard
            </Button>
          </div>
        </Card>
      ) : null}

      <Tabs
        testId="workflows-tabs"
        active={tab}
        onChange={setTab}
        items={[
          {
            id: "tasks",
            label: `Tasks (${localTasks.length})`,
            // Spinner only before the first fetch settles: an empty task
            // list shows its empty state, never a perpetual "Loading...".
            content: !tasksLoaded ? (
              <p className="text-sm text-muted">Loading tasks...</p>
            ) : (
              <div className="space-y-4">
                <FlowTasksPanel />
                <TasksPanel
                  agents={agents}
                  compact={false}
                  scope="all"
                  onCreate={() => navigate("/create")}
                />
              </div>
            ),
          },
          {
            id: "schedules",
            label: `Schedules (${scheduledCount})`,
            content: (
              <SchedulesTab
                onNewTask={() => {
                  setNewTaskScheduled(true);
                  setNewTaskOpen(true);
                }}
              />
            ),
          },
          {
            id: "triggers",
            label: "App events",
            content: <TriggersTab />,
          },
        ]}
      />

      <NewTaskDialog
        open={newTaskOpen}
        startScheduled={newTaskScheduled}
        onClose={() => setNewTaskOpen(false)}
        onCreated={() => {
          setNewTaskOpen(false);
          if (newTaskScheduled) setTab("schedules");
          toast("success", newTaskScheduled ? "Schedule created." : "Task created.");
        }}
        onRecordNew={() => {
          setNewTaskOpen(false);
          openRecorder(null);
        }}
      />
    </div>
  );
}

