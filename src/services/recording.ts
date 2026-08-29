import { invoke } from "@tauri-apps/api/core";

import type { ExecutionDescriptor, TaskRecording } from "../types";

/** Lists compiled task recordings, newest first. */
export function listRecordings(): Promise<TaskRecording[]> {
  return invoke("recording_list");
}

export function getRecording(recordingId: string): Promise<TaskRecording> {
  return invoke("recording_get", { recordingId });
}

export function deleteRecording(recordingId: string): Promise<boolean> {
  return invoke("recording_delete", { recordingId });
}

/** Replays a compiled recording LLM-free in a background worker. */
export function replayRecording(recordingId: string): Promise<ExecutionDescriptor> {
  return invoke("recording_replay", { recordingId });
}
