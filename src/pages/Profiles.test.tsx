import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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

vi.mock("../stores/profileStore", () => ({
  useProfileStore: () => mock.state,
  initProfileEvents: vi.fn(),
}));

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

describe("Profiles", () => {
  beforeEach(() => {
    mock.state.profiles = [];
    mock.state.loading = false;
    mock.state.busyId = null;
    mock.state.error = null;
    mock.state.load.mockReset();
    mock.state.create.mockReset();
    mock.state.update.mockReset();
    mock.state.remove.mockReset();
    mock.state.launch.mockReset();
    mock.state.stop.mockReset();
    mock.state.clearError.mockReset();
    mock.environmentState.environments = {};
    mock.environmentState.audits = {};
    mock.environmentState.busyProfileId = null;
    mock.environmentState.error = null;
    mock.environmentState.loadForProfile.mockReset();
    mock.environmentState.auditForProfile.mockReset();
    mock.environmentState.regenerate.mockReset();
    mock.environmentState.clear.mockReset();
    mock.environmentState.clearError.mockReset();
    mock.networkState.statuses = {};
    mock.networkState.lastTest = {};
    mock.networkState.testingProfileId = null;
    mock.networkState.savingCredentialsFor = null;
    mock.networkState.savingConfigFor = null;
    mock.networkState.error = null;
    mock.networkState.loadForProfile.mockReset();
    mock.networkState.test.mockReset();
    mock.networkState.saveNetwork.mockReset();
    mock.networkState.saveCredentials.mockReset();
    mock.networkState.removeCredentials.mockReset();
    mock.networkState.clear.mockReset();
    mock.networkState.clearError.mockReset();
  });

  it("renders the create form and empty state", () => {
    render(<Profiles />);
    expect(screen.getByLabelText("Name")).toBeInTheDocument();
    expect(screen.getByLabelText("Engine")).toHaveValue("automatic");
    expect(screen.getByLabelText("Environment")).toHaveValue("standard");
    expect(screen.getByText("No profiles yet.")).toBeInTheDocument();
  });

  it("creates a profile from the form", async () => {
    mock.state.create.mockResolvedValue(mock.profile);

    render(<Profiles />);
    fireEvent.change(screen.getByLabelText("Name"), { target: { value: "Marketing" } });
    fireEvent.change(screen.getByLabelText("Engine"), { target: { value: "chromium" } });
    fireEvent.change(screen.getByLabelText("Environment"), { target: { value: "private" } });
    fireEvent.change(screen.getByLabelText("Start page (optional)"), {
      target: { value: "https://example.com" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Create profile" }));

    await waitFor(() =>
      expect(mock.state.create).toHaveBeenCalledWith({
        name: "Marketing",
        engine: "chromium",
        environment: "private",
        startupUrl: "https://example.com",
        headless: false,
      }),
    );
  });

  it("does not allow an empty name to be submitted", () => {
    render(<Profiles />);
    expect(screen.getByRole("button", { name: "Create profile" })).toBeDisabled();
  });

  it("lists profiles with their state", () => {
    mock.state.profiles = [mock.profile];

    render(<Profiles />);
    expect(screen.getByText("Marketing")).toBeInTheDocument();
    expect(screen.getByTestId("profile-state-badge")).toHaveTextContent("STOPPED");
    expect(screen.getByText(/profile_1/)).toBeInTheDocument();
    expect(screen.getByText(/Chromium · Private/)).toBeInTheDocument();
  });

  it("launches a profile", () => {
    mock.state.profiles = [mock.profile];

    render(<Profiles />);
    fireEvent.click(screen.getByRole("button", { name: "Launch" }));
    expect(mock.state.launch).toHaveBeenCalledWith("profile_1");
  });

  it("stops a running profile", () => {
    mock.state.profiles = [{ ...mock.profile, status: "RUNNING" }];

    render(<Profiles />);
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(mock.state.stop).toHaveBeenCalledWith("profile_1");
  });

  it("edits a profile through the inline form", async () => {
    mock.state.profiles = [mock.profile];
    mock.state.update.mockResolvedValue(undefined);

    render(<Profiles />);
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    const form = screen.getByTestId("profile-edit-form");
    fireEvent.change(withinForm(form, "edit-name"), { target: { value: "Ads" } });
    fireEvent.click(within(form).getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(mock.state.update).toHaveBeenCalledWith("profile_1", {
        name: "Ads",
        engine: "chromium",
        environment: "private",
        startupUrl: "https://example.com",
        headless: false,
      }),
    );
  });

  it("requires confirmation before deleting", () => {
    mock.state.profiles = [mock.profile];

    render(<Profiles />);
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    expect(mock.state.remove).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Confirm" }));
    expect(mock.state.remove).toHaveBeenCalledWith("profile_1", false);
  });

  it("shows and dismisses the error banner", () => {
    mock.state.error = "PROFILE_NOT_FOUND: unknown profile";

    render(<Profiles />);
    expect(screen.getByRole("alert")).toHaveTextContent("PROFILE_NOT_FOUND");
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(mock.state.clearError).toHaveBeenCalled();
  });

  it("renders the environment summary for a profile", () => {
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

    render(<Profiles />);
    expect(screen.getByTestId("environment-card")).toBeInTheDocument();
    expect(screen.getByText(/chromium 149\.0\.0\.0/i)).toBeInTheDocument();
    expect(screen.getByText(/1920×1080/)).toBeInTheDocument();
  });

  it("regenerates only after explicit confirmation", async () => {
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

    render(<Profiles />);
    fireEvent.click(screen.getByTestId("environment-regenerate"));
    expect(mock.environmentState.regenerate).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Regenerate identity" }));

    await waitFor(() => expect(mock.environmentState.regenerate).toHaveBeenCalledWith("profile_1"));
  });
});

function withinForm(container: HTMLElement, id: string): HTMLElement {
  return container.querySelector(`#${id}`) as HTMLElement;
}
