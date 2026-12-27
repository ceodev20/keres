// Client-seat Web Push fan-out. Best-effort; the authenticated client feed is
// canonical. Subscriptions are seat-scoped, so no account identity is needed.

import type { PushMessage } from "@block65/webcrypto-web-push";
import type { Env } from "../types.js";
import { deliverPushTarget, pushConfigured } from "../pwa/push.js";
import type { ClientAccessStore } from "./store.js";

async function deliverToSeat(
  env: Env,
  store: ClientAccessStore,
  seatId: string,
  message: PushMessage,
): Promise<{ delivered: number; failed: number }> {
  const subscriptions = await store.listClientPushForSeat(seatId);
  let delivered = 0;
  let failed = 0;
  for (const subscription of subscriptions.slice(0, 5)) {
    const result = await deliverPushTarget(env, subscription, message, (id) =>
      store.markClientPushDead(id, Date.now()),
    );
    if (result === "ok") delivered += 1;
    else if (result === "failed") failed += 1;
  }
  return { delivered, failed };
}

export async function notifyClientSeats(
  env: Env,
  store: ClientAccessStore,
  seatIds: string[],
  message: PushMessage,
): Promise<{ delivered: number; failed: number }> {
  if (!pushConfigured(env)) return { delivered: 0, failed: 0 };
  let delivered = 0;
  let failed = 0;
  for (const seatId of [...new Set(seatIds)].slice(0, 500)) {
    const result = await deliverToSeat(env, store, seatId, message);
    delivered += result.delivered;
    failed += result.failed;
  }
  return { delivered, failed };
}

/** Delivers to every active client-seat subscription. */
export async function notifyAllClientSeats(
  env: Env,
  store: ClientAccessStore,
  message: PushMessage,
): Promise<{ delivered: number; failed: number }> {
  if (!pushConfigured(env)) return { delivered: 0, failed: 0 };
  const subscriptions = await store.listAllClientPush();
  let delivered = 0;
  let failed = 0;
  for (const subscription of subscriptions.slice(0, 5000)) {
    const result = await deliverPushTarget(env, subscription, message, (id) =>
      store.markClientPushDead(id, Date.now()),
    );
    if (result === "ok") delivered += 1;
    else if (result === "failed") failed += 1;
  }
  return { delivered, failed };
}

export async function revokeClientPush(
  env: Env,
  store: ClientAccessStore,
  seatId: string,
): Promise<void> {
  void env;
  await store.revokeClientPushForSeat(seatId, Date.now());
}
