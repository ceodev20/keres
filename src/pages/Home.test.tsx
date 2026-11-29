import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Home } from "./Home";
import type { EngineDescriptor, ProfileDescriptor } from "../types";

const mock = vi.hoisted(() => {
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
    updatedAtMs: 10,
  };
  const descriptor = (
    engine: "chromium" | "gecko" | "camoufox",
    source: string,
  ): EngineDescriptor =>
    ({
      engine,
      provider: engine,
      source,
      version: null,
      executable: null,
      available: source !== "none",
      protocol: "cdp",
      capabilities: { capabilities: [] },
      compatibility: {
        compatible: true,
        engine,
        requiredVersion: null,
        actualVersion: null,
        issues: [],
      },
      platform: "windows",
      architecture: "x86_64",
    }) as EngineDescriptor;
  return {
    profile,
    descriptor,
    appState: {
      appInfo: {
        name: "Keres",
        version: "0.1.0",
        platform: { os: "windows", arch: "x86_64", family: "windows", runtimeDir: "C:\\" },
      } as never,
      load: vi.fn(),
    },
    profileState: {
      profiles: [] as ProfileDescriptor[],
      load: vi.fn(),
      launch: vi.fn(),
    },
    runtimeState: {
      runtimes: [] as { state: string }[],
      load: vi.fn(),
    },
    engineState: {
      descriptors: {} as Record<string, EngineDescriptor>,
      loadAll: vi.fn(),
    },
    mcpState: {
      status: null as null | { enabled: boolean; running: boolean; connections: number },
      load: vi.fn(),
    },
    updateState: {
      status: { enabled: true } as never,
      lastCheck: null as null | { kind: string },
      load: vi.fn(),
      installing: false,
      install: vi.fn(),
    },
  };
});

vi.mock("../stores/appStore", () => ({
  useAppStore: (selector: (state: typeof mock.appState) => unknown) => selector(mock.appState),
}));

vi.mock("../stores/profileStore", () => {
  const hook = (selector?: (s: typeof mock.profileState) => unknown) =>
    selector ? selector(mock.profileState) : mock.profileState;
  hook.getState = () => mock.profileState;
  return { useProfileStore: hook, initProfileEvents: vi.fn() };
});

vi.mock("../stores/runtimeStore", () => ({
  useRuntimeStore: (selector: (state: typeof mock.runtimeState) => unknown) =>
    selector(mock.runtimeState),
}));

vi.mock("../stores/engineStore", () => ({
  useEngineStore: (selector: (state: typeof mock.engineState) => unknown) =>
    selector(mock.engineState),
}));

vi.mock("../stores/mcpStore", () => ({
  useMcpStore: (selector: (state: typeof mock.mcpState) => unknown) => selector(mock.mcpState),
}));

vi.mock("../stores/updateStore", () => ({
  useUpdateStore: (selector: (state: typeof mock.updateState) => unknown) =>
    selector(mock.updateState),
}));

describe("Home", () => {
  beforeEach(() => {
    mock.profileState.profiles = [];
    mock.runtimeState.runtimes = [];
    mock.engineState.descriptors = {};
    mock.mcpState.status = null;
    mock.updateState.status = { enabled: true } as never;
    mock.updateState.lastCheck = null;
    [
      mock.profileState.load,
      mock.profileState.launch,
      mock.runtimeState.load,
      mock.engineState.loadAll,
      mock.mcpState.load,
      mock.updateState.load,
    ].forEach((fn) => fn.mockReset());
  });

  it("greets the user with KPI cards and quick actions", () => {
    render(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
    );

    expect(screen.getByText("Your browser workspace")).toBeInTheDocument();
    const stats = screen.getAllByTestId("stat-value");
    expect(stats).toHaveLength(3);
    expect(stats[0]).toHaveTextContent("0");
    expect(stats[2]).toHaveTextContent("0/3");
    expect(screen.getByTestId("action-create-profile")).toBeInTheDocument();
    expect(screen.getByTestId("action-create-task")).toBeInTheDocument();
    expect(screen.getByTestId("home-new-profile")).toBeInTheDocument();
    // Developer surfaces never appear on the default home (ADR-070).
    expect(screen.queryByText("AI access")).not.toBeInTheDocument();
  });

  it("shows the empty-profile teaching state", () => {
    render(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
    );

    expect(screen.getByText("No profiles yet")).toBeInTheDocument();
    expect(screen.getByText(/Create your first one to get started/)).toBeInTheDocument();
  });

  it("lists recent profiles as links into their details", () => {
    mock.profileState.profiles = [mock.profile];

    render(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
    );

    expect(screen.getAllByTestId("home-profile-card")[0]).toHaveTextContent("Marketing");
  });

  it("surfaces a needs-attention strip for crashed profiles", () => {
    mock.profileState.profiles = [{ ...mock.profile, status: "CRASHED" }];

    render(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
    );

    expect(screen.getByTestId("needs-attention")).toHaveTextContent("needs attention");
  });

  it("nudges engine installation when an engine is missing", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "managed"),
      gecko: mock.descriptor("gecko", "none"),
      camoufox: mock.descriptor("camoufox", "none"),
    };

    render(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
    );

    const nudge = screen.getByTestId("engine-nudge");
    expect(nudge).toHaveTextContent("Firefox, Camoufox");
    expect(nudge).toHaveTextContent(/Camoufox is the hardened choice/i);
  });

  it("counts installed browsers on the home surface", () => {
    mock.engineState.descriptors = {
      chromium: mock.descriptor("chromium", "managed"),
      gecko: mock.descriptor("gecko", "none"),
      camoufox: mock.descriptor("camoufox", "none"),
    };

    render(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
    );

    const stats = screen.getAllByTestId("stat-value");
    expect(stats[2]).toHaveTextContent("1/3");
  });

  it("launches the most recently used profile from quick actions", async () => {
    mock.profileState.profiles = [mock.profile];
    mock.profileState.launch.mockResolvedValue(undefined);

    render(
      <MemoryRouter initialEntries={["/"]}>
        <Home />
      </MemoryRouter>,
    );
    fireEvent.click(screen.getByTestId("action-open-recent"));

    await waitFor(() => expect(mock.profileState.launch).toHaveBeenCalledWith("profile_1"));
  });

  it("surfaces an available update with a one-click install", async () => {
    mock.updateState.lastCheck = {
      kind: "available",
      info: {
        currentVersion: "0.1.0",
        availableVersion: "0.2.0",
        notes: null,
        artifactUrl: "https://x/app.msi",
        artifactSignature: "sig",
        artifactSha256: null,
      },
    } as never;
    mock.updateState.install.mockResolvedValue(true);

    render(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
    );

    const banner = screen.getByTestId("update-available");
    expect(banner).toHaveTextContent(/Keres 0.2.0 is available/);
    fireEvent.click(screen.getByTestId("home-install-update"));
    await waitFor(() => expect(mock.updateState.install).toHaveBeenCalled());
  });

  it("hides the update banner when updates are off", () => {
    mock.updateState.status = { enabled: false } as never;
    mock.updateState.lastCheck = { kind: "available" } as never;

    render(
      <MemoryRouter>
        <Home />
      </MemoryRouter>,
    );

    expect(screen.queryByTestId("update-available")).not.toBeInTheDocument();
  });
});
