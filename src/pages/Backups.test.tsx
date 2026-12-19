import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { Backups } from "./Backups";

const mock = vi.hoisted(() => ({
  createBackup: vi.fn(),
  inspectBackup: vi.fn(),
  verifyBackup: vi.fn(),
  restoreBackup: vi.fn(),
  restoreProfileBackup: vi.fn(),
  listBackupHistory: vi.fn(),
  backupUsage: vi.fn(),
  listProfiles: vi.fn(),
  dialogSave: vi.fn(),
  dialogOpen: vi.fn(),
  logInfo: vi.fn(),
  logError: vi.fn(),
}));

vi.mock("../services/backup", () => ({
  createBackup: mock.createBackup,
  inspectBackup: mock.inspectBackup,
  verifyBackup: mock.verifyBackup,
  restoreBackup: mock.restoreBackup,
  restoreProfileBackup: mock.restoreProfileBackup,
  listBackupHistory: mock.listBackupHistory,
  backupUsage: mock.backupUsage,
}));

vi.mock("../services/profile", () => ({
  listProfiles: mock.listProfiles,
}));

vi.mock("../services/logger", () => ({
  logInfo: mock.logInfo,
  logError: mock.logError,
}));

vi.mock("@tauri-apps/plugin-dialog", () => ({
  save: (...args: unknown[]) => mock.dialogSave(...args),
  open: (...args: unknown[]) => mock.dialogOpen(...args),
}));

vi.mock("../stores/profileStore", () => ({
  useProfileStore: (selector: (state: { profiles: unknown[] }) => unknown) =>
    selector({ profiles: [] }),
}));

function profiles() {
  return [
    { id: "profile_a", name: "Client A" },
    { id: "profile_b", name: "Client B" },
  ];
}

function inspectReport(overrides: Record<string, unknown> = {}) {
  return {
    backupId: "bk_1",
    exportedAtMs: 1700000000000,
    appVersion: "0.1.1",
    encrypted: false,
    profiles: ["profile_a", "profile_b"],
    agents: true,
    tasks: true,
    config: true,
    enterprise: false,
    recordings: false,
    fileCount: 12,
    totalPlainBytes: 4096,
    keyringRefs: [],
    warnings: [],
    ...overrides,
  };
}

describe("Backups", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mock.listProfiles.mockResolvedValue(profiles());
    mock.listBackupHistory.mockResolvedValue([]);
    mock.backupUsage.mockResolvedValue({ created: 0, limit: 3, remaining: 3, isPro: false });
  });

  it("loads profiles and history into the create and history sections", async () => {
    render(<Backups />);
    await waitFor(() => expect(screen.getByText("Client A")).toBeInTheDocument());
    expect(screen.getByTestId("backup-create-section")).toBeInTheDocument();
    expect(screen.getByTestId("backup-restore-section")).toBeInTheDocument();
    expect(screen.getByText("No backups created yet.")).toBeInTheDocument();
  });

  it("creates a workspace backup through the save dialog", async () => {
    mock.dialogSave.mockResolvedValue("/tmp/keres-backup.kbackup");
    mock.createBackup.mockResolvedValue({
      backupId: "bk_1",
      createdAtMs: 1,
      appVersion: "0.1.1",
      encrypted: false,
      profiles: 2,
      files: 12,
      totalPlainBytes: 4096,
      archiveBytes: 100,
      archiveSha256: "abc",
      destination: "/tmp/keres-backup.kbackup",
    });
    render(<Backups />);
    await waitFor(() => expect(screen.getByText("Client A")).toBeInTheDocument());

    fireEvent.click(screen.getByRole("button", { name: /choose location & back up/i }));
    await waitFor(() =>
      expect(mock.createBackup).toHaveBeenCalledWith(
        expect.objectContaining({ outputPath: "/tmp/keres-backup.kbackup", encrypt: false }),
      ),
    );
    await waitFor(() => expect(screen.getByText(/backed up 2 profile/i)).toBeInTheDocument());
  });

  it("requires a password when encryption is on", async () => {
    render(<Backups />);
    await waitFor(() => expect(screen.getByText("Client A")).toBeInTheDocument());
    fireEvent.click(screen.getByLabelText(/encrypt with password/i));
    fireEvent.click(screen.getByRole("button", { name: /choose location & back up/i }));
    await waitFor(() => expect(screen.getByText(/set a backup password/i)).toBeInTheDocument());
    expect(mock.dialogSave).not.toHaveBeenCalled();
  });

  it("inspects a workspace backup and restores a subset", async () => {
    mock.dialogOpen.mockResolvedValue("/tmp/w.kbackup");
    mock.inspectBackup.mockResolvedValue(inspectReport());
    mock.restoreBackup.mockResolvedValue({
      restoredProfiles: ["profile_a"],
      restoredAgents: [],
      restoredTasks: [],
      restoredConfig: false,
      restoredEnterprise: false,
      skippedExisting: [],
      needsReauth: [],
    });
    render(<Backups />);
    await waitFor(() => expect(screen.getByText("Client A")).toBeInTheDocument());

    fireEvent.click(screen.getByRole("button", { name: /choose backup file/i }));
    await waitFor(() => expect(screen.getByTestId("restore-inspect")).toBeInTheDocument());

    // Untick one profile → only selector narrows to the other.
    fireEvent.click(
      within(screen.getByTestId("restore-inspect")).getByLabelText("Client B"),
    );
    fireEvent.click(screen.getByRole("button", { name: /^restore$/i }));
    await waitFor(() =>
      expect(mock.restoreBackup).toHaveBeenCalledWith(
        expect.objectContaining({
          path: "/tmp/w.kbackup",
          only: ["profile:profile_a", "agents", "tasks", "config"],
        }),
      ),
    );
    await waitFor(() => expect(screen.getByText(/restore complete/i)).toBeInTheDocument());
  });

  it("restores a single-profile backup with an optional new name", async () => {
    mock.dialogOpen.mockResolvedValue("/tmp/one.kprofile");
    mock.restoreProfileBackup.mockResolvedValue({
      profileId: "profile_a",
      profileName: "Client A Copy",
      vault: null,
    });
    render(<Backups />);
    await waitFor(() => expect(screen.getByText("Client A")).toBeInTheDocument());

    fireEvent.click(screen.getByRole("button", { name: /choose backup file/i }));
    await waitFor(() => expect(screen.getByLabelText(/restore as/i)).toBeInTheDocument());
    fireEvent.change(screen.getByLabelText(/restore as/i), { target: { value: "Client A Copy" } });
    fireEvent.click(screen.getByRole("button", { name: /^restore$/i }));
    await waitFor(() =>
      expect(mock.restoreProfileBackup).toHaveBeenCalledWith("/tmp/one.kprofile", "Client A Copy"),
    );
  });
});
