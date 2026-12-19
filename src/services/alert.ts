import { invoke } from "@tauri-apps/api/core";

import type { AlertStep } from "../types";

export function testAlert(request: AlertStep, taskName?: string): Promise<void> {
  return invoke("alert_test", { request, taskName: taskName ?? null });
}
