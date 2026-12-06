// Platform announcements (Stage 32I, ADR-084). Operator-authored, delivered
// to a server-resolved audience. Separate from public broadcasts and agency
// messages; bodies never contain tenant data or secrets.

import type { Env } from "./types.js";
import type { Membership, Workspace } from "./tenancy/model.js";

export type AnnouncementPriority = "low" | "normal" | "high";
export type AudienceKind =
  | "all"
  | "agencies"
  | "client_seats"
  | "orgs"
  | "workspaces"
  | "seats";

export interface Announcement {
  announcementId: string;
  title: string;
  body: string;
  priority: AnnouncementPriority;
  link: string | null;
  audienceKind: AudienceKind;
  audienceIds: string[];
  createdBy: string;
  createdAtMs: number;
  expiresAtMs: number;
  archivedAtMs: number;
}

export interface AnnouncementStore {
  listLive(nowMs: number): Promise<Announcement[]>;
  create(item: Announcement): Promise<void>;
  archive(announcementId: string): Promise<boolean>;
  markRead(
    announcementId: string,
    subjectType: "account" | "client_seat",
    subjectId: string,
    nowMs: number,
  ): Promise<void>;
  readsFor(
    subjectType: "account" | "client_seat",
    subjectId: string,
  ): Promise<Set<string>>;
}

const AUDIENCE_KINDS: AudienceKind[] = [
  "all",
  "agencies",
  "client_seats",
  "orgs",
  "workspaces",
  "seats",
];

export interface SanitizedAnnouncement {
  title: string;
  body: string;
  priority: AnnouncementPriority;
  link: string | null;
  audienceKind: AudienceKind;
  audienceIds: string[];
  ttlMs: number;
}

export function sanitizeAnnouncement(input: {
  title?: unknown;
  body?: unknown;
  priority?: unknown;
  link?: unknown;
  audienceKind?: unknown;
  audienceIds?: unknown;
  ttlDays?: unknown;
  confirmBroadAudience?: unknown;
}): { ok: true; value: SanitizedAnnouncement } | { ok: false; message: string; code: string } {
  const title = typeof input.title === "string" ? input.title.trim() : "";
  const body = typeof input.body === "string" ? input.body.trim() : "";
  if (!title) return { ok: false, code: "ANNOUNCEMENT_INVALID", message: "A title is required." };
  if (title.length > 120) {
    return { ok: false, code: "ANNOUNCEMENT_INVALID", message: "The title is too long." };
  }
  if (!body) return { ok: false, code: "ANNOUNCEMENT_INVALID", message: "A body is required." };
  if (body.length > 1000) {
    return { ok: false, code: "ANNOUNCEMENT_INVALID", message: "The body is too long." };
  }
  const priority: AnnouncementPriority =
    input.priority === "low" || input.priority === "high" ? input.priority : "normal";
  let link: string | null = null;
  if (typeof input.link === "string" && input.link.trim()) {
    const trimmed = input.link.trim();
    if (trimmed.length > 2048 || !/^https:\/\//i.test(trimmed)) {
      return { ok: false, code: "ANNOUNCEMENT_INVALID", message: "The link must be https." };
    }
    link = trimmed;
  }
  const audienceKind = (AUDIENCE_KINDS as string[]).includes(String(input.audienceKind))
    ? (input.audienceKind as AudienceKind)
    : "all";
  const broad = audienceKind === "all" || audienceKind === "agencies" || audienceKind === "client_seats";
  if (broad && input.confirmBroadAudience !== true) {
    return {
      ok: false,
      code: "ANNOUNCEMENT_CONFIRMATION_REQUIRED",
      message: "Confirm the broad audience before sending.",
    };
  }
  const ids: string[] = [];
  if (Array.isArray(input.audienceIds)) {
    for (const entry of input.audienceIds) {
      if (typeof entry !== "string") continue;
      const id = entry.trim();
      if (/^[A-Za-z0-9:._-]{1,128}$/.test(id) && !ids.includes(id) && ids.length < 100) {
        ids.push(id);
      }
    }
  }
  if (
    (audienceKind === "orgs" || audienceKind === "workspaces" || audienceKind === "seats") &&
    ids.length === 0
  ) {
    return {
      ok: false,
      code: "ANNOUNCEMENT_INVALID",
      message: "Choose at least one audience.",
    };
  }
  const days = Math.max(
    1,
    Math.min(
      90,
      Number.isFinite(Number(input.ttlDays)) ? Math.floor(Number(input.ttlDays)) : 30,
    ),
  );
  return {
    ok: true,
    value: {
      title,
      body,
      priority,
      link,
      audienceKind,
      audienceIds: ids,
      ttlMs: days * 86_400_000,
    },
  };
}

