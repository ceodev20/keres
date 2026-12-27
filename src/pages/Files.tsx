export function Files() {
  const [mode, setModeState] = useState<"local" | "cloud">(() =>
    new URLSearchParams(window.location.search).get("tab") === "cloud" ? "cloud" : "local",
  );
  const setMode = (next: "local" | "cloud") => {
    setModeState(next);
    const url = new URL(window.location.href);
    if (next === "cloud") url.searchParams.set("tab", "cloud");
    else url.searchParams.delete("tab");
    window.history.replaceState({}, "", url);
  };
  return (
    <div className="space-y-4" data-testid="files-page">
      <div className="inline-flex rounded-xl border border-line bg-surface p-1 text-xs">
        <button
          type="button"
          onClick={() => setMode("local")}
          className={`rounded-lg px-3 py-1.5 font-medium ${
            mode === "local" ? "bg-surface2 text-text" : "text-muted hover:text-text"
          }`}
          data-testid="files-tab-local"
        >
          This device
        </button>
        <button
          type="button"
          onClick={() => setMode("cloud")}
          className={`rounded-lg px-3 py-1.5 font-medium ${
            mode === "cloud" ? "bg-surface2 text-text" : "text-muted hover:text-text"
          }`}
          data-testid="files-tab-cloud"
        >
          Cloud
        </button>
      </div>
      {mode === "local" ? <LocalFiles /> : <CloudFilesPanel />}
    </div>
  );
}
import { useCallback, useEffect, useState } from "react";
import {
  ChevronRight,
  Copy,
  Download,
  Folder,
  FolderOpen,
  FolderPlus,
  Home,
  Loader2,
  Move,
  Pencil,
  Trash2,
  Upload,
} from "lucide-react";

import { CloudFilesPanel } from "../components/CloudFilesPanel";
import { EmptyState } from "../components/EmptyState";
import { FileKindIcon } from "../components/FileKindIcon";
import { ConfirmDialog, Modal, toast } from "../components/ui";
import { WorkspaceFilePicker } from "../components/WorkspaceFilePicker";
import {
  copyFile,
  deleteFile,
  exportFile,
  formatSize,
  importApply,
  importPlan,
  joinRel,
  listFiles,
  mkdir,
  moveFile,
  openPdf,
  readBytesFile,
  readDocxText,
  readPdfFile,
  readSheetPreview,
  readTextFile,
  renameFile,
  revealFile,
  viewKind,
  type FileEntry,
  type ImportConflictMode,
  type ImportPlan,
} from "../services/files";

/**
 * Saved files: the AI workspace on disk, browsable. One root, folders and
 * files, plain operations (new folder, rename, delete with verify, text
 * preview, upload). Everything here is also reachable to recorder steps by
 * file name — what you see is what the AI sees.
 */
