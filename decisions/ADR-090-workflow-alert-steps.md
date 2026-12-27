# ADR-090: Workflow Alert Steps

## Status

Accepted

## Context

Task delivery only notified at the end of an attempt. Users need a checkpoint
alert at any workflow step, sent either to Keres or to a connected Composio app,
without exposing tool slugs or JSON.

## Decision

- Add `HumanStepKind::Notify` with a typed `AlertStep`.
- Reuse curated notification services and `DeliveryChannel`.
- Add a shared `AlertDispatcher`/`KeresAlertSink` used by manual replay, task
  replay, and the cloud runner.
- Keres alerts go to the PWA notification center and push when configured.
- Alert failure warns and continues by default; `stopOnFailure` is advanced opt-in.
- No alert payload, credentials, or app secrets are logged.

## Consequences

- Old recordings replay unchanged.
- Alert delivery is best-effort and never rewrites task status by default.
- Alert steps are top-level workflow steps; branch execution refuses them
  explicitly rather than silently dropping a side effect.
