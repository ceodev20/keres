import { create } from "zustand";

import { subscribeAutomationEvents } from "../services/automation";
import { subscribeNetworkEvents } from "../services/network";
import { subscribeProfileEvents } from "../services/profile";
import { subscribeRuntimeEvents } from "../services/runtime";
import { subscribeSessionEvents } from "../services/session";
import type {
  AutomationEventPayload,
  NetworkEventPayload,
  ProfileEventPayload,
  RuntimeEventPayload,
  SessionEventPayload,
} from "../types";

export type ActivityKind = "profile" | "runtime" | "session" | "network" | "automation" | "system";

export type ActivitySeverity = "info" | "success" | "warning" | "error";

export interface ActivityEntry {
  id: number;
  atMs: number;
  kind: ActivityKind;
  severity: ActivitySeverity;
  label: string;
}

interface ActivityStore {
  entries: ActivityEntry[];
  record: (kind: ActivityKind, severity: ActivitySeverity, label: string) => void;
  clear: () => void;
}

const MAX_ENTRIES = 200;

let nextId = 1;

export const useActivityStore = create<ActivityStore>((set) => ({
  entries: [],
  record: (kind, severity, label) =>
    set((state) => ({
      entries: [
        ...state.entries.slice(-(MAX_ENTRIES - 1)),
        { id: nextId++, atMs: Date.now(), kind, severity, label },
      ],
    })),
  clear: () => set({ entries: [] }),
}));

function profileLabel(payload: ProfileEventPayload): [ActivitySeverity, string] {
  switch (payload.type) {
    case "PROFILE_CREATED":
      return ["success", `Profile created`];
    case "PROFILE_UPDATED":
      return ["info", `Profile updated`];
    case "PROFILE_DELETED":
      return ["warning", "Profile deleted"];
    case "PROFILE_LAUNCHED":
      return ["success", "Browser launched"];
    case "PROFILE_STOPPED":
      return ["info", "Browser closed"];
    case "PROFILE_LOCKED":
      return ["info", "Profile locked"];
    case "PROFILE_UNLOCKED":
      return ["info", "Profile unlocked"];
    case "PROFILE_AUTO_RESTART_EXHAUSTED":
      return ["warning", "Auto-restart gave up — attention needed"];
  }
}

function runtimeLabel(payload: RuntimeEventPayload): [ActivitySeverity, string] {
  const engine = typeof payload.engine === "string" ? payload.engine : "browser";
  switch (payload.type) {
    case "RUNTIME_CREATED":
      return ["info", `${engine} runtime created`];
    case "RUNTIME_STARTING":
      return ["info", `Starting ${engine} browser`];
    case "RUNTIME_STARTED":
      return ["success", `${engine} browser running`];
    case "RUNTIME_STOPPING":
      return ["info", `Stopping ${engine} browser`];
    case "RUNTIME_STOPPED":
      return ["info", `${engine} browser stopped`];
    case "RUNTIME_CRASHED":
      return ["error", `${engine} browser crashed`];
    case "RUNTIME_FAILED":
      return ["error", `${engine} browser failed to start`];
    case "RUNTIME_RESTARTED":
      return ["success", `${engine} browser restarted`];
    case "RUNTIME_RECOVERED":
      return ["success", `${engine} browser recovered`];
  }
}

function sessionLabel(payload: SessionEventPayload): [ActivitySeverity, string] {
  switch (payload.type) {
    case "SESSION_CREATED":
      return ["info", "Session created"];
    case "SESSION_READY":
      return ["success", "Session ready"];
    case "SESSION_ACTIVE":
      return ["info", "Session active"];
    case "SESSION_IDLE":
      return ["info", "Session idle"];
    case "SESSION_INTERRUPTED":
      return ["error", "Session interrupted"];
    case "SESSION_RECOVERING":
      return ["warning", "Session recovering"];
    case "SESSION_RECOVERED":
      return ["success", "Session recovered"];
    case "SESSION_FAILED":
      return ["error", "Session failed"];
    case "SESSION_CLOSING":
      return ["info", "Session closing"];
    case "SESSION_CLOSED":
      return ["info", "Session closed"];
    case "PAGE_CREATED":
      return ["info", "New page opened"];
    case "PAGE_CLOSED":
      return ["info", "Page closed"];
    case "PAGE_UPDATED":
      return ["info", "Page updated"];
    case "PAGE_CRASHED":
      return ["error", "Page crashed"];
    case "BROWSER_EVENT":
      return ["info", "Browser event"];
  }
}

function networkLabel(payload: NetworkEventPayload): [ActivitySeverity, string] {
  switch (payload.type) {
    case "NETWORK_CONFIGURED":
      return ["info", "Network configuration saved"];
    case "NETWORK_TEST_STARTED":
      return ["info", "Connection test started"];
    case "NETWORK_TEST_COMPLETED":
      return [
        payload.state === "CONNECTED" ? "success" : "warning",
        payload.state === "CONNECTED"
          ? `Connection test passed${payload.latencyMs !== null ? ` (${payload.latencyMs} ms)` : ""}`
          : `Connection test reported ${payload.state.toLowerCase()}`,
      ];
    case "NETWORK_STATE_CHANGED":
      return [
        payload.state === "ERROR" ? "error" : "info",
        `Network state: ${payload.state.toLowerCase()}`,
      ];
  }
}

function automationLabel(payload: AutomationEventPayload): [ActivitySeverity, string] {
  switch (payload.type) {
    case "ACTION_STARTED":
      return ["info", "Automation action started"];
    case "ACTION_COMPLETED":
      return ["success", "Automation action completed"];
    case "ACTION_FAILED":
      return ["error", "Automation action failed"];
    case "ACTION_CANCELLED":
      return ["warning", "Automation action cancelled"];
    case "NAVIGATION_STARTED":
      return ["info", "Navigating..."];
    case "NAVIGATION_COMPLETED":
      return ["success", "Page loaded"];
    case "NAVIGATION_FAILED":
      return ["error", "Navigation failed"];
    case "DIALOG_OPENED":
      return ["warning", "Dialog opened in page"];
    case "DIALOG_CLOSED":
      return ["info", "Dialog closed"];
    case "CONSOLE_MESSAGE":
      return ["info", "Console message"];
    case "PAGE_ERROR":
      return ["error", "Page error"];
    case "DOWNLOAD_STARTED":
      return ["info", "Download started"];
    case "DOWNLOAD_FINISHED":
      return ["success", "Download finished"];
    case "NETWORK_REQUEST":
    case "NETWORK_RESPONSE":
      return ["info", "Network traffic observed"];
    case "PERMISSION_DENIED":
      return ["error", "Permission denied"];
  }
}

let eventsAttached = false;

/** Subscribes to all Keres event channels exactly once per session. */
export function initActivityFeed(): void {
  if (eventsAttached) return;
  eventsAttached = true;
  const store = useActivityStore.getState();

  void subscribeProfileEvents((payload) => {
    const [severity, label] = profileLabel(payload);
    store.record("profile", severity, label);
  });
  void subscribeRuntimeEvents((payload) => {
    const [severity, label] = runtimeLabel(payload);
    store.record("runtime", severity, label);
  });
  void subscribeSessionEvents((payload) => {
    const [severity, label] = sessionLabel(payload);
    store.record("session", severity, label);
  });
  void subscribeNetworkEvents((payload) => {
    const [severity, label] = networkLabel(payload);
    store.record("network", severity, label);
  });
  void subscribeAutomationEvents((payload) => {
    const [severity, label] = automationLabel(payload);
    store.record("automation", severity, label);
  });
}
