import { useEffect, useMemo, useState } from "react";
import { Bell, Check, CheckCheck, ExternalLink, RefreshCw, ShieldAlert, X } from "lucide-react";
import { api } from "../../lib/api";
import { ago } from "../../lib/format";
import { useLiveRefresh } from "../../lib/live";
import type { AlertItem, ApprovalItem, BroadcastItem } from "../../lib/types";

type Feed =
  | { type: "alert"; at: number; alert: AlertItem }
  | { type: "admin"; at: number; item: BroadcastItem };

function alertTone(severity: string): string {
  if (severity === "success") return "success";
  if (severity === "warning") return "warning";
  if (severity === "critical" || severity === "error") return "error";
  return "";
}

export function MobileAlerts() {
  const [view, setView] = useState<"current" | "past">("current");
  const [alerts, setAlerts] = useState<AlertItem[]>([]);
  const [approvals, setApprovals] = useState<ApprovalItem[]>([]);
  const [broadcasts, setBroadcasts] = useState<BroadcastItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState("");
  const [clearing, setClearing] = useState(false);
  const [filter, setFilter] = useState<"all" | "unread" | "admin" | "errors">("all");
  const [pop, setPop] = useState<BroadcastItem | null>(null);

  const load = async (nextView = view, quiet = false) => {
    if (!quiet) setLoading(true);
    try {
      const result = await api.alerts(nextView);
      setAlerts(result.alerts);
      setBroadcasts(result.broadcasts);
      if (nextView === "current") {
        const pending = await api.approvals().catch(() => ({ approvals: [] }));
        setApprovals(pending.approvals ?? []);
      } else {
        setApprovals([]);
      }
      if (nextView === "current") {
        const high = result.broadcasts.find((item) => item.priority === "high" && !item.read);
        if (high && localStorage.getItem(`keres.alert.dismissed.${high.id}`) !== "1") setPop(high);
      }
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load(view);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view]);
  useLiveRefresh(() => load(view, true));

  const feed = useMemo<Feed[]>(() => {
    const items: Feed[] = [
      ...alerts.map((alert) => ({
        type: "alert" as const,
        at: Date.parse(alert.createdAt),
        alert,
      })),
      ...broadcasts.map((item) => ({ type: "admin" as const, at: item.createdAtMs, item })),
    ];
    const filtered = items.filter((entry) => {
      if (filter === "admin") return entry.type === "admin";
      if (filter === "errors")
        return entry.type === "alert" && ["error", "critical"].includes(entry.alert.severity);
      if (filter === "unread")
        return entry.type === "admin" ? !entry.item.read : entry.alert.state === "open";
      return true;
    });
    return filtered.sort((a, b) => b.at - a.at);
  }, [alerts, broadcasts, filter]);

  const unread =
    broadcasts.filter((item) => !item.read).length +
    alerts.filter((alert) => alert.state === "open").length;

  const clearPast = async () => {
    if (!window.confirm("Clear past alert history? Current attention items are not deleted."))
      return;
    setClearing(true);
    try {
      await api.clearPastAlerts();
      await load("past");
    } finally {
      setClearing(false);
    }
  };
  const acknowledge = async (id: string) => {
    setBusy(id);
    try {
      await api.acknowledgeAlert(id);
      window.dispatchEvent(new Event("keres:alerts-changed"));
      setAlerts((items) =>
        items.map((item) => (item.id === id ? { ...item, state: "acknowledged" as const } : item)),
      );
    } finally {
      setBusy("");
    }
  };

  const resolve = async (id: string) => {
    setBusy(id);
    try {
      await api.resolveAlert(id);
      window.dispatchEvent(new Event("keres:alerts-changed"));
      setAlerts((items) => (view === "current" ? items.filter((item) => item.id !== id) : items));
    } finally {
      setBusy("");
    }
  };

  const decideApproval = async (id: string, decision: "approved" | "denied") => {
    setBusy(`approval-${id}`);
    try {
      await api.decideApproval(id, decision);
      setApprovals((items) => items.filter((item) => item.id !== id));
    } finally {
      setBusy("");
    }
  };

  const readAdmin = async (id: string) => {
    await api.readBroadcast(id).catch(() => undefined);
    window.dispatchEvent(new Event("keres:alerts-changed"));
    setBroadcasts((items) =>
      items.map((item) => (item.id === id ? { ...item, read: true } : item)),
    );
  };

  return (
    <>
      <div className="inline" style={{ justifyContent: "space-between" }}>
        <div>
          <p className="kicker">Alerts</p>
          <h1 className="mobile-title" style={{ marginTop: 5 }}>
            Needs attention
          </h1>
          <p className="mobile-sub">Alerts follow the current run. Old runs stay in history.</p>
        </div>
        <div className="inline">
          {view === "past" && alerts.length > 0 ? (
            <button className="btn ghost sm" disabled={clearing} onClick={() => void clearPast()}>
              {clearing ? "Clearing..." : "Clear past"}
            </button>
          ) : null}
          <button
            className="btn ghost icon"
            onClick={() => void load(view)}
            aria-label="Refresh alerts"
          >
            <RefreshCw size={16} />
          </button>
        </div>
      </div>

      <div className="seg" style={{ marginTop: 16, gridTemplateColumns: "1fr 1fr" }}>
        <button className={view === "current" ? "active" : ""} onClick={() => setView("current")}>
          Needs attention {unread ? `(${unread})` : ""}
        </button>
        <button className={view === "past" ? "active" : ""} onClick={() => setView("past")}>
          Past runs
        </button>
      </div>

      <div className="inline" style={{ marginTop: 10 }}>
        {[
          ["all", "All"],
          ["unread", "Unread"],
          ["admin", "Admin"],
          ["errors", "Errors"],
        ].map(([value, label]) => (
          <button
            key={value}
            className={`btn sm ${filter === value ? "soft" : "ghost"}`}
            onClick={() => setFilter(value as typeof filter)}
          >
            {label}
          </button>
        ))}
      </div>

      <section className="mobile-section">
        {approvals.length > 0 ? (
          <div className="list" style={{ marginBottom: 12 }} data-testid="mobile-approvals">
            {approvals.map((approval) => (
              <div
                className="alert-card"
                key={approval.id}
                style={{ borderLeftColor: "var(--brand)" }}
              >
                <div className="top">
                  <div style={{ flex: 1 }}>
                    <div className="title">Approval needed: {approval.tool}</div>
                    <div className="meta">
                      {approval.risk} ? {ago(Date.parse(approval.createdAt))} ? expires{" "}
                      {ago(Date.parse(approval.expiresAt))}
                    </div>
                  </div>
                  <span className="badge blue">Approval</span>
                </div>
                {approval.reason ? <div className="body">{approval.reason}</div> : null}
                {approval.preview ? (
                  <pre style={{ whiteSpace: "pre-wrap", fontSize: 11, opacity: 0.85 }}>
                    {approval.preview}
                  </pre>
                ) : null}
                <div className="actions">
                  <button
                    className="btn sm"
                    disabled={busy === `approval-${approval.id}`}
                    onClick={() => void decideApproval(approval.id, "approved")}
                  >
                    Approve
                  </button>
                  <button
                    className="btn ghost sm"
                    disabled={busy === `approval-${approval.id}`}
                    onClick={() => void decideApproval(approval.id, "denied")}
                  >
                    Reject
                  </button>
                </div>
              </div>
            ))}
          </div>
        ) : null}
        {loading ? (
          <div className="list">
            <div className="skeleton" style={{ height: 104 }} />
            <div className="skeleton" style={{ height: 104 }} />
          </div>
        ) : feed.length === 0 ? (
          <div className="mobile-card">
            <div className="empty">
              <div className="icon">
                <Bell size={20} />
              </div>
              <h3>{view === "current" ? "All clear" : "No past alerts"}</h3>
              <p>
                {view === "current"
                  ? "No alerts from the current run. When the next run starts, old alerts move here."
                  : "Resolved and superseded alerts will appear here."}
              </p>
            </div>
          </div>
        ) : (
          <div className="list">
            {feed.map((entry) =>
              entry.type === "admin" ? (
                <div
                  className="alert-card"
                  key={entry.item.id}
                  style={{
                    borderLeftColor: entry.item.priority === "high" ? "var(--red)" : "var(--brand)",
                  }}
                >
                  <div className="top">
                    <div style={{ flex: 1 }}>
                      <div className="title">{entry.item.title}</div>
                      <div className="meta">From Keres - {ago(entry.item.createdAtMs)}</div>
                    </div>
                    <span className={`badge ${entry.item.priority === "high" ? "red" : "blue"}`}>
                      {entry.item.priority === "high" ? "Important" : "Admin"}
                    </span>
                  </div>
                  <div className="body">{entry.item.body}</div>
                  <div className="actions">
                    {entry.item.link ? (
                      <a
                        className="btn ghost sm"
                        href={entry.item.link}
                        target="_blank"
                        rel="noreferrer"
                        onClick={() => void readAdmin(entry.item.id)}
                      >
                        Open <ExternalLink size={12} />
                      </a>
                    ) : null}
                    {!entry.item.read ? (
                      <button
                        className="btn ghost sm"
                        onClick={() => void readAdmin(entry.item.id)}
                      >
                        <Check size={12} /> Mark read
                      </button>
                    ) : (
                      <span className="badge green">
                        <CheckCheck size={11} /> Read
                      </span>
                    )}
                  </div>
                </div>
              ) : (
                <AlertCard
                  key={entry.alert.id}
                  alert={entry.alert}
                  busy={busy === entry.alert.id}
                  past={view === "past"}
                  onAcknowledge={() => void acknowledge(entry.alert.id)}
                  onResolve={() => void resolve(entry.alert.id)}
                />
              ),
            )}
          </div>
        )}
      </section>

      {pop ? (
        <div
          className="alert-pop"
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="admin-pop-title"
        >
          <div className="dialog">
            <span className="badge red">
              <ShieldAlert size={12} /> Important from Keres
            </span>
            <h2 id="admin-pop-title">{pop.title}</h2>
            <p>{pop.body}</p>
            <div className="actions">
              {pop.link ? (
                <a
                  className="btn primary"
                  href={pop.link}
                  target="_blank"
                  rel="noreferrer"
                  onClick={() => {
                    void readAdmin(pop.id);
                    localStorage.setItem(`keres.alert.dismissed.${pop.id}`, "1");
                    setPop(null);
                  }}
                >
                  Open link
                </a>
              ) : null}
              <button
                className="btn ghost"
                onClick={() => {
                  localStorage.setItem(`keres.alert.dismissed.${pop.id}`, "1");
                  void readAdmin(pop.id);
                  setPop(null);
                }}
              >
                Got it
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </>
  );
}

function AlertCard({
  alert,
  busy,
  past,
  onAcknowledge,
  onResolve,
}: {
  alert: AlertItem;
  busy: boolean;
  past: boolean;
  onAcknowledge: () => void;
  onResolve: () => void;
}) {
  const tone = alertTone(alert.severity);
  return (
    <div className={`alert-card ${tone}`}>
      <div className="top">
        <div style={{ flex: 1 }}>
          <div className="title">{alert.title}</div>
          <div className="meta">
            {alert.taskName || "Scheduled task"} - run {alert.runNumber || "current"} -{" "}
            {ago(alert.createdAt)}
          </div>
        </div>
        <span
          className={`badge ${tone === "error" ? "red" : tone === "warning" ? "amber" : tone === "success" ? "green" : ""}`}
        >
          {alert.severity}
        </span>
      </div>
      <div className="body">{alert.body}</div>
      {alert.occurrences > 1 ? (
        <div className="meta" style={{ marginTop: 6 }}>
          Seen {alert.occurrences} times in this run
        </div>
      ) : null}
      {!past ? (
        alert.state === "acknowledged" ? (
          <div className="meta" style={{ marginTop: 8 }}>
            Dismissed until the next run
          </div>
        ) : (
          <div className="actions">
            <button className="btn ghost sm" disabled={busy} onClick={onAcknowledge}>
              <X size={12} /> Dismiss until next run
            </button>
            <button className="btn ghost sm" disabled={busy} onClick={onResolve}>
              <Check size={12} /> Resolve
            </button>
          </div>
        )
      ) : (
        <div className="aria" style={{ marginTop: 8 }} />
      )}
    </div>
  );
}
