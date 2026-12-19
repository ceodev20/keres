import {
  CalendarPlus,
  Cloud,
  Loader2,
  Pause,
  Play,
  Power,
  RotateCcw,
  Square,
  Trash2,
  UploadCloud,
} from "lucide-react";
import { Link } from "react-router-dom";

import { PLAN_CLOUD_FILES_GB, creditsPerHourForSize, formatCredits, packForSize } from "../../lib/cloudPacks";
import type { CreditSummary } from "../../services/tenancy";
import type {
  CloudLocation,
  CloudMachine,
  CloudNetworkRuns,
  CloudNetworkUsageSummary,
  CloudJob,
  CloudSchedule,
  CloudStatus,
  TaskDefinition,
} from "../../types";
import { Badge, Button, Card, CardBody, CardHeader, Tabs } from "../ui";
import { CloudStats } from "./CloudStats";
import { formatBytes, formatMinutes, stateTone } from "./helpers";

export interface CloudDashboardProps {
  status: CloudStatus;
  machine: CloudMachine;
  profilesCount: number;
  credits: CreditSummary | null;
  planCredits: number;
  networkUsage: CloudNetworkUsageSummary | null;
  networkRuns: CloudNetworkRuns | null;
  networkLoading: boolean;
  onRetryNetwork: () => void;
  cloudLocations: CloudLocation[];
  tasks: TaskDefinition[];
  cloudTasks: TaskDefinition[];
  pendingAction: string | null;
  syncProgress: { done: number; total: number; label: string } | null;
  scheduleBusyId: string | null;
  clearingRuns: boolean;
  jobBusyId: string | null;
  activeTab: string;
  onTabChange: (tab: string) => void;
  onSync: () => void;
  onOpenBrowser: () => void;
  onDisable: () => void;
  onRemove: () => void;
  onEnableAlwaysOn: (execution: "managed" | "byo") => void;
  onStartSchedule: (schedule: CloudSchedule) => void;
  onPauseSchedule: (schedule: CloudSchedule) => void;
  onResumeSchedule: (schedule: CloudSchedule) => void;
  onRunSchedule: (schedule: CloudSchedule) => void;
  onEditSchedule: (schedule: CloudSchedule) => void;
  onRemoveSchedule: (schedule: CloudSchedule) => void;
  onDeleteSchedule: (target: { scheduleId: string; taskId: string; name: string }) => void;
  onRunTask: (task: TaskDefinition) => void;
  onScheduleTask: (task: TaskDefinition) => void;
  onDeleteTask: (task: TaskDefinition) => void;
  onRetryRun: (job: CloudJob) => void;
  onRemoveJob: (jobId: string, live: boolean) => void;
  onClearRuns: () => void;
}

type P = CloudDashboardProps;

function locationLabel(locations: CloudLocation[], code: string): string {
  const location = locations.find((entry) => entry.code === code);
  if (!location) return code.toUpperCase();
  return `${location.country ? `${location.country} - ` : ""}${location.name}`;
}

