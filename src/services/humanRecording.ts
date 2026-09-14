import { invoke } from "@tauri-apps/api/core";

import type { HumanPlaybackResult, HumanRecording } from "../types";

export function listHumanRecordings(): Promise<HumanRecording[]> {
  return invoke("human_recording_list");
}

export function getHumanRecording(recordingId: string): Promise<HumanRecording> {
  return invoke("human_recording_get", { recordingId });
}

export function saveHumanRecording(recording: HumanRecording): Promise<HumanRecording> {
  return invoke("human_recording_save", { recording });
}

export function deleteHumanRecording(recordingId: string): Promise<boolean> {
  return invoke("human_recording_delete", { recordingId });
}

export function replayHumanRecording(
  recordingId: string,
  profileId?: string | null,
): Promise<HumanPlaybackResult> {
  return invoke("human_recording_replay", { recordingId, profileId });
}

export function replayHumanDraft(
  profileId: string,
  steps: import("../types").HumanStep[],
  name?: string | null,
  aiFixBudget?: number | null,
): Promise<HumanPlaybackResult> {
  return invoke("human_recording_replay_draft", {
    profileId,
    steps,
    name: name ?? null,
    aiFixBudget: aiFixBudget ?? null,
  });
}

export function getCaptureScript(): Promise<string> {
  return invoke("human_recording_capture_script");
}

export function getDrainScript(): Promise<string> {
  return invoke("human_recording_drain_script");
}

export function getExtractPreviewScript(selector: string, attribute: string): Promise<string> {
  return invoke("human_recording_extract_preview_script", { selector, attribute });
}

export function getHighlightScript(selector: string): Promise<string> {
  return invoke("human_recording_highlight_script", { selector });
}

export function aiClean(request: {
  rawText: string;
  prompt: string;
  format: string;
}): Promise<string> {
  return invoke("human_ai_clean", { request });
}

export function aiRun(request: {
  prompt: string;
  variables: Record<string, string>;
  provider?: string | null;
  model?: string | null;
  outputVars?: string | null;
  /** Preview-side copy of the step's delete toggle. Absent = off. */
  allowDestructive?: boolean | null;
  /** Profile in context (local-data questions answer about it). */
  profileId?: string | null;
  /** Live recorder page: unlocks page tools in preview (same as replay). */
  sessionId?: string | null;
  pageId?: string | null;
}): Promise<{
  output: string;
  vars: Record<string, string>;
  connectorCalls?: string[];
  pageAttached: boolean;
  pageAttachNote?: string | null;
  /** Replay steps materialized from the AI's browser actions (lossless-only). */
  materializedSteps?: MaterializedStep[];
}> {
  return invoke("human_ai_run", { request });
}

/** One replay step converted from an AI-performed browser action. */
export interface MaterializedStep {
  kind: string;
  url?: string | null;
  selector?: string | null;
  locator?: unknown | null;
  value?: string | null;
  key?: string | null;
  meta?: Record<string, string> | null;
  variable?: string | null;
  attribute?: string | null;
}

export function filePreview(
  path: string,
): Promise<{ path: string; name: string; format: string; content: string }> {
  return invoke("human_file_preview", { path });
}

export function saveExtractFile(request: {
  content: string;
  format: string;
  filename?: string | null;
}): Promise<{ path: string; bytes: number }> {
  return invoke("human_save_extract_file", { request });
}