function LocalFiles() {
  const [rel, setRel] = useState("");
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [newFolder, setNewFolder] = useState(false);
  const [folderName, setFolderName] = useState("");
  const [renaming, setRenaming] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [deleting, setDeleting] = useState<FileEntry | null>(null);
  const [previewing, setPreviewing] = useState<
    | { name: string; kind: "text"; content: string }
    | { name: string; kind: "media"; mime: string; base64: string }
    | {
        name: string;
        kind: "pdf";
        pages: number;
        content: string;
        truncated: boolean;
      }
    | { name: string; kind: "sheet"; headers: string[]; rows: string[][]; note: string }
    | null
  >(null);
  const [dragActive, setDragActive] = useState(false);
  const [importReview, setImportReview] = useState<{
    paths: string[];
    plan: ImportPlan;
    conflict: ImportConflictMode;
    busy: boolean;
  } | null>(null);
  // Copy/move: the entry plus which operation, then a folder picker.
  const [relocating, setRelocating] = useState<{
    entry: FileEntry;
    mode: "copy" | "move";
  } | null>(null);

  const load = useCallback(async (target: string) => {
    setLoading(true);
    setError(null);
    try {
      const res = await listFiles(target || null);
      setRel(res.rel);
      setEntries(res.entries);
    } catch (e) {
      setError(String((e as Error)?.message ?? e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load("");
  }, [load]);

  const crumbs = rel ? rel.split("/").filter(Boolean) : [];

  const handleMkdir = async () => {
    const name = folderName.trim();
    if (!name) return;
    try {
      const res = await mkdir(rel || null, name);
      setRel(res.rel);
      setEntries(res.entries);
      setNewFolder(false);
      setFolderName("");
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 160));
    }
  };

  const handleRename = async (entry: FileEntry) => {
    const name = renameValue.trim();
    if (!name || name === entry.name) {
      setRenaming(null);
      return;
    }
    try {
      const res = await renameFile(joinRel(rel, entry.name), name);
      setRel(res.rel);
      setEntries(res.entries);
      setRenaming(null);
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 160));
    }
  };

  const handleDelete = async () => {
    if (!deleting) return;
    try {
      const res = await deleteFile(joinRel(rel, deleting.name));
      setRel(res.rel);
      setEntries(res.entries);
      toast("success", `Deleted ${deleting.name}`);
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 160));
    } finally {
      setDeleting(null);
    }
  };

  const handlePreview = async (entry: FileEntry) => {
    const path = joinRel(rel, entry.name);
    try {
      const kind = viewKind(entry.name);
      if (kind === "media") {
        const res = await readBytesFile(path);
        setPreviewing({ name: entry.name, kind: "media", mime: res.mime, base64: res.base64 });
      } else if (kind === "pdf") {
        const res = await readPdfFile(path);
        setPreviewing({
          name: entry.name,
          kind: "pdf",
          pages: res.pages,
          content: res.content,
          truncated: res.truncated,
        });
      } else if (kind === "sheet") {
        const res = await readSheetPreview(path);
        setPreviewing({
          name: entry.name,
          kind: "sheet",
          headers: res.headers,
          rows: res.rows,
          note: `${res.totalRows} row${res.totalRows === 1 ? "" : "s"}${res.truncated ? " · showing first 200" : ""}`,
        });
      } else if (kind === "docx") {
        const res = await readDocxText(path);
        setPreviewing({
          name: entry.name,
          kind: "text",
          content: res.content + (res.truncated ? "\n… (truncated preview)" : ""),
        });
      } else if (kind === "text") {
        const res = await readTextFile(path);
        setPreviewing({
          name: entry.name,
          kind: "text",
          content: res.content + (res.truncated ? "\n… (truncated preview)" : ""),
        });
      } else {
        toast("info", `${entry.name}: no inline viewer — recorder and AI steps can still use it.`);
      }
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 160));
    }
  };

  const handleOpenPdf = async (name: string) => {
    try {
      await openPdf(joinRel(rel, name));
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 160));
    }
  };

  const handleExport = async (entry: FileEntry) => {
    try {
      const mod: unknown = await import("@tauri-apps/plugin-dialog");
      const dlg = mod as {
        save: (opts: unknown) => Promise<string | null>;
      };
      const key = "keres.files.lastExportDir";
      const last = window.localStorage.getItem(key) ?? "";
      const defaultPath = last ? `${last}/${entry.name}` : entry.name;
      const picked = await dlg.save({ defaultPath });
      if (!picked) return;
      await exportFile(joinRel(rel, entry.name), picked, true);
      const slash = Math.max(picked.lastIndexOf("/"), picked.lastIndexOf("\\"));
      if (slash > 0) window.localStorage.setItem(key, picked.slice(0, slash));
      toast("success", `Saved a copy of ${entry.name}`);
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 160));
    }
  };

  const handleReveal = async (entry: FileEntry) => {
    try {
      await revealFile(joinRel(rel, entry.name));
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 160));
    }
  };

  const handleRelocate = async (destDirRel: string) => {
    if (!relocating) return;
    const { entry, mode } = relocating;
    try {
      const res =
        mode === "copy"
          ? await copyFile(joinRel(rel, entry.name), destDirRel)
          : await moveFile(joinRel(rel, entry.name), destDirRel);
      // The backend returns the destination listing — follow it so the user
      // sees where the file landed.
      setRel(res.rel);
      setEntries(res.entries);
      toast("success", `${mode === "copy" ? "Copied" : "Moved"} ${entry.name}`);
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 160));
    } finally {
      setRelocating(null);
    }
  };

  /** Document families Keres works with: sheets the recorder reads/writes,
   * text the AI and preview read, office files uploads carry by name. */
  const UPLOAD_FILTERS = [
    {
      name: "Documents",
      extensions: [
        "txt",
        "md",
        "csv",
        "tsv",
        "json",
        "xlsx",
        "xls",
        "ods",
        "doc",
        "docx",
        "pdf",
        "rtf",
        "odt",
        "ppt",
        "pptx",
        "png",
        "jpg",
        "jpeg",
      ],
    },
    { name: "All files", extensions: ["*"] },
  ];

  const reviewImport = useCallback(
    async (paths: string[], conflict: ImportConflictMode = "keep_both") => {
      if (!paths.length) return;
      try {
        const plan = await importPlan(paths, rel || null, conflict);
        if (plan.items.length === 0 && plan.skipped.length === 0) {
          toast("info", "Nothing to import.");
          return;
        }
        setImportReview({ paths, plan, conflict, busy: false });
      } catch (e) {
        toast("error", String((e as Error)?.message ?? e).slice(0, 200));
      }
    },
    [rel],
  );

  const handleImportPick = async (folder: boolean) => {
    try {
      const mod: unknown = await import("@tauri-apps/plugin-dialog");
      const dlg = mod as { open: (opts: unknown) => Promise<string | string[] | null> };
      const picked = folder
        ? await dlg.open({ multiple: true, directory: true })
        : await dlg.open({ multiple: true, filters: UPLOAD_FILTERS });
      const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
      await reviewImport(paths);
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 200));
    }
  };

  const applyImport = async () => {
    if (!importReview) return;
    setImportReview({ ...importReview, busy: true });
    try {
      const result = await importApply(importReview.paths, rel || null, importReview.conflict);
      const parts = [
        `${result.imported} imported`,
        result.skipped ? `${result.skipped} skipped` : "",
        result.failed ? `${result.failed} failed` : "",
      ].filter(Boolean);
      toast(result.failed ? "error" : "success", parts.join(", "));
      setImportReview(null);
      await load(rel);
    } catch (e) {
      toast("error", String((e as Error)?.message ?? e).slice(0, 200));
      setImportReview({ ...importReview, busy: false });
    }
  };

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void (async () => {
      try {
        const mod: unknown = await import("@tauri-apps/api/webview");
        const webview = mod as {
          getCurrentWebview: () => {
            onDragDropEvent: (
              handler: (event: { payload: { type: string; paths?: string[] } }) => void,
            ) => Promise<() => void>;
          };
        };
        unlisten = await webview.getCurrentWebview().onDragDropEvent((event) => {
          if (event.payload.type === "enter" || event.payload.type === "over") {
            setDragActive(true);
            return;
          }
          setDragActive(false);
          if (event.payload.type === "drop" && event.payload.paths?.length) {
            void reviewImport(event.payload.paths);
          }
        });
      } catch {
        // Drag/drop is a progressive enhancement; the picker always works.
      }
    })();
    return () => unlisten?.();
  }, [reviewImport]);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h1 className="text-lg font-semibold text-text">Saved files</h1>
          <p className="text-xs text-muted">
            The AI workspace: import files from your computer, then workflows, scripts, and AI steps
            can use them by workspace-relative name. Host paths are never exposed.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => {
              setNewFolder(true);
              setFolderName("");
            }}
            className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
            data-testid="files-new-folder"
          >
            <FolderPlus size={13} /> New folder
          </button>
          <button
            type="button"
            onClick={() => void handleImportPick(true)}
            className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
            data-testid="files-import-folder"
          >
            <FolderOpen size={13} /> Import folder
          </button>
          <button
            type="button"
            onClick={() => void handleImportPick(false)}
            className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
            data-testid="files-upload"
          >
            <Upload size={13} /> Import files
          </button>
        </div>
      </div>

      {dragActive ? (
        <div
          className="pointer-events-none fixed inset-4 z-50 flex items-center justify-center rounded-2xl border-2 border-dashed border-brand-500 bg-surface/95 text-sm font-medium text-text shadow-xl"
          data-testid="files-drop-overlay"
        >
          Drop files or folders to import into {rel ? `/${rel}` : "the workspace root"}
        </div>
      ) : null}

      <nav aria-label="Location" className="flex flex-wrap items-center gap-1 text-xs">
        <button
          type="button"
          onClick={() => void load("")}
          className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-muted hover:bg-surface2 hover:text-text"
          title="Workspace root"
        >
          <Home size={13} />
        </button>
        {crumbs.map((crumb, i) => (
          <span key={crumb} className="inline-flex items-center gap-1">
            <ChevronRight size={12} className="text-faint" aria-hidden="true" />
            <button
              type="button"
              onClick={() => void load(crumbs.slice(0, i + 1).join("/"))}
              className={`rounded-lg px-2 py-1 hover:bg-surface2 hover:text-text ${
                i === crumbs.length - 1 ? "font-medium text-text" : "text-muted"
              }`}
            >
              {crumb}
            </button>
          </span>
        ))}
      </nav>

      {error ? (
        <p className="rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-danger">
          {error}
        </p>
      ) : null}

      {newFolder ? (
        <div className="flex items-center gap-2 rounded-xl border border-line bg-surface2/50 p-3">
          <Folder size={14} className="shrink-0 text-faint" aria-hidden="true" />
          <input
            autoFocus
            value={folderName}
            onChange={(e) => setFolderName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleMkdir();
              if (e.key === "Escape") setNewFolder(false);
            }}
            placeholder="Folder name"
            className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            data-testid="files-folder-name"
          />
          <button
            type="button"
            onClick={() => void handleMkdir()}
            disabled={!folderName.trim()}
            className="rounded-xl bg-brand-500 px-3 py-2 text-xs font-medium text-white disabled:opacity-40"
          >
            Create
          </button>
          <button
            type="button"
            onClick={() => setNewFolder(false)}
            className="text-[11px] text-faint hover:text-text"
          >
            Cancel
          </button>
        </div>
      ) : null}

      {loading && !entries.length ? (
        <p className="px-1 text-sm text-muted">Loading saved files…</p>
      ) : !entries.length && !newFolder ? (
        <EmptyState
          icon={<Folder size={20} aria-hidden="true" />}
          title="No files here yet"
          description="Add files above, or pick some when a recorder step asks — uploads land here."
        />
      ) : (
        <ul className="divide-y divide-line rounded-xl border border-line bg-surface">
          {entries.map((entry) => (
            <li
              key={entry.name}
              className="flex items-center gap-3 px-4 py-2.5"
              data-testid={`files-row-${entry.name}`}
            >
              <FileKindIcon name={entry.name} isDir={entry.isDir} size={15} />
              <div className="min-w-0 flex-1">
                {renaming === entry.name ? (
                  <input
                    autoFocus
                    value={renameValue}
                    onChange={(e) => setRenameValue(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleRename(entry);
                      if (e.key === "Escape") setRenaming(null);
                    }}
                    onBlur={() => setRenaming(null)}
                    className="w-full max-w-xs rounded-lg border border-line bg-surface2 px-2 py-1 text-sm"
                    data-testid="files-rename-input"
                  />
                ) : entry.isDir ? (
                  <button
                    type="button"
                    onClick={() => void load(joinRel(rel, entry.name))}
                    className="truncate text-sm font-medium text-text hover:underline"
                  >
                    {entry.name}
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={() => void handlePreview(entry)}
                    className="truncate text-sm font-medium text-text hover:underline"
                    title="View"
                  >
                    {entry.name}
                  </button>
                )}
                <p className="text-[11px] text-faint">
                  {entry.isDir
                    ? "Folder"
                    : `${formatSize(entry.size)} · ${new Date(entry.modifiedMs).toLocaleString()}`}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                {entry.isDir ? null : (
                  <button
                    type="button"
                    onClick={() => setRelocating({ entry, mode: "copy" })}
                    className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text"
                    aria-label={`Copy ${entry.name} to another folder`}
                    title="Copy to another folder"
                    data-testid={`files-copy-${entry.name}`}
                  >
                    <Copy size={14} />
                  </button>
                )}
                {entry.isDir ? null : (
                  <button
                    type="button"
                    onClick={() => void handleExport(entry)}
                    className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text"
                    aria-label={`Save a copy of ${entry.name}`}
                    title="Save a copy to your computer"
                    data-testid={`files-export-${entry.name}`}
                  >
                    <Download size={14} />
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void handleReveal(entry)}
                  className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text"
                  aria-label={`Open the location of ${entry.name}`}
                  title="Open file location"
                  data-testid={`files-reveal-${entry.name}`}
                >
                  <FolderOpen size={14} />
                </button>
                <button
                  type="button"
                  onClick={() => setRelocating({ entry, mode: "move" })}
                  className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text"
                  aria-label={`Move ${entry.name} to another folder`}
                  title="Move to another folder"
                  data-testid={`files-move-${entry.name}`}
                >
                  <Move size={14} />
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setRenaming(entry.name);
                    setRenameValue(entry.name);
                  }}
                  className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text"
                  aria-label={`Rename ${entry.name}`}
                  data-testid={`files-rename-${entry.name}`}
                >
                  <Pencil size={14} />
                </button>
                <button
                  type="button"
                  onClick={() => setDeleting(entry)}
                  className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-danger"
                  aria-label={`Delete ${entry.name}`}
                  data-testid={`files-delete-${entry.name}`}
                >
                  <Trash2 size={14} />
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}

      <ConfirmDialog
        open={deleting !== null}
        onClose={() => setDeleting(null)}
        onConfirm={() => void handleDelete()}
        title={`Delete ${deleting?.name ?? "file"}?`}
        confirmLabel="Delete"
        message={
          <>
            <strong>{deleting?.name}</strong>
            {deleting?.isDir ? " and everything inside it" : ""} will be removed from saved files.
            This cannot be undone.
          </>
        }
      />

      <Modal
        open={importReview !== null}
        onClose={() => {
          if (importReview && !importReview.busy) setImportReview(null);
        }}
        title={`Import into ${importReview?.plan.destination ? `/${importReview.plan.destination}` : "workspace root"}`}
      >
        {importReview ? (
          <div className="space-y-3" data-testid="files-import-review">
            <p className="text-xs text-muted">
              {importReview.plan.totalFiles} file
              {importReview.plan.totalFiles === 1 ? "" : "s"} ·{" "}
              {formatSize(importReview.plan.totalBytes)}. Files are copied into the workspace; your
              original files here are not modified.
            </p>
            <label className="flex flex-wrap items-center gap-2 text-xs text-muted">
              If a file already exists:
              <select
                value={importReview.conflict}
                disabled={importReview.busy}
                onChange={(event) => {
                  const conflict = event.target.value as ImportConflictMode;
                  setImportReview({ ...importReview, conflict });
                  void reviewImport(importReview.paths, conflict);
                }}
                className="rounded-lg border border-line bg-surface px-2 py-1 text-xs text-text"
                data-testid="files-import-conflict"
              >
                <option value="keep_both">Keep both (rename incoming)</option>
                <option value="replace">Replace existing</option>
                <option value="skip">Skip existing</option>
              </select>
            </label>
            {importReview.plan.skipped.length ? (
              <div className="rounded-lg border border-warning/40 bg-warning/10 px-3 py-2 text-xs text-muted">
                {importReview.plan.skipped.length} skipped:{" "}
                {importReview.plan.skipped
                  .slice(0, 4)
                  .map((item) => `${item.name} (${item.reason})`)
                  .join("; ")}
              </div>
            ) : null}
            <ul className="max-h-64 divide-y divide-line overflow-auto rounded-xl border border-line bg-surface2/40 text-xs">
              {importReview.plan.items.slice(0, 80).map((item, index) => (
                <li
                  key={`${item.targetRel}-${index}`}
                  className="flex items-center gap-2 px-3 py-1.5"
                >
                  <span className="min-w-0 flex-1 truncate text-text">{item.targetRel}</span>
                  <span className="shrink-0 text-faint">{formatSize(item.size)}</span>
                  {item.conflict ? (
                    <span className="shrink-0 rounded bg-warning/15 px-1.5 py-0.5 text-[10px] text-warning-strong">
                      {item.action === "skip"
                        ? "skip"
                        : item.action === "replace"
                          ? "replace"
                          : "rename"}
                    </span>
                  ) : null}
                </li>
              ))}
            </ul>
            {importReview.plan.items.length > 80 ? (
              <p className="text-[11px] text-faint">
                Showing the first 80 of {importReview.plan.items.length} files.
              </p>
            ) : null}
            <div className="flex justify-end gap-2">
              <button
                type="button"
                disabled={importReview.busy}
                onClick={() => setImportReview(null)}
                className="rounded-lg border border-line px-3 py-1.5 text-xs font-medium text-text hover:bg-surface2 disabled:opacity-40"
              >
                Cancel
              </button>
              <button
                type="button"
                disabled={importReview.busy || importReview.plan.totalFiles === 0}
                onClick={() => void applyImport()}
                className="inline-flex items-center gap-1.5 rounded-lg bg-brand-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-brand-700 disabled:opacity-40"
                data-testid="files-import-confirm"
              >
                {importReview.busy ? <Loader2 size={13} className="animate-spin" /> : null}
                {importReview.busy ? "Importing..." : "Import"}
              </button>
            </div>
          </div>
        ) : null}
      </Modal>

      {relocating ? (
        <WorkspaceFilePicker
          foldersOnly
          onPick={() => undefined}
          onPickRel={(destDirRel) => void handleRelocate(destDirRel)}
          onClose={() => setRelocating(null)}
          title={`${relocating.mode === "copy" ? "Copy" : "Move"} ${relocating.entry.name} to…`}
        />
      ) : null}

      <Modal
        open={previewing !== null}
        onClose={() => setPreviewing(null)}
        title={previewing?.name ?? "Preview"}
      >
        <div data-testid="files-preview">
          {!previewing || previewing.kind === "text" ? (
            <pre className="max-h-[60vh] overflow-auto whitespace-pre-wrap break-words font-mono text-[11px] text-muted">
              {previewing?.kind === "text" ? previewing.content : ""}
            </pre>
          ) : previewing.kind === "sheet" ? (
            <div className="max-h-[60vh] space-y-1 overflow-auto">
              <p className="text-[11px] text-faint">{previewing.note}</p>
              <table className="w-full border-collapse text-[11px]">
                <thead>
                  <tr>
                    {previewing.headers.map((h, i) => (
                      <th
                        key={i}
                        className="sticky top-0 border border-line bg-surface2 px-2 py-1 text-left font-medium text-text"
                      >
                        {h || `col${i + 1}`}
                      </th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {previewing.rows.map((row, ri) => (
                    <tr key={ri}>
                      {row.map((cell, ci) => (
                        <td key={ci} className="border border-line px-2 py-1 text-muted">
                          {cell}
                        </td>
                      ))}
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : previewing.kind === "pdf" ? (
            <div className="space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <p className="text-[11px] text-faint">
                  {previewing.pages > 0
                    ? `${previewing.pages} page${previewing.pages === 1 ? "" : "s"}`
                    : "PDF document"}
                  {previewing.truncated ? " — showing the first part" : ""}
                </p>
                <button
                  type="button"
                  onClick={() => void handleOpenPdf(previewing.name)}
                  className="rounded-lg border border-line bg-surface px-3 py-1.5 text-xs font-medium text-text hover:bg-surface2"
                >
                  Open in viewer
                </button>
              </div>
              {previewing.content.trim() ? (
                <pre className="max-h-[60vh] overflow-auto whitespace-pre-wrap break-words font-mono text-[11px] text-muted">
                  {previewing.content}
                </pre>
              ) : (
                <p className="rounded-lg border border-line bg-surface2/50 px-3 py-2 text-xs text-muted">
                  This PDF has no extractable text. Use “Open in viewer” to see the pages.
                </p>
              )}
            </div>
          ) : previewing.mime.startsWith("image/") ? (
            <img
              src={`data:${previewing.mime};base64,${previewing.base64}`}
              alt={previewing.name}
              className="max-h-[60vh] w-full rounded-xl object-contain"
            />
          ) : previewing.mime.startsWith("audio/") ? (
            <audio
              controls
              src={`data:${previewing.mime};base64,${previewing.base64}`}
              className="w-full"
            />
          ) : previewing.mime.startsWith("video/") ? (
            <video
              controls
              src={`data:${previewing.mime};base64,${previewing.base64}`}
              className="max-h-[60vh] w-full rounded-xl"
            />
          ) : (
            <embed
              src={`data:${previewing.mime};base64,${previewing.base64}`}
              type={previewing.mime}
              className="h-[60vh] w-full rounded-xl"
            />
          )}
        </div>
      </Modal>
    </div>
  );
}
