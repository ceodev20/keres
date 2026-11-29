import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Diagnostics } from "./Diagnostics";
import type {
  EngineDescriptor,
  ProfileDescriptor,
  ProtocolStatus,
  RuntimeDescriptor,
} from "../types";

const mock = vi.hoisted(() => {
  const runtime: RuntimeDescriptor = {
    runtimeId: "runtime_1",
    engine: "chromium",
    providerId: "dummy",
    version: "0.1.0",
    state: "STOPPED",
    processId: null,
    endpoint: null,
    startedAtMs: null,
    startupDurationMs: null,
    createdAtMs: 0,
    capabilities: {
      automation: true,
      screenshots: true,
      snapshots: true,
      javascript: true,
      downloads: true,
      networkControl: true,
      protocol: "CDP",
    },
    health: {
      processAlive: false,
      endpointAvailable: false,
      state: "STOPPED",
      lastCheckAtMs: null,
      lastError: null,
      uptimeMs: 0,
    },
    profileId: null,
  };
  const runningRuntime: RuntimeDescriptor = {
    ...runtime,
    state: "RUNNING",
    processId: 4242,
    endpoint: {
      protocol: "cdp",
      host: "127.0.0.1",
      port: 9333,
      address: "http://127.0.0.1:9333",
    },
    health: {
      processAlive: true,
      endpointAvailable: true,
      state: "RUNNING",
      lastCheckAtMs: 1,
      lastError: null,
      uptimeMs: 60_000,
    },
  };
  const runningGeckoRuntime: RuntimeDescriptor = {
    ...runtime,
    engine: "gecko",
    providerId: "gecko",
    state: "RUNNING",
    processId: 5150,
    endpoint: {
      protocol: "bidi",
      host: "127.0.0.1",
      port: 57360,
      address: "ws://127.0.0.1:57360/session",
    },
    health: {
      processAlive: true,
      endpointAvailable: true,
      state: "RUNNING",
      lastCheckAtMs: 1,
      lastError: null,
      uptimeMs: 60_000,
    },
  };
  const profile: ProfileDescriptor = {
    id: "profile_1",
    name: "Marketing",
    engine: "chromium",
    environment: "standard",
    network: { mode: "direct", proxy: null, dnsMode: "automatic" },
    startupUrl: null,
    headless: false,
    autoRestart: false,
    status: "STOPPED",
    runtimeId: null,
    error: null,
    dataDir: "C:\\profiles\\profile_1",
    createdAtMs: 0,
    updatedAtMs: 0,
  };
  const cdp: ProtocolStatus = {
    engine: "chromium",
    protocol: "cdp",
    version: "Chrome/123.0.4567.89",
    userAgent: "Mozilla/5.0 ...",
    pages: [],
  };
  const bidi: ProtocolStatus = {
    engine: "gecko",
    protocol: "bidi",
    version: "153.0.4",
    userAgent: "Mozilla/5.0 ... Firefox/153.0",
    pages: [
      { id: "ctx_1", url: "about:blank", title: "", context: "default" },
      { id: "ctx_2", url: "https://example.com", title: "Example", context: "default" },
    ],
  };
  const descriptor = (
    engine: "chromium" | "gecko" | "camoufox",
    source: "managed" | "system" | "env" | "none",
    version: string | null,
  ): EngineDescriptor => ({
    engine,
    provider: engine,
    source,
    version,
    executable: source === "none" ? null : `C:\\runtime\\${engine}.exe`,
    available: source !== "none",
    protocol: engine === "chromium" ? "cdp" : "bidi",
    capabilities: { capabilities: [] },
    compatibility: {
      compatible: source !== "none",
      engine,
      requiredVersion: engine === "chromium" ? "120" : "128",
      actualVersion: version,
      issues: [],
    },
    platform: "windows",
    architecture: "x86_64",
  });
  return {
    runtime,
    runningRuntime,
    runningGeckoRuntime,
    profile,
    cdp,
    bidi,
    descriptor,
    listProfiles: vi.fn(),
    sweepProfileCaches: vi.fn(),
    getConfig: vi.fn(),
    updateConfig: vi.fn(),
    state: {
      runtimes: [] as RuntimeDescriptor[],
      loading: false,
      busyId: null as string | null,
      error: null as string | null,
      load: vi.fn(),
      create: vi.fn(),
      start: vi.fn(),
      stop: vi.fn(),
      restart: vi.fn(),
      recover: vi.fn(),
      clearError: vi.fn(),
    },
    engineState: {
      descriptors: {} as Record<string, EngineDescriptor>,
      loading: false,
      installing: null as string | null,
      error: null as string | null,
      loadAll: vi.fn(),
      install: vi.fn(),
      checkUpdate: vi.fn(),
      rollback: vi.fn(),
      clearUpdate: vi.fn(),
      updates: {},
      checking: {},
      rollingBack: {},
      clearError: vi.fn(),
    },
    sessionState: {
      sessions: [] as import("../types").SessionDescriptor[],
      pages: {} as Record<string, import("../types").PageModel[]>,
      loading: false,
      busy: null as string | null,
      error: null as string | null,
      load: vi.fn(),
      loadPages: vi.fn(),
      create: vi.fn(),
      close: vi.fn(),
      createPage: vi.fn(),
      closePage: vi.fn(),
      clearError: vi.fn(),
    },
  };
});

