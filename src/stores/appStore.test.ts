import { beforeEach, describe, expect, it, vi } from "vitest";

const mock = vi.hoisted(() => ({
  configureDevAccess: vi.fn(),
  getConfig: vi.fn(),
}));

vi.mock("../services/gateway", () => ({
  configureDevAccess: mock.configureDevAccess,
}));

vi.mock("../services/ipc", () => ({
  getAppInfo: vi.fn(),
  getAppHealth: vi.fn(),
  listPaths: vi.fn(),
  getConfig: mock.getConfig,
}));

import { useAppStore } from "./appStore";

function configWith(developerMode: boolean) {
  return {
    schemaVersion: 4,
    application: { windowTitle: "Keres", theme: "system", language: "en" },
    runtime: { runtimeDir: "runtimes" },
    storage: { dataDir: null, cacheDir: null, logDir: null },
    logging: { level: "info", maxFileSizeBytes: 1048576, maxFiles: 3 },
    update: { enabled: true, channel: "stable", checkOnStartup: true, feedUrl: "" },
    mcp: { enabled: false, port: 9378, defaultPreset: "observe_only" },
    gateway: { enabled: true, port: 9379 },
    developerAccess: { developerMode, showEndpoints: false },
    account: { backendUrl: "" },
    autonomy: {
      preset: "automatic",
      notifyOnCompletion: true,
      notifyOnFailure: true,
      reportChannels: [],
    },
  } as never;
}

describe("appStore.setDeveloperMode", () => {
  beforeEach(() => {
    mock.configureDevAccess.mockReset();
    mock.getConfig.mockReset();
    useAppStore.setState({ config: null, error: null });
  });

  it("persists the flag and patches a loaded config in place", async () => {
    mock.configureDevAccess.mockResolvedValue(undefined);
    useAppStore.setState({ config: configWith(false) });

    const ok = await useAppStore.getState().setDeveloperMode(true);

    expect(ok).toBe(true);
    expect(mock.configureDevAccess).toHaveBeenCalledWith({ developerMode: true });
    expect(useAppStore.getState().config?.developerAccess.developerMode).toBe(true);
    expect(mock.getConfig).not.toHaveBeenCalled();
  });

  it("reloads config when the toggle lands before the first load", async () => {
    mock.configureDevAccess.mockResolvedValue(undefined);
    mock.getConfig.mockResolvedValue(configWith(true));

    const ok = await useAppStore.getState().setDeveloperMode(true);

    expect(ok).toBe(true);
    expect(mock.getConfig).toHaveBeenCalled();
    expect(useAppStore.getState().config?.developerAccess.developerMode).toBe(true);
  });

  it("reports failure and keeps state unchanged", async () => {
    mock.configureDevAccess.mockRejectedValue({ code: "X", message: "denied" });
    useAppStore.setState({ config: configWith(false) });

    const ok = await useAppStore.getState().setDeveloperMode(true);

    expect(ok).toBe(false);
    expect(useAppStore.getState().config?.developerAccess.developerMode).toBe(false);
    expect(useAppStore.getState().error).toBeTruthy();
  });
});
