import { invoke } from "@tauri-apps/api/core";

import type { McpStatus, McpUpdates } from "../types";

export function getMcpStatus(): Promise<McpStatus> {
  return invoke("mcp_status");
}

export function configureMcp(updates: McpUpdates): Promise<McpStatus> {
  return invoke("mcp_configure", { updates });
}

export function rotateMcpToken(): Promise<void> {
  return invoke("mcp_rotate_token");
}

/** Explicit user action only; the token is shown for copy-paste into clients. */
export function revealMcpToken(): Promise<string> {
  return invoke("mcp_reveal_token");
}
