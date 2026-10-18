import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  ActionResult,
  AutomationCapabilities,
  AutomationEventPayload,
  AutomationOperation,
  AutomationRequest,
  DialogInfo,
} from "../types";

export const AUTOMATION_EVENT_CHANNEL = "automation://event";

export function executeAutomation(request: AutomationRequest): Promise<ActionResult> {
  return invoke("automation_execute", { request });
}

export function getAutomationCapabilities(sessionId: string): Promise<AutomationCapabilities> {
  return invoke("automation_capabilities", { sessionId });
}

export function openAutomationDialogs(sessionId: string): Promise<DialogInfo[]> {
  return invoke("automation_open_dialogs", { sessionId });
}

export function cancelAutomation(actionId: string): Promise<void> {
  return invoke("automation_cancel", { actionId });
}

/** Convenience: build a request and execute it in one call. */
export function runAutomation(
  sessionId: string,
  operation: AutomationOperation,
): Promise<ActionResult> {
  return executeAutomation({ sessionId, actionId: null, operation });
}

/**
 * Same as {@link runAutomation} but gives up after `timeoutMs` and rejects.
 * Tauri invokes never time out on their own: when the browser wedges (modal
 * dialog, dead renderer), the backend holds the call up to its own command
 * ceiling while the UI awaits a promise that cannot settle — every poll
 * cycle then piles another dead promise behind it and the app feels hooked.
 * Poll paths (drain, picker, tab lists) use this so a stuck page costs one
 * skipped cycle, never the recorder. The backend call still finishes on its
 * own; only the waiter is released.
 */
export function runAutomationSoon(
  sessionId: string,
  operation: AutomationOperation,
  timeoutMs = 15000,
): Promise<ActionResult> {
  let timer: number | null = null;
  const timeout = new Promise<never>((_, reject) => {
    timer = window.setTimeout(() => {
      reject(new Error(`automation timed out after ${timeoutMs}ms`));
    }, timeoutMs);
  });
  return Promise.race([runAutomation(sessionId, operation), timeout]).finally(() => {
    if (timer != null) window.clearTimeout(timer);
  });
}

/** Subscribes to engine-neutral automation events from the Rust runtime. */
export function subscribeAutomationEvents(
  handler: (payload: AutomationEventPayload) => void,
): Promise<() => void> {
  return listen<AutomationEventPayload>(AUTOMATION_EVENT_CHANNEL, (event) =>
    handler(event.payload),
  );
}
