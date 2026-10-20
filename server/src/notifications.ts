// Operator broadcast notifications (Stage 31). One-to-many announcements
// the operator composes in the admin console; every app instance shows
// them behind a bell icon, high-priority ones as a dismissible modal.
// Boundary: titles + short bodies only — never workspace data, never
// credentials, never per-account targeting (broadcasts are public to all
// app instances by design).

export type BroadcastPriority = "low" | "normal" | "high";

/** One audience slice. A broadcast targets a SET of these; empty = everyone. */
export type BroadcastSlice = "anonymous" | "free" | "pro";

const SLICES: BroadcastSlice[] = ["anonymous", "free", "pro"];

/** The app's own slice, self-declared on the feed query. */
export function parseSlice(raw: unknown): BroadcastSlice | null {
  const value = typeof raw === "string" ? raw.trim().toLowerCase() : "";
  return (SLICES as string[]).includes(value) ? (value as BroadcastSlice) : null;
}

/**
 * Feed filtering: an empty target set reaches everyone; otherwise the item
 * reaches exactly its checked slices. The app self-declares its slice
 * (anonymous when signed out, its plan when signed in) — broadcasts are
 * public announcements, so a wrong claim only mis-filters, never leaks.
 */
export function visibleTo(item: Broadcast, slice: BroadcastSlice | null): boolean {
  if (item.audiences.length === 0) return true;
  if (slice === null) return true;
  return item.audiences.includes(slice);
}

export interface Broadcast {
  id: string;
  title: string;
  body: string;
  priority: BroadcastPriority;
  /** Target slices; empty = everyone. */
  audiences: BroadcastSlice[];
  /** Target accounts (warn one account about its anomaly); empty = untargeted. */
  accountIds: string[];
  /** Optional https follow-up link (docs, release notes). */
  link: string | null;
  createdAtMs: number;
  expiresAtMs: number;
}

export interface BroadcastStore {
  /** Newest first, expired entries already removed. */
  list(nowMs: number): Promise<Broadcast[]>;
  create(input: {
    title: string;
    body: string;
    priority: BroadcastPriority;
    audiences: BroadcastSlice[];
    accountIds: string[];
    link: string | null;
    ttlMs: number;
    nowMs: number;
  }): Promise<Broadcast>;
  remove(id: string): Promise<boolean>;
}

const MAX_BROADCASTS = 20;
const ID_ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";

function newBroadcastId(nowMs: number): string {
  let random = "";
  const bytes = new Uint8Array(12);
  crypto.getRandomValues(bytes);
  for (const byte of bytes) random += ID_ALPHABET[byte % ID_ALPHABET.length];
  return `bc_${nowMs.toString(36)}_${random}`;
}

function validId(id: string): boolean {
  return /^bc_[a-z0-9]{1,16}_[A-Za-z0-9_-]{12}$/.test(id);
}

export function sanitizeBroadcast(input: {
  title?: unknown;
  body?: unknown;
  priority?: unknown;
  audiences?: unknown;
  accountIds?: unknown;
  link?: unknown;
  ttlDays?: unknown;
}):
  | {
      ok: true;
      value: {
        title: string;
        body: string;
        priority: BroadcastPriority;
        audiences: BroadcastSlice[];
        accountIds: string[];
        link: string | null;
        ttlMs: number;
      };
    }
  | { ok: false; message: string } {
  const title = typeof input.title === "string" ? input.title.trim() : "";
  const body = typeof input.body === "string" ? input.body.trim() : "";
  if (!title) return { ok: false, message: "A title is required." };
  if (title.length > 120)
    return { ok: false, message: "The title must be at most 120 characters." };
  if (!body) return { ok: false, message: "A message body is required." };
  if (body.length > 1000)
    return { ok: false, message: "The body must be at most 1000 characters." };
  const priority = input.priority ?? "normal";
  if (priority !== "low" && priority !== "normal" && priority !== "high") {
    return { ok: false, message: "Priority must be low, normal, or high." };
  }
  // Checkbox set from the console: any combination of the three slices.
  // Missing/empty = everyone.
  const audiences: BroadcastSlice[] = [];
  if (Array.isArray(input.audiences)) {
    for (const entry of input.audiences) {
      const slice = parseSlice(entry);
      if (slice && !audiences.includes(slice)) audiences.push(slice);
    }
  }
  // Explicit account targeting (warn one account): comma form or array,
  // tight charset, capped — targeted items leave the public feed and
  // appear only in that account's personal feed.
  const accountIds: string[] = [];
  const rawIds = Array.isArray(input.accountIds)
    ? input.accountIds
    : typeof input.accountIds === "string"
      ? input.accountIds.split(",")
      : [];
  for (const entry of rawIds) {
    const id = typeof entry === "string" ? entry.trim() : "";
    if (/^[A-Za-z0-9:_-]{1,128}$/.test(id) && !accountIds.includes(id) && accountIds.length < 20) {
      accountIds.push(id);
    }
  }
  let link: string | null = null;
  if (typeof input.link === "string" && input.link.trim()) {
    const trimmed = input.link.trim();
    if (!trimmed.startsWith("https://") || trimmed.length > 2048) {
      return { ok: false, message: "The link must be an https URL of at most 2048 characters." };
    }
    link = trimmed;
  }
  const ttlDays = typeof input.ttlDays === "number" ? input.ttlDays : 30;
  if (!Number.isFinite(ttlDays) || ttlDays < 1 || ttlDays > 90) {
    return { ok: false, message: "Visibility must be 1–90 days." };
  }
  return {
    ok: true,
    value: {
      title,
      body,
      priority,
      audiences,
      accountIds,
      link,
      ttlMs: Math.round(ttlDays * 86_400_000),
    },
  };
}

