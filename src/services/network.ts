import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";

import type {
  CredentialSetRequest,
  CredentialSetResponse,
  NetworkEventPayload,
  NetworkStatus,
  NetworkTestResult,
} from "../types";

export const NETWORK_EVENT_CHANNEL = "network://event";

export function getNetworkStatus(profileId: string): Promise<NetworkStatus> {
  return invoke("network_get", { profileId });
}

export function validateNetwork(profileId: string): Promise<void> {
  return invoke("network_validate", { profileId });
}

export function testNetwork(profileId: string): Promise<NetworkTestResult> {
  return invoke("network_test", { profileId });
}

export function setCredentials(
  profileId: string,
  request: CredentialSetRequest,
): Promise<CredentialSetResponse> {
  return invoke("credential_set", { profileId, request });
}

export function clearCredentials(profileId: string): Promise<void> {
  return invoke("credential_clear", { profileId });
}

/** Subscribes to network events from the Rust network layer. */
export function subscribeNetworkEvents(
  handler: (payload: NetworkEventPayload) => void,
): Promise<() => void> {
  return listen<NetworkEventPayload>(NETWORK_EVENT_CHANNEL, (event) => handler(event.payload));
}
