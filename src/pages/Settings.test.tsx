import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Settings } from "./Settings";
import { resetAuthStore } from "../stores/authStore";

function renderSettings() {
  return render(
    <MemoryRouter>
      <Settings />
    </MemoryRouter>,
  );
}

const mock = vi.hoisted(() => {
  const config = {
    schemaVersion: 4,
    application: { windowTitle: "Keres", theme: "system", language: "en" },
    runtime: { runtimeDir: "runtimes" },
    storage: { dataDir: null, cacheDir: null, logDir: null },
    logging: { level: "info", maxFileSizeBytes: 5242880, maxFiles: 10 },
    update: { enabled: true, channel: "stable", checkOnStartup: true, feedUrl: "" },
    mcp: { enabled: true, port: 9378, defaultPreset: "browse_and_interact" },
    gateway: { enabled: true, port: 9379 },
    developerAccess: { developerMode: false, showEndpoints: false },
    autonomy: {
      preset: "automatic",
      notifyOnCompletion: true,
      notifyOnFailure: true,
      reportChannels: [],
    },
  } as const;
  return {
    config,
    updateConfig: vi.fn(),
    load: vi.fn(),
    setDeveloperMode: vi.fn().mockResolvedValue(true),
  };
});

vi.mock("../services/ipc", () => ({
  updateConfig: mock.updateConfig,
}));

vi.mock("../services/updates", () => ({
  getUpdatesStatus: vi.fn().mockResolvedValue({
    currentVersion: "0.1.0",
    channel: "stable",
    enabled: true,
    checkOnStartup: true,
    feedUrlConfigured: false,
    lastCheck: null,
  }),
  checkForUpdates: vi.fn().mockResolvedValue({ kind: "upToDate", currentVersion: "0.1.0" }),
  installUpdate: vi.fn().mockResolvedValue({ launchedInstaller: true, stagedPath: "staged" }),
}));

vi.mock("../services/mcp", () => ({
  getMcpStatus: vi.fn().mockResolvedValue({
    enabled: true,
    running: true,
    port: 9378,
    url: "http://127.0.0.1:9378/mcp",
    defaultPreset: "browse_and_interact",
    connections: 0,
  }),
  configureMcp: vi.fn(),
  rotateMcpToken: vi.fn().mockResolvedValue(undefined),
  revealMcpToken: vi.fn().mockResolvedValue("t".repeat(32)),
}));

vi.mock("../services/gateway", () => ({
  getGatewayStatus: vi.fn().mockResolvedValue({
    enabled: true,
    running: true,
    port: 9379,
    url: "ws://127.0.0.1:9379/gateway",
    connections: 0,
  }),
  configureGateway: vi.fn(),
  rotateGatewayToken: vi.fn().mockResolvedValue(undefined),
  revealGatewayToken: vi.fn().mockResolvedValue("g".repeat(32)),
  configureDevAccess: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../services/tenancy", () => ({
  listTenancy: vi.fn().mockResolvedValue([]),
  getCredits: vi.fn().mockResolvedValue(null),
  updateWorkspaceSettings: vi.fn(),
  setWorkspaceAvailability: vi.fn(),
}));

vi.mock("../services/billing", () => ({
  getBillingCatalog: vi.fn().mockResolvedValue({
    provider: "freemius",
    configured: true,
    products: [],
  }),
  getBillingSummary: vi.fn().mockResolvedValue(null),
  startBillingCheckout: vi.fn(),
}));

vi.mock("../services/logger", () => ({
  logInfo: vi.fn(),
  logError: vi.fn(),
  logWarn: vi.fn(),
  logDebug: vi.fn(),
  logTrace: vi.fn(),
}));

