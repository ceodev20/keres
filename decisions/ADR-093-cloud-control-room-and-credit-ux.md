# ADR-093: Cloud Control Room, Credit-First UX, and Runner Schema Contract

**Status:** Accepted
**Date:** December 2026
**Related:** ADR-071 (cloud copies), ADR-080 (ephemeral runs), ADR-092 (pricing v2)

## Context

Cloud task copies could sync successfully and then fail inside the runner when
the desktop task schema was newer than the deployed runner image. The runner
image and server schema expectation had drifted independently (desktop schema 5
vs server/runner schema 4). Ephemeral machine cleanup also cascade-deleted job
history, hiding failures from Cloud Activities and Remote.

At the same time, user-facing surfaces mixed credits with dollar-equivalent
cost labels, Free accounts saw paid add-on/top-up cards, and PWA plan actions
looked like plain text. Pro's included Always-On workspace was missing from
catalog data, so price cards could not consistently state what the plan
included.

## Decisions

### D1 — Runner schema is an explicit deploy contract

- `CLOUD_TASK_SCHEMA_VERSION` must match the desktop `TASK_SCHEMA_VERSION`.
- `KERES_CLOUD_RUNNER_SCHEMA` is configured per Worker environment and exposed
  in Cloud status; incompatible configured or checked-in runners are refused
  before provisioning or queueing work.
- `scripts/check-cloud-schema.mjs` is part of lint/CI and verifies the constants.
- Runner image releases are built from the same source revision; the control
  plane updates `KERES_CLOUD_IMAGE` together with the schema expectation.

### D2 — Run history survives ephemeral machine retirement

- `keres_cloud_jobs.machine_id` is nullable with `ON DELETE SET NULL`, so
  destroying an ephemeral run machine preserves its job record.
- Cloud Runs remains the durable source for failure details and Retry.

### D3 — Cloud is the control room for copies, tasks, and schedules

- One-off "Run in Cloud" keeps a reusable Cloud copy.
- Cloud Work lists Schedules and Tasks with Run now, Schedule/Edit, Remove
  schedule, and Remove from Cloud actions.
- Cloud users can create and edit schedules on Cloud copies via the shared
  schedule dialog; the desktop original stays untouched.
- "Remove schedule" keeps the Cloud task; "Remove from Cloud" removes the copy
  and its schedule.
- Run failures are mapped to plain-language actions (runner update, retry,
  unlock/login, credits, corrupted copy).

### D4 — Credits are the only usage unit; USD is only for purchases

- Usage balances, rates, network usage, and run rows use credits (or tokens for
  model usage); dollar-equivalent labels and "cost" wording are removed from
  primary user surfaces.
- Plan, add-on, and top-up prices remain USD because they are payment amounts.
- BYO provider dollar estimates appear only in Details, clearly labeled
  "your provider estimate".

### D5 — Free accounts are plan-only, gated everywhere

- Desktop and PWA Settings show only Plus/Pro upgrade cards to Free users;
  Always-On and Cloud credits cards are hidden.
- PWA Cloud, Home, Work, and Schedules show an upgrade state for Free accounts
  and do not perform cloud operations.
- Server checkout rejects `pack_10k` and `addon_always_on` for Free organizations
  with `BILLING_PLAN_REQUIRED`.

### D6 — Pro price explicitly includes one Always-On workspace

- The public catalog returns `alwaysOnIncluded`; Pro returns `1`.
- Desktop, PWA, and site pricing show "Includes 1 Always-On workspace" directly
  in the Pro price block and feature list.

## Consequences

- PWA plan actions use real button styling (including a defined `.btn.secondary`).
- Deployment order is runner image + Worker image secret, then server config.
- ADR-071's "no update button" presentation rule is superseded for Cloud-side
  schedule editing while preserving the copy-not-move ownership model.
