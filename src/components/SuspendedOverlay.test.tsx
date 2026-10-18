import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SuspendedOverlay } from "./SuspendedOverlay";
import { resetAuthStore } from "../stores/authStore";
import { resetUpgradeStore, useUpgradeStore } from "../stores/upgradeStore";

const runtimeMock = vi.hoisted(() => ({
  listRuntimes: vi.fn(),
  stopRuntime: vi.fn(),
}));

vi.mock("../services/runtime", () => runtimeMock);

const authMock = vi.hoisted(() => ({
  authStatus: vi.fn(),
  authEntitlements: vi.fn(),
  authBeatNow: vi.fn(),
  authClaimPurchase: vi.fn(),
}));

vi.mock("../services/auth", () => authMock);

const CLEAR = { signedIn: true, plan: "pro", suspended: false };
const SUSPENDED = { signedIn: false, plan: "free", suspended: true, suspendedMessage: "Go Pro." };

describe("SuspendedOverlay", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetAuthStore();
    resetUpgradeStore();
    runtimeMock.listRuntimes.mockResolvedValue([]);
    authMock.authStatus.mockResolvedValue(CLEAR);
    authMock.authEntitlements.mockResolvedValue({ plan: "free" });
    authMock.authBeatNow.mockResolvedValue(undefined);
    authMock.authClaimPurchase.mockResolvedValue({ activated: false, code: "NOT_PRO" });
  });

  it("renders nothing when the account is clear", async () => {
    render(<SuspendedOverlay />);
    await waitFor(() => expect(authMock.authStatus).toHaveBeenCalled());
    expect(screen.queryByTestId("suspended-overlay")).not.toBeInTheDocument();
    expect(runtimeMock.listRuntimes).not.toHaveBeenCalled();
  });

  it("blocks with the operator message and closes open browsers once", async () => {
    authMock.authStatus.mockResolvedValue(SUSPENDED);
    runtimeMock.listRuntimes.mockResolvedValue([
      { runtimeId: "rt_1", state: "RUNNING" },
      { runtimeId: "rt_2", state: "STOPPED" },
    ]);
    render(<SuspendedOverlay />);
    expect(await screen.findByTestId("suspended-overlay")).toBeInTheDocument();
    expect(screen.getByTestId("suspended-overlay-message")).toHaveTextContent("Go Pro.");
    await waitFor(() => expect(runtimeMock.stopRuntime).toHaveBeenCalledTimes(1));
    expect(runtimeMock.stopRuntime).toHaveBeenCalledWith("rt_1");
  });

  it("falls back to default copy without a custom message", async () => {
    authMock.authStatus.mockResolvedValue({ ...SUSPENDED, suspendedMessage: null });
    render(<SuspendedOverlay />);
    expect(await screen.findByTestId("suspended-overlay-message")).toHaveTextContent(/suspended/i);
  });

  it("offers no sign-out — suspension binds the machine, not the session", async () => {
    authMock.authStatus.mockResolvedValue(SUSPENDED);
    render(<SuspendedOverlay />);
    expect(await screen.findByTestId("suspended-overlay")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /sign out/i })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /restore access/i })).toBeInTheDocument();
  });

  it("opens the single upgrade funnel instead of a bespoke paywall", async () => {
    authMock.authStatus.mockResolvedValue(SUSPENDED);
    render(<SuspendedOverlay />);
    fireEvent.click(await screen.findByRole("button", { name: /restore access/i }));
    expect(useUpgradeStore.getState().feature).toBe("Restore access");
  });

  it("yields the screen to the upgrade funnel while it is open", async () => {
    authMock.authStatus.mockResolvedValue(SUSPENDED);
    useUpgradeStore.getState().open("Restore access");
    render(<SuspendedOverlay />);
    // Status loads, but the overlay stays out of the funnel's way.
    await waitFor(() => expect(authMock.authStatus).toHaveBeenCalled());
    expect(screen.queryByTestId("suspended-overlay")).not.toBeInTheDocument();
  });

  it("check-again pulls entitlement, forces a beat, then reloads status", async () => {
    authMock.authStatus.mockResolvedValue({ ...SUSPENDED, signedIn: true });
    render(<SuspendedOverlay />);
    fireEvent.click(await screen.findByRole("button", { name: /i've upgraded/i }));
    await waitFor(() => expect(authMock.authEntitlements).toHaveBeenCalled());
    expect(authMock.authBeatNow).toHaveBeenCalled();
    await waitFor(() => expect(authMock.authStatus).toHaveBeenCalled());
  });
});
