import { useEffect, useMemo, useState } from "react";
import {
  CalendarClock,
  Check,
  Loader2,
  Plus,
  Clock,
  Pause,
  Play,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { Link, useParams } from "react-router-dom";
import { api } from "../../lib/api";
import { countdown, dateTime, dayName } from "../../lib/format";
import { useLiveRefresh } from "../../lib/live";
import { useSession } from "../../lib/session";
import { useWorkspace } from "../../lib/workspace";
import type { CloudJob, CloudSchedule, CloudStatus, CloudTask } from "../../lib/types";

const DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DEVICE_TIMEZONE = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";

function atTime(day: Date, time: string): Date {
  const [hour, minute] = time.split(":").map(Number);
  const next = new Date(day);
  next.setHours(hour || 0, minute || 0, 0, 0);
  return next;
}

function nextRun(
  recurrence: string,
  time: string,
  days: number[],
  onceAt: string,
  intervalHours: number,
  dayOfMonth: number,
): { at: number; periodMs: number } {
  const now = new Date();
  if (recurrence === "once") {
    return { at: onceAt ? new Date(onceAt).getTime() : Date.now() + 3600_000, periodMs: 0 };
  }
  if (recurrence === "interval") {
    return {
      at: Date.now() + Math.max(1, intervalHours) * 3600_000,
      periodMs: Math.max(1, intervalHours) * 3600_000,
    };
  }
  if (recurrence === "monthly") {
    const candidate = new Date(
      now.getFullYear(),
      now.getMonth(),
      Math.min(dayOfMonth, 28),
      Number(time.split(":")[0]),
      Number(time.split(":")[1]),
    );
    if (candidate.getTime() <= now.getTime()) candidate.setMonth(candidate.getMonth() + 1);
    return { at: candidate.getTime(), periodMs: 30 * 86_400_000 };
  }
  if (recurrence === "weekly") {
    for (let offset = 0; offset < 8; offset += 1) {
      const candidate = atTime(new Date(now.getTime() + offset * 86_400_000), time);
      if (candidate.getTime() <= now.getTime()) continue;
      const weekday = (candidate.getDay() + 6) % 7;
      if (days.includes(weekday)) return { at: candidate.getTime(), periodMs: 7 * 86_400_000 };
    }
    return { at: now.getTime() + 7 * 86_400_000, periodMs: 7 * 86_400_000 };
  }
  let candidate = atTime(now, time);
  if (candidate.getTime() <= now.getTime()) candidate = new Date(candidate.getTime() + 86_400_000);
  return { at: candidate.getTime(), periodMs: 86_400_000 };
}

function scheduleLabel(
  recurrence: string,
  time: string,
  days: number[],
  intervalHours: number,
  dayOfMonth: number,
): string {
  if (recurrence === "daily") return `Every day at ${time}`;
  if (recurrence === "weekly")
    return `Every ${days.map((day) => dayName(day)).join(", ")} at ${time}`;
  if (recurrence === "monthly") return `Every month on day ${dayOfMonth} at ${time}`;
  if (recurrence === "once") return "Once";
  return `Every ${intervalHours} hour${intervalHours === 1 ? "" : "s"}`;
}

export function MobileSchedules() {
  const { scheduleId } = useParams();
  const { session } = useSession();
  const cloudEnabled = session.entitlement?.cloudEnabled === true;
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [tasks, setTasks] = useState<CloudTask[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [taskError, setTaskError] = useState("");
  const [clearing, setClearing] = useState(false);
  const [editing, setEditing] = useState<CloudSchedule | null>(null);
  const [creating, setCreating] = useState(false);

  const load = async (quiet = false) => {
    if (!cloudEnabled) {
      setLoading(false);
      return;
    }
    if (!quiet) setLoading(true);
    setError("");
    const [cloud, catalog] = await Promise.allSettled([api.cloudStatus(), api.tasks()]);
    if (cloud.status === "fulfilled") setStatus(cloud.value);
    else
      setError(cloud.reason instanceof Error ? cloud.reason.message : "Could not load schedules.");
    if (catalog.status === "fulfilled") {
      setTasks(catalog.value.tasks);
      setTaskError("");
    } else {
      setTaskError(
        catalog.reason instanceof Error ? catalog.reason.message : "Could not load cloud tasks.",
      );
    }
    setLoading(false);
  };

  useEffect(() => {
    void load();
  }, [cloudEnabled]);
  useLiveRefresh(() => load(true));

  const machine = status?.machines[0];
  const schedules = status?.schedules ?? [];
  const visibleSchedules = scheduleId
    ? schedules.filter((schedule) => schedule.scheduleId === scheduleId)
    : schedules;
  const recentJobs = [...(status?.jobs ?? [])]
    .filter((job) => !["queued", "claimed", "running", "waking"].includes(job.state))
    .sort((a, b) => (b.finishedAtMs ?? b.createdAtMs) - (a.finishedAtMs ?? a.createdAtMs))
    .slice(0, 8);
  const activeJobs = (status?.jobs ?? []).filter((job) =>
    ["queued", "claimed", "running", "waking"].includes(job.state),
  );
  const openForm = creating || editing !== null;
  const clearRuns = async () => {
    if (!window.confirm("Clear recent run history? Active runs are not deleted.")) return;
    setClearing(true);
    try {
      await api.clearJobs();
      await load(true);
    } finally {
      setClearing(false);
    }
  };

  if (!cloudEnabled) {
    return (
      <>
        <div>
          <p className="kicker">Schedules</p>
          <h1 className="mobile-title" style={{ marginTop: 5 }}>Cloud schedules</h1>
          <p className="mobile-sub">Create and manage scheduled cloud work.</p>
        </div>
        <section className="mobile-section">
          <div className="mobile-card plan-locked-card">
            <h3>Cloud schedules are part of Plus and Pro</h3>
            <p>Upgrade to schedule tasks, receive alerts and manage cloud runs from this device.</p>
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
          <p className="kicker">Schedules</p>
          <h1 className="mobile-title" style={{ marginTop: 5 }}>
            Every run, in reach
          </h1>
          <p className="mobile-sub">Pause, run now, or edit. Alerts follow the current run.</p>
        </div>
        <button
          className="btn ghost icon"
          onClick={() => void load()}
          aria-label="Refresh schedules"
        >
          <RefreshCw size={16} />
        </button>
      </div>

      {error ? <p style={{ color: "var(--red)", fontSize: 12, marginTop: 12 }}>{error}</p> : null}
      {taskError ? (
        <div className="inline" style={{ marginTop: 10 }}>
          <span className="badge amber">Could not load cloud tasks: {taskError}</span>
          <button className="btn ghost sm" onClick={() => void load()} type="button">
            Retry
          </button>
        </div>
      ) : null}

      <div className="inline" style={{ marginTop: 16 }}>
        <button
          className="btn primary sm"
          disabled={!machine || tasks.length === 0}
          onClick={() => {
            setEditing(null);
            setCreating(true);
          }}
        >
          <Plus size={14} /> New schedule
        </button>
        {!machine ? <span className="badge amber">Enable cloud first</span> : null}
        {machine && tasks.length === 0 ? (
          <span className="badge amber">Move a task or recording to cloud from Desktop</span>
        ) : null}
      </div>

      {openForm && machine ? (
        <ScheduleForm
          tasks={tasks}
          machineId={machine.machineId}
          profileGroupId={machine.profileGroupId}
          initial={editing}
          onClose={() => {
            setCreating(false);
            setEditing(null);
          }}
          onSaved={() => {
            setCreating(false);
            setEditing(null);
            void load();
          }}
        />
      ) : null}

      {activeJobs.length > 0 ? (
        <section className="mobile-section">
          <div className="mobile-section-head">
            <h2>Cloud queue</h2>
            <span className="badge">{activeJobs.length}</span>
          </div>
          <div className="list">
            {activeJobs.map((job) => (
              <div className="mobile-card" key={job.jobId}>
                <div className="inline" style={{ justifyContent: "space-between" }}>
                  <strong style={{ fontSize: 13 }}>{job.taskName || job.taskId}</strong>
                  <span className="badge blue">{job.state}</span>
                </div>
                <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 11.5 }}>
                  {job.scheduleLabel || "Cloud run"} - {dateTime(job.createdAtMs)}
                </p>
              </div>
            ))}
          </div>
        </section>
      ) : null}

      <section className="mobile-section">
        {loading ? (
          <div className="list">
            <div className="skeleton" style={{ height: 92 }} />
            <div className="skeleton" style={{ height: 92 }} />
          </div>
        ) : visibleSchedules.length === 0 ? (
          <div className="mobile-card">
            <div className="empty">
              <div className="icon">
                <CalendarClock size={20} />
              </div>
              <h3>No cloud schedules</h3>
              <p>
                Create and sync schedules from Keres Desktop. They appear here automatically and
                stay editable from this device.
              </p>
            </div>
          </div>
        ) : (
          <div className="list">
            {visibleSchedules.map((schedule) => (
              <ScheduleCard
                key={schedule.scheduleId}
                schedule={schedule}
                lastRun={recentJobs.find((job) => job.taskId === schedule.taskId)}
                busy={false}
                onEdit={() => {
                  setCreating(false);
                  setEditing(schedule);
                }}
                onChanged={() => void load()}
              />
            ))}
          </div>
        )}
      </section>

      {recentJobs.length > 0 ? (
        <section className="mobile-section">
          <div className="mobile-section-head">
            <h2>Recent runs</h2>
            <button
              className="btn ghost sm"
              type="button"
              disabled={clearing}
              onClick={() => void clearRuns()}
            >
              {clearing ? "Clearing..." : "Clear"}
            </button>
            <span className="badge">{recentJobs.length}</span>
          </div>
          <div className="list">
            {recentJobs.map((job) => (
              <div className="mobile-card" key={job.jobId}>
                <div className="inline" style={{ justifyContent: "space-between" }}>
                  <strong style={{ fontSize: 13 }}>{job.taskName || job.taskId}</strong>
                  <span
                    className={`badge ${job.state === "completed" ? "green" : job.state === "failed" ? "red" : ""}`}
                  >
                    {job.state}
                  </span>
                </div>
                <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 11.5 }}>
                  {job.scheduleLabel || "Cloud run"} ·{" "}
                  {dateTime(job.finishedAtMs ?? job.createdAtMs)}
                  {job.finishedAtMs && job.startedAtMs
                    ? ` · ${formatDuration(job.startedAtMs, job.finishedAtMs)}`
                    : ""}
                </p>
                {job.summary ? <p className="muted small">{job.summary}</p> : null}
              </div>
            ))}
          </div>
        </section>
      ) : null}
    </>
  );
}

