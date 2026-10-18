import { invoke } from "@tauri-apps/api/core";

import type {
  EnvironmentAudit,
  EnvironmentDescriptor,
  EnvironmentUpdateRequest,
  ValidationReport,
} from "../types";

export function getEnvironment(profileId: string): Promise<EnvironmentDescriptor> {
  return invoke("environment_get", { profileId });
}

export function regenerateEnvironment(profileId: string): Promise<EnvironmentDescriptor> {
  return invoke("environment_regenerate", { profileId });
}

export function updateEnvironment(
  profileId: string,
  request: EnvironmentUpdateRequest,
): Promise<EnvironmentDescriptor> {
  return invoke("environment_update", { profileId, request });
}

export function validateEnvironment(environment: unknown): Promise<ValidationReport> {
  return invoke("environment_validate", { environment });
}

export function auditEnvironment(profileId: string): Promise<EnvironmentAudit> {
  return invoke("environment_audit", { profileId });
}

export function setAppearance(
  profileId: string,
  targetOs: string,
): Promise<EnvironmentDescriptor> {
  return invoke("environment_set_appearance", { profileId, targetOs });
}

export function setDevice(profileId: string, device: string): Promise<EnvironmentDescriptor> {
  return invoke("environment_set_device", { profileId, device });
}
