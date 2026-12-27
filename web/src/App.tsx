import { Navigate, Route, Routes } from "react-router-dom";
import { DesktopPage } from "./pages/Desktop";
import { DeveloperPage } from "./pages/DeveloperPage";
import { McpPage } from "./pages/DevPages";
import { SignInPage } from "./pages/SignIn";
import { ClientAccessPage } from "./pages/ClientAccess";
import { OperatorPage } from "./pages/Operator";
import { MobileAlerts } from "./pages/mobile/Alerts";
import { BrowserSession } from "./pages/mobile/BrowserSession";
import { MobileCloud } from "./pages/mobile/Cloud";
import { MobileHome } from "./pages/mobile/Home";
import { MobileWork } from "./pages/mobile/Work";
import { MobileSettings } from "./pages/mobile/Settings";
import { MobileShell } from "./pages/mobile/Shell";

export default function App() {
  return (
    <Routes>
      <Route path="/" element={<Navigate to="/mobile/home" replace />} />
      <Route path="/desktop" element={<DesktopPage />} />
      <Route path="/developer" element={<DeveloperPage />} />
      <Route path="/developer/cli" element={<Navigate to="/developer/mcp" replace />} />
      <Route path="/developer/sdk" element={<Navigate to="/developer/mcp" replace />} />
      <Route path="/developer/playwright" element={<Navigate to="/developer/mcp" replace />} />
      <Route path="/developer/mcp" element={<McpPage />} />
      <Route path="/cli" element={<Navigate to="/developer/cli" replace />} />
      <Route path="/sdk" element={<Navigate to="/developer/sdk" replace />} />
      <Route path="/playwright" element={<Navigate to="/developer/playwright" replace />} />
      <Route path="/mcp" element={<Navigate to="/developer/mcp" replace />} />
      <Route path="/mobile/signin" element={<SignInPage />} />
      <Route path="/client" element={<ClientAccessPage />} />
      <Route path="/admin" element={<OperatorPage />} />
      <Route path="/operator" element={<Navigate to="/admin" replace />} />
      <Route path="/mobile" element={<MobileShell />}>
        <Route index element={<Navigate to="/mobile/home" replace />} />
        <Route path="home" element={<MobileHome />} />
        <Route path="cloud" element={<MobileCloud />} />
        <Route path="work" element={<MobileWork />} />
        <Route path="schedules" element={<Navigate to="/mobile/work?tab=schedules" replace />} />
        <Route
          path="schedules/:scheduleId"
          element={<Navigate to="/mobile/work?tab=schedules" replace />}
        />
        <Route path="alerts" element={<MobileAlerts />} />
        <Route path="settings" element={<MobileSettings />} />
        <Route path="session" element={<BrowserSession />} />
      </Route>
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}
