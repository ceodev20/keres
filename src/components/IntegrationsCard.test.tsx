import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { IntegrationsCard } from "./IntegrationsCard";
import { resetIntegrationStore, useIntegrationStore } from "../stores/integrationStore";

const mock = vi.hoisted(() => ({
  integrationsStatus: vi.fn(),
  setIntegrationsKey: vi.fn(),
  clearIntegrationsKey: vi.fn(),
  testIntegrations: vi.fn(),
  listToolkits: vi.fn(),
  listIntegrationTools: vi.fn(),
  listAccounts: vi.fn(),
  listAuthConfigs: vi.fn(),
  connectAccount: vi.fn(),
  connectService: vi.fn(),
  disconnectAccount: vi.fn(),
  setAccountEnabled: vi.fn(),
  COMPOSIO_KEY_PAGE_URL: "https://dashboard.composio.dev/login",
}));

vi.mock("../services/integrations", () => mock);

const openerMock = vi.hoisted(() => ({
  openExternalUrl: vi.fn(),
  tryOpenExternalUrl: vi.fn(),
  copyText: vi.fn(),
}));

vi.mock("../services/opener", () => openerMock);

beforeEach(() => {
  vi.clearAllMocks();
  resetIntegrationStore();
  mock.listToolkits.mockResolvedValue([]);
  openerMock.openExternalUrl.mockResolvedValue(true);
  openerMock.tryOpenExternalUrl.mockResolvedValue({ ok: true, method: "system" });
  openerMock.copyText.mockResolvedValue(true);
});

