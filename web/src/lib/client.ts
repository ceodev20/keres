// Client access API (no Keres account). Uses the same-origin HttpOnly
// `keres_client` cookie; never stores invite codes or passkeys.

export interface ClientMe {
  seatId: string;
  label: string;
  role: "viewer" | "operator";
  orgId: string;
  workspaceId: string;
  workspaceName: string;
  pausedUntilMs: number;
  capabilities: string[];
}

export interface ClientMessage {
  messageId: string;
  title: string;
  body: string;
  priority: "low" | "normal" | "high";
  link: string | null;
  createdAtMs: number;
  expiresAtMs: number;
  read: boolean;
  acknowledged: boolean;
}

export interface ClientAnnouncement {
  announcementId: string;
  title: string;
  body: string;
  priority: "low" | "normal" | "high";
  link: string | null;
  createdAtMs: number;
  expiresAtMs: number;
  read: boolean;
}

export class ClientApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

async function call<T>(path: string, options: RequestInit = {}): Promise<T> {
  const headers = new Headers(options.headers);
  if (options.body) headers.set("content-type", "application/json");
  const response = await fetch(`/api${path}`, {
    ...options,
    headers,
    credentials: "same-origin",
  });
  const text = await response.text();
  let body: unknown = null;
  try {
    body = text ? JSON.parse(text) : null;
  } catch {
    body = null;
  }
  if (!response.ok) {
    const error = body as { code?: string; message?: string } | null;
    throw new ClientApiError(
      response.status,
      error?.code ?? `HTTP_${response.status}`,
      error?.message ?? "Keres could not complete that request.",
    );
  }
  return body as T;
}

export interface ExchangedKey {
  seatId: string;
  setupToken: string;
  setupExpiresAtMs: number;
  workspaceId: string;
  orgId: string;
  role: "viewer" | "operator";
  label: string;
}

export const clientApi = {
  exchange(key: string, deviceId: string, deviceName: string) {
    return call<ExchangedKey>("/v1/client/auth/key", {
      method: "POST",
      body: JSON.stringify({ key, deviceId, deviceName }),
    });
  },
  setPasskey(seatId: string, setupToken: string, passkey: string) {
    return call<{ seatId: string; workspaceId: string; role: string }>(
      "/v1/client/seat/passkey",
      { method: "POST", body: JSON.stringify({ seatId, setupToken, passkey }) },
    );
  },
  login(seatId: string, passkey: string, deviceId: string) {
    return call<{ seatId: string; workspaceId: string; role: string }>(
      "/v1/client/auth/passkey",
      { method: "POST", body: JSON.stringify({ seatId, passkey, deviceId }) },
    );
  },
  me() {
    return call<ClientMe>("/v1/client/me");
  },
  messages() {
    return call<{ messages: ClientMessage[] }>("/v1/client/messages");
  },
  mark(messageId: string, action: "read" | "acknowledge") {
    return call<{ readAtMs: number | null; acknowledgedAtMs: number | null }>(
      `/v1/client/messages/${encodeURIComponent(messageId)}/${action}`,
      { method: "POST" },
    );
  },
  announcements() {
    return call<{ announcements: ClientAnnouncement[] }>("/v1/client/announcements");
  },
  readAnnouncement(id: string) {
    return call<{ ok: boolean }>(
      `/v1/client/announcements/${encodeURIComponent(id)}/read`,
      { method: "POST" },
    );
  },
  browserSession() {
    return call<{ sessionId: string; viewUrl: string; expiresAtMs: number }>(
      "/v1/client/browser/session",
      { method: "POST", body: JSON.stringify({}) },
    );
  },
  pushKey() {
    return call<{ publicKey: string; configured: boolean }>("/v1/client/push/public-key");
  },
  subscribePush(subscription: { endpoint: string; keys: { p256dh: string; auth: string } }) {
    return call<{ ok: boolean }>("/v1/client/push/subscribe", {
      method: "POST",
      body: JSON.stringify(subscription),
    });
  },
  unsubscribePush(endpoint: string) {
    return call<{ ok: boolean }>("/v1/client/push/subscribe", {
      method: "DELETE",
      body: JSON.stringify({ endpoint }),
    });
  },
  logout() {
    return call<{ ok: boolean }>("/v1/client/logout", { method: "POST" });
  },
};

export function clientDeviceId(): string {
  const key = "keres.client.device";
  const existing = localStorage.getItem(key);
  if (existing) return existing;
  const id = `client_${crypto.randomUUID().replace(/-/g, "").slice(0, 20)}`;
  localStorage.setItem(key, id);
  return id;
}

export function clientSeatId(): string {
  return localStorage.getItem("keres.client.seat") ?? "";
}

export function rememberClientSeat(seatId: string): void {
  if (seatId) localStorage.setItem("keres.client.seat", seatId);
}
