import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AutonomyCard } from "./AutonomyCard";

const mock = vi.hoisted(() => ({
  config: {
    autonomy: {
      preset: "supervised",
      notifyOnCompletion: true,
      notifyOnFailure: false,
      reportChannels: [],
    },
  },
  load: vi.fn(),
  accounts: [] as { id: string; toolkit: string; status: string; disabled: boolean }[],
  loadAccounts: vi.fn(),
  updateConfig: vi.fn(),
  listTools: vi.fn(async () => [{ slug: "SLACK_SEND_MESSAGE" }]),
}));

vi.mock("../stores/appStore", () => ({
  useAppStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ config: mock.config, load: mock.load }),
}));

vi.mock("../stores/integrationStore", () => ({
  useIntegrationStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({ accounts: mock.accounts, load: mock.loadAccounts }),
}));

vi.mock("../services/ipc", () => ({
  updateConfig: (updates: unknown) => mock.updateConfig(updates),
}));

vi.mock("../services/integrations", () => ({
  listIntegrationTools: () => mock.listTools(),
}));

vi.mock("../services/logger", () => ({
  logInfo: vi.fn(),
  logError: vi.fn(),
}));

describe("AutonomyCard", () => {
  beforeEach(() => {
    mock.config.autonomy = {
      preset: "supervised",
      notifyOnCompletion: true,
      notifyOnFailure: false,
      reportChannels: [],
    };
    mock.accounts = [];
    mock.updateConfig.mockClear();
    mock.updateConfig.mockResolvedValue(mock.config);
    mock.listTools.mockClear();
  });

  it("reflects the saved preset and toggles", () => {
    render(<AutonomyCard />);
    expect(screen.getByDisplayValue("supervised")).toBeChecked();
    expect(screen.getByLabelText("Report finished runs")).toBeChecked();
    expect(screen.getByLabelText("Report failed or blocked runs")).not.toBeChecked();
  });

  it("saves the chosen preset", async () => {
    render(<AutonomyCard />);
    fireEvent.click(screen.getByDisplayValue("automatic"));
    fireEvent.click(screen.getByText("Save automation preferences"));
    await waitFor(() =>
      expect(mock.updateConfig).toHaveBeenCalledWith({
        autonomyPreset: "automatic",
        notifyOnCompletion: true,
        notifyOnFailure: false,
        reportChannels: [],
      }),
    );
  });

  it("adds a connected account as a report channel with destination", async () => {
    mock.accounts = [{ id: "acc1", toolkit: "slack", status: "active", disabled: false }];
    render(<AutonomyCard />);
    fireEvent.click(screen.getByLabelText("slack"));
    await waitFor(() =>
      expect(screen.getByLabelText("Report destination for slack")).toBeInTheDocument(),
    );
    fireEvent.change(screen.getByLabelText("Report destination for slack"), {
      target: { value: "#reports" },
    });
    fireEvent.click(screen.getByText("Save automation preferences"));
    await waitFor(() =>
      expect(mock.updateConfig).toHaveBeenCalledWith({
        autonomyPreset: "supervised",
        notifyOnCompletion: true,
        notifyOnFailure: false,
        reportChannels: [
          { accountId: "acc1", toolSlug: "SLACK_SEND_MESSAGE", destination: "#reports" },
        ],
      }),
    );
  });

  it("refuses to save a channel without a destination", async () => {
    mock.accounts = [{ id: "acc1", toolkit: "slack", status: "active", disabled: false }];
    render(<AutonomyCard />);
    fireEvent.click(screen.getByLabelText("slack"));
    await waitFor(() =>
      expect(screen.getByLabelText("Report destination for slack")).toBeInTheDocument(),
    );
    fireEvent.click(screen.getByText("Save automation preferences"));
    await waitFor(() => expect(screen.getByText(/needs a destination/i)).toBeInTheDocument());
    expect(mock.updateConfig).not.toHaveBeenCalled();
  });
});
