import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { ConnectionError } from "./errors.js";
import { GatewayConnection } from "./wsclient.js";
import { Browser } from "./browser.js";

export interface ConnectOptions {
  /** Keres profile to drive. Explicit and required (stage12.md §10). */
  profile: string;
  /** Gateway URL, e.g. ws://127.0.0.1:9379/gateway. */
  endpoint?: string;
  /** Bearer token. Sent as the first frame; never placed in URLs. */
  token?: string;
  timeoutMs?: number;
}

interface EndpointFile {
  port?: number;
  pid?: number;
}

/**
 * Resolves the gateway URL: explicit option → `KERES_GATEWAY_ENDPOINT`
 * environment variable → `<app data>/gateway/endpoint.json` published by the
 * running Keres desktop application.
 */
export function resolveEndpoint(explicit?: string): string {
  if (explicit) return normalizeEndpoint(explicit);
  const env = process.env.KERES_GATEWAY_ENDPOINT;
  if (env) return normalizeEndpoint(env);
  try {
    const file = readFileSync(endpointFilePath(), "utf8");
    const parsed = JSON.parse(file) as EndpointFile;
    if (typeof parsed.port === "number") {
      return `ws://127.0.0.1:${parsed.port}/gateway`;
    }
  } catch {
    /* fall through */
  }
  throw new ConnectionError(
    "no gateway endpoint found; pass { endpoint } or set KERES_GATEWAY_ENDPOINT",
  );
}

function normalizeEndpoint(value: string): string {
  // Accept bare http(s) discovery-style URLs for convenience.
  if (value.startsWith("http://") || value.startsWith("https://")) {
    const parsed = new URL(value);
    return `ws://${parsed.host}/gateway`;
  }
  return value;
}

function endpointFilePath(): string {
  const identifier = "com.keres.browser";
  switch (process.platform) {
    case "win32":
      return join(
        process.env.APPDATA ?? join(homedir(), "AppData", "Roaming"),
        identifier,
        "gateway",
        "endpoint.json",
      );
    case "darwin":
      return join(
        homedir(),
        "Library",
        "Application Support",
        identifier,
        "gateway",
        "endpoint.json",
      );
    default: {
      const configHome = process.env.XDG_CONFIG_HOME ?? join(homedir(), ".config");
      return join(configHome, identifier, "gateway", "endpoint.json");
    }
  }
}

export function resolveToken(explicit?: string): string {
  const token = explicit ?? process.env.KERES_GATEWAY_TOKEN;
  if (!token) {
    throw new ConnectionError(
      "no gateway token found; pass { token } or set KERES_GATEWAY_TOKEN (reveal it in Keres Settings)",
    );
  }
  return token;
}

/**
 * Connects to the local Keres gateway and attaches to (or launches) the
 * requested profile's session. Profile selection is explicit and required;
 * desktop-user sessions are never adopted.
 *
 * ```ts
 * import { keres } from "@keres/playwright";
 * const browser = await keres.connect({ profile: "sales-profile" });
 * const page = await browser.newPage();
 * await page.goto("https://example.com");
 * await browser.close(); // disconnects; the profile stays alive in Keres
 * ```
 */
export async function connect(options: ConnectOptions): Promise<Browser> {
  if (!options.profile) {
    throw new ConnectionError("connect({ profile }) is required");
  }
  const endpoint = resolveEndpoint(options.endpoint);
  const token = resolveToken(options.token);
  const timeout = options.timeoutMs;
  const connection = await GatewayConnection.connect(endpoint, token, timeout ?? 15_000);
  try {
    const result = (await connection.request(
      "connect",
      { profileId: options.profile },
      timeout,
    )) as {
      attached: boolean;
      session: { sessionId: string; engine: string };
      pages: Array<{ pageId: string; url: string; title: string }>;
    };
    return new Browser(connection, result);
  } catch (error) {
    await connection.close().catch(() => {});
    throw error;
  }
}
