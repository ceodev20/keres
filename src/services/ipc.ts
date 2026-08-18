import { invoke } from "@tauri-apps/api/core";

import type { AppConfig, AppInfo, ConfigUpdates, HealthStatus, PathInfo } from "../types";

export function getAppInfo(): Promise<AppInfo> {
  return invoke("app_info");
}

export function getAppHealth(): Promise<HealthStatus> {
  return invoke("app_health");
}

export function getConfig(): Promise<AppConfig> {
  return invoke("config_get");
}

export function updateConfig(updates: ConfigUpdates): Promise<AppConfig> {
  return invoke("config_update", { updates });
}

export function listPaths(): Promise<PathInfo[]> {
  return invoke("paths_list");
}
