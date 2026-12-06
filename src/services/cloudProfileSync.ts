import { invoke } from "@tauri-apps/api/core";

import type { CloudProfilePullResult, CloudProfileSyncStatus } from "../types";

/** Checks cloud state before a manual desktop profile launch. */
export function prepareCloudProfileLaunch(profileId: string): Promise<CloudProfileSyncStatus> {
  return invoke("cloud_profile_launch_plan", { profileId });
}

/** Saves a stopped desktop profile when this computer has newer state. */
export function publishCloudProfile(
  profileId: string,
  force = false,
): Promise<CloudProfileSyncStatus> {
  return invoke("cloud_profile_publish", { profileId, force });
}

/** Reads the current sync relationship without changing either side. */
export function getCloudProfileSyncStatus(profileId: string): Promise<CloudProfileSyncStatus> {
  return invoke("cloud_profile_sync_status", { profileId });
}

/** Explicit recovery actions. Force means the user chose that side. */
export function applyCloudProfileState(profileId: string): Promise<CloudProfilePullResult> {
  return invoke("cloud_pull_profile", { profileId, force: true });
}

export function saveCloudProfileState(profileId: string): Promise<CloudProfileSyncStatus> {
  return invoke("cloud_profile_publish", { profileId, force: true });
}

/** Retries uploads marked pending by a previous shutdown/offline period. */
export function flushPendingCloudProfiles(): Promise<number> {
  return invoke("cloud_flush_pending_profiles");
}
