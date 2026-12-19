import { create } from "zustand";

import {
  dismissNotification,
  markAllNotificationsSeen,
  markNotificationSeen,
  refreshNotifications,
} from "../services/notifications";
import type { BroadcastFeedItem } from "../types";

/** Matches the backend beat: announcements land within minutes. */
const POLL_MS = 10 * 60 * 1000;

interface NotificationStore {
  items: BroadcastFeedItem[];
  /** True while a poll is in flight (silent - no spinner by design). */
  polling: boolean;
  /** Wall-clock ms of the last completed poll (0 = never). */
  lastRefreshMs: number;

  /** Unread count for the bell badge. */
  unreadCount: number;
  /** First high-priority item still demanding the modal. */
  pendingHigh: BroadcastFeedItem | null;

  refresh: () => Promise<void>;
  markSeen: (id: string) => Promise<void>;
  markAllSeen: () => Promise<void>;
  dismiss: (id: string) => Promise<void>;
}

function derive(items: BroadcastFeedItem[]): {
  unreadCount: number;
  pendingHigh: BroadcastFeedItem | null;
} {
  return {
    unreadCount: items.filter((item) => !item.seen).length,
    pendingHigh:
      items.find((item) => item.priority === "high" && !item.seen && !item.dismissed) ?? null,
  };
}

export const useNotificationStore = create<NotificationStore>((set, get) => ({
  items: [],
  polling: false,
  lastRefreshMs: 0,
  unreadCount: 0,
  pendingHigh: null,

  refresh: async () => {
    if (get().polling) return;
    set({ polling: true });
    try {
      const items = await refreshNotifications();
      set({ items, polling: false, lastRefreshMs: Date.now(), ...derive(items) });
    } catch {
      // Offline or backend hiccup: keep the last feed, retry next poll.
      // Never toast - a failing poll is not the user's problem to solve.
      set({ polling: false });
    }
  },

  markSeen: async (id) => {
    try {
      await markNotificationSeen(id);
    } catch {
      // Local state write; failures stay silent, next refresh reconciles.
    }
    const items = get().items.map((item) => (item.id === id ? { ...item, seen: true } : item));
    set({ items, ...derive(items) });
  },

  markAllSeen: async () => {
    const ids = get()
      .items.filter((item) => !item.seen)
      .map((item) => item.id);
    if (ids.length === 0) return;
    try {
      await markAllNotificationsSeen(ids);
    } catch {
      // Same silent-local contract as markSeen.
    }
    const items = get().items.map((item) => ({ ...item, seen: true }));
    set({ items, ...derive(items) });
  },

  dismiss: async (id) => {
    try {
      await dismissNotification(id);
    } catch {
      // Same silent-local contract as markSeen.
    }
    const items = get().items.map((item) =>
      item.id === id ? { ...item, seen: true, dismissed: true } : item,
    );
    set({ items, ...derive(items) });
  },
}));

let pollTimer: ReturnType<typeof setInterval> | null = null;

/** Test seam: reset state + stop the timer between suites. */
export function resetNotificationStore(): void {
  if (pollTimer) {
    clearInterval(pollTimer);
    pollTimer = null;
  }
  useNotificationStore.setState({
    items: [],
    polling: false,
    lastRefreshMs: 0,
    unreadCount: 0,
    pendingHigh: null,
  });
}

/** Starts the feed: immediate refresh, then every 10 minutes. Also refreshes on focus. Idempotent. */
export function initNotificationPolling(): void {
  if (pollTimer) return;
  void useNotificationStore.getState().refresh();
  pollTimer = setInterval(() => {
    void useNotificationStore.getState().refresh();
  }, POLL_MS);
  if (typeof window !== "undefined") {
    window.addEventListener("focus", () => void useNotificationStore.getState().refresh());
    document.addEventListener("visibilitychange", () => {
      if (document.visibilityState === "visible") {
        void useNotificationStore.getState().refresh();
      }
    });
  }
}
