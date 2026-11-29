import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AccountCard } from "./AccountCard";
import { resetAuthStore } from "../stores/authStore";

const mock = vi.hoisted(() => ({
  authStatus: vi.fn(),
  authSignIn: vi.fn(),
  authPoll: vi.fn(),
  authSignOut: vi.fn(),
  authDisconnectAll: vi.fn(),
  authDevices: vi.fn(),
  authDevicesRefresh: vi.fn(),
  authRevokeDevice: vi.fn(),
  authApproveDevice: vi.fn(),
  authTelemetry: vi.fn(),
  authEntitlements: vi.fn(),
  authRequireFeature: vi.fn(),
  authBackend: vi.fn(),
  authSetBackend: vi.fn(),
  authCheckout: vi.fn(),
  authClaimPurchase: vi.fn(),
}));

vi.mock("../services/auth", () => mock);

const openerMock = vi.hoisted(() => ({
  tryOpenExternalUrl: vi.fn(),
  copyText: vi.fn(),
}));

vi.mock("../services/opener", () => openerMock);

const SIGNED_OUT = {
  signedIn: false,
  displayLabel: null,
  plan: "free",
  stale: false,
  deviceCount: 0,
  profileCap: 5,
  syncAvailable: false,
  cliAvailable: false,
};

const SIGNED_IN_FREE = {
  signedIn: true,
  displayLabel: "Mock User",
  plan: "free",
  stale: false,
  deviceCount: 1,
  profileCap: 5,
  syncAvailable: false,
  cliAvailable: false,
};

const BACKEND_CONNECTED_DEFAULT = {
  mode: "connected",
  url: "https://api.keresruntime.com",
  defaultUrl: "https://api.keresruntime.com",
  envOverride: false,
};

beforeEach(() => {
  vi.clearAllMocks();
  resetAuthStore();
  mock.authStatus.mockResolvedValue(SIGNED_OUT);
  mock.authDevices.mockResolvedValue([]);
  mock.authDevicesRefresh.mockResolvedValue([]);
  mock.authTelemetry.mockResolvedValue({ installId: "", lastBeatMs: 0 });
  mock.authClaimPurchase.mockResolvedValue({ activated: false, code: "NOT_PRO" });
  openerMock.tryOpenExternalUrl.mockResolvedValue({ ok: true, method: "system" });
  openerMock.copyText.mockResolvedValue(true);
});

