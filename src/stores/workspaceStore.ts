import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";

import { listTenancy, type TenancyOrg } from "../services/tenancy";

const STORAGE_KEY = "keres.workspace.selected";
let activationInFlight = false;

interface WorkspaceState {
  orgs: TenancyOrg[];
  selectedWorkspaceId: string;
  loading: boolean;
  switching: boolean;
  load: () => Promise<void>;
  select: (workspaceId: string) => void;
  /** Persist the local workspace and restart so every store is rebuilt. */
  activate: (workspaceId: string) => Promise<void>;
}

export const useWorkspaceStore = create<WorkspaceState>((set, get) => ({
  orgs: [],
  selectedWorkspaceId: localStorage.getItem(STORAGE_KEY) ?? "",
  loading: false,
  switching: false,
  async load() {
    set({ loading: true });
    try {
      const orgs = await listTenancy();
      set({ orgs });
      const ids = orgs.flatMap((org) => org.workspaces.map((workspace) => workspace.workspaceId));
      let next = get().selectedWorkspaceId;
      if (!next || !ids.includes(next)) {
        const personal = orgs
          .flatMap((org) => org.workspaces)
          .find((workspace) => workspace.personal);
        next = personal?.workspaceId ?? ids[0] ?? "";
        if (next) localStorage.setItem(STORAGE_KEY, next);
        set({ selectedWorkspaceId: next });
      }
      if (next && !activationInFlight) {
        activationInFlight = true;
        try {
          const active = await invoke<{ workspaceId: string }>("workspace_active");
          if (active.workspaceId !== next) {
            set({ switching: true });
            await invoke("workspace_activate", { workspaceId: next });
            window.location.reload();
          } else {
            activationInFlight = false;
          }
        } catch {
          activationInFlight = false;
          set({ switching: false });
        }
      }
    } catch {
      // Offline keeps the last selection.
    } finally {
      set({ loading: false });
    }
  },
  select(workspaceId) {
    localStorage.setItem(STORAGE_KEY, workspaceId);
    set({ selectedWorkspaceId: workspaceId });
  },
  async activate(workspaceId) {
    if (get().switching) return;
    localStorage.setItem(STORAGE_KEY, workspaceId);
    set({ selectedWorkspaceId: workspaceId, switching: true });
    try {
      await invoke("workspace_activate", { workspaceId });
      window.location.reload();
    } catch (cause) {
      set({ switching: false });
      throw cause;
    }
  },
}));
