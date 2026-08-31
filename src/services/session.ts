import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  CreateSessionRequest,
  PageModel,
  SessionDescriptor,
  SessionEventPayload,
  SessionPermissions,
  SessionOwner,
} from "../types";

export const SESSION_EVENT_CHANNEL = "session://event";

export function createSession(request: CreateSessionRequest): Promise<SessionDescriptor> {
  return invoke("session_create", { request });
}

export function getSession(sessionId: string): Promise<SessionDescriptor> {
  return invoke("session_get", { sessionId });
}

export function listSessions(): Promise<SessionDescriptor[]> {
  return invoke("session_list");
}

export function closeSession(sessionId: string): Promise<void> {
  return invoke("session_close", { sessionId });
}

export function listPages(sessionId: string): Promise<PageModel[]> {
  return invoke("session_pages", { sessionId });
}

export function createPage(sessionId: string): Promise<PageModel> {
  return invoke("session_create_page", { sessionId });
}

export function closePage(sessionId: string, pageId: string): Promise<void> {
  return invoke("session_close_page", { sessionId, pageId });
}

export function activatePage(sessionId: string, pageId: string): Promise<void> {
  return invoke("session_activate_page", { sessionId, pageId });
}

export function permissionsForOwner(owner: SessionOwner): Promise<SessionPermissions> {
  return invoke("session_permissions_for_owner", { owner });
}

/** Subscribes to engine-neutral session and page events from the Rust runtime. */
export function subscribeSessionEvents(
  handler: (payload: SessionEventPayload) => void,
): Promise<() => void> {
  return listen<SessionEventPayload>(SESSION_EVENT_CHANNEL, (event) => handler(event.payload));
}
