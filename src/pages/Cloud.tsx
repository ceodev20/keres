import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Cloud,
  CloudCog,
  Loader2,
  LogIn,
  Pause,
  Play,
  Power,
  RefreshCw,
  Trash2,
  UploadCloud,
} from "lucide-react";
import { Link } from "react-router-dom";
import {
  CLOUD_PACKS,
  PLAN_CLOUD_FILES_GB,
  PLAN_CREDITS,
  creditMoney,
  hoursForCredits,
  creditsPerHourForSize,
  packForSize,
} from "../lib/cloudPacks";

import { CloudRemoteLoginModal } from "../components/CloudRemoteLogin";
import { EmptyState } from "../components/EmptyState";
import {
  Badge,
  Button,
  Card,
  CardBody,
  CardHeader,
  ConfirmDialog,
  Modal,
  SectionHeader,
} from "../components/ui";
import { toKeresError } from "../lib/errors";
import {
  disableCloud,
  enableCloud,
  getCloudLocations,
  getCloudNetworkUsage,
  getCloudStatus,
  startCloudScheduleOnServer,
  runCloudTaskNow,
  pauseCloudSchedule,
  resumeCloudSchedule,
  syncCloudProfiles,
  syncCloudProfileCatalog,
  enrollCloudServer,
  openCloudRemoteLogin,
  pullCloudProfile,
  removeCloud,
  clearCloudJobs,
  cancelCloudJob,
  deleteCloudJob,
  deleteCloudSchedule,
  deleteCloudCopy,
} from "../services/cloud";
import { listHumanRecordings } from "../services/humanRecording";
import { listTasks } from "../services/task";
import { getCredits, type CreditSummary } from "../services/tenancy";
import { getBillingSummary, type BillingSummary } from "../services/billing";
import { useAuthStore } from "../stores/authStore";
import { useProfileStore } from "../stores/profileStore";
import { useWorkspaceStore } from "../stores/workspaceStore";
import type {
  CloudConnectionMode,
  CloudEnrollResult,
  CloudLocation,
  CloudNetworkUsageSummary,
  CloudProfilePullResult,
  CloudRemoteLogin,
  CloudStatus,
  HumanRecording,
  TaskDefinition,
} from "../types";

function stateTone(state: string): "success" | "warning" | "danger" | "neutral" {
  if (state === "running") return "success";
  if (state === "waking" || state === "stopping") return "warning";
  if (state === "error") return "danger";
  return "neutral";
}

function formatMinutes(minutes: number): string {
  const safe = Math.max(0, Math.round(minutes));
  if (safe < 60) return `${safe} min`;
  const hours = Math.floor(safe / 60);
  const rest = safe % 60;
  return rest === 0 ? `${hours} h` : `${hours} h ${rest} min`;
}

function formatCredits(credits: number): string {
  return Math.max(0, Math.round(credits)).toLocaleString();
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 GB";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`;
  const gb = mb / 1024;
  return `${gb < 10 ? gb.toFixed(1) : Math.round(gb)} GB`;
}