function OverviewPanel(props: P) {
  const { status, machine, pendingAction, syncProgress } = props;
  const storageQuota =
    status.addons?.cloudFilesQuotaBytes ??
    status.caps?.cloudFilesQuotaBytes ??
    PLAN_CLOUD_FILES_GB * 1024 * 1024 * 1024;
  const storageUsed = status.addons?.cloudFilesUsageBytes ?? 0;
  return (
    <div className="space-y-4">
      <Card>
        <CardHeader
          title="Workspace runner"
          description={
            machine.provider === "byo" ? "Your workspace runner" : "Private workspace runner"
          }
          actions={<Badge tone={stateTone(machine.state)}>{machine.state}</Badge>}
        />
        <CardBody className="space-y-4 text-sm">
          <dl className="grid gap-x-6 gap-y-4 sm:grid-cols-3">
            <div>
              <dt className="text-xs text-muted">Machine size</dt>
              <dd className="font-medium text-text">
                {machine.provider === "byo" ? "Your hardware" : packForSize(machine.size).label}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Location</dt>
              <dd className="font-medium text-text">
                {locationLabel(props.cloudLocations, machine.region)}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Credit rate</dt>
              <dd className="font-medium text-text">
                {machine.provider === "byo"
                  ? "No managed compute credits"
                  : `~${formatCredits(creditsPerHourForSize(machine.size))} credits / hour`}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Cloud storage</dt>
              <dd className="font-medium text-text">
                {formatBytes(storageUsed)} of {formatBytes(storageQuota)}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Connection</dt>
              <dd className="font-medium text-text">
                {(machine.connectionMode ?? "automatic") === "fixed"
                  ? `Fixed IP${machine.fixedIp ? ` - ${machine.fixedIp}` : ""}`
                  : "Automatic"}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Always-On</dt>
              <dd className="font-medium text-text">{machine.alwaysOn ? "Active" : "Not active"}</dd>
            </div>
          </dl>
          {syncProgress ? (
            <div className="rounded-lg border border-brand-500/20 bg-brand-500/5 px-3 py-2">
              <p className="text-xs font-medium text-text">
                Syncing {syncProgress.label} ({syncProgress.done}/{syncProgress.total})
              </p>
              <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-surface2">
                <div
                  className="h-full rounded-full bg-brand-gradient transition-all"
                  style={{
                    width: `${Math.round(
                      (syncProgress.done / Math.max(1, syncProgress.total)) * 100,
                    )}%`,
                  }}
                />
              </div>
            </div>
          ) : null}
          <div className="flex flex-wrap gap-2">
            <Button
              variant="secondary"
              onClick={props.onSync}
              disabled={pendingAction === "sync"}
            >
              {pendingAction === "sync" ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <UploadCloud className="h-4 w-4" />
              )}
              {syncProgress
                ? `Syncing ${syncProgress.done}/${syncProgress.total}...`
                : "Sync all profiles"}
            </Button>
            <Button
              variant="secondary"
              onClick={props.onOpenBrowser}
              disabled={pendingAction === "open"}
            >
              {pendingAction === "open" ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <Cloud className="h-4 w-4" />
              )}
              {pendingAction === "open" ? "Opening..." : "Open cloud browser"}
            </Button>
            <Link
              to="/files?tab=cloud"
              className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
            >
              <UploadCloud className="h-4 w-4" /> Cloud files
            </Link>
          </div>
          {machine.state === "stopped" ? (
            <p className="rounded-lg bg-surface2 px-3 py-2 text-xs text-muted">
              Cloud is asleep. It wakes automatically when a scheduled task is due, or when you open
              the cloud browser.
            </p>
          ) : null}
          <p className="text-xs text-muted">
            Sync uploads encrypted copies of every local profile, its tasks, and workflows. Cloud
            escrow lets a scheduled run unlock it while this device is asleep.
          </p>
        </CardBody>
      </Card>

      <Card>
        <CardHeader
          title="Always-On workspace"
          description="Keep live watches running while this computer sleeps."
          actions={
            <Badge tone={machine.alwaysOn ? "success" : "neutral"}>
              {machine.alwaysOn ? "always on" : "not active"}
            </Badge>
          }
        />
        <CardBody className="space-y-3 text-sm">
          {machine.alwaysOn ? (
            <p className="text-muted">
              This runner stays awake for live watches. Keres Remote alerts still arrive on your
              phone.
            </p>
          ) : (
            <>
              <p className="text-muted">
                Watches cannot run on a one-run cloud machine. Turn on the monthly Always-On runner
                and every watch in this workspace shares it.
              </p>
              <div className="flex flex-wrap gap-2">
                <Button
                  onClick={() => props.onEnableAlwaysOn("managed")}
                  disabled={pendingAction === "enable"}
                  data-testid="cloud-enable-always-on"
                >
                  {pendingAction === "enable" ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <Play className="h-4 w-4" />
                  )}
                  Managed - $19/mo
                </Button>
                <Button
                  variant="secondary"
                  onClick={() => props.onEnableAlwaysOn("byo")}
                  disabled={pendingAction === "enroll" || pendingAction === "enable"}
                  data-testid="cloud-enable-always-on-byo"
                >
                  My own server - free
                </Button>
              </div>
              <p className="text-[11px] text-faint">
                Managed is $19/mo per workspace (one included on Pro). Your own server is free on
                Plus and Pro; you only pay your VPS provider.
              </p>
            </>
          )}
        </CardBody>
      </Card>
    </div>
  );
}

