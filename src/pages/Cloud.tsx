import { useCallback, useEffect, useRef, useState } from "react";
import {
  Cloud,
  CloudCog,
  LogIn,
  Pause,
  Play,
  Power,
  RefreshCw,
  Trash2,
  UploadCloud,
} from "lucide-react";
import { Link } from "react-router-dom";
import { CLOUD_PACKS, COMPUTE_ADDON_HOURS, STORAGE_ADDON_GB } from "../lib/cloudPacks";
import { tryOpenExternalUrl } from "../services/opener";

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
  getCloudStatus,
  startCloudScheduleOnServer,
  runCloudTaskNow,
  pauseCloudSchedule,
  resumeCloudSchedule,
  syncCloudProfile,
  syncCloudProfileCatalog,
  enrollCloudServer,
  openCloudRemoteLogin,
  removeCloud,
  clearCloudJobs,
  cancelCloudJob,
  deleteCloudJob,
  cloudCheckout,
  deleteCloudSchedule,
  deleteCloudCopy,
} from "../services/cloud";
import { listHumanRecordings } from "../services/humanRecording";
import { listTasks } from "../services/task";
import { useAuthStore } from "../stores/authStore";
import { useProfileStore } from "../stores/profileStore";
import type {
  CloudEnrollResult,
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

function CloudOverview({ status }: { status: CloudStatus | null }) {
  if (!status) {
    return (
      <div className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <StatCard label="Compute left" value="—" detail="Loading cloud usage…" />
        <StatCard label="Cloud Files" value="—" detail="Loading cloud usage…" />
        <StatCard label="Next cloud run" value="—" detail="Loading schedule…" />
        <StatCard label="Active work" value="—" detail="Checking machine state…" />
      </div>
    );
  }
  const addons = status?.addons;
  const usage = status?.usage;
  const caps = status?.caps;
  const totalMinutes = caps?.monthlyMinutes ?? 0;
  const usedMinutes = status?.usageMinutes ?? 0;
  const remainingMinutes = usage?.remainingMinutes ?? Math.max(0, totalMinutes - usedMinutes);
  const percent =
    totalMinutes > 0 ? Math.min(100, Math.round((usedMinutes / totalMinutes) * 100)) : 0;
  const storageUsed = addons?.cloudFilesUsageBytes ?? 0;
  const storageQuota = addons?.cloudFilesQuotaBytes ?? caps?.cloudFilesQuotaBytes ?? 0;
  const storagePercent =
    storageQuota > 0 ? Math.min(100, Math.round((storageUsed / storageQuota) * 100)) : 0;
  const packLabel =
    CLOUD_PACKS.find((pack) => pack.key === (addons?.pack ?? "balanced"))?.label ?? "Balanced";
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
        label="Compute left"
        value={formatMinutes(remainingMinutes)}
        percent={percent}
        detail={`${formatMinutes(usedMinutes)} used of ${formatMinutes(totalMinutes)} · ${packLabel}`}
      />
      <StatCard
        label="Cloud Files"
        value={formatBytes(storageUsed)}
        percent={storagePercent}
        detail={`${storagePercent}% of ${formatBytes(storageQuota)} used`}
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

function CloudAddonsCard({
  status,
  busy,
  onBuyAddon,
}: {
  status: CloudStatus | null;
  busy: boolean;
  onBuyAddon: (product: "compute" | "storage" | "compute_once" | "storage_once") => Promise<void>;
}) {
  const addons = status?.addons;
  const oneTime = addons?.oneTimeComputeMinutes ?? 0;
  const monthlyCompute = addons?.monthlyComputeQuantity ?? 0;
  const monthlyStorage = addons?.monthlyStorageQuantity ?? 0;

  return (
    <Card>
      <CardHeader
        title="Add-ons"
        description="Top up compute or Cloud Files storage without changing your pack."
      />
      <CardBody className="space-y-4 text-sm">
        <div className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <p className="text-xs font-semibold text-text">Compute</p>
            <p className="text-xs text-muted">
              {monthlyCompute > 0
                ? `${monthlyCompute} × ${COMPUTE_ADDON_HOURS} h monthly`
                : "None monthly"}
            </p>
          </div>
          <div className="grid gap-2">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void onBuyAddon("compute")}
              disabled={busy}
            >
              +{COMPUTE_ADDON_HOURS} h every month · $9.99
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => void onBuyAddon("compute_once")}
              disabled={busy}
            >
              +{COMPUTE_ADDON_HOURS} h one-time · $9.99
            </Button>
          </div>
          {oneTime > 0 && addons?.oneTimeExpiresAtMs ? (
            <p className="text-xs text-muted">
              {formatMinutes(oneTime)} one-time compute until{" "}
              {new Date(addons.oneTimeExpiresAtMs).toLocaleDateString()}.
            </p>
          ) : null}
        </div>

        <div className="h-px bg-line" />

        <div className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <p className="text-xs font-semibold text-text">Storage</p>
            <p className="text-xs text-muted">
              {monthlyStorage > 0
                ? `${monthlyStorage} × ${STORAGE_ADDON_GB} GB monthly`
                : "None monthly"}
            </p>
          </div>
          <div className="grid gap-2">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void onBuyAddon("storage")}
              disabled={busy}
            >
              +{STORAGE_ADDON_GB} GB every month · $4.99
            </Button>
            <Button
              size="sm"
              variant="ghost"
              onClick={() => void onBuyAddon("storage_once")}
              disabled={busy}
            >
              +{STORAGE_ADDON_GB} GB one-time · $4.99
            </Button>
          </div>
          {addons?.oneTimeStorageUntilMs ? (
            <p className="text-xs text-muted">
              One-time storage boost until{" "}
              {new Date(addons.oneTimeStorageUntilMs).toLocaleDateString()}.
            </p>
          ) : null}
        </div>

        <p className="rounded-lg bg-surface2 px-3 py-2 text-[11px] leading-relaxed text-muted">
          One-time add-ons last until the current billing period ends and never extend your renewal
          date.
          {addons?.periodEndMs
            ? ` Current period ends ${new Date(addons.periodEndMs).toLocaleDateString()}.`
            : ""}
        </p>
      </CardBody>
    </Card>
  );
}

