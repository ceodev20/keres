import { useEffect, useMemo, useState } from "react";
import { Activity as ActivityIcon, Inbox, Trash2 } from "lucide-react";

import {
  initActivityFeed,
  useActivityStore,
  type ActivityKind,
  type ActivitySeverity,
} from "../stores/activityStore";
import { Badge, Button, Card, SectionHeader, type BadgeTone } from "../components/ui";
import { EmptyState } from "../components/EmptyState";

const KIND_FILTERS: { id: ActivityKind | "all"; label: string }[] = [
  { id: "all", label: "All" },
  { id: "profile", label: "Profiles" },
  { id: "runtime", label: "Browsers" },
  { id: "session", label: "Sessions" },
  { id: "automation", label: "Automation" },
  { id: "network", label: "Network" },
];

const SEVERITY_TONE: Record<ActivitySeverity, BadgeTone> = {
  info: "neutral",
  success: "success",
  warning: "warning",
  error: "danger",
};

function relativeTime(atMs: number): string {
  const seconds = Math.max(0, Math.floor((Date.now() - atMs) / 1000));
  if (seconds < 60) return "just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  return new Date(atMs).toLocaleString();
}

export function Activity() {
  const entries = useActivityStore((state) => state.entries);
  const clear = useActivityStore((state) => state.clear);
  const [filter, setFilter] = useState<ActivityKind | "all">("all");
  const [, setTick] = useState(0);

  useEffect(() => {
    initActivityFeed();
    const timer = window.setInterval(() => setTick((value) => value + 1), 30_000);
    return () => window.clearInterval(timer);
  }, []);

  const filtered = useMemo(
    () =>
      filter === "all"
        ? [...entries].reverse()
        : [...entries].reverse().filter((entry) => entry.kind === filter),
    [entries, filter],
  );

  return (
    <div className="space-y-5">
      <SectionHeader
        title="Activity"
        description="What Keres has been doing in this session. History is kept locally and clears when the app closes."
        actions={
          entries.length > 0 ? (
            <Button variant="ghost" size="sm" onClick={clear}>
              <Trash2 size={13} aria-hidden="true" />
              Clear
            </Button>
          ) : undefined
        }
      />

      <div className="flex flex-wrap gap-1.5">
        {KIND_FILTERS.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setFilter(item.id)}
            className={`rounded-full px-3 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-brand-500 ${
              filter === item.id
                ? "bg-brand-gradient text-white shadow-glow-sm"
                : "border border-line bg-surface text-muted hover:text-text"
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>

      {filtered.length === 0 ? (
        <EmptyState
          icon={<Inbox size={20} aria-hidden="true" />}
          title="Nothing here yet"
          description="Launch a browser or change a profile and its activity will appear here."
        />
      ) : (
        <Card data-testid="activity-feed">
          <ul className="divide-y divide-line">
            {filtered.map((entry) => (
              <li key={entry.id} className="flex items-center gap-3 px-4 py-2.5">
                <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-surface2 text-muted">
                  <ActivityIcon size={13} aria-hidden="true" />
                </span>
                <p className="min-w-0 flex-1 truncate text-sm text-text">{entry.label}</p>
                <Badge tone={SEVERITY_TONE[entry.severity]}>{entry.kind}</Badge>
                <span className="w-20 shrink-0 text-right text-xs text-faint">
                  {relativeTime(entry.atMs)}
                </span>
              </li>
            ))}
          </ul>
        </Card>
      )}
    </div>
  );
}
