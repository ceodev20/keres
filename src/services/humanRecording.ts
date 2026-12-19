import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  CompiledTask,
  HumanPlaybackResult,
  HumanRecording,
  HumanReplayProgress,
  MaterializedStep,
  PromotedCandidate,
  PromotedCopy,
  ScriptGenerateResult,
  ScriptVerifyResult,
} from "../types";

export type { MaterializedStep };

export const HUMAN_REPLAY_PROGRESS_CHANNEL = "human-replay://progress";

/** Backend sentence marking a user-stopped run — not a failure. Must match the Rust constant. */
export const REPLAY_STOPPED_MESSAGE = "Replay stopped by the user.";

export function listHumanRecordings(): Promise<HumanRecording[]> {
  return invoke("human_recording_list");
}

export function getHumanRecording(recordingId: string): Promise<HumanRecording> {
  return invoke("human_recording_get", { recordingId });
}

/** Fetches the unified compiled replay plan (step modes + value provenance). */
export function getHumanCompiledRecording(recordingId: string): Promise<CompiledTask> {
  return invoke("human_recording_compiled", { recordingId });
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
  runId?: string | null,
): Promise<HumanPlaybackResult> {
  return invoke("human_recording_replay", {
    recordingId,
    profileId,
    runId: runId ?? null,
  });
}

export function replayHumanDraft(
  profileId: string,
  steps: import("../types").HumanStep[],
  name?: string | null,
  aiFixBudget?: number | null,
  runId?: string | null,
): Promise<HumanPlaybackResult> {
  return invoke("human_recording_replay_draft", {
    profileId,
    steps,
    name: name ?? null,
    aiFixBudget: aiFixBudget ?? null,
    runId: runId ?? null,
  });
}

/** Asks a running replay to stop at the next safe point (between steps). */
export function cancelReplay(runId: string): Promise<boolean> {
  return invoke("human_recording_cancel_replay", { runId });
}

/** Subscribes to live replay progress; the caller filters by its own runId. */
export function subscribeReplayProgress(
  handler: (progress: HumanReplayProgress) => void,
): Promise<() => void> {
  return listen<HumanReplayProgress>(HUMAN_REPLAY_PROGRESS_CHANNEL, (event) =>
    handler(event.payload),
  );
}

export function getCaptureScript(): Promise<string> {
  return invoke("human_recording_capture_script");
}

export function getDrainScript(): Promise<string> {
  return invoke("human_recording_drain_script");
}

export function getPauseScript(): Promise<string> {
  return invoke("human_recording_pause_script");
}

export function getResumeScript(): Promise<string> {
  return invoke("human_recording_resume_script");
}

export function getClearCaptureScript(): Promise<string> {
  return invoke("human_recording_clear_capture_script");
}

/**
 * Updates the in-page pill state (step count, paused/recording). The values
 * are JSON-encoded primitives only; no user text or page data is injected.
 */
export function overlayStateScript(state: {
  recording: boolean;
  paused: boolean;
  steps: number;
  tokens?: Array<{ label: string; token: string }>;
  channels?: import("../types").DeliveryChannel[];
}): string {
  return `(() => { window.__keresRecorderState = ${JSON.stringify(state)}; try { if (window.__keresOverlayUpdate) window.__keresOverlayUpdate(); } catch (_) {} return "ok"; })()`;
}

export function getExtractPreviewScript(selector: string, attribute: string): Promise<string> {
  return invoke("human_recording_extract_preview_script", { selector, attribute });
}

export function getHighlightScript(selector: string): Promise<string> {
  return invoke("human_recording_highlight_script", { selector });
}

/** Authoring gate for Script steps: runs the candidate against live inputs. */
export function verifyScriptSource(
  source: string,
  vars?: Record<string, string>,
  expected?: string,
  sessionId?: string | null,
  pageId?: string | null,
): Promise<ScriptVerifyResult> {
  return invoke("human_script_verify", {
    source,
    vars: vars ?? null,
    expected: expected ?? null,
    sessionId: sessionId ?? null,
    pageId: pageId ?? null,
  });
}

/** Plain English → Rhai draft (AI writes internally, user verifies after). */
export interface ScriptGenerateContext {
  currentSource?: string;
  mode?: "create" | "refine";
  history?: Array<{ prompt: string; status: string; error?: string }>;
  lastError?: string;
  batchMode?: boolean;
  targetSelector?: string | null;
  targetScope?: "element" | "page" | "none";
  targetSnapshot?: import("./pagePicker").PickedElement | null;
  liveBrowser?: boolean;
}

