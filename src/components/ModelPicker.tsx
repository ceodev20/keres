import { useState } from "react";

import { Check, ChevronDown } from "lucide-react";

import { Field, Input } from "./ui";

/** Searchable model picker: provider model lists can be hundreds long, so a
 * native select is unusable. A toggle button opens a listbox with a search
 * field; typing filters by model id. Remount per provider via `key`.
 *
 * With `allowAuto` the list gains an explicit "Auto" row (value `""`) that
 * resolves server-side to the first connected provider's first model — the
 * recorder's AI sheet uses this so an empty model choice is a real,
 * working choice rather than a broken blank value.
 */
export function ModelPicker({
  models,
  value,
  onChange,
  allowAuto = false,
  idPrefix = "model",
  emptyHint = "No models yet.",
}: {
  models: { id: string }[];
  value: string;
  onChange: (id: string) => void;
  allowAuto?: boolean;
  idPrefix?: string;
  emptyHint?: string;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const needle = query.trim().toLowerCase();
  const filtered = needle
    ? models.filter((model) => model.id.toLowerCase().includes(needle))
    : models;
  const autoShown = allowAuto && (!needle || "auto".includes(needle));

  const selectId = `${idPrefix}-select`;
  const searchId = `${idPrefix}-search`;
  const listId = `${idPrefix}-list`;

  if (models.length === 0 && !allowAuto) {
    return (
      <Field label="Model" htmlFor={selectId}>
        <button
          type="button"
          id={selectId}
          disabled
          data-testid={selectId}
          className="w-full cursor-not-allowed rounded-xl border border-line bg-surface px-3 py-2 text-left text-sm text-faint"
        >
          {emptyHint}
        </button>
      </Field>
    );
  }

  const label =
    value || (allowAuto ? "Auto — first connected model" : `Choose a model… (${models.length})`);

  return (
    <Field label="Model" htmlFor={open ? searchId : selectId}>
      <div className="relative">
        <button
          type="button"
          id={selectId}
          onClick={() => {
            setOpen((was) => !was);
            setQuery("");
          }}
          aria-expanded={open}
          aria-haspopup="listbox"
          data-testid={selectId}
          className="flex w-full items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2 text-left text-sm text-text focus-visible:outline-2 focus-visible:outline-brand-500"
        >
          <span className="min-w-0 flex-1 truncate">{label}</span>
          <ChevronDown
            size={14}
            aria-hidden="true"
            className={`shrink-0 text-faint transition-transform ${open ? "rotate-180" : ""}`}
          />
        </button>
        {open ? (
          <div className="absolute inset-x-0 top-full z-20 mt-1 overflow-hidden rounded-xl border border-line bg-surface shadow-lg">
            {models.length > 6 ? (
              <div className="border-b border-line p-1.5">
                <Input
                  id={searchId}
                  value={query}
                  onChange={(event) => setQuery(event.target.value)}
                  placeholder={`Search ${models.length} models…`}
                  data-testid={searchId}
                />
              </div>
            ) : null}
            <ul role="listbox" className="max-h-48 overflow-y-auto p-1" data-testid={listId}>
              {autoShown ? (
                <li key="__auto__">
                  <button
                    type="button"
                    role="option"
                    aria-selected={value === ""}
                    onClick={() => {
                      onChange("");
                      setOpen(false);
                      setQuery("");
                    }}
                    data-testid={`${idPrefix}-option-auto`}
                    className={`flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-surface2 ${
                      value === "" ? "font-medium text-text" : "text-muted"
                    }`}
                  >
                    <span className="min-w-0 flex-1 truncate">Auto — first connected model</span>
                    {value === "" ? (
                      <Check size={13} aria-hidden="true" className="shrink-0 text-brand-500" />
                    ) : null}
                  </button>
                </li>
              ) : null}
              {filtered.map((model) => (
                <li key={model.id}>
                  <button
                    type="button"
                    role="option"
                    aria-selected={value === model.id}
                    onClick={() => {
                      onChange(model.id);
                      setOpen(false);
                      setQuery("");
                    }}
                    data-testid={`${idPrefix}-option-${model.id}`}
                    className={`flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-surface2 ${
                      value === model.id ? "font-medium text-text" : "text-muted"
                    }`}
                  >
                    <span className="min-w-0 flex-1 truncate">{model.id}</span>
                    {value === model.id ? (
                      <Check size={13} aria-hidden="true" className="shrink-0 text-brand-500" />
                    ) : null}
                  </button>
                </li>
              ))}
              {!autoShown && filtered.length === 0 ? (
                <li className="px-2.5 py-2 text-xs text-muted">No models match “{query}”.</li>
              ) : null}
            </ul>
          </div>
        ) : null}
      </div>
    </Field>
  );
}