export function CloudPage() {
  const profiles = useProfileStore((store) => store.profiles);
  const loadProfiles = useProfileStore((store) => store.load);
  const authStatus = useAuthStore((store) => store.status);
  const loadAuth = useAuthStore((store) => store.load);
  const refreshEntitlements = useAuthStore((store) => store.refreshEntitlements);
  const [authReady, setAuthReady] = useState(false);
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [tasks, setTasks] = useState<TaskDefinition[]>([]);
  const [recordings, setRecordings] = useState<HumanRecording[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [enroll, setEnroll] = useState<CloudEnrollResult | null>(null);
  const [remoteLogin, setRemoteLogin] = useState<CloudRemoteLogin | null>(null);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [deletingCloudTask, setDeletingCloudTask] = useState<TaskDefinition | null>(null);
  const [jobBusyId, setJobBusyId] = useState<string | null>(null);
  const [browserProfileId, setBrowserProfileId] = useState("");
  const [clearingRuns, setClearingRuns] = useState(false);
  const [cloudPack, setCloudPack] = useState<"efficient" | "balanced" | "power">("balanced");
  const [profilePickerOpen, setProfilePickerOpen] = useState(false);
  const [scheduleBusyId, setScheduleBusyId] = useState<string | null>(null);
  const [deletingSchedule, setDeletingSchedule] = useState<{
    scheduleId: string;
    taskId: string;
    name: string;
  } | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const signedIn = useAuthStore.getState().status?.signedIn === true;
      const pro = useAuthStore.getState().status?.plan === "pro";
      const [next, taskList, recordingList] = await Promise.all([
        signedIn && pro ? getCloudStatus() : Promise.resolve(null),
        listTasks(),
        listHumanRecordings(),
      ]);
      setStatus(next);
      setTasks(taskList);
      setRecordings(recordingList);
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setLoading(false);
    }
  }, []);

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

  const autoProfileSync = useRef(false);
  useEffect(() => {
    if (!machine || authStatus?.plan !== "pro" || autoProfileSync.current) return;
    autoProfileSync.current = true;
    // Refresh once per app session so an already-created schedule picks up
    // delivery credentials and task changes without a manual sync click.
    void syncCloudProfile(machine.profileGroupId, "escrow").catch(() => undefined);
  }, [machine, authStatus?.plan]);

  useEffect(() => {
    if (browserProfileId) return;
    const cloudTask = tasks.find((task) => task.executionTarget === "cloud" && task.recordingId);
    const recording = cloudTask
      ? recordings.find((entry) => entry.recordingId === cloudTask.recordingId)
      : null;
    const preferred = recording?.profileId || machine?.profileGroupId || profiles[0]?.id || "";
    if (preferred) setBrowserProfileId(preferred);
  }, [browserProfileId, tasks, recordings, machine, profiles]);

  const enable = async () => {
    const profile = profiles[0];
    if (!profile) return;
    setBusy(true);
    setError(null);
    try {
      await enableCloud(profile.id, { pack: cloudPack });
      await refresh();
      await syncCloudProfile(profile.id, "escrow");
      setNotice("Cloud is ready and your profile data is synced. It wakes when a task runs.");
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy(false);
    }
  };

  const disable = async () => {
    if (!machine) return;
    if (machine.provider !== "byo" && machine.state === "stopped") {
      setNotice("Cloud is already asleep. It wakes automatically when a scheduled task is due.");
      return;
    }
    setBusy(true);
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
      setBusy(false);
    }
  };

  const removeSetup = async () => {
    if (!machine) return;
    setBusy(true);
    setError(null);
    try {
      await removeCloud(machine.machineId);
      setConfirmRemove(false);
      await refresh();
      setNotice("Cloud setup removed. You can enable managed cloud or use your own server.");
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy(false);
    }
  };

  const syncProfile = async () => {
    if (!machine) return;
    setBusy(true);
    setError(null);
    try {
      const result = await syncCloudProfile(machine.profileGroupId, "escrow");
      setNotice(
        `Profile data synced (${Math.max(1, Math.round(result.bytes / 1024))} KB, ${result.keyMode} key).`,
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy(false);
    }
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

  const buyAddon = async (product: "compute" | "storage" | "compute_once" | "storage_once") => {
    setBusy(true);
    setError(null);
    try {
      const url = await cloudCheckout(product, 1);
      const opened = await tryOpenExternalUrl(url);
      setNotice(
        opened.ok
          ? `${product === "compute" ? "Compute" : "Storage"} checkout opened. Complete it, then press Refresh.`
          : "Checkout link is ready but could not open automatically.",
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy(false);
    }
  };

  const refreshAll = async () => {
    await Promise.all([refreshEntitlements(), refresh()]);
  };

  const enrollServer = async () => {
    const profile = profiles[0];
    if (!profile) return;
    setBusy(true);
    setError(null);
    try {
      setEnroll(await enrollCloudServer(profile.id));
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy(false);
    }
  };

  const openCloudBrowser = async (profileId: string) => {
    if (!machine) return;
    const profile = profiles.find((item) => item.id === profileId) ?? profiles[0];
    const loginUrl = profile?.startupUrl?.trim() || "about:blank";
    setBusy(true);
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
      setBusy(false);
    }
  };

  /** Start an unstarted cloud schedule exactly like the PWA: resume + queue. */
  const startSchedule = async (schedule: NonNullable<CloudStatus["schedules"]>[number]) => {
    setBusy(true);
    setError(null);
    try {
      await startCloudScheduleOnServer(schedule.scheduleId, schedule.taskId);
      setNotice(`"${schedule.taskName || schedule.taskId}" started and queued.`);
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setBusy(false);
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
    setBusy(true);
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
      setBusy(false);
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
          <Button variant="secondary" onClick={() => void refreshAll()} disabled={loading}>
            <RefreshCw className="h-4 w-4" /> Refresh
          </Button>
        }
      />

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

      {authStatus?.signedIn && authStatus.plan === "pro" ? <CloudOverview status={status} /> : null}

      {authReady && !authStatus?.signedIn ? (
        <EmptyState
          icon={<LogIn className="h-5 w-5" />}
          title="Sign in to use Keres Cloud"
          description="Cloud execution is part of Pro. Sign in from Settings, then come back here."
        />
      ) : !machine ? (
        <div className="grid items-start gap-4 xl:grid-cols-3">
          <div className="xl:col-span-2">
            <EmptyState
              icon={<Cloud className="h-5 w-5" />}
              title="Turn on Keres Cloud"
              description="Keres creates a private machine, syncs the profile you choose, and wakes it only when a task is due."
              action={
                <div className="flex flex-col items-center gap-3">
                  <div className="grid gap-2 text-left sm:grid-cols-3">
                    {CLOUD_PACKS.map((pack) => (
                      <button
                        key={pack.key}
                        type="button"
                        onClick={() => setCloudPack(pack.key)}
                        className={`w-56 rounded-xl border px-3 py-2 text-left text-xs transition-colors ${
                          cloudPack === pack.key
                            ? "border-brand-500 bg-brand-500/10"
                            : "border-line bg-surface hover:bg-surface2"
                        }`}
                      >
                        <span className="font-semibold text-text">{pack.label}</span>
                        <span className="mt-0.5 block text-muted">{pack.machine}</span>
                        <span className="mt-1 block text-muted">
                          {pack.computeHours} h · {pack.volumeGb} GB workspace · {pack.cloudFilesGb}{" "}
                          GB Cloud Files
                        </span>
                      </button>
                    ))}
                  </div>
                  <div className="flex flex-wrap justify-center gap-2">
                    <Button onClick={() => void enable()} disabled={busy || profiles.length === 0}>
                      <CloudCog className="h-4 w-4" /> Enable Cloud
                    </Button>
                    <Button
                      variant="secondary"
                      onClick={() => void enrollServer()}
                      disabled={busy || profiles.length === 0}
                    >
                      Use my own server
                    </Button>
                  </div>
                </div>
              }
            />
          </div>
          {authStatus?.plan === "pro" ? (
            <CloudAddonsCard status={status} busy={busy} onBuyAddon={buyAddon} />
          ) : null}
        </div>
      ) : (
        <div className="grid items-start gap-4 xl:grid-cols-3">
          <div className="xl:col-span-2">
            <Card>
              <CardHeader
                title="Cloud machine"
                description={
                  machine.provider === "byo" ? "Your always-on runner" : "Private to this account"
                }
                actions={<Badge tone={stateTone(machine.state)}>{machine.state}</Badge>}
              />
              <CardBody className="space-y-4 text-sm">
                <dl className="grid grid-cols-2 gap-3">
                  <div>
                    <dt className="text-xs text-muted">Region</dt>
                    <dd className="font-medium text-text">{machine.region}</dd>
                  </div>
                  <div>
                    <dt className="text-xs text-muted">Size</dt>
                    <dd className="font-medium text-text">{machine.size}</dd>
                  </div>
                  <div>
                    <dt className="text-xs text-muted">Machine</dt>
                    <dd className="font-medium text-text">
                      {machine.specs
                        ? `${machine.specs.cpu} · ${machine.specs.memoryMb} MB RAM`
                        : machine.provider === "byo"
                          ? "Your hardware"
                          : "—"}
                    </dd>
                  </div>
                  <div>
                    <dt className="text-xs text-muted">Storage</dt>
                    <dd className="font-medium text-text">
                      {machine.specs && machine.specs.storageGb > 0
                        ? `${machine.specs.storageGb} GB`
                        : machine.provider === "byo"
                          ? "Your disk"
                          : "—"}
                    </dd>
                  </div>

                  <div>
                    <dt className="text-xs text-muted">Key mode</dt>
                    <dd className="font-medium text-text">
                      {machine.keyMode === "escrow" ? "Cloud escrow" : "This device"}
                    </dd>
                  </div>
                </dl>
                <p className="text-xs text-muted">
                  Opening the cloud browser lets you choose the profile for this session.
                </p>
                <div className="flex flex-wrap gap-2">
                  <Button variant="secondary" onClick={() => void syncProfile()} disabled={busy}>
                    <UploadCloud className="h-4 w-4" /> Sync profile data
                  </Button>
                  <Button
                    variant="secondary"
                    onClick={() => setProfilePickerOpen(true)}
                    disabled={busy}
                  >
                    <Cloud className="h-4 w-4" /> Open cloud browser
                  </Button>
                  <Link
                    to="/files?tab=cloud"
                    className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
                  >
                    <UploadCloud className="h-4 w-4" /> Cloud files
                  </Link>
                  <Button variant="secondary" onClick={() => void disable()} disabled={busy}>
                    <Power className="h-4 w-4" />{" "}
                    {machine.provider === "byo" ? "Remove server" : "Turn off"}
                  </Button>
                  {machine.provider !== "byo" ? (
                    <Button variant="ghost" onClick={() => setConfirmRemove(true)} disabled={busy}>
                      <Trash2 className="h-4 w-4" /> Remove setup
                    </Button>
                  ) : null}
                </div>
                {machine.state === "stopped" ? (
                  <p className="rounded-lg bg-surface2 px-3 py-2 text-xs text-muted">
                    Cloud is asleep. It wakes automatically when a scheduled task is due, or when
                    you open the cloud browser.
                  </p>
                ) : null}
                <p className="text-xs text-muted">
                  Sync uploads an encrypted copy of profiles, tasks, and workflows. Cloud escrow
                  lets a scheduled run unlock it while this device is asleep.
                </p>
              </CardBody>
            </Card>
          </div>
          {authStatus?.plan === "pro" ? (
            <CloudAddonsCard status={status} busy={busy} onBuyAddon={buyAddon} />
          ) : null}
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
                          disabled={busy || busyRow}
                          onClick={() => void startSchedule(schedule)}
                        >
                          <Play className="h-3.5 w-3.5" /> Start
                        </Button>
                      ) : (
                        <Button
                          size="sm"
                          variant="secondary"
                          disabled={busy || busyRow}
                          onClick={() => void pauseScheduleNow(schedule)}
                        >
                          <Pause className="h-3.5 w-3.5" /> Pause
                        </Button>
                      )}
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busy || busyRow}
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
                  disabled={busy || clearingRuns}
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
                        disabled={busy}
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
                disabled={busy}
              >
                Open browser
              </Button>
            </div>
          </div>
        </Modal>
      ) : null}

      {remoteLogin ? (
        <CloudRemoteLoginModal login={remoteLogin} onClose={() => setRemoteLogin(null)} />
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
        busy={busy}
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
        message="This deletes the cloud machine, its volume, and its schedules. Your local profiles, tasks, and recordings stay on this device. You can set cloud up again afterward."
        confirmLabel="Remove setup"
        busy={busy}
      />
    </div>
  );
}
