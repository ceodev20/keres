import { useEffect, useMemo, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  FolderOpen,
  Home,
  LayoutGrid,
  Plus,
  Search,
  Settings2,
  TerminalSquare,
} from "lucide-react";

import { profileBrowserLabel } from "../lib/engines";
import { useProfileStore } from "../stores/profileStore";
import { useDeveloperMode } from "../hooks/useDeveloperMode";

interface Command {
  id: string;
  label: string;
  hint?: string;
  icon: typeof Home;
  run: () => void;
}

export function CommandBar({ open, onClose }: { open: boolean; onClose: () => void }) {
  const navigate = useNavigate();
  const profiles = useProfileStore((state) => state.profiles);
  const launch = useProfileStore((state) => state.launch);
  const busyId = useProfileStore((state) => state.busyId);
  const developerMode = useDeveloperMode();
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setCursor(0);
      window.setTimeout(() => inputRef.current?.focus(), 0);
    }
  }, [open]);

  const commands = useMemo<Command[]>(() => {
    const nav: Command[] = [
      {
        id: "nav-home",
        label: "Go to Home",
        icon: Home,
        run: () => navigate("/"),
      },
      {
        id: "nav-profiles",
        label: "Go to Profiles",
        icon: LayoutGrid,
        run: () => navigate("/profiles"),
      },
      {
        id: "nav-tasks",
        label: "Go to Tasks",
        icon: LayoutGrid,
        run: () => navigate("/agents"),
      },
      {
        id: "nav-cloud",
        label: "Go to Cloud",
        icon: LayoutGrid,
        run: () => navigate("/cloud"),
      },
      {
        id: "nav-files",
        label: "Go to Files",
        icon: FolderOpen,
        run: () => navigate("/files"),
      },
      {
        id: "nav-backups",
        label: "Go to Backups",
        icon: LayoutGrid,
        run: () => navigate("/backups"),
      },
      ...(developerMode
        ? [
            {
              id: "nav-diagnostics",
              label: "Go to Diagnostics",
              icon: TerminalSquare,
              run: () => navigate("/diagnostics"),
            },
          ]
        : []),
      {
        id: "nav-settings",
        label: "Go to Settings",
        icon: Settings2,
        run: () => navigate("/settings"),
      },
      {
        id: "nav-browsers",
        label: "Go to Browser engines",
        icon: LayoutGrid,
        run: () => navigate("/browsers"),
      },
      {
        id: "action-new-profile",
        label: "Create a new profile",
        icon: Plus,
        run: () => navigate("/profiles?new=1"),
      },
    ];
    const profileCommands: Command[] = profiles.map((profile) => ({
      id: `launch-${profile.id}`,
      label: `Launch ${profile.name}`,
      hint: busyId === profile.id ? "launching..." : profileBrowserLabel(profile),
      icon: LayoutGrid,
      run: () => {
        // A second invoke while the first is still launching would spawn a
        // duplicate headed browser on the same user-data dir (flash + exit).
        // The backend also rejects it, but don't even send it.
        if (useProfileStore.getState().busyId === profile.id) return;
        void launch(profile.id);
        navigate("/profiles");
      },
    }));
    return [...nav, ...profileCommands];
  }, [navigate, profiles, launch, busyId, developerMode]);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (needle === "") return commands;
    return commands.filter(
      (command) =>
        command.label.toLowerCase().includes(needle) ||
        command.hint?.toLowerCase().includes(needle),
    );
  }, [commands, query]);

  if (!open) return null;

  function handleKeyDown(event: React.KeyboardEvent) {
    if (event.key === "Escape") {
      event.stopPropagation();
      onClose();
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setCursor((value) => Math.min(value + 1, filtered.length - 1));
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      setCursor((value) => Math.max(value - 1, 0));
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      const command = filtered[cursor];
      if (command) {
        onClose();
        command.run();
      }
    }
  }

  return (
    <div
      className="fixed inset-0 z-[55] flex items-start justify-center pt-[12vh]"
      role="dialog"
      aria-modal="true"
      aria-label="Command bar"
      data-testid="command-bar"
      onKeyDown={handleKeyDown}
    >
      <button
        type="button"
        aria-label="Close command bar"
        className="absolute inset-0 bg-black/50 backdrop-blur-sm"
        onClick={onClose}
      />
      <div className="relative w-full max-w-lg overflow-hidden rounded-2xl border border-line bg-surface shadow-glow-md">
        <div className="flex items-center gap-2 border-b border-line px-4 py-3">
          <Search size={15} className="shrink-0 text-faint" aria-hidden="true" />
          <input
            ref={inputRef}
            value={query}
            onChange={(event) => {
              setQuery(event.target.value);
              setCursor(0);
            }}
            placeholder="Type a command or search..."
            aria-label="Command search"
            data-testid="command-input"
            className="w-full bg-transparent text-sm text-text outline-none placeholder:text-faint"
          />
          <kbd className="rounded border border-line px-1.5 py-0.5 text-[10px] text-faint">Esc</kbd>
        </div>
        <ul className="max-h-72 overflow-y-auto p-1.5">
          {filtered.length === 0 ? (
            <li className="px-3 py-6 text-center text-sm text-faint">No matching commands</li>
          ) : (
            filtered.map((command, index) => (
              <li key={command.id}>
                <button
                  type="button"
                  onMouseEnter={() => setCursor(index)}
                  onClick={() => {
                    onClose();
                    command.run();
                  }}
                  className={`flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left text-sm transition-colors ${
                    index === cursor ? "bg-brand-500/10 text-text" : "text-muted"
                  }`}
                >
                  <command.icon size={15} aria-hidden="true" className="shrink-0 text-brand-500" />
                  <span className="flex-1">{command.label}</span>
                  {command.hint ? (
                    <span className="text-xs capitalize text-faint">{command.hint}</span>
                  ) : null}
                </button>
              </li>
            ))
          )}
        </ul>
      </div>
    </div>
  );
}
