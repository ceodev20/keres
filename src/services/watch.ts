import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  PageOutline,
  PickedTarget,
  TaskDefinition,
  WatchEventPayload,
  WatchEventResult,
  WatchEventSummary,
  WatchPreview,
  WatchStatus,
  WatchTrigger,
} from "../types";

export const WATCH_EVENT_CHANNEL = "watch://event";

export function configureWatch(
  taskId: string,
  watches: WatchTrigger[],
): Promise<TaskDefinition> {
  return invoke("watch_configure", { taskId, request: { watches } });
}

export function armWatch(taskId: string): Promise<WatchStatus> {
  return invoke("watch_arm", { taskId });
}

export function disarmWatch(taskId: string): Promise<WatchStatus> {
  return invoke("watch_disarm", { taskId });
}

export function pauseWatch(taskId: string): Promise<WatchStatus> {
  return invoke("watch_pause", { taskId });
}

export function resumeWatch(taskId: string): Promise<WatchStatus> {
  return invoke("watch_resume", { taskId });
}

export function watchStatus(taskId: string): Promise<WatchStatus> {
  return invoke("watch_status", { taskId });
}

export function listWatches(): Promise<WatchStatus[]> {
  return invoke("watch_list");
}

export function watchHistory(taskId: string, limit = 20): Promise<WatchEventSummary[]> {
  return invoke("watch_history", { taskId, limit });
}

export function testWatch(taskId: string): Promise<WatchEventResult> {
  return invoke("watch_test", { taskId });
}

export function pickWatchArea(profileId: string, pageUrl: string): Promise<PickedTarget> {
  return invoke("watch_pick_area", { profileId, pageUrl });
}

export function pickWatchField(
  profileId: string,
  pageUrl: string,
  containerSelector: string,
  itemSelector?: string | null,
): Promise<PickedTarget> {
  return invoke("watch_pick_field", { profileId, pageUrl, containerSelector, itemSelector });
}
export function watchOutline(profileId: string, pageUrl: string): Promise<PageOutline> {
  return invoke("watch_outline", { profileId, pageUrl });
}

export function releaseWatchTarget(taskId: string): Promise<void> {
  return invoke("watch_release_target", { taskId });
}

export function openWatchPreview(profileId: string, pageUrl: string): Promise<WatchPreview> {
  return invoke("watch_open_preview", { profileId, pageUrl });
}

export function releaseWatchPreview(profileId: string, pageUrl: string): Promise<void> {
  return invoke("watch_release_preview", { profileId, pageUrl });
}

export function checkWatchNow(taskId: string): Promise<WatchStatus> {
  return invoke("watch_check_now", { taskId });
}

export function subscribeWatchEvents(
  handler: (payload: WatchEventPayload) => void,
): Promise<() => void> {
  return listen<WatchEventPayload>(WATCH_EVENT_CHANNEL, (event) => handler(event.payload));
}