function jobProgressLabel(phase: string): string {
  switch (phase) {
    case "bundle_downloaded":
      return "Loading the saved profile";
    case "core_ready":
      return "Preparing the task";
    case "task_queued":
      return "Starting the task";
    case "bundle_installed":
      return "Saved profile loaded";
    default:
      return phase.replace(/_/g, " ");
  }
}

function jobErrorText(job: CloudJob): string {
  const code = job.errorCode ?? "";
  if (code === "TASK_SCHEMA_UNSUPPORTED" || code === "CLOUD_RUNNER_OUTDATED") {
    return "Keres Cloud needs a runner update before this task can run. Update the app and runner, then retry.";
  }
  if (code === "TASK_DATA_CORRUPTED") {
    return "The Cloud task copy is unreadable. Remove it from Cloud and run the task again.";
  }
  if (/WORKFLOW_NOT_FOUND/i.test(`${code} ${job.summary ?? ""}`)) {
    return "The workflow was missing from the Cloud profile copy. Sync this profile from Keres Desktop, then retry.";
  }
  if (code === "CLOUD_NEEDS_UNLOCK") {
    return "Open the cloud browser to unlock this profile, then retry.";
  }
  if (code === "CLOUD_NEEDS_LOGIN") {
    return "Open the cloud browser to sign in again, then retry.";
  }
  if (code === "CLOUD_CREDITS_EXHAUSTED" || code === "CLOUD_COMPUTE_EXHAUSTED") {
    return "Add Cloud credits or wait for the next billing period, then retry.";
  }
  if (code === "CLOUD_JOB_NOT_CLAIMED") {
    return "The runner did not pick up this run before the deadline. Retry when ready.";
  }
  return job.summary || "The cloud run failed.";
}

