import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Cloud, Loader2, LogIn, RefreshCw } from "lucide-react";
import { Link } from "react-router-dom";

import { PLAN_CREDITS } from "../lib/cloudPacks";
import { cloudUsesManagedChromium, profileBrowserLabel } from "../lib/engines";
import { CloudRemoteLoginModal } from "../components/CloudRemoteLogin";
import { EmptyState } from "../components/EmptyState";
import { PricingTable } from "../components/billing/PricingTable";
import { CloudDashboard } from "../components/cloud/CloudDashboard";
import { CloudScheduleDialog } from "../components/cloud/CloudScheduleDialog";
import {
  CloudWizard,
  type CloudPurpose,
  type CloudWizardStage,
} from "../components/cloud/CloudWizard";
import {
  Button,
  Card,
  CardBody,
  CardHeader,
  ConfirmDialog,
  Modal,
  SectionHeader,
  toast,
} from "../components/ui";
import { toKeresError } from "../lib/errors";
import {
  disableCloud,
  enableCloud,
  getCloudLocations,
  getCloudNetworkRuns,
  getCloudNetworkUsage,
  getCloudStatus,
  updateCloudSettings,
  startCloudScheduleOnServer,
  runCloudTaskNow,
  pauseCloudSchedule,
  resumeCloudSchedule,
  syncCloudProfiles,
  syncCloudProfileCatalog,
  enrollCloudServer,
  openCloudRemoteLogin,
  getCloudRemoteLoginStatus,
  pullCloudProfile,
  removeCloud,
  clearCloudJobs,
  cancelCloudJob,
  deleteCloudJob,
  deleteCloudSchedule,
  deleteCloudCopy,
  removeCloudSchedule,
  cloudCheckout,
  confirmCloudBrowserFallback,
} from "../services/cloud";
import {
  getCloudProfileSyncStatus,
  prepareCloudProfileLaunch,
  publishCloudProfile,
} from "../services/cloudProfileSync";
import { tryOpenExternalUrl } from "../services/opener";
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
  CloudJob,
  CloudLocation,
  CloudSchedule,
  CloudNetworkRuns,
  CloudNetworkUsageSummary,
  CloudProfilePullResult,
  CloudRemoteLogin,
  CloudStatus,
  HumanRecording,
  TaskDefinition,
} from "../types";
export function CloudPage() {
  const profiles = useProfileStore((store) => store.profiles);
  const profilesLoading = useProfileStore((store) => store.loading);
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
  const [networkRuns, setNetworkRuns] = useState<CloudNetworkRuns | null>(null);
  const [networkLoading, setNetworkLoading] = useState(false);
  const [networkLoaded, setNetworkLoaded] = useState(false);
  const [wizardStage, setWizardStage] = useState<CloudWizardStage>("choosePurpose");
  const [purpose, setPurpose] = useState<CloudPurpose>("on_demand");
  const [activeTab, setActiveTab] = useState("overview");
  const [tasks, setTasks] = useState<TaskDefinition[]>([]);
  const [recordings, setRecordings] = useState<HumanRecording[]>([]);
  const [loading, setLoading] = useState(true);
  const [pendingAction, setPendingAction] = useState<string | null>(null);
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
  const [confirmDisable, setConfirmDisable] = useState(false);
  const [deletingCloudTask, setDeletingCloudTask] = useState<TaskDefinition | null>(null);
  const [jobBusyId, setJobBusyId] = useState<string | null>(null);
  const [browserProfileId, setBrowserProfileId] = useState("");
  const [clearingRuns, setClearingRuns] = useState(false);
  const [scheduleDialogTask, setScheduleDialogTask] = useState<TaskDefinition | null>(null);
  const [scheduleDialogStartPaused, setScheduleDialogStartPaused] = useState(false);
  const [cloudPack, setCloudPack] = useState<"efficient" | "balanced" | "power">("balanced");
  const [cloudLocation, setCloudLocation] = useState("fra");
  const [cloudLocations, setCloudLocations] = useState<CloudLocation[]>([]);
  const cloudSettings = status?.settings;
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
  const planSku = useMemo(
    () =>
      billing?.plan.sku ??
      (authStatus?.plan === "pro"
        ? "plan_pro"
        : authStatus?.plan === "plus"
          ? "plan_plus"
          : "plan_free"),
    [billing, authStatus?.plan],
  );
  const planCredits = billing
    ? (PLAN_CREDITS[billing.plan.sku] ?? 0)
    : authStatus?.plan === "pro"
      ? PLAN_CREDITS.plan_pro
      : authStatus?.plan === "plus"
        ? PLAN_CREDITS.plan_plus
        : 0;
  const paidPlan = authStatus?.plan === "plus" || authStatus?.plan === "pro";

  const refresh = useCallback(async () => {
    const seq = ++refreshSeq.current;
    setLoading(true);
    setError(null);
    try {
      const signedIn = useAuthStore.getState().status?.signedIn === true;
      const plan = useAuthStore.getState().status?.plan;
      const paid = plan === "plus" || plan === "pro";
      const [next, taskList, recordingList, creditSummary, billingSummary] = await Promise.all([
        signedIn && paid ? getCloudStatus() : Promise.resolve(null),
        listTasks(),
        listHumanRecordings(),
        signedIn && orgId ? getCredits(orgId).catch(() => null) : Promise.resolve(null),
        signedIn && orgId ? getBillingSummary(orgId).catch(() => null) : Promise.resolve(null),
      ]);
      if (seq !== refreshSeq.current) return;
      setStatus(next);
      setTasks(taskList);
      setRecordings(recordingList);
      setCredits(creditSummary);
      setBilling(billingSummary);
      setNetworkLoaded(false);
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
    setWizardStage("choosePurpose");
    setPurpose("on_demand");
    setActiveTab("overview");
    setEnroll(null);
    setConfirmDisable(false);
    setConfirmRemove(false);
    setNetworkUsage(null);
    setNetworkRuns(null);
    setNetworkLoaded(false);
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
  // A completed job stops the machine asynchronously. Poll while anything is
  // live so the badge changes to stopped without a manual Turn off/refresh.
  useEffect(() => {
    if (!hasLiveRun) return;
    const handle = window.setInterval(() => {
      void getCloudStatus()
        .then((next) => setStatus(next))
        .catch(() => undefined);
    }, 2000);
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

  const loadNetworkUsage = useCallback(async () => {
    const plan = useAuthStore.getState().status?.plan;
    if (plan !== "plus" && plan !== "pro") return;
    setNetworkLoading(true);
    try {
      const [usage, runs] = await Promise.all([
        getCloudNetworkUsage().catch(() => null),
        getCloudNetworkRuns().catch(() => null),
      ]);
      setNetworkUsage(usage);
      setNetworkRuns(runs);
      setNetworkLoaded(true);
    } finally {
      setNetworkLoading(false);
    }
  }, []);

  const stage = useMemo(() => {
    if (!authReady) return "loading" as const;
    if (!authStatus?.signedIn) return "signedOut" as const;
    if (!paidPlan) return "needsPlan" as const;
    if (loading && status === null) return "loading" as const;
    if (profilesLoading && profiles.length === 0) return "loading" as const;
    if (profiles.length === 0) return "needsProfile" as const;
    if (machine) return "dashboard" as const;
    return wizardStage;
  }, [
    authReady,
    authStatus?.signedIn,
    paidPlan,
    loading,
    status,
    profilesLoading,
    profiles.length,
    machine,
    wizardStage,
  ]);

  useEffect(() => {
    if (stage !== "dashboard" || activeTab !== "usage") return;
    if (networkLoaded || networkLoading) return;
    void loadNetworkUsage();
  }, [stage, activeTab, networkLoaded, networkLoading, loadNetworkUsage]);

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
        execution: purpose === "always_on" ? "always_on" : undefined,
      });
      await refresh();
      setNotice(
        purpose === "always_on"
          ? "Always-On workspace is starting. It will keep this workspace runner awake."
          : "Cloud is ready. Syncing profiles in the background.",
      );
      void syncAllProfiles(true);
    } catch (cause) {
      const error = toKeresError(cause);
      if (purpose === "always_on" && error.code === "UPGRADE_REQUIRED") {
        setNotice("Add an Always-On workspace to continue.");
        await buyAlwaysOn();
        return;
      }
      setError(error.message);
    } finally {
      setPendingAction(null);
    }
  };

  const buyAlwaysOn = async () => {
    setError(null);
    try {
      const url = await cloudCheckout("always_on");
      const opened = await tryOpenExternalUrl(url);
      if (!opened.ok) setError("Could not open checkout. Open the billing page in Settings.");
      else setNotice("Complete checkout, then return here and turn on Always-On.");
    } catch (cause) {
      setError(toKeresError(cause).message);
    }
  };

  const enableAlwaysOn = async (execution: "managed" | "byo" = "managed") => {
    const profile = profiles[0];
    if (!profile) {
      setError("This workspace has no profiles yet. Create a profile first.");
      return;
    }
    setPendingAction("enable");
    setError(null);
    try {
      if (execution === "byo") {
        setEnroll(await enrollCloudServer(profile.id, true));
      } else {
        await enableCloud(profile.id, {
          pack: cloudPack,
          region: cloudLocation,
          connectionMode,
          execution: "always_on",
        });
        setNotice("Always-On workspace is starting. It will keep this workspace runner awake.");
      }
      await refresh();
    } catch (cause) {
      const error = toKeresError(cause);
      if (execution === "managed" && error.code === "UPGRADE_REQUIRED") {
        setNotice("Add an Always-On workspace to continue.");
        await buyAlwaysOn();
        return;
      }
      setError(error.message);
    } finally {
      setPendingAction(null);
    }
  };

  const disable = async () => {
    if (!machine) return;
    if (machine.provider !== "byo" && machine.state === "stopped") {
      setConfirmDisable(false);
      setNotice("Cloud is already off. It wakes automatically when a scheduled task is due.");
      return;
    }
    setPendingAction("disable");
    setError(null);
    try {
      await disableCloud(
        machine.machineId,
        cloudSettings?.workspaceId || selectedWorkspaceId || undefined,
      );
      setConfirmDisable(false);
      if (machine.provider === "byo") {
        setWizardStage("choosePurpose");
        setPurpose("on_demand");
        setEnroll(null);
      }
      await refresh();
      setNotice(
        machine.provider === "byo"
          ? "Server removed. You can choose Enable Cloud or use another server."
          : "Cloud is off. Scheduled tasks will wake it automatically.",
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
      await removeCloud(
        machine.machineId,
        cloudSettings?.workspaceId || selectedWorkspaceId || undefined,
      );
      setConfirmRemove(false);
      setWizardStage("choosePurpose");
      setPurpose("on_demand");
      setEnroll(null);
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
      const count = await syncCloudProfiles(ids, "escrow");
      setNotice(
        count > 0
          ? `${count} profile${count === 1 ? "" : "s"} synced to this workspace runner.`
          : "All profiles are already up to date.",
      );
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      if (!background) setPendingAction(null);
    }
  }

  const updateSettings = async (input: Parameters<typeof updateCloudSettings>[0]) => {
    setError(null);
    try {
      const next = await updateCloudSettings(input);
      setStatus((previous) => (previous ? { ...previous, settings: next } : previous));
      setNotice("Cloud settings saved.");
    } catch (cause) {
      const message = toKeresError(cause).message;
      setError(message);
      toast("error", message);
      throw cause;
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

  const enrollServer = async (alwaysOn = false) => {
    const profile = profiles[0];
    if (!profile) return;
    setPendingAction("enroll");
    setError(null);
    try {
      setEnroll(await enrollCloudServer(profile.id, alwaysOn));
      await refresh();
    } catch (cause) {
      setError(toKeresError(cause).message);
    } finally {
      setPendingAction(null);
    }
  };

  const openCloudBrowser = async (profileId: string, overrideUrl?: string) => {
    if (!machine) return;
    const profile = profiles.find((item) => item.id === profileId) ?? profiles[0];
    // Cloud browser sessions restore the last saved tabs. Only an explicit
    // recovery URL overrides that; the local profile's start page must not
    // replace the Cloud session's last active tab.
    const loginUrl = overrideUrl?.trim() || "about:blank";
    setPendingAction("open");
    setError(null);
    try {
      confirmCloudBrowserFallback(profileId);
      const plan = await prepareCloudProfileLaunch(profileId).catch(() => null);
      if (!plan) {
        setError("Could not check this profile's Cloud state. Try opening it again.");
        return;
      }
      if (plan.state === "running" || plan.state === "unavailable") {
        setError(plan.message || "This profile's Cloud state is not ready to open.");
        return;
      }
      if (plan.state === "noCloud") {
        setNotice(`Saving "${profile?.name ?? profileId}" to Cloud...`);
        const published = await publishCloudProfile(profileId, false);
        if (published.state === "conflict" || published.state === "pending") {
          setError(published.message || "Cloud profile state could not be updated.");
          return;
        }
      } else if (plan.state === "pulled") {
        await Promise.all([loadProfiles(), refresh()]);
      } else if (
        plan.state === "conflict" ||
        plan.state === "localNewer" ||
        plan.state === "pending"
      ) {
        // Never let opening Cloud overwrite a newer PWA-saved session with
        // local desktop state. Open the latest Cloud bundle; local changes
        // stay local until an explicit publish/close sync.
        setNotice("Opening the latest saved Cloud state. Local desktop changes were not uploaded.");
      }
      setNotice(
        "Opening your Cloud browser. Your saved profile and sign-ins will be loaded automatically.",
      );
      let login: CloudRemoteLogin | null = null;
      for (let attempt = 0; attempt < 320; attempt += 1) {
        try {
          login = await openCloudRemoteLogin(machine.machineId, profileId, loginUrl, {
            width: Math.round(window.innerWidth),
            height: Math.max(360, Math.round(window.innerHeight - 56)),
            dpr: window.devicePixelRatio || 1,
          });
          break;
        } catch (cause) {
          if ((cause as { code?: string } | null)?.code !== "CLOUD_SAVE_IN_PROGRESS") throw cause;
          setNotice(
            "Finishing the previous Cloud browser save. Opening as soon as it completes...",
          );
          await new Promise((resolve) => window.setTimeout(resolve, 1000));
        }
      }
      if (!login) {
        setError("The previous Cloud browser is still saving. Try opening again shortly.");
        return;
      }
      setRemoteLogin(login);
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
    setNotice("Saving your browser profile...");
    try {
      // Closing returns immediately; wait for the runner's explicit save
      // confirmation before pulling the new Cloud bundle.
      let stateFailure = "";
      let confirmed = false;
      for (let attempt = 0; attempt < 80; attempt += 1) {
        const status = await getCloudRemoteLoginStatus(login.sessionId, login.token).catch(
          () => null,
        );
        if (status?.stateStatus === "saved") {
          confirmed = true;
          break;
        }
        if (status?.stateStatus === "failed") {
          stateFailure = status.stateError || "Cloud could not save your latest profile changes.";
          break;
        }
        // Legacy/control-plane fallback: if no explicit state lifecycle is
        // reported, look for a newer profile bundle directly.
        if (!status?.stateStatus || status.stateStatus === "none") {
          const sync = await getCloudProfileSyncStatus(profileId).catch(() => null);
          if (sync && (sync.state === "cloudNewer" || sync.state === "conflict")) {
            confirmed = true;
            break;
          }
        }
        await new Promise((resolve) => window.setTimeout(resolve, 250));
      }
      if (stateFailure) {
        setError(stateFailure);
        setNotice(null);
        return;
      }
      if (!confirmed) {
        setError(
          "Cloud did not confirm that your browser profile was saved. Reopen the profile from Cloud or sync it again before relying on these changes.",
        );
        setNotice(null);
        return;
      }
      setNotice("Saved to Cloud. Updating this computer's profile...");
      const pulled = await pullCloudProfile(profileId, true);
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
      toast(
        "success",
        `"${schedule.taskName || schedule.taskId}" started in Cloud. Follow it in Runs.`,
      );
      await refresh();
    } catch (cause) {
      const message = toKeresError(cause).message;
      setError(message);
      toast("error", message);
    } finally {
      setScheduleBusyId(null);
    }
  };

  const runCloudTaskAction = async (taskId: string, label: string, profileGroupId = "") => {
    setPendingAction("run-task");
    setError(null);
    try {
      const resolved =
        profileGroupId ||
        (cloudTasks.find((task) => task.id === taskId) as { profileGroupId?: string } | undefined)
          ?.profileGroupId ||
        machine?.profileGroupId ||
        "";
      await runCloudTaskNow(taskId, resolved);
      setNotice(`"${label}" queued in Cloud. Follow it in Runs.`);
      toast("success", `"${label}" started in Cloud. Follow it in Runs.`);
      await refresh();
    } catch (cause) {
      const message = toKeresError(cause).message;
      setError(message);
      toast("error", message);
    } finally {
      setPendingAction(null);
    }
  };

  const openCloudTaskSchedule = (task: TaskDefinition, startPaused = false) => {
    setScheduleDialogStartPaused(startPaused);
    setScheduleDialogTask(task);
  };

  const editCloudSchedule = (schedule: CloudSchedule) => {
    const task = tasks.find((item) => item.id === schedule.taskId);
    if (!task) {
      setError(
        "This Cloud schedule belongs to a task that is not on this computer. Edit it from the device that created it.",
      );
      return;
    }
    openCloudTaskSchedule(task, schedule.state === "paused");
  };

  const removeCloudScheduleNow = async (schedule: CloudSchedule) => {
    if (
      !window.confirm(
        `Remove the schedule for "${schedule.taskName || schedule.taskId}"? The Cloud task stays available for Run now or a new schedule.`,
      )
    ) {
      return;
    }
    setScheduleBusyId(schedule.scheduleId);
    setError(null);
    try {
      await removeCloudSchedule(schedule);
      setNotice("Cloud schedule removed. The task stays in Cloud.");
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
  const planLabel =
    authStatus?.plan === "pro" ? "Pro" : authStatus?.plan === "plus" ? "Plus" : null;

  const content = (() => {
    if (stage === "loading") {
      return (
        <Card>
          <CardBody className="flex items-center gap-3 py-8 text-sm text-muted">
            <Loader2 className="h-4 w-4 animate-spin" aria-hidden="true" /> Loading Cloud...
          </CardBody>
        </Card>
      );
    }
    if (stage === "signedOut") {
      return (
        <EmptyState
          icon={<LogIn className="h-5 w-5" />}
          title="Sign in to use Keres Cloud"
          description="Cloud execution is part of Plus and Pro. Sign in from Settings, then come back here."
          action={
            <Link
              to="/settings#account-section"
              className="inline-flex items-center gap-1.5 rounded-xl bg-brand-gradient px-3 py-2 text-xs font-semibold text-white shadow-glow-sm"
            >
              Open Settings
            </Link>
          }
        />
      );
    }
    if (stage === "needsPlan") {
      return (
        <Card>
          <CardHeader
            title="Choose Plus or Pro to use Cloud"
            description="Cloud runs on Plus and Pro. Pick a plan that fits, then come back to set up your workspace runner."
          />
          <CardBody>
            <PricingTable compact planSku={planSku} orgId={orgId} />
          </CardBody>
        </Card>
      );
    }
    if (stage === "needsProfile") {
      return (
        <EmptyState
          icon={<Cloud className="h-5 w-5" />}
          title="Create a browser profile first"
          description="Cloud syncs a profile from this workspace so your cookies and logins follow you. Create a profile, then come back."
          action={
            <Link
              to="/profiles"
              className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
            >
              Go to Profiles
            </Link>
          }
        />
      );
    }
    if (stage === "dashboard" && status && machine) {
      return (
        <CloudDashboard
          status={status}
          machine={machine}
          profilesCount={profiles.length}
          profiles={profiles.map((profile) => ({
            id: profile.id,
            name: profile.name,
            browserLabel: profileBrowserLabel(profile),
          }))}
          credits={credits}
          planCredits={planCredits}
          networkUsage={networkUsage}
          networkRuns={networkRuns}
          networkLoading={networkLoading}
          onRetryNetwork={() => void loadNetworkUsage()}
          cloudLocations={cloudLocations}
          tasks={tasks}
          cloudTasks={cloudTasks}
          pendingAction={pendingAction}
          settings={cloudSettings}
          onUpdateSettings={updateSettings}
          scheduleBusyId={scheduleBusyId}
          clearingRuns={clearingRuns}
          jobBusyId={jobBusyId}
          activeTab={activeTab}
          onTabChange={setActiveTab}
          onOpenBrowser={() => {
            const preferred = cloudSettings?.defaultProfileId;
            if (preferred && profiles.some((profile) => profile.id === preferred)) {
              void openCloudBrowser(preferred);
              return;
            }
            if (preferred) setBrowserProfileId(preferred);
            setProfilePickerOpen(true);
          }}
          onDisable={() => setConfirmDisable(true)}
          onRemove={() => setConfirmRemove(true)}
          onEnableAlwaysOn={(execution) => void enableAlwaysOn(execution)}
          onStartSchedule={(schedule) => void startSchedule(schedule)}
          onPauseSchedule={(schedule) => void pauseScheduleNow(schedule)}
          onResumeSchedule={(schedule) => void resumeScheduleNow(schedule)}
          onRunSchedule={(schedule) => void runScheduleNow(schedule)}
          onEditSchedule={(schedule) => editCloudSchedule(schedule)}
          onRemoveSchedule={(schedule) => void removeCloudScheduleNow(schedule)}
          onDeleteSchedule={(target) => setDeletingSchedule(target)}
          onRunTask={(task) =>
            void runCloudTaskAction(task.id, task.name.replace(/ \(Cloud\)$/, ""))
          }
          onScheduleTask={(task) => openCloudTaskSchedule(task)}
          onDeleteTask={(task) => setDeletingCloudTask(task)}
          onRetryRun={(job: CloudJob) =>
            void runCloudTaskAction(
              job.taskId,
              job.taskName || job.taskId,
              (job.failureContext as { profileId?: string } | null | undefined)?.profileId || "",
            )
          }
          onOpenRecovery={(job: CloudJob) => {
            const failure = job.failureContext;
            if (!failure?.profileId) return;
            void openCloudBrowser(
              failure.profileId,
              failure.failureUrl || failure.startUrl || undefined,
            );
          }}
          onRemoveJob={(jobId, live) => void removeQueuedJob(jobId, live)}
          onClearRuns={() => void clearRuns()}
        />
      );
    }
    return (
      <CloudWizard
        stage={stage as CloudWizardStage}
        purpose={purpose}
        onPurpose={setPurpose}
        onStage={setWizardStage}
        planSku={planSku}
        planCredits={planCredits}
        cloudPack={cloudPack}
        onCloudPack={setCloudPack}
        cloudLocation={cloudLocation}
        onCloudLocation={setCloudLocation}
        cloudLocations={cloudLocations}
        connectionMode={connectionMode}
        onConnectionMode={setConnectionMode}
        pendingAction={pendingAction}
        enroll={enroll}
        onEnable={() => void enable()}
        onEnroll={() => void enrollServer(purpose === "always_on")}
      />
    );
  })();

  return (
    <div className="space-y-6">
      <SectionHeader
        title="Cloud"
        description="Run scheduled tasks and live watches on a workspace runner that sleeps when work is done."
        actions={
          <Button variant="secondary" onClick={() => void refresh()} disabled={loading}>
            <RefreshCw className="h-4 w-4" /> Refresh
          </Button>
        }
      />

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-brand-500/25 bg-gradient-to-r from-brand-500/10 via-surface to-surface px-4 py-3">
        <div>
          <p className="text-xs font-semibold uppercase tracking-wide text-brand-500">
            {paidPlan ? "Cloud included" : "Cloud runs on Plus and Pro"}
          </p>
          <p className="mt-1 text-sm text-text">
            {paidPlan
              ? `Your ${planLabel} plan includes Cloud credits and AI credits. Add credits whenever a busy week needs more.`
              : "Keep tasks running while this computer sleeps. Choose a plan once and Cloud handles the rest."}
          </p>
        </div>
        <Link
          to="/settings#billing"
          className="inline-flex items-center gap-1.5 rounded-xl bg-brand-gradient px-3 py-2 text-xs font-semibold text-white shadow-glow-sm"
        >
          {paidPlan ? "Manage plan & credits" : "See plans"}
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

      {content}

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
                  {profile.name} · {profileBrowserLabel(profile)}
                </option>
              ))}
            </select>
            {(() => {
              const selected = profiles.find(
                (profile) => profile.id === (browserProfileId || machine.profileGroupId),
              );
              return selected && cloudUsesManagedChromium(selected) ? (
                <p className="rounded-lg border border-warning/40 bg-warning/5 px-3 py-2 text-xs text-warning-strong">
                  {profileBrowserLabel(selected)} is desktop-only. Cloud will use Keres Chromium for
                  this profile; your local browser choice stays unchanged.
                </p>
              ) : null;
            })()}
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

      {scheduleDialogTask ? (
        <CloudScheduleDialog
          task={scheduleDialogTask}
          startPaused={scheduleDialogStartPaused}
          onClose={() => setScheduleDialogTask(null)}
          onSaved={() => {
            setScheduleDialogTask(null);
            void refresh();
          }}
        />
      ) : null}

      {remoteLogin ? (
        <CloudRemoteLoginModal
          login={remoteLogin}
          onClose={() => setRemoteLogin(null)}
          onClosed={(login) => void applyCloudBrowserState(login)}
          onStartNewSession={async (login) => {
            const profileId = login.profileId;
            setRemoteLogin(null);
            if (profileId) await openCloudBrowser(profileId);
          }}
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
        open={confirmDisable && machine !== null}
        onClose={() => setConfirmDisable(false)}
        onConfirm={() => void disable()}
        title={machine?.provider === "byo" ? "Remove your server?" : "Turn off Cloud?"}
        message={
          machine?.provider === "byo"
            ? "This removes this server's Cloud enrollment and cancels its Cloud schedules. Local profiles, tasks, and Cloud Files stay."
            : "This stops your Cloud runner. It wakes automatically when a scheduled task is due or when you open the Cloud browser."
        }
        confirmLabel={machine?.provider === "byo" ? "Remove server" : "Turn off Cloud"}
        busy={pendingAction === "disable"}
        verificationText={machine?.provider === "byo" ? "REMOVE" : undefined}
        verificationLabel={
          machine?.provider === "byo" ? "Type REMOVE to confirm removing this server." : undefined
        }
      />

      <ConfirmDialog
        open={confirmRemove}
        onClose={() => setConfirmRemove(false)}
        onConfirm={() => void removeSetup()}
        title="Remove cloud setup?"
        message="This deletes the cloud machine and its schedules. Your persistent Cloud Files, local profiles, tasks, and recordings stay. You can set cloud up again afterward."
        confirmLabel="Remove setup"
        busy={pendingAction === "remove"}
        verificationText="REMOVE"
        verificationLabel="Type REMOVE to confirm removing your Cloud setup."
      />

      <Modal
        open={Boolean(cloudConflict)}
        onClose={() => setCloudConflict(null)}
        title="Cloud state conflict"
      >
        <div className="space-y-4 text-sm">
          <p className="text-muted">
            The cloud browser saved changes, but this computer's profile has newer local changes.
            Choose which version to keep.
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
