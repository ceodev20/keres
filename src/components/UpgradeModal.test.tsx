import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { UpgradeModal } from "./UpgradeModal";
import { resetUpgradeStore, useUpgradeStore } from "../stores/upgradeStore";

const authMock = vi.hoisted(() => ({
  signedIn: true,
  signIn: vi.fn(),
  pollOnce: vi.fn(),
  cancelSignIn: vi.fn(),
  openPendingLink: vi.fn(),
  copyPendingLink: vi.fn(),
  pendingLink: null as { linkId: string; url: string; expiresAtMs: number } | null,
}));

vi.mock("../stores/authStore", () => ({
  useAuthStore: (selector?: (state: Record<string, unknown>) => unknown) => {
    const state = {
      status: { signedIn: authMock.signedIn },
      checkout: vi.fn(),
      openCheckoutLink: vi.fn(),
      copyCheckoutLink: vi.fn(),
      checkoutUrl: null,
      copiedLink: false,
      backend: { mode: "connected" },
      signIn: authMock.signIn,
      pollOnce: authMock.pollOnce,
      cancelSignIn: authMock.cancelSignIn,
      openPendingLink: authMock.openPendingLink,
      copyPendingLink: authMock.copyPendingLink,
      pendingLink: authMock.pendingLink,
    };
    return selector ? selector(state) : state;
  },
}));

describe("UpgradeModal", () => {
  beforeEach(() => {
    resetUpgradeStore();
    authMock.signedIn = true;
    authMock.pendingLink = null;
    vi.clearAllMocks();
  });

  it("stays hidden until a gate opens it", () => {
    render(<UpgradeModal />);
    expect(screen.queryByTestId("upgrade-modal")).not.toBeInTheDocument();
  });

  it("names the feature and the price, then closes", () => {
    render(<UpgradeModal />);
    act(() => {
      useUpgradeStore.getState().open("App integrations");
    });
    expect(screen.getByTestId("upgrade-modal")).toBeInTheDocument();
    expect(screen.getByText(/App integrations needs Keres Plus or Pro/i)).toBeInTheDocument();
    expect(screen.getByTestId("upgrade-checkout")).toHaveTextContent("$19/mo");
    fireEvent.click(screen.getByText("Not now"));
    expect(screen.queryByTestId("upgrade-modal")).not.toBeInTheDocument();
  });

  it("signed out: points at sign-in instead of a dead checkout button", () => {
    authMock.signedIn = false;
    render(<UpgradeModal />);
    act(() => {
      useUpgradeStore.getState().open("Cross-device sync");
    });
    expect(screen.getByTestId("upgrade-signin-first")).toHaveTextContent(/email/i);
    // Checkout needs an account id backend-side — offering it here would
    // fail silently, so it is hidden until they sign in.
    expect(screen.queryByTestId("upgrade-checkout")).not.toBeInTheDocument();
  });

  it("signed out: sends the sign-in link from inside the modal", async () => {
    authMock.signedIn = false;
    authMock.signIn.mockResolvedValue(true);
    render(<UpgradeModal />);
    act(() => {
      useUpgradeStore.getState().open("App integrations");
    });
    fireEvent.change(screen.getByTestId("upgrade-email-input"), {
      target: { value: "user@example.test" },
    });
    fireEvent.click(screen.getByTestId("upgrade-signin"));
    await waitFor(() => expect(authMock.signIn).toHaveBeenCalledWith("user@example.test"));
  });
});
