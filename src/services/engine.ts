import { invoke } from "@tauri-apps/api/core";

import type {
  Engine,
  EngineDescriptor,
  EngineDiagnostics,
  EngineInstallResult,
  EngineStatus,
  EngineUpdateInfo,
} from "../types";

export function getEngineStatus(engine: Engine): Promise<EngineStatus> {
  return invoke("engine_status", { engine });
}

/** Batch discovery of every engine: installation state, capabilities, compatibility. */
export function discoverEngines(): Promise<EngineDescriptor[]> {
  return invoke("engine_discover");
}

export function getEngineDiagnostics(engine: Engine): Promise<EngineDiagnostics> {
  return invoke("engine_diagnostics", { engine });
}

export function installEngine(engine: Engine): Promise<EngineInstallResult> {
  return invoke("engine_install", { engine });
}

/** Checks the managed runtime against the upstream feed (Stage 17). */
export function checkEngineUpdate(engine: Engine): Promise<EngineUpdateInfo> {
  return invoke("engine_update_check", { engine });
}

/** Rolls a managed runtime back to its previous installed version (Stage 17). */
export function rollbackEngine(engine: Engine): Promise<string> {
  return invoke("engine_rollback", { engine });
}
