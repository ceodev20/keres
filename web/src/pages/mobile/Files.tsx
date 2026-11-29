import { useEffect, useMemo, useRef, useState } from "react";
import { zipSync } from "fflate";
import {
  ArrowLeft,
  Archive,
  CheckSquare,
  Copy,
  Download,
  File,
  FileImage,
  FileText,
  Folder,
  FolderPlus,
  Loader2,
  MoreHorizontal,
  Move,
  Pencil,
  Search,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { api } from "../../lib/api";
import { bytes, dateTime } from "../../lib/format";
import type { CloudFileEntry, CloudFilesList } from "../../lib/types";

function joinPath(folder: string, name: string): string {
  return folder ? `${folder.replace(/\/$/, "")}/${name}` : name;
}

function parentPath(path: string): string {
  const parts = path.split("/").filter(Boolean);
  parts.pop();
  return parts.join("/");
}

function FileIcon({ entry }: { entry: CloudFileEntry }) {
  if (entry.isDir) return <Folder size={17} />;
  const type = entry.contentType ?? "";
  if (type.startsWith("image/")) return <FileImage size={17} />;
  if (
    type.includes("pdf") ||
    type.startsWith("text/") ||
    type.includes("json") ||
    type.includes("csv")
  ) {
    return <FileText size={17} />;
  }
  return <File size={17} />;
}

function FolderPicker({
  name,
  initial,
  onPick,
  onClose,
}: {
  name: string;
  initial: string;
  onPick: (path: string) => void;
  onClose: () => void;
}) {
  const [path, setPath] = useState(initial);
  const [folders, setFolders] = useState<CloudFileEntry[]>([]);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    void api
      .files(path)
      .then((listing) => {
        if (!cancelled) setFolders(listing.entries.filter((entry) => entry.isDir));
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
    <div className="sheet-backdrop" onClick={onClose}>
      <div className="sheet" onClick={(event) => event.stopPropagation()}>
        <div className="inline" style={{ justifyContent: "space-between" }}>
          <div>
            <p className="kicker">Destination</p>
            <h2 style={{ marginTop: 4, fontSize: 18 }}>Choose a folder</h2>
          </div>
          <button className="btn ghost icon" onClick={onClose} aria-label="Close folder picker">
            <X size={17} />
          </button>
        </div>
        <p style={{ marginTop: 5, color: "var(--muted)", fontSize: 12 }}>{name}</p>

        <div className="breadcrumb" style={{ marginTop: 14 }}>
          <button onClick={() => setPath("")}>Cloud</button>
          {crumbs.map((part, index) => {
            const target = crumbs.slice(0, index + 1).join("/");
            return (
              <span key={target} style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                / <button onClick={() => setPath(target)}>{part}</button>
              </span>
            );
          })}
        </div>

        <div className="list" style={{ marginTop: 10, maxHeight: "45dvh", overflowY: "auto" }}>
          {loading ? (
            <div className="mobile-card">
              <p style={{ fontSize: 12, color: "var(--muted)" }}>Loading folders...</p>
            </div>
          ) : folders.length === 0 ? (
            <div className="mobile-card">
              <p style={{ fontSize: 12, color: "var(--muted)" }}>No subfolders here.</p>
            </div>
          ) : (
            folders.map((folder) => (
              <button
                key={folder.path}
                className="mobile-card"
                onClick={() => setPath(folder.path)}
                style={{ textAlign: "left" }}
              >
                <div className="inline">
                  <span className="file-icon" style={{ width: 32, height: 32 }}>
                    <Folder size={15} />
                  </span>
                  <span style={{ fontSize: 13, fontWeight: 650 }}>{folder.name}</span>
                </div>
              </button>
            ))
          )}
        </div>

        <button
          className="btn primary"
          style={{ width: "100%", marginTop: 12 }}
          onClick={() => onPick(path)}
        >
          Use this folder
        </button>
      </div>
    </div>
  );
}

export function CloudFilesPanel({ initialPath = "" }: { initialPath?: string }) {
  const [path, setPath] = useState(initialPath);
  const [listing, setListing] = useState<CloudFilesList | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [uploading, setUploading] = useState(false);
  const [uploadLabel, setUploadLabel] = useState("");
  const [search, setSearch] = useState("");
  const [selecting, setSelecting] = useState(false);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [folderName, setFolderName] = useState("");
  const [showFolder, setShowFolder] = useState(false);
  const [preview, setPreview] = useState<{ name: string; url: string; text?: string } | null>(null);
  const [relocating, setRelocating] = useState<{
    mode: "copy" | "move";
    entry: CloudFileEntry;
  } | null>(null);
  const [destination, setDestination] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  const load = async (nextPath = path) => {
    setLoading(true);
    setError("");
    try {
      const result = await api.files(nextPath);
      setListing(result);
      setPath(result.path);
      setSelected(new Set());
      setSelecting(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not load Cloud Files.");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load("");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const entries = useMemo(() => {
    const all = listing?.entries ?? [];
    const term = search.trim().toLowerCase();
    return term ? all.filter((entry) => entry.name.toLowerCase().includes(term)) : all;
  }, [listing, search]);

  const toggle = (entryPath: string) => {
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(entryPath)) next.delete(entryPath);
      else next.add(entryPath);
      return next;
    });
  };

  const openEntry = async (entry: CloudFileEntry) => {
    if (selecting) {
      toggle(entry.path);
      return;
    }
    if (entry.isDir) {
      await load(entry.path);
      return;
    }
    const type = entry.contentType ?? "";
    const url = api.downloadUrl(entry.path);
    if (type.startsWith("image/") || type.includes("pdf")) {
      setPreview({ name: entry.name, url });
      return;
    }
    if (type.startsWith("text/") || type.includes("json") || type.includes("csv")) {
      try {
        const response = await fetch(url, { credentials: "same-origin" });
        const text = await response.text();
        setPreview({ name: entry.name, url, text: text.slice(0, 120_000) });
      } catch {
        setPreview({ name: entry.name, url });
      }
      return;
    }
    window.location.assign(url);
  };

  const upload = async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    setError("");
    setUploading(true);
    try {
      const list = Array.from(files);
      for (let index = 0; index < list.length; index += 1) {
        const file = list[index];
        setUploadLabel(`Uploading ${index + 1} of ${list.length}: ${file.name}`);
        await api.upload(joinPath(path, file.name), file);
      }
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Upload failed.");
    } finally {
      setUploading(false);
      setUploadLabel("");
    }
  };

  const createFolder = async () => {
    if (!folderName.trim()) return;
    try {
      await api.mkdir(joinPath(path, folderName.trim()));
      setFolderName("");
      setShowFolder(false);
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not create the folder.");
    }
  };

  const removeSelected = async () => {
    if (selected.size === 0) return;
    if (
      !window.confirm(
        `Delete ${selected.size} item${selected.size === 1 ? "" : "s"}? This cannot be undone.`,
      )
    ) {
      return;
    }
    try {
      for (const item of selected) await api.deleteFile(item);
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Delete failed.");
    }
  };

  const copyOrMove = (mode: "copy" | "move") => {
    if (selected.size !== 1) return;
    const entry = listing?.entries.find((item) => item.path === [...selected][0]);
    if (!entry) return;
    setDestination(path);
    setRelocating({ mode, entry });
  };
  const finishRelocate = async (destDir: string) => {
    if (!relocating) return;
    if (destDir === parentPath(relocating.entry.path)) {
      setError("Choose a different folder.");
      return;
    }
    const target = joinPath(destDir, relocating.entry.name);
    try {
      if (relocating.mode === "copy") await api.copyFile(relocating.entry.path, target);
      else await api.moveFile(relocating.entry.path, target);
      setRelocating(null);
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : `${relocating.mode} failed.`);
    }
  };

  const quickDownload = (entry: CloudFileEntry) => {
    const anchor = document.createElement("a");
    anchor.href = api.downloadUrl(entry.path);
    anchor.download = entry.name;
    document.body.append(anchor);
    anchor.click();
    anchor.remove();
  };
  const renameEntry = async (entry: CloudFileEntry) => {
    const name = window.prompt(`Rename ${entry.name}`, entry.name)?.trim();
    if (!name || name === entry.name) return;
    if (name.includes("/") || name.includes("\\")) {
      setError("Names cannot contain path separators.");
      return;
    }
    try {
      await api.moveFile(entry.path, joinPath(parentPath(entry.path), name));
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Rename failed.");
    }
  };
  const quickDelete = async (entry: CloudFileEntry) => {
    if (!window.confirm(`Delete ${entry.name}? This cannot be undone.`)) return;
    try {
      await api.deleteFile(entry.path);
      await load(path);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Delete failed.");
    }
  };
  const downloadSelected = () => {
    for (const item of selected) {
      const anchor = document.createElement("a");
      anchor.href = api.downloadUrl(item);
      anchor.download = item.split("/").pop() ?? "download";
      document.body.append(anchor);
      anchor.click();
      anchor.remove();
    }
  };

  const zipSelected = async () => {
    if (selected.size === 0) return;
    if (selected.size > 50) {
      setError("Choose 50 files or fewer for a ZIP.");
      return;
    }
    try {
      const archive: Record<string, Uint8Array> = {};
      let total = 0;
      for (const item of selected) {
        const response = await fetch(api.downloadUrl(item), { credentials: "same-origin" });
        const buffer = new Uint8Array(await response.arrayBuffer());
        total += buffer.byteLength;
        if (total > 150 * 1024 * 1024) {
          setError("The ZIP is limited to 150 MB. Download files individually instead.");
          return;
        }
        archive[item.split("/").pop() ?? "file"] = buffer;
      }
      const zipped = zipSync(archive);
      const blob = new Blob([zipped], { type: "application/zip" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "keres-cloud-files.zip";
      anchor.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Could not create the ZIP.");
    }
  };
  const usage = listing?.usageBytes ?? 0;
  const quota = listing?.quotaBytes ?? 0;
  const quotaPercent = quota > 0 ? Math.min(100, Math.round((usage / quota) * 100)) : 0;

  return (
    <>
      <div className="mobile-card">
        <div className="inline" style={{ justifyContent: "space-between" }}>
          <div>
            <p
              className="label"
              style={{
                color: "var(--faint)",
                fontSize: 10,
                fontWeight: 800,
                letterSpacing: "0.1em",
                textTransform: "uppercase",
              }}
            >
              Cloud Files
            </p>
            <p style={{ marginTop: 4, fontSize: 13, fontWeight: 700 }}>
              {bytes(usage)} of {bytes(quota)}
            </p>
          </div>
          <span className="badge">{quotaPercent}%</span>
        </div>
        <div className="quota" style={{ marginTop: 10 }}>
          <span style={{ width: `${quotaPercent}%` }} />
        </div>
      </div>

      <div className="file-toolbar" style={{ marginTop: 12 }}>
        {path ? (
          <button className="btn ghost sm" onClick={() => void load(parentPath(path))}>
            <ArrowLeft size={14} /> Up
          </button>
        ) : null}
        <button className="btn ghost sm" onClick={() => void load(path)}>
          Refresh
        </button>
        <button
          className={`btn sm ${selecting ? "soft" : "ghost"}`}
          onClick={() => {
            setSelecting((value) => !value);
            setSelected(new Set());
          }}
        >
          <CheckSquare size={14} /> {selecting ? "Done" : "Select"}
        </button>
        <button className="btn ghost sm" onClick={() => setShowFolder((value) => !value)}>
          <FolderPlus size={14} /> Folder
        </button>
        <button
          className="btn soft sm"
          onClick={() => inputRef.current?.click()}
          disabled={uploading}
        >
          {uploading ? <Loader2 size={14} className="spin" /> : <Upload size={14} />}{" "}
          {uploading ? "Uploading" : "Upload"}
        </button>
        <input
          ref={inputRef}
          type="file"
          multiple
          hidden
          onChange={(event) => void upload(event.target.files)}
        />
      </div>

      {uploading ? (
        <div className="upload-progress">
          <Loader2 size={15} className="spin" />
          <span>{uploadLabel || "Uploading files..."}</span>
        </div>
      ) : null}
      <div className="file-toolbar">
        <div className="breadcrumb">
          <button onClick={() => void load("")}>Cloud</button>
          {path
            .split("/")
            .filter(Boolean)
            .map((part, index, parts) => {
              const target = parts.slice(0, index + 1).join("/");
              return (
                <span key={target} style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
                  / <button onClick={() => void load(target)}>{part}</button>
                </span>
              );
            })}
        </div>
      </div>

      {showFolder ? (
        <div className="inline" style={{ marginBottom: 10 }}>
          <input
            className="input"
            style={{ flex: 1 }}
            placeholder="New folder name"
            value={folderName}
            onChange={(event) => setFolderName(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") void createFolder();
            }}
          />
          <button className="btn primary sm" onClick={() => void createFolder()}>
            Create
          </button>
        </div>
      ) : null}

      <div className="inline" style={{ marginBottom: 10 }}>
        <div style={{ position: "relative", flex: 1 }}>
          <Search
            size={14}
            style={{ position: "absolute", left: 11, top: 14, color: "var(--faint)" }}
          />
          <input
            className="input"
            style={{ paddingLeft: 31 }}
            placeholder="Search this folder"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        </div>
      </div>

      {selected.size > 0 ? (
        <div
          className="mobile-card"
          style={{ display: "flex", gap: 7, flexWrap: "wrap", padding: 10 }}
        >
          <span
            style={{ alignSelf: "center", fontSize: 11.5, color: "var(--muted)", marginRight: 4 }}
          >
            {selected.size} selected
          </span>
          <button className="btn ghost sm" onClick={downloadSelected}>
            <Download size={13} /> Download
          </button>
          <button className="btn ghost sm" onClick={() => void zipSelected()}>
            <Archive size={13} /> ZIP
          </button>
          <button className="btn ghost sm" onClick={() => copyOrMove("copy")}>
            <Copy size={13} /> Copy
          </button>
          <button className="btn ghost sm" onClick={() => copyOrMove("move")}>
            <Move size={13} /> Move
          </button>
          <button className="btn danger sm" onClick={() => void removeSelected()}>
            <Trash2 size={13} /> Delete
          </button>
        </div>
      ) : null}

      {error ? <p style={{ color: "var(--red)", fontSize: 12, margin: "8px 0" }}>{error}</p> : null}
      {loading ? (
        <div className="file-grid">
          <div className="skeleton" style={{ height: 92 }} />
          <div className="skeleton" style={{ height: 92 }} />
          <div className="skeleton" style={{ height: 92 }} />
          <div className="skeleton" style={{ height: 92 }} />
        </div>
      ) : entries.length === 0 ? (
        <div className="empty">
          <div className="icon">
            <Folder size={19} />
          </div>
          <h3>This folder is empty</h3>
          <p>Upload a file or create a folder to get started.</p>
        </div>
      ) : (
        <div className="file-grid">
          {entries.map((entry) => (
            <div
              key={entry.path}
              role="button"
              tabIndex={0}
              className={`file-tile${selected.has(entry.path) ? " selected" : ""}`}
              onClick={() => void openEntry(entry)}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") void openEntry(entry);
              }}
            >
              <span className="file-icon">
                <FileIcon entry={entry} />
              </span>
              <span className="file-name">{entry.name}</span>
              <span className="file-meta">
                {entry.isDir ? "Folder" : bytes(entry.size)} - {dateTime(entry.updatedMs)}
              </span>
              {selecting ? (
                <span
                  style={{
                    position: "absolute",
                    top: 8,
                    right: 8,
                    color: selected.has(entry.path) ? "var(--brand-strong)" : "var(--faint)",
                  }}
                >
                  {selected.has(entry.path) ? (
                    <CheckSquare size={15} />
                  ) : (
                    <MoreHorizontal size={15} />
                  )}
                </span>
              ) : (
                <div
                  style={{
                    position: "absolute",
                    top: 6,
                    right: 6,
                    display: "flex",
                    gap: 2,
                  }}
                >
                  {!entry.isDir ? (
                    <button
                      type="button"
                      className="btn ghost icon"
                      aria-label={`Download ${entry.name}`}
                      title="Download file"
                      onClick={(event) => {
                        event.stopPropagation();
                        quickDownload(entry);
                      }}
                      style={{ width: 30, height: 30 }}
                    >
                      <Download size={14} />
                    </button>
                  ) : null}
                  <button
                    type="button"
                    className="btn ghost icon"
                    aria-label={`Rename ${entry.name}`}
                    title="Rename"
                    onClick={(event) => {
                      event.stopPropagation();
                      void renameEntry(entry);
                    }}
                    style={{ width: 30, height: 30 }}
                  >
                    <Pencil size={14} />
                  </button>
                  <button
                    type="button"
                    className="btn ghost icon"
                    aria-label={`Delete ${entry.name}`}
                    title="Delete"
                    onClick={(event) => {
                      event.stopPropagation();
                      void quickDelete(entry);
                    }}
                    style={{ width: 30, height: 30, color: "var(--red)" }}
                  >
                    <Trash2 size={14} />
                  </button>
                </div>
              )}
            </div>
          ))}
        </div>
      )}

      {relocating ? (
        <FolderPicker
          name={`${relocating.mode === "copy" ? "Copy" : "Move"} ${relocating.entry.name}`}
          initial={destination}
          onPick={(dest) => {
            setDestination(dest);
            void finishRelocate(dest);
          }}
          onClose={() => setRelocating(null)}
        />
      ) : null}

      {preview ? (
        <div className="sheet-backdrop" onClick={() => setPreview(null)}>
          <div
            className="sheet"
            onClick={(event) => event.stopPropagation()}
            style={{ width: "min(900px, 100%)" }}
          >
            <div className="inline" style={{ justifyContent: "space-between" }}>
              <strong style={{ fontSize: 13 }}>{preview.name}</strong>
              <button
                className="btn ghost icon"
                onClick={() => setPreview(null)}
                aria-label="Close preview"
              >
                <X size={16} />
              </button>
            </div>
            {preview.text !== undefined ? (
              <pre
                style={{
                  marginTop: 14,
                  whiteSpace: "pre-wrap",
                  wordBreak: "break-word",
                  fontSize: 12,
                  lineHeight: 1.6,
                  maxHeight: "65dvh",
                  overflow: "auto",
                }}
              >
                {preview.text}
              </pre>
            ) : preview.url.includes("download") && preview.name.toLowerCase().endsWith(".pdf") ? (
              <iframe
                title={preview.name}
                src={preview.url}
                style={{ width: "100%", height: "70dvh", border: 0, marginTop: 14 }}
              />
            ) : (
              <img
                src={preview.url}
                alt={preview.name}
                style={{ width: "100%", maxHeight: "70dvh", objectFit: "contain", marginTop: 14 }}
              />
            )}
            <a className="btn primary" href={preview.url} style={{ marginTop: 12 }}>
              <Download size={14} /> Download
            </a>
          </div>
        </div>
      ) : null}
    </>
  );
}
