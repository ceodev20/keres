// Keres Remote passkey and opaque-session primitives.
//
// Passkeys are user-set phrases, never passwords sent on every request. They
// are stretched with PBKDF2-SHA256 and stored only as a salt + verifier. The
// PWA receives an opaque HttpOnly cookie; no Supabase token reaches the
// browser or the database.

import type { Env } from "../types.js";

export const PASSKEY_MIN_LENGTH = 8;
export const PASSKEY_MAX_LENGTH = 128;
export const PASSKEY_ITERATIONS = 50_000;
export const SESSION_TTL_MS = 30 * 86_400_000;
export const ABSOLUTE_SESSION_TTL_MS = 90 * 86_400_000;
export const MAX_PASSKEY_FAILURES = 5;
export const PASSKEY_LOCK_MS = 15 * 60_000;

const encoder = new TextEncoder();

function bytesToBase64Url(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function base64UrlToBytes(value: string): Uint8Array {
  const padded =
    value.replace(/-/g, "+").replace(/_/g, "/") + "=".repeat((4 - (value.length % 4)) % 4);
  const binary = atob(padded);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  return bytes;
}

export function randomToken(bytes = 32): string {
  const value = new Uint8Array(bytes);
  crypto.getRandomValues(value);
  return bytesToBase64Url(value);
}

export function validPasskey(value: unknown): value is string {
  return (
    typeof value === "string" &&
    value.length >= PASSKEY_MIN_LENGTH &&
    value.length <= PASSKEY_MAX_LENGTH
  );
}

export function passkeySalt(): string {
  const salt = new Uint8Array(16);
  crypto.getRandomValues(salt);
  return bytesToBase64Url(salt);
}

export async function derivePasskey(
  passkey: string,
  saltB64: string,
  iterations = PASSKEY_ITERATIONS,
): Promise<string> {
  const key = await crypto.subtle.importKey("raw", encoder.encode(passkey), "PBKDF2", false, [
    "deriveBits",
  ]);
  const bits = await crypto.subtle.deriveBits(
    {
      name: "PBKDF2",
      salt: base64UrlToBytes(saltB64),
      iterations,
      hash: "SHA-256",
    },
    key,
    256,
  );
  return bytesToBase64Url(new Uint8Array(bits));
}

export function safeEqual(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let index = 0; index < a.length; index += 1)
    diff |= a.charCodeAt(index) ^ b.charCodeAt(index);
  return diff === 0;
}

/** HMAC when a deployment key is configured; SHA-256 is fine for 256-bit random ids. */
export async function hashSessionToken(env: Env, token: string): Promise<string> {
  if (env.PWA_SESSION_KEY) {
    const key = await crypto.subtle.importKey(
      "raw",
      encoder.encode(env.PWA_SESSION_KEY),
      { name: "HMAC", hash: "SHA-256" },
      false,
      ["sign"],
    );
    const signature = await crypto.subtle.sign("HMAC", key, encoder.encode(token));
    return bytesToBase64Url(new Uint8Array(signature));
  }
  const digest = await crypto.subtle.digest("SHA-256", encoder.encode(token));
  return bytesToBase64Url(new Uint8Array(digest));
}

export function cookieName(env: Env): string {
  return (env.PWA_ORIGIN ?? "").startsWith("https://") ? "__Host-keres_pwa" : "keres_pwa";
}

export function readPwaCookie(req: Request, env: Env): string {
  const name = cookieName(env);
  const raw = req.headers.get("cookie") ?? "";
  for (const part of raw.split(";")) {
    const [key, ...value] = part.trim().split("=");
    if (key === name) return decodeURIComponent(value.join("="));
  }
  return "";
}

export function sessionCookie(env: Env, token: string, maxAgeSeconds: number): string {
  const secure = (env.PWA_ORIGIN ?? "").startsWith("https://");
  return (
    `${cookieName(env)}=${encodeURIComponent(token)}; Path=/; HttpOnly; ` +
    `SameSite=Lax${secure ? "; Secure" : ""}; Max-Age=${Math.max(0, Math.floor(maxAgeSeconds))}`
  );
}

export function clearSessionCookie(env: Env): string {
  return sessionCookie(env, "", 0);
}

export function requestCountry(req: Request): string {
  const raw = req.headers.get("cf-ipcountry") ?? "";
  return /^[A-Za-z]{2}$/.test(raw) ? raw.toUpperCase() : "";
}

export function originAllowed(req: Request, env: Env): boolean {
  const expected = (env.PWA_ORIGIN ?? "").replace(/\/$/, "");
  if (!expected) return true;
  const origin = req.headers.get("origin") ?? "";
  const referer = req.headers.get("referer") ?? "";
  return origin === expected || referer.startsWith(`${expected}/`);
}
