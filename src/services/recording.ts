import { invoke } from "@tauri-apps/api/core";

import type { CompiledTask, ExecutionDescriptor, TaskRecording } from "../types";

/** Lists compiled task recordings, newest first. */
export function listRecordings(): Promise<TaskRecording[]> {
  return invoke("recording_list");
}

/** Fetches the compiled replay plan (step modes + value provenance). */
export function getCompiledRecording(recordingId: string): Promise<CompiledTask> {
  return invoke("recording_compiled", { recordingId });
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