function formatDateTime(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return "Not scheduled";
  return new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function StatCard({
  label,
  value,
  detail,
  percent,
}: {
  label: string;
  value: string;
  detail?: string;
  percent?: number;
}) {
  return (
    <Card>
      <CardBody className="space-y-2">
        <p className="text-[11px] font-semibold uppercase tracking-wide text-faint">{label}</p>
        <p className="text-2xl font-semibold tracking-tight text-text">{value}</p>
        {typeof percent === "number" ? (
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-surface2">
            <div
              className="h-full rounded-full bg-brand-gradient"
              style={{ width: `${Math.min(100, Math.max(0, percent))}%` }}
            />
          </div>
        ) : null}
        {detail ? <p className="text-xs text-muted">{detail}</p> : null}
      </CardBody>
    </Card>
  );
}

function CloudOverview({
  status,
  credits,
  planCredits,
}: {
  status: CloudStatus | null;
  credits: CreditSummary | null;
  planCredits: number;
}) {
  if (!status) {
    return (
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <StatCard label="Credits available" value="—" detail="Loading cloud usage…" />
        <StatCard label="Cloud storage" value="—" detail="Loading cloud usage…" />
        <StatCard label="Next cloud run" value="—" detail="Loading schedule…" />
        <StatCard label="Active work" value="—" detail="Checking machine state…" />
      </div>
    );
  }
  const addons = status?.addons;
  const caps = status?.caps;
  const balance = credits?.wallet.balanceCredits ?? 0;
  const reserved = credits?.wallet.reservedCredits ?? 0;
  const planRemaining = (credits?.lots ?? [])
    .filter((lot) => lot.sourceKind === "plan" && !lot.revokedAtMs)
    .reduce((sum, lot) => sum + Math.max(0, lot.creditsRemaining), 0);
  const bonusRemaining = (credits?.lots ?? [])
    .filter((lot) => lot.sourceKind !== "plan" && !lot.revokedAtMs)
    .reduce((sum, lot) => sum + Math.max(0, lot.creditsRemaining), 0);
  const spent = (credits?.ledger ?? [])
    .filter((entry) => entry.kind === "debit")
    .reduce((sum, entry) => sum + Math.max(0, entry.credits), 0);
  const percent =
    planCredits > 0 ? Math.min(100, Math.round((Math.max(0, spent) / planCredits) * 100)) : 0;
  const storageUsed = addons?.cloudFilesUsageBytes ?? 0;
  const storageQuota =
    addons?.cloudFilesQuotaBytes ??
    caps?.cloudFilesQuotaBytes ??
    PLAN_CLOUD_FILES_GB * 1024 * 1024 * 1024;
  const storagePercent =
    storageQuota > 0 ? Math.min(100, Math.round((storageUsed / storageQuota) * 100)) : 0;
  const next = [...(status?.schedules ?? [])]
    .filter((schedule) => schedule.state === "queued")
    .sort((a, b) => a.runAtMs - b.runAtMs)[0];
  const activeJobs =
    status?.jobs.filter(
      (job) => job.state === "queued" || job.state === "claimed" || job.state === "running",
    ).length ?? 0;
  const machine = status?.machines[0];

  return (
    <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
      <StatCard
        label="Usage balance"
        value={creditMoney(balance)}
        percent={percent}
        detail={
          `${formatCredits(planRemaining)} plan + ${formatCredits(bonusRemaining)} bonus` +
          (reserved > 0 ? ` · ${formatCredits(reserved)} reserved` : "")
        }
      />
      <StatCard
        label="Cloud storage"
        value={formatBytes(storageUsed)}
        percent={storagePercent}
        detail={`${storagePercent}% of ${formatBytes(storageQuota)} · persistent R2`}
      />
      <StatCard
        label="Next cloud run"
        value={next ? formatDateTime(next.runAtMs) : "Nothing queued"}
        detail={next?.scheduleLabel || next?.timezone || "Cloud tasks run on their schedule"}
      />
      <StatCard
        label="Active work"
        value={activeJobs > 0 ? `${activeJobs} running` : "Idle"}
        detail={
          machine
            ? `Machine ${machine.state} · ${machine.region}`
            : "Turn on cloud to run tasks unattended"
        }
      />
    </div>
  );
}

export function CloudPage() {
  const profiles = useProfileStore((store) => store.profiles);
  const loadProfiles = useProfileStore((store) => store.load);
  const authStatus = useAuthStore((store) => store.status);
  const selectedWorkspaceId = useWorkspaceStore((store) => store.selectedWorkspaceId);
  const orgs = useWorkspaceStore((store) => store.orgs);
  const loadWorkspaces = useWorkspaceStore((store) => store.load);
  const loadAuth = useAuthStore((store) => store.load);
  const [authReady, setAuthReady] = useState(false);
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [credits, setCredits] = useState<CreditSummary | null>(null);
  const [billing, setBilling] = useState<BillingSummary | null>(null);
  const [networkUsage, setNetworkUsage] = useState<CloudNetworkUsageSummary | null>(null);
  const [tasks, setTasks] = useState<TaskDefinition[]>([]);
  const [recordings, setRecordings] = useState<HumanRecording[]>([]);
  const [loading, setLoading] = useState(true);
  const [pendingAction, setPendingAction] = useState<string | null>(null);
  const [syncProgress, setSyncProgress] = useState<{
    done: number;
    total: number;
    label: string;
  } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [enroll, setEnroll] = useState<CloudEnrollResult | null>(null);
  const [remoteLogin, setRemoteLogin] = useState<CloudRemoteLogin | null>(null);
  const [cloudConflict, setCloudConflict] = useState<{
    profileId: string;
    login: CloudRemoteLogin;
    result: CloudProfilePullResult;
  } | null>(null);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [deletingCloudTask, setDeletingCloudTask] = useState<TaskDefinition | null>(null);
  const [jobBusyId, setJobBusyId] = useState<string | null>(null);
  const [browserProfileId, setBrowserProfileId] = useState("");
  const [clearingRuns, setClearingRuns] = useState(false);
  const [cloudPack, setCloudPack] = useState<"efficient" | "balanced" | "power">("balanced");
  const [cloudLocation, setCloudLocation] = useState("fra");
  const [cloudLocations, setCloudLocations] = useState<CloudLocation[]>([]);
  const [connectionMode, setConnectionMode] = useState<CloudConnectionMode>("automatic");
  const [profilePickerOpen, setProfilePickerOpen] = useState(false);
  const [scheduleBusyId, setScheduleBusyId] = useState<string | null>(null);
  const [deletingSchedule, setDeletingSchedule] = useState<{
    scheduleId: string;
    taskId: string;
    name: string;
  } | null>(null);
  const refreshSeq = useRef(0);

  const orgId = useMemo(
    () =>
      orgs.find((org) =>
        org.workspaces.some((workspace) => workspace.workspaceId === selectedWorkspaceId),
      )?.org.orgId ?? orgs[0]?.org.orgId,
    [orgs, selectedWorkspaceId],
  );
  const planCredits = billing
    ? (PLAN_CREDITS[billing.plan.sku] ?? 0)
    : authStatus?.plan === "pro"
      ? PLAN_CREDITS.plan_pro
      : 0;

  const refresh = useCallback(async () => {
    const seq = ++refreshSeq.current;
    setLoading(true);
    setError(null);
    try {
      const signedIn = useAuthStore.getState().status?.signedIn === true;
      const pro = useAuthStore.getState().status?.plan === "pro";
      const [next, taskList, recordingList, creditSummary, billingSummary, networkSummary] = await Promise.all([
        signedIn && pro ? getCloudStatus() : Promise.resolve(null),
        listTasks(),
        listHumanRecordings(),
        signedIn && orgId ? getCredits(orgId).catch(() => null) : Promise.resolve(null),
        signedIn && orgId ? getBillingSummary(orgId).catch(() => null) : Promise.resolve(null),
        signedIn && pro ? getCloudNetworkUsage().catch(() => null) : Promise.resolve(null),
      ]);
      if (seq !== refreshSeq.current) return;
      setStatus(next);
      setTasks(taskList);
      setRecordings(recordingList);
      setCredits(creditSummary);
      setBilling(billingSummary);
      setNetworkUsage(networkSummary);
    } catch (cause) {
      if (seq === refreshSeq.current) setError(toKeresError(cause).message);
    } finally {
      if (seq === refreshSeq.current) setLoading(false);
    }
  }, [orgId]);

  useEffect(() => {
    refreshSeq.current += 1;
    setStatus(null);
    setCredits(null);
    setBilling(null);
    setNotice(null);
    setError(null);
    setBrowserProfileId("");
    void loadProfiles();
  }, [selectedWorkspaceId, loadProfiles]);

  useEffect(() => {
    void loadWorkspaces();
  }, [loadWorkspaces]);

  useEffect(() => {
    if (selectedWorkspaceId) void refresh();
  }, [selectedWorkspaceId, refresh]);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      // The account snapshot can still be loading on a direct visit to this
      // page; wait for it so the signed-in Cloud branch is never skipped.
      await loadAuth();
      if (cancelled) return;
      setAuthReady(true);
      await Promise.all([loadProfiles(), refresh()]);
      void syncCloudProfileCatalog().catch(() => undefined);
    })();
    return () => {
      cancelled = true;
    };
  }, [loadAuth, loadProfiles, refresh]);

  const machine = status?.machines[0] ?? null;
  const hasLiveRun = Boolean(
    status?.machines.some(
      (item) => item.state === "running" || item.state === "waking" || item.state === "stopping",
    ) ||
    status?.jobs.some(
      (job) => job.state === "queued" || job.state === "claimed" || job.state === "running",
    ),
  );
  const hasTerminalRuns = Boolean(
    status?.jobs.some((job) =>
      ["completed", "failed", "cancelled", "missed", "needs_login", "needs_unlock"].includes(
        job.state,
      ),
    ),
  );

  // A completed job stops the machine asynchronously. Poll while anything is
  // live so the badge changes to stopped without a manual Turn off/refresh.
  useEffect(() => {
    if (!hasLiveRun) return;
    const handle = window.setInterval(() => {
      void getCloudStatus()
        .then((next) => setStatus(next))
        .catch(() => undefined);
    }, 5000);
    return () => window.clearInterval(handle);
  }, [hasLiveRun]);

  useEffect(() => {
    if (browserProfileId) return;
    const cloudTask = tasks.find((task) => task.executionTarget === "cloud" && task.recordingId);
    const recording = cloudTask
      ? recordings.find((entry) => entry.recordingId === cloudTask.recordingId)
      : null;
    const preferred = recording?.profileId || machine?.profileGroupId || profiles[0]?.id || "";
    if (preferred) setBrowserProfileId(preferred);
  }, [browserProfileId, tasks, recordings, machine, profiles]);

  useEffect(() => {
    if (!authReady || !authStatus?.signedIn) return;
    void getCloudLocations()
      .then((locations) => {
        setCloudLocations(locations);
        if (locations.length > 0) {
          setCloudLocation((current) =>
            locations.some((entry) => entry.code === current) ? current : locations[0].code,
          );
        }
      })
      .catch(() => undefined);
  }, [authReady, authStatus?.signedIn]);

  const selectedLocation = cloudLocations.find((entry) => entry.code === cloudLocation);
  const locationLabel = selectedLocation
    ? `${selectedLocation.country ? `${selectedLocation.country} — ` : ""}${selectedLocation.name}`
    : cloudLocation.toUpperCase();

  const enable = async () => {
    const profile = profiles[0];
    if (!profile) {
      setError("This workspace has no profiles yet. Create a profile in this workspace first.");
      return;
    }
    setPendingAction("enable");
    setError(null);
    setNotice(null);
    try {
      await enableCloud(profile.id, {
        pack: cloudPack,
        region: cloudLocation,
        connectionMode,
      });
      await refresh();
      setNotice("Cloud is ready. Syncing profiles in the background.");
      void syncAllProfiles(true);
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPendingAction(null);
    }
  };

  const disable = async () => {
    if (!machine) return;
    if (machine.provider !== "byo" && machine.state === "stopped") {
      setNotice("Cloud is already asleep. It wakes automatically when a scheduled task is due.");
      return;
    }
    setPendingAction("disable");
    setError(null);
    try {
      await disableCloud(machine.machineId);
      await refresh();
      setNotice(
        machine.provider === "byo"
          ? "Server removed. You can choose Enable Cloud or use another server."
          : "Cloud is asleep. Scheduled tasks will wake it automatically.",
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPendingAction(null);
    }
  };

  const removeSetup = async () => {
    if (!machine) return;
    setPendingAction("remove");
    setError(null);
    try {
      await removeCloud(machine.machineId);
      setConfirmRemove(false);
      await refresh();
      setNotice("Cloud setup removed. You can enable managed cloud or use your own server.");
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPendingAction(null);
    }
  };

  async function syncAllProfiles(background: boolean) {
    if (!background) setPendingAction("sync");
    setError(null);
    try {
      const ids = profiles.map((entry) => entry.id);
      const count = await syncCloudProfiles(ids, "escrow", (done, total, profileId) => {
        setSyncProgress({
          done,
          total,
          label: profiles.find((entry) => entry.id === profileId)?.name ?? profileId,
        });
      });
      setNotice(
        count > 0
          ? `${count} profile${count === 1 ? "" : "s"} synced to this workspace runner.`
          : "All profiles are already up to date.",
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setSyncProgress(null);
      if (!background) setPendingAction(null);
    }
  };

  const syncProfile = async () => {
    if (!machine) return;
    await syncAllProfiles(false);
  };

  const clearRuns = async () => {
    setClearingRuns(true);
    setError(null);
    try {
      const cleared = await clearCloudJobs();
      await refresh();
      setNotice(
        cleared > 0
          ? `Cleared ${cleared} finished cloud run${cleared === 1 ? "" : "s"}.`
          : "Finished cloud runs cleared.",
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setClearingRuns(false);
    }
  };

  const deleteScheduleNow = async () => {
    if (!deletingSchedule) return;
    setScheduleBusyId(deletingSchedule.scheduleId);
    setError(null);
    try {
      const localTask = tasks.find((task) => task.id === deletingSchedule.taskId);
      if (localTask?.schedule) {
        // Schedule copies live only in Cloud schedules; remove the copy too so
        // a later "Copy to cloud" is not blocked by an orphan.
        await deleteCloudCopy(localTask);
        setDeletingSchedule(null);
        setNotice("Cloud schedule removed. The task on this computer stays.");
      } else {
        // A task copy that was scheduled from the PWA: drop the schedule but
        // keep the cloud task available for another schedule.
        await deleteCloudSchedule(deletingSchedule.scheduleId);
        setDeletingSchedule(null);
        setNotice("Cloud schedule deleted. The cloud task stays available.");
      }
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setScheduleBusyId(null);
    }
  };

  const enrollServer = async () => {
    const profile = profiles[0];
    if (!profile) return;
    setPendingAction("enroll");
    setError(null);
    try {
      setEnroll(await enrollCloudServer(profile.id));
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPendingAction(null);
    }
  };

  const openCloudBrowser = async (profileId: string) => {
    if (!machine) return;
    const profile = profiles.find((item) => item.id === profileId) ?? profiles[0];
    const loginUrl = profile?.startupUrl?.trim() || "about:blank";
    setPendingAction("open");
    setError(null);
    try {
      setRemoteLogin(await openCloudRemoteLogin(machine.machineId, profileId, loginUrl));
      setNotice(
        "Starting the cloud browser. It reopens this profile's last session, so you can fix a challenge or sign in.",
      );
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPendingAction(null);
    }
  };

  const applyCloudBrowserState = async (login: CloudRemoteLogin) => {
    const profileId = login.profileId || browserProfileId;
    if (!profileId) return;
    setNotice("Saving the cloud browser session to this profile.");
    try {
      const pulled = await pullCloudProfile(profileId);
      if (pulled.state === "conflict" || pulled.state === "localNewer") {
        setCloudConflict({ profileId, login, result: pulled });
        return;
      }
      await Promise.all([loadProfiles(), refresh()]);
      setNotice(
        pulled.state === "upToDate"
          ? "Cloud browser state is already up to date."
          : pulled.source === "cloud"
            ? "Cloud browser changes saved. This profile's cookies and logins are up to date."
            : "Profile state refreshed from the cloud.",
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    }
  };

  const resolveCloudConflict = async (useCloud: boolean) => {
    const conflict = cloudConflict;
    if (!conflict) return;
    setCloudConflict(null);
    if (!useCloud) {
      setNotice("Kept this computer's profile state. The cloud copy was not applied.");
      return;
    }
    setPendingAction("pull");
    try {
      const pulled = await pullCloudProfile(conflict.profileId, true);
      await Promise.all([loadProfiles(), refresh()]);
      setNotice(
        pulled.source === "cloud"
          ? "Cloud browser changes applied. This profile is up to date."
          : "Profile state refreshed from the cloud.",
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPendingAction(null);
    }
  };

  /** Start an unstarted cloud schedule exactly like the PWA: resume + queue. */
  const startSchedule = async (schedule: NonNullable<CloudStatus["schedules"]>[number]) => {
    setScheduleBusyId(schedule.scheduleId);
    setError(null);
    try {
      await startCloudScheduleOnServer(schedule.scheduleId, schedule.taskId);
      setNotice(`"${schedule.taskName || schedule.taskId}" started and queued.`);
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setScheduleBusyId(null);
    }
  };

  const pauseScheduleNow = async (schedule: NonNullable<CloudStatus["schedules"]>[number]) => {
    setScheduleBusyId(schedule.scheduleId);
    setError(null);
    try {
      await pauseCloudSchedule(schedule.scheduleId);
      setNotice(`"${schedule.taskName || schedule.taskId}" paused.`);
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setScheduleBusyId(null);
    }
  };

  const resumeScheduleNow = async (schedule: NonNullable<CloudStatus["schedules"]>[number]) => {
    setScheduleBusyId(schedule.scheduleId);
    setError(null);
    try {
      await resumeCloudSchedule(schedule.scheduleId);
      setNotice(`"${schedule.taskName || schedule.taskId}" resumed.`);
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setScheduleBusyId(null);
    }
  };

  const runScheduleNow = async (schedule: NonNullable<CloudStatus["schedules"]>[number]) => {
    setScheduleBusyId(schedule.scheduleId);
    setError(null);
    try {
      await runCloudTaskNow(schedule.taskId, schedule.profileGroupId);
      setNotice(`"${schedule.taskName || schedule.taskId}" queued to run now.`);
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setScheduleBusyId(null);
    }
  };

  /** Delete the cloud copy only; the desktop original is never touched. */
  const deleteCloudTaskNow = async () => {
    if (!deletingCloudTask) return;
    setPendingAction("delete-task");
    setError(null);
    try {
      const name = deletingCloudTask.name;
      await deleteCloudCopy(deletingCloudTask);
      setDeletingCloudTask(null);
      setNotice(
        deletingCloudTask.cloudCopyOf
          ? `"${name}" removed from the cloud. The copy on this computer stays.`
          : `"${name}" removed from the cloud. A desktop copy was kept.`,
      );
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPendingAction(null);
    }
  };

  const removeQueuedJob = async (jobId: string, live: boolean) => {
    setJobBusyId(jobId);
    setError(null);
    try {
      if (live) await cancelCloudJob(jobId);
      else await deleteCloudJob(jobId);
      setNotice(live ? "Cloud run cancelled." : "Cloud run removed.");
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setJobBusyId(null);
    }
  };

  // Schedule copies live only in Cloud schedules (ADR-071): the task catalog
  // intentionally excludes tasks that carry a schedule.
  const cloudTasks = tasks.filter((task) => task.executionTarget === "cloud" && !task.schedule);
  const unstartedSchedules = (status?.schedules ?? []).filter(
    (schedule) => schedule.state === "paused",
  );
  const activeSchedules = (status?.schedules ?? []).filter(
    (schedule) => schedule.state !== "paused",
  );

  return (
    <div className="space-y-6">
      <SectionHeader
        title="Cloud"
        description="Run scheduled Keres tasks on a machine that sleeps when the work is done."
        actions={
          <Button variant="secondary" onClick={() => void refresh()} disabled={loading}>
            <RefreshCw className="h-4 w-4" /> Refresh
          </Button>
        }
      />

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-brand-500/25 bg-gradient-to-r from-brand-500/10 via-surface to-surface px-4 py-3">
        <div>
          <p className="text-xs font-semibold uppercase tracking-wide text-brand-500">
            {authStatus?.plan === "pro" ? "Cloud included" : "Cloud runs on Pro"}
          </p>
          <p className="mt-1 text-sm text-text">
            {authStatus?.plan === "pro"
              ? "Your plan includes Cloud minutes and AI credits. Add credits whenever a busy week needs more."
              : "Keep tasks running while this computer sleeps. Choose a plan once and Cloud handles the rest."}
          </p>
        </div>
        <Link
          to="/settings#billing"
          className="inline-flex items-center gap-1.5 rounded-xl bg-brand-gradient px-3 py-2 text-xs font-semibold text-white shadow-glow-sm"
        >
          {authStatus?.plan === "pro" ? "Manage plan & credits" : "See plans"}
        </Link>
      </div>

      {error ? (
        <div className="rounded-xl border border-danger/40 bg-danger/10 px-4 py-3 text-sm text-danger">
          {error}
        </div>
      ) : null}

      {notice ? (
        <div className="rounded-xl border border-success/40 bg-success/10 px-4 py-3 text-sm text-success-strong">
          {notice}
        </div>
      ) : null}

      {authStatus?.signedIn && authStatus.plan === "pro" ? (
        <CloudOverview status={status} credits={credits} planCredits={planCredits} />
      ) : null}

      {authReady && !authStatus?.signedIn ? (
        <EmptyState
          icon={<LogIn className="h-5 w-5" />}
          title="Sign in to use Keres Cloud"
          description="Cloud execution is part of Pro. Sign in from Settings, then come back here."
        />
      ) : !machine ? (
        <div className="w-full">
          <div className="w-full">
            <EmptyState
              icon={<Cloud className="h-5 w-5" />}
              title="Turn on Keres Cloud"
              description="Keres creates an on-demand workspace runner, syncs your profiles, and starts a fresh machine only when work or the cloud browser needs it."
              action={
                <div className="flex flex-col items-center gap-3">
                  <div className="w-full max-w-xl space-y-3 text-left">
                    <label className="block text-xs font-medium text-muted" htmlFor="cloud-location">
                      Location
                    </label>
                    <select
                      id="cloud-location"
                      value={cloudLocation}
                      onChange={(event) => setCloudLocation(event.target.value)}
                      className="w-full rounded-xl border border-line bg-surface px-3 py-2 text-sm text-text focus:outline-none focus:ring-2 focus:ring-brand-500"
                    >
                      {cloudLocations.length === 0 ? (
                        <option value="fra">Germany — Frankfurt</option>
                      ) : null}
                      {cloudLocations.map((entry) => (
                        <option key={entry.code} value={entry.code}>
                          {entry.country ? `${entry.country} — ` : ""}
                          {entry.name}
                        </option>
                      ))}
                    </select>
                    <div>
                      <p className="mb-1 text-xs font-medium text-muted">Connection</p>
                      <div className="grid gap-2 sm:grid-cols-2">
                        <button
                          type="button"
                          onClick={() => setConnectionMode("automatic")}
                          className={`rounded-xl border px-3 py-2 text-left text-xs transition-colors ${
                            connectionMode === "automatic"
                              ? "border-brand-500 bg-brand-500/10"
                              : "border-line bg-surface hover:bg-surface2"
                          }`}
                        >
                          <span className="font-semibold text-text">Automatic</span>
                          <span className="mt-0.5 block text-muted">Free. Your IP may change.</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => setConnectionMode("fixed")}
                          className={`rounded-xl border px-3 py-2 text-left text-xs transition-colors ${
                            connectionMode === "fixed"
                              ? "border-brand-500 bg-brand-500/10"
                              : "border-line bg-surface hover:bg-surface2"
                          }`}
                        >
                          <span className="font-semibold text-text">Fixed IP</span>
                          <span className="mt-0.5 block text-muted">
                            Keep the same IP. Uses credits.
                          </span>
                        </button>
                      </div>
                    </div>
                    <p className="text-[11px] leading-relaxed text-faint">
                      {locationLabel}. Fixed IP is private to this workspace and can take a moment to
                      allocate.
                    </p>
                  </div>
                  <div className="grid gap-2 text-left sm:grid-cols-3">
                    {CLOUD_PACKS.map((pack) => {
                      const hours =
                        planCredits > 0
                          ? hoursForCredits(planCredits, pack.creditsPerHour).toFixed(1)
                          : null;
                      return (
                        <button
                          key={pack.key}
                          type="button"
                          onClick={() => setCloudPack(pack.key)}
                          className={`w-56 rounded-xl border px-3 py-2.5 text-left text-xs transition-colors ${
                            cloudPack === pack.key
                              ? "border-brand-500 bg-brand-500/10"
                              : "border-line bg-surface hover:bg-surface2"
                          }`}
                        >
                          <span className="font-semibold text-text">{pack.label}</span>
                          <span className="mt-0.5 block text-muted">{pack.machine}</span>
                          <span className="mt-0.5 block text-faint">{pack.bestFor}</span>
                          <span className="mt-1.5 block font-medium text-text">
                            ~{creditMoney(pack.creditsPerHour)}/hour
                          </span>
                          <span className="mt-0.5 block text-muted">
                            {hours
                              ? `~${hours} h on ${creditMoney(planCredits)}`
                              : "Uses your plan credits"}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                  <p className="max-w-xl text-center text-[11px] leading-relaxed text-muted">
                    Cloud storage is persistent in R2: {PLAN_CLOUD_FILES_GB} GB included and
                    unchanged by machine size. Faster machines finish sooner but use credits faster.
                  </p>
                  {profiles.length === 0 ? (
                    <p className="max-w-md text-center text-xs text-warning-strong dark:text-warning">
                      This workspace has no profiles yet.{" "}
                      <Link className="underline" to="/profiles">
                        Create a profile
                      </Link>{" "}
                      before enabling Cloud.
                    </p>
                  ) : null}
                  <div className="flex flex-wrap justify-center gap-2">
                    <Button
                      onClick={() => void enable()}
                      disabled={pendingAction === "enable"}
                    >
                      {pendingAction === "enable" ? (
                        <Loader2 className="h-4 w-4 animate-spin" />
                      ) : (
                        <CloudCog className="h-4 w-4" />
                      )}
                      {pendingAction === "enable" ? "Enabling Cloud…" : "Enable Cloud"}
                    </Button>
                    <Button
                      variant="secondary"
                      onClick={() => void enrollServer()}
                      disabled={pendingAction === "enroll" || pendingAction === "enable"}
                    >
                      {pendingAction === "enroll" ? (
                        <Loader2 className="h-4 w-4 animate-spin" />
                      ) : null}
                      Use my own server
                    </Button>
                  </div>
                </div>
              }
            />
          </div>
        </div>
      ) : (
        <div className="w-full">
          <div className="w-full">
            <Card>
              <CardHeader
                title="Workspace runner"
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
                      {(() => {
                        const location = cloudLocations.find((entry) => entry.code === machine.region);
                        if (!location) return machine.region.toUpperCase();
                        return `${location.country ? `${location.country} — ` : ""}${location.name}`;
                      })()}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-xs text-muted">Connection</dt>
                    <dd className="font-medium text-text">
                      {(machine.connectionMode ?? "automatic") === "fixed"
                        ? `Fixed IP${machine.fixedIp ? ` · ${machine.fixedIp}` : ""}`
                        : "Automatic"}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-xs text-muted">Hardware</dt>
                    <dd className="font-medium text-text">
                      {machine.specs
                        ? `${machine.specs.cpu} · ${machine.specs.memoryMb} MB RAM`
                        : machine.provider === "byo"
                          ? "Your hardware"
                          : "—"}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-xs text-muted">Cloud storage</dt>
                    <dd className="font-medium text-text">
                      {machine.provider === "byo"
                        ? "Cloud Files in R2"
                        : `${formatBytes(
                            status?.addons?.cloudFilesQuotaBytes ??
                              status?.caps?.cloudFilesQuotaBytes ??
                              PLAN_CLOUD_FILES_GB * 1024 * 1024 * 1024,
                          )} · persistent`}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-xs text-muted">Credit rate</dt>
                    <dd className="font-medium text-text">
                      {machine.provider === "byo"
                        ? "No managed compute credits"
                        : `~${creditMoney(creditsPerHourForSize(machine.size))} / hour`}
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
                    <dd className="font-medium text-text">{profiles.length} available</dd>
                  </div>
                </dl>
                <div className="rounded-xl border border-line bg-surface2/40 px-3 py-3">
                  <div className="flex items-center justify-between gap-3">
                    <p className="text-xs font-semibold text-text">Network</p>
                    <span className="text-xs font-medium text-text">
                      {networkUsage && networkUsage.totalCredits > 0
                        ? `${creditMoney(networkUsage.totalCredits)} total`
                        : "No charges yet"}
                    </span>
                  </div>
                  <dl className="mt-2 grid gap-2 text-xs sm:grid-cols-3">
                    <div>
                      <dt className="text-muted">Fixed IP</dt>
                      <dd className="font-medium text-text">
                        {networkUsage && networkUsage.totalHours > 0
                          ? `${networkUsage.totalHours} h`
                          : "—"}
                      </dd>
                    </div>
                    <div>
                      <dt className="text-muted">Data used</dt>
                      <dd className="font-medium text-text">
                        {networkUsage && networkUsage.totalBytes > 0
                          ? formatBytes(networkUsage.totalBytes)
                          : "0 B"}
                      </dd>
                    </div>
                    <div>
                      <dt className="text-muted">Total cost</dt>
                      <dd className="font-medium text-text">
                        {networkUsage ? creditMoney(networkUsage.totalCredits) : "—"}
                      </dd>
                    </div>
                  </dl>
                  <p className="mt-2 text-[11px] text-faint">
                    Fixed IP and data are billed through your Cloud credits. Automatic connection
                    has no fixed-IP charge.
                  </p>
                </div>
                <p className="text-xs text-muted">
                  Opening the cloud browser lets you choose the profile for this session.
                </p>
                <div className="flex flex-wrap gap-2">
                  <Button
                    variant="secondary"
                    onClick={() => void syncProfile()}
                    disabled={pendingAction === "sync"}
                  >
                    {pendingAction === "sync" ? (
                      <Loader2 className="h-4 w-4 animate-spin" />
                    ) : (
                      <UploadCloud className="h-4 w-4" />
                    )}
                    {syncProgress
                      ? `Syncing ${syncProgress.done}/${syncProgress.total}…`
                      : "Sync all profiles"}
                  </Button>
                  <Button
                    variant="secondary"
                    onClick={() => setProfilePickerOpen(true)}
                    disabled={pendingAction === "open"}
                  >
                    {pendingAction === "open" ? (
                      <Loader2 className="h-4 w-4 animate-spin" />
                    ) : (
                      <Cloud className="h-4 w-4" />
                    )}
                    {pendingAction === "open" ? "Opening…" : "Open cloud browser"}
                  </Button>
                  <Link
                    to="/files?tab=cloud"
                    className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
                  >
                    <UploadCloud className="h-4 w-4" /> Cloud files
                  </Link>
                  <Button
                    variant="secondary"
                    onClick={() => void disable()}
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
                      onClick={() => setConfirmRemove(true)}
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
                {syncProgress ? (
                  <div className="rounded-lg border border-brand-500/20 bg-brand-500/5 px-3 py-2">
                    <p className="text-xs font-medium text-text">
                      Syncing {syncProgress.label} ({syncProgress.done}/{syncProgress.total})
                    </p>
                    <div className="mt-1.5 h-1.5 overflow-hidden rounded-full bg-surface2">
                      <div
                        className="h-full rounded-full bg-brand-gradient transition-all"
                        style={{
                          width: `${Math.round((syncProgress.done / Math.max(1, syncProgress.total)) * 100)}%`,
                        }}
                      />
                    </div>
                  </div>
                ) : null}
                {machine.state === "stopped" ? (
                  <p className="rounded-lg bg-surface2 px-3 py-2 text-xs text-muted">
                    Cloud is asleep. It wakes automatically when a scheduled task is due, or when
                    you open the cloud browser.
                  </p>
                ) : null}
                <p className="text-xs text-muted">
                  Sync uploads encrypted copies of every local profile, its tasks, and workflows. Cloud escrow
                  lets a scheduled run unlock it while this device is asleep.
                </p>
              </CardBody>
            </Card>
          </div>
        </div>
      )}

      {enroll ? (
        <Card>
          <CardHeader title="Your server is ready to connect" />
          <CardBody className="space-y-3">
            <p className="text-sm text-muted">
              Run this on your always-on machine. The token is the runner credential; keep it
              private.
            </p>
            <pre className="overflow-x-auto rounded-lg bg-surface2 p-3 text-xs text-text">
              {enroll.runCommand}
            </pre>
            <p className="text-xs text-muted">
              Build the image from this repository with{" "}
              <code>docker build -f cloud/Dockerfile -t keres/runner:latest .</code>
            </p>
          </CardBody>
        </Card>
      ) : null}

      {unstartedSchedules.length > 0 || activeSchedules.length > 0 ? (
        <Card>
          <CardHeader
            title="Cloud schedules"
            description="Schedules you copied to the cloud. Start a paused one, pause an active one, or run it now."
            actions={
              <Badge tone="neutral">{unstartedSchedules.length + activeSchedules.length}</Badge>
            }
          />
          <CardBody>
            <ul className="divide-y divide-line">
              {[...unstartedSchedules, ...activeSchedules].map((schedule) => {
                const paused = schedule.state === "paused";
                const busyRow = scheduleBusyId === schedule.scheduleId;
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
                          onClick={() => void startSchedule(schedule)}
                        >
                          <Play className="h-3.5 w-3.5" /> Start
                        </Button>
                      ) : (
                        <Button
                          size="sm"
                          variant="secondary"
                          disabled={busyRow}
                          onClick={() => void pauseScheduleNow(schedule)}
                        >
                          <Pause className="h-3.5 w-3.5" /> Pause
                        </Button>
                      )}
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busyRow}
                        onClick={() => void runScheduleNow(schedule)}
                      >
                        <Play className="h-3.5 w-3.5" /> Run now
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busyRow}
                        onClick={() =>
                          setDeletingSchedule({
                            scheduleId: schedule.scheduleId,
                            taskId: schedule.taskId,
                            name,
                          })
                        }
                        title="Delete this cloud schedule only"
                      >
                        <Trash2 className="h-3.5 w-3.5" /> Delete
                      </Button>
                    </div>
                  </li>
                );
              })}
            </ul>
          </CardBody>
        </Card>
      ) : null}

      {(status?.jobs.length ?? 0) > 0 ? (
        <Card>
          <CardHeader
            title="Cloud queues"
            description="Queued, running, and recent cloud work."
            actions={
              hasTerminalRuns ? (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => void clearRuns()}
                  disabled={clearingRuns}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  {clearingRuns ? "Clearing…" : "Clear finished"}
                </Button>
              ) : undefined
            }
          />
          <CardBody>
            <ul className="divide-y divide-line">
              {status?.jobs.slice(0, 8).map((job) => {
                const jobTask = tasks.find((task) => task.id === job.taskId);
                const parentSchedule = (status?.schedules ?? []).find(
                  (schedule) => schedule.taskId === job.taskId,
                );
                return (
                  <li key={job.jobId} className="flex items-center justify-between gap-3 py-2">
                    <div>
                      <p className="text-sm font-medium text-text">
                        {job.taskName || jobTask?.name || job.taskId}
                      </p>
                      <p className="text-xs text-muted">
                        {job.scheduleLabel ||
                          (job.kind === "manual" ? "Run once now" : "Scheduled")}{" "}
                        · {new Date(job.createdAtMs).toLocaleString()}
                        {job.finishedAtMs
                          ? ` · ${formatMinutes(
                              Math.max(
                                0,
                                Math.round((job.finishedAtMs - job.createdAtMs) / 60_000),
                              ),
                            )}`
                          : ""}
                      </p>
                      {job.state === "failed" ||
                      job.state === "needs_unlock" ||
                      job.state === "needs_login" ? (
                        <p className="mt-1 line-clamp-3 max-w-[42rem] whitespace-pre-wrap break-words text-xs text-danger">
                          {job.errorCode ? `${job.errorCode}: ` : ""}
                          {job.summary || "The cloud run failed."}
                        </p>
                      ) : null}
                    </div>
                    <div className="flex flex-wrap items-center justify-end gap-1">
                      <Badge tone={stateTone(job.state)}>{job.state}</Badge>
                      {parentSchedule ? (
                        <>
                          <Button
                            size="sm"
                            variant="ghost"
                            disabled={scheduleBusyId === parentSchedule.scheduleId}
                            onClick={() =>
                              void (parentSchedule.state === "paused"
                                ? resumeScheduleNow(parentSchedule)
                                : pauseScheduleNow(parentSchedule))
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
                            disabled={scheduleBusyId === parentSchedule.scheduleId}
                            onClick={() => void runScheduleNow(parentSchedule)}
                          >
                            <Play className="h-3.5 w-3.5" /> Run now
                          </Button>
                        </>
                      ) : null}
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={jobBusyId === job.jobId}
                        onClick={() =>
                          void removeQueuedJob(
                            job.jobId,
                            ["queued", "claimed", "running", "waking"].includes(job.state),
                          )
                        }
                      >
                        <Trash2 className="h-3.5 w-3.5" /> Delete
                      </Button>
                    </div>
                  </li>
                );
              })}
            </ul>
          </CardBody>
        </Card>
      ) : null}

      {machine ? (
        <Card>
          <CardHeader
            title="Cloud tasks"
            description="Tasks currently available to PWA and cloud runs."
            actions={<Badge tone="neutral">{cloudTasks.length}</Badge>}
          />
          <CardBody>
            {cloudTasks.length === 0 ? (
              <p className="text-sm text-muted">
                No tasks are in the cloud yet. Use Copy to cloud from Tasks or Schedules.
              </p>
            ) : (
              <ul className="divide-y divide-line">
                {cloudTasks.map((task) => (
                  <li key={task.id} className="flex items-center justify-between gap-3 py-2">
                    <div>
                      <p className="text-sm font-medium text-text">{task.name}</p>
                      <p className="text-xs text-muted">{task.status}</p>
                    </div>
                    <div className="flex items-center gap-2">
                      <Badge tone="neutral">Cloud</Badge>
                      {task.cloudCopyOf ? null : <Badge tone="warning">Legacy</Badge>}
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={pendingAction === "delete-task"}
                        onClick={() => setDeletingCloudTask(task)}
                        title={
                          task.cloudCopyOf
                            ? "Remove the cloud copy; the task on this computer stays"
                            : "Remove the cloud task and keep a desktop copy"
                        }
                      >
                        <Trash2 className="h-3.5 w-3.5" /> Delete
                      </Button>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </CardBody>
        </Card>
      ) : null}
      {profilePickerOpen && machine ? (
        <Modal open onClose={() => setProfilePickerOpen(false)} title="Open cloud browser">
          <div className="space-y-3">
            <p className="text-sm text-muted">
              Choose the browser profile to open. It keeps that profile's cookies and last session.
            </p>
            <select
              value={browserProfileId || machine.profileGroupId}
              onChange={(event) => setBrowserProfileId(event.target.value)}
              className="w-full rounded-lg border border-line bg-surface px-3 py-2 text-sm text-text"
            >
              {profiles.map((profile) => (
                <option key={profile.id} value={profile.id}>
                  {profile.name}
                </option>
              ))}
            </select>
            <div className="flex justify-end gap-2">
              <Button variant="ghost" size="sm" onClick={() => setProfilePickerOpen(false)}>
                Cancel
              </Button>
              <Button
                size="sm"
                onClick={() => {
                  const profileId = browserProfileId || machine.profileGroupId;
                  setProfilePickerOpen(false);
                  void openCloudBrowser(profileId);
                }}
                disabled={pendingAction === "open"}
              >
                Open browser
              </Button>
            </div>
          </div>
        </Modal>
      ) : null}

      {remoteLogin ? (
        <CloudRemoteLoginModal
          login={remoteLogin}
          onClose={() => setRemoteLogin(null)}
          onClosed={(login) => void applyCloudBrowserState(login)}
        />
      ) : null}

      <ConfirmDialog
        open={deletingCloudTask !== null}
        onClose={() => setDeletingCloudTask(null)}
        onConfirm={() => void deleteCloudTaskNow()}
        title="Delete cloud task?"
        message={
          deletingCloudTask?.cloudCopyOf
            ? `Remove "${deletingCloudTask.name}" from the cloud, including its cloud schedule and queued runs? The copy on this computer stays.`
            : `Remove "${deletingCloudTask?.name ?? "this task"}" from the cloud? It has no desktop copy, so one will be kept on this computer first.`
        }
        confirmLabel="Delete cloud task"
        busy={pendingAction === "delete-task"}
      />

      <ConfirmDialog
        open={Boolean(deletingSchedule)}
        onClose={() => setDeletingSchedule(null)}
        onConfirm={() => void deleteScheduleNow()}
        title="Delete cloud schedule?"
        message={`Stop the scheduled cloud runs for "${deletingSchedule?.name ?? "this task"}"? The task itself stays in Workflows.`}
        confirmLabel="Delete schedule"
        busy={Boolean(scheduleBusyId)}
      />

      <ConfirmDialog
        open={confirmRemove}
        onClose={() => setConfirmRemove(false)}
        onConfirm={() => void removeSetup()}
        title="Remove cloud setup?"
        message="This deletes the cloud machine and its schedules. Your persistent Cloud Files, local profiles, tasks, and recordings stay. You can set cloud up again afterward."
        confirmLabel="Remove setup"
        busy={pendingAction === "remove"}
      />
    

      <Modal
        open={Boolean(cloudConflict)}
        onClose={() => setCloudConflict(null)}
        title="Cloud state conflict"
      >
        <div className="space-y-4 text-sm">
          <p className="text-muted">
            The cloud browser saved changes, but this computer's profile has newer local
            changes. Choose which version to keep.
          </p>
          <p className="rounded-lg bg-surface2 px-3 py-2 text-xs text-muted">
            Cloud copy: {new Date(cloudConflict?.result.createdAtMs ?? 0).toLocaleString()}
            <br />
            This computer: {new Date(cloudConflict?.result.localUpdatedAtMs ?? 0).toLocaleString()}
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => void resolveCloudConflict(false)}>
              Keep desktop
            </Button>
            <Button
              onClick={() => void resolveCloudConflict(true)}
              disabled={pendingAction === "pull"}
            >
              Use cloud
            </Button>
          </div>
        </div>
      </Modal>
</div>
  );
}







