import { invoke } from "@tauri-apps/api/core";

import type { KoofrRemoteFile, KoofrStatus, KoofrTestReport, KoofrUploadResult } from "../types";

export function getKoofrStatus(): Promise<KoofrStatus> {
  return invoke("koofr_status");
}

export function connectKoofr(email: string, appPassword: string): Promise<KoofrStatus> {
  return invoke("koofr_connect", { request: { email, appPassword } });
}

export function disconnectKoofr(): Promise<void> {
  return invoke("koofr_disconnect");
}

export function testKoofr(): Promise<KoofrTestReport> {
  return invoke("koofr_test");
}

export function listKoofrBackups(): Promise<KoofrRemoteFile[]> {
  return invoke("koofr_list");
}

export function uploadToKoofr(path: string): Promise<KoofrUploadResult> {
  return invoke("koofr_upload", { request: { path } });
}

export function backupNowToKoofr(
  encrypt: boolean,
  password?: string | null,
): Promise<KoofrUploadResult> {
  return invoke("koofr_backup_now", { request: { encrypt, password: password ?? null } });
}

export function downloadFromKoofr(name: string, path: string): Promise<string> {
  return invoke("koofr_download", { request: { name, path } });
}
