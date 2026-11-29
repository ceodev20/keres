import { useCallback, useEffect, useState } from "react";
import {
  ChevronRight,
  Copy,
  Download,
  Folder,
  FolderPlus,
  Home,
  Loader2,
  Move,
  Pencil,
  RefreshCw,
  Trash2,
  Upload,
} from "lucide-react";

import { EmptyState } from "./EmptyState";
import { FileKindIcon } from "./FileKindIcon";
import { ConfirmDialog, Modal, toast } from "./ui";
import {
  createCloudFolder,
  copyCloudFile,
  deleteCloudFile,
  downloadCloudFile,
  listCloudFiles,
  moveCloudFile,
  previewCloudFile,
  uploadCloudFile,
  type CloudFilePreview,
} from "../services/cloud";
import { formatSize } from "../services/files";
import type { CloudFileEntry, CloudFilesList } from "../types";

function joinCloud(parent: string, name: string): string {
  return parent ? `${parent}/${name}` : name;
}

function parentPath(path: string): string {
  const slash = path.lastIndexOf("/");
  return slash < 0 ? "" : path.slice(0, slash);
}

function CloudFolderPicker({
  name,
  onChoose,
  onClose,
}: {
  name: string;
  onChoose: (destination: string) => void;
  onClose: () => void;
}) {
  const [path, setPath] = useState("");
  const [folders, setFolders] = useState<CloudFileEntry[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    void listCloudFiles(path)
      .then((next) => {
        if (!cancelled) setFolders(next.entries.filter((entry) => entry.isDir));
      })
      .catch(() => undefined)
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [path]);
  const crumbs = path ? path.split("/").filter(Boolean) : [];

  return (
    <Modal open onClose={onClose} title={`Choose a destination for ${name}`}>
      <div className="space-y-2">
        <nav aria-label="Cloud destination" className="flex flex-wrap items-center gap-1 text-xs">
          <button
            type="button"
            onClick={() => setPath("")}
            className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-muted hover:bg-surface2 hover:text-text"
          >
            <Home size={13} />
          </button>
          {crumbs.map((crumb, index) => (
            <span key={`${crumb}-${index}`} className="inline-flex items-center gap-1">
              <ChevronRight size={12} className="text-faint" aria-hidden="true" />
              <button
                type="button"
                onClick={() => setPath(crumbs.slice(0, index + 1).join("/"))}
                className="rounded-lg px-2 py-1 text-muted hover:bg-surface2 hover:text-text"
              >
                {crumb}
              </button>
            </span>
          ))}
        </nav>
        <div className="flex items-center justify-between gap-2 rounded-lg bg-surface2 px-3 py-2 text-xs">
          <span className="truncate text-muted">{path || "Cloud files"}</span>
          <button
            type="button"
            onClick={() => onChoose(path)}
            className="shrink-0 rounded-lg bg-brand-500 px-3 py-1.5 font-medium text-white hover:bg-brand-600"
          >
            Use this folder
          </button>
        </div>
        <ul className="max-h-64 divide-y divide-line overflow-y-auto rounded-xl border border-line">
          {loading ? (
            <li className="px-3 py-2 text-xs text-muted">Loading…</li>
          ) : folders.length === 0 ? (
            <li className="px-3 py-2 text-xs text-muted">No folders here.</li>
          ) : (
            folders.map((folder) => (
              <li key={folder.path}>
                <button
                  type="button"
                  onClick={() => setPath(folder.path)}
                  className="flex w-full items-center gap-2 px-3 py-2 text-left text-sm text-text hover:bg-surface2"
                >
                  <Folder size={14} className="text-faint" />
                  <span className="truncate">{folder.name}</span>
                </button>
              </li>
            ))
          )}
        </ul>
      </div>
    </Modal>
  );
}

