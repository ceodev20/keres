import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { api, setApiWorkspace } from "./api";

export interface WorkspaceOption {
  orgId: string;
  orgName: string;
  workspaceId: string;
  name: string;
  role: string;
  personal: boolean;
}

interface WorkspaceValue {
  workspaces: WorkspaceOption[];
  current: WorkspaceOption | null;
  loading: boolean;
  switching: boolean;
  select: (workspaceId: string) => void;
  refresh: () => Promise<void>;
}

const WorkspaceContext = createContext<WorkspaceValue | null>(null);
const STORAGE_KEY = "keres.workspace.selected";
const initialWorkspace = localStorage.getItem(STORAGE_KEY) ?? "";
setApiWorkspace(initialWorkspace);

export function WorkspaceProvider({ children }: { children: ReactNode }) {
  const [workspaces, setWorkspaces] = useState<WorkspaceOption[]>([]);
  const [selected, setSelected] = useState<string>(initialWorkspace);
  const [switching, setSwitching] = useState(false);
  const [loading, setLoading] = useState(true);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const response = await api.orgs();
      const options: WorkspaceOption[] = [];
      for (const org of response.organizations) {
        for (const workspace of org.workspaces) {
          options.push({
            orgId: org.org.orgId,
            orgName: org.org.name,
            workspaceId: workspace.workspaceId,
            name: workspace.name,
            role: workspace.role,
            personal: workspace.personal,
          });
        }
      }
      setWorkspaces(options);
      setSelected((current) => {
        if (current && options.some((entry) => entry.workspaceId === current)) return current;
        const personal = options.find((entry) => entry.personal) ?? options[0];
        if (personal) {
          localStorage.setItem(STORAGE_KEY, personal.workspaceId);
          setApiWorkspace(personal.workspaceId);
        }
        return personal?.workspaceId ?? "";
      });
    } catch {
      // Offline or signed out: keep cached selection.
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const select = useCallback((workspaceId: string) => {
    localStorage.setItem(STORAGE_KEY, workspaceId);
    setApiWorkspace(workspaceId);
    setSwitching(true);
    setSelected(workspaceId);
    window.setTimeout(() => setSwitching(false), 420);
  }, []);

  const current = useMemo(
    () => workspaces.find((entry) => entry.workspaceId === selected) ?? null,
    [workspaces, selected],
  );

  const value = useMemo(
    () => ({ workspaces, current, loading, switching, select, refresh }),
    [workspaces, current, loading, switching, select, refresh],
  );
  return <WorkspaceContext.Provider value={value}>{children}</WorkspaceContext.Provider>;
}

export function useWorkspace(): WorkspaceValue {
  const value = useContext(WorkspaceContext);
  if (!value) throw new Error("Workspace context is unavailable");
  return value;
}
