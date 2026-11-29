import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { IntegrationsAdvancedCard } from "./IntegrationsAdvancedCard";
import { resetIntegrationStore } from "../stores/integrationStore";

const mock = vi.hoisted(() => ({
  integrationsStatus: vi.fn(),
  integrationsTrial: vi.fn(),
  getIntegrationMode: vi.fn(),
  setIntegrationMode: vi.fn(),
  setIntegrationsKey: vi.fn(),
  clearIntegrationsKey: vi.fn(),
  testIntegrations: vi.fn(),
  listToolkits: vi.fn(),
  listIntegrationTools: vi.fn(),
  listAccounts: vi.fn(),
  listAuthConfigs: vi.fn(),
  connectAccount: vi.fn(),
  connectService: vi.fn(),
  getToolkitAuth: vi.fn(),
  connectServiceWithKey: vi.fn(),
  disconnectAccount: vi.fn(),
  setAccountEnabled: vi.fn(),
  executeIntegrationTool: vi.fn(),
  COMPOSIO_KEY_PAGE_URL: "https://dashboard.composio.dev",
}));

vi.mock("../services/integrations", () => mock);

vi.mock("../services/opener", () => ({
  tryOpenExternalUrl: vi.fn().mockResolvedValue({ ok: true, method: "system" }),
  openExternalUrl: vi.fn(),
  copyText: vi.fn(),
}));

describe("IntegrationsAdvancedCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetIntegrationStore();
    mock.integrationsStatus.mockResolvedValue({
      configured: false,
      health: "disconnected",
      accountCount: 0,
      mode: "managed",
    });
    mock.integrationsTrial.mockResolvedValue({ state: "unenrolled", used: 0, quota: 10 });
    mock.listAccounts.mockResolvedValue([]);
    mock.listToolkits.mockResolvedValue([]);
    mock.getIntegrationMode.mockResolvedValue("auto");
    mock.setIntegrationMode.mockResolvedValue(undefined);
  });

  it("shows the managed default with no key field", async () => {
    render(<IntegrationsAdvancedCard />);

    expect(await screen.findByTestId("managed-mode-note")).toBeInTheDocument();
    expect(screen.queryByLabelText(/composio project api key/i)).not.toBeInTheDocument();
    expect(screen.getByTestId("integration-mode-managed")).toHaveAttribute("aria-pressed", "true");
  });

  it("switches to a BYO key and reveals the key form", async () => {
    render(<IntegrationsAdvancedCard />);
    fireEvent.click(await screen.findByTestId("integration-mode-byo"));

    await waitFor(() => expect(mock.setIntegrationMode).toHaveBeenCalledWith("byo"));
    expect(await screen.findByTestId("byo-key-section")).toBeInTheDocument();
    expect(screen.getByLabelText(/composio project api key/i)).toBeInTheDocument();
  });
});
