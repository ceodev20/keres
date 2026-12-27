import { lazy, Suspense, useEffect, type ReactNode } from "react";
import { Navigate, Route, Routes } from "react-router-dom";

import { AppShell } from "./components/AppShell";
import { useDeveloperMode } from "./hooks/useDeveloperMode";
import { useWatchStore } from "./stores/watchStore";

const AgentDetail = lazy(() =>
  import("./pages/AgentDetail").then((m) => ({ default: m.AgentDetail })),
);
const Agents = lazy(() => import("./pages/Agents").then((m) => ({ default: m.Agents })));
const Backups = lazy(() => import("./pages/Backups").then((m) => ({ default: m.Backups })));
const Browsers = lazy(() => import("./pages/Browsers").then((m) => ({ default: m.Browsers })));
const CloudPage = lazy(() => import("./pages/Cloud").then((m) => ({ default: m.CloudPage })));
const Diagnostics = lazy(() =>
  import("./pages/Diagnostics").then((m) => ({ default: m.Diagnostics })),
);
const Files = lazy(() => import("./pages/Files").then((m) => ({ default: m.Files })));
const Home = lazy(() => import("./pages/Home").then((m) => ({ default: m.Home })));
const ProfileDetail = lazy(() =>
  import("./pages/ProfileDetail").then((m) => ({ default: m.ProfileDetail })),
);
const Profiles = lazy(() => import("./pages/Profiles").then((m) => ({ default: m.Profiles })));
const Settings = lazy(() => import("./pages/Settings").then((m) => ({ default: m.Settings })));
const TaskStudio = lazy(() =>
  import("./pages/TaskStudio").then((m) => ({ default: m.TaskStudio })),
);
const Workspaces = lazy(() =>
  import("./pages/Workspaces").then((m) => ({ default: m.Workspaces })),
);

/** Developer Mode gate (ADR-070 D3): hidden, not deleted. */
function DeveloperOnly({ children }: { children: ReactNode }) {
  const developerMode = useDeveloperMode();
  if (!developerMode) return <Navigate to="/settings" replace />;
  return <>{children}</>;
}

export default function App() {
  // The app is on screen now — the inline boot splash has done its job.
  // It paints before the bundle is parsed, which is what makes Keres appear
  // instantly on a slow machine; it must go the moment React has committed.
  useEffect(() => {
    const splash = document.getElementById("keres-boot");
    if (!splash) return;
    splash.style.opacity = "0";
    splash.style.transition = "opacity 180ms ease-out";
    window.setTimeout(() => splash.remove(), 220);
  }, []);

  useEffect(() => {
    void useWatchStore.getState().initEvents();
    void useWatchStore.getState().loadAll();
  }, []);

  return (
    <Suspense
      fallback={
        <div className="grid min-h-[50vh] place-items-center text-sm text-muted">
          Loading Keres…
        </div>
      }
    >
      <Routes>
        <Route element={<AppShell />}>
          <Route index element={<Home />} />
          <Route path="profiles" element={<Profiles />} />
          <Route path="profiles/:profileId" element={<ProfileDetail />} />
          <Route path="browsers" element={<Browsers />} />
          <Route path="agents" element={<Agents />} />
          <Route path="agents/:agentId" element={<AgentDetail />} />
          <Route path="create" element={<TaskStudio />} />
          <Route path="tasks/:taskId/studio" element={<TaskStudio />} />
          <Route path="tasks/new" element={<Navigate to="/create" replace />} />
          <Route path="tasks" element={<Navigate to="/agents" replace />} />
          <Route path="backups" element={<Backups />} />
          <Route path="cloud" element={<CloudPage />} />
          <Route path="workspaces" element={<Workspaces />} />
          <Route path="files" element={<Files />} />
          <Route path="guide" element={<Navigate to="/settings" replace />} />
          <Route
            path="diagnostics"
            element={
              <DeveloperOnly>
                <Diagnostics />
              </DeveloperOnly>
            }
          />
          <Route path="runtimes" element={<Navigate to="/diagnostics" replace />} />
          <Route path="settings" element={<Settings />} />
        </Route>
      </Routes>
    </Suspense>
  );
}
