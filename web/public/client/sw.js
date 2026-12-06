/* Keres client console service worker: push only, no API caching. */
const VERSION = "keres-client-v1";

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (event) => {
  event.waitUntil(self.clients.claim());
});

self.addEventListener("push", (event) => {
  let payload = {};
  try {
    payload = event.data ? event.data.json() : {};
  } catch {
    payload = { title: "Keres", body: "You have a new message." };
  }
  const title = payload.title || "Keres";
  const options = {
    body: payload.body || "Open your client workspace.",
    icon: "/mobile/icons/icon-192.png",
    badge: "/mobile/icons/icon-192.png",
    tag: payload.topic || "keres-client",
    data: { url: payload.url || "/client" },
    requireInteraction: payload.priority === "high",
  };
  event.waitUntil(self.registration.showNotification(title, options));
});

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  const url = (event.notification.data && event.notification.data.url) || "/client";
  event.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((clients) => {
      for (const client of clients) {
        if (client.url.includes("/client") && "focus" in client) return client.focus();
      }
      return self.clients.openWindow(url);
    }),
  );
});