describe("IntegrationsCard", () => {
  it("offers the API key form when nothing is connected", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: false,
      health: "disconnected",
      accountCount: 0,
    });
    mock.listAccounts.mockResolvedValue([]);
    render(<IntegrationsCard />);
    expect(await screen.findByTestId("integrations-card")).toBeInTheDocument();
    expect(screen.getByLabelText(/project api key/i)).toBeInTheDocument();
  });

  it("guides key setup in three steps with a key-page shortcut", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: false,
      health: "disconnected",
      accountCount: 0,
    });
    mock.listAccounts.mockResolvedValue([]);
    render(<IntegrationsCard />);
    expect(await screen.findByText(/get a Composio key/i)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /get your key/i }));
    await waitFor(() =>
      expect(openerMock.tryOpenExternalUrl).toHaveBeenCalledWith(
        expect.stringMatching(/^https:\/\/dashboard\.composio\.dev/),
      ),
    );
    expect(screen.getByText(/extra spaces or quotes are cleaned/i)).toBeInTheDocument();
  });

  it("warns at save time when the key looks scoped, without failing the save", async () => {
    // Start unconfigured (the key form), land configured after save.
    mock.integrationsStatus
      .mockResolvedValueOnce({ configured: false, health: "disconnected", accountCount: 0 })
      .mockResolvedValue({ configured: true, health: "healthy", accountCount: 0 });
    mock.listAccounts.mockResolvedValue([]);
    mock.setIntegrationsKey.mockResolvedValue(undefined);
    mock.listAuthConfigs.mockRejectedValue({
      code: "CONNECTOR_PERMISSION_DENIED",
      category: "CONNECTOR",
      message: "denied",
      context: null,
      recoverable: false,
    });
    render(<IntegrationsCard />);
    const input = await screen.findByLabelText(/project api key/i);
    fireEvent.change(input, { target: { value: "sk-limited-key-1" } });
    fireEvent.click(screen.getByRole("button", { name: /save key/i }));
    expect(await screen.findByRole("status")).toHaveTextContent(/looks limited/i);
  });

  it("stores the key without ever displaying it back", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: false,
      health: "disconnected",
      accountCount: 0,
    });
    mock.listAccounts.mockResolvedValue([]);
    mock.setIntegrationsKey.mockResolvedValue(undefined);
    render(<IntegrationsCard />);
    const input = await screen.findByLabelText(/project api key/i);
    fireEvent.change(input, { target: { value: "sk-test-key-123" } });
    fireEvent.click(screen.getByRole("button", { name: /save key/i }));
    await waitFor(() => expect(mock.setIntegrationsKey).toHaveBeenCalledWith("sk-test-key-123"));
    // The key input clears after a successful connect.
    await waitFor(() =>
      expect((screen.getByLabelText(/project api key/i) as HTMLInputElement).value).toBe(""),
    );
  });

  it("lists connected accounts with health once configured", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 1,
    });
    mock.listAccounts.mockResolvedValue([
      { id: "ca_1", toolkit: "slack", status: "active", disabled: false },
    ]);
    render(<IntegrationsCard />);
    expect(await screen.findByTestId("integrations-accounts")).toBeInTheDocument();
    expect(screen.getByText("slack")).toBeInTheDocument();
    expect(screen.getByTestId("account-status-ca_1")).toHaveTextContent("Connected");
    expect(useIntegrationStore.getState().status?.health).toBe("healthy");
  });

  it("speaks plain language: finishing, paused, and reconnect states", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 3,
    });
    mock.listAccounts.mockResolvedValue([
      { id: "ca_1", toolkit: "gmail", status: "connecting", disabled: false },
      { id: "ca_2", toolkit: "slack", status: "active", disabled: true },
      { id: "ca_3", toolkit: "github", status: "expired", disabled: false },
    ]);
    render(<IntegrationsCard />);
    expect(await screen.findByText("Finishing…")).toBeInTheDocument();
    expect(screen.getByText("Paused")).toBeInTheDocument();
    expect(screen.getByText("Reconnect needed")).toBeInTheDocument();
    // Technical slugs never reach the user.
    expect(screen.queryByText("connecting")).toBeNull();
    expect(screen.queryByText("expired")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /reconnect/i }));
    await waitFor(() => expect(mock.connectService).toHaveBeenCalledWith("github"));
  });

  it("explains a rejected key with the saved length, never the value", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "auth_required",
      accountCount: 0,
      keyLen: 23,
    });
    mock.listAccounts.mockRejectedValue({
      code: "CONNECTOR_AUTH_REQUIRED",
      message: "Composio rejected the saved project key as invalid",
    });
    render(<IntegrationsCard />);
    const box = await screen.findByTestId("auth-troubleshoot");
    expect(box).toHaveTextContent("only 23 characters long");
    expect(box.textContent).not.toMatch(/ck_|sk-/i);
  });

  it("connects a service with one click (OAuth, no ids to paste)", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 0,
    });
    mock.listAccounts.mockResolvedValue([]);
    mock.connectService.mockResolvedValue({
      accountId: "ca_9",
      redirectUrl: "https://connect.example/abc",
      toolkit: "slack",
      authConfigName: "Slack OAuth",
    });
    render(<IntegrationsCard />);
    fireEvent.click(await screen.findByRole("button", { name: /connect slack/i }));
    await waitFor(() => expect(mock.connectService).toHaveBeenCalledWith("slack"));
    expect(await screen.findByTestId("connection-link")).toHaveTextContent("Slack OAuth");
    // The sign-in page opens immediately (the old dead-link failure), with
    // copy + check fallbacks beside it.
    await waitFor(() =>
      expect(openerMock.tryOpenExternalUrl).toHaveBeenCalledWith("https://connect.example/abc"),
    );
    expect(screen.getByRole("button", { name: /copy link/i })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /check now/i })).toBeInTheDocument();
  });

  it("says why the browser didn't open and copies the link for manual paste", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 0,
    });
    mock.listAccounts.mockResolvedValue([]);
    mock.connectService.mockResolvedValue({
      accountId: "ca_9",
      redirectUrl: "https://connect.example/abc",
      toolkit: "slack",
      authConfigName: "Slack OAuth",
    });
    openerMock.tryOpenExternalUrl.mockResolvedValue({
      ok: false,
      method: "none",
      error: "system open failed (denied)",
    });
    render(<IntegrationsCard />);
    fireEvent.click(await screen.findByRole("button", { name: /connect slack/i }));
    const notice = await screen.findByRole("status");
    expect(notice).toHaveTextContent("system open failed (denied)");
    expect(notice).toHaveTextContent("already copied");
    await waitFor(() =>
      expect(openerMock.copyText).toHaveBeenCalledWith("https://connect.example/abc"),
    );
  });

  it("picks any service by typing its name, no slug knowledge needed", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 0,
    });
    mock.listAccounts.mockResolvedValue([]);
    mock.listToolkits.mockResolvedValue([
      { slug: "googledrive", name: "Google Drive" },
      { slug: "hubspot", name: "HubSpot" },
    ]);
    mock.connectService.mockResolvedValue({
      accountId: "ca_9",
      redirectUrl: "https://connect.example/abc",
      toolkit: "googledrive",
      authConfigName: "Google Drive OAuth",
    });
    render(<IntegrationsCard />);
    const search = await screen.findByLabelText(/search services/i);
    fireEvent.change(search, { target: { value: "drive" } });
    // HubSpot is filtered out; Google Drive is offered by display name.
    expect(await screen.findByRole("option", { name: /google drive/i })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: /hubspot/i })).not.toBeInTheDocument();
    fireEvent.mouseDown(screen.getByRole("button", { name: /google drive/i }));
    await waitFor(() => expect(mock.connectService).toHaveBeenCalledWith("googledrive"));
  });

  it("marks already-connected services so repeat clicks are deliberate", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 1,
    });
    mock.listAccounts.mockResolvedValue([
      { id: "ca_1", toolkit: "slack", status: "active", disabled: false },
    ]);
    render(<IntegrationsCard />);
    expect(await screen.findByRole("button", { name: /slack ✓/i })).toBeInTheDocument();
  });
});
