import { invoke } from "@tauri-apps/api/core";

import type {
  BackupCreateRequest,
  BackupHistoryEntry,
  BackupInspectReport,
  BackupPeek,
  BackupRestoreReport,
  BackupRestoreRequest,
  BackupUsage,
  BackupVerifyReport,
  SingleRestoreReport,
} from "../types";

export function createBackup(request: BackupCreateRequest): Promise<BackupHistoryEntry> {
  return invoke("backup_create", { request });
}

export function backupUsage(): Promise<BackupUsage> {
  return invoke("backup_usage");
}

export function peekBackup(path: string): Promise<BackupPeek> {
  return invoke("backup_peek", { path });
}

export function inspectBackup(path: string): Promise<BackupInspectReport> {
  return invoke("backup_inspect", { path });
}

export function verifyBackup(path: string): Promise<BackupVerifyReport> {
  return invoke("backup_verify", { path });
}

export function restoreBackup(request: BackupRestoreRequest): Promise<BackupRestoreReport> {
  return invoke("backup_restore", { request });
}

export function listBackupHistory(): Promise<BackupHistoryEntry[]> {
  return invoke("backup_history");
}

export function restoreProfileBackup(
  path: string,
  name: string | null,
): Promise<SingleRestoreReport> {
  return invoke("backup_restore_profile", { request: { path, name } });
}
