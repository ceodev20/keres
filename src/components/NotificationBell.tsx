import { useEffect, useRef, useState } from "react";
import { ArrowUpRight, Bell, BellRing, CheckCheck, X } from "lucide-react";

import { tryOpenExternalUrl } from "../services/opener";
import { useNotificationStore } from "../stores/notificationStore";
import type { BroadcastFeedItem } from "../types";

function ago(ms: number): string {
  if (!ms) return "";
  const seconds = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (seconds < 90) return "just now";
  const minutes = Math.floor(seconds / 60);
  if (minutes < 90) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 48) return `${hours}h ago`;
  return `${Math.floor(hours / 24)}d ago`;
}

function priorityDot(priority: string): string {
  if (priority === "high") return "bg-danger";
  if (priority === "low") return "bg-faint";
  return "bg-brand-500";
}

/**
 * The announcements bell for the app header: badge with the unread count,
 * dropdown with the feed (newest first), per-item read marking, mark-all,
 * and a per-item delete. Deleting is LOCAL only - the id is remembered on
 * this machine, the operator's broadcast is untouched.
 * Silent by design - polling failures never surface here.
 */
export function NotificationBell() {
  const items = useNotificationStore((state) => state.items);
  const unreadCount = useNotificationStore((state) => state.unreadCount);
  const lastRefreshMs = useNotificationStore((state) => state.lastRefreshMs);
  const markSeen = useNotificationStore((state) => state.markSeen);
  const markAllSeen = useNotificationStore((state) => state.markAllSeen);
  const dismiss = useNotificationStore((state) => state.dismiss);
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);

  // Deleted announcements stay on the server; they are only hidden here.
  const visible = items.filter((item) => !item.dismissed);

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") setOpen(false);
    }
    window.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const openLink = (item: BroadcastFeedItem) => {
    void markSeen(item.id);
    if (item.link) void tryOpenExternalUrl(item.link);
  };

  return (
    <div className="relative" ref={rootRef}>
      <button
        type="button"
        onClick={() => setOpen((value) => !value)}
        data-testid="notification-bell"
        title={
          unreadCount > 0
            ? `${unreadCount} unread notification${unreadCount === 1 ? "" : "s"}`
            : "Notifications"
        }
        aria-label={unreadCount > 0 ? `Notifications, ${unreadCount} unread` : "Notifications"}
        aria-expanded={open}
        className="relative rounded-lg p-1.5 text-muted transition-colors hover:bg-surface2 hover:text-text focus-visible:outline-2 focus-visible:outline-brand-500"
      >
        {unreadCount > 0 ? (
          <BellRing size={15} aria-hidden="true" />
        ) : (
          <Bell size={15} aria-hidden="true" />
        )}
        {unreadCount > 0 ? (
          <span
            data-testid="notification-badge"
            className="absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-danger px-1 text-[10px] font-bold text-white"
          >
            {unreadCount > 9 ? "9+" : unreadCount}
          </span>
        ) : null}
      </button>

      {open ? (
        <div
          data-testid="notification-panel"
          role="dialog"
          aria-label="Notifications"
          className="absolute right-0 z-50 mt-2 w-80 overflow-hidden rounded-2xl border border-line bg-surface shadow-xl"
        >
          <div className="flex items-center justify-between gap-2 border-b border-line px-4 py-2.5">
            <p className="text-sm font-semibold text-text">Notifications</p>
            {unreadCount > 0 ? (
              <button
                type="button"
                onClick={() => void markAllSeen()}
                data-testid="notification-mark-all"
                className="inline-flex items-center gap-1 text-xs font-medium text-muted transition-colors hover:text-text"
              >
                <CheckCheck size={13} aria-hidden="true" /> Mark all read
              </button>
            ) : null}
          </div>
          {visible.length === 0 ? (
            <p className="px-4 py-6 text-center text-xs text-muted">
              You&apos;re all caught up - news from Keres lands here.
            </p>
          ) : (
            <ul className="max-h-80 overflow-y-auto py-1">
              {visible.map((item) => (
                <li key={item.id} className="group flex items-start gap-1 px-2 hover:bg-surface2">
                  <button
                    type="button"
                    onClick={() => openLink(item)}
                    data-testid={`notification-item-${item.id}`}
                    className={`flex min-w-0 flex-1 items-start gap-2.5 rounded-lg px-2 py-2.5 text-left transition-colors ${
                      item.seen ? "opacity-70" : ""
                    }`}
                  >
                    <span
                      aria-hidden="true"
                      className={`mt-1.5 h-2 w-2 flex-none rounded-full ${priorityDot(item.priority)}`}
                    />
                    <span className="min-w-0 flex-1">
                      <span className="flex items-baseline justify-between gap-2">
                        <span className="truncate text-[13px] font-semibold text-text">
                          {item.title}
                        </span>
                        <span className="flex-none text-[11px] text-faint">
                          {ago(item.createdAtMs)}
                        </span>
                      </span>
                      <span className="mt-0.5 line-clamp-2 block text-xs leading-relaxed text-muted">
                        {item.body}
                      </span>
                      {item.link ? (
                        <span className="mt-1 inline-flex items-center gap-0.5 text-[11px] font-medium text-brand-600 dark:text-brand-300">
                          Open link <ArrowUpRight size={11} aria-hidden="true" />
                        </span>
                      ) : null}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => void dismiss(item.id)}
                    data-testid={`notification-delete-${item.id}`}
                    title="Delete this announcement (on this machine only)"
                    aria-label={`Delete announcement: ${item.title}`}
                    className="mt-2 flex-none rounded-lg p-1 text-faint opacity-0 transition-opacity hover:text-danger focus-visible:opacity-100 focus-visible:outline-2 focus-visible:outline-brand-500 group-hover:opacity-100"
                  >
                    <X size={13} aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
          )}
          <p className="border-t border-line px-4 py-2 text-[11px] text-faint">
            {lastRefreshMs > 0 ? `Updated ${ago(lastRefreshMs)}` : "Waiting for the first check..."}
          </p>
        </div>
      ) : null}
    </div>
  );
}