export function createMemoryBroadcastStore(): BroadcastStore {
  // Newest first.
  const broadcasts: Broadcast[] = [];
  return {
    async list(nowMs: number): Promise<Broadcast[]> {
      const live = broadcasts.filter((item) => item.expiresAtMs > nowMs);
      if (live.length !== broadcasts.length) {
        broadcasts.length = 0;
        broadcasts.push(...live);
      }
      return live.map((item) => ({ ...item }));
    },
    async create(input): Promise<Broadcast> {
      const item: Broadcast = {
        id: newBroadcastId(input.nowMs),
        title: input.title,
        body: input.body,
        priority: input.priority,
        audiences: [...(input.audiences ?? [])],
        accountIds: [...(input.accountIds ?? [])],
        link: input.link,
        createdAtMs: input.nowMs,
        expiresAtMs: input.nowMs + input.ttlMs,
      };
      broadcasts.unshift(item);
      while (broadcasts.length > MAX_BROADCASTS) broadcasts.pop();
      return { ...item };
    },
    async remove(id: string): Promise<boolean> {
      const index = broadcasts.findIndex((item) => item.id === id);
      if (index < 0) return false;
      broadcasts.splice(index, 1);
      return true;
    },
  };
}

// Workers KV-backed store for deployed environments. Broadcasts must be
// visible from any isolate (global), so the in-memory store is tests and
// local-dev only. One index key + one key per broadcast; creates prune to
// the cap and lazily drop expired entries.
export function createKvBroadcastStore(kv: KVNamespace): BroadcastStore {
  const indexKey = "notif:index";
  const itemKey = (id: string) => `notif:${id}`;

  async function readIndex(): Promise<string[]> {
    const raw = await kv.get(indexKey);
    if (!raw) return [];
    try {
      const parsed: unknown = JSON.parse(raw);
      return Array.isArray(parsed)
        ? parsed.filter((id): id is string => typeof id === "string" && validId(id))
        : [];
    } catch {
      return [];
    }
  }

  return {
    async list(nowMs: number): Promise<Broadcast[]> {
      const ids = await readIndex();
      if (ids.length === 0) return [];
      const live: Broadcast[] = [];
      const liveIds: string[] = [];
      for (const id of ids.slice(0, MAX_BROADCASTS)) {
        const raw = await kv.get(itemKey(id));
        if (!raw) continue;
        try {
          const item = JSON.parse(raw) as Broadcast;
          if (item && item.id === id && item.expiresAtMs > nowMs) {
            live.push(item);
            liveIds.push(id);
          }
        } catch {
          // Torn entry: dropped from the index below.
        }
      }
      if (liveIds.length !== ids.length) {
        await kv.put(indexKey, JSON.stringify(liveIds));
      }
      return live;
    },
    async create(input): Promise<Broadcast> {
      const item: Broadcast = {
        id: newBroadcastId(input.nowMs),
        title: input.title,
        body: input.body,
        priority: input.priority,
        audiences: [...(input.audiences ?? [])],
        accountIds: [...(input.accountIds ?? [])],
        link: input.link,
        createdAtMs: input.nowMs,
        expiresAtMs: input.nowMs + input.ttlMs,
      };
      const ids = (await readIndex()).filter((id) => id !== item.id);
      ids.unshift(item.id);
      const kept = ids.slice(0, MAX_BROADCASTS);
      await kv.put(itemKey(item.id), JSON.stringify(item));
      await kv.put(indexKey, JSON.stringify(kept));
      return { ...item };
    },
    async remove(id: string): Promise<boolean> {
      if (!validId(id)) return false;
      const ids = await readIndex();
      if (!ids.includes(id)) return false;
      await kv.delete(itemKey(id));
      await kv.put(indexKey, JSON.stringify(ids.filter((entry) => entry !== id)));
      return true;
    },
  };
}
