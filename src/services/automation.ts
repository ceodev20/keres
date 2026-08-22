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

/** Subscribes to engine-neutral automation events from the Rust runtime. */
export function subscribeAutomationEvents(
  handler: (payload: AutomationEventPayload) => void,
): Promise<() => void> {
  return listen<AutomationEventPayload>(AUTOMATION_EVENT_CHANNEL, (event) =>
    handler(event.payload),
  );
}