describe("AccountCard", () => {
  it("states the free tier while signed out", async () => {
    render(<AccountCard />);
    expect(await screen.findByTestId("account-card")).toBeInTheDocument();
    expect(screen.getByText(/3 profiles/i)).toBeInTheDocument();
    expect(screen.getByText(/without one/i)).toBeInTheDocument();
    expect(screen.getByText(/no password/i)).toBeInTheDocument();
    // The pricing contract renders from the shared table.
    expect(screen.getByTestId("pricing-table")).toHaveTextContent(/Camoufox \(hardened browser\)/);
    expect(screen.getByTestId("pricing-table")).toHaveTextContent(/\$29\/mo/);
  });

  async function startEmailSignIn() {
    const email = await screen.findByTestId("account-email-input");
    fireEvent.change(email, { target: { value: "user@example.test" } });
    fireEvent.click(screen.getByTestId("account-signin"));
  }

  it("asks for an email and sends a magic link", async () => {
    mock.authSignIn.mockResolvedValue({
      linkId: "link_1",
      url: "https://backend/signin?id=link_1",
      expiresAtMs: 999,
    });
    render(<AccountCard />);
    // Empty email keeps the button disabled — no blank requests.
    expect(await screen.findByTestId("account-signin")).toBeDisabled();
    await startEmailSignIn();
    await waitFor(() => expect(mock.authSignIn).toHaveBeenCalledWith("user@example.test"));
    expect(await screen.findByTestId("signin-pending")).toBeInTheDocument();
    // In-app confirmation, spam guidance, and NO automatic browser open.
    expect(screen.getByTestId("signin-sent")).toHaveTextContent(/email sent/i);
    expect(screen.getByText(/spam or junk/i)).toBeInTheDocument();
    expect(openerMock.tryOpenExternalUrl).not.toHaveBeenCalled();
  });

  it("completes sign-in on poll and shows the account", async () => {
    mock.authSignIn.mockResolvedValue({
      linkId: "link_1",
      url: "https://backend/signin?id=link_1",
      expiresAtMs: 999,
    });
    render(<AccountCard />);
    await startEmailSignIn();
    mock.authPoll.mockResolvedValue(true);
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    mock.authDevices.mockResolvedValue([
      {
        deviceId: "dev_1",
        name: "Windows (x86_64)",
        platform: "windows/x86_64",
        revoked: false,
        lastSeenMs: 1,
        isThisDevice: true,
      },
    ]);
    // Manual tick (the 2s auto-poll would outlast the assertion timeout).
    fireEvent.click(screen.getByRole("button", { name: /check again/i }));
    expect(await screen.findByTestId("account-active")).toBeInTheDocument();
    expect(screen.getByTestId("account-plan")).toHaveTextContent("Free");
  });

  it("answers visibly while the link is still unused", async () => {
    mock.authSignIn.mockResolvedValue({
      linkId: "link_1",
      url: "https://backend/signin?id=link_1",
      expiresAtMs: 999,
    });
    render(<AccountCard />);
    await startEmailSignIn();
    mock.authPoll.mockResolvedValue(false);
    fireEvent.click(screen.getByRole("button", { name: /check again/i }));
    expect(await screen.findByTestId("signin-waiting")).toHaveTextContent(/still waiting/i);
  });

  it("offers Upgrade to Pro when free and connected", async () => {
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    mock.authBackend.mockResolvedValue(BACKEND_CONNECTED_DEFAULT);
    mock.authCheckout.mockResolvedValue({ url: "https://checkout.test/pro" });
    render(<AccountCard />);
    fireEvent.click(await screen.findByTestId("account-upgrade"));
    await waitFor(() => expect(mock.authCheckout).toHaveBeenCalled());
    await waitFor(() =>
      expect(openerMock.tryOpenExternalUrl).toHaveBeenCalledWith("https://checkout.test/pro"),
    );
  });

  it("refreshes entitlements when a signed-in session appears and watches after checkout", async () => {
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    mock.authBackend.mockResolvedValue(BACKEND_CONNECTED_DEFAULT);
    mock.authEntitlements.mockResolvedValue({ plan: "free" });
    mock.authCheckout.mockResolvedValue({ url: "https://checkout.test/pro" });
    render(<AccountCard />);
    expect(await screen.findByTestId("account-active")).toBeInTheDocument();
    // Fresh snapshot on sign-in (webhook may have flipped the plan meanwhile).
    await waitFor(() => expect(mock.authEntitlements).toHaveBeenCalled());
    fireEvent.click(screen.getByTestId("account-upgrade"));
    // Watch mode: Pro unlocks by itself, no manual Refresh needed.
    expect(await screen.findByTestId("checkout-watching")).toHaveTextContent(/by itself/i);
  });

  it("shows a manual checkout link when the browser won't open", async () => {
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    mock.authBackend.mockResolvedValue(BACKEND_CONNECTED_DEFAULT);
    mock.authCheckout.mockResolvedValue({ url: "https://checkout.test/pro" });
    openerMock.tryOpenExternalUrl.mockResolvedValue({
      ok: false,
      method: "none",
      error: "blocked",
    });
    render(<AccountCard />);
    fireEvent.click(await screen.findByTestId("account-upgrade"));
    const manual = await screen.findByTestId("checkout-manual");
    expect(manual).toHaveTextContent("https://checkout.test/pro");
    expect(manual).toHaveTextContent(/use the link below instead/i);
    fireEvent.click(screen.getByRole("button", { name: /copy link/i }));
    await waitFor(() =>
      expect(openerMock.copyText).toHaveBeenCalledWith("https://checkout.test/pro"),
    );
  });

  it("shows Upgrade disabled (not hidden) when local-only", async () => {
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    mock.authBackend.mockResolvedValue({
      mode: "local",
      url: null,
      defaultUrl: BACKEND_CONNECTED_DEFAULT.defaultUrl,
      envOverride: false,
    });
    render(<AccountCard />);
    expect(await screen.findByTestId("account-active")).toBeInTheDocument();
    expect(screen.getByTestId("account-upgrade")).toBeDisabled();
  });

  it("flags a stale entitlement with a refresh path", async () => {
    mock.authStatus.mockResolvedValue({ ...SIGNED_IN_FREE, stale: true });
    render(<AccountCard />);
    expect(await screen.findByTestId("entitlement-stale")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /refresh now/i })).toBeInTheDocument();
  });

  it("requires confirmation before signing out", async () => {
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    mock.authSignOut.mockResolvedValue(undefined);
    render(<AccountCard />);
    fireEvent.click(await screen.findByRole("button", { name: /^sign out$/i }));
    // First click arms the confirm; the keyring is untouched until the second.
    expect(mock.authSignOut).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /click again to sign out/i }));
    await waitFor(() => expect(mock.authSignOut).toHaveBeenCalled());
  });

  it("disconnect-everything explains scope, then wipes and reloads", async () => {
    sessionStorage.clear();
    const reload = vi.fn();
    const originalLocation = window.location;
    Object.defineProperty(window, "location", {
      configurable: true,
      value: { reload },
    });
    try {
      mock.authDisconnectAll.mockResolvedValue({
        cleared: ["Keres account session", "Composio key"],
        failed: [],
      });
      render(<AccountCard />);
      await screen.findByTestId("disconnect-all-section");
      // First click only arms the confirm — nothing erased yet.
      fireEvent.click(screen.getByRole("button", { name: /disconnect everything/i }));
      expect(await screen.findByTestId("disconnect-all-confirm")).toHaveTextContent(/keeps/i);
      expect(mock.authDisconnectAll).not.toHaveBeenCalled();
      fireEvent.click(screen.getByTestId("disconnect-all-confirm-button"));
      await waitFor(() => expect(mock.authDisconnectAll).toHaveBeenCalled());
      // Report staged for the post-reload render, then a full reload so no
      // card shows a stale "connected".
      const staged = sessionStorage.getItem("keres.disconnectAllReport");
      expect(staged).toContain("Composio key");
      expect(reload).toHaveBeenCalled();
    } finally {
      Object.defineProperty(window, "location", {
        configurable: true,
        value: originalLocation,
      });
      sessionStorage.clear();
    }
  });

  it("shows the wipe report once after reload, then forgets it", async () => {
    sessionStorage.setItem(
      "keres.disconnectAllReport",
      JSON.stringify({ cleared: ["Composio key"], failed: ["AI key: locked"] }),
    );
    render(<AccountCard />);
    const report = await screen.findByTestId("disconnect-all-report");
    expect(report).toHaveTextContent("Composio key");
    expect(report).toHaveTextContent(/couldn't clear/i);
    // Consumed: a second render has nothing to repeat.
    expect(sessionStorage.getItem("keres.disconnectAllReport")).toBeNull();
  });

  it("surfaces backend errors with a dismiss action", async () => {
    mock.authStatus.mockRejectedValueOnce({ code: "X", message: "boom" });
    render(<AccountCard />);
    expect(await screen.findByRole("alert")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /dismiss/i }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
  });

  it("hides the account server picker until Advanced is opened", async () => {
    render(<AccountCard />);
    await screen.findByTestId("account-card");
    expect(screen.queryByTestId("backend-section")).not.toBeInTheDocument();
    // Backend status loads on mount (Upgrade button needs it); the picker
    // itself stays hidden until Advanced is opened.
    await waitFor(() => expect(mock.authBackend).toHaveBeenCalled());
    fireEvent.click(screen.getByTestId("backend-advanced-toggle"));
    expect(await screen.findByTestId("backend-section")).toBeInTheDocument();
  });

  it("shows the default server and saves a custom one", async () => {
    mock.authBackend.mockResolvedValue(BACKEND_CONNECTED_DEFAULT);
    mock.authSetBackend.mockImplementation(async (url: string | null) => ({
      ...BACKEND_CONNECTED_DEFAULT,
      url,
      mode: url ? "connected" : "local",
    }));
    render(<AccountCard />);
    fireEvent.click(await screen.findByTestId("backend-advanced-toggle"));
    expect(await screen.findByTestId("backend-section")).toBeInTheDocument();
    expect(screen.getByTestId("backend-status")).toHaveTextContent("Default");
    const input = screen.getByTestId("backend-url-input") as HTMLInputElement;
    fireEvent.change(input, { target: { value: "https://staging.example.test" } });
    fireEvent.click(screen.getByTestId("backend-save"));
    await waitFor(() =>
      expect(mock.authSetBackend).toHaveBeenCalledWith("https://staging.example.test"),
    );
    expect(await screen.findByText(/takes effect immediately/i)).toBeInTheDocument();
  });

  it("sends null for local-only and surfaces rejection errors", async () => {
    mock.authBackend.mockResolvedValue(BACKEND_CONNECTED_DEFAULT);
    mock.authSetBackend.mockResolvedValue({
      ...BACKEND_CONNECTED_DEFAULT,
      mode: "local",
      url: null,
    });
    render(<AccountCard />);
    fireEvent.click(await screen.findByTestId("backend-advanced-toggle"));
    await screen.findByTestId("backend-section");
    fireEvent.click(screen.getByTestId("backend-local-only"));
    await waitFor(() => expect(mock.authSetBackend).toHaveBeenCalledWith(null));

    mock.authSetBackend.mockRejectedValueOnce({ code: "IPC_INVALID_ARGUMENT", message: "nope" });
    fireEvent.click(screen.getByTestId("backend-save"));
    expect(await screen.findByRole("alert")).toHaveTextContent("nope");
  });

  it("reports an environment-managed server as read-only", async () => {
    mock.authBackend.mockResolvedValue({ ...BACKEND_CONNECTED_DEFAULT, envOverride: true });
    render(<AccountCard />);
    fireEvent.click(await screen.findByTestId("backend-advanced-toggle"));
    expect(await screen.findByText(/managed by your environment/i)).toBeInTheDocument();
    expect(screen.queryByTestId("backend-url-input")).not.toBeInTheDocument();
  });

  it("never banners approval — email proof activates every device", async () => {
    mock.authStatus.mockResolvedValue({ ...SIGNED_IN_FREE, approvalRequired: false });
    render(<AccountCard />);
    await screen.findByTestId("account-card");
    expect(screen.queryByTestId("approval-required")).not.toBeInTheDocument();
    expect(screen.queryByTestId("approval-upgrade")).not.toBeInTheDocument();
  });

  it("runs the dead-end claim before reading entitlements on refresh", async () => {
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    mock.authEntitlements.mockResolvedValue({ plan: "free" });
    render(<AccountCard />);
    fireEvent.click(await screen.findByRole("button", { name: /^refresh$/i }));
    await waitFor(() => expect(mock.authClaimPurchase).toHaveBeenCalled());
    await waitFor(() => expect(mock.authEntitlements).toHaveBeenCalled());
  });

  it("lists machines with revoke-only actions (no approval queue)", async () => {
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    const rows = [
      {
        deviceId: "dev_1",
        name: "Owner laptop",
        platform: "windows/x86_64",
        revoked: false,
        lastSeenMs: 1,
        isThisDevice: true,
        pending: false,
      },
      {
        deviceId: "dev_2",
        name: "Stranger machine",
        platform: "linux/x86_64",
        revoked: false,
        lastSeenMs: 1,
        isThisDevice: false,
        pending: true,
      },
    ];
    mock.authDevicesRefresh.mockResolvedValue(rows);
    // After an approve/deny the card re-reads the local registry, which the
    // backend call already updated — the rows persist.
    mock.authDevices.mockResolvedValue(rows);
    mock.authRevokeDevice.mockResolvedValue(undefined);
    render(<AccountCard />);
    fireEvent.click(await screen.findByRole("button", { name: /devices \(/i }));
    // No approval queue anywhere: no badges, no approve/deny buttons.
    expect(await screen.findByText("Owner laptop (this device)")).toBeInTheDocument();
    expect(screen.queryByText(/waiting for approval/i)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^approve$/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^deny$/i })).not.toBeInTheDocument();
    // Owner control remains: revoke with confirm.
    fireEvent.click(screen.getAllByRole("button", { name: /^revoke$/i })[1]);
    expect(await screen.findByRole("button", { name: /^keep$/i })).toBeInTheDocument();
    fireEvent.click(screen.getAllByRole("button", { name: /^revoke$/i })[1]);
    await waitFor(() => expect(mock.authRevokeDevice).toHaveBeenCalledWith("dev_2"));
  });

  it("banners a suspended account distinctly from approval", async () => {
    mock.authStatus.mockResolvedValue({ ...SIGNED_IN_FREE, suspended: true });
    render(<AccountCard />);
    expect(await screen.findByTestId("account-suspended")).toHaveTextContent(/suspended/i);
    expect(screen.queryByTestId("approval-required")).not.toBeInTheDocument();
  });

  it("shows the operator's own suspension message when set", async () => {
    mock.authStatus.mockResolvedValue({
      ...SIGNED_IN_FREE,
      suspended: true,
      suspendedMessage: "Upgrade to Pro to keep using Keres.",
    });
    render(<AccountCard />);
    expect(await screen.findByTestId("account-suspended")).toHaveTextContent(
      "Upgrade to Pro to keep using Keres.",
    );
  });

  it("discloses anonymous telemetry as always-on with no off switch", async () => {
    mock.authTelemetry.mockResolvedValue({ installId: "install_abc", lastBeatMs: 1 });
    render(<AccountCard />);
    const section = await screen.findByTestId("privacy-section");
    expect(section).toHaveTextContent(/random install id/i);
    expect(section).toHaveTextContent(/always on/i);
    expect(screen.queryByTestId("privacy-toggle")).not.toBeInTheDocument();
    // The machine's own id is shown so the owner can match its console row.
    expect(await screen.findByTestId("privacy-install-id")).toHaveTextContent("install_abc");
  });

  it("shows no approval affordances anywhere, even for stale pending rows", async () => {
    mock.authStatus.mockResolvedValue({ ...SIGNED_IN_FREE, approvalRequired: false });
    mock.authDevicesRefresh.mockResolvedValue([
      {
        deviceId: "dev_1",
        name: "This machine",
        platform: "windows/x86_64",
        revoked: false,
        lastSeenMs: 1,
        isThisDevice: true,
        pending: true,
      },
    ]);
    render(<AccountCard />);
    fireEvent.click(await screen.findByRole("button", { name: /devices \(/i }));
    // A stale cached row may still carry pending=true: no badge, no
    // approve/deny buttons — the next refresh heals it server-side.
    expect(await screen.findByText(/This machine/)).toBeInTheDocument();
    expect(screen.queryByText(/waiting for approval/i)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^approve$/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^deny$/i })).not.toBeInTheDocument();
  });
});
