import { useEffect } from "react";
import { Navigate, Route, Routes } from "react-router-dom";

import { AppShell } from "./components/AppShell";
import { AgentDetail } from "./pages/AgentDetail";
import { Agents } from "./pages/Agents";
import { Backups } from "./pages/Backups";
import { Diagnostics } from "./pages/Diagnostics";
import { Files } from "./pages/Files";
import { Guide } from "./pages/Guide";
import { Home } from "./pages/Home";
import { ProfileDetail } from "./pages/ProfileDetail";
import { Profiles } from "./pages/Profiles";
import { Settings } from "./pages/Settings";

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
        <Route path="agents" element={<Agents />} />
        <Route path="agents/:agentId" element={<AgentDetail />} />
        <Route path="backups" element={<Backups />} />
        <Route path="files" element={<Files />} />
        <Route path="guide" element={<Guide />} />
        <Route path="diagnostics" element={<Diagnostics />} />
        <Route path="runtimes" element={<Navigate to="/diagnostics" replace />} />
        <Route path="settings" element={<Settings />} />
      </Route>
    </Routes>
  );
}
