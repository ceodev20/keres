import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  Engine,
  EngineDescriptor,
  EngineDiagnostics,
  EngineInstallProgress,
  EngineInstallResult,
  EngineStatus,
  EngineUpdateInfo,
  ChromiumCandidate,
} from "../types";

export function getEngineStatus(engine: Engine): Promise<EngineStatus> {
  return invoke("engine_status", { engine });
}

/** Batch discovery of every engine: installation state, capabilities, compatibility. */
export function discoverEngines(): Promise<EngineDescriptor[]> {
  return invoke("engine_discover");
}

export function discoverChromiumCandidates(): Promise<ChromiumCandidate[]> {
  return invoke("engine_chromium_candidates");
}

export function getEngineDiagnostics(engine: Engine): Promise<EngineDiagnostics> {
  return invoke("engine_diagnostics", { engine });
}

export function installEngine(engine: Engine): Promise<EngineInstallResult> {
  return invoke("engine_install", { engine });
}

export function pauseEngineInstall(engine: Engine): Promise<boolean> {
  return invoke("engine_install_pause", { engine });
}

export const ENGINE_INSTALL_PROGRESS_CHANNEL = "engine-install://progress";

export function subscribeEngineInstallProgress(
  handler: (progress: EngineInstallProgress) => void,
): Promise<() => void> {
  return listen<EngineInstallProgress>(ENGINE_INSTALL_PROGRESS_CHANNEL, (event) =>
    handler(event.payload),
  );
}

/** Checks the managed runtime against the upstream feed (Stage 17). */
export function checkEngineUpdate(engine: Engine): Promise<EngineUpdateInfo> {
  return invoke("engine_update_check", { engine });
}

/** Rolls a managed runtime back to its previous installed version (Stage 17). */
export function rollbackEngine(engine: Engine): Promise<string> {
  return invoke("engine_rollback", { engine });
}
