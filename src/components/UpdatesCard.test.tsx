import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { UpdatesCard } from "./UpdatesCard";

const mock = vi.hoisted(() => ({
  getUpdatesStatus: vi.fn(),
  checkForUpdates: vi.fn(),
  installUpdate: vi.fn(),
  updateConfig: vi.fn(),
}));

vi.mock("../services/updates", () => ({
  getUpdatesStatus: mock.getUpdatesStatus,
  checkForUpdates: mock.checkForUpdates,
  installUpdate: mock.installUpdate,
}));

vi.mock("../services/ipc", () => ({
  updateConfig: mock.updateConfig,
}));

function status(overrides: Record<string, unknown> = {}) {
  return {
    currentVersion: "0.1.0",
    channel: "stable",
    enabled: true,
    checkOnStartup: true,
    feedUrlConfigured: false,
    usesDefaultFeed: true,
    lastCheck: null,
    ...overrides,
  };
}

describe("UpdatesCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("is straightforward by default: on, built-in feed, check enabled with no setup", async () => {
    mock.getUpdatesStatus.mockResolvedValue(status());
    render(<UpdatesCard />);

    await waitFor(() =>
      expect(screen.getByRole("switch", { name: "Automatic updates" })).toBeChecked(),
    );
    // Zero-configuration: the check button works out of the box.
    expect(screen.getByTestId("updates-check-now")).toBeEnabled();
    expect(screen.getByText(/Built-in feed/)).toBeInTheDocument();
  });

  it("turning automatic updates off disables checking and says so honestly", async () => {
    mock.getUpdatesStatus
      .mockResolvedValueOnce(status())
      .mockResolvedValue(status({ enabled: false }));
    mock.updateConfig.mockResolvedValue({ schemaVersion: 4, update: { enabled: false } });

    render(<UpdatesCard />);
    await waitFor(() => expect(screen.getByTestId("updates-check-now")).toBeEnabled());

    fireEvent.click(screen.getByRole("switch", { name: "Automatic updates" }));
    await waitFor(() => expect(mock.updateConfig).toHaveBeenCalledWith({ updatesEnabled: false }));
    await waitFor(() => expect(screen.getByTestId("updates-check-now")).toBeDisabled());
    expect(screen.getByText("Update checking off")).toBeInTheDocument();
  });

  it("shows an available update and installs it", async () => {
    mock.getUpdatesStatus.mockResolvedValue(status());
    mock.checkForUpdates.mockResolvedValue({
      kind: "available",
      info: {
        currentVersion: "0.1.0",
        availableVersion: "0.2.0",
        notes: "stuff",
        artifactUrl: "https://x/app.msi",
        artifactSignature: "sig",
        artifactSha256: null,
      },
    });
    mock.installUpdate.mockResolvedValue({ launchedInstaller: true, stagedPath: "staged" });

    render(<UpdatesCard />);
    await waitFor(() => expect(screen.getByTestId("updates-check-now")).toBeEnabled());

    fireEvent.click(screen.getByTestId("updates-check-now"));
    await waitFor(() => expect(screen.getByText(/Update 0.2.0 available/)).toBeInTheDocument());

    fireEvent.click(screen.getByTestId("updates-install"));
    await waitFor(() => expect(mock.installUpdate).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByText(/Installer launched/)).toBeInTheDocument());
  });

  it("surfaces check failures as alerts", async () => {
    mock.getUpdatesStatus.mockResolvedValue(status());
    mock.checkForUpdates.mockRejectedValue({
      code: "UPDATE_CHECK_FAILED",
      category: "UPDATES",
      message: "the update feed could not be reached: timeout",
      context: null,
      recoverable: true,
    });

    render(<UpdatesCard />);
    await waitFor(() => expect(screen.getByTestId("updates-check-now")).toBeEnabled());
    fireEvent.click(screen.getByTestId("updates-check-now"));

    await waitFor(() =>
      expect(screen.getByRole("alert")).toHaveTextContent("the update feed could not be reached"),
    );
  });

  it("keeps the custom feed URL under Advanced and marks custom feeds", async () => {
    mock.getUpdatesStatus.mockResolvedValue(
      status({ feedUrlConfigured: true, usesDefaultFeed: false }),
    );

    render(<UpdatesCard />);
    await waitFor(() => expect(screen.getByText(/Custom feed/)).toBeInTheDocument());
    // Advanced by default: the field exists but is inside a collapsed drawer.
    expect(screen.getByLabelText(/Feed URL/)).toBeInTheDocument();
  });
});
