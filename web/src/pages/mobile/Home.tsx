import { useEffect, useState } from "react";
import {
  ArrowUpRight,
  CalendarClock,
  Cloud,
  FileText,
  MonitorSmartphone,
  Play,
  RefreshCw,
  ShieldCheck,
  Smartphone,
} from "lucide-react";
import { Link, useNavigate } from "react-router-dom";
import { api } from "../../lib/api";
import { ProfilePicker } from "../../components/ProfilePicker";
import { ago, countdown, formatCredits, dateTime } from "../../lib/format";
import type { AlertItem, CloudStatus } from "../../lib/types";
import { useSession } from "../../lib/session";
import { useLiveRefresh } from "../../lib/live";
import { useWorkspace } from "../../lib/workspace";

export function MobileHome() {
  const navigate = useNavigate();
  const { session } = useSession();
  const cloudEnabled = session.entitlement?.cloudEnabled === true;
  const { current } = useWorkspace();
  const [status, setStatus] = useState<CloudStatus | null>(null);
  const [alerts, setAlerts] = useState<AlertItem[]>([]);
  const [credits, setCredits] = useState<number | null>(null);
  const [loading, setLoading] = useState(true);
  const [picker, setPicker] = useState(false);
  const [profileId, setProfileId] = useState("");

  const load = async (quiet = false) => {
    if (!quiet) setLoading(true);
    const [cloud, feed, wallet] = await Promise.allSettled([
      api.cloudStatus(current?.workspaceId),
      api.alerts("current"),
      current?.orgId ? api.orgCredits(current.orgId) : Promise.resolve(null),
    ]);
    if (cloud.status === "fulfilled") setStatus(cloud.value);
    if (feed.status === "fulfilled") setAlerts(feed.value.alerts.slice(0, 3));
    if (wallet.status === "fulfilled") setCredits(wallet.value?.wallet.balanceCredits ?? null);
    if (cloud.status === "fulfilled") {
      setProfileId(
        (current) =>
          current ||
          cloud.value.machines[0]?.profileGroupId ||
          cloud.value.profiles?.[0]?.profileId ||
          "",
      );
    }
    setLoading(false);
  };

  useEffect(() => {
    void load();
  }, [current?.workspaceId]);
  useLiveRefresh(() => load(true));

  const machine = status?.machines[0];
  const next = [...(status?.schedules ?? [])]
    .filter((schedule) => schedule.state === "queued")
    .sort((a, b) => a.runAtMs - b.runAtMs)[0];

  if (loading) {
    return (
      <div className="list">
        <div className="skeleton" style={{ height: 160 }} />
        <div className="skeleton" style={{ height: 90 }} />
        <div className="skeleton" style={{ height: 90 }} />
      </div>
    );
  }

  return (
    <>
      <div style={{ display: "flex", alignItems: "end", justifyContent: "space-between", gap: 12 }}>
        <div>
          <p className="kicker">Keres Remote</p>
          <h1 className="mobile-title" style={{ marginTop: 6 }}>
            {new Date().getHours() < 12
              ? "Good morning"
              : new Date().getHours() < 18
                ? "Good afternoon"
                : "Good evening"}
          </h1>
          <p className="mobile-sub">Your cloud browser, schedules, and alerts in one place.</p>
        </div>
        <button className="btn ghost icon" onClick={() => void load()} aria-label="Refresh">
          <RefreshCw size={16} />
        </button>
      </div>

      <section className="mobile-section">
        {!cloudEnabled ? (
          <div className="mobile-card plan-locked-card">
            <div className="badge amber">Keres Cloud</div>
            <h2 style={{ marginTop: 10, fontSize: 16 }}>Unlock Keres Cloud with Plus or Pro</h2>
            <p>Run tasks and open a cloud browser on a workspace runner. Upgrade to unlock Cloud, credits and Always-On workspaces.</p>
            <Link className="btn primary sm" to="/mobile/settings" style={{ marginTop: 8, justifySelf: "start" }}>See plans</Link>
          </div>
        ) : status?.enabled && machine ? (
          <div className="hero-card">
            <p className="label">Cloud browser</p>
            <p className="big">
              {machine.state === "running" ? "Ready to connect" : "Your browser is ready"}
            </p>
            <p className="detail">
              {machine.region.toUpperCase()} -{" "}
              {machine.specs
                ? `${machine.specs.cpu} · ${machine.specs.memoryMb} MB RAM`
                : "Cloud machine"}{" "}
              - {credits !== null ? `${formatCredits(credits)} credits` : "Cloud credits"}
            </p>
            <div className="actions">
              <button className="btn light" onClick={() => setPicker(true)}>
                <MonitorSmartphone size={15} /> Open browser
              </button>
              <Link className="btn" to="/mobile/cloud?tab=files">
                <FileText size={15} /> Files
              </Link>
            </div>
          </div>
        ) : (
          <div className="mobile-card">
            <div className="badge amber">Cloud not enabled</div>
            <h2 style={{ marginTop: 10, fontSize: 16 }}>Turn on Keres Cloud from Desktop or CLI</h2>
            <p style={{ marginTop: 5, color: "var(--muted)", fontSize: 12.5, lineHeight: 1.55 }}>
              Keres Remote alerts work now. The cloud browser and schedules unlock when cloud is
              enabled on your account.
            </p>
            <div className="inline" style={{ marginTop: 12 }}>
              <Link className="btn primary sm" to="/mobile/schedules">
                <CalendarClock size={14} /> Schedules
              </Link>
              <Link className="btn ghost sm" to="/desktop">
                Desktop app
              </Link>
            </div>
          </div>
        )}
      </section>

      <section className="mobile-section">
        <div className="mobile-stats">
          <div className="stat-tile">
            <p className="label">Next run</p>
            <p className="value">{next ? countdown(next.runAtMs) : "Nothing queued"}</p>
            <p className="detail">
              {next
                ? `${next.taskName || "Scheduled task"} · ${dateTime(next.runAtMs)}`
                : "Create a schedule to get started"}
            </p>
          </div>
          <div className="stat-tile">
            <p className="label">Needs attention</p>
            <p className="value">{alerts.length}</p>
            <p className="detail">{alerts.length ? "From the current run" : "All clear"}</p>
          </div>
          <div className="stat-tile">
            <p className="label">Active work</p>
            <p className="value">
              {(status?.jobs ?? []).filter((job) =>
                ["queued", "claimed", "running"].includes(job.state),
              ).length || "Idle"}
            </p>
            <p className="detail">{machine ? `Machine ${machine.state}` : "No cloud machine"}</p>
          </div>
          <div className="stat-tile">
            <p className="label">Usage balance</p>
            <p className="value">{credits !== null ? `${formatCredits(credits)} credits` : "—"}</p>
            <p className="detail">{credits !== null ? "for cloud runs and managed AI" : "for cloud runs and managed AI"}</p>
          </div>
        </div>
      </section>

      <section className="mobile-section">
        <div className="mobile-section-head">
          <h2>Quick actions</h2>
        </div>
        <div className="quick-grid">
          <button className="quick" onClick={() => setPicker(true)}>
            <MonitorSmartphone size={18} />
            Browser
          </button>
          <Link className="quick" to="/mobile/schedules">
            <CalendarClock size={18} />
            Schedules
          </Link>
          <Link className="quick" to="/mobile/cloud?tab=files">
            <Cloud size={18} />
            Files
          </Link>
          <Link className="quick" to="/mobile/settings">
            <ShieldCheck size={18} />
            Security
          </Link>
        </div>
      </section>

      <section className="mobile-section">
        <div className="mobile-section-head">
          <h2>Needs attention</h2>
          <Link
            to="/mobile/alerts"
            style={{ color: "var(--brand-strong)", fontSize: 12, fontWeight: 700 }}
          >
            View all <ArrowUpRight size={12} style={{ display: "inline" }} />
          </Link>
        </div>
        {alerts.length === 0 ? (
          <div className="mobile-card">
            <div className="empty" style={{ padding: "18px 10px" }}>
              <div className="icon">
                <Play size={18} />
              </div>
              <h3>All clear</h3>
              <p>No schedule alerts from the current run.</p>
            </div>
          </div>
        ) : (
          <div className="list">
            {alerts.map((alert) => (
              <Link className={`alert-card ${alert.severity}`} key={alert.id} to="/mobile/alerts">
                <div className="top">
                  <div style={{ flex: 1 }}>
                    <div className="title">{alert.title}</div>
                    <div className="meta">
                      {alert.taskName || "Scheduled task"} - {ago(alert.createdAt)}
                    </div>
                  </div>
                  <span
                    className={`badge ${alert.severity === "error" || alert.severity === "critical" ? "red" : "amber"}`}
                  >
                    {alert.severity}
                  </span>
                </div>
                <div className="body">{alert.body}</div>
              </Link>
            ))}
          </div>
        )}
      </section>

      <section className="mobile-section">
        <div className="mobile-card">
          <div className="inline">
            <Smartphone size={18} color="var(--brand-strong)" />
            <strong style={{ fontSize: 13 }}>Install Keres Remote</strong>
          </div>
          <p style={{ marginTop: 6, color: "var(--muted)", fontSize: 12, lineHeight: 1.55 }}>
            Add Keres to your home screen for full-screen browsing and background alerts. On iPhone,
            use Share - Add to Home Screen.
          </p>
          <p style={{ marginTop: 8, color: "var(--faint)", fontSize: 11 }}>
            Signed in as {session.displayLabel} -{" "}
            {session.entitlement?.plan === "pro"
              ? "Pro"
              : session.entitlement?.plan === "plus"
                ? "Plus"
                : "Free"}
          </p>
        </div>
      </section>
      {picker && machine ? (
        <ProfilePicker
          profiles={status?.profiles ?? []}
          selected={profileId}
          fallbackProfileId={machine.profileGroupId}
          onSelect={setProfileId}
          onClose={() => setPicker(false)}
          onOpen={() => {
            setPicker(false);
            navigate(
              `/mobile/session?machine=${encodeURIComponent(machine.machineId)}&profile=${encodeURIComponent(profileId || machine.profileGroupId)}`,
            );
          }}
        />
      ) : null}
    </>
  );
}



