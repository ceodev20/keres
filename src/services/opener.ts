import { openUrl } from "@tauri-apps/plugin-opener";

export interface OpenResult {
  /** True when a browser/tab was most likely opened. */
  ok: boolean;
  /** Which path succeeded or was tried last: system browser vs new tab. */
  method: "system" | "tab" | "none";
  /** Human-readable reason when `ok` is false (surfaced in the UI). */
  error?: string;
}

/**
 * Opens an https URL outside the app. Tries the Tauri system-browser opener
 * first, then a plain new-tab open (covers web previews where Tauri IPC is
 * absent). Never throws — returns the reason so the UI can say what happened
 * instead of silently doing nothing.
 */
export async function tryOpenExternalUrl(url: string): Promise<OpenResult> {
  const clean = url.trim();
  if (!/^https:\/\//i.test(clean)) {
    return { ok: false, method: "none", error: "not a secure (https) link" };
  }
  try {
    await openUrl(clean);
    return { ok: true, method: "system" };
  } catch (systemError) {
    const reason = systemError instanceof Error ? systemError.message : String(systemError);
    try {
      const opened = window.open(clean, "_blank", "noopener,noreferrer");
      if (opened) return { ok: true, method: "tab" };
      return {
        ok: false,
        method: "none",
        error: `system open failed (${reason || "blocked"}) and the browser blocked a new tab too`,
      };
    } catch {
      return {
        ok: false,
        method: "none",
        error: `system open failed (${reason || "blocked"})`,
      };
    }
  }
}

/**
 * Opens an https URL in the system browser (Tauri opener plugin), falling
 * back to a new tab. Returns false when blocked or failed — callers fall
 * back to copy-to-clipboard, so a sign-in link is never a dead end.
 */
export async function openExternalUrl(url: string): Promise<boolean> {
  return (await tryOpenExternalUrl(url)).ok;
}

/** Copies text to the clipboard. False when unavailable (never throws). */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
