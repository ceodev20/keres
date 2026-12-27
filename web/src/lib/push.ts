import { api } from "./api";

let reloadForUpdate = false;
let updateCheckTimer = 0;

function activateWaitingWorker(registration: ServiceWorkerRegistration) {
  if (registration.waiting) {
    registration.waiting.postMessage({ type: "SKIP_WAITING" });
  }
}

function reloadWhenIdleForUpdate() {
  if (reloadForUpdate) return;
  // Never interrupt a live cloud browser/Quit save. Its successful Quit does
  // a full navigation to /mobile/cloud, which naturally loads the new bundle.
  if (localStorage.getItem("keres.cloud.remote.session")) return;
  reloadForUpdate = true;
  window.location.reload();
}

export async function registerServiceWorker(): Promise<ServiceWorkerRegistration | null> {
  if (!("serviceWorker" in navigator)) return null;
  if (!window.location.pathname.startsWith("/mobile")) return null;
  const hadController = Boolean(navigator.serviceWorker.controller);
  try {
    navigator.serviceWorker.addEventListener("controllerchange", () => {
      // The first install claims the page too; only reload when replacing a
      // previously active worker so an installed PWA never runs stale JS.
      if (hadController) reloadWhenIdleForUpdate();
    });
    const registration = await navigator.serviceWorker.register("/mobile/sw.js", {
      scope: "/mobile/",
      updateViaCache: "none",
    });
    activateWaitingWorker(registration);
    registration.addEventListener("updatefound", () => {
      const installing = registration.installing;
      if (!installing) return;
      installing.addEventListener("statechange", () => {
        if (installing.state === "installed" && navigator.serviceWorker.controller) {
          activateWaitingWorker(registration);
        }
      });
    });
    const checkForUpdate = () => {
      void registration.update().catch(() => undefined);
      activateWaitingWorker(registration);
    };
    const onVisible = () => {
      if (document.visibilityState === "visible") checkForUpdate();
    };
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("focus", checkForUpdate);
    window.addEventListener("online", checkForUpdate);
    window.clearInterval(updateCheckTimer);
    updateCheckTimer = window.setInterval(checkForUpdate, 60_000);
    return registration;
  } catch {
    return null;
  }
}

function keyBytes(value: string): Uint8Array {
  const padding = "=".repeat((4 - (value.length % 4)) % 4);
  const base64 = (value + padding).replace(/-/g, "+").replace(/_/g, "/");
  const raw = atob(base64);
  const bytes = new Uint8Array(raw.length);
  for (let index = 0; index < raw.length; index += 1) bytes[index] = raw.charCodeAt(index);
  return bytes;
}

export async function pushState(): Promise<"unsupported" | "off" | "on" | "denied"> {
  if (!("serviceWorker" in navigator) || !("PushManager" in window)) return "unsupported";
  if (Notification.permission === "denied") return "denied";
  const registration = await navigator.serviceWorker.ready;
  const subscription = await registration.pushManager.getSubscription();
  return subscription ? "on" : "off";
}

/**
 * Repairs the server-side registration for an existing browser subscription.
 * Session revocation clears server rows but leaves the browser subscription in
 * place, so without this the UI can say "on" while no push can be delivered.
 */
const PUSH_DISABLED_KEY = "keres.push.disabled";

export async function ensurePushRegistration(): Promise<
  "on" | "off" | "denied" | "unsupported" | "failed"
> {
  if (!("serviceWorker" in navigator) || !("PushManager" in window)) return "unsupported";
  if (Notification.permission === "denied") return "denied";
  if (localStorage.getItem(PUSH_DISABLED_KEY) === "1") return "off";
  if (Notification.permission !== "granted") return "off";
  try {
    const registration =
      (await navigator.serviceWorker.getRegistration("/mobile/")) ??
      (await navigator.serviceWorker.ready);
    if (!registration) return "failed";
    let subscription = await registration.pushManager.getSubscription();
    if (!subscription) {
      const key = await api.pushKey();
      if (!key.configured || !key.publicKey) return "failed";
      subscription = await registration.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: keyBytes(key.publicKey),
      });
    }
    await api.subscribePush(subscription.toJSON());
    return "on";
  } catch {
    return "failed";
  }
}

export async function enablePush(): Promise<"on" | "denied" | "unsupported" | "failed"> {
  if (!("serviceWorker" in navigator) || !("PushManager" in window)) return "unsupported";
  const key = await api.pushKey();
  if (!key.configured || !key.publicKey) return "failed";
  const permission = await Notification.requestPermission();
  if (permission !== "granted") return "denied";
  localStorage.removeItem(PUSH_DISABLED_KEY);
  const registration = await navigator.serviceWorker.ready;
  const existing = await registration.pushManager.getSubscription();
  if (existing) {
    await api.subscribePush(existing.toJSON());
    return "on";
  }
  const subscription = await registration.pushManager.subscribe({
    userVisibleOnly: true,
    applicationServerKey: keyBytes(key.publicKey),
  });
  await api.subscribePush(subscription.toJSON());
  return "on";
}

export async function disablePush(): Promise<void> {
  localStorage.setItem(PUSH_DISABLED_KEY, "1");
  if (!("serviceWorker" in navigator)) return;
  const registration = await navigator.serviceWorker.ready;
  const subscription = await registration.pushManager.getSubscription();
  if (!subscription) return;
  await api.unsubscribePush(subscription.endpoint).catch(() => undefined);
  await subscription.unsubscribe();
}
