import { useEffect, useState } from "react";
import { FolderOpen, Plus, Trash2 } from "lucide-react";

import { Button, Field, Input, Select, Switch } from "./ui";
import { WorkspaceFilePicker } from "./WorkspaceFilePicker";

export interface WatchCsvColumn {
  header: string;
  variable: string;
  enabled: boolean;
}

export interface WatchCsvConfig {
  enabled: boolean;
  folder: string;
  fileName: string;
  format: "csv";
  writeMode: "append" | "overwrite";
  columns: WatchCsvColumn[];
}

const DEFAULT_COLUMNS: WatchCsvColumn[] = [
  { header: "When", variable: "event_time", enabled: true },
  { header: "Text", variable: "event_text", enabled: true },
  { header: "Link", variable: "event_href", enabled: true },
  { header: "Page", variable: "event_url", enabled: true },
];

// eslint-disable-next-line react-refresh/only-export-components
export function defaultWatchCsv(): WatchCsvConfig {
  return {
    enabled: false,
    folder: "",
    fileName: "watch-new-items",
    format: "csv",
    writeMode: "append",
    columns: DEFAULT_COLUMNS,
  };
}

export function WatchCsvOptions({
  value,
  onChange,
  variables,
}: {
  value: WatchCsvConfig;
  onChange: (next: WatchCsvConfig) => void;
  variables: string[];
}) {
  const [pickerOpen, setPickerOpen] = useState(false);
  const [extra, setExtra] = useState("");

  useEffect(() => {
    // Keep defaults valid when a watch field is removed.
    const allowed = new Set(variables);
    let changed = false;
    const columns = value.columns.map((column) => {
      if (column.variable && !allowed.has(column.variable)) {
        changed = true;
        return { ...column, variable: variables[0] ?? "" };
      }
      return column;
    });
    if (changed) onChange({ ...value, columns });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [variables.join("|")]);

  const update = (patch: Partial<WatchCsvConfig>) => onChange({ ...value, ...patch });
  const updateColumn = (index: number, patch: Partial<WatchCsvColumn>) =>
    update({
      columns: value.columns.map((column, position) =>
        position === index ? { ...column, ...patch } : column,
      ),
    });

  const addColumn = () => {
    if (!variables.length) return;
    update({
      columns: [
        ...value.columns,
        { header: extra.trim() || "Value", variable: variables[0], enabled: true },
      ],
    });
    setExtra("");
  };

  const path = value.folder
    ? `${value.folder.replace(/\/$/, "")}/${value.fileName.trim() || "watch-new-items"}.csv`
    : `${value.fileName.trim() || "watch-new-items"}.csv`;

  return (
    <div className="space-y-3 rounded-xl border border-line bg-surface2/40 p-3">
      <div className="flex items-center justify-between gap-3">
        <div>
          <p className="text-sm font-medium text-text">Also save new items</p>
          <p className="mt-0.5 text-xs text-muted">
            The file stays inside this workspace&apos;s saved files.
          </p>
        </div>
        <Switch
          checked={value.enabled}
          onChange={(enabled) => update({ enabled })}
          label="Save new items to a file"
        />
      </div>

      {value.enabled ? (
        <>
          <Field label="Folder" htmlFor="watch-csv-folder">
            <div className="flex gap-2">
              <Input
                id="watch-csv-folder"
                value={value.folder ? `Saved files/${value.folder}` : "Saved files"}
                readOnly
              />
              <Button
                type="button"
                size="sm"
                variant="secondary"
                onClick={() => setPickerOpen(true)}
              >
                <FolderOpen size={12} /> Choose
              </Button>
            </div>
          </Field>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label="File name" htmlFor="watch-csv-name">
              <Input
                id="watch-csv-name"
                value={value.fileName}
                onChange={(event) => update({ fileName: event.target.value })}
                placeholder="watch-new-items"
              />
            </Field>
            <Field label="If the file already exists" htmlFor="watch-csv-mode">
              <Select
                id="watch-csv-mode"
                value={value.writeMode}
                onChange={(event) =>
                  update({ writeMode: event.target.value as "append" | "overwrite" })
                }
              >
                <option value="append">Add new rows (recommended)</option>
                <option value="overwrite">Replace the file</option>
              </Select>
            </Field>
          </div>

          <div className="space-y-2">
            <div className="flex items-center justify-between gap-2">
              <p className="text-xs font-medium text-text">Columns</p>
              <span className="text-[11px] text-faint">
                {value.columns.filter((column) => column.enabled).length} included
              </span>
            </div>
            <div className="space-y-1.5">
              {value.columns.map((column, index) => (
                <div
                  key={`${column.variable}-${index}`}
                  className="grid grid-cols-[auto_1fr_1fr_auto] items-center gap-2 rounded-lg border border-line bg-surface px-2 py-1.5"
                >
                  <input
                    type="checkbox"
                    checked={column.enabled}
                    onChange={(event) =>
                      updateColumn(index, { enabled: event.target.checked })
                    }
                    aria-label={`Include ${column.header}`}
                  />
                  <Input
                    value={column.header}
                    onChange={(event) => updateColumn(index, { header: event.target.value })}
                    placeholder="Column name"
                  />
                  <Select
                    value={column.variable}
                    onChange={(event) => updateColumn(index, { variable: event.target.value })}
                  >
                    {variables.map((name) => (
                      <option key={name} value={name}>
                        {name}
                      </option>
                    ))}
                  </Select>
                  <button
                    type="button"
                    aria-label={`Remove ${column.header}`}
                    className="rounded p-1 text-faint hover:text-danger"
                    onClick={() =>
                      update({
                        columns: value.columns.filter((_, position) => position !== index),
                      })
                    }
                  >
                    <Trash2 size={12} />
                  </button>
                </div>
              ))}
            </div>
            <div className="flex gap-2">
              <Input
                value={extra}
                onChange={(event) => setExtra(event.target.value)}
                placeholder="Another column name"
              />
              <Button
                type="button"
                size="sm"
                variant="secondary"
                onClick={addColumn}
                disabled={!variables.length}
              >
                <Plus size={12} /> Add column
              </Button>
            </div>
          </div>

          <p className="text-[11px] text-faint">
            Saves to <span className="text-muted">{path}</span>
          </p>
        </>
      ) : null}

      {pickerOpen ? (
        <WorkspaceFilePicker
          foldersOnly
          title="Choose a folder for watch output"
          onClose={() => setPickerOpen(false)}
          onPick={() => undefined}
          onPickRel={(rel) => {
            update({ folder: rel });
            setPickerOpen(false);
          }}
        />
      ) : null}
    </div>
  );
}
