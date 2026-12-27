import { useEffect, useState } from "react";
import { Cloud, Loader2 } from "lucide-react";
import { Link } from "react-router-dom";

import { Button, Modal } from "../ui";
import { useWorkspaceStore } from "../../stores/workspaceStore";
import { useProfileStore } from "../../stores/profileStore";
import {
  getCloudStatus,
  moveScheduleToCloudAndStart,
  runTaskOnceInCloud,
} from "../../services/cloud";
import { toKeresError } from "../../lib/errors";
import { toast } from "../ui";
import type { TaskDefinition } from "../../types";

export function CloudRunSheet({
  task,
  open,
  onClose,
  onComplete,
}: {
  task: TaskDefinition | null;
  open: boolean;
  onClose: () => void;
  onComplete: () => void;
}) {
  const orgs = useWorkspaceStore((state) => state.orgs);
  const selected = useWorkspaceStore((state) => state.selectedWorkspaceId);
  const loadWorkspaces = useWorkspaceStore((state) => state.load);
  const loadProfiles = useProfileStore((state) => state.load);
  const [workspaceId, setWorkspaceId] = useState(selected);
  const [mode, setMode] = useState<"once" | "schedule">(task?.schedule ? "schedule" : "once");
  const [busy, setBusy] = useState(false);
  const [step, setStep] = useState("");
  const [error, setError] = useState("");
  const [needsSetup, setNeedsSetup] = useState(false);

  useEffect(() => {
    if (!open) return;
    void loadWorkspaces();
    void loadProfiles();
    setWorkspaceId(selected);
    setMode(task?.schedule ? "schedule" : "once");
    setError("");
    setStep("");
    setNeedsSetup(false);
  }, [open, selected, task?.schedule, loadWorkspaces, loadProfiles]);

  if (!task) return null;

  const options = orgs.flatMap((org) =>
    org.workspaces.map((workspace) => ({
      id: workspace.workspaceId,
      label: workspace.personal ? "Default" : workspace.name,
      org: org.org.name,
    })),
  );

  const run = async () => {
    setBusy(true);
    setError("");
    setStep("Checking the workspace runner");
    setNeedsSetup(false);
    try {
      if (workspaceId !== selected) {
        throw new Error(
          "Switch to that workspace from the workspace menu first, then run it in Cloud.",
        );
      }
      const status = await getCloudStatus(workspaceId);
      if (!status.machines[0]) {
        setNeedsSetup(true);
        return;
      }
      setStep("Preparing the task and browser profile");
      if (mode === "schedule" && task.schedule) {
        await moveScheduleToCloudAndStart(task);
      } else {
        setStep("Queueing the Cloud run");
        await runTaskOnceInCloud(task);
      }
      toast("success", "Queued in Cloud. Follow progress in Cloud > Runs.");
      onComplete();
      onClose();
    } catch (cause) {
      setError(toKeresError(cause).message);
      setStep("");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={
        <span className="flex items-center gap-2">
          <Cloud size={15} className="text-brand-500" />
          Run in Cloud
        </span>
      }
      footer={
        <>
          <Button variant="ghost" size="sm" onClick={onClose}>
            Cancel
          </Button>
          {needsSetup ? (
            <Link to="/cloud">
              <Button size="sm" onClick={onClose}>
                Set up Cloud
              </Button>
            </Link>
          ) : (
            <Button size="sm" onClick={() => void run()} disabled={busy || !workspaceId}>
              {busy ? <Loader2 size={13} className="animate-spin" /> : null}
              {mode === "schedule" ? "Move & start in Cloud" : "Run in Cloud"}
            </Button>
          )}
        </>
      }
    >
      <div className="space-y-4 text-sm">
        <div>
          <p className="text-xs font-medium text-muted">Task</p>
          <p className="mt-1 font-medium text-text">{task.name}</p>
          <p className="mt-1 text-xs text-muted">
            Cloud uses this task's synced browser profile on the workspace runner and draws from
            workspace credits.
          </p>
        </div>

        <label className="block text-xs font-medium text-muted">
          Workspace
          <select
            value={workspaceId}
            onChange={(event) => setWorkspaceId(event.target.value)}
            className="mt-1 w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text"
          >
            {options.map((option) => (
              <option key={option.id} value={option.id}>
                {option.label} · {option.org}
              </option>
            ))}
          </select>
        </label>

        {task.schedule ? (
          <div className="space-y-2 rounded-xl border border-line bg-surface2 p-3">
            <p className="text-xs font-medium text-muted">Schedule</p>
            <label className="flex items-start gap-2 text-sm">
              <input
                type="radio"
                checked={mode === "schedule"}
                onChange={() => setMode("schedule")}
                className="mt-1"
              />
              <span>
                <span className="font-medium text-text">Move this schedule to Cloud</span>
                <span className="block text-xs text-muted">
                  This computer stops scheduling it so it never runs twice.
                </span>
              </span>
            </label>
            <label className="flex items-start gap-2 text-sm">
              <input
                type="radio"
                checked={mode === "once"}
                onChange={() => setMode("once")}
                className="mt-1"
              />
              <span>
                <span className="font-medium text-text">Run once in Cloud</span>
                <span className="block text-xs text-muted">
                  Keep the schedule on this computer.
                </span>
              </span>
            </label>
          </div>
        ) : (
          <p className="rounded-xl bg-surface2 px-3 py-2 text-xs text-muted">
            This runs once in Cloud now. The task on this computer stays available.
          </p>
        )}

        {busy && step ? (
          <div className="flex items-center gap-2 rounded-xl border border-line bg-surface2 px-3 py-2 text-xs text-muted">
            <Loader2 size={13} className="animate-spin text-brand-500" />
            {step}…
          </div>
        ) : null}
        {needsSetup ? (
          <p className="rounded-xl border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-warning-strong">
            Cloud is not set up in this workspace yet. Set it up once, then run this task.
          </p>
        ) : null}
        {error ? (
          <p
            role="alert"
            className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger"
          >
            {error}
          </p>
        ) : null}
      </div>
    </Modal>
  );
}
