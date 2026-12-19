import { useEffect, useState } from "react";
import { CalendarClock, Cloud, Loader2, Play, RefreshCw, Square } from "lucide-react";
import { Link } from "react-router-dom";

import { api } from "../../lib/api";
import { dateTime, minutes } from "../../lib/format";
import { useSession } from "../../lib/session";
import { useWorkspace } from "../../lib/workspace";
import type { CloudStatus, CloudTask } from "../../lib/types";

type Tab = "tasks" | "schedules" | "runs";

export function MobileWork() {
  const { session } = useSession();
  const { current } = useWorkspace();
  const cloudEnabled = session.entitlement?.cloudEnabled === true;
  const [tab, setTab] = useState<Tab>("tasks");
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [tasks, setTasks] = useState<CloudTask[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState("");
  const [stoppingJob, setStoppingJob] = useState("");
  const [actionError, setActionError] = useState("");

  const load = async () => {
    if (!cloudEnabled) {
      setLoading(false);
      return;
    }
    setLoading(true);
    const [cloud, catalog] = await Promise.allSettled([api.cloudStatus(current?.workspaceId), api.tasks()]);
    if (cloud.status === "fulfilled") setStatus(cloud.value);
    if (catalog.status === "fulfilled") setTasks(catalog.value.tasks);
    setLoading(false);
  };

  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [current?.workspaceId, cloudEnabled]);

  const hasLiveRun = (status?.jobs ?? []).some((job) =>
    ["queued", "claimed", "running", "waking"].includes(job.state),
  );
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

  const run = async (task: CloudTask) => {
    setBusy(task.taskId);
    setActionError("");
    try {
      await api.runNow(task.taskId, task.taskName, task.profileGroupId);
      await load();
      setTab("runs");
    } catch (err) {
      setActionError(err instanceof Error ? err.message : "Could not start the task.");
    } finally {
      setBusy("");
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

  if (!cloudEnabled) {
    return (
      <>
        <div>
          <p className="kicker">Work</p>
          <h1 className="mobile-title" style={{ marginTop: 5 }}>Tasks &amp; schedules</h1>
          <p className="mobile-sub">Cloud tasks, schedules and runs live here.</p>
        </div>
        <section className="mobile-section">
          <div className="mobile-card plan-locked-card">
            <h3>Cloud work is part of Plus and Pro</h3>
            <p>Upgrade to run tasks in Cloud, create schedules and see run history from this device.</p>
            <Link className="btn primary sm" to="/mobile/settings" style={{ marginTop: 8, justifySelf: "start" }}>See plans</Link>
          </div>
        </section>
      </>
    );
  }

  return (
    <>
      <div className="inline" style={{ justifyContent: "space-between" }}>
        <div>
          <p className="kicker">Work</p>
          <h1 className="mobile-title" style={{ marginTop: 5 }}>Tasks & schedules</h1>
          <p className="mobile-sub">{current?.name ?? "Default workspace"} · Cloud work in one place.</p>
        </div>
        <button className="btn ghost icon" onClick={() => void load()} aria-label="Refresh work">
          <RefreshCw size={16} />
        </button>
      </div>

      <div className="seg" style={{ marginTop: 16, gridTemplateColumns: "1fr 1fr 1fr" }}>
        {(["tasks", "schedules", "runs"] as Tab[]).map((value) => (
          <button key={value} className={tab === value ? "active" : ""} onClick={() => setTab(value)}>
            {value === "tasks" ? "Tasks" : value === "schedules" ? "Schedules" : "Runs"}
          </button>
        ))}
      </div>

      <section className="mobile-section">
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
                <div className="icon"><Cloud size={20} /></div>
                <h3>No tasks in Cloud yet</h3>
                <p>On your computer, choose a task and select "Run in Cloud". It appears here automatically.</p>
                <Link className="btn secondary sm" to="/mobile/schedules">Open schedules</Link>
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
                  <button className="btn primary sm" style={{ marginTop: 12 }} disabled={busy === task.taskId} onClick={() => void run(task)}>
                    {busy === task.taskId ? <Loader2 size={14} className="spin" /> : <Play size={14} />} Run now
                  </button>
                </div>
              ))}
            </div>
          )
        ) : tab === "schedules" ? (
          <div className="list">
            {(status?.schedules ?? []).length === 0 ? (
              <div className="mobile-card">
                <div className="empty">
                  <div className="icon"><CalendarClock size={20} /></div>
                  <h3>No schedules</h3>
                  <p>Create a schedule from Desktop or the Schedules page.</p>
                  <Link className="btn secondary sm" to="/mobile/schedules">Create schedule</Link>
                </div>
              </div>
            ) : (
              (status?.schedules ?? []).map((schedule) => (
                <div key={schedule.scheduleId} className="mobile-card">
                  <div className="inline" style={{ justifyContent: "space-between" }}>
                    <p className="badge blue">{schedule.state}</p>
                    <span className="badge">{schedule.timezone}</span>
                  </div>
                  <h2 style={{ marginTop: 8, fontSize: 15 }}>{schedule.taskName || schedule.taskId}</h2>
                  <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12 }}>
                    {schedule.scheduleLabel} · next {dateTime(schedule.runAtMs)}
                  </p>
                  <Link className="btn ghost sm" style={{ marginTop: 10 }} to="/mobile/schedules">Manage</Link>
                </div>
              ))
            )}
          </div>
        ) : (
          <div className="list">
            {(status?.jobs ?? []).length === 0 ? (
              <div className="mobile-card">
                <div className="empty">
                  <div className="icon"><Cloud size={20} /></div>
                  <h3>No cloud runs yet</h3>
                  <p>Run a task and its live status appears here.</p>
                </div>
              </div>
            ) : (
              (status?.jobs ?? []).map((job) => (
                <div key={job.jobId} className="mobile-card">
                  <div className="inline" style={{ justifyContent: "space-between" }}>
                    <p className="badge">{job.state}</p>
                    <span className="badge">{minutes(Math.max(0, Math.round(((job.finishedAtMs ?? Date.now()) - job.createdAtMs) / 60000)))}</span>
                  </div>
                  <h2 style={{ marginTop: 8, fontSize: 15 }}>{job.taskName || job.taskId}</h2>
                  <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12 }}>
                    {dateTime(job.createdAtMs)}
                    {["queued", "claimed", "running", "waking"].includes(job.state) ? " · Live" : ""}
                  </p>
                  {["queued", "claimed", "running", "waking"].includes(job.state) && job.progressPhase ? (
                    <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 11 }}>
                      Progress: {job.progressPhase.replace(/_/g, " ")}
                    </p>
                  ) : null}
                  {job.summary ? <p style={{ marginTop: 6, color: "var(--muted)", fontSize: 12 }}>{job.summary}</p> : null}
                  {job.errorCode ? (
                    <p style={{ marginTop: 4, color: "var(--red)", fontSize: 11 }}>Details: {job.errorCode}</p>
                  ) : null}
                  {["queued", "claimed", "running", "waking"].includes(job.state) ? (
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
              ))
            )}
          </div>
        )}
      </section>
    </>
  );
}
