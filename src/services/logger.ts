import { attachConsole, debug, error, info, trace, warn } from "@tauri-apps/plugin-log";

import { redact } from "../lib/redact";

function safeMessage(args: unknown[]): string {
  const parts = args.map((arg) => {
    if (typeof arg === "string") {
      return arg;
    }
    if (arg instanceof Error) {
      return arg.message;
    }
    try {
      return JSON.stringify(arg);
    } catch {
      return String(arg);
    }
  });
  return redact(parts.join(" "));
}

export function logInfo(...args: unknown[]): void {
  info(safeMessage(args));
}

export function logWarn(...args: unknown[]): void {
  warn(safeMessage(args));
}

export function logError(...args: unknown[]): void {
  error(safeMessage(args));
}

export function logDebug(...args: unknown[]): void {
  debug(safeMessage(args));
}

export function logTrace(...args: unknown[]): void {
  trace(safeMessage(args));
}

export async function initFrontendLogging(): Promise<void> {
  await attachConsole();
  logInfo("frontend logging initialized");
}
