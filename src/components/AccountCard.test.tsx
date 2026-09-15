import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { AccountCard } from "./AccountCard";
import { resetAuthStore } from "../stores/authStore";

const mock = vi.hoisted(() => ({
  authStatus: vi.fn(),
  authSignIn: vi.fn(),
  authPoll: vi.fn(),
  authSignOut: vi.fn(),
  authDevices: vi.fn(),
  authRevokeDevice: vi.fn(),
  authEntitlements: vi.fn(),
  authRequireFeature: vi.fn(),
  authBackend: vi.fn(),
  authSetBackend: vi.fn(),
  authCheckout: vi.fn(),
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
  url: "https://keres-backend-production.keres.workers.dev",
  defaultUrl: "https://keres-backend-production.keres.workers.dev",
  envOverride: false,
};

beforeEach(() => {
  vi.clearAllMocks();
  resetAuthStore();
  mock.authStatus.mockResolvedValue(SIGNED_OUT);
  mock.authDevices.mockResolvedValue([]);
  openerMock.tryOpenExternalUrl.mockResolvedValue({ ok: true, method: "system" });
  openerMock.copyText.mockResolvedValue(true);
});

describe("AccountCard", () => {
  it("states the free tier while signed out", async () => {
    render(<AccountCard />);
    expect(await screen.findByTestId("account-card")).toBeInTheDocument();
    expect(screen.getByText(/5 profiles/i)).toBeInTheDocument();
    expect(screen.getByText(/without one/i)).toBeInTheDocument();
    expect(screen.getByText(/no password/i)).toBeInTheDocument();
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
    expect(screen.getByText(/emailed you a sign-in link/i)).toBeInTheDocument();
    await waitFor(() => expect(openerMock.tryOpenExternalUrl).toHaveBeenCalled());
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

  it("hides Upgrade when local-only", async () => {
    mock.authStatus.mockResolvedValue(SIGNED_IN_FREE);
    mock.authBackend.mockResolvedValue({
      mode: "local",
      url: null,
      defaultUrl: BACKEND_CONNECTED_DEFAULT.defaultUrl,
      envOverride: false,
    });
    render(<AccountCard />);
    expect(await screen.findByTestId("account-active")).toBeInTheDocument();
    expect(screen.queryByTestId("account-upgrade")).not.toBeInTheDocument();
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
    expect(mock.authBackend).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId("backend-advanced-toggle"));
    expect(mock.authBackend).toHaveBeenCalled();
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
    mock.authSetBackend.mockResolvedValue({ ...BACKEND_CONNECTED_DEFAULT, mode: "local", url: null });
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
});
