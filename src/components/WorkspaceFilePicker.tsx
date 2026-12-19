import { useEffect, useState } from "react";
import { ChevronRight, Home } from "lucide-react";

import { FileKindIcon } from "./FileKindIcon";
import { Modal } from "./ui";
import { joinRel, listFiles, workspaceAbspath, type FileEntry } from "../services/files";

/**
 * Picks one workspace file for recorder steps (Read, Loop rows, Delete) —
 * or, with `foldersOnly`, one destination folder (Write, file moves).
 * Browses saved files with breadcrumb navigation; choosing resolves the
 * sandboxed absolute path the step stores — the same shape the OS picker
 * produces, so replay resolution never changes.
 */
export function WorkspaceFilePicker({
  onPick,
  onPickRel,
  onClose,
  title,
  foldersOnly,
  selectionTray,
  entryFilter,
}: {
  onPick: (absolutePath: string) => void;
  /** Folder mode only: also reports the picked folder's workspace-relative path. */
  onPickRel?: (rel: string) => void;
  onClose: () => void;
  title?: string;
  /** Folder mode: files are hidden and "Use this folder" picks the open dir. */
  foldersOnly?: boolean;
  /** Multi-pick sessions (AI attachments): names picked so far, shown as a
   * live tray with a Done button so every tap visibly lands. */
  selectionTray?: string[];
  /** File mode only: show folders plus files matching this predicate. */
  entryFilter?: (entry: FileEntry) => boolean;
}) {
  const [rel, setRel] = useState("");
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = async (target: string) => {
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
  };

  useEffect(() => {
    void load("");
  }, []);

  const crumbs = rel ? rel.split("/").filter(Boolean) : [];

  const choose = async (entry: FileEntry) => {
    if (entry.isDir) {
      await load(joinRel(rel, entry.name));
      return;
    }
    if (foldersOnly) return;
    try {
      const pickedRel = joinRel(rel, entry.name);
      onPick(await workspaceAbspath(pickedRel));
      onPickRel?.(pickedRel);
    } catch (e) {
      setError(String((e as Error)?.message ?? e));
    }
  };

  const chooseFolder = async () => {
    try {
      onPick(await workspaceAbspath(rel || "."));
      onPickRel?.(rel);
    } catch (e) {
      setError(String((e as Error)?.message ?? e));
    }
  };

  const visible = foldersOnly
    ? entries.filter((e) => e.isDir)
    : entries.filter((entry) => entry.isDir || !entryFilter || entryFilter(entry));

  return (
    <Modal open onClose={onClose} title={title ?? "Choose a saved file"}>
      <div className="max-h-[60vh] space-y-2 overflow-y-auto pr-1">
        {foldersOnly ? (
          <div className="flex items-center gap-2">
            <p className="min-w-0 flex-1 truncate text-xs text-muted">
              Folder: <strong className="text-text">{rel || "Saved files"}</strong>
            </p>
            <button
              type="button"
              onClick={() => void chooseFolder()}
              className="shrink-0 rounded-xl bg-brand-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-brand-600"
            >
              Use this folder
            </button>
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
                className="rounded-lg px-2 py-1 text-muted hover:bg-surface2 hover:text-text"
              >
                {crumb}
              </button>
            </span>
          ))}
        </nav>
        {error ? <p className="text-xs text-danger">{error}</p> : null}
        {selectionTray && selectionTray.length > 0 ? (
          <div className="flex flex-wrap items-center gap-1.5 rounded-xl border border-brand-500/30 bg-brand-500/5 px-3 py-2">
            <span className="text-[11px] font-medium text-text">
              Attached ({selectionTray.length}):
            </span>
            {selectionTray.slice(0, 4).map((name) => (
              <span
                key={name}
                className="max-w-32 truncate rounded-full bg-surface2 px-2 py-0.5 text-[11px] text-text"
                title={name}
              >
                {name}
              </span>
            ))}
            {selectionTray.length > 4 ? (
              <span className="text-[11px] text-faint">+{selectionTray.length - 4} more</span>
            ) : null}
            <button
              type="button"
              onClick={onClose}
              className="ml-auto shrink-0 rounded-xl bg-brand-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-brand-600"
            >
              Done
            </button>
          </div>
        ) : null}
        {loading && !visible.length ? (
          <p className="text-xs text-muted">Loading…</p>
        ) : !visible.length ? (
          <p className="text-xs text-muted">
            {foldersOnly
              ? "No folders here yet — create one from the Files page."
              : "No files here yet — add some from the Files page or stage an upload."}
          </p>
        ) : (
          <ul className="divide-y divide-line rounded-xl border border-line">
            {visible.map((entry) => (
              <li key={entry.name}>
                <button
                  type="button"
                  onClick={() => void choose(entry)}
                  className="flex w-full items-center gap-2 px-3 py-2 text-left hover:bg-surface2"
                  data-testid={`workspace-pick-${entry.name}`}
                >
                  <FileKindIcon name={entry.name} isDir={entry.isDir} />
                  <span className="min-w-0 flex-1 truncate text-sm text-text">{entry.name}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </Modal>
  );
}
