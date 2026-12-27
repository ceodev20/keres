import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type { HumanStep } from "../types";

export const AUTHORING_EVENT_CHANNEL = "workflow-authoring://event";

export interface AuthoringCaptureBinding {
  driver?: string;
  sessionId?: string;
  pageId?: string;
  status?: string;
  profileId?: string;
  startUrl?: string | null;
}

export interface AuthoringDraft {
  draftId: string;
  workspaceId?: string;
  name?: string;
  goal?: string;
  profileId?: string | null;
  steps?: HumanStep[];
  variables?: unknown[];
  revision?: number;
  modesUsed?: string[];
  capture?: AuthoringCaptureBinding | null;
  owner?: {
    kind?: string;
    connectionId?: string | null;
    clientLabel?: string | null;
  };
  savedWorkflowId?: string | null;
}

export interface AuthoringEvent {
  event: string;
  workspaceId?: string;
  reason?: string;
  draft?: AuthoringDraft;
  capture?: AuthoringCaptureBinding | null;
  jobId?: string;
  error?: string;
}

export function subscribeAuthoringEvents(
  handler: (event: AuthoringEvent) => void,
): Promise<() => void> {
  return listen<AuthoringEvent>(AUTHORING_EVENT_CHANNEL, (event) => handler(event.payload));
}

export function getAuthoringDraft(draftId: string): Promise<{ draft: AuthoringDraft }> {
  return invoke("workflow_authoring_draft_get", { draftId });
}

export function listAuthoringDrafts(): Promise<{ drafts: AuthoringDraft[] }> {
  return invoke("workflow_authoring_draft_list");
}

export function updateAuthoringDraft(
  draftId: string,
  expectedRevision: number | null,
  patch: Record<string, unknown>,
): Promise<{ draft: AuthoringDraft }> {
  return invoke("workflow_authoring_draft_update", {
    draftId,
    expectedRevision,
    patch,
  });
}

export function updateAuthoringDraftSteps(
  draftId: string,
  expectedRevision: number | null,
  steps: HumanStep[],
): Promise<{ draft: AuthoringDraft }> {
  return invoke("workflow_authoring_draft_update_steps", {
    draftId,
    expectedRevision,
    steps,
  });
}

export function controlAuthoringCapture(
  draftId: string,
  action: "pause" | "resume" | "stop",
): Promise<{ draft: AuthoringDraft }> {
  return invoke("workflow_authoring_capture_control", { draftId, action });
}
