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
    }) as EngineDescriptor;
  return {
    descriptor,
    state: {
      descriptors: {} as Record<string, EngineDescriptor>,
      loading: false,
      installing: null as string | null,
      error: null as string | null,
      loadAll: vi.fn(),
      install: vi.fn().mockResolvedValue(null),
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
    mock.state.error = null;
    mock.state.loadAll.mockReset();
    mock.state.install.mockReset();
    mock.state.install.mockResolvedValue(null);
    mock.state.clearError.mockReset();
  });

  it("lists the three browsers in plain language", () => {
    renderBrowsers();

    expect(screen.getByTestId("browsers-page")).toBeInTheDocument();
    expect(screen.getByTestId("browser-card-chromium")).toHaveTextContent("Chromium");
    expect(screen.getByTestId("browser-card-gecko")).toHaveTextContent("Firefox");
    expect(screen.getByTestId("browser-card-camoufox")).toHaveTextContent("Camoufox");
    expect(mock.state.loadAll).toHaveBeenCalled();
  });

  it("shows Installed for discovered browsers and Install for missing ones", () => {
    mock.state.descriptors = {
      chromium: mock.descriptor("chromium", "managed"),
      gecko: mock.descriptor("gecko", "none"),
    };

    renderBrowsers();

    expect(screen.getByTestId("browser-card-chromium")).toHaveTextContent("Installed");
    expect(screen.getByTestId("browser-install-chromium")).toHaveTextContent("Reinstall");
    expect(screen.getByTestId("browser-install-gecko")).toHaveTextContent("Install");
  });

  it("installs the chosen browser", async () => {
    renderBrowsers();

    fireEvent.click(screen.getByTestId("browser-install-gecko"));

    await waitFor(() => expect(mock.state.install).toHaveBeenCalledWith("gecko"));
  });

  it("surfaces and dismisses store errors", () => {
    mock.state.error = "download failed";

    renderBrowsers();

    expect(screen.getByTestId("browsers-error")).toHaveTextContent("download failed");
    fireEvent.click(screen.getByRole("button", { name: /dismiss/i }));
    expect(mock.state.clearError).toHaveBeenCalled();
  });
});
