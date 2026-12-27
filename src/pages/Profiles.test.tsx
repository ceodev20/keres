import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Profiles } from "./Profiles";
import type { ProfileDescriptor } from "../types";

const mock = vi.hoisted(() => {
  const profile: ProfileDescriptor = {
    id: "profile_1",
    name: "Marketing",
    engine: "chromium",
    environment: "private",
    network: { mode: "direct", proxy: null, dnsMode: "automatic" },
    startupUrl: "https://example.com",
    headless: false,
    autoRestart: false,
    status: "STOPPED",
    runtimeId: null,
    error: null,
    dataDir: "C:\\profiles\\profile_1",
    createdAtMs: 0,
    updatedAtMs: 0,
  };
  return {
    profile,
    state: {
      profiles: [] as ProfileDescriptor[],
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
    engineState: {
      descriptors: {} as Record<string, { source: string }>,
      chromiumCandidates: [
        {
          id: "managed",
          label: "Keres Chromium",
          version: "1",
          executable: "",
          source: "managed",
          recommended: true,
        },
      ],
      loading: false,
      installing: null,
      error: null,
      loadAll: vi.fn(),
      install: vi.fn(),
      clearError: vi.fn(),
    },
    environmentState: {
      environments: {} as Record<string, unknown>,
      audits: {} as Record<string, unknown>,
      loading: false,
      busyProfileId: null as string | null,
      error: null as string | null,
      loadForProfile: vi.fn(),
      auditForProfile: vi.fn(),
      regenerate: vi.fn(),
      clear: vi.fn(),
      clearError: vi.fn(),
    },
    networkState: {
      statuses: {} as Record<string, unknown>,
      lastTest: {} as Record<string, unknown>,
      loading: false,
      testingProfileId: null as string | null,
      savingCredentialsFor: null as string | null,
      savingConfigFor: null as string | null,
      error: null as string | null,
      loadForProfile: vi.fn(),
      test: vi.fn(),
      saveNetwork: vi.fn(),
      saveCredentials: vi.fn(),
      removeCredentials: vi.fn(),
      clear: vi.fn(),
      clearError: vi.fn(),
    },
  };
});

vi.mock("../stores/profileStore", () => {
  const hook = (selector?: (s: typeof mock.state) => unknown) =>
    selector ? selector(mock.state) : mock.state;
  hook.getState = () => mock.state;
  return { useProfileStore: hook, initProfileEvents: vi.fn() };
});

vi.mock("../stores/engineStore", () => {
  const hook = (selector?: (s: typeof mock.engineState) => unknown) =>
    selector ? selector(mock.engineState) : mock.engineState;
  return { useEngineStore: hook };
});

vi.mock("../stores/networkStore", () => {
  const hook = () => mock.networkState;
  hook.getState = () => mock.networkState;
  hook.setState = () => undefined;
  return { useNetworkStore: hook, initNetworkEvents: vi.fn() };
});

vi.mock("../stores/environmentStore", () => {
  const hook = () => mock.environmentState;
  hook.getState = () => mock.environmentState;
  return { useEnvironmentStore: hook };
});

function renderPage() {
  return render(
    <MemoryRouter initialEntries={["/profiles"]}>
      <Profiles />
    </MemoryRouter>,
  );
}

describe("Profiles", () => {
  beforeEach(() => {
    mock.state.profiles = [];
    mock.state.loading = false;
    mock.state.busyId = null;
    mock.state.error = null;
    Object.values(mock.state).forEach((value) => {
      if (typeof value === "function") value.mockReset();
    });
    mock.engineState.descriptors = {};
    mock.environmentState.environments = {};
    mock.environmentState.audits = {};
    [
      mock.state.load,
      mock.state.create,
      mock.state.update,
      mock.state.remove,
      mock.state.launch,
      mock.state.stop,
      mock.state.clearError,
      mock.environmentState.loadForProfile,
      mock.environmentState.auditForProfile,
      mock.environmentState.regenerate,
      mock.environmentState.clear,
      mock.networkState.loadForProfile,
      mock.networkState.test,
      mock.networkState.saveNetwork,
      mock.networkState.saveCredentials,
      mock.networkState.removeCredentials,
      mock.networkState.clear,
    ].forEach((fn) => fn.mockReset());
  });

  it("renders the empty state with a wizard entry point", () => {
    renderPage();

    expect(screen.getByText("No profiles yet")).toBeInTheDocument();
    expect(screen.getByTestId("open-wizard")).toBeInTheDocument();
  });

  it("walks the wizard happy path with an explicit browser", async () => {
    mock.state.create.mockResolvedValue(mock.profile);

    renderPage();
    fireEvent.click(screen.getByTestId("open-wizard"));

    const dialog = screen.getByTestId("modal");
    const advance = () => fireEvent.click(within(dialog).getByRole("button", { name: "Continue" }));
    expect(within(dialog).getByTestId("wizard-step-name")).toBeInTheDocument();

    // Step 1 — just a name.
    fireEvent.change(within(dialog).getByTestId("wizard-name"), {
      target: { value: "Personal" },
    });
    advance();

    // Step 2 — browser choice (three real engines, no automatic option).
    expect(within(dialog).getByTestId("wizard-step-browser")).toBeInTheDocument();
    expect(within(dialog).getByText("Camoufox")).toBeInTheDocument();
    expect(within(dialog).getByText("Hardened Firefox variant")).toBeInTheDocument();
    expect(within(dialog).queryByTestId("browser-automatic")).not.toBeInTheDocument();
    fireEvent.click(within(dialog).getByTestId("browser-chromium"));
    advance();

    // Step 3 — review (device/system are Developer Mode only).
    expect(within(dialog).getByTestId("wizard-step-review")).toBeInTheDocument();
    expect(within(dialog).queryByTestId("wizard-step-device")).not.toBeInTheDocument();
    fireEvent.click(within(dialog).getByRole("button", { name: "Create profile" }));

    await waitFor(() =>
      expect(mock.state.create).toHaveBeenCalledWith({
        name: "Personal",
        engine: "chromium",
        chromiumBrowser: "managed",
        environment: "standard",
        appearance: undefined,
        device: undefined,
        network: { mode: "direct", proxy: null, dnsMode: "automatic" },
      }),
    );
  });

  it("derives a private environment when Camoufox is chosen", async () => {
    mock.state.create.mockResolvedValue(mock.profile);
    mock.engineState.descriptors.camoufox = { source: "managed" };

    renderPage();
    fireEvent.click(screen.getByTestId("open-wizard"));
    const dialog = screen.getByTestId("modal");
    fireEvent.change(within(dialog).getByTestId("wizard-name"), {
      target: { value: "Client A" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Continue" }));
    fireEvent.click(within(dialog).getByTestId("browser-camoufox"));
    fireEvent.click(within(dialog).getByRole("button", { name: "Continue" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Create profile" }));

    await waitFor(() =>
      expect(mock.state.create).toHaveBeenCalledWith(
        expect.objectContaining({ engine: "camoufox", environment: "private" }),
      ),
    );
  });

  it("warns in review when the chosen browser is not installed", async () => {
    mock.engineState.descriptors.camoufox = { source: "none" };

    renderPage();
    fireEvent.click(screen.getByTestId("open-wizard"));

    const dialog = screen.getByTestId("modal");
    const advance = () => fireEvent.click(within(dialog).getByRole("button", { name: "Continue" }));
    fireEvent.change(within(dialog).getByTestId("wizard-name"), {
      target: { value: "Client A" },
    });
    advance();
    fireEvent.click(within(dialog).getByTestId("browser-camoufox"));
    expect(within(dialog).getByTestId("browser-camoufox")).toHaveAttribute("aria-pressed", "true");
    advance();

    expect(within(dialog).getByTestId("wizard-engine-missing")).toHaveTextContent(
      /Camoufox is not installed yet/i,
    );
  });

  it("lists profiles on the grid with launch and stop actions", () => {
    mock.state.profiles = [mock.profile];

    renderPage();

    expect(screen.getByText("Marketing")).toBeInTheDocument();
    expect(screen.getByTestId("profile-state-label")).toHaveTextContent("Ready");
    fireEvent.click(screen.getByRole("button", { name: "Launch" }));
    expect(mock.state.launch).toHaveBeenCalledWith("profile_1");
  });

  it("stops a running profile", () => {
    mock.state.profiles = [{ ...mock.profile, status: "RUNNING" }];

    renderPage();
    fireEvent.click(screen.getByRole("button", { name: /Stop/ }));
    expect(mock.state.stop).toHaveBeenCalledWith("profile_1");
  });

  it("requires confirmation before deleting through the overflow menu", () => {
    mock.state.profiles = [mock.profile];

    renderPage();
    fireEvent.click(screen.getByRole("button", { name: "Actions for Marketing" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /Delete/ }));
    expect(mock.state.remove).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Delete permanently" }));
    expect(mock.state.remove).toHaveBeenCalledWith("profile_1");
  });

  it("shows and dismisses the error banner", () => {
    mock.state.error = "PROFILE_NOT_FOUND: unknown profile";
    mock.state.profiles = [mock.profile];

    renderPage();
    expect(screen.getAllByRole("alert")[0]).toHaveTextContent("PROFILE_NOT_FOUND");
    fireEvent.click(screen.getAllByRole("button", { name: "Dismiss" })[0]);
    expect(mock.state.clearError).toHaveBeenCalled();
  });

  it("renders the identity summary inside the card details", () => {
    mock.state.profiles = [mock.profile];
    mock.environmentState.environments.profile_1 = {
      profileId: "profile_1",
      environmentId: "environment_1",
      preset: "private",
      generatorVersion: 1,
      browser: { family: "chromium", version: "149.0.0.0", userAgent: null },
      os: { platform: "windows", architecture: "x86_64", deviceClass: "desktop" },
      display: {
        width: 1920,
        height: 1080,
        availableWidth: 1920,
        availableHeight: 1040,
        devicePixelRatio: 1,
        colorDepth: 24,
      },
      locale: { language: "en-US", preferences: ["en-US", "en"] },
      timezone: "America/New_York",
      hardware: { logicalCores: 8, memoryClass: "high" },
      canvas: "native",
      behavior: { navigatorWebdriver: false },
      createdAtMs: 0,
      updatedAtMs: 0,
    };

    renderPage();
    expect(screen.getByTestId("environment-card")).toBeInTheDocument();
    expect(screen.getByText(/chromium 149\.0\.0\.0/i)).toBeInTheDocument();
    expect(screen.getByText(/1920×1080/)).toBeInTheDocument();
  });

  it("regenerates the identity only after explicit confirmation", async () => {
    mock.state.profiles = [mock.profile];
    mock.environmentState.environments.profile_1 = {
      profileId: "profile_1",
      environmentId: "environment_1",
      preset: "private",
      generatorVersion: 1,
      browser: { family: "chromium", version: "149.0.0.0", userAgent: null },
      os: { platform: "windows", architecture: "x86_64", deviceClass: "desktop" },
      display: {
        width: 1920,
        height: 1080,
        availableWidth: 1920,
        availableHeight: 1040,
        devicePixelRatio: 1,
        colorDepth: 24,
      },
      locale: { language: "en-US", preferences: ["en-US", "en"] },
      timezone: "America/New_York",
      hardware: { logicalCores: 8, memoryClass: "high" },
      canvas: "native",
      behavior: { navigatorWebdriver: false },
      createdAtMs: 0,
      updatedAtMs: 0,
    };
    mock.environmentState.regenerate.mockResolvedValue(true);

    renderPage();
    fireEvent.click(screen.getByTestId("environment-regenerate"));
    expect(mock.environmentState.regenerate).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Generate new" }));

    await waitFor(() => expect(mock.environmentState.regenerate).toHaveBeenCalledWith("profile_1"));
  });
});
