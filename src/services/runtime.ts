import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  CreateRuntimeRequest,
  MetricsSnapshot,
  ProtocolStatus,
  RuntimeCapabilities,
  RuntimeDescriptor,
  RuntimeEndpoint,
  RuntimeEventPayload,
  RuntimeHealth,
} from "../types";

export const RUNTIME_EVENT_CHANNEL = "runtime://event";

export function createRuntime(request: CreateRuntimeRequest): Promise<RuntimeDescriptor> {
  return invoke("runtime_create", { request });
}

export function startRuntime(runtimeId: string): Promise<RuntimeDescriptor> {
  return invoke("runtime_start", { runtimeId });
}

export function stopRuntime(runtimeId: string): Promise<RuntimeDescriptor> {
  return invoke("runtime_stop", { runtimeId });
}

export function restartRuntime(runtimeId: string): Promise<RuntimeDescriptor> {
  return invoke("runtime_restart", { runtimeId });
}

/** Recovers a crashed/failed runtime: cleanup + fresh start (Stage 15).
 * Sessions are never silently restored. */
export function recoverRuntime(runtimeId: string): Promise<RuntimeDescriptor> {
  return invoke("runtime_recover", { runtimeId });
}

/** In-memory reliability/performance aggregates (Stage 15). */
export function getMetricsSnapshot(): Promise<MetricsSnapshot> {
  return invoke("metrics_snapshot");
}

export function getRuntime(runtimeId: string): Promise<RuntimeDescriptor> {
  return invoke("runtime_get", { runtimeId });
}

export function listRuntimes(): Promise<RuntimeDescriptor[]> {
  return invoke("runtime_list");
}

export function getRuntimeHealth(runtimeId: string): Promise<RuntimeHealth> {
  return invoke("runtime_health", { runtimeId });
}

export function getRuntimeCapabilities(runtimeId: string): Promise<RuntimeCapabilities> {
  return invoke("runtime_capabilities", { runtimeId });
}

export function getRuntimeEndpoint(runtimeId: string): Promise<RuntimeEndpoint> {
  return invoke("runtime_endpoint", { runtimeId });
}

/** Probes a live browser over its automation protocol and returns a normalized
 * status snapshot (routed through the engine protocol adapter). */
export function getRuntimeCdpStatus(runtimeId: string): Promise<ProtocolStatus> {
  return invoke("runtime_cdp_status", { runtimeId });
}

/** Probes a live Gecko browser over WebDriver BiDi and returns a normalized
 * status snapshot, including its top-level browsing contexts. */
export function getRuntimeBidiStatus(runtimeId: string): Promise<ProtocolStatus> {
  return invoke("runtime_bidi_status", { runtimeId });
}

/** Subscribes to engine-neutral runtime events from the Rust runtime. */
export function subscribeRuntimeEvents(
  handler: (payload: RuntimeEventPayload) => void,
): Promise<() => void> {
  return listen<RuntimeEventPayload>(RUNTIME_EVENT_CHANNEL, (event) => handler(event.payload));
}