/** Plain English ? Rhai draft. Passing the current source makes this a refinement. */
export function generateScriptSource(
  prompt: string,
  vars?: Record<string, string>,
  sessionId?: string | null,
  pageId?: string | null,
  profileId?: string | null,
  context?: ScriptGenerateContext,
): Promise<ScriptGenerateResult> {
  return invoke("human_script_generate", {
    request: {
      prompt,
      variables: vars ?? {},
      sessionId: sessionId ?? null,
      pageId: pageId ?? null,
      profileId: profileId ?? null,
      currentSource: context?.currentSource ?? null,
      mode: context?.mode ?? null,
      history: context?.history ?? [],
      lastError: context?.lastError ?? null,
      batchMode: context?.batchMode ?? false,
      targetSelector: context?.targetSelector ?? null,
      targetScope: context?.targetScope ?? null,
      targetSnapshot: context?.targetSnapshot ?? null,
      liveBrowser: context?.liveBrowser ?? false,
    },
  });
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
  /** Saved-file names attached to this step — the model works these files. */
  files?: string[] | null;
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

/** Promotion verdicts from the latest successful replay ("Save actions as steps"). */
export function promotePreview(recordingId: string): Promise<PromotedCandidate[]> {
  return invoke("human_recording_promote_preview", { recordingId });
}

/** Saves a "(cached)" copy with one AI step replaced by verified steps. */
export function promoteApply(recordingId: string, stepSeq: number): Promise<PromotedCopy> {
  return invoke("human_recording_promote_apply", { recordingId, stepSeq });
}

export function filePreview(
  path: string,
): Promise<{ path: string; name: string; format: string; content: string }> {
  return invoke("human_file_preview", { path });
}

export interface MappedPreview {
  excerpt: string;
  truncated: boolean;
  totalRows: number;
  boundVars: string[];
  sample: Record<string, string>;
}

/** What mapped variables will actually hold (same parsers as replay). */
export function mappedFilePreview(request: {
  path: string;
  format?: string | null;
  mode?: string | null;
  line?: number | null;
  mapping?: Record<string, string> | null;
  rowVar?: string | null;
}): Promise<MappedPreview> {
  return invoke("human_file_mapped_preview", {
    path: request.path,
    format: request.format ?? null,
    mode: request.mode ?? null,
    line: request.line ?? null,
    mapping: request.mapping ?? null,
    rowVar: request.rowVar ?? null,
  });
}

export function saveExtractFile(request: {
  content: string;
  format: string;
  filename?: string | null;
}): Promise<{ path: string; bytes: number }> {
  return invoke("human_save_extract_file", { request });
}

/** Copy a user-picked OS file into the AI workspace; returns the workspace name to use. */
export function stageUploadFile(path: string): Promise<{ name: string; bytes: number }> {
  return invoke("human_stage_upload_file", { path });
}

/**
 * Live record mirroring (copy/paste act on the page the moment their step
 * is added). Internal recorder hands — no UI buttons read the clipboard.
 * Content is never logged here; it routinely holds secrets.
 */
export function readClipboardText(): Promise<string | null> {
  return invoke("human_clipboard_read");
}

export function writeClipboardText(text: string): Promise<void> {
  return invoke("human_clipboard_write", { text });
}

/** Absolute path for a staged workspace file (live upload mirror). */
export function resolveUploadPath(name: string): Promise<string> {
  return invoke("human_resolve_upload_path", { name });
}

export interface LiveTab {
  pageId: string;
  url: string;
  title: string;
  active: boolean;
}

/** Drivable tabs, most-recently-active first (recorder working-tab picker). */
export function liveTabs(sessionId: string): Promise<LiveTab[]> {
  return invoke("human_live_tabs", { sessionId });
}

/**
 * Continues where a replay left off: adopts its final tab as the recorder's
 * working page and refreshes live values — no tab-switch step needed just
 * to keep recording. Unknown tabs register under their page title so every
 * tool targets them by name immediately. Best-effort: returns the adopted
 * display name, or null when there is nothing (usable) to adopt. The draft
 * store travels as a parameter so this service never imports UI state.
 */
export async function adoptReplayFinalPage(args: {
  sessionId: string | null;
  finalPageId?: string | null;
  variables?: Record<string, string> | null;
  varValues: Record<string, string>;
  tabNames: Record<string, string>;
  registerTab: (pageId: string, tag: string | null) => void;
  setActivePageId: (id: string | null) => void;
  setVarValues: (map: Record<string, string>) => void;
}): Promise<string | null> {
  if (args.variables && typeof args.variables === "object") {
    args.setVarValues({ ...args.varValues, ...args.variables });
  }
  const { sessionId, finalPageId } = args;
  if (!sessionId || !finalPageId) return null;
  try {
    const { listPages } = await import("./session");
    const pages = await listPages(sessionId);
    const found = pages.find((page) => page.pageId === finalPageId) ?? null;
    if (!found) return null;
    const title = found.title?.trim() ? found.title.trim().slice(0, 24) : null;
    const name = args.tabNames[found.pageId] ?? title ?? found.pageId;
    if (!args.tabNames[found.pageId]) {
      args.registerTab(found.pageId, title);
    }
    args.setActivePageId(found.pageId);
    return name;
  } catch {
    return null;
  }
}
