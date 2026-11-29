# ADR-067 — Keres Remote Web Push

**Status:** Accepted
**Date:** November 2026

## Decision

- Use Web Push (RFC 8291/8292) with VAPID. The Worker builds payloads with
  `@block65/webcrypto-web-push` (pure WebCrypto, Cloudflare Workers-compatible).
- Store subscriptions per account and PWA session. Endpoints must be HTTPS and
  on a known push-service host; private addresses and localhost are rejected.
- Push is best-effort. The authenticated alert feed is authoritative; failed
  delivery does not lose an alert.
- Admin broadcasts fan out to matching subscriptions. High priority messages
  also open an in-app modal on the next PWA open.
- Push payloads contain titles, short bodies, severity, and a deep link only.
  No tokens, cookies, profile data, or task outputs.
- iOS requires an installed PWA (16.4+); the UI explains this instead of
  pretending the browser tab can receive background push.

## Consequences

- Users get alerts while the PWA is closed without exposing long-lived account
  tokens to the notification payload.
- Dead subscriptions are pruned on 404/410.
- VAPID rotation is a Worker secret rotation; old subscriptions continue to
  work only with the old key until re-subscribed.
