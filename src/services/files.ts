import { invoke } from "@tauri-apps/api/core";

export interface FileEntry {
  name: string;
  isDir: boolean;
  size: number;
  modifiedMs: number;
}

export interface FilesList {
  /** Root-relative display path ("" = workspace root). */
  rel: string;
  entries: FileEntry[];
}

export function listFiles(rel?: string | null): Promise<FilesList> {
  return invoke("human_files_list", { rel: rel ?? null });
}

export function mkdir(rel: string | null, name: string): Promise<FilesList> {
  return invoke("human_files_mkdir", { rel: rel ?? null, name });
}

export function renameFile(rel: string, newName: string): Promise<FilesList> {
  return invoke("human_files_rename", { rel, newName });
}

export function deleteFile(rel: string): Promise<FilesList> {
  return invoke("human_files_delete", { rel });
}

/** Copy one saved file into another saved folder (folders move instead). */
export function copyFile(rel: string, destDir: string): Promise<FilesList> {
  return invoke("human_files_copy", { rel, destDir });
}

/** Move one saved file or folder into another saved folder. */
export function moveFile(rel: string, destDir: string): Promise<FilesList> {
  return invoke("human_files_move", { rel, destDir });
}

/** Icon key for a file name: folders, sheets, documents, media, archives,
 * code, or a plain file. Pure. */
export function fileKind(name: string): string {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (["csv", "xlsx", "xls", "tsv", "ods"].includes(ext)) return "sheet";
  if (["doc", "docx", "pdf", "txt", "md", "rtf", "odt", "ppt", "pptx"].includes(ext)) return "doc";
  if (["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico"].includes(ext)) return "image";
  if (["mp3", "wav", "ogg", "flac", "m4a"].includes(ext)) return "audio";
  if (["mp4", "webm", "mkv", "avi", "mov"].includes(ext)) return "video";
  if (["zip", "rar", "7z", "tar", "gz"].includes(ext)) return "archive";
  if (["json", "js", "ts", "tsx", "jsx", "html", "css", "xml", "yml", "yaml", "log"].includes(ext))
    return "code";
  return "file";
}

export function readTextFile(rel: string): Promise<{ content: string; truncated: boolean }> {
  return invoke("human_files_read_text", { rel });
}

/** Media bytes as base64 for inline viewing. */
export function readBytesFile(rel: string): Promise<{ mime: string; base64: string }> {
  return invoke("human_files_read_bytes", { rel });
}

/** PDF text for the inline preview (WebView2 cannot render PDF embeds). */
export function readPdfFile(rel: string): Promise<{
  pages: number;
  content: string;
  truncated: boolean;
}> {
  return invoke("human_files_pdf_text", { rel });
}

/** Open a workspace PDF in the system viewer. Backend allows PDFs only. */
export function openPdf(rel: string): Promise<void> {
  return invoke("human_files_open_pdf", { rel });
}

/** First grid of a spreadsheet for table preview. */
export function readSheetPreview(rel: string): Promise<{
  headers: string[];
  rows: string[][];
  totalRows: number;
  truncated: boolean;
}> {
  return invoke("human_files_sheet_preview", { rel });
}

/** A .docx read as plain text. */
export function readDocxText(rel: string): Promise<{ content: string; truncated: boolean }> {
  return invoke("human_files_docx_text", { rel });
}

/** How the Files page opens a file: inline media, PDF text + system viewer,
 * sheet table, document text, plain text, or not at all (honest). Pure. */
export function viewKind(name: string): "media" | "pdf" | "sheet" | "docx" | "text" | "none" {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (ext === "pdf") return "pdf";
  if (
    [
      "png",
      "jpg",
      "jpeg",
      "gif",
      "webp",
      "bmp",
      "svg",
      "mp3",
      "wav",
      "ogg",
      "flac",
      "m4a",
      "mp4",
      "webm",
      "mkv",
      "avi",
      "mov",
    ].includes(ext)
  )
    return "media";
  if (["xlsx", "xls", "ods", "csv", "tsv"].includes(ext)) return "sheet";
  if (["docx"].includes(ext)) return "docx";
  if (["txt", "md", "json", "log", "xml", "yml", "yaml", "html", "css", "js", "ts"].includes(ext))
    return "text";
  return "none";
}

/** Absolute path for a workspace file (for recorder steps, sandboxed). */
export function workspaceAbspath(rel: string): Promise<string> {
  return invoke("human_files_abspath", { rel });
}

/** Joins path segments with "/" (workspace-relative, never absolute). */
export function joinRel(base: string, name: string): string {
  return base ? `${base}/${name}` : name;
}

/** Human-readable file size. Pure. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GB`;
}

/** Write base64 bytes into the saved-files workspace (new file by default). */
export function writeBytesFile(rel: string, base64: string, overwrite = false): Promise<string> {
  return invoke("human_files_write_bytes", { rel, base64, overwrite });
}

export interface ImportPlanItem {
  name: string;
  sourceKind: string;
  size: number;
  targetRel: string;
  conflict: boolean;
  action: string;
}

export interface ImportPlan {
  destination: string;
  totalFiles: number;
  totalBytes: number;
  items: ImportPlanItem[];
  skipped: Array<{ name: string; reason: string }>;
}

export interface ImportResult {
  destination: string;
  imported: number;
  skipped: number;
  failed: number;
  items: Array<{ targetRel: string; status: string; size: number; error: string | null }>;
}

export type ImportConflictMode = "keep_both" | "replace" | "skip";

export function importPlan(
  paths: string[],
  destDir: string | null,
  conflict: ImportConflictMode = "keep_both",
): Promise<ImportPlan> {
  return invoke("human_files_import_plan", { paths, destDir, conflict });
}

export function importApply(
  paths: string[],
  destDir: string | null,
  conflict: ImportConflictMode = "keep_both",
): Promise<ImportResult> {
  return invoke("human_files_import_apply", { paths, destDir, conflict });
}

/** Copy a saved file to a user-chosen absolute destination. */
export function exportFile(rel: string, destination: string, overwrite = false): Promise<void> {
  return invoke("human_files_export", { rel, destination, overwrite });
}

/** Reveal a saved file's containing folder in the OS file explorer. */
export function revealFile(rel: string): Promise<void> {
  return invoke("human_files_reveal", { rel });
}
