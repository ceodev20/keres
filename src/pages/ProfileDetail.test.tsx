import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ProfileDetail } from "./ProfileDetail";
import type { ProfileDescriptor, RuntimeDescriptor } from "../types";

const mock = vi.hoisted(() => {
  const profile: ProfileDescriptor = {
    id: "profile_1",
    name: "Marketing",
    engine: "camoufox",
    environment: "private",
    network: {
      mode: "proxy",
      proxy: {
        protocol: "socks5",
        host: "proxy.example.com",
        port: 1080,
        auth: { type: "none" },
      },
      dnsMode: "automatic",
    },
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
  const runtime: RuntimeDescriptor = {
    runtimeId: "runtime_9",
    engine: "camoufox",
    providerId: "camoufox",
    version: "152.0.4-beta.28",
    state: "RUNNING",
    processId: 100,
    endpoint: {
      protocol: "bidi",
      host: "127.0.0.1",
      port: 9999,
      address: "ws://127.0.0.1:9999/session",
    },
    startedAtMs: 0,
    startupDurationMs: 1500,
    createdAtMs: 0,
    capabilities: {
      automation: true,
      screenshots: true,
      snapshots: true,
      javascript: true,
      downloads: true,
      networkControl: false,
      protocol: "BiDi",
    },
    health: {
      processAlive: true,
      endpointAvailable: true,
      state: "RUNNING",
      lastCheckAtMs: 1,
      lastError: null,
      uptimeMs: 1000,
    },
    profileId: "profile_1",
  };
  return {
    profile,
    runtime,
    state: {
      profiles: [profile] as ProfileDescriptor[],
      loading: false,
      busyId: null as string | null,
      error: null as string | null,
      load: vi.fn(),
      create: vi.fn(),
      update: vi.fn(),
      remove: vi.fn(),
      launch: vi.fn(),
      stop: vi.fn(),
      clearError: vi.fn(),
    },
    runtimeState: {
      runtimes: [] as RuntimeDescriptor[],
      load: vi.fn(),
    },
  };
});

vi.mock("../hooks/useDeveloperMode", () => ({
  useDeveloperMode: () => true,
}));

vi.mock("../stores/profileStore", () => {
  const hook = (selector?: (s: typeof mock.state) => unknown) =>
    selector ? selector(mock.state) : mock.state;
  hook.getState = () => mock.state;
  return { useProfileStore: hook, initProfileEvents: vi.fn() };
});

vi.mock("../stores/runtimeStore", () => ({
  useRuntimeStore: (selector?: (s: typeof mock.runtimeState) => unknown) =>
    selector ? selector(mock.runtimeState) : mock.runtimeState,
  initRuntimeEvents: vi.fn(),
}));

vi.mock("../stores/environmentStore", () => {
  const state = {
    environments: {},
    audits: {},
    loading: false,
    busyProfileId: null,
    error: null,
    loadForProfile: vi.fn(),
    auditForProfile: vi.fn(),
    regenerate: vi.fn(),
    clear: vi.fn(),
    clearError: vi.fn(),
  };
  const hook = (selector?: (s: typeof state) => unknown) => (selector ? selector(state) : state);
  return { useEnvironmentStore: hook };
});

vi.mock("../stores/networkStore", () => {
  const state = {
    statuses: {},
    lastTest: {},
    loading: false,
    testingProfileId: null,
    savingCredentialsFor: null,
    savingConfigFor: null,
    error: null,
    loadForProfile: vi.fn(),
    test: vi.fn(),
    saveNetwork: vi.fn(),
    saveCredentials: vi.fn(),
    removeCredentials: vi.fn(),
    clear: vi.fn(),
    clearError: vi.fn(),
  };
  const hook = (selector?: (s: typeof state) => unknown) => (selector ? selector(state) : state);
  hook.getState = () => state;
  hook.setState = () => undefined;
  return { useNetworkStore: hook, initNetworkEvents: vi.fn() };
});

vi.mock("../stores/sessionStore", () => {
  const state = {
    sessions: [],
    pages: {},
    loading: false,
    busy: null,
    error: null,
    load: vi.fn(),
    loadPages: vi.fn(),
    create: vi.fn(),
    close: vi.fn(),
    createPage: vi.fn(),
    closePage: vi.fn(),
    clearError: vi.fn(),
  };
  const hook = (selector?: (s: typeof state) => unknown) => (selector ? selector(state) : state);
  return { useSessionStore: hook, initSessionEvents: vi.fn() };
});

function renderDetail() {
  return render(
    <MemoryRouter initialEntries={["/profiles/profile_1"]}>
      <Routes>
        <Route path="/profiles/:profileId" element={<ProfileDetail />} />
      </Routes>
    </MemoryRouter>,
  );
}

describe("ProfileDetail", () => {
  beforeEach(() => {
    mock.state.profiles = [mock.profile];
    mock.runtimeState.runtimes = [];
    Object.values(mock.state).forEach((value) => {
      if (typeof value === "function") value.mockReset();
    });
  });

  it("renders the overview with honest facts", () => {
    renderDetail();

    expect(screen.getAllByText("Marketing").length).toBeGreaterThan(0);
    expect(screen.getByText(/SOCKS5 · proxy.example.com/)).toBeInTheDocument();
    expect(screen.getAllByText("Camoufox").length).toBeGreaterThan(0);
  });

  it("shows the identity tab with the environment card and audit area", () => {
    renderDetail();
    fireEvent.click(screen.getByRole("tab", { name: "Identity" }));

    expect(screen.getByTestId("identity-tab")).toBeInTheDocument();
    expect(screen.getByTestId("environment-card")).toBeInTheDocument();
  });

  it("shows the network tab with the connection card", () => {
    renderDetail();
    fireEvent.click(screen.getByRole("tab", { name: "Network" }));

    expect(screen.getByTestId("network-card")).toBeInTheDocument();
    expect(within(screen.getByTestId("network-card")).getByTestId("network-mode")).toHaveValue(
      "proxy",
    );
  });

  it("invites launching before sessions can exist", () => {
    renderDetail();
    fireEvent.click(screen.getByRole("tab", { name: /Sessions & automation/i }));

    expect(screen.getByText(/Launch this profile to create sessions/i)).toBeInTheDocument();
  });

  it("launches from the header action", async () => {
    mock.state.launch.mockResolvedValue(undefined);
    renderDetail();

    fireEvent.click(screen.getByTestId("detail-launch"));
    await waitFor(() => expect(mock.state.launch).toHaveBeenCalledWith("profile_1"));
  });

  it("saves edits through the drawer form", async () => {
    mock.state.update.mockResolvedValue(undefined);
    renderDetail();

    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    const form = screen.getByTestId("profile-edit-form");
    fireEvent.change(within(form).getByLabelText("Name"), { target: { value: "Ads team" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save changes" }));

    await waitFor(() =>
      expect(mock.state.update).toHaveBeenCalledWith(
        "profile_1",
        expect.objectContaining({ name: "Ads team", engine: "camoufox" }),
      ),
    );
  });

  it("saves the opt-in auto-restart toggle from the advanced drawer", async () => {
    mock.state.update.mockResolvedValue(undefined);
    renderDetail();

    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    const form = screen.getByTestId("profile-edit-form");
    const row = within(form).getByTestId("auto-restart-row");
    expect(screen.getByText(/max 3 attempts per hour/)).toBeInTheDocument();

    fireEvent.click(within(row).getByRole("switch"));
    fireEvent.click(within(form).getByRole("button", { name: "Save changes" }));

    await waitFor(() =>
      expect(mock.state.update).toHaveBeenCalledWith(
        "profile_1",
        expect.objectContaining({ autoRestart: true }),
      ),
    );
  });
});
