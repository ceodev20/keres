import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Browsers } from "./Browsers";
import type { EngineDescriptor } from "../types";

const mock = vi.hoisted(() => {
  const descriptor = (engine: string, source: string): EngineDescriptor =>
    ({
      engine,
      provider: engine,
      source,
      version: source === "none" ? null : "150.0",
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
      download: null,
    }) as EngineDescriptor;
  return {
    descriptor,
    state: {
      descriptors: {} as Record<string, EngineDescriptor>,
      loading: false,
      installing: null as string | null,
      installProgress: {} as Record<string, unknown>,
      installErrors: {} as Record<string, string>,
      pausing: {} as Record<string, boolean>,
      error: null as string | null,
      updates: {} as Record<string, unknown>,
      updatesChecked: {} as Record<string, boolean>,
      checking: {} as Record<string, boolean>,
      loadAll: vi.fn(),
      install: vi.fn().mockResolvedValue(null),
      pauseInstall: vi.fn().mockResolvedValue(true),
      refreshUpdates: vi.fn(),
      initEvents: vi.fn().mockResolvedValue(undefined),
      checkUpdate: vi.fn().mockResolvedValue(true),
      clearError: vi.fn(),
    },
  };
});

vi.mock("../stores/engineStore", () => ({
  useEngineStore: (selector: (state: typeof mock.state) => unknown) => selector(mock.state),
}));

vi.mock("../hooks/useDeveloperMode", () => ({
  useDeveloperMode: () => false,
}));

function renderBrowsers() {
  return render(
    <MemoryRouter>
      <Browsers />
    </MemoryRouter>,
  );
}

describe("Browsers", () => {
  beforeEach(() => {
    mock.state.descriptors = {};
    mock.state.loading = false;
    mock.state.installing = null;
    mock.state.installProgress = {};
    mock.state.installErrors = {};
    mock.state.pausing = {};
    mock.state.error = null;
    mock.state.updates = {};
    mock.state.updatesChecked = {};
    mock.state.checking = {};
    mock.state.loadAll.mockReset();
    mock.state.install.mockReset();
    mock.state.install.mockResolvedValue(null);
    mock.state.pauseInstall.mockReset();
    mock.state.pauseInstall.mockResolvedValue(true);
    mock.state.refreshUpdates.mockReset();
    mock.state.initEvents.mockReset();
    mock.state.initEvents.mockResolvedValue(undefined);
    mock.state.checkUpdate.mockReset();
    mock.state.checkUpdate.mockResolvedValue(true);
    mock.state.clearError.mockReset();
  });

  it("lists the three browsers in plain language", () => {
    renderBrowsers();

    expect(screen.getByTestId("browsers-page")).toBeInTheDocument();
    expect(screen.getByTestId("browser-card-chromium")).toHaveTextContent("Chromium");
    expect(screen.getByTestId("browser-card-gecko")).toHaveTextContent("Firefox");
    expect(screen.getByTestId("browser-card-camoufox")).toHaveTextContent("Camoufox");
    expect(mock.state.loadAll).toHaveBeenCalled();
    expect(mock.state.initEvents).toHaveBeenCalled();
  });

  it("shows Up to date for current browsers and Install for missing ones", () => {
    mock.state.descriptors = {
      chromium: mock.descriptor("chromium", "managed"),
      gecko: mock.descriptor("gecko", "none"),
    };
    mock.state.updates = {
      chromium: {
        engine: "chromium",
        currentVersion: "150.0",
        latestVersion: "150.0",
        updateAvailable: false,
      },
    };
    mock.state.updatesChecked = { chromium: true };

    renderBrowsers();

    expect(screen.getByTestId("browser-card-chromium")).toHaveTextContent("Up to date");
    expect(screen.getByTestId("browser-updated-chromium")).toBeDisabled();
    expect(screen.getByTestId("browser-install-gecko")).toHaveTextContent("Install");
  });

  it("offers Update only when a newer runtime exists", () => {
    mock.state.descriptors = { chromium: mock.descriptor("chromium", "managed") };
    mock.state.updates = {
      chromium: {
        engine: "chromium",
        currentVersion: "150.0",
        latestVersion: "151.0",
        updateAvailable: true,
      },
    };
    mock.state.updatesChecked = { chromium: true };

    renderBrowsers();

    expect(screen.getByTestId("browser-card-chromium")).toHaveTextContent("Update available");
    expect(screen.getByTestId("browser-update-chromium")).toHaveTextContent("Update");
  });

  it("installs the chosen browser", async () => {
    renderBrowsers();

    fireEvent.click(screen.getByTestId("browser-install-gecko"));

    await waitFor(() => expect(mock.state.install).toHaveBeenCalledWith("gecko"));
  });

  it("shows download details and can pause a running download", () => {
    mock.state.descriptors = { camoufox: mock.descriptor("camoufox", "none") };
    mock.state.installing = "camoufox";
    mock.state.installProgress = {
      camoufox: {
        engine: "camoufox",
        stage: "downloading",
        message: "Downloading Camoufox 159",
        version: "159",
        downloadedBytes: 40 * 1024 * 1024,
        totalBytes: 100 * 1024 * 1024,
        resumedFromBytes: 10 * 1024 * 1024,
      },
    };

    renderBrowsers();

    expect(screen.getByTestId("browser-progress-camoufox")).toHaveTextContent("40 MB of 100 MB");
    expect(screen.getByTestId("browser-progress-camoufox")).toHaveTextContent("Resumed from 10 MB");
    fireEvent.click(screen.getByTestId("browser-pause-camoufox"));
    expect(mock.state.pauseInstall).toHaveBeenCalledWith("camoufox");
  });

  it("resumes a paused download", () => {
    mock.state.descriptors = { camoufox: mock.descriptor("camoufox", "none") };
    mock.state.installProgress = {
      camoufox: {
        engine: "camoufox",
        stage: "paused",
        message: "Download paused",
        version: "159",
        downloadedBytes: 40 * 1024 * 1024,
        totalBytes: 100 * 1024 * 1024,
        resumedFromBytes: 10 * 1024 * 1024,
      },
    };

    renderBrowsers();

    fireEvent.click(screen.getByTestId("browser-resume-camoufox"));
    expect(mock.state.install).toHaveBeenCalledWith("camoufox");
  });

  it("surfaces and dismisses store errors", () => {
    mock.state.error = "download failed";

    renderBrowsers();

    expect(screen.getByTestId("browsers-error")).toHaveTextContent("download failed");
    fireEvent.click(screen.getByRole("button", { name: /dismiss/i }));
    expect(mock.state.clearError).toHaveBeenCalled();
  });
});
