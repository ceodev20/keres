import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Settings } from "./Settings";

const mock = vi.hoisted(() => {
  const config = {
    schemaVersion: 1,
    application: { windowTitle: "Keres", theme: "system", language: "en" },
    runtime: { runtimeDir: "runtimes" },
    storage: { dataDir: null, cacheDir: null, logDir: null },
    logging: { level: "info", maxFileSizeBytes: 5242880, maxFiles: 10 },
    update: { enabled: true, channel: "stable", checkOnStartup: true },
  } as const;
  return {
    config,
    updateConfig: vi.fn(),
    load: vi.fn(),
  };
});

vi.mock("../services/ipc", () => ({
  updateConfig: mock.updateConfig,
}));

vi.mock("../services/logger", () => ({
  logInfo: vi.fn(),
  logError: vi.fn(),
  logWarn: vi.fn(),
  logDebug: vi.fn(),
  logTrace: vi.fn(),
}));

vi.mock("../stores/appStore", () => ({
  useAppStore: (selector: (state: unknown) => unknown) =>
    selector({ config: mock.config, load: mock.load }),
}));

describe("Settings", () => {
  beforeEach(() => {
    mock.updateConfig.mockReset();
    mock.load.mockReset();
  });

  it("renders current settings from configuration", () => {
    render(<Settings />);
    expect(screen.getByLabelText("Language")).toHaveValue("en");
    expect(screen.getByLabelText("Theme")).toHaveValue("system");
    expect(screen.getByLabelText("Log level")).toHaveValue("info");
  });

  it("saves changes and reports success", async () => {
    mock.updateConfig.mockResolvedValue(mock.config);

    render(<Settings />);
    fireEvent.change(screen.getByLabelText("Language"), { target: { value: "fr" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(mock.updateConfig).toHaveBeenCalledWith({
        theme: "system",
        language: "fr",
        logLevel: "info",
      }),
    );
    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Settings saved."));
  });

  it("shows an error message when saving fails", async () => {
    mock.updateConfig.mockRejectedValue({
      code: "STORAGE_ERROR",
      category: "STORAGE",
      message: "unable to write config",
      context: null,
      recoverable: true,
    });

    render(<Settings />);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(screen.getByRole("alert")).toHaveTextContent("unable to write config"),
    );
  });
});
