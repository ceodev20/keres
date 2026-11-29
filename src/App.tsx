import { useEffect, type ReactNode } from "react";
import { Navigate, Route, Routes } from "react-router-dom";

import { AppShell } from "./components/AppShell";
import { useDeveloperMode } from "./hooks/useDeveloperMode";
import { AgentDetail } from "./pages/AgentDetail";
import { Agents } from "./pages/Agents";
import { Backups } from "./pages/Backups";
import { Browsers } from "./pages/Browsers";
import { CloudPage } from "./pages/Cloud";
import { Diagnostics } from "./pages/Diagnostics";
import { Files } from "./pages/Files";
import { Guide } from "./pages/Guide";
import { Home } from "./pages/Home";
import { ProfileDetail } from "./pages/ProfileDetail";
import { Profiles } from "./pages/Profiles";
import { Settings } from "./pages/Settings";
import { TaskStudio } from "./pages/TaskStudio";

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

  return (
    <Routes>
      <Route element={<AppShell />}>
        <Route index element={<Home />} />
        <Route path="profiles" element={<Profiles />} />
        <Route path="profiles/:profileId" element={<ProfileDetail />} />
        <Route path="browsers" element={<Browsers />} />
        <Route path="agents" element={<Agents />} />
        <Route path="agents/:agentId" element={<AgentDetail />} />
        <Route path="create" element={<TaskStudio />} />
        <Route path="tasks/new" element={<Navigate to="/create" replace />} />
        <Route path="tasks" element={<Navigate to="/agents" replace />} />
        <Route path="backups" element={<Backups />} />
        <Route path="cloud" element={<CloudPage />} />
        <Route path="files" element={<Files />} />
        <Route path="guide" element={<Guide />} />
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
  );
}