function WorkPanel(props: P) {
  const { status, cloudTasks } = props;
  const schedules = status.schedules ?? [];
  const pausedSchedules = schedules.filter((schedule) => schedule.state === "paused");
  const activeSchedules = schedules.filter((schedule) => schedule.state !== "paused");
  return (
    <div className="space-y-4">
      <Card>
        <CardHeader
          title="Cloud schedules"
          description="Manage schedules that run on your workspace runner."
          actions={<Badge tone="neutral">{schedules.length}</Badge>}
        />
        <CardBody>
          {schedules.length === 0 ? (
            <p className="text-sm text-muted">
              No cloud schedules yet. Use Schedule on a Cloud task below, or Copy to cloud from Tasks.
            </p>
          ) : (
            <ul className="divide-y divide-line">
              {[...pausedSchedules, ...activeSchedules].map((schedule) => {
                const paused = schedule.state === "paused";
                const busyRow = props.scheduleBusyId === schedule.scheduleId;
                const name = schedule.taskName || schedule.taskId;
                return (
                  <li
                    key={schedule.scheduleId}
                    className="flex flex-wrap items-center justify-between gap-3 py-2"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="text-sm font-medium text-text">{name}</p>
                      <p className="text-xs text-muted">
                        {schedule.scheduleLabel ? schedule.scheduleLabel + " - " : ""}
                        {paused ? "Paused" : "Next " + new Date(schedule.runAtMs).toLocaleString()}
                        {" - "}
                        {schedule.recurrence} - {schedule.timezone}
                      </p>
                      {(schedule.missedCount ?? 0) > 0 || schedule.lastError ? (
                        <p className="mt-1 text-xs text-warning-strong dark:text-warning">
                          {schedule.lastError || schedule.missedCount + " occurrence(s) missed"}
                        </p>
                      ) : null}
                    </div>
                    <div className="flex flex-wrap items-center justify-end gap-1">
                      <Badge tone={paused ? "neutral" : "success"}>
                        {paused ? "Paused" : "Active"}
                      </Badge>
                      {paused ? (
                        <Button
                          size="sm"
                          variant="secondary"
                          disabled={busyRow}
                          onClick={() => props.onStartSchedule(schedule)}
                        >
                          <Play className="h-3.5 w-3.5" /> Start
                        </Button>
                      ) : (
                        <Button
                          size="sm"
                          variant="secondary"
                          disabled={busyRow}
                          onClick={() => props.onPauseSchedule(schedule)}
                        >
                          <Pause className="h-3.5 w-3.5" /> Pause
                        </Button>
                      )}
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busyRow}
                        onClick={() => props.onRunSchedule(schedule)}
                      >
                        <Play className="h-3.5 w-3.5" /> Run now
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busyRow}
                        onClick={() => props.onEditSchedule(schedule)}
                      >
                        <CalendarPlus className="h-3.5 w-3.5" /> Edit
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busyRow}
                        onClick={() => props.onRemoveSchedule(schedule)}
                        title="Remove this schedule; the Cloud task stays available"
                      >
                        Remove schedule
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busyRow}
                        onClick={() =>
                          props.onDeleteSchedule({
                            scheduleId: schedule.scheduleId,
                            taskId: schedule.taskId,
                            name,
                          })
                        }
                        title="Delete the Cloud copy and its schedule"
                      >
                        <Trash2 className="h-3.5 w-3.5" /> Remove from Cloud
                      </Button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </CardBody>
      </Card>

      <Card>
        <CardHeader
          title="Cloud tasks"
          description="Reusable copies you can run now or schedule on the workspace runner."
          actions={<Badge tone="neutral">{cloudTasks.length}</Badge>}
        />
        <CardBody>
          {cloudTasks.length === 0 ? (
            <p className="text-sm text-muted">
              No tasks are in the cloud yet. Use Run in Cloud from Tasks or Copy to cloud from Schedules.
            </p>
          ) : (
            <ul className="divide-y divide-line">
              {cloudTasks.map((task) => {
                const lastJob = [...status.jobs]
                  .filter((job) => job.taskId === task.id)
                  .sort((a, b) => b.createdAtMs - a.createdAtMs)[0];
                const lastFailed =
                  lastJob &&
                  ["failed", "cancelled", "missed", "needs_login", "needs_unlock"].includes(
                    lastJob.state,
                  );
                return (
                  <li key={task.id} className="flex flex-wrap items-center justify-between gap-3 py-2">
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-sm font-medium text-text">
                        {task.name.replace(/ \(Cloud\)$/, "")}
                      </p>
                      <p className="text-xs text-muted">
                        {task.cloudCopyOf ? "Cloud copy of your desktop task" : "Cloud task"}
                        {lastJob
                          ? ` - Last run: ${lastJob.state}`
                          : " - Ready to run"}
                      </p>
                      {lastFailed && lastJob ? (
                        <p className="mt-1 text-xs text-danger">{jobErrorText(lastJob)}</p>
                      ) : null}
                    </div>
                    <div className="flex flex-wrap items-center justify-end gap-1">
                      {task.cloudCopyOf ? null : <Badge tone="warning">Legacy</Badge>}
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={props.pendingAction === "run-task"}
                        onClick={() => props.onRunTask(task)}
                        data-testid={`cloud-run-task-${task.id}`}
                      >
                        <Play className="h-3.5 w-3.5" /> Run now
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={props.pendingAction === "run-task"}
                        onClick={() => props.onScheduleTask(task)}
                        data-testid={`cloud-schedule-task-${task.id}`}
                      >
                        <CalendarPlus className="h-3.5 w-3.5" /> Schedule
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={props.pendingAction === "run-task"}
                        onClick={() => props.onDeleteTask(task)}
                        title="Remove this Cloud copy; the desktop task stays"
                      >
                        <Trash2 className="h-3.5 w-3.5" /> Remove from Cloud
                      </Button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </CardBody>
      </Card>
    </div>
  );
}
function ActivityPanel(props: P) {
  const { status, tasks } = props;
  const jobs = status.jobs;
  const hasTerminalRuns = jobs.some((job) =>
    ["completed", "failed", "cancelled", "missed", "needs_login", "needs_unlock"].includes(
      job.state,
    ),
  );
  return (
    <Card>
      <CardHeader
        title="Cloud runs"
        description="Queued, running, and recent cloud work. Failed runs stay here so you can retry."
        actions={
          hasTerminalRuns ? (
            <Button
              size="sm"
              variant="ghost"
              onClick={props.onClearRuns}
              disabled={props.clearingRuns}
            >
              <Trash2 className="h-3.5 w-3.5" />
              {props.clearingRuns ? "Clearing..." : "Clear finished"}
            </Button>
          ) : undefined
        }
      />
      <CardBody>
        {jobs.length === 0 ? (
          <p className="text-sm text-muted">No cloud runs yet.</p>
        ) : (
          <ul className="divide-y divide-line">
            {jobs.slice(0, 8).map((job) => {
              const jobTask = tasks.find((task) => task.id === job.taskId);
              const parentSchedule = (status.schedules ?? []).find(
                (schedule) => schedule.taskId === job.taskId,
              );
              const live = ["queued", "claimed", "running", "waking"].includes(job.state);
              return (
                <li key={job.jobId} className="flex items-center justify-between gap-3 py-2">
                  <div>
                    <p className="text-sm font-medium text-text">
                      {job.taskName || jobTask?.name || job.taskId}
                    </p>
                    <p className="text-xs text-muted">
                      {job.scheduleLabel ||
                        (job.kind === "manual" ? "Run once now" : "Scheduled")}{" "}
                      - {new Date(job.createdAtMs).toLocaleString()}
                      {job.finishedAtMs
                        ? ` - ${formatMinutes(
                            Math.max(
                              0,
                              Math.round((job.finishedAtMs - job.createdAtMs) / 60_000),
                            ),
                          )}`
                        : ["queued", "claimed", "running"].includes(job.state)
                          ? ` - ${
                              job.state === "queued"
                                ? "Waiting for the runner"
                                : job.state === "claimed"
                                  ? "Starting the task"
                                  : "Running now"
                            } (${formatMinutes(
                              Math.max(0, Math.round((Date.now() - job.createdAtMs) / 60_000)),
                            )})`
                          : ""}
                    </p>
                    {live && job.progressPhase ? (
                      <p className="mt-0.5 text-[11px] text-faint">
                        Progress: {jobProgressLabel(job.progressPhase)}
                      </p>
                    ) : null}
                    {job.state === "failed" ||
                    job.state === "needs_unlock" ||
                    job.state === "needs_login" ||
                    job.state === "cancelled" ||
                    job.state === "missed" ? (
                      <div className="mt-1 max-w-[42rem] text-xs text-danger">
                        <p className="whitespace-pre-wrap break-words">{jobErrorText(job)}</p>
                        {job.errorCode ? (
                          <p className="mt-0.5 text-[11px] text-faint">Details: {job.errorCode}</p>
                        ) : null}
                      </div>
                    ) : null}
                  </div>
                  <div className="flex flex-wrap items-center justify-end gap-1">
                    <Badge tone={stateTone(job.state)}>{job.state}</Badge>
                    {parentSchedule ? (
                      <>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={props.scheduleBusyId === parentSchedule.scheduleId}
                          onClick={() =>
                            parentSchedule.state === "paused"
                              ? props.onResumeSchedule(parentSchedule)
                              : props.onPauseSchedule(parentSchedule)
                          }
                        >
                          {parentSchedule.state === "paused" ? (
                            <>
                              <Play className="h-3.5 w-3.5" /> Resume
                            </>
                          ) : (
                            <>
                              <Pause className="h-3.5 w-3.5" /> Pause
                            </>
                          )}
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={props.scheduleBusyId === parentSchedule.scheduleId}
                          onClick={() => props.onRunSchedule(parentSchedule)}
                        >
                          <Play className="h-3.5 w-3.5" /> Run now
                        </Button>
                      </>
                    ) : null}
                    {["failed", "cancelled", "missed", "needs_login", "needs_unlock"].includes(
                      job.state,
                    ) ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={props.pendingAction === "run-task"}
                        onClick={() => props.onRetryRun(job)}
                        data-testid={`cloud-retry-job-${job.jobId}`}
                      >
                        <RotateCcw className="h-3.5 w-3.5" /> Retry
                      </Button>
                    ) : null}
                    <Button
                      size="sm"
                      variant={live ? "secondary" : "ghost"}
                      disabled={props.jobBusyId === job.jobId}
                      onClick={() => props.onRemoveJob(job.jobId, live)}
                      data-testid={live ? `cloud-stop-job-${job.jobId}` : `cloud-delete-job-${job.jobId}`}
                    >
                      {live ? (
                        <>
                          <Square className="h-3.5 w-3.5" />{" "}
                          {props.jobBusyId === job.jobId ? "Stopping..." : "Stop"}
                        </>
                      ) : (
                        <>
                          <Trash2 className="h-3.5 w-3.5" /> Delete
                        </>
                      )}
                    </Button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </CardBody>
    </Card>
  );
}

function UsagePanel(props: P) {
  const { status, credits, networkUsage, networkRuns, networkLoading } = props;
  const addons = status.addons;
  const caps = status.caps;
  const balance = credits?.wallet.balanceCredits ?? 0;
  const reserved = credits?.wallet.reservedCredits ?? 0;
  const planRemaining = (credits?.lots ?? [])
    .filter((lot) => lot.sourceKind === "plan" && !lot.revokedAtMs)
    .reduce((sum, lot) => sum + Math.max(0, lot.creditsRemaining), 0);
  const bonusRemaining = (credits?.lots ?? [])
    .filter((lot) => lot.sourceKind !== "plan" && !lot.revokedAtMs)
    .reduce((sum, lot) => sum + Math.max(0, lot.creditsRemaining), 0);
  const storageUsed = addons?.cloudFilesUsageBytes ?? 0;
  const storageQuota =
    addons?.cloudFilesQuotaBytes ??
    caps?.cloudFilesQuotaBytes ??
    PLAN_CLOUD_FILES_GB * 1024 * 1024 * 1024;
  const storagePercent =
    storageQuota > 0 ? Math.min(100, Math.round((storageUsed / storageQuota) * 100)) : 0;
  return (
    <div className="space-y-4">
      <Card>
        <CardHeader
          title="Usage & credits"
          description="What this workspace is using."
          actions={
            <Link
              to="/settings#billing"
              className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
            >
              Manage plan &amp; credits
            </Link>
          }
        />
        <CardBody className="space-y-4 text-sm">
          <dl className="grid gap-x-6 gap-y-3 sm:grid-cols-2 lg:grid-cols-4">
            <div>
              <dt className="text-xs text-muted">Usage balance</dt>
              <dd className="font-medium text-text">{formatCredits(balance)} credits</dd>
              <dd className="text-xs text-faint">{formatCredits(balance)} credits</dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Plan credits remaining</dt>
              <dd className="font-medium text-text">{formatCredits(planRemaining)}</dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Bonus / top-up remaining</dt>
              <dd className="font-medium text-text">{formatCredits(bonusRemaining)}</dd>
            </div>
            <div>
              <dt className="text-xs text-muted">Reserved for active runs</dt>
              <dd className="font-medium text-text">{formatCredits(reserved)}</dd>
            </div>
          </dl>
          <div>
            <div className="flex items-center justify-between text-xs">
              <span className="text-muted">Cloud storage - persistent R2</span>
              <span className="font-medium text-text">
                {formatBytes(storageUsed)} of {formatBytes(storageQuota)}
              </span>
            </div>
            <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-surface2">
              <div
                className="h-full rounded-full bg-brand-gradient"
                style={{ width: `${storagePercent}%` }}
              />
            </div>
          </div>
        </CardBody>
      </Card>

      <Card>
        <CardHeader title="Network" description="Fixed IP and data billed through Cloud credits." />
        <CardBody className="space-y-3 text-sm">
          {networkLoading ? (
            <p className="flex items-center gap-2 text-xs text-muted">
              <Loader2 className="h-4 w-4 animate-spin" /> Loading network usage...
            </p>
          ) : networkUsage || networkRuns ? (
            <>
              <dl className="grid gap-2 text-xs sm:grid-cols-2">
                <div>
                  <dt className="text-muted">Fixed IP</dt>
                  <dd className="font-medium text-text">
                    {networkUsage && networkUsage.fixedIpHours > 0
                      ? `${networkUsage.fixedIpHours} h / ${formatCredits(networkUsage.fixedIpCredits)} credits`
                      : "n/a"}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted">Data used</dt>
                  <dd className="font-medium text-text">
                    {networkUsage && networkUsage.dataBytes > 0
                      ? `${formatBytes(networkUsage.dataBytes)} / ${formatCredits(networkUsage.dataCredits)} credits`
                      : "0 B"}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted">Total network usage</dt>
                  <dd className="font-medium text-text">
                    {networkUsage ? `${formatCredits(networkUsage.totalCredits)} credits` : "n/a"}
                  </dd>
                </div>
                <div>
                  <dt className="text-muted">Billing period</dt>
                  <dd className="font-medium text-text">Hourly</dd>
                </div>
              </dl>
              {networkRuns && networkRuns.totalRuns > 0 ? (
                <div className="border-t border-line pt-2">
                  <div className="flex items-center justify-between gap-3">
                    <p className="text-[11px] font-medium text-muted">Data by run - last 24h</p>
                    <span className="text-[11px] text-faint">
                      {networkRuns.totalRuns} {networkRuns.totalRuns === 1 ? "run" : "runs"}
                    </span>
                  </div>
                  <div className="mt-1.5 space-y-1">
                    {networkRuns.runs.slice(0, 5).map((run) => (
                      <div
                        key={`${run.machineId}:${run.instanceId}`}
                        className="flex items-center justify-between gap-3 text-[11px]"
                      >
                        <span className="truncate text-muted">
                          {run.machineId
                            ? `Run ...${run.machineId.slice(-6)}`
                            : `Cloud run ...${run.instanceId.slice(-6)}`}
                        </span>
                        <span className="shrink-0 font-medium text-text">
                          {formatBytes(run.bytes)}
                        </span>
                      </div>
                    ))}
                  </div>
                  {networkRuns.totalRuns > 5 ? (
                    <p className="mt-1 text-[11px] text-faint">
                      and {networkRuns.totalRuns - 5} more runs
                    </p>
                  ) : null}
                </div>
              ) : null}
            </>
          ) : (
            <div className="flex flex-wrap items-center justify-between gap-3">
              <p className="text-xs text-muted">
                Network usage hasn&apos;t been recorded for this workspace yet.
              </p>
              <Button size="sm" variant="secondary" onClick={props.onRetryNetwork}>
                Retry
              </Button>
            </div>
          )}
          <p className="text-[11px] text-faint">
            Fixed IP and data are billed through your Cloud credits. Automatic connection has no
            fixed-IP charge; data and IP charges appear after the first hourly billing sample.
          </p>
        </CardBody>
      </Card>
    </div>
  );
}

function SettingsPanel(props: P) {
  const { status, machine, pendingAction, syncProgress } = props;
  const storageQuota =
    status.addons?.cloudFilesQuotaBytes ??
    status.caps?.cloudFilesQuotaBytes ??
    PLAN_CLOUD_FILES_GB * 1024 * 1024 * 1024;
  return (
    <Card>
      <CardHeader
        title="Runner settings"
        description={
          machine.provider === "byo" ? "Your workspace runner" : "Private workspace runner"
        }
        actions={<Badge tone={stateTone(machine.state)}>{machine.state}</Badge>}
      />
      <CardBody className="space-y-4 text-sm">
        <dl className="grid gap-x-6 gap-y-4 sm:grid-cols-2 lg:grid-cols-4">
          <div>
            <dt className="text-xs text-muted">Machine size</dt>
            <dd className="font-medium text-text">
              {machine.provider === "byo" ? "Your hardware" : packForSize(machine.size).label}
            </dd>
          </div>
          <div>
            <dt className="text-xs text-muted">Location</dt>
            <dd className="font-medium text-text">
              {locationLabel(props.cloudLocations, machine.region)}
            </dd>
          </div>
          <div>
            <dt className="text-xs text-muted">Connection</dt>
            <dd className="font-medium text-text">
              {(machine.connectionMode ?? "automatic") === "fixed"
                ? `Fixed IP${machine.fixedIp ? ` - ${machine.fixedIp}` : ""}`
                : "Automatic"}
            </dd>
          </div>
          <div>
            <dt className="text-xs text-muted">Hardware</dt>
            <dd className="font-medium text-text">
              {machine.specs
                ? `${machine.specs.cpu} - ${machine.specs.memoryMb} MB RAM`
                : machine.provider === "byo"
                  ? "Your hardware"
                  : "-"}
            </dd>
          </div>
          <div>
            <dt className="text-xs text-muted">Cloud storage</dt>
            <dd className="font-medium text-text">
              {machine.provider === "byo"
                ? "Cloud Files in R2"
                : `${formatBytes(storageQuota)} - persistent`}
            </dd>
          </div>
          <div>
            <dt className="text-xs text-muted">Credit rate</dt>
            <dd className="font-medium text-text">
              {machine.provider === "byo"
                ? "No managed compute credits"
                : `~${formatCredits(creditsPerHourForSize(machine.size))} credits / hour`}
            </dd>
          </div>
          <div>
            <dt className="text-xs text-muted">Key mode</dt>
            <dd className="font-medium text-text">
              {machine.keyMode === "escrow" ? "Cloud escrow" : "This device"}
            </dd>
          </div>
          <div>
            <dt className="text-xs text-muted">Profiles</dt>
            <dd className="font-medium text-text">{props.profilesCount} available</dd>
          </div>
        </dl>
        <p className="text-xs text-muted">
          Opening the cloud browser lets you choose the profile for this session.
        </p>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="secondary"
            onClick={props.onSync}
            disabled={pendingAction === "sync"}
          >
            {pendingAction === "sync" ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <UploadCloud className="h-4 w-4" />
            )}
            {syncProgress ? `Syncing ${syncProgress.done}/${syncProgress.total}...` : "Sync all profiles"}
          </Button>
          <Button
            variant="secondary"
            onClick={props.onOpenBrowser}
            disabled={pendingAction === "open"}
          >
            {pendingAction === "open" ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <Cloud className="h-4 w-4" />
            )}
            {pendingAction === "open" ? "Opening..." : "Open cloud browser"}
          </Button>
          <Link
            to="/files?tab=cloud"
            className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
          >
            <UploadCloud className="h-4 w-4" /> Cloud files
          </Link>
        </div>
        <div className="flex flex-wrap gap-2 border-t border-line pt-3">
          <Button
            variant="secondary"
            onClick={props.onDisable}
            disabled={pendingAction === "disable" || pendingAction === "open"}
          >
            {pendingAction === "disable" ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <Power className="h-4 w-4" />
            )}
            {machine.provider === "byo" ? "Remove server" : "Turn off"}
          </Button>
          {machine.provider !== "byo" ? (
            <Button
              variant="ghost"
              onClick={props.onRemove}
              disabled={pendingAction === "remove" || pendingAction === "open"}
            >
              {pendingAction === "remove" ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <Trash2 className="h-4 w-4" />
              )}
              Remove setup
            </Button>
          ) : null}
        </div>
      </CardBody>
    </Card>
  );
}

export function CloudDashboard(props: P) {
  return (
    <div className="space-y-4">
      <CloudStats status={props.status} credits={props.credits} planCredits={props.planCredits} />
      <Tabs
        testId="cloud-tabs"
        active={props.activeTab}
        onChange={props.onTabChange}
        items={[
          { id: "overview", label: "Overview", content: <OverviewPanel {...props} /> },
          { id: "work", label: "Work", content: <WorkPanel {...props} /> },
          { id: "runs", label: "Runs", content: <ActivityPanel {...props} /> },
          { id: "usage", label: "Usage", content: <UsagePanel {...props} /> },
          { id: "settings", label: "Settings", content: <SettingsPanel {...props} /> },
        ]}
      />
    </div>
  );
}
