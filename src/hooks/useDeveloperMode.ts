import { useAppStore } from "../stores/appStore";

/**
 * Developer Mode (ADR-070): one persisted, audited disclosure flag. Default
 * false so the agency-first surface never shows MCP tokens, gateway settings,
 * protocol endpoints, or Diagnostics.
 */
export function useDeveloperMode(): boolean {
  return useAppStore((state) => state.config?.developerAccess?.developerMode ?? false);
}
