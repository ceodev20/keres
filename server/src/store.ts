// Pending sign-in link store. Production uses Supabase (service role);
// tests use the in-memory implementation. The store holds identifiers +
// expiry only — never tokens, never workspace data.

export interface PendingLink {
  linkId: string;
  deviceId: string;
  /** Email the magic link was sent to (null for anonymous links). */
  email: string | null;
  expiresAtMs: number;
  accountId: string | null; // set once the user approves the link
  displayLabel: string | null;
  /** Short-lived session material, placed by the callback after the user
   * proves their email. Single-use: poll consumes and deletes the link. */
  accessToken: string | null;
  refreshToken: string | null;
  accessExpiresAtMs: number;
}

export interface LinkStore {
  save(link: PendingLink): Promise<void>;
  load(linkId: string): Promise<PendingLink | null>;
  remove(linkId: string): Promise<void>;
}

export function createMemoryLinkStore(): LinkStore {
  const links = new Map<string, PendingLink>();
  return {
    async save(link: PendingLink): Promise<void> {
      links.set(link.linkId, { ...link });
    },
    async load(linkId: string): Promise<PendingLink | null> {
      const link = links.get(linkId);
      return link ? { ...link } : null;
    },
    async remove(linkId: string): Promise<void> {
      links.delete(linkId);
    },
  };
}

/// Workers KV-backed store for deployed environments. Pending links must be
/// visible from any isolate (global), so the in-memory store is tests and
/// local-dev only. Entries self-expire shortly after the link TTL.
export function createKvLinkStore(kv: KVNamespace): LinkStore {
  const key = (linkId: string) => `link:${linkId}`;
  return {
    async save(link: PendingLink): Promise<void> {
      await kv.put(key(link.linkId), JSON.stringify(link), { expirationTtl: 650 });
    },
    async load(linkId: string): Promise<PendingLink | null> {
      const raw = await kv.get(key(linkId));
      if (!raw) return null;
      try {
        return JSON.parse(raw) as PendingLink;
      } catch {
        return null;
      }
    },
    async remove(linkId: string): Promise<void> {
      await kv.delete(key(linkId));
    },
  };
}
