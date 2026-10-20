import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { KoofrCard } from "./KoofrCard";
import { resetAuthStore, useAuthStore } from "../stores/authStore";
import { resetUpgradeStore, useUpgradeStore } from "../stores/upgradeStore";
import type { AuthStatus } from "../types";

const mock = vi.hoisted(() => ({
  getKoofrStatus: vi.fn(),
  connectKoofr: vi.fn(),
  disconnectKoofr: vi.fn(),
  testKoofr: vi.fn(),
  listKoofrBackups: vi.fn(),
  backupNowToKoofr: vi.fn(),
  downloadFromKoofr: vi.fn(),
  dialogSave: vi.fn(),
  openExternalUrl: vi.fn(),
  logInfo: vi.fn(),
  logError: vi.fn(),
}));

vi.mock("../services/koofr", () => ({
  getKoofrStatus: mock.getKoofrStatus,
  connectKoofr: mock.connectKoofr,
  disconnectKoofr: mock.disconnectKoofr,
  testKoofr: mock.testKoofr,
  listKoofrBackups: mock.listKoofrBackups,
  backupNowToKoofr: mock.backupNowToKoofr,
  downloadFromKoofr: mock.downloadFromKoofr,
}));

vi.mock("../services/opener", () => ({
  openExternalUrl: mock.openExternalUrl,
}));

vi.mock("../services/logger", () => ({
  logInfo: mock.logInfo,
  logError: mock.logError,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: (...args: unknown[]) => mock.dialogSave(...args),
}));

describe("KoofrCard", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetAuthStore();
    resetUpgradeStore();
  });

  it("explains setup and connects with email plus app password", async () => {
    mock.getKoofrStatus.mockResolvedValue({ connected: false, email: null });
    mock.connectKoofr.mockResolvedValue({ connected: true, email: "user@example.com" });
    mock.listKoofrBackups.mockResolvedValue([]);
    render(<KoofrCard />);

    await waitFor(() => expect(screen.getByTestId("koofr-card")).toBeInTheDocument());
    // The explainer names the app-password flow explicitly.
    expect(screen.getByText(/app passwords/i)).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText(/koofr email/i), {
      target: { value: "user@example.com" },
    });
    fireEvent.change(screen.getByLabelText(/app password/i), { target: { value: "secret-1" } });
    fireEvent.click(screen.getByRole("button", { name: /connect koofr/i }));

    await waitFor(() =>
      expect(mock.connectKoofr).toHaveBeenCalledWith("user@example.com", "secret-1"),
    );
    await waitFor(() => expect(screen.getByText("user@example.com")).toBeInTheDocument());
  });

  it("refuses to connect with empty fields", async () => {
    mock.getKoofrStatus.mockResolvedValue({ connected: false, email: null });
    render(<KoofrCard />);
    await waitFor(() => expect(screen.getByTestId("koofr-card")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: /connect koofr/i }));
    await waitFor(() => expect(screen.getByText(/enter your koofr email/i)).toBeInTheDocument());
    expect(mock.connectKoofr).not.toHaveBeenCalled();
  });

  it("opens the upgrade moment instead of linking on Free", async () => {
    useAuthStore.setState({
      status: {
        signedIn: false,
        displayLabel: null,
        plan: "free",
        stale: false,
        deviceCount: 0,
        profileCap: 3,
        syncAvailable: false,
        cliAvailable: true,
      } as AuthStatus,
    });
    mock.getKoofrStatus.mockResolvedValue({ connected: false, email: null });
    render(<KoofrCard />);
    await waitFor(() => expect(screen.getByTestId("koofr-card")).toBeInTheDocument());
    fireEvent.change(screen.getByLabelText(/koofr email/i), {
      target: { value: "user@example.com" },
    });
    fireEvent.change(screen.getByLabelText(/app password/i), { target: { value: "secret-1" } });
    fireEvent.click(screen.getByRole("button", { name: /connect koofr/i }));
    expect(useUpgradeStore.getState().feature).toBe("Cross-device sync");
    expect(mock.connectKoofr).not.toHaveBeenCalled();
  });

  it("shows a nudge but keeps a grandfathered link working on Free", async () => {
    useAuthStore.setState({
      status: {
        signedIn: false,
        displayLabel: null,
        plan: "free",
        stale: false,
        deviceCount: 0,
        profileCap: 3,
        syncAvailable: false,
        cliAvailable: true,
      } as AuthStatus,
    });
    mock.getKoofrStatus.mockResolvedValue({ connected: true, email: "user@example.com" });
    mock.listKoofrBackups.mockResolvedValue([]);
    mock.backupNowToKoofr.mockResolvedValue({ name: "bk_2.kbackup", bytes: 2048 });
    render(<KoofrCard />);
    expect(await screen.findByTestId("koofr-grandfathered")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText(/upload password/i), { target: { value: "pw" } });
    fireEvent.click(screen.getByRole("button", { name: /back up to koofr/i }));
    await waitFor(() => expect(mock.backupNowToKoofr).toHaveBeenCalledWith(true, "pw"));
  });

  it("backs up to Koofr and lists remote files with download", async () => {
    mock.getKoofrStatus.mockResolvedValue({ connected: true, email: "user@example.com" });
    mock.listKoofrBackups.mockResolvedValue([{ name: "bk_1.kbackup", size: 1024 }]);
    mock.backupNowToKoofr.mockResolvedValue({ name: "bk_2.kbackup", bytes: 2048 });
    mock.dialogSave.mockResolvedValue("/tmp/bk_1.kbackup");
    render(<KoofrCard />);

    await waitFor(() => expect(screen.getByText("bk_1.kbackup")).toBeInTheDocument());

    fireEvent.change(screen.getByLabelText(/upload password/i), { target: { value: "pw" } });
    fireEvent.click(screen.getByRole("button", { name: /back up to koofr/i }));
    await waitFor(() => expect(mock.backupNowToKoofr).toHaveBeenCalledWith(true, "pw"));

    fireEvent.click(screen.getByRole("button", { name: /download/i }));
    await waitFor(() =>
      expect(mock.downloadFromKoofr).toHaveBeenCalledWith("bk_1.kbackup", "/tmp/bk_1.kbackup"),
    );
  });

  it("backend plan refusal opens the upgrade moment, not a dead-end error", async () => {
    // Plan unknown (status still loading): the instant pre-gate can't fire,
    // so the attempt reaches the backend, which refuses.
    useAuthStore.setState({ status: null });
    mock.getKoofrStatus.mockResolvedValue({ connected: false, email: null });
    mock.connectKoofr.mockRejectedValue({
      code: "ENTITLEMENT_REQUIRED",
      message: "Cross-device sync needs Keres Pro; sign in with a Pro account to unlock it",
    });
    render(<KoofrCard />);
    await waitFor(() => expect(screen.getByTestId("koofr-card")).toBeInTheDocument());
    fireEvent.change(screen.getByLabelText(/koofr email/i), {
      target: { value: "user@example.com" },
    });
    fireEvent.change(screen.getByLabelText(/app password/i), { target: { value: "secret-1" } });
    fireEvent.click(screen.getByRole("button", { name: /connect koofr/i }));
    await waitFor(() => expect(useUpgradeStore.getState().feature).toBe("Cross-device sync"));
    // No raw error line alongside the modal.
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});
