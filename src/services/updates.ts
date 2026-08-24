import { invoke } from "@tauri-apps/api/core";

import type { UpdateCheckOutcome, UpdateInstallResult, UpdatesStatus } from "../types";

export function getUpdatesStatus(): Promise<UpdatesStatus> {
  return invoke("update_status");
}

export function checkForUpdates(): Promise<UpdateCheckOutcome> {
  return invoke("update_check_now");
}

export function installUpdate(): Promise<UpdateInstallResult> {
  return invoke("update_install");
}
