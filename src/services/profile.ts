import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  CreateProfileRequest,
  ProfileDescriptor,
  ProfileEventPayload,
  UpdateProfileRequest,
} from "../types";

export const PROFILE_EVENT_CHANNEL = "profile://event";

export function createProfile(request: CreateProfileRequest): Promise<ProfileDescriptor> {
  return invoke("profile_create", { request });
}

export function getProfile(profileId: string): Promise<ProfileDescriptor> {
  return invoke("profile_get", { profileId });
}

export function listProfiles(): Promise<ProfileDescriptor[]> {
  return invoke("profile_list");
}

export function updateProfile(
  profileId: string,
  request: UpdateProfileRequest,
): Promise<ProfileDescriptor> {
  return invoke("profile_update", { profileId, request });
}

export function deleteProfile(profileId: string, force?: boolean): Promise<void> {
  return invoke("profile_delete", { profileId, force });
}

export function launchProfile(profileId: string): Promise<ProfileDescriptor> {
  return invoke("profile_launch", { profileId });
}

export function stopProfile(profileId: string): Promise<ProfileDescriptor> {
  return invoke("profile_stop", { profileId });
}

export interface HousekeepingReport {
  profilesScanned: number;
  entriesRemoved: number;
  bytesReclaimed: number;
  skipped: number;
}

/** Reclaims regenerable browser-data caches (cookies/storage untouched). */
export function sweepProfileCaches(): Promise<HousekeepingReport> {
  return invoke("profiles_housekeeping_sweep");
}

/** Subscribes to profile events from the Rust profile layer. */
export function subscribeProfileEvents(
  handler: (payload: ProfileEventPayload) => void,
): Promise<() => void> {
  return listen<ProfileEventPayload>(PROFILE_EVENT_CHANNEL, (event) => handler(event.payload));
}