export function visibleToAccount(
  item: Announcement,
  memberships: Membership[],
  workspaces: Workspace[],
): boolean {
  if (item.archivedAtMs) return false;
  switch (item.audienceKind) {
    case "all":
      return true;
    case "agencies":
      return memberships.some(
        (member) =>
          member.status === "active" && (member.role === "owner" || member.role === "admin"),
      );
    case "orgs":
      return memberships.some((member) => item.audienceIds.includes(member.orgId));
    case "workspaces":
      return workspaces.some((workspace) => item.audienceIds.includes(workspace.workspaceId));
    case "client_seats":
    case "seats":
      return false;
    default:
      return false;
  }
}

export function visibleToSeat(
  item: Announcement,
  orgId: string,
  workspaceId: string,
  seatId: string,
): boolean {
  if (item.archivedAtMs) return false;
  switch (item.audienceKind) {
    case "all":
    case "client_seats":
      return true;
    case "orgs":
      return item.audienceIds.includes(orgId);
    case "workspaces":
      return item.audienceIds.includes(workspaceId);
    case "seats":
      return item.audienceIds.includes(seatId);
    case "agencies":
      return false;
    default:
      return false;
  }
}

function newAnnouncementId(nowMs: number): string {
  const bytes = new Uint8Array(10);
  crypto.getRandomValues(bytes);
  return (
    `ann_${nowMs.toString(36)}_` +
    Array.from(bytes, (byte) =>
      "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789".charAt(byte % 62),
    ).join("")
  );
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export class MemoryAnnouncementStore implements AnnouncementStore {
  private items: Announcement[] = [];
  private reads = new Map<string, Set<string>>();

  private readKey(subjectType: string, subjectId: string): string {
    return `${subjectType}/${subjectId}`;
  }

  async listLive(nowMs: number): Promise<Announcement[]> {
    return this.items
      .filter((item) => !item.archivedAtMs && item.expiresAtMs > nowMs)
      .map(clone);
  }
  async create(item: Announcement): Promise<void> {
    this.items.unshift(clone(item));
  }
  async archive(announcementId: string): Promise<boolean> {
    const item = this.items.find((entry) => entry.announcementId === announcementId);
    if (!item) return false;
    item.archivedAtMs = Date.now();
    return true;
  }
  async markRead(
    announcementId: string,
    subjectType: "account" | "client_seat",
    subjectId: string,
    _nowMs: number,
  ): Promise<void> {
    const key = this.readKey(subjectType, subjectId);
    const set = this.reads.get(key) ?? new Set<string>();
    set.add(announcementId);
    this.reads.set(key, set);
  }
  async readsFor(
    subjectType: "account" | "client_seat",
    subjectId: string,
  ): Promise<Set<string>> {
    return new Set(this.reads.get(this.readKey(subjectType, subjectId)) ?? []);
  }
}

interface AnnouncementRow {
  announcement_id: string;
  title: string;
  body: string;
  priority: string;
  link: string | null;
  audience_kind: string;
  audience_ids: unknown;
  created_by: string;
  created_at: string;
  expires_at: string;
  archived_at: string | null;
}

function base(env: Env): string {
  return `${env.SUPABASE_URL ?? ""}/rest/v1`;
}
function headers(env: Env): Record<string, string> {
  return {
    apikey: env.SUPABASE_SERVICE_ROLE_KEY ?? "",
    Authorization: `Bearer ${env.SUPABASE_SERVICE_ROLE_KEY ?? ""}`,
    "Content-Type": "application/json",
    Prefer: "return=minimal",
  };
}
function iso(ms: number): string {
  return new Date(ms).toISOString();
}
function ms(value: string | null): number {
  return value ? Date.parse(value) || 0 : 0;
}
function fromRow(row: AnnouncementRow): Announcement {
  return {
    announcementId: row.announcement_id,
    title: row.title,
    body: row.body,
    priority: row.priority === "low" || row.priority === "high" ? row.priority : "normal",
    link: row.link,
    audienceKind: (AUDIENCE_KINDS as string[]).includes(row.audience_kind)
      ? (row.audience_kind as AudienceKind)
      : "all",
    audienceIds: Array.isArray(row.audience_ids)
      ? row.audience_ids.filter((entry): entry is string => typeof entry === "string")
      : [],
    createdBy: row.created_by,
    createdAtMs: ms(row.created_at),
    expiresAtMs: ms(row.expires_at),
    archivedAtMs: ms(row.archived_at),
  };
}

export class SupabaseAnnouncementStore implements AnnouncementStore {
  constructor(private env: Env) {}

  private async request(path: string, init: RequestInit = {}): Promise<Response> {
    return fetch(`${base(this.env)}${path}`, {
      ...init,
      headers: { ...headers(this.env), ...(init.headers ?? {}) },
    });
  }

  async listLive(nowMs: number): Promise<Announcement[]> {
    const res = await this.request(
      `/keres_platform_announcements?archived_at=is.null&expires_at=gt.${encodeURIComponent(
        iso(nowMs),
      )}&select=*&order=created_at.desc&limit=50`,
    );
    if (!res.ok) return [];
    return ((await res.json()) as AnnouncementRow[]).map(fromRow);
  }

  async create(item: Announcement): Promise<void> {
    await this.request(`/keres_platform_announcements`, {
      method: "POST",
      body: JSON.stringify({
        announcement_id: item.announcementId,
        title: item.title,
        body: item.body,
        priority: item.priority,
        link: item.link,
        audience_kind: item.audienceKind,
        audience_ids: item.audienceIds,
        created_by: item.createdBy,
        created_at: iso(item.createdAtMs),
        expires_at: iso(item.expiresAtMs),
      }),
    });
  }

  async archive(announcementId: string): Promise<boolean> {
    const res = await this.request(
      `/keres_platform_announcements?announcement_id=eq.${encodeURIComponent(announcementId)}`,
      { method: "PATCH", body: JSON.stringify({ archived_at: iso(Date.now()) }) },
    );
    return res.ok;
  }

  async markRead(
    announcementId: string,
    subjectType: "account" | "client_seat",
    subjectId: string,
    nowMs: number,
  ): Promise<void> {
    await this.request(
      `/keres_announcement_receipts?on_conflict=announcement_id,subject_type,subject_id`,
      {
        method: "POST",
        headers: { Prefer: "resolution=merge-duplicates,return=minimal" },
        body: JSON.stringify({
          announcement_id: announcementId,
          subject_type: subjectType,
          subject_id: subjectId,
          read_at: iso(nowMs),
        }),
      },
    );
  }

  async readsFor(
    subjectType: "account" | "client_seat",
    subjectId: string,
  ): Promise<Set<string>> {
    const res = await this.request(
      `/keres_announcement_receipts?subject_type=eq.${encodeURIComponent(subjectType)}` +
        `&subject_id=eq.${encodeURIComponent(subjectId)}&select=announcement_id`,
    );
    if (!res.ok) return new Set();
    const rows = (await res.json()) as Array<{ announcement_id: string }>;
    return new Set(rows.map((row) => row.announcement_id));
  }
}

export function createAnnouncement(
  value: SanitizedAnnouncement,
  createdBy: string,
  nowMs: number,
): Announcement {
  return {
    announcementId: newAnnouncementId(nowMs),
    title: value.title,
    body: value.body,
    priority: value.priority,
    link: value.link,
    audienceKind: value.audienceKind,
    audienceIds: value.audienceIds,
    createdBy,
    createdAtMs: nowMs,
    expiresAtMs: nowMs + value.ttlMs,
    archivedAtMs: 0,
  };
}
