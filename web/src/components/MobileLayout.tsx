import { useCallback, useEffect, useState } from "react";
import { Link, NavLink, useLocation, useNavigate } from "react-router-dom";
import {
  Bell,
  Building2,
  CalendarClock,
  Check,
  ChevronDown,
  Cloud,
  Home,
  Search,
  Settings,
  WifiOff,
  X,
} from "lucide-react";
import { api } from "../lib/api";
import { useLiveRefresh } from "../lib/live";
import { BrandMark } from "./Brand";
import { InstallBanner } from "./InstallBanner";
import { useWorkspace } from "../lib/workspace";

const tabs = [
  { to: "/mobile/home", label: "Home", icon: Home },
  { to: "/mobile/cloud", label: "Browser", icon: Cloud },
  { to: "/mobile/work", label: "Work", icon: CalendarClock },
  { to: "/mobile/alerts", label: "Inbox", icon: Bell },
  { to: "/mobile/settings", label: "Settings", icon: Settings },
];

export function MobileLayout({ children }: { children: React.ReactNode }) {
  const { workspaces, current, select, switching } = useWorkspace();
  const location = useLocation();
  const navigate = useNavigate();
  const [workspaceOpen, setWorkspaceOpen] = useState(false);
  const [workspaceQuery, setWorkspaceQuery] = useState("");
  const [online, setOnline] = useState(navigator.onLine);
  const [unread, setUnread] = useState(0);
  const loadUnread = useCallback(async () => {
    try {
      const feed = await api.alerts("current", current?.workspaceId ?? "");
      setUnread(
        feed.broadcasts.filter((item) => !item.read).length +
          feed.alerts.filter((alert) => alert.state === "open").length,
      );
    } catch {
      // Keep the last known count while offline.
    }
  }, [current?.workspaceId]);
  useLiveRefresh(loadUnread);
  useEffect(() => {
    void loadUnread();
    const changed = () => void loadUnread();
    window.addEventListener("keres:alerts-changed", changed);
    return () => window.removeEventListener("keres:alerts-changed", changed);
  }, [loadUnread]);
  useEffect(() => {
    const up = () => setOnline(true);
    const down = () => setOnline(false);
    window.addEventListener("online", up);
    window.addEventListener("offline", down);
    return () => {
      window.removeEventListener("online", up);
      window.removeEventListener("offline", down);
    };
  }, []);
  useEffect(() => {
    if (!workspaceOpen) return;
    const close = (event: KeyboardEvent) => {
      if (event.key === "Escape") setWorkspaceOpen(false);
    };
    window.addEventListener("keydown", close);
    return () => window.removeEventListener("keydown", close);
  }, [workspaceOpen]);
  const filteredWorkspaces = workspaces.filter((workspace) => {
    const query = workspaceQuery.trim().toLowerCase();
    if (!query) return true;
    return (
      workspace.name.toLowerCase().includes(query) ||
      workspace.orgName.toLowerCase().includes(query)
    );
  });
  const switchWorkspace = (workspaceId: string) => {
    if (workspaceId === current?.workspaceId) {
      setWorkspaceOpen(false);
      return;
    }
    if (location.pathname.includes("/mobile/session")) {
      const close = window.confirm(
        "Close this cloud browser and switch workspace? The browser session will end.",
      );
      if (!close) return;
      navigate("/mobile/cloud");
    }
    setWorkspaceOpen(false);
    setWorkspaceQuery("");
    select(workspaceId);
  };
  return (
    <div className="mobile-root">
      <header className="mobile-top">
        <Link to="/mobile/home" className="mobile-brand" aria-label="Keres Remote home">
          <BrandMark size={28} />
          Keres
        </Link>
        <span className="spacer" />
        {workspaces.length > 0 ? (
          <button
            type="button"
            className="btn ghost sm workspace-chip"
            aria-label="Switch workspace"
            aria-haspopup="dialog"
            aria-expanded={workspaceOpen}
            onClick={() => setWorkspaceOpen(true)}
          >
            <Building2 size={13} />
            <span className="workspace-chip-label">{current?.name ?? "Workspace"}</span>
            <ChevronDown size={12} />
          </button>
        ) : null}
        <Link
          to="/mobile/alerts"
          className="btn ghost icon"
          aria-label={unread ? `${unread} unread alerts` : "Alerts"}
          title={unread ? `${unread} unread alerts` : "Alerts"}
          style={{ position: "relative" }}
        >
          <Bell size={17} />
          {unread > 0 ? <span className="bell-badge">{unread > 99 ? "99+" : unread}</span> : null}
        </Link>
      </header>
      <main className="mobile-main wide">
        <InstallBanner />
        {!online ? (
          <div className="offline">
            <WifiOff size={13} style={{ display: "inline", marginRight: 6 }} />
            You are offline. Cached screens stay readable; actions need a connection.
          </div>
        ) : null}
        {children}
      </main>
      <nav className="tabbar" aria-label="Keres Remote navigation">
        {tabs.map((tab) => (
          <NavLink
            key={tab.to}
            to={tab.to}
            className={({ isActive }) => (isActive ? "active" : "")}
          >
            <tab.icon aria-hidden="true" />
            <span>{tab.label}</span>
          </NavLink>
        ))}
      </nav>
      {switching ? (
        <div className="workspace-switching" role="status" aria-live="polite">
          <div className="workspace-switching-dot" />
          Switching workspace…
        </div>
      ) : null}
      {workspaceOpen ? (
        <div
          className="sheet-backdrop"
          role="presentation"
          onClick={() => setWorkspaceOpen(false)}
        >
          <section
            className="sheet workspace-sheet"
            role="dialog"
            aria-modal="true"
            aria-labelledby="workspace-sheet-title"
            onClick={(event) => event.stopPropagation()}
          >
            <div className="workspace-sheet-head">
              <div>
                <p className="kicker">Workspace</p>
                <h2 id="workspace-sheet-title">Switch workspace</h2>
                <p className="sub">Profiles, schedules, files, and backups stay isolated.</p>
              </div>
              <button
                type="button"
                className="btn ghost icon"
                aria-label="Close workspace picker"
                onClick={() => setWorkspaceOpen(false)}
              >
                <X size={17} />
              </button>
            </div>
            {workspaces.length > 6 ? (
              <label className="workspace-sheet-search">
                <Search size={14} />
                <input
                  value={workspaceQuery}
                  onChange={(event) => setWorkspaceQuery(event.target.value)}
                  placeholder="Search workspaces"
                  autoFocus
                />
              </label>
            ) : null}
            <div className="workspace-sheet-list">
              {filteredWorkspaces.length === 0 ? (
                <p className="workspace-sheet-empty">No workspaces match that search.</p>
              ) : null}
              {filteredWorkspaces.map((workspace) => {
                const active = workspace.workspaceId === current?.workspaceId;
                return (
                  <button
                    key={workspace.workspaceId}
                    type="button"
                    className={`workspace-sheet-row${active ? " active" : ""}`}
                    onClick={() => switchWorkspace(workspace.workspaceId)}
                  >
                    <span className="workspace-sheet-icon">
                      <Building2 size={15} />
                    </span>
                    <span className="workspace-sheet-copy">
                      <span>{workspace.name}</span>
                      <small>
                        {workspace.orgName} ·{" "}
                        {workspace.personal ? "Default workspace" : "Client workspace"}
                      </small>
                    </span>
                    {active ? <Check size={17} className="text-brand-500" /> : null}
                  </button>
                );
              })}
            </div>
          </section>
        </div>
      ) : null}
    </div>
  );
}