function formatDuration(startedAtMs: number, finishedAtMs: number): string {
  const seconds = Math.max(0, Math.round((finishedAtMs - startedAtMs) / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes}m ${seconds % 60}s`;
}

function ScheduleCard({
  schedule,
  lastRun,
  onEdit,
  onChanged,
}: {
  schedule: CloudSchedule;
  lastRun?: CloudJob;
  busy: boolean;
  onEdit: () => void;
  onChanged: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const policyEvents = schedule.alertPolicy?.events ?? [
    "failed",
    "missed",
    "needs_login",
    "recovered",
  ];
  const remote = (schedule.alertPolicy?.destinations ?? []).includes("keres_remote");
  const run = async (action: "pause" | "resume" | "run" | "delete") => {
    setBusy(true);
    try {
      if (action === "pause") await api.scheduleAction(schedule.scheduleId, "pause");
      else if (action === "resume") {
        await api.scheduleAction(schedule.scheduleId, "resume");
        await api.runNow(schedule.taskId, schedule.taskName, schedule.profileGroupId);
      } else if (action === "run")
        await api.runNow(schedule.taskId, schedule.taskName, schedule.profileGroupId);
      else {
        if (!window.confirm(`Delete the schedule for ${schedule.taskName || "this task"}?`)) return;
        await api.deleteSchedule(schedule.scheduleId);
      }
      onChanged();
    } finally {
      setBusy(false);
    }
  };
  const paused = schedule.state === "paused";
  const differentTimezone = schedule.timezone !== DEVICE_TIMEZONE;
  return (
    <div className="mobile-card">
      <div className="inline" style={{ justifyContent: "space-between" }}>
        <div className={`badge ${paused ? "" : "green"}`}>
          <span className={`status-dot ${paused ? "" : "on"}`} /> {paused ? "Paused" : "Active"}
        </div>
        {differentTimezone ? (
          <span className="badge">
            <Clock size={11} /> {schedule.timezone.split("/").pop()}
          </span>
        ) : null}
      </div>
      <h2 style={{ marginTop: 10, fontSize: 15.5 }}>{schedule.taskName || "Scheduled task"}</h2>
      <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 12.5 }}>
        {schedule.scheduleLabel || schedule.recurrence}
      </p>
      {differentTimezone ? (
        <p style={{ marginTop: 4, color: "var(--muted)", fontSize: 11.5 }}>
          {schedule.scheduleLabel} in {schedule.timezone} · {dateTime(schedule.runAtMs)} your time
        </p>
      ) : null}
      <p style={{ marginTop: 6, color: "var(--muted)", fontSize: 11.5 }}>
        {lastRun
          ? `Last run ${lastRun.state} · ${dateTime(lastRun.finishedAtMs ?? lastRun.createdAtMs)}`
          : "No completed run is visible yet"}
      </p>
      {schedule.state === "queued" ? (
        <p style={{ marginTop: 5, color: "var(--brand-strong)", fontSize: 12, fontWeight: 650 }}>
          Next {countdown(schedule.runAtMs)} - {dateTime(schedule.runAtMs)}
        </p>
      ) : null}
      <div className="inline" style={{ marginTop: 12 }}>
        <span className="badge blue">Keres Remote {remote ? "on" : "off"}</span>
        <span className="badge">
          {policyEvents.includes("failed") ? "Failures" : "No failure alerts"}
        </span>
        <span className="badge">
          {policyEvents.includes("missed") ? "Missed" : "No missed alerts"}
        </span>
        <span className="badge">
          {policyEvents.includes("completed") ? "Success alerts" : "Success alerts off"}
        </span>
      </div>
      <div className="inline" style={{ marginTop: 12 }}>
        <button
          className="btn ghost sm"
          disabled={busy}
          onClick={() => void run(paused ? "resume" : "pause")}
        >
          {paused ? <Play size={13} /> : <Pause size={13} />} {paused ? "Start schedule" : "Pause"}
        </button>
        <button className="btn ghost sm" disabled={busy} onClick={() => void run("run")}>
          <Play size={13} /> Run now
        </button>
        <button className="btn ghost sm" disabled={busy} onClick={onEdit}>
          <CalendarClock size={13} /> Edit
        </button>
        <button className="btn danger sm" disabled={busy} onClick={() => void run("delete")}>
          <Trash2 size={13} />
        </button>
      </div>
    </div>
  );
}

function ScheduleForm({
  tasks,
  profileGroupId,
  initial,
  onClose,
  onSaved,
}: {
  tasks: CloudTask[];
  machineId: string;
  profileGroupId: string;
  initial: CloudSchedule | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { current } = useWorkspace();
  const [taskId, setTaskId] = useState(initial?.taskId ?? tasks[0]?.taskId ?? "");
  const [recurrence, setRecurrence] = useState(
    initial?.recurrence === "weekly" ? "weekly" : "daily",
  );
  const [time, setTime] = useState("09:00");
  const [days, setDays] = useState<number[]>([0, 1, 2, 3, 4]);
  const [intervalHours, setIntervalHours] = useState(2);
  const [dayOfMonth, setDayOfMonth] = useState(1);
  const [onceAt, setOnceAt] = useState("");
  const [autoArchive] = useState<"next_run" | "until_resolved">(
    initial?.alertPolicy?.autoArchive ?? "next_run",
  );
  const [alertEvents, setAlertEvents] = useState<string[]>(
    initial?.alertPolicy?.events ?? [
      "completed",
      "recovered",
      "failed",
      "missed",
      "needs_login",
      "needs_unlock",
    ],
  );
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const fallbackTask: CloudTask | undefined = initial
    ? {
        taskId: initial.taskId,
        taskName: initial.taskName,
        profileGroupId: initial.profileGroupId,
        updatedAt: "",
      }
    : tasks[0];
  const task = tasks.find((item) => item.taskId === taskId) ?? fallbackTask;
  const formTasks =
    initial && !tasks.some((item) => item.taskId === initial.taskId) && fallbackTask
      ? [fallbackTask, ...tasks]
      : tasks;
  const tz = useMemo(() => Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC", []);
  const [timezone, setTimezone] = useState(initial?.timezone ?? tz);
  const grouped = task?.profileGroupId || profileGroupId;

  const toggleDay = (day: number) =>
    setDays((current) =>
      current.includes(day)
        ? current.filter((value) => value !== day)
        : [...current, day].sort((a, b) => a - b),
    );
  const save = async () => {
    if (!task) return;
    if (recurrence === "weekly" && days.length === 0) {
      setError("Choose at least one day.");
      return;
    }
    if (recurrence === "once" && !onceAt) {
      setError("Choose a date and time.");
      return;
    }
    setSaving(true);
    setError("");
    const next = nextRun(recurrence, time, days, onceAt, intervalHours, dayOfMonth);
    const [hour, minute] = time.split(":").map(Number);
    const definition =
      recurrence === "once"
        ? { kind: "once", timezone, runAtMs: next.at }
        : recurrence === "weekly"
          ? { kind: "weekly", timezone, hour, minute, daysOfWeek: days }
          : recurrence === "monthly"
            ? { kind: "monthly", timezone, hour, minute, dayOfMonth }
            : recurrence === "interval"
              ? { kind: "interval", timezone, intervalMs: next.periodMs, anchorMs: next.at }
              : { kind: "daily", timezone, hour, minute };
    try {
      await api.syncSchedule({
        workspaceId: current?.workspaceId ?? "",
        taskId: task.taskId,
        taskName: task.taskName,
        scheduleLabel: scheduleLabel(recurrence, time, days, intervalHours, dayOfMonth),
        profileGroupId: grouped,
        recurrence,
        periodMs: next.periodMs,
        runAtMs: next.at,
        timezone,
        missedPolicy: "skip",
        definition,
        alertPolicy: {
          events: alertEvents,
          destinations: ["keres_remote"],
          autoArchive,
        },
      });
      onSaved();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not save the schedule.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <section className="mobile-card" style={{ marginTop: 14, borderColor: "var(--brand)" }}>
      <div className="inline" style={{ justifyContent: "space-between" }}>
        <div>
          <p className="kicker">Alerts & schedule</p>
          <h2
            style={{
              marginTop: 4,
              fontFamily: "var(--display)",
              fontSize: 20,
              letterSpacing: "-0.04em",
            }}
          >
            {initial ? "Edit schedule" : "New schedule"}
          </h2>
        </div>
        <button className="btn ghost icon" onClick={onClose} aria-label="Close">
          <X size={16} />
        </button>
      </div>

      <div className="form" style={{ marginTop: 16 }}>
        <div className="field">
          <label>Task</label>
          <select
            className="select"
            value={taskId}
            onChange={(event) => setTaskId(event.target.value)}
          >
            {formTasks.map((item) => (
              <option key={item.taskId} value={item.taskId}>
                {item.taskName || item.taskId}
              </option>
            ))}
          </select>
        </div>

        <div className="field">
          <label>Repeat</label>
          <div className="seg" style={{ gridTemplateColumns: "repeat(4, 1fr)" }}>
            {[
              ["daily", "Daily"],
              ["weekly", "Weekly"],
              ["once", "Once"],
              ["monthly", "Monthly"],
              ["interval", "Interval"],
            ].map(([value, label]) => (
              <button
                key={value}
                type="button"
                className={recurrence === value ? "active" : ""}
                onClick={() => setRecurrence(value)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        {recurrence === "monthly" ? (
          <div className="field">
            <label>Day of month</label>
            <input
              className="input"
              type="number"
              min={1}
              max={31}
              value={dayOfMonth}
              onChange={(event) => setDayOfMonth(Number(event.target.value))}
            />
          </div>
        ) : null}
        {recurrence === "once" ? (
          <div className="field">
            <label>Date and time</label>
            <input
              className="input"
              type="datetime-local"
              value={onceAt}
              onChange={(event) => setOnceAt(event.target.value)}
            />
          </div>
        ) : recurrence === "interval" ? (
          <div className="field">
            <label>Every how many hours?</label>
            <input
              className="input"
              type="number"
              min={1}
              max={168}
              value={intervalHours}
              onChange={(event) => setIntervalHours(Number(event.target.value))}
            />
          </div>
        ) : (
          <div className="field">
            <label>Time</label>
            <input
              className="input"
              type="time"
              value={time}
              onChange={(event) => setTime(event.target.value)}
            />
          </div>
        )}

        {recurrence === "weekly" ? (
          <div className="field">
            <label>Days</label>
            <div className="inline">
              {DAYS.map((day, index) => (
                <button
                  key={day}
                  type="button"
                  className={`btn sm ${days.includes(index) ? "soft" : "ghost"}`}
                  onClick={() => toggleDay(index)}
                >
                  {day}
                </button>
              ))}
            </div>
          </div>
        ) : null}

        {initial && initial.timezone !== tz ? (
          <div className="field">
            <label>Timezone</label>
            <div className="notice">
              This schedule uses {initial.timezone}. The server resolves daylight saving.{" "}
              <button type="button" className="btn ghost sm" onClick={() => setTimezone(tz)}>
                Use my timezone ({tz})
              </button>
            </div>
          </div>
        ) : null}
        <div className="field">
          <label>Alerts</label>
          <div className="mobile-card" style={{ padding: 12 }}>
            <p style={{ fontSize: 12, fontWeight: 700 }}>Keres Remote alerts on</p>
            <p style={{ marginTop: 3, color: "var(--muted)", fontSize: 11.5 }}>
              Push and in-app alerts are sent for the events you keep selected.
            </p>
            <div style={{ display: "grid", gap: 7, marginTop: 10 }}>
              {[
                { key: "success", label: "Success", events: ["completed", "recovered"] },
                {
                  key: "failure",
                  label: "Failure",
                  events: ["failed", "needs_login", "needs_unlock"],
                },
                { key: "missed", label: "Missed run", events: ["missed"] },
              ].map((group) => {
                const checked = group.events.some((event) => alertEvents.includes(event));
                return (
                  <label
                    key={group.key}
                    style={{ display: "flex", alignItems: "center", gap: 8, fontSize: 12 }}
                  >
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={(event) =>
                        setAlertEvents((current) => {
                          const without = current.filter((item) => !group.events.includes(item));
                          return event.target.checked ? [...without, ...group.events] : without;
                        })
                      }
                    />
                    {group.label}
                  </label>
                );
              })}
            </div>
            <p style={{ marginTop: 8, color: "var(--muted)", fontSize: 11 }}>
              Failure alerts also include website login and profile-unlock problems.
            </p>
          </div>
        </div>

        {error ? <p style={{ color: "var(--red)", fontSize: 12 }}>{error}</p> : null}
        <div className="inline">
          <button className="btn primary" onClick={() => void save()} disabled={saving || !task}>
            {saving ? <Loader2 className="spin" size={15} /> : <Check size={15} />}{" "}
            {initial ? "Save schedule" : "Create schedule"}
          </button>
          <button className="btn ghost" onClick={onClose}>
            Cancel
          </button>
        </div>
      </div>
    </section>
  );
}