export function CloudFilesPanel() {
  const [path, setPath] = useState("");
  const [list, setList] = useState<CloudFilesList | null>(null);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [uploadingName, setUploadingName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [newFolder, setNewFolder] = useState(false);
  const [folderName, setFolderName] = useState("");
  const [renaming, setRenaming] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [deleting, setDeleting] = useState<CloudFileEntry | null>(null);
  const [previewing, setPreviewing] = useState<{
    name: string;
    data: CloudFilePreview;
  } | null>(null);
  const [relocating, setRelocating] = useState<{
    entry: CloudFileEntry;
    mode: "copy" | "move";
  } | null>(null);

  const load = useCallback(async (target: string) => {
    setLoading(true);
    setError(null);
    try {
      const next = await listCloudFiles(target);
      setPath(next.path);
      setList(next);
    } catch (cause) {
      setError(String((cause as Error)?.message ?? cause));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load("");
  }, [load]);

  const crumbs = path ? path.split("/").filter(Boolean) : [];
  const entries = list?.entries ?? [];
  const usedPct =
    list && list.quotaBytes > 0
      ? Math.min(100, Math.round((list.usageBytes / list.quotaBytes) * 100))
      : 0;

  const handleUpload = async () => {
    try {
      const mod: unknown = await import("@tauri-apps/plugin-dialog");
      const dlg = mod as { open: (opts: unknown) => Promise<string | string[] | null> };
      const picked = await dlg.open({ multiple: true });
      const paths = Array.isArray(picked) ? picked : picked ? [picked] : [];
      if (!paths.length) return;
      setBusy(true);
      setUploading(true);
      let uploaded = 0;
      for (let index = 0; index < paths.length; index += 1) {
        const localPath = paths[index];
        const name = localPath.split(/[/\\]/).pop() ?? "";
        if (!name) continue;
        setUploadingName(`Uploading ${index + 1} of ${paths.length}: ${name}`);
        try {
          await uploadCloudFile(joinCloud(path, name), localPath);
          uploaded += 1;
        } catch (cause) {
          toast(
            "error",
            `Could not upload ${name}: ${String((cause as Error)?.message ?? cause).slice(0, 140)}`,
          );
        }
      }
      if (uploaded > 0) toast("success", `Uploaded ${uploaded} file${uploaded === 1 ? "" : "s"}`);
      await load(path);
    } finally {
      setBusy(false);
      setUploading(false);
      setUploadingName("");
    }
  };

  const handleDownload = async (entry: CloudFileEntry) => {
    try {
      const mod: unknown = await import("@tauri-apps/plugin-dialog");
      const dlg = mod as { save: (opts: unknown) => Promise<string | null> };
      const picked = await dlg.save({ defaultPath: entry.name });
      if (!picked) return;
      setBusy(true);
      await downloadCloudFile(entry.path, picked);
      toast("success", `Downloaded ${entry.name}`);
    } catch (cause) {
      toast("error", String((cause as Error)?.message ?? cause).slice(0, 160));
    } finally {
      setBusy(false);
    }
  };

  const handleMkdir = async () => {
    const name = folderName.trim();
    if (!name) return;
    setBusy(true);
    try {
      await createCloudFolder(joinCloud(path, name));
      setNewFolder(false);
      setFolderName("");
      await load(path);
    } catch (cause) {
      toast("error", String((cause as Error)?.message ?? cause).slice(0, 160));
    } finally {
      setBusy(false);
    }
  };

  const handleRename = async (entry: CloudFileEntry) => {
    const name = renameValue.trim();
    if (!name || name === entry.name) {
      setRenaming(null);
      return;
    }
    setBusy(true);
    try {
      await moveCloudFile(entry.path, joinCloud(parentPath(entry.path), name));
      setRenaming(null);
      await load(path);
    } catch (cause) {
      toast("error", String((cause as Error)?.message ?? cause).slice(0, 160));
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async () => {
    if (!deleting) return;
    setBusy(true);
    try {
      await deleteCloudFile(deleting.path);
      toast("success", `Deleted ${deleting.name}`);
      setDeleting(null);
      await load(path);
    } catch (cause) {
      toast("error", String((cause as Error)?.message ?? cause).slice(0, 160));
    } finally {
      setBusy(false);
    }
  };

  const handlePreview = async (entry: CloudFileEntry) => {
    setBusy(true);
    try {
      setPreviewing({ name: entry.name, data: await previewCloudFile(entry.path) });
    } catch (cause) {
      toast("error", String((cause as Error)?.message ?? cause).slice(0, 160));
    } finally {
      setBusy(false);
    }
  };

  const handleRelocate = async (destination: string) => {
    if (!relocating) return;
    const { entry, mode } = relocating;
    const target = joinCloud(destination, entry.name);
    if (target === entry.path) {
      toast("error", "Choose a different destination folder.");
      return;
    }
    setBusy(true);
    try {
      if (mode === "copy") await copyCloudFile(entry.path, target);
      else await moveCloudFile(entry.path, target);
      toast("success", `${mode === "copy" ? "Copied" : "Moved"} ${entry.name}`);
      setRelocating(null);
      await load(path);
    } catch (cause) {
      toast("error", String((cause as Error)?.message ?? cause).slice(0, 160));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4" data-testid="cloud-files-panel">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h1 className="text-lg font-semibold text-text">Cloud files</h1>
          <p className="text-xs text-muted">
            Durable files in Keres Cloud. Upload here, download anywhere; they stay available while
            the machine sleeps.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => void load(path)}
            disabled={busy || loading}
            className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2 disabled:opacity-40"
            title="Refresh cloud files"
          >
            <RefreshCw size={13} /> Refresh
          </button>
          <button
            type="button"
            onClick={() => {
              setNewFolder(true);
              setFolderName("");
            }}
            className="inline-flex items-center gap-1.5 rounded-xl border border-line bg-surface px-3 py-2 text-xs font-medium text-text hover:bg-surface2"
            data-testid="cloud-files-new-folder"
          >
            <FolderPlus size={13} /> New folder
          </button>
          <button
            type="button"
            onClick={() => void handleUpload()}
            disabled={busy}
            className="inline-flex items-center gap-1.5 rounded-xl bg-brand-gradient px-3 py-2 text-xs font-medium text-white shadow-glow-sm disabled:opacity-40"
            data-testid="cloud-files-upload"
          >
            {uploading ? <Loader2 size={13} className="animate-spin" /> : <Upload size={13} />}{" "}
            {uploading ? "Uploading" : "Upload files"}
          </button>
        </div>
      </div>

      {uploading ? (
        <div className="flex items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-xs text-muted">
          <Loader2 size={14} className="animate-spin text-brand-500" aria-hidden="true" />
          <span className="truncate">{uploadingName || "Uploading files..."}</span>
        </div>
      ) : null}

      {list ? (
        <div className="rounded-xl border border-line bg-surface px-4 py-3">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <span className="text-muted">Cloud storage</span>
            <span className="font-medium text-text">
              {formatSize(list.usageBytes)} of {formatSize(list.quotaBytes)}
            </span>
          </div>
          <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-surface2">
            <div
              className={`h-full rounded-full ${usedPct >= 90 ? "bg-danger" : "bg-brand-gradient"}`}
              style={{ width: `${usedPct}%` }}
            />
          </div>
        </div>
      ) : null}

      <nav aria-label="Cloud file location" className="flex flex-wrap items-center gap-1 text-xs">
        <button
          type="button"
          onClick={() => void load("")}
          className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-muted hover:bg-surface2 hover:text-text"
          title="Cloud files root"
        >
          <Home size={13} />
        </button>
        {crumbs.map((crumb, index) => (
          <span key={`${crumb}-${index}`} className="inline-flex items-center gap-1">
            <ChevronRight size={12} className="text-faint" aria-hidden="true" />
            <button
              type="button"
              onClick={() => void load(crumbs.slice(0, index + 1).join("/"))}
              className={`rounded-lg px-2 py-1 hover:bg-surface2 hover:text-text ${
                index === crumbs.length - 1 ? "font-medium text-text" : "text-muted"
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
            onChange={(event) => setFolderName(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void handleMkdir();
              if (event.key === "Escape") setNewFolder(false);
            }}
            placeholder="Folder name"
            className="flex-1 rounded-xl border border-line bg-surface px-3 py-2 text-sm"
            data-testid="cloud-files-folder-name"
          />
          <button
            type="button"
            onClick={() => void handleMkdir()}
            disabled={busy || !folderName.trim()}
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
        <p className="px-1 text-sm text-muted">Loading cloud files…</p>
      ) : !entries.length && !newFolder ? (
        <EmptyState
          icon={<Folder size={20} aria-hidden="true" />}
          title="No cloud files here yet"
          description="Upload files to keep them in Keres Cloud, or create a folder to organise them."
        />
      ) : (
        <ul className="divide-y divide-line rounded-xl border border-line bg-surface">
          {entries.map((entry) => (
            <li
              key={entry.path}
              className="flex items-center gap-3 px-4 py-2.5"
              data-testid={`cloud-files-row-${entry.name}`}
            >
              <FileKindIcon name={entry.name} isDir={entry.isDir} size={15} />
              <div className="min-w-0 flex-1">
                {renaming === entry.path ? (
                  <input
                    autoFocus
                    value={renameValue}
                    onChange={(event) => setRenameValue(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Enter") void handleRename(entry);
                      if (event.key === "Escape") setRenaming(null);
                    }}
                    onBlur={() => setRenaming(null)}
                    className="w-full max-w-xs rounded-lg border border-line bg-surface2 px-2 py-1 text-sm"
                  />
                ) : entry.isDir ? (
                  <button
                    type="button"
                    onClick={() => void load(entry.path)}
                    className="truncate text-sm font-medium text-text hover:underline"
                  >
                    {entry.name}
                  </button>
                ) : (
                  <button
                    type="button"
                    onClick={() => void handlePreview(entry)}
                    className="truncate text-left text-sm font-medium text-text hover:underline"
                    title="View"
                  >
                    {entry.name}
                  </button>
                )}
                <p className="text-[11px] text-faint">
                  {entry.isDir
                    ? "Folder"
                    : `${formatSize(entry.size)}${entry.updatedMs ? ` · ${new Date(entry.updatedMs).toLocaleString()}` : ""}`}
                </p>
              </div>
              <div className="flex shrink-0 items-center gap-1">
                {entry.isDir ? null : (
                  <button
                    type="button"
                    onClick={() => void handleDownload(entry)}
                    disabled={busy}
                    className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                    aria-label={`Download ${entry.name}`}
                    title="Download to this computer"
                    data-testid={`cloud-files-download-${entry.name}`}
                  >
                    <Download size={14} />
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setRelocating({ entry, mode: "copy" })}
                  disabled={busy}
                  className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                  aria-label={`Copy ${entry.name}`}
                  title="Copy to another cloud folder"
                >
                  <Copy size={14} />
                </button>
                <button
                  type="button"
                  onClick={() => setRelocating({ entry, mode: "move" })}
                  disabled={busy}
                  className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text disabled:opacity-40"
                  aria-label={`Move ${entry.name}`}
                  title="Move to another cloud folder"
                >
                  <Move size={14} />
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setRenaming(entry.path);
                    setRenameValue(entry.name);
                  }}
                  className="rounded-lg p-1.5 text-faint hover:bg-surface2 hover:text-text"
                  aria-label={`Rename ${entry.name}`}
                  title="Rename"
                >
                  <Pencil size={14} />
                </button>
                <button
                  type="button"
                  onClick={() => setDeleting(entry)}
                  className="rounded-lg p-1.5 text-faint hover:bg-danger/10 hover:text-danger"
                  aria-label={`Delete ${entry.name}`}
                  title="Delete"
                >
                  <Trash2 size={14} />
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}

      <p className="text-[11px] text-muted">
        Cloud files are separate from browser profile data. Uploads are capped at 50 MB per file;
        your storage bar shows the account limit. Download copies a file to this computer.
      </p>

      {previewing ? (
        <Modal open onClose={() => setPreviewing(null)} title={previewing.name}>
          <div className="max-h-[70vh] space-y-2 overflow-auto">
            {previewing.data.kind === "media" && previewing.data.mime?.startsWith("image/") ? (
              <img
                src={`data:${previewing.data.mime};base64,${previewing.data.base64 ?? ""}`}
                alt={previewing.name}
                className="max-h-[60vh] w-auto rounded-lg"
              />
            ) : previewing.data.kind === "media" && previewing.data.mime?.startsWith("video/") ? (
              <video
                controls
                className="max-h-[60vh] w-full rounded-lg"
                src={`data:${previewing.data.mime};base64,${previewing.data.base64 ?? ""}`}
              />
            ) : previewing.data.kind === "media" && previewing.data.mime?.startsWith("audio/") ? (
              <audio
                controls
                src={`data:${previewing.data.mime};base64,${previewing.data.base64 ?? ""}`}
              />
            ) : previewing.data.kind === "sheet" ? (
              <div className="overflow-auto">
                <table className="min-w-full text-left text-xs">
                  <thead className="bg-surface2">
                    <tr>
                      {previewing.data.columns.map((column) => (
                        <th key={column} className="px-2 py-1 font-medium text-text">
                          {column}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-line">
                    {previewing.data.rows.slice(0, 200).map((row, index) => (
                      <tr key={index}>
                        {row.map((cell, cellIndex) => (
                          <td key={cellIndex} className="px-2 py-1 text-muted">
                            {cell}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : previewing.data.content ? (
              <pre className="whitespace-pre-wrap break-words rounded-lg bg-surface2 p-3 text-xs text-text">
                {previewing.data.content}
                {previewing.data.truncated ? "\n… (truncated preview)" : ""}
              </pre>
            ) : (
              <p className="text-sm text-muted">
                No inline viewer for this file. Download it to open it locally.
              </p>
            )}
          </div>
        </Modal>
      ) : null}

      {relocating ? (
        <CloudFolderPicker
          name={relocating.entry.name}
          onChoose={(destination) => void handleRelocate(destination)}
          onClose={() => setRelocating(null)}
        />
      ) : null}

      <ConfirmDialog
        open={Boolean(deleting)}
        onClose={() => setDeleting(null)}
        onConfirm={() => void handleDelete()}
        title={deleting?.isDir ? "Delete cloud folder?" : "Delete cloud file?"}
        message={
          deleting?.isDir
            ? `Delete ${deleting.name} and everything inside it? This cannot be undone.`
            : `Delete ${deleting?.name ?? "this file"} from Keres Cloud? This cannot be undone.`
        }
        confirmLabel="Delete"
        busy={busy}
      />
    </div>
  );
}
