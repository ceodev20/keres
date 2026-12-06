# ADR-084 — Agency Messages and Platform Announcements

**Status:** Accepted — agency messaging implemented; platform announcements planned
**Date:** November 2026
**Related:** ADR-066, ADR-067, ADR-068, ADR-079, ADR-082

## Context

Task alerts answer "what happened to my run?". They are not a channel for
agency instructions to clients or Keres platform notices. Mixing them creates
confusing UI, weak read receipts, and cross-tenant delivery risk.

## Decision

1. **Three separate channels:**
   - task alerts (system, run-scoped) — existing;
   - agency messages (agency staff → one workspace's client seats);
   - Keres announcements (operator → server-resolved audience).
2. **Agency messages are one-way.** Title, body, priority, optional https
   link, expiry, optional seat target. Clients can mark read or acknowledge;
   they cannot reply.
3. **Receipts are per seat** (`keres_message_receipts`): delivered, read,
   acknowledged. The agency sees counts, never another seat's identity beyond
   the seats it owns.
4. **Platform announcements are operator-only**, audited, rate-limited, and
   expiring. Audiences are resolved server-side: all, agencies, client seats,
   specific org, workspace, or seat. A client claim is never trusted.
5. **Do not reuse the public broadcast feed for targeted announcements.**
   `server/src/notifications.ts` remains public-by-design for status/marketing;
   targeted delivery needs an authenticated, server-filtered path.
6. **Delivery:** PWA pull is authoritative; push fan-out is batched and
   scope-aware. A client seat never receives another workspace's push.
7. **Content boundary:** no secrets, no cookies, no tenant data in platform
   announcements. Transactional billing/security notices remain a separate
   path.

## Consequences

- Clear authorship in the PWA ("From your agency" vs "From Keres").
- Message delivery cannot leak across workspaces.
- Platform-wide messaging requires operator identity and audit before it can
  ship broadly.

## Implementation

- `keres_platform_announcements` + `keres_announcement_receipts` (migration
  `0022`), memory/Supabase stores, and `server/src/announcements.ts`.
- Operator routes: `GET/POST/DELETE /v1/admin/announcements` with
  `ADMIN_API_KEY` and `x-operator-id` audit identity. Broad audiences require
  `confirmBroadAudience: true`.
- Account feed: `GET /v1/announcements` and `POST /v1/announcements/{id}/read`.
- Client seat feed: `GET /v1/client/announcements` and
  `POST /v1/client/announcements/{id}/read`.
- Audiences are resolved server-side: all, agencies, client seats, org,
  workspace, or seat. A client-supplied audience is never trusted.
- Delivery is pull-based; batched push fan-out remains.

## Remaining work

- Batched push fan-out and per-announcement delivery statistics.
- Dedicated admin composer UI.
