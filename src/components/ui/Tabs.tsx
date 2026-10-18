import { useState, type ReactNode } from "react";

export interface TabItem {
  id: string;
  label: string;
  content: ReactNode;
}

export function Tabs({
  items,
  initial,
  active,
  onChange,
  testId,
}: {
  items: TabItem[];
  initial?: string;
  /** Controlled mode: the parent owns the active tab (e.g. to switch tabs
   * from inside a panel). Uncontrolled when absent. */
  active?: string;
  onChange?: (id: string) => void;
  testId?: string;
}) {
  const [internal, setInternal] = useState(initial ?? items[0]?.id ?? "");
  const selected = active ?? internal;
  const current = items.find((item) => item.id === selected) ?? items[0];
  const select = (id: string) => {
    if (active === undefined) setInternal(id);
    onChange?.(id);
  };
  return (
    <div data-testid={testId}>
      <div role="tablist" className="flex gap-1 rounded-xl border border-line bg-surface2 p-1">
        {items.map((item) => (
          <button
            key={item.id}
            role="tab"
            type="button"
            aria-selected={current?.id === item.id}
            onClick={() => select(item.id)}
            className={`flex-1 cursor-pointer rounded-lg px-3 py-1.5 text-sm font-medium transition-all duration-150 focus-visible:outline-2 focus-visible:outline-brand-500 ${
              current?.id === item.id
                ? "bg-surface text-text shadow-sm"
                : "text-muted hover:bg-surface hover:text-text"
            }`}
          >
            {item.label}
          </button>
        ))}
      </div>
      <div role="tabpanel" className="mt-4">
        {current?.content}
      </div>
    </div>
  );
}
