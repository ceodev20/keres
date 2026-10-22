import { useEffect, useState } from "react";
import { NavLink, Outlet, useNavigate } from "react-router-dom";
import {
  BookOpen,
  ChevronDown,
  Command,
  DatabaseBackup,
  FolderOpen,
  Home,
  LayoutGrid,
  PanelRight,
  Search,
  Settings2,
  TerminalSquare,
  Video,
  Workflow as WorkflowIcon,
} from "lucide-react";

import { useAccountKeepAlive, useAppBootstrap } from "../hooks/useAppBootstrap";
import { useAppStore } from "../stores/appStore";
import { initActivityFeed } from "../stores/activityStore";
import { initRuntimeEvents, useRuntimeStore } from "../stores/runtimeStore";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { ActivityRail } from "./ActivityRail";
import { CommandBar } from "./CommandBar";
import { FloatingHumanRecorder } from "./FloatingHumanRecorder";
import { HighPriorityNotice } from "./HighPriorityNotice";
import { NotificationBell } from "./NotificationBell";
import { SuspendedOverlay } from "./SuspendedOverlay";
import { TourOverlay } from "./TourOverlay";
import { ThemeSwitcher } from "./ThemeSwitcher";
import { UpgradeModal } from "./UpgradeModal";
import { VersionBadge } from "./VersionBadge";
import { Toaster } from "./ui";
import { initNotificationPolling } from "../stores/notificationStore";

const PRIMARY_NAV = [
  { to: "/", label: "Home", icon: Home, end: true },
  { to: "/profiles", label: "Profiles", icon: LayoutGrid, end: false },
  { to: "/agents", label: "Workflows", icon: WorkflowIcon, end: false },
  { to: "/backups", label: "Backups", icon: DatabaseBackup, end: false },
  { to: "/files", label: "Files", icon: FolderOpen, end: false },
  { to: "/guide", label: "Guide", icon: BookOpen, end: false },
];

const DEVELOPER_NAV = [
  { to: "/diagnostics", label: "Diagnostics", icon: TerminalSquare, end: false },
  { to: "/settings", label: "Settings", icon: Settings2, end: false },
];

