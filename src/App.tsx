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
