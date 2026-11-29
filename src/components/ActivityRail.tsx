import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { Check, ChevronRight, CircleDot, Inbox, PanelRightClose, Trash2, X } from "lucide-react";

import { useActivityStore, type ActivityKind } from "../stores/activityStore";
import { useAgentStore } from "../stores/agentStore";
import { useHumanRecorderOverlay } from "../stores/humanRecorderOverlayStore";
import { useProfileStore } from "../stores/profileStore";
import { useRuntimeStore } from "../stores/runtimeStore";
import { useTaskStore } from "../stores/taskStore";

const KIND_FILTERS: { id: ActivityKind | "all"; label: string }[] = [
  { id: "all", label: "All" },
  { id: "profile", label: "Profiles" },
  { id: "runtime", label: "Browsers" },
  { id: "session", label: "Sessions" },
  { id: "automation", label: "Automation" },
  { id: "network", label: "Network" },
];

const ACTIVE_TASK = new Set(["queued", "running", "retrying", "cancelling"]);

function relativeTime(atMs: number): string {
  const seconds = Math.max(0, Math.floor((Date.now() - atMs) / 1000));
  if (seconds < 60) return "just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  return new Date(atMs).toLocaleDateString();
}

function SectionTitle({ children }: { children: string }) {
  return (
    <h2 className="px-1 text-xs font-semibold uppercase tracking-wide text-faint">{children}</h2>
  );
}

