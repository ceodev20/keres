// Web Push delivery for Keres Remote. Kept behind a narrow interface so alerts
// and operator broadcasts share one delivery path. Push is best-effort: the
// feed remains authoritative when a push service is unavailable.

import { buildPushPayload, type PushMessage, type VapidKeys } from "@block65/webcrypto-web-push";
import type { Env } from "../types.js";
import {
  allPushSubscriptions,
  markPushDead,
  pushSubscriptions,
  type PushSubscriptionRow,
} from "./store.js";

const ALLOWED_PUSH_SUFFIXES = [
  "fcm.googleapis.com",
  "push.services.mozilla.com",
  "push.apple.com",
  "notify.windows.com",
  "notify.windows.com",
];

export function pushConfigured(env: Env): boolean {
  return Boolean(env.VAPID_PUBLIC_KEY && env.VAPID_PRIVATE_KEY && env.VAPID_SUBJECT);
}

export function validPushEndpoint(endpoint: unknown): endpoint is string {
  if (typeof endpoint !== "string" || endpoint.length < 16 || endpoint.length > 4096) return false;
  try {
    const url = new URL(endpoint);
    if (url.protocol !== "https:") return false;
    const host = url.hostname.toLowerCase();
    if (host === "localhost" || host.endsWith(".localhost")) return false;
    if (/^\d{1,3}(\.\d{1,3}){3}$/.test(host)) return false;
    return ALLOWED_PUSH_SUFFIXES.some((suffix) => host === suffix || host.endsWith(`.${suffix}`));
  } catch {
    return false;
  }
}

function vapid(env: Env): VapidKeys {
  return {
    subject: env.VAPID_SUBJECT,
    publicKey: env.VAPID_PUBLIC_KEY,
    privateKey: env.VAPID_PRIVATE_KEY,
  };
}

export interface PushTarget {
  id: string;
  endpoint: string;
  p256dh: string;
  auth: string;
}

export async function deliverPushTarget(
  env: Env,
  subscription: PushTarget,
  message: PushMessage,
  onDead: (id: string) => Promise<void>,
): Promise<"ok" | "dead" | "failed"> {
  if (!pushConfigured(env)) return "failed";
  try {
    const payload = await buildPushPayload(
      message,
      {
        endpoint: subscription.endpoint,
        expirationTime: null,
        keys: { p256dh: subscription.p256dh, auth: subscription.auth },
      },
      vapid(env),
    );
    const response = await fetch(subscription.endpoint, {
      method: payload.method,
      headers: payload.headers,
      body: payload.body,
    });
    if (response.status === 404 || response.status === 410) {
      await onDead(subscription.id);
      return "dead";
    }
    return response.ok ? "ok" : "failed";
  } catch {
    return "failed";
  }
}

async function deliver(
  env: Env,
  subscription: PushSubscriptionRow,
  message: PushMessage,
): Promise<"ok" | "dead" | "failed"> {
  return deliverPushTarget(env, subscription, message, (id) => markPushDead(env, id));
}

export async function notifyAccount(
  env: Env,
  accountId: string,
  message: PushMessage,
): Promise<{ delivered: number; failed: number }> {
  if (!pushConfigured(env)) return { delivered: 0, failed: 0 };
  const subscriptions = await pushSubscriptions(env, accountId);
  let delivered = 0;
  let failed = 0;
  for (const subscription of subscriptions.slice(0, 10)) {
    const result = await deliver(env, subscription, message);
    if (result === "ok") delivered += 1;
    else if (result === "failed") failed += 1;
  }
  return { delivered, failed };
}

/**
 * Operator broadcasts are account-scoped only when targeted. Slice filtering
 * is enforced by the authenticated feed; push fan-out must not delay an
 * admin action on thousands of entitlement reads, so it delivers to every
 * active subscription except explicitly targeted accounts that do not match.
 */
export async function notifyBroadcast(
  env: Env,
  input: {
    title: string;
    body: string;
    priority: string;
    link: string | null;
    accountIds: string[];
  },
): Promise<{ delivered: number; failed: number }> {
  if (!pushConfigured(env)) return { delivered: 0, failed: 0 };
  const subscriptions = await allPushSubscriptions(env);
  const targeted = new Set(input.accountIds ?? []);
  let delivered = 0;
  let failed = 0;
  for (const subscription of subscriptions.slice(0, 5000)) {
    if (targeted.size > 0 && !targeted.has(subscription.accountId)) continue;
    const result = await deliver(env, subscription, {
      data: {
        type: "admin",
        title: input.title,
        body: input.body,
        priority: input.priority,
        url: input.link ?? "/mobile/alerts",
      },
      options: {
        ttl: 86_400,
        urgency: input.priority === "high" ? "high" : "normal",
        topic: "keres-admin",
      },
    });
    if (result === "ok") delivered += 1;
    else if (result === "failed") failed += 1;
  }
  return { delivered, failed };
}
