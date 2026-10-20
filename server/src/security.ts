// HTTP + validation boundary. Every handler returns structured ErrorBody
// codes (AUTH_*/ENTITLEMENT_*/DEVICE_*) — never raw provider detail, never
// secrets (AGENTS.md §20, §22).

import type { ErrorBody } from "./types.js";

export const FREE_PROFILE_CAP = 3;
// Free accounts cover a personal pair of machines; Pro is unlimited
// (abuse is handled by approval + anomaly signals, not a number).
export const FREE_DEVICE_CAP = 2;
export const LINK_TTL_MS = 10 * 60 * 1000;

const LINK_ID_RE = /^[A-Za-z0-9_-]{8,128}$/;
const DEVICE_ID_RE = /^[A-Za-z0-9:._-]{1,128}$/;

export function json(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data), {
    status,
    headers: { "content-type": "application/json; charset=utf-8" },
  });
}

export function fail(code: string, message: string, status: number): Response {
  const body: ErrorBody = { code, message };
  return json(body, status);
}

export function validLinkId(linkId: unknown): linkId is string {
  return typeof linkId === "string" && LINK_ID_RE.test(linkId);
}

export function validDeviceId(deviceId: unknown): deviceId is string {
  return typeof deviceId === "string" && DEVICE_ID_RE.test(deviceId);
}

export function newLinkId(): string {
  const bytes = new Uint8Array(24);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) =>
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".charAt(b % 64),
  ).join("");
}

export function bearerToken(req: Request): string | null {
  const header = req.headers.get("authorization");
  if (!header) return null;
  const [scheme, token] = header.split(" ", 2);
  if (scheme !== "Bearer" || !token) return null;
  return token;
}
