import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { IntegrationsCard } from "./IntegrationsCard";
import { resetIntegrationStore, useIntegrationStore } from "../stores/integrationStore";
import { resetAuthStore, useAuthStore } from "../stores/authStore";
import { resetUpgradeStore, useUpgradeStore } from "../stores/upgradeStore";
import type { AuthStatus } from "../types";

const FREE_STATUS = {
  signedIn: false,
  displayLabel: null,
  plan: "free",
  stale: false,
  deviceCount: 0,
  profileCap: 3,
  syncAvailable: false,
  cliAvailable: true,
} as AuthStatus;

const mock = vi.hoisted(() => ({
  integrationsStatus: vi.fn(),
  integrationsTrial: vi.fn(),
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
  COMPOSIO_KEY_PAGE_URL: "https://dashboard.composio.dev/login",
  setIntegrationMode: vi.fn().mockResolvedValue(undefined),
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
  resetAuthStore();
  resetUpgradeStore();
  mock.listToolkits.mockResolvedValue([]);
  mock.listAuthConfigs.mockResolvedValue([]);
  // Default: no trial doc yet (fresh machine, nothing connected).
  mock.integrationsTrial.mockResolvedValue({ state: "unenrolled", used: 0, quota: 10 });
  // Default: managed-OAuth services keep the one-click link flow.
  mock.getToolkitAuth.mockImplementation((toolkit: string) =>
    Promise.resolve({
      slug: toolkit,
      name: toolkit,
      managedOauth: true,
      methods: [],
      guideUrl: null,
    }),
  );
  openerMock.openExternalUrl.mockResolvedValue(true);
  openerMock.tryOpenExternalUrl.mockResolvedValue({ ok: true, method: "system" });
  openerMock.copyText.mockResolvedValue(true);
});

const apifyAuth = {
  slug: "apify",
  name: "Apify",
  managedOauth: false,
  methods: [
    {
      mode: "API_KEY",
      name: "API Key",
      hintUrl: "https://console.apify.com/account/integrations",
      fields: [{ name: "api_key", label: "API token", secret: true, required: true }],
    },
  ],
  guideUrl: null,
};

async function renderConfigured() {
  mock.integrationsStatus.mockResolvedValue({
    configured: true,
    health: "healthy",
    accountCount: 0,
  });
  mock.listAccounts.mockResolvedValue([]);
  render(<IntegrationsCard />);
  await screen.findByTestId("service-picker");
}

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

  it("keeps connection status and key controls inside an Advanced disclosure", async () => {
    await renderConfigured();

    expect(screen.getByTestId("integrations-advanced")).toBeInTheDocument();
    expect(screen.getByTestId("integrations-status")).toBeInTheDocument();
    expect(screen.getByText(/connection status and key/i)).toBeInTheDocument();
  });

  it("asks the user to sign in instead of pasting a key in managed mode", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: false,
      health: "disconnected",
      accountCount: 0,
      mode: "managed",
    });
    mock.listAccounts.mockResolvedValue([]);
    render(
      <MemoryRouter>
        <IntegrationsCard />
      </MemoryRouter>,
    );

    expect(await screen.findByTestId("integrations-sign-in")).toBeInTheDocument();
    expect(screen.queryByLabelText(/project api key/i)).not.toBeInTheDocument();
  });

  it("lists platform auth-config services as one-click connects in managed mode", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 0,
      mode: "managed",
    });
    mock.listAccounts.mockResolvedValue([]);
    mock.listAuthConfigs.mockResolvedValue([
      { id: "ac_gmail", toolkit: "gmail", name: "gmail-0a7osi", authScheme: "OAUTH2" },
    ]);
    render(
      <MemoryRouter>
        <IntegrationsCard />
      </MemoryRouter>,
    );

    const button = await screen.findByTestId("ready-service-gmail");
    expect(button).toHaveTextContent("Gmail");
    expect(button).toHaveTextContent("Connect");
    fireEvent.click(button);
    await waitFor(() => expect(mock.connectService).toHaveBeenCalledWith("gmail"));
  });

  it("hides key controls entirely in managed mode", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 0,
      mode: "managed",
    });
    mock.listAccounts.mockResolvedValue([]);
    render(<IntegrationsCard />);
    await screen.findByTestId("service-picker");

    expect(screen.queryByTestId("integrations-advanced")).not.toBeInTheDocument();
    expect(screen.queryByLabelText(/project api key/i)).not.toBeInTheDocument();
  });

  it("switches between managed and own Composio key in one place", async () => {
    mock.integrationsStatus.mockResolvedValue({
      configured: false,
      health: "disconnected",
      accountCount: 0,
      mode: "managed",
    });
    mock.listAccounts.mockResolvedValue([]);
    render(
      <MemoryRouter>
        <IntegrationsCard />
      </MemoryRouter>,
    );

    const managed = await screen.findByTestId("integration-mode-managed");
    const byo = screen.getByTestId("integration-mode-byo");
    expect(managed).toHaveAttribute("aria-checked", "true");
    expect(byo).toHaveAttribute("aria-checked", "false");

    fireEvent.click(byo);
    await waitFor(() => expect(mock.setIntegrationMode).toHaveBeenCalledWith("byo"));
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

  it("saves a first key on Free and shows the trial meter, no paywall", async () => {
    useAuthStore.setState({ status: FREE_STATUS });
    mock.integrationsStatus.mockResolvedValue({
      configured: false,
      health: "disconnected",
      accountCount: 0,
    });
    mock.listAccounts.mockResolvedValue([]);
    mock.setIntegrationsKey.mockResolvedValue(undefined);
    render(<IntegrationsCard />);
    // Before connecting: unenrolled, and the invite names the deal.
    expect(await screen.findByTestId("trial-invite")).toHaveTextContent(/10 runs/i);
    // Saving the key enrolls the trial backend-side: the meter arrives.
    mock.integrationsTrial.mockResolvedValue({ state: "trial", used: 0, quota: 10 });
    const input = await screen.findByLabelText(/project api key/i);
    fireEvent.change(input, { target: { value: "sk-test-key-123" } });
    fireEvent.click(screen.getByRole("button", { name: /save key/i }));
    await waitFor(() => expect(mock.setIntegrationsKey).toHaveBeenCalledWith("sk-test-key-123"));
    expect(useUpgradeStore.getState().feature).toBeNull();
    expect(await screen.findByTestId("trial-meter")).toHaveTextContent(/10 of 10 free runs left/i);
  });

  it("a spent trial names the upgrade with a button, not a dead end", async () => {
    useAuthStore.setState({ status: FREE_STATUS });
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 1,
    });
    mock.listAccounts.mockResolvedValue([
      { id: "ca_1", toolkit: "slack", status: "active", disabled: false },
    ]);
    mock.integrationsTrial.mockResolvedValue({ state: "trial", used: 10, quota: 10 });
    render(<IntegrationsCard />);
    const meter = await screen.findByTestId("trial-meter");
    expect(meter).toHaveTextContent(/free runs used up/i);
    fireEvent.click(screen.getByTestId("trial-upgrade"));
    expect(useUpgradeStore.getState().feature).toBe("App integrations");
  });

  it("lets a grandfathered setup keep connecting on Free", async () => {
    useAuthStore.setState({ status: FREE_STATUS });
    mock.integrationsStatus.mockResolvedValue({
      configured: true,
      health: "healthy",
      accountCount: 1,
    });
    mock.listAccounts.mockResolvedValue([
      { id: "ca_1", toolkit: "slack", status: "active", disabled: false },
    ]);
    mock.integrationsTrial.mockResolvedValue({ state: "grandfathered", used: 0, quota: 10 });
    mock.setIntegrationsKey.mockResolvedValue(undefined);
    render(<IntegrationsCard />);
    expect(await screen.findByTestId("integrations-grandfathered")).toBeInTheDocument();
    expect(screen.queryByTestId("trial-meter")).not.toBeInTheDocument();
    expect(useUpgradeStore.getState().feature).toBeNull();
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

  it("shows an inline key form for API-key services instead of failing", async () => {
    mock.getToolkitAuth.mockResolvedValue(apifyAuth);
    mock.listToolkits.mockResolvedValue([{ slug: "apify", name: "Apify" }]);
    await renderConfigured();
    const search = await screen.findByLabelText(/search services/i);
    fireEvent.change(search, { target: { value: "apify" } });
    fireEvent.mouseDown(await screen.findByRole("button", { name: /^apify/i }));
    // No browser link for key services — the form asks for the key inline,
    // secret field masked, with a pointer to where the key lives.
    const form = await screen.findByTestId("key-connect-form");
    expect(form).toHaveTextContent(/signs in with api key/i);
    const secret = screen.getByLabelText(/api token/i) as HTMLInputElement;
    expect(secret.type).toBe("password");
    expect(form).toHaveTextContent(/never\s*saves it/i);
    fireEvent.click(screen.getByRole("button", { name: /where do i find this/i }));
    await waitFor(() =>
      expect(openerMock.tryOpenExternalUrl).toHaveBeenCalledWith(
        "https://console.apify.com/account/integrations",
      ),
    );
    expect(mock.connectService).not.toHaveBeenCalled();
  });

  it("connects with the pasted key and clears it from the form", async () => {
    mock.getToolkitAuth.mockResolvedValue(apifyAuth);
    mock.listToolkits.mockResolvedValue([{ slug: "apify", name: "Apify" }]);
    mock.connectServiceWithKey.mockResolvedValue({
      id: "ca_key_1",
      toolkit: "apify",
      status: "active",
      disabled: false,
    });
    await renderConfigured();
    const search = await screen.findByLabelText(/search services/i);
    fireEvent.change(search, { target: { value: "apify" } });
    fireEvent.mouseDown(await screen.findByRole("button", { name: /^apify/i }));
    await screen.findByTestId("key-connect-form");
    fireEvent.change(screen.getByLabelText(/api token/i), {
      target: { value: "apify-secret-token" },
    });
    fireEvent.click(screen.getByRole("button", { name: /connect apify/i }));
    await waitFor(() =>
      expect(mock.connectServiceWithKey).toHaveBeenCalledWith("apify", "API_KEY", [
        { name: "api_key", value: "apify-secret-token" },
      ]),
    );
    // Success closes the form (values gone with it) and names the service.
    await waitFor(() => expect(screen.queryByTestId("key-connect-form")).not.toBeInTheDocument());
    expect(await screen.findByRole("status")).toHaveTextContent(/apify connected/i);
  });

  it("surfaces a rejected key without echoing it", async () => {
    mock.getToolkitAuth.mockResolvedValue(apifyAuth);
    mock.listToolkits.mockResolvedValue([{ slug: "apify", name: "Apify" }]);
    mock.connectServiceWithKey.mockRejectedValue({
      code: "CONNECTOR_AUTH_REQUIRED",
      message: "apify rejected those credentials — check the key and try again",
    });
    await renderConfigured();
    const search = await screen.findByLabelText(/search services/i);
    fireEvent.change(search, { target: { value: "apify" } });
    fireEvent.mouseDown(await screen.findByRole("button", { name: /^apify/i }));
    await screen.findByTestId("key-connect-form");
    fireEvent.change(screen.getByLabelText(/api token/i), {
      target: { value: "wrong-key" },
    });
    fireEvent.click(screen.getByRole("button", { name: /connect apify/i }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(/rejected those credentials/i);
    expect(alert.textContent).not.toMatch(/wrong-key/);
  });
});