export function ActivityRail({ onCollapse }: { onCollapse: () => void }) {
  const runtimes = useRuntimeStore((state) => state.runtimes);
  const profiles = useProfileStore((state) => state.profiles);
  const tasks = useTaskStore((state) => state.tasks);
  const approvals = useAgentStore((state) => state.approvals);
  const approvalBusyId = useAgentStore((state) => state.approvalBusyId);
  const loadApprovals = useAgentStore((state) => state.loadApprovals);
  const decideApproval = useAgentStore((state) => state.decideApproval);
  const recorderOpen = useHumanRecorderOverlay((state) => state.open);
  const entries = useActivityStore((state) => state.entries);
  const clear = useActivityStore((state) => state.clear);
  const [filter, setFilter] = useState<ActivityKind | "all">("all");

  useEffect(() => {
    void loadApprovals();
  }, [loadApprovals]);

  const profileName = (profileId: string | null) =>
    profiles.find((profile) => profile.id === profileId)?.name ?? "Unknown profile";
  const runningRuntimes = runtimes.filter((runtime) => runtime.state === "RUNNING");
  const activeTasks = tasks.filter((task) => ACTIVE_TASK.has(task.status));
  // Wire data is never fully trusted in render: malformed entries are
  // dropped instead of blanking the app.
  const validEntries = entries.filter((entry) => !!entry?.kind);
  const recent =
    filter === "all"
      ? [...validEntries].reverse().slice(0, 15)
      : [...validEntries]
          .reverse()
          .filter((entry) => entry.kind === filter)
          .slice(0, 15);
  const liveCount = runningRuntimes.length + activeTasks.length + (recorderOpen ? 1 : 0);

  return (
    <aside
      data-testid="activity-rail"
      aria-label="Activity"
      className="hidden w-72 shrink-0 flex-col border-l border-line bg-surface/70 backdrop-blur lg:flex"
    >
      <div className="flex h-14 shrink-0 items-center gap-2 border-b border-line px-4">
        {/* No bell here on purpose: the bell in the header means
            "Announcements" (from Keres). Activity is what THIS machine did,
            and two bells side by side read as the same thing. */}
        <span className="flex-1 text-sm font-semibold text-text">Activity</span>
        {liveCount > 0 ? (
          <span
            data-testid="activity-rail-live-count"
            className="rounded-full bg-success/15 px-2 py-0.5 text-xs font-medium text-success-strong dark:text-success"
          >
            {liveCount} live
          </span>
        ) : null}
        <button
          type="button"
          onClick={onCollapse}
          data-testid="activity-rail-collapse"
          title="Hide activity panel"
          aria-label="Hide activity panel"
          className="rounded-lg p-1.5 text-muted transition-colors hover:bg-surface2 hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500"
        >
          <PanelRightClose size={14} aria-hidden="true" />
        </button>
      </div>

      <div className="flex-1 space-y-5 overflow-y-auto p-3">
        <section className="space-y-2" aria-label="Live now">
          <SectionTitle>Live now</SectionTitle>
          {liveCount === 0 ? (
            <p className="flex items-center gap-2 rounded-xl px-2 py-2 text-xs text-faint">
              <Inbox size={13} aria-hidden="true" />
              Nothing running right now.
            </p>
          ) : (
            <ul className="space-y-1">
              {runningRuntimes.map((runtime) => (
                <li key={runtime.runtimeId}>
                  <Link
                    to={runtime.profileId ? `/profiles/${runtime.profileId}` : "/profiles"}
                    className="flex items-center gap-2 rounded-xl px-2 py-1.5 text-xs text-text transition-colors hover:bg-surface2"
                  >
                    <span
                      aria-hidden="true"
                      className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-success"
                    />
                    <span className="flex-1 truncate">{profileName(runtime.profileId)}</span>
                    <ChevronRight size={12} aria-hidden="true" className="text-faint" />
                  </Link>
                </li>
              ))}
              {activeTasks.map((task) => (
                <li key={task.id}>
                  <Link
                    to="/agents"
                    className="flex items-center gap-2 rounded-xl px-2 py-1.5 text-xs text-text transition-colors hover:bg-surface2"
                  >
                    <CircleDot size={12} aria-hidden="true" className="shrink-0 text-brand-500" />
                    <span className="flex-1 truncate">{task.name}</span>
                    <ChevronRight size={12} aria-hidden="true" className="text-faint" />
                  </Link>
                </li>
              ))}
              {recorderOpen ? (
                <li>
                  <span className="flex items-center gap-2 rounded-xl px-2 py-1.5 text-xs text-text">
                    <span
                      aria-hidden="true"
                      className="h-1.5 w-1.5 shrink-0 animate-pulse rounded-full bg-danger"
                    />
                    <span className="flex-1 truncate">Recording a workflow…</span>
                  </span>
                </li>
              ) : null}
            </ul>
          )}
        </section>

        {approvals.length > 0 ? (
          <section
            className="space-y-2"
            aria-label="Needs you"
            data-testid="activity-rail-needs-you"
          >
            <SectionTitle>Needs you</SectionTitle>
            <ul className="space-y-2">
              {approvals.map((approval) => (
                <li
                  key={approval.id}
                  className="rounded-xl border border-warning/40 bg-warning/5 p-2.5"
                >
                  <p className="text-xs font-medium text-text">
                    {approval.tool.replace(/_/g, " ")}
                  </p>
                  <p className="mt-0.5 line-clamp-2 text-xs text-muted">{approval.reason}</p>
                  <div className="mt-2 flex gap-1.5">
                    <button
                      type="button"
                      disabled={approvalBusyId === approval.id}
                      onClick={() => void decideApproval(approval.id, true)}
                      data-testid={`approve-${approval.id}`}
                      className="inline-flex flex-1 items-center justify-center gap-1 rounded-lg bg-success/15 px-2 py-1 text-xs font-medium text-success-strong transition-colors hover:bg-success/25 disabled:opacity-50 dark:text-success"
                    >
                      <Check size={12} aria-hidden="true" />
                      Approve
                    </button>
                    <button
                      type="button"
                      disabled={approvalBusyId === approval.id}
                      onClick={() => void decideApproval(approval.id, false)}
                      data-testid={`reject-${approval.id}`}
                      className="inline-flex flex-1 items-center justify-center gap-1 rounded-lg bg-danger/10 px-2 py-1 text-xs font-medium text-danger transition-colors hover:bg-danger/20 disabled:opacity-50"
                    >
                      <X size={12} aria-hidden="true" />
                      Reject
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          </section>
        ) : null}

        <section className="space-y-2" aria-label="Recent activity">
          <div className="flex items-center">
            <h2 className="flex-1 px-1 text-xs font-semibold uppercase tracking-wide text-faint">
              Recent
            </h2>
            {entries.length > 0 ? (
              <button
                type="button"
                onClick={clear}
                title="Clear activity"
                aria-label="Clear activity"
                className="rounded-lg p-1.5 text-faint transition-colors hover:bg-surface2 hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500"
              >
                <Trash2 size={13} aria-hidden="true" />
              </button>
            ) : null}
          </div>
          <div className="flex flex-wrap gap-1 px-1" role="group" aria-label="Filter activity">
            {KIND_FILTERS.map((kind) => (
              <button
                key={kind.id}
                type="button"
                onClick={() => setFilter(kind.id)}
                aria-pressed={filter === kind.id}
                className={`rounded-full px-2 py-0.5 text-[11px] font-medium transition-colors ${
                  filter === kind.id
                    ? "bg-brand-500/15 text-brand-700 dark:text-brand-300"
                    : "text-faint hover:bg-surface2 hover:text-text"
                }`}
              >
                {kind.label}
              </button>
            ))}
          </div>
          {recent.length === 0 ? (
            <p className="px-2 py-1 text-xs text-faint">No activity yet.</p>
          ) : (
            <ul className="space-y-0.5">
              {recent.map((entry) => (
                <li
                  key={entry.id}
                  className="flex items-baseline gap-2 rounded-lg px-2 py-1 text-xs"
                >
                  <span
                    aria-hidden="true"
                    className={`mt-1 h-1.5 w-1.5 shrink-0 rounded-full ${
                      entry.severity === "error"
                        ? "bg-danger"
                        : entry.severity === "warning"
                          ? "bg-warning"
                          : entry.severity === "success"
                            ? "bg-success"
                            : "bg-faint"
                    }`}
                  />
                  <span className="flex-1 truncate text-muted" title={entry.label}>
                    {entry.label}
                  </span>
                  <span className="shrink-0 text-[10px] text-faint">
                    {relativeTime(entry.atMs)}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>
    </aside>
  );
}
