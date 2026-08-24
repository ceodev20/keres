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

function status(overrides: Partial<Parameters<typeof mock.getUpdatesStatus>[0]> = {}) {
  return {
    currentVersion: "0.1.0",
    channel: "stable",
    enabled: true,
    checkOnStartup: true,
    feedUrlConfigured: false,
    lastCheck: null,
    ...overrides,
  };
}

describe("UpdatesCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders the disabled-by-default state with an honest note", async () => {
    mock.getUpdatesStatus.mockResolvedValue(status());
    render(<UpdatesCard />);

    await waitFor(() => expect(screen.getByText("Update checking disabled")).toBeInTheDocument());
    expect(screen.getByText(/Keres version 0.1.0/)).toBeInTheDocument();
    // No feed configured → check is disabled.
    expect(screen.getByTestId("updates-check-now")).toBeDisabled();
  });

  it("enables checking once a feed URL is saved", async () => {
    mock.getUpdatesStatus
      .mockResolvedValueOnce(status())
      .mockResolvedValueOnce(status({ feedUrlConfigured: true }));
    mock.updateConfig.mockResolvedValue({
      schemaVersion: 4,
      update: {
        enabled: true,
        channel: "stable",
        checkOnStartup: true,
        feedUrl: "https://x/latest.json",
      },
    });

    render(<UpdatesCard />);
    await waitFor(() => expect(screen.getByTestId("updates-check-now")).toBeDisabled());

    fireEvent.change(screen.getByLabelText("Update feed URL"), {
      target: { value: "https://x/latest.json" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));

    await waitFor(() =>
      expect(mock.updateConfig).toHaveBeenCalledWith({ feedUrl: "https://x/latest.json" }),
    );
    await waitFor(() => expect(screen.getByTestId("updates-check-now")).toBeEnabled());
    expect(screen.getByText("Feed configured")).toBeInTheDocument();
  });

  it("shows an available update and installs it", async () => {
    mock.getUpdatesStatus.mockResolvedValue(status({ feedUrlConfigured: true }));
    mock.checkForUpdates.mockResolvedValue({
      kind: "available",
      info: {
        currentVersion: "0.1.0",
        availableVersion: "0.2.0",
        notes: "stuff",
        artifactUrl: "https://x/app.zip",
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
    mock.getUpdatesStatus.mockResolvedValue(status({ feedUrlConfigured: true }));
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
});