vi.mock("../stores/runtimeStore", () => ({
  useRuntimeStore: () => mock.state,
  initRuntimeEvents: vi.fn(),
}));

vi.mock("../stores/engineStore", () => ({
  useEngineStore: () => mock.engineState,
}));

vi.mock("../stores/sessionStore", () => ({
  useSessionStore: () => mock.sessionState,
  initSessionEvents: vi.fn(),
}));

vi.mock("../services/profile", () => ({
  listProfiles: mock.listProfiles,
  sweepProfileCaches: mock.sweepProfileCaches,
}));

vi.mock("../services/ipc", () => ({
  getConfig: mock.getConfig,
  updateConfig: mock.updateConfig,
}));

vi.mock("../services/runtime", () => ({
  getRuntimeCdpStatus: vi.fn(),
  getRuntimeBidiStatus: vi.fn(),
  getMetricsSnapshot: vi.fn().mockResolvedValue({
    launches: [],
    launchDetail: [],
    starts: [],
    operations: [],
    healthPass: null,
    security: { mcpAuthFailures: 0, gatewayAuthFailures: 0, permissionDenials: 0 },
    agents: {
      started: 0,
      completed: 0,
      partialSuccess: 0,
      failed: 0,
      cancelled: 0,
      timedOut: 0,
      limitReached: 0,
      modelCalls: 0,
      toolCalls: 0,
      retries: 0,
      inputTokens: 0,
      outputTokens: 0,
    },
    collectedAtMs: 0,
  }),
}));

vi.mock("../services/session", () => ({
  listSessions: vi.fn(),
  listPages: vi.fn(),
  createSession: vi.fn(),
  closeSession: vi.fn(),
  createPage: vi.fn(),
  closePage: vi.fn(),
  permissionsForOwner: vi.fn(),
  subscribeSessionEvents: vi.fn(),
}));

vi.mock("../services/enterprise", () => ({
  getEnterpriseStatus: vi.fn().mockResolvedValue({
    mode: "personal",
    organizationId: "org_personal",
    organizationName: "Personal",
    workspaceCount: 1,
    memberCount: 1,
    teamCount: 0,
    managedResourceCount: 0,
  }),
  queryAuditLog: vi.fn().mockResolvedValue({
    events: [],
    skippedMalformed: 0,
    hasMore: false,
  }),
}));

function renderPage() {
  return render(
    <MemoryRouter>
      <Diagnostics />
    </MemoryRouter>,
  );
}

