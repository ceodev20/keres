// Supabase Auth boundary (magic-link / OTP).
// The Worker is the only party that talks to Supabase Auth: it sends the
// OTP email, verifies the callback token, and hands the resulting session
// to the desktop through the single-use poll response. Browsers and the
// desktop never see the anon key.

import type { Env } from "./types.js";

export interface VerifiedSession {
  accessToken: string;
  refreshToken: string;
  accessExpiresAtMs: number;
  accountId: string;
  displayLabel: string;
}

function authHeaders(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_ANON_KEY ?? "",
    "Content-Type": "application/json",
  };
}

export function authConfigured(env: Env): boolean {
  return Boolean(env.SUPABASE_URL && env.SUPABASE_ANON_KEY);
}

/** Sends the Supabase magic-link email. Throws nothing — returns ok/error. */
export async function sendMagicLink(
  env: Env,
  email: string,
  redirectTo: string,
): Promise<{ ok: true } | { ok: false; code: string; message: string; status: number }> {
  if (!authConfigured(env)) {
    return {
      ok: false,
      code: "BACKEND_NOT_CONFIGURED",
      message: "Backend is not configured.",
      status: 503,
    };
  }
  let res: Response;
  try {
    res = await fetch(`${env.SUPABASE_URL}/auth/v1/otp`, {
      method: "POST",
      headers: authHeaders(env),
      body: JSON.stringify({
        email,
        create_user: true,
        gotrue_meta_security: {},
        options: { email_redirect_to: redirectTo },
      }),
    });
  } catch {
    return {
      ok: false,
      code: "AUTH_UNREACHABLE",
      message: "Could not reach the sign-in service. Try again.",
      status: 502,
    };
  }
  if (!res.ok) {
    // Supabase rejects unknown redirect hosts (allow-list) and throttled
    // addresses; surface plain language, never provider detail.
    return {
      ok: false,
      code: "AUTH_EMAIL_FAILED",
      message: "Could not send the sign-in email. Check the address and try again.",
      status: 502,
    };
  }
  return { ok: true };
}

/** Verifies a magic-link callback (token or token_hash + type from Supabase). */ export async function verifyCallbackToken(
  env: Env,
  proof: { tokenHash?: string; token?: string },
  type: string,
): Promise<{ ok: true; session: VerifiedSession } | { ok: false; message: string }> {
  if (!authConfigured(env)) {
    return { ok: false, message: "Backend is not configured." };
  }
  const payload: Record<string, string> = { type };
  if (proof.tokenHash) payload.token_hash = proof.tokenHash;
  else if (proof.token) payload.token = proof.token;
  else return { ok: false, message: "This sign-in link is invalid or expired." };
  let res: Response;
  try {
    res = await fetch(`${env.SUPABASE_URL}/auth/v1/verify`, {
      method: "POST",
      headers: authHeaders(env),
      body: JSON.stringify(payload),
    });
  } catch {
    return { ok: false, message: "Could not reach the sign-in service. Try again." };
  }
  if (!res.ok) {
    return {
      ok: false,
      message: "This sign-in link is invalid or expired. Start again from the app.",
    };
  }
  const body = (await res.json()) as {
    access_token?: string;
    refresh_token?: string;
    expires_in?: number;
    user?: { id?: string; email?: string };
  };
  if (!body.access_token || !body.refresh_token || !body.user?.id) {
    return {
      ok: false,
      message: "This sign-in link is invalid or expired. Start again from the app.",
    };
  }
  return {
    ok: true,
    session: {
      accessToken: body.access_token,
      refreshToken: body.refresh_token,
      accessExpiresAtMs: Date.now() + (body.expires_in ?? 3600) * 1000,
      accountId: body.user.id,
      displayLabel: body.user.email ?? "Keres User",
    },
  };
}

/**
 * Validates session tokens handed back by Supabase in the email-link
 * redirect fragment (#access_token=…&refresh_token=…). Fragments never reach
 * a server, so the callback page reads them in the browser and posts them
 * here; we confirm the access token with Supabase before trusting it.
 */
export async function validateSessionTokens(
  env: Env,
  proof: { accessToken?: string; refreshToken?: string },
): Promise<{ ok: true; session: VerifiedSession } | { ok: false; message: string }> {
  if (!authConfigured(env)) {
    return { ok: false, message: "Backend is not configured." };
  }
  const accessToken = proof.accessToken?.trim() ?? "";
  if (!accessToken) {
    return { ok: false, message: "This sign-in link is invalid or expired." };
  }
  let res: Response;
  try {
    res = await fetch(`${env.SUPABASE_URL}/auth/v1/user`, {
      headers: { apikey: env.SUPABASE_ANON_KEY ?? "", Authorization: `Bearer ${accessToken}` },
    });
  } catch {
    return { ok: false, message: "Could not reach the sign-in service. Try again." };
  }
  if (!res.ok) {
    return {
      ok: false,
      message: "This sign-in link is invalid or expired. Start again from the app.",
    };
  }
  const body = (await res.json()) as { id?: string; email?: string };
  if (!body.id) {
    return {
      ok: false,
      message: "This sign-in link is invalid or expired. Start again from the app.",
    };
  }
  return {
    ok: true,
    session: {
      accessToken,
      refreshToken: proof.refreshToken?.trim() ?? "",
      accessExpiresAtMs: Date.now() + 3600 * 1000,
      accountId: body.id,
      displayLabel: body.email ?? "Keres User",
    },
  };
}

const EMAIL_RE = /^[^\s@]{1,128}@[^\s@]{1,128}\.[^\s@]{2,}$/;

export function validEmail(email: unknown): email is string {
  return typeof email === "string" && EMAIL_RE.test(email.trim()) && email.length <= 256;
}

/**
 * Strict caller check (ADR-040): proves the Bearer access token belongs to
 * the account being acted on. Previously the device/entitlement endpoints
 * accepted any valid token with any account_id — any signed-in user could
 * read or approve another account's devices. Now the token's Supabase user
 * id must equal the account id, verified live with Supabase on every call.
 * These calls are infrequent (sign-in, hourly rotation, manual device
 * management), so the extra round-trip is cheap. Returns the verified user
 * id, or null when the token is invalid/unverifiable.
 */
export async function verifyCaller(env: Env, accessToken: string): Promise<string | null> {
  if (!authConfigured(env) || !accessToken) return null;
  let res: Response;
  try {
    res = await fetch(`${env.SUPABASE_URL}/auth/v1/user`, {
      headers: { apikey: env.SUPABASE_ANON_KEY ?? "", Authorization: `Bearer ${accessToken}` },
    });
  } catch {
    return null;
  }
  if (!res.ok) return null;
  const body = (await res.json()) as { id?: string };
  return typeof body.id === "string" && body.id ? body.id : null;
}
