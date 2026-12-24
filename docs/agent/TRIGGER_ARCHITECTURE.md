# Trigger Architecture

Keres event triggers answer **when** work should happen for external events. They do not perform
browser work; the Task Runtime and Cloud execution plane do.

## Model

- `TaskTrigger` — durable trigger definition bound to one task, workspace, and provider.
  Kinds: `app_event` (Composio) and `webhook` (custom).
- `TriggerEvent` — immutable inbound occurrence with provider event ID, bounded payload,
  flattened `trigger.*` variables, status, and optional job ID.
- `CloudJob` kind `event` — queued through the same machine, credit, lease, and wake path as
  scheduled/manual runs. Runner-only `triggerVars` are sent only on claim.

Server tables (migration `0056_event_triggers.sql`):
`keres_task_triggers`, `keres_trigger_events`, and job columns `trigger_id`,
`trigger_event_id`, `trigger_vars`.

## Flow

```text
Composio / custom sender
  → POST /v1/webhooks/composio | /v1/hooks/<token>
  → signature/capability + payload bound verification
  → resolve trigger + dedupe event
  → draft: capture sample only
  → active: cooldown/pending checks → CloudService.enqueueEventJob
       → machine admission + credits + bundle + job + wake (tick recovers)
  → runner claims job with triggerVars
  → TaskManager.queue_event → playback seed_vars `{{trigger.*}}`
```

## Security rules

- Composio webhook secret is a Worker secret (`COMPOSIO_WEBHOOK_SECRET`); signatures use
  HMAC-SHA256 over `{webhook-id}.{webhook-timestamp}.{rawBody}` with a 5-minute window.
- Verify trigger ownership by stored `provider_trigger_id`, account namespace `keres-<accountId>`,
  and connected account. Never trust webhook `user_id` alone.
- Custom webhook URLs are capability tokens; only their SHA-256 hash is stored. Optional signing
  secrets use `KERES_TRIGGER_SECRET` AES-GCM encryption at rest.
- Payloads are capped (512 KB request, 32 KB stored, 120 flattened fields, depth 4).
- Event payloads never appear in logs, telemetry, public job lists, or alerts by default.

## Variable binding

`flattenPayload` produces deterministic lower-snake dotted paths:
`trigger.sender.email`, `trigger.items.0.id`, plus `trigger.event_id`, `trigger.event_type`,
`trigger.trigger_name`, `trigger.received_at`, and bounded `trigger.raw_json`.

Recorded-step playback already resolves dotted `{{name}}` placeholders. Cloud runner adds
`triggerVars` to seed variables for recording/workflow replay. Missing fields should fail
preflight rather than type literal tokens.

## Dependencies and environment

- `COMPOSIO_API_KEY` — managed trigger registration + catalog (`triggers_types`,
  `trigger_instances/{slug}/upsert`, `trigger_instances/manage/{id}`).
- `COMPOSIO_WEBHOOK_SECRET` — project webhook signing secret.
- `KERES_TRIGGER_SECRET` — optional encryption material for custom hook signing secrets.
- Configure the Composio project webhook once per environment to
  `https://<api-origin>/v1/webhooks/composio`, event `composio.trigger.message`, version V3.
  Staging and production must use separate project/secret configuration.

## Non-goals (v1)

Desktop-local event execution, multiple global Composio project subscriptions, BYO Composio
automatic webhook registration, outbound webhook delivery, and LLM auto-mapping are follow-ups.
