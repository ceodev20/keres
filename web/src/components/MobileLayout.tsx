import { useEffect, useState } from "react";
import { Link, NavLink } from "react-router-dom";
import { Bell, CalendarClock, Cloud, Home, Settings, WifiOff } from "lucide-react";
import { api } from "../lib/api";
import { useLiveRefresh } from "../lib/live";
import { BrandMark } from "./Brand";
import { InstallBanner } from "./InstallBanner";

const tabs = [
  { to: "/mobile/home", label: "Home", icon: Home },
  { to: "/mobile/cloud", label: "Cloud", icon: Cloud },
  { to: "/mobile/schedules", label: "Schedules", icon: CalendarClock },
  { to: "/mobile/alerts", label: "Alerts", icon: Bell },
  { to: "/mobile/settings", label: "Settings", icon: Settings },
];

export function MobileLayout({ children }: { children: React.ReactNode }) {
  const [online, setOnline] = useState(navigator.onLine);
  const [unread, setUnread] = useState(0);
  const loadUnread = async () => {
    try {
      const feed = await api.alerts("current");
      setUnread(
        feed.broadcasts.filter((item) => !item.read).length +
          feed.alerts.filter((alert) => alert.state === "open").length,
      );
    } catch {
      // Keep the last known count while offline.
    }
  };
  useLiveRefresh(loadUnread);
  useEffect(() => {
    void loadUnread();
    const changed = () => void loadUnread();
    window.addEventListener("keres:alerts-changed", changed);
    return () => window.removeEventListener("keres:alerts-changed", changed);
  }, []);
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
  return (
    <div className="mobile-root">
      <header className="mobile-top">
        <Link to="/mobile/home" className="mobile-brand" aria-label="Keres Remote home">
          <BrandMark size={28} />
          Keres
        </Link>
        <span className="spacer" />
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
    </div>
  );
}
