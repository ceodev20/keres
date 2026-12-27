import { useEffect, useState } from "react";
import { ChevronRight, FolderPlus, Home } from "lucide-react";

import { FileKindIcon } from "./FileKindIcon";
import { Button, Field, Input, Modal } from "./ui";
import { joinRel, listFiles, mkdir, type FileEntry } from "../services/files";

export function WorkspaceSaveDialog({
  open,
  title,
  defaultName,
  onClose,
  onSave,
}: {
  open: boolean;
  title: string;
  defaultName: string;
  onClose: () => void;
  onSave: (directory: string, baseName: string) => Promise<void>;
}) {
  const [rel, setRel] = useState("");
  const [entries, setEntries] = useState<FileEntry[]>([]);
  const [name, setName] = useState(defaultName);
  const [newFolder, setNewFolder] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = async (target: string) => {
    try {
      const result = await listFiles(target || null);
      setRel(result.rel);
      setEntries(result.entries);
      setError(null);
    } catch (cause) {
      setError(String((cause as Error)?.message ?? cause));
    }
  };

  useEffect(() => {
    if (!open) return;
    setName(defaultName);
    setNewFolder("");
    setError(null);
    void load(localStorage.getItem("keres.workflow.lastExportDir") ?? "");
  }, [open, defaultName]);

  const crumbs = rel ? rel.split("/").filter(Boolean) : [];
  const folders = entries.filter((entry) => entry.isDir);

  async function createFolder() {
    const folder = newFolder.trim();
    if (!folder) return;
    try {
      const result = await mkdir(rel || null, folder);
      setEntries(result.entries);
      setNewFolder("");
    } catch (cause) {
      setError(String((cause as Error)?.message ?? cause));
    }
  }

  async function save() {
    const base = name.trim();
    if (!base) return;
    setBusy(true);
    setError(null);
    try {
      await onSave(rel, base);
      localStorage.setItem("keres.workflow.lastExportDir", rel);
      onClose();
    } catch (cause) {
      setError(String((cause as Error)?.message ?? cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal open={open} onClose={onClose} title={title} wide>
      <div className="space-y-3">
        <nav aria-label="Export location" className="flex flex-wrap items-center gap-1 text-xs">
          <button
            type="button"
            onClick={() => void load("")}
            className="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-muted hover:bg-surface2 hover:text-text"
            title="Workspace root"
          >
            <Home size={13} /> Saved files
          </button>
          {crumbs.map((crumb, index) => (
            <span key={crumb} className="inline-flex items-center gap-1">
              <ChevronRight size={12} className="text-faint" />
              <button
                type="button"
                onClick={() => void load(crumbs.slice(0, index + 1).join("/"))}
                className="rounded-lg px-2 py-1 text-muted hover:bg-surface2 hover:text-text"
              >
                {crumb}
              </button>
            </span>
          ))}
        </nav>

        <div className="max-h-52 space-y-1 overflow-y-auto rounded-xl border border-line p-1">
          {folders.length === 0 ? (
            <p className="px-2 py-3 text-xs text-muted">No folders here yet.</p>
          ) : (
            folders.map((entry) => (
              <button
                key={entry.name}
                type="button"
                onClick={() => void load(joinRel(rel, entry.name))}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-2 text-left hover:bg-surface2"
              >
                <FileKindIcon name={entry.name} isDir />
                <span className="min-w-0 flex-1 truncate text-sm text-text">{entry.name}</span>
                <ChevronRight size={12} className="text-faint" />
              </button>
            ))
          )}
        </div>

        <div className="flex items-center gap-2">
          <Input
            value={newFolder}
            onChange={(event) => setNewFolder(event.target.value)}
            placeholder="New folder name"
            onKeyDown={(event) => {
              if (event.key === "Enter") void createFolder();
            }}
          />
          <Button
            variant="secondary"
            onClick={() => void createFolder()}
            disabled={!newFolder.trim()}
          >
            <FolderPlus size={13} /> New folder
          </Button>
        </div>

        <Field
          label="File name"
          htmlFor="workflow-export-name"
          hint="The .keres-workflow.json and guide extension are added automatically."
        >
          <Input
            id="workflow-export-name"
            value={name}
            onChange={(event) => setName(event.target.value)}
            placeholder="invoice-task"
            data-testid="workflow-export-name"
          />
        </Field>

        <p className="text-[11px] text-faint">
          Exporting to: <strong className="text-text">{rel || "Saved files"}</strong>/
          {name.trim() || "untitled"}.keres-workflow.json
        </p>
        {error ? <p className="text-xs text-danger">{error}</p> : null}

        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button
            onClick={() => void save()}
            disabled={busy || !name.trim()}
            data-testid="workflow-export-save"
          >
            {busy ? "Exporting..." : "Export here"}
          </Button>
        </div>
      </div>
    </Modal>
  );
}