export function AppShell() {
  useAppBootstrap();
  useAccountKeepAlive();
  const navigate = useNavigate();
  const error = useAppStore((state) => state.error);
  const runningCount = useRuntimeStore(
    (state) => state.runtimes.filter((runtime) => runtime.state === "RUNNING").length,
  );
  const [commandOpen, setCommandOpen] = useState(false);
  const [developerOpen, setDeveloperOpen] = useState(true);
  const [railOpen, setRailOpen] = useState(() => {
    try {
      return window.localStorage.getItem("keres.railOpen") !== "0";
    } catch {
      return true;
    }
  });
  const openRecorder = useHumanRecorderOverlay((s) => s.openFor);

  useEffect(() => {
    initRuntimeEvents();
    initActivityFeed();
    initNotificationPolling();
  }, []);

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setCommandOpen((value) => !value);
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  return (
    <div className="bg-app-canvas flex h-screen">
      <aside className="flex w-60 flex-col border-r border-line bg-surface/70 backdrop-blur">
        <div className="flex h-16 items-center gap-2.5 px-5">
          <span
            aria-hidden="true"
            className="flex h-8 w-8 items-center justify-center rounded-xl bg-brand-gradient text-sm font-bold text-white shadow-glow-sm"
          >
            K
          </span>
          <span className="text-lg font-semibold tracking-tight text-text">Keres</span>
        </div>

        <nav className="flex-1 space-y-6 overflow-y-auto p-3" aria-label="Primary">
          <ul className="space-y-1">
            {PRIMARY_NAV.map((item) => (
              <li key={item.to}>
                <NavLink
                  to={item.to}
                  end={item.end}
                  className={({ isActive }) =>
                    `group flex items-center gap-3 rounded-xl px-3 py-2 text-sm font-medium transition-all duration-150 focus-visible:outline-2 focus-visible:outline-brand-500 ${
                      isActive
                        ? "bg-brand-gradient text-white shadow-glow-sm"
                        : "text-muted hover:bg-surface2 hover:text-text"
                    }`
                  }
                >
                  <item.icon size={16} aria-hidden="true" />
                  <span className="flex-1">{item.label}</span>
                </NavLink>
              </li>
            ))}
          </ul>

          <div>
            <button
              type="button"
              onClick={() => setDeveloperOpen((value) => !value)}
              aria-expanded={developerOpen}
              className="flex w-full items-center gap-2 rounded-xl px-3 py-1.5 text-xs font-semibold uppercase tracking-wide text-faint transition-colors hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500"
            >
              Developer
              <ChevronDown
                size={13}
                aria-hidden="true"
                className={`ml-auto transition-transform duration-150 ${developerOpen ? "" : "-rotate-90"}`}
              />
            </button>
            {developerOpen ? (
              <ul className="mt-1 space-y-1">
                {DEVELOPER_NAV.map((item) => (
                  <li key={item.to}>
                    <NavLink
                      to={item.to}
                      end={item.end}
                      className={({ isActive }) =>
                        `flex items-center gap-3 rounded-xl px-3 py-2 text-sm font-medium transition-all duration-150 focus-visible:outline-2 focus-visible:outline-brand-500 ${
                          isActive
                            ? "bg-surface2 text-text"
                            : "text-muted hover:bg-surface2 hover:text-text"
                        }`
                      }
                    >
                      <item.icon size={16} aria-hidden="true" />
                      <span className="flex-1">{item.label}</span>
                    </NavLink>
                  </li>
                ))}
              </ul>
            ) : null}
          </div>
        </nav>

        <div className="space-y-2 border-t border-line p-3">
          <button
            type="button"
            onClick={() => navigate("/profiles?new=1")}
            data-testid="new-profile-nav"
            className="flex w-full items-center justify-center gap-2 rounded-xl bg-brand-gradient px-3 py-2 text-sm font-medium text-white shadow-glow-sm transition-all duration-150 hover:brightness-110 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-500"
          >
            New Profile
          </button>
          {error ? (
            <p className="px-1 text-xs font-medium text-danger" role="alert">
              {error}
            </p>
          ) : null}
          <VersionBadge />
        </div>
      </aside>

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface/60 px-5 backdrop-blur">
          <button
            type="button"
            onClick={() => setCommandOpen(true)}
            data-testid="command-bar-trigger"
            className="flex max-w-md flex-1 items-center gap-2 rounded-xl border border-line bg-surface px-3 py-1.5 text-left text-sm text-faint transition-colors hover:border-brand-500/40 focus-visible:outline-2 focus-visible:outline-brand-500"
          >
            <Search size={14} aria-hidden="true" />
            <span className="flex-1 truncate">Search or run a command...</span>
            <kbd className="flex items-center gap-0.5 rounded border border-line px-1.5 py-0.5 text-[10px]">
              <Command size={9} aria-hidden="true" />K
            </kbd>
          </button>
          <div className="ml-auto flex items-center gap-3">
            {railOpen ? null : (
              <button
                type="button"
                onClick={() => {
                  setRailOpen(true);
                  try {
                    window.localStorage.setItem("keres.railOpen", "1");
                  } catch {
                    // Private mode: rail simply reopens next launch.
                  }
                }}
                data-testid="activity-rail-expand"
                title="Show activity panel"
                aria-label="Show activity panel"
                className="rounded-lg p-1.5 text-muted transition-colors hover:bg-surface2 hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500"
              >
                <PanelRight size={15} aria-hidden="true" />
              </button>
            )}
            <button
              type="button"
              onClick={() => openRecorder(null)}
              data-testid="global-record-button"
              className="inline-flex items-center gap-1.5 rounded-full border border-brand-500/30 bg-brand-500/10 px-3 py-1.5 text-xs font-medium text-brand-700 transition-colors hover:bg-brand-500/15 dark:text-brand-300"
              title="Open workflow recorder — drag anywhere, capture clicks in the live browser"
            >
              <Video size={12} /> Record
            </button>
            {runningCount > 0 ? (
              <button
                type="button"
                onClick={() => navigate("/diagnostics")}
                title={`${runningCount} browser${runningCount === 1 ? "" : "s"} running`}
                className="flex items-center gap-1.5 rounded-full border border-success/40 bg-success/10 px-2.5 py-1 text-xs font-medium text-success-strong transition-colors dark:text-success"
              >
                <span
                  aria-hidden="true"
                  className="h-1.5 w-1.5 animate-pulse rounded-full bg-success"
                />
                {runningCount} live
              </button>
            ) : null}
            <ThemeSwitcher />
            <NotificationBell />
          </div>
        </header>

        <main className="flex-1 overflow-y-auto">
          <div className="mx-auto max-w-5xl px-8 py-8">
            <Outlet />
          </div>
        </main>
      </div>

      {railOpen ? (
        <ActivityRail
          onCollapse={() => {
            setRailOpen(false);
            try {
              window.localStorage.setItem("keres.railOpen", "0");
            } catch {
              // Private mode: rail simply reopens next launch.
            }
          }}
        />
      ) : null}

      <CommandBar open={commandOpen} onClose={() => setCommandOpen(false)} />
      <FloatingHumanRecorder />
      <SuspendedOverlay />
      <HighPriorityNotice />
      <UpgradeModal />
      <TourOverlay />
      <Toaster />
    </div>
  );
}
