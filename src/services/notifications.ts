import { invoke } from "@tauri-apps/api/core";

import type { BroadcastFeedItem } from "../types";

/** Polls the operator feed; merges server items with local seen/dismissed. */
export function refreshNotifications(): Promise<BroadcastFeedItem[]> {
  return invoke("notif_refresh");
}

export function markNotificationSeen(id: string): Promise<void> {
  return invoke("notif_mark_seen", { id });
}

export function markAllNotificationsSeen(ids: string[]): Promise<void> {
  return invoke("notif_mark_all_seen", { ids });
}

export function dismissNotification(id: string): Promise<void> {
  return invoke("notif_dismiss", { id });
}
