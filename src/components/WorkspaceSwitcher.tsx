import { useEffect, useState } from "react";
import { Building2, Check, ChevronDown, Plus } from "lucide-react";
import { Link } from "react-router-dom";

import { useAuthStore } from "../stores/authStore";
import { useWorkspaceStore } from "../stores/workspaceStore";

export function WorkspaceSwitcher() {
  const signedIn = useAuthStore((state) => state.status?.signedIn ?? false);
  const orgs = useWorkspaceStore((state) => state.orgs);
  const selected = useWorkspaceStore((state) => state.selectedWorkspaceId);
  const load = useWorkspaceStore((state) => state.load);
  const activate = useWorkspaceStore((state) => state.activate);
  const switching = useWorkspaceStore((state) => state.switching);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    if (signedIn) void load();
  }, [signedIn, load]);

  const options = orgs.flatMap((org) =>
    org.workspaces.map((workspace) => ({
      id: workspace.workspaceId,
      label: workspace.personal ? "Default workspace" : workspace.name,
      org: org.org.name,
    })),
  );
  if (!signedIn || options.length === 0) return null;
  const current = options.find((option) => option.id === selected) ?? options[0];

  return (
    <div className="relative">
      <button
        type="button"
        onClick={() => setOpen((value) => !value)}
        className="flex max-w-[220px] items-center gap-1.5 rounded-xl border border-line bg-surface px-2.5 py-1.5 text-xs text-muted transition-colors hover:border-brand-500/40 hover:text-text"
        aria-expanded={open}
      >
        <Building2 size={13} className="shrink-0 text-brand-500" />
        <span className="truncate text-text">{current.label}</span>
        <ChevronDown size={12} className="shrink-0" />
      </button>
      {switching ? (
        <div className="fixed inset-0 z-[200] flex flex-col items-center justify-center gap-3 bg-black/70 text-center backdrop-blur-sm">
          <div className="h-6 w-6 animate-spin rounded-full border-2 border-white/30 border-t-white" />
          <p className="text-sm font-medium text-white">Switching workspace…</p>
          <p className="max-w-xs text-xs text-white/70">
            Loading this workspace&apos;s profiles, schedules, files, and backups. Running browsers
            stay open.
          </p>
        </div>
      ) : null}
      {open ? (
        <>
          <button
            type="button"
            className="fixed inset-0 z-30 cursor-default"
            aria-label="Close workspace menu"
            onClick={() => setOpen(false)}
          />
          <div className="absolute right-0 z-40 mt-1 w-64 rounded-xl border border-line bg-surface p-1.5 shadow-xl">
            <p className="px-2 py-1 text-[10px] font-semibold uppercase tracking-wide text-faint">
              {current.org}
            </p>
            {options.map((option) => (
              <button
                key={option.id}
                type="button"
                onClick={() => {
                  if (option.id === current.id) {
                    setOpen(false);
                    return;
                  }
                  setOpen(false);
                  void activate(option.id).catch((cause) => {
                    window.alert(
                      cause instanceof Error ? cause.message : "Could not switch workspace.",
                    );
                  });
                }}
                className={`flex w-full items-center justify-between rounded-lg px-2 py-1.5 text-left text-xs ${
                  option.id === current.id
                    ? "bg-surface2 text-text"
                    : "text-muted hover:bg-surface2"
                }`}
              >
                <span className="truncate">{option.label}</span>
                {option.id === current.id ? <Check size={13} className="text-brand-500" /> : null}
              </button>
            ))}
            <div className="my-1 border-t border-line" />
            <Link
              to="/workspaces"
              onClick={() => setOpen(false)}
              className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-xs font-medium text-text hover:bg-surface2"
            >
              <Plus size={13} /> New workspace
            </Link>
            <Link
              to="/workspaces"
              onClick={() => setOpen(false)}
              className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-xs text-muted hover:bg-surface2"
            >
              Manage workspaces
            </Link>
          </div>
        </>
      ) : null}
    </div>
  );
}
