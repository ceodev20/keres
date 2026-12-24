# ADR-097 — Event triggers and inbound webhooks

**Status:** Accepted (v1 implementation)  
**Date:** December 2026

## Context

Keres supports time schedules and DOM watches. Users also want "When this happens → Do this"
automation from connected apps (Composio) and custom webhook senders. The control plane already
owns durable cloud jobs, machine wake, credits, idempotent occurrence IDs, and Composio OAuth
namespace isolation.

## Decision

1. **Trigger System is separate from Scheduler, TaskRunner, and Composio.** Public ingress and
   trigger lifecycle live in `server/src/triggers/`; execution is delegated to `CloudService`.
2. **Event triggers execute in Cloud v1.** Public ingress and Fly wake belong to the control plane.
   The task model remains runtime-agnostic and can later add desktop delivery without rewriting it.
3. **Managed Composio only for automatic app events.** The platform key never reaches clients.
   Trigger instances are created server-side under `user_id = keres-<accountId>`. One project webhook
   subscription routes all events to `/v1/webhooks/composio`, verified with HMAC-SHA256 over
   `webhook-id.webhook-timestamp.rawBody` and routed by `metadata.trigger_id` plus account/account
   validation.
4. **Custom webhooks** use unguessable capability URLs (`/v1/hooks/<token>`), store only the token
   hash, and support optional per-trigger HMAC secrets encrypted at rest with a deployment secret.
5. **Draft triggers capture samples without execution.** Activating a trigger is explicit.
6. **Event admission is idempotent.** Provider event IDs are unique; duplicate deliveries do not
   create jobs. Events are persisted before admission; job creation/wake follows the shared cloud
   billing/lifecycle path. Failed event jobs do not silently replay side effects.
7. **Variables are `{{trigger.<path>}}`.** Payloads are flattened deterministically and bounded.
   Cloud runner receives `triggerVars` at claim time and seeds recording/workflow playback.

## Consequences

- Public webhook traffic cannot directly spawn browsers; rate limits, pending caps, cooldowns,
  credits, and workspace gates apply before wake.
- Raw payloads are service-only, bounded, and excluded from logs/public job listings.
- App-event triggers require the Keres-managed Composio integration. BYO keys can use custom
  webhooks until per-project webhook registration is designed.
- Existing schedules and watches are unchanged.