vi.mock("../services/integrations", () => ({
  integrationsStatus: vi.fn().mockResolvedValue({
    configured: false,
    health: "disconnected",
    accountCount: 0,
  }),
  setIntegrationsKey: vi.fn(),
  clearIntegrationsKey: vi.fn(),
  testIntegrations: vi.fn(),
  listToolkits: vi.fn().mockResolvedValue([]),
  listIntegrationTools: vi.fn().mockResolvedValue([]),
  listAccounts: vi.fn().mockResolvedValue([]),
  connectAccount: vi.fn(),
  disconnectAccount: vi.fn(),
  setAccountEnabled: vi.fn(),
  executeIntegrationTool: vi.fn(),
  getIntegrationMode: vi.fn().mockResolvedValue("auto"),
  setIntegrationMode: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("../services/auth", () => ({
  authStatus: vi.fn().mockResolvedValue({
    signedIn: false,
    displayLabel: null,
    plan: "free",
    stale: false,
    deviceCount: 0,
    profileCap: 5,
    syncAvailable: false,
    cliAvailable: false,
  }),
  authSignIn: vi.fn(),
  authPoll: vi.fn(),
  authSignOut: vi.fn(),
  authDevices: vi.fn().mockResolvedValue([]),
  authRevokeDevice: vi.fn(),
  authEntitlements: vi.fn(),
  authRequireFeature: vi.fn(),
  authBackend: vi.fn().mockResolvedValue({
    mode: "connected",
    url: "https://api.keresruntime.com",
    defaultUrl: "https://api.keresruntime.com",
    envOverride: false,
  }),
  authSetBackend: vi.fn(),
  authCheckout: vi.fn(),
}));

vi.mock("../services/opener", () => ({
  tryOpenExternalUrl: vi.fn().mockResolvedValue({ ok: true, method: "system" }),
  openExternalUrl: vi.fn().mockResolvedValue(true),
  copyText: vi.fn().mockResolvedValue(true),
}));

vi.mock("../stores/appStore", () => ({
  useAppStore: (selector: (state: unknown) => unknown) =>
    selector({
      config: mock.config,
      load: mock.load,
      setDeveloperMode: mock.setDeveloperMode,
    }),
}));

describe("Settings", () => {
  beforeEach(() => {
    mock.updateConfig.mockReset();
    mock.load.mockReset();
    mock.setDeveloperMode.mockClear();
    (
      mock.config.developerAccess as unknown as {
        developerMode: boolean;
        showEndpoints: boolean;
      }
    ).developerMode = false;
    resetAuthStore();
  });

  it("shows the basic sections and gated Developer Mode by default", () => {
    renderSettings();

    expect(screen.getByTestId("appearance-section")).toBeInTheDocument();
    expect(screen.queryByTestId("general-section")).not.toBeInTheDocument();
    expect(screen.getByTestId("account-section")).toBeInTheDocument();
    expect(screen.getByTestId("integrations-section")).toBeInTheDocument();
    expect(screen.getByTestId("advanced-section")).toBeInTheDocument();
    // Developer surfaces do not render until the switch is on (ADR-070).
    expect(screen.queryByTestId("ai-access-section")).not.toBeInTheDocument();
    expect(screen.queryByTestId("developer-access-section")).not.toBeInTheDocument();
    // The dead Language field stays gone; log level lives on Diagnostics now.
    expect(screen.queryByLabelText("Language")).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Log level")).not.toBeInTheDocument();
    expect(screen.getByRole("radiogroup", { name: "Theme" })).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Developer Mode" })).toHaveAttribute(
      "aria-checked",
      "false",
    );
  });

  it("reveals developer surfaces when Developer Mode is on", () => {
    (
      mock.config.developerAccess as unknown as {
        developerMode: boolean;
        showEndpoints: boolean;
      }
    ).developerMode = true;

    renderSettings();

    expect(screen.getByTestId("ai-access-section")).toBeInTheDocument();
    expect(screen.getByTestId("developer-access-section")).toBeInTheDocument();
    expect(screen.queryByTestId("integrations-advanced-section")).not.toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "Developer Mode" })).toHaveAttribute(
      "aria-checked",
      "true",
    );
  });

  it("persists the Developer Mode switch", async () => {
    renderSettings();
    fireEvent.click(screen.getByRole("switch", { name: "Developer Mode" }));
    await waitFor(() => expect(mock.setDeveloperMode).toHaveBeenCalledWith(true));
  });

  it("applies theme choice instantly through the theme store", async () => {
    const { useThemeStore } = await import("../stores/themeStore");

    renderSettings();
    fireEvent.click(screen.getByRole("radio", { name: "Dark theme" }));

    await waitFor(() => {
      expect(useThemeStore.getState().choice).toBe("dark");
      expect(document.documentElement.classList.contains("dark")).toBe(true);
    });
    expect(mock.updateConfig).not.toHaveBeenCalled();
  });
});
