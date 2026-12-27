import { useEffect, useState } from "react";
import { Cloud, Loader2, Play, RefreshCw, Square, Trash2 } from "lucide-react";
import { Link, useSearchParams } from "react-router-dom";

import { MobileSchedules } from "./Schedules";

import { ImageViewer } from "../../components/ImageViewer";
import { api } from "../../lib/api";
import { dateTime, minutes } from "../../lib/format";
import { useSession } from "../../lib/session";
import { useWorkspace } from "../../lib/workspace";
import type { CloudJob, CloudStatus, CloudTask } from "../../lib/types";

type Tab = "tasks" | "schedules" | "runs";

const LIVE_STATES = ["queued", "claimed", "running", "waking"];
const TERMINAL_STATES = [
  "completed",
  "failed",
  "cancelled",
  "missed",
  "needs_login",
  "needs_unlock",
];

export function MobileWork() {
  const { session } = useSession();
  const { current } = useWorkspace();
  const cloudEnabled = session.entitlement?.cloudEnabled === true;
  const [params] = useSearchParams();
  const requestedTab = params.get("tab");
  const [tab, setTab] = useState<Tab>(
    requestedTab === "schedules" || requestedTab === "runs" ? requestedTab : "tasks",
  );
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [tasks, setTasks] = useState<CloudTask[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState("");
  const [stoppingJob, setStoppingJob] = useState("");
  const [rerunningJob, setRerunningJob] = useState("");
  const [deletingJob, setDeletingJob] = useState("");
  const [clearing, setClearing] = useState(false);
  const [actionError, setActionError] = useState("");
  const [notice, setNotice] = useState("");
  const [noticeJob, setNoticeJob] = useState("");
  const [highlightJob, setHighlightJob] = useState("");
  const [viewer, setViewer] = useState<{ src: string; alt: string } | null>(null);

  useEffect(() => {
    if (requestedTab === "schedules" || requestedTab === "runs") setTab(requestedTab);
  }, [requestedTab]);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(""), 4500);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const load = async (quiet = false) => {
    if (!cloudEnabled) {
      setLoading(false);
      return;
    }
    if (!quiet) setLoading(true);
    const [cloud, catalog] = await Promise.allSettled([
      api.cloudStatus(current?.workspaceId),
      api.tasks(),
    ]);
    if (cloud.status === "fulfilled") setStatus(cloud.value);
    if (catalog.status === "fulfilled") setTasks(catalog.value.tasks);
    setLoading(false);
  };

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.workspaceId, cloudEnabled]);

  const hasLiveRun = (status?.jobs ?? []).some((job) => LIVE_STATES.includes(job.state));
  useEffect(() => {
    if (!hasLiveRun) return;
    const timer = window.setInterval(() => {
      void api
        .cloudStatus(current?.workspaceId)
        .then((next) => setStatus(next))
        .catch(() => undefined);
    }, 2500);
    return () => window.clearInterval(timer);
  }, [hasLiveRun, current?.workspaceId]);

  const markRunStarted = (job: CloudJob) => {
    setStatus((previous) =>
      previous
        ? {
            ...previous,
            jobs: [job, ...previous.jobs.filter((item) => item.jobId !== job.jobId)],
          }
        : previous,
    );
    setHighlightJob(job.jobId);
    setNoticeJob(job.jobId);
    setNotice(`Run started for ${job.taskName || job.taskId}.`);
  };

  const startRun = async (taskId: string, taskName: string, profileGroupId: string) => {
    const job = await api.runNow(taskId, taskName, profileGroupId);
    markRunStarted(job);
    setTab("runs");
    void load(true);
  };

  const run = async (task: CloudTask) => {
    setBusy(task.taskId);
    setActionError("");
    try {
      await startRun(task.taskId, task.taskName || task.taskId, task.profileGroupId);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not start the task.");
    } finally {
      setBusy("");
    }
  };

  const rerunJob = async (jobId: string, taskId: string, taskName: string) => {
    const job = status?.jobs.find((entry) => entry.jobId === jobId);
    const task = tasks.find((entry) => entry.taskId === taskId);
    const machine = status?.machines?.[0];
    const profileGroupId =
      task?.profileGroupId ||
      (job?.failureContext as { profileId?: string } | null | undefined)?.profileId ||
      machine?.profileGroupId;
    if (!profileGroupId) {
      setActionError("This run has no profile group to rerun.");
      return;
    }
    setRerunningJob(jobId);
    setActionError("");
    try {
      await startRun(taskId, taskName, profileGroupId);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not rerun the task.");
    } finally {
      setRerunningJob("");
    }
  };

  const stopJob = async (jobId: string) => {
    setStoppingJob(jobId);
    setActionError("");
    try {
      await api.cancelJob(jobId, current?.workspaceId);
      const next = await api.cloudStatus(current?.workspaceId);
      setStatus(next);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not stop the cloud run.");
    } finally {
      setStoppingJob("");
    }
  };

  const deleteJob = async (job: CloudJob) => {
    if (
      !window.confirm(
        `Delete this run${job.failureContext?.screenshotPath ? " and its screenshot" : ""}?`,
      )
    )
      return;
    setDeletingJob(job.jobId);
    setActionError("");
    try {
      await api.deleteJob(job.jobId, current?.workspaceId);
      setStatus((previous) =>
        previous
          ? { ...previous, jobs: previous.jobs.filter((item) => item.jobId !== job.jobId) }
          : previous,
      );
      setNotice("Run deleted.");
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not delete the run.");
    } finally {
      setDeletingJob("");
    }
  };

  const clearAll = async () => {
    const terminal = (status?.jobs ?? []).filter((job) => TERMINAL_STATES.includes(job.state));
    if (terminal.length === 0) return;
    if (
      !window.confirm(
        `Clear ${terminal.length} finished run${terminal.length === 1 ? "" : "s"} and their screenshots?`,
      )
    )
      return;
    setClearing(true);
    setActionError("");
    try {
      const result = await api.clearJobs(current?.workspaceId);
      await load(true);
      setNotice(`Cleared ${result.cleared} finished run${result.cleared === 1 ? "" : "s"}.`);
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not clear runs.");
    } finally {
      setClearing(false);
    }
  };

  if (!cloudEnabled) {
    return (
      <>
        <div>
          <p className="kicker">Work</p>
          <h1 className="mobile-title" style={{ marginTop: 5 }}>
            Tasks &amp; schedules
          </h1>
          <p className="mobile-sub">Cloud tasks, schedules and runs live here.</p>
        </div>
        <section className="mobile-section">
          <div className="mobile-card plan-locked-card">
            <h3>Cloud work is part of Plus and Pro</h3>
            <p>
              Upgrade to run tasks in Cloud, create schedules and see run history from this device.
            </p>
            <Link
              className="btn primary sm"
              to="/mobile/settings"
              style={{ marginTop: 8, justifySelf: "start" }}
            >
              See plans
            </Link>
          </div>
        </section>
      </>
    );
  }

  const jobs = status?.jobs ?? [];
  const terminalJobs = jobs.filter((job) => TERMINAL_STATES.includes(job.state));

  return (
    <>
      <div className="inline" style={{ justifyContent: "space-between" }}>
        <div>
          <p className="kicker">Work</p>
          <h1 className="mobile-title" style={{ marginTop: 5 }}>
            Tasks &amp; schedules
          </h1>
          <p className="mobile-sub">
            {current?.name ?? "Default workspace"} - Cloud work in one place.
          </p>
        </div>
        <button className="btn ghost icon" onClick={() => void load()} aria-label="Refresh work">
          <RefreshCw size={16} />
        </button>
      </div>

      <div className="seg" style={{ marginTop: 16, gridTemplateColumns: "1fr 1fr 1fr" }}>
        {(["tasks", "schedules", "runs"] as Tab[]).map((value) => (
          <button
            key={value}
            className={tab === value ? "active" : ""}
            onClick={() => setTab(value)}
          >
            {value === "tasks" ? "Tasks" : value === "schedules" ? "Schedules" : "Runs"}
          </button>
        ))}
      </div>

      <section className="mobile-section">
        {notice ? (
          <p role="status" style={{ color: "var(--brand)", fontSize: 12, marginBottom: 10 }}>
            {notice}{" "}
            {noticeJob ? (
              <button
                type="button"
                className="btn ghost sm"
                style={{ marginLeft: 6 }}
                onClick={() => setTab("runs")}
              >
                View run
              </button>
            ) : null}
          </p>
        ) : null}
        {actionError ? (
          <p role="alert" style={{ color: "var(--red)", fontSize: 12, marginBottom: 10 }}>
            {actionError}
          </p>
        ) : null}
        {loading ? (
          <div className="skeleton" style={{ height: 140 }} />
        ) : tab === "tasks" ? (
          tasks.length === 0 ? (
            <div className="mobile-card">
              <div className="empty">
                <div className="icon">
                  <Cloud size={20} />
                </div>
                <h3>No tasks in Cloud yet</h3>
                <p>
                  On your computer, choose a task and select "Run in Cloud". It appears here
                  automatically.
                </p>
                <Link className="btn secondary sm" to="/mobile/work?tab=schedules">
                  Open schedules
                </Link>
              </div>
            </div>
          ) : (
            <div className="list">
              {tasks.map((task) => (
                <div key={task.taskId} className="mobile-card">
                  <p className="label">Cloud task</p>
                  <h2 style={{ marginTop: 6, fontSize: 16 }}>{task.taskName || task.taskId}</h2>
                  <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12 }}>
                    Runs in {current?.name ?? "this workspace"}
                  </p>
                  <button
                    className="btn primary sm"
                    style={{ marginTop: 12 }}
                    disabled={busy === task.taskId}
                    onClick={() => void run(task)}
                  >
                    {busy === task.taskId ? (
                      <Loader2 size={14} className="spin" />
                    ) : (
                      <Play size={14} />
                    )}{" "}
                    {busy === task.taskId ? "Starting..." : "Run now"}
                  </button>
                </div>
              ))}
            </div>
          )
        ) : tab === "schedules" ? (
          <MobileSchedules embedded onRunStarted={markRunStarted} />
        ) : (
          <div className="list">
            <div className="inline" style={{ justifyContent: "space-between", marginBottom: 8 }}>
              <p className="label" style={{ margin: 0 }}>
                {jobs.length} run{jobs.length === 1 ? "" : "s"}
              </p>
              {terminalJobs.length > 0 ? (
                <button
                  className="btn ghost sm"
                  disabled={clearing}
                  onClick={() => void clearAll()}
                >
                  {clearing ? <Loader2 size={13} className="spin" /> : <Trash2 size={13} />}{" "}
                  {clearing ? "Clearing..." : "Clear all"}
                </button>
              ) : null}
            </div>
            {jobs.length === 0 ? (
              <div className="mobile-card">
                <div className="empty">
                  <div className="icon">
                    <Cloud size={20} />
                  </div>
                  <h3>No cloud runs yet</h3>
                  <p>Run a task and its live status appears here.</p>
                </div>
              </div>
            ) : (
              jobs.map((job) => {
                const failure = job.failureContext;
                const templateMachineId = status?.machines?.[0]?.machineId ?? "";
                const targetUrl = failure?.failureUrl || failure?.startUrl || "";
                const recoveryHref =
                  failure?.profileId && templateMachineId
                    ? `/mobile/session?machine=${encodeURIComponent(templateMachineId)}&profile=${encodeURIComponent(failure.profileId)}&url=${encodeURIComponent(targetUrl || "about:blank")}&start=${encodeURIComponent(failure.startUrl || targetUrl || "")}&mode=page`
                    : "";
                const live = LIVE_STATES.includes(job.state);
                const terminal = TERMINAL_STATES.includes(job.state);
                return (
                  <div
                    key={job.jobId}
                    className="mobile-card"
                    style={
                      highlightJob === job.jobId
                        ? { borderColor: "var(--brand)", boxShadow: "0 0 0 1px var(--brand)" }
                        : undefined
                    }
                  >
                    <div className="inline" style={{ justifyContent: "space-between" }}>
                      <p className="badge">{job.state}</p>
                      <div className="inline">
                        <span className="badge">
                          {minutes(
                            Math.max(
                              0,
                              Math.round(
                                ((job.finishedAtMs ?? Date.now()) - job.createdAtMs) / 60000,
                              ),
                            ),
                          )}
                        </span>
                        {terminal ? (
                          <button
                            type="button"
                            className="btn ghost icon"
                            aria-label={`Delete run ${job.taskName || job.taskId}`}
                            disabled={deletingJob === job.jobId}
                            onClick={() => void deleteJob(job)}
                          >
                            {deletingJob === job.jobId ? (
                              <Loader2 size={14} className="spin" />
                            ) : (
                              <Trash2 size={14} />
                            )}
                          </button>
                        ) : null}
                      </div>
                    </div>
                    <h2 style={{ marginTop: 8, fontSize: 15 }}>{job.taskName || job.taskId}</h2>
                    <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12 }}>
                      {dateTime(job.createdAtMs)}
                      {live ? " - Live" : ""}
                    </p>
                    {live && job.progressPhase ? (
                      <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 11 }}>
                        Progress: {job.progressPhase.replace(/_/g, " ")}
                      </p>
                    ) : null}
                    {failure?.screenshotPath ? (
                      <button
                        type="button"
                        aria-label={`View failure screenshot for ${job.taskName || job.taskId}`}
                        onClick={() =>
                          setViewer({
                            src: api.downloadUrl(failure.screenshotPath!, current?.workspaceId),
                            alt: `Failure screenshot for ${job.taskName || job.taskId}`,
                          })
                        }
                        style={{
                          display: "block",
                          width: "100%",
                          marginTop: 10,
                          padding: 0,
                          border: "1px solid var(--line)",
                          borderRadius: 10,
                          overflow: "hidden",
                          background: "#000",
                          cursor: "zoom-in",
                        }}
                      >
                        <img
                          src={api.downloadUrl(failure.screenshotPath, current?.workspaceId)}
                          alt={`Failure screenshot for ${job.taskName || job.taskId}`}
                          loading="lazy"
                          style={{ display: "block", width: "100%" }}
                        />
                      </button>
                    ) : null}
                    {job.summary ? (
                      <p style={{ marginTop: 6, color: "var(--muted)", fontSize: 12 }}>
                        {job.summary}
                      </p>
                    ) : null}
                    {job.errorCode ? (
                      <p style={{ marginTop: 4, color: "var(--red)", fontSize: 11 }}>
                        Details: {job.errorCode}
                      </p>
                    ) : null}
                    {recoveryHref ? (
                      <Link
                        className="btn secondary sm"
                        to={recoveryHref}
                        style={{ marginTop: 10 }}
                      >
                        Open page to fix
                      </Link>
                    ) : null}
                    {!live && job.state !== "completed" ? (
                      <button
                        type="button"
                        className="btn ghost sm"
                        style={{ marginTop: 8, marginLeft: recoveryHref ? 8 : 0 }}
                        disabled={rerunningJob === job.jobId}
                        onClick={() =>
                          void rerunJob(job.jobId, job.taskId, job.taskName || job.taskId)
                        }
                      >
                        {rerunningJob === job.jobId ? (
                          <Loader2 size={13} className="spin" />
                        ) : (
                          <Play size={13} />
                        )}{" "}
                        {rerunningJob === job.jobId ? "Starting..." : "Run task again"}
                      </button>
                    ) : null}
                    {live ? (
                      <button
                        type="button"
                        className="btn secondary sm"
                        style={{ marginTop: 10 }}
                        disabled={stoppingJob === job.jobId}
                        onClick={() => void stopJob(job.jobId)}
                      >
                        {stoppingJob === job.jobId ? (
                          <Loader2 size={14} className="spin" />
                        ) : (
                          <Square size={13} />
                        )}{" "}
                        {stoppingJob === job.jobId ? "Stopping..." : "Stop"}
                      </button>
                    ) : null}
                  </div>
                );
              })
            )}
          </div>
        )}
      </section>
      {viewer ? (
        <ImageViewer src={viewer.src} alt={viewer.alt} onClose={() => setViewer(null)} />
      ) : null}
    </>
  );
}