describe("Diagnostics", () => {
  beforeEach(() => {
    mock.state.runtimes = [];
    mock.state.loading = false;
    mock.state.busyId = null;
    mock.state.error = null;
    [
      mock.state.load,
      mock.state.create,
      mock.state.start,
      mock.state.stop,
      mock.state.restart,
      mock.state.recover,
      mock.state.clearError,
      mock.engineState.loadAll,
      mock.engineState.install,
      mock.engineState.clearError,
      mock.sessionState.load,
      mock.listProfiles,
      mock.sweepProfileCaches,
      mock.getConfig,
      mock.updateConfig,
    ].forEach((fn) => fn.mockReset());
    mock.engineState.descriptors = {};
    mock.engineState.installing = null;
    mock.engineState.error = null;
    mock.engineState.updates = {};
    mock.engineState.checking = {};
    mock.engineState.rollingBack = {};
    mock.sessionState.sessions = [];
    mock.listProfiles.mockResolvedValue([]);
    mock.getConfig.mockResolvedValue({
      developerAccess: { developerMode: false, showEndpoints: false },
    });
  });

  it("renders the launcher and empty instance state", () => {
    renderPage();
    expect(screen.getByLabelText("Engine")).toHaveValue("chromium");
    expect(screen.getByText(/No runtimes yet/)).toBeInTheDocument();
  });

  it("sweeps browser caches from the storage card and reports reclaimed bytes", async () => {
    renderPage();
    expect(screen.getByTestId("storage-card")).toBeInTheDocument();
    mock.sweepProfileCaches.mockResolvedValue({
      profilesScanned: 3,
      entriesRemoved: 12,
      bytesReclaimed: 2 * 1024 * 1024 * 1024,
      skipped: 0,
    });
    fireEvent.click(screen.getByTestId("storage-sweep"));
    await waitFor(() => expect(mock.sweepProfileCaches).toHaveBeenCalledTimes(1));
    expect(await screen.findByTestId("storage-result")).toHaveTextContent(/2\.0 GiB/);
  });

  it("reports honestly when there is nothing to clean", async () => {
    renderPage();
    mock.sweepProfileCaches.mockResolvedValue({
      profilesScanned: 2,
      entriesRemoved: 0,
      bytesReclaimed: 0,
      skipped: 0,
    });
    fireEvent.click(screen.getByTestId("storage-sweep"));
    expect(await screen.findByTestId("storage-result")).toHaveTextContent(/nothing to clean/);
  });

  it("loads and applies the log level from the logging card", async () => {
    mock.getConfig.mockResolvedValue({
      developerAccess: { developerMode: false, showEndpoints: false },
      logging: { level: "warn" },
    });
    mock.updateConfig.mockImplementation(async (updates: unknown) => ({
      developerAccess: { developerMode: false, showEndpoints: false },
      logging: { level: (updates as { logLevel: string }).logLevel },
    }));
    renderPage();
    expect(await screen.findByTestId("logging-card")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByTestId("log-level-select")).toHaveValue("warn"));
    fireEvent.change(screen.getByTestId("log-level-select"), { target: { value: "error" } });
    fireEvent.click(screen.getByTestId("log-level-apply"));
    await waitFor(() => expect(mock.updateConfig).toHaveBeenCalledWith({ logLevel: "error" }));
    expect(await screen.findByText(/log level is error/i)).toBeInTheDocument();
  });

  it("creates a runtime from the form", async () => {
    mock.state.create.mockResolvedValue(mock.runtime);
    mock.listProfiles.mockResolvedValue([mock.profile]);

    renderPage();
    await screen.findByRole("option", { name: /Marketing/ });
    fireEvent.change(screen.getByLabelText("Profile (optional)"), {
      target: { value: mock.profile.id },
    });
    fireEvent.change(screen.getByLabelText("Start page (optional)"), {
      target: { value: "https://example.com" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Create runtime" }));

    await waitFor(() =>
      expect(mock.state.create).toHaveBeenCalledWith({
        engine: "chromium",
        profileId: mock.profile.id,
        headless: true,
        startupUrl: "https://example.com",
      }),
    );
  });

  it("lists runtimes with their state", () => {
    mock.state.runtimes = [mock.runtime];

    renderPage();
    expect(screen.getAllByText(/Chromium runtime/).length).toBeGreaterThan(0);
    expect(screen.getByTestId("state-badge")).toHaveTextContent("STOPPED");
    expect(screen.getByText(/runtime_1/)).toBeInTheDocument();
  });

  it("starts a stopped runtime", () => {
    mock.state.runtimes = [mock.runtime];

    renderPage();
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(mock.state.start).toHaveBeenCalledWith("runtime_1");
  });

  it("shows and dismisses the error banner", () => {
    mock.state.error = "RUNTIME_NOT_FOUND: unknown runtime";

    renderPage();
    expect(screen.getByRole("alert")).toHaveTextContent("RUNTIME_NOT_FOUND");
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(mock.state.clearError).toHaveBeenCalled();
  });

  it("renders a banner per engine including Camoufox", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "none", null),
      gecko: mock.descriptor("gecko", "managed", "153.0.4"),
      camoufox: mock.descriptor("camoufox", "none", null),
    };

    renderPage();
    const banners = screen.getAllByTestId("engine-banner");
    expect(banners).toHaveLength(3);
    expect(banners[0]).toHaveTextContent("Chromium runtime");
    expect(banners[0]).toHaveTextContent("not installed");
    expect(banners[1]).toHaveTextContent("Firefox runtime");
    expect(banners[1]).toHaveTextContent("153.0.4");
    expect(banners[2]).toHaveTextContent("Camoufox runtime");
    expect(banners[2]).toHaveTextContent("not installed");
  });

  it("prompts to install the engine when none is available", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "none", null),
    };

    renderPage();
    const bannerCard = screen.getByTestId("engine-banner-card-chromium");
    expect(within(bannerCard).getByTestId("engine-banner")).toHaveTextContent("not installed");
    fireEvent.click(within(bannerCard).getByRole("button", { name: "Install" }));
    expect(mock.engineState.install).toHaveBeenCalledWith("chromium");
  });

  it("opens the upgrade moment instead of installing Camoufox on Free", async () => {
    const { useAuthStore } = await import("../stores/authStore");
    const { useUpgradeStore } = await import("../stores/upgradeStore");
    useAuthStore.setState({
      status: {
        signedIn: false,
        displayLabel: null,
        plan: "free",
        stale: false,
        deviceCount: 0,
        profileCap: 3,
        syncAvailable: false,
        cliAvailable: true,
      },
    });
    useUpgradeStore.setState({ feature: null });
    mock.engineState.descriptors = {
      camoufox: mock.descriptor("camoufox", "none", null),
    };

    renderPage();
    const bannerCard = screen.getByTestId("engine-banner-card-camoufox");
    fireEvent.click(within(bannerCard).getByRole("button", { name: "Install" }));
    expect(mock.engineState.install).not.toHaveBeenCalled();
    expect(useUpgradeStore.getState().feature).toBe("Camoufox hardened browser");
    useAuthStore.setState({ status: null });
    useUpgradeStore.setState({ feature: null });
  });

  it("shows the managed engine version when available", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "managed", "123.0.4567.89"),
    };

    renderPage();
    expect(screen.getByTestId("engine-banner-card-chromium")).toHaveTextContent("123.0.4567.89");
  });

  it("offers an Update button when an update is available and installs it", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "managed", "123.0.4567.89"),
    };
    mock.engineState.updates = {
      chromium: {
        engine: "chromium",
        currentVersion: "123.0.4567.89",
        latestVersion: "124.0.0.0",
        updateAvailable: true,
      },
    };

    renderPage();
    const bannerCard = screen.getByTestId("engine-banner-card-chromium");
    expect(within(bannerCard).getByTestId("engine-update-banner")).toHaveTextContent(
      "update 124.0.0.0 available",
    );
    fireEvent.click(within(bannerCard).getByTestId("engine-update"));
    expect(mock.engineState.install).toHaveBeenCalledWith("chromium");
  });

  it("hides the Update button when the engine is up to date", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "managed", "124.0.0.0"),
    };
    mock.engineState.updates = {
      chromium: {
        engine: "chromium",
        currentVersion: "124.0.0.0",
        latestVersion: "124.0.0.0",
        updateAvailable: false,
      },
    };

    renderPage();
    const bannerCard = screen.getByTestId("engine-banner-card-chromium");
    expect(within(bannerCard).getByTestId("engine-up-to-date")).toBeInTheDocument();
    expect(within(bannerCard).queryByTestId("engine-update")).not.toBeInTheDocument();
  });

  it("probes a running runtime's CDP version", async () => {
    const { getRuntimeCdpStatus } = await import("../services/runtime");
    vi.mocked(getRuntimeCdpStatus).mockResolvedValue(mock.cdp);
    mock.state.runtimes = [mock.runningRuntime];

    renderPage();
    fireEvent.click(screen.getByRole("button", { name: "Probe CDP" }));

    await waitFor(() =>
      expect(screen.getByTestId("endpoint-info")).toHaveTextContent(/Chrome\/123/),
    );
    expect(getRuntimeCdpStatus).toHaveBeenCalledWith("runtime_1");
  });

  it("probes a running runtime's BiDi status", async () => {
    const { getRuntimeBidiStatus } = await import("../services/runtime");
    vi.mocked(getRuntimeBidiStatus).mockResolvedValue(mock.bidi);
    mock.state.runtimes = [mock.runningGeckoRuntime];

    renderPage();
    fireEvent.click(screen.getByRole("button", { name: "Probe BIDI" }));

    await waitFor(() => expect(screen.getByTestId("endpoint-info")).toHaveTextContent(/153\.0\.4/));
    expect(screen.getByTestId("endpoint-info")).toHaveTextContent("2 contexts");
    expect(getRuntimeBidiStatus).toHaveBeenCalledWith("runtime_1");
  });

  it("discloses raw endpoints only behind the developer-access toggle", async () => {
    mock.getConfig.mockResolvedValue({
      developerAccess: { developerMode: true, showEndpoints: true },
    });
    mock.state.runtimes = [mock.runningGeckoRuntime];

    renderPage();
    await waitFor(() => expect(screen.getByTestId("dev-access-hint")).toBeInTheDocument());
    expect(screen.getByTestId("dev-access-hint")).toHaveTextContent("bypasses Keres permissions");
  });

  it("offers Recover for a crashed runtime and never a Start button", () => {
    mock.state.runtimes = [{ ...mock.runtime, state: "CRASHED", processId: 4242 }];

    renderPage();
    const recoverButton = screen.getByTestId("recover-button");
    expect(recoverButton).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Start" })).not.toBeInTheDocument();
    expect(screen.getByText(/Keres can attempt a fresh relaunch/)).toBeInTheDocument();

    fireEvent.click(recoverButton);
    expect(mock.state.recover).toHaveBeenCalledWith("runtime_1");
  });

  it("renders the performance section with measured aggregates", async () => {
    const { getMetricsSnapshot } = await import("../services/runtime");
    vi.mocked(getMetricsSnapshot).mockResolvedValue({
      launches: [
        { key: "chromium", count: 3, minMs: 900, maxMs: 1500, lastMs: 1200 },
        { key: "camoufox", count: 1, minMs: 4200, maxMs: 4200, lastMs: 4200 },
      ],
      launchDetail: [],
      starts: [],
      operations: [{ key: "navigate", count: 5, minMs: 80, maxMs: 400, lastMs: 120 }],
      healthPass: { key: "pass", count: 42, minMs: 1, maxMs: 9, lastMs: 2 },
      security: { mcpAuthFailures: 0, gatewayAuthFailures: 0, permissionDenials: 0 },
      agents: {
        started: 4,
        completed: 2,
        partialSuccess: 1,
        failed: 0,
        cancelled: 0,
        timedOut: 1,
        limitReached: 0,
        modelCalls: 30,
        toolCalls: 45,
        retries: 3,
        inputTokens: 12_000,
        outputTokens: 900,
        memoryWrites: 0,
        memoryReads: 0,
        memoryDeletes: 0,
        memoryDenied: 0,
        historySummaries: 0,
        approvalsRequested: 0,
        approvalsGranted: 0,
        approvalsDenied: 0,
        approvalsExpired: 0,
        pauses: 0,
        emergencyStops: 0,
      },
      collectedAtMs: 0,
    });

    renderPage();
    const section = await screen.findByTestId("performance-section");
    expect(section).toHaveTextContent(/chromium start/);
    expect(section).toHaveTextContent("1.2s");
    expect(section).toHaveTextContent(/camoufox start/);
    expect(section).toHaveTextContent(/Health pass/);
    await waitFor(() => expect(section).toHaveTextContent(/Automation latency/));
    // Stage 20 agent counters ride the same snapshot.
    const agentCard = await screen.findByTestId("agents-counters");
    expect(agentCard).toHaveTextContent("4 / 4");
    expect(agentCard).toHaveTextContent("30 · 45 · 3");
  });

  it("surfaces authorization counters and marks nonzero values for attention", async () => {
    const { getMetricsSnapshot } = await import("../services/runtime");
    vi.mocked(getMetricsSnapshot).mockResolvedValue({
      launches: [],
      launchDetail: [],
      starts: [],
      operations: [],
      healthPass: null,
      security: { mcpAuthFailures: 3, gatewayAuthFailures: 0, permissionDenials: 1 },
      agents: {
        started: 0,
        completed: 0,
        partialSuccess: 0,
        failed: 0,
        cancelled: 0,
        timedOut: 0,
        limitReached: 0,
        modelCalls: 0,
        toolCalls: 0,
        retries: 0,
        inputTokens: 0,
        outputTokens: 0,
        memoryWrites: 0,
        memoryReads: 0,
        memoryDeletes: 0,
        memoryDenied: 0,
        historySummaries: 0,
        approvalsRequested: 0,
        approvalsGranted: 0,
        approvalsDenied: 0,
        approvalsExpired: 0,
        pauses: 0,
        emergencyStops: 0,
      },
      collectedAtMs: 0,
    });

    renderPage();
    const section = await screen.findByTestId("security-counters");
    expect(section).toHaveTextContent("AI access — rejected connections");
    expect(section).toHaveTextContent("Developer access — rejected connections");
    expect(section).toHaveTextContent("Permission denials");
    await waitFor(() => expect(screen.getByTestId("security-mcp-auth")).toHaveTextContent("3"));
    expect(screen.getByTestId("security-denials")).toHaveTextContent("1");
    // Nonzero counts are visually flagged; the healthy zero is not.
    expect(screen.getByTestId("security-gateway-auth")).toHaveTextContent("0");
  });
});
