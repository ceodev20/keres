import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Runtimes } from "./Runtimes";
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
      clearError: vi.fn(),
    },
    engineState: {
      descriptors: {} as Record<string, EngineDescriptor>,
      loading: false,
      installing: null as string | null,
      error: null as string | null,
      loadAll: vi.fn(),
      install: vi.fn(),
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
}));

vi.mock("../services/runtime", () => ({
  getRuntimeCdpStatus: vi.fn(),
  getRuntimeBidiStatus: vi.fn(),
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

describe("Runtimes", () => {
  beforeEach(() => {
    mock.state.runtimes = [];
    mock.state.loading = false;
    mock.state.busyId = null;
    mock.state.error = null;
    mock.state.load.mockReset();
    mock.state.create.mockReset();
    mock.state.start.mockReset();
    mock.state.stop.mockReset();
    mock.state.restart.mockReset();
    mock.state.clearError.mockReset();
    mock.engineState.descriptors = {};
    mock.engineState.installing = null;
    mock.engineState.error = null;
    mock.engineState.loadAll.mockReset();
    mock.engineState.install.mockReset();
    mock.engineState.clearError.mockReset();
    mock.sessionState.sessions = [];
    mock.sessionState.pages = {};
    mock.sessionState.loading = false;
    mock.sessionState.busy = null;
    mock.sessionState.error = null;
    mock.sessionState.load.mockReset();
    mock.sessionState.loadPages.mockReset();
    mock.sessionState.create.mockReset();
    mock.sessionState.close.mockReset();
    mock.sessionState.createPage.mockReset();
    mock.sessionState.closePage.mockReset();
    mock.sessionState.clearError.mockReset();
    mock.listProfiles.mockReset();
    mock.listProfiles.mockResolvedValue([]);
  });

  it("renders the create form and empty state", () => {
    render(<Runtimes />);
    expect(screen.getByLabelText("Engine")).toHaveValue("chromium");
    expect(screen.getByText("No runtimes yet.")).toBeInTheDocument();
  });

  it("creates a runtime from the form", async () => {
    mock.state.create.mockResolvedValue(mock.runtime);
    mock.listProfiles.mockResolvedValue([mock.profile]);

    render(<Runtimes />);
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

    render(<Runtimes />);
    expect(within(screen.getByRole("listitem")).getByText(/Chromium runtime/)).toBeInTheDocument();
    expect(screen.getByTestId("state-badge")).toHaveTextContent("STOPPED");
    expect(screen.getByText(/runtime_1/)).toBeInTheDocument();
  });

  it("starts and stops a runtime", () => {
    mock.state.runtimes = [mock.runtime];

    render(<Runtimes />);
    fireEvent.click(screen.getByRole("button", { name: "Start" }));
    expect(mock.state.start).toHaveBeenCalledWith("runtime_1");
  });

  it("shows and dismisses the error banner", () => {
    mock.state.error = "RUNTIME_NOT_FOUND: unknown runtime";

    render(<Runtimes />);
    expect(screen.getByRole("alert")).toHaveTextContent("RUNTIME_NOT_FOUND");
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(mock.state.clearError).toHaveBeenCalled();
  });

  it("renders a banner per engine", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "none", null),
      gecko: mock.descriptor("gecko", "managed", "153.0.4"),
      camoufox: mock.descriptor("camoufox", "none", null),
    };

    render(<Runtimes />);
    const banners = screen.getAllByTestId("engine-banner");
    expect(banners).toHaveLength(3);
    expect(banners[0]).toHaveTextContent("Chromium runtime");
    expect(banners[0]).toHaveTextContent("not installed");
    expect(banners[1]).toHaveTextContent("Gecko runtime");
    expect(banners[1]).toHaveTextContent("managed 153.0.4");
    expect(banners[2]).toHaveTextContent("Camoufox runtime");
    expect(banners[2]).toHaveTextContent("not installed");
  });

  it("prompts to install the engine when none is available", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "none", null),
    };

    render(<Runtimes />);
    const chromiumBanner = screen
      .getAllByTestId("engine-banner")
      .find((banner) => banner.textContent?.includes("Chromium"));
    expect(chromiumBanner).toHaveTextContent("not installed");
    const bannerDiv = chromiumBanner?.closest("div");
    expect(bannerDiv).not.toBeNull();
    fireEvent.click(within(bannerDiv as HTMLElement).getByRole("button", { name: "Install" }));
    expect(mock.engineState.install).toHaveBeenCalledWith("chromium");
  });

  it("shows the managed engine version when available", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "managed", "123.0.4567.89"),
    };

    render(<Runtimes />);
    const chromiumBanner = screen
      .getAllByTestId("engine-banner")
      .find((banner) => banner.textContent?.includes("Chromium"));
    expect(chromiumBanner).toHaveTextContent("managed 123.0.4567.89");
  });

  it("probes a running runtime's CDP version", async () => {
    const { getRuntimeCdpStatus } = await import("../services/runtime");
    vi.mocked(getRuntimeCdpStatus).mockResolvedValue(mock.cdp);
    mock.state.runtimes = [mock.runningRuntime];

    render(<Runtimes />);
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

    render(<Runtimes />);
    fireEvent.click(screen.getByRole("button", { name: "Probe BIDI" }));

    await waitFor(() => expect(screen.getByTestId("endpoint-info")).toHaveTextContent(/153\.0\.4/));
    expect(screen.getByTestId("endpoint-info")).toHaveTextContent("2 contexts");
    expect(getRuntimeBidiStatus).toHaveBeenCalledWith("runtime_1");
  });
});
