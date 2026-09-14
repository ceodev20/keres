# ADR-029: Scheduler — WHEN as an Embedded Task Schedule

**Status:** Accepted
**Date:** September 2026
**Stage:** 24
**Supersedes:** none
**Related:** ADR-024 (task system), `stages/STAGES.md` Stage 24,
`docs/agent/SCHEDULER_ARCHITECTURE.md`, `docs/agent/TASK_ARCHITECTURE.md`,
`docs/MEMORY.md` Stage 24

## Context

Stage 23 gave Keres durable tasks with exactly one trigger: explicit user
action ("Run now"). `TaskDefinition.schedule_id` was reserved and refused
until scheduling arrived. Stage 24 must answer WHEN a task runs without
becoming a second execution engine, a permission system, or a distributed
platform prematurely.

The architecture doc (`SCHEDULER_ARCHITECTURE.md`, 184 sections) describes
the full horizon: cron, event/webhook triggers, DST-aware zones, overlap
queue policies, leader election, sharding, cloud queues. Building all of
that for a local-first desktop runtime would violate stage discipline
(AGENTS.md §31–32) and the productization roadmap (MEMORY.md v2.0), which
scopes Stage 24 to scheduling on top of the existing Task System.

## Decisions

### D1 — One schedule per task, embedded in `task.json` (schema v2)

The schedule lives inside `TaskDefinition.schedule: Option<Schedule>`.
No separate `schedules/` store, no orphan schedules, atomic with the
definition, portable by construction. `TASK_SCHEMA_VERSION` moves 1 → 2;
v1 documents parse with `schedule: None`, and the never-shipped reserved
`scheduleId` key is tolerated on read, never written.

A separate schedule store becomes justifiable with multi-user sharing or
multi-schedule tasks — both later-stage concerns.

### D2 — The scheduler decides; the task system executes

`tasks/scheduler.rs` is a pure eligibility function
(`evaluate(definition, schedule, now, occupied) -> ScanOutcome`); the
`TaskManager` scan (every 5s inside the existing 200ms dispatcher tick)
applies outcomes through the SAME queue manual runs use. Dispatch, retry,
permissions, and the agent runtime are untouched. Manual `Run Now` from a
scheduled task leaves `next_run_at` intact.

### D3 — Safe defaults: SKIP missed, SKIP overlap, RUN_ONE catch-up

- Missed-run default `SKIP`; opt-in `RUN_ON_RECOVERY` re-fires once
  (`max_catch_up = 1`), never a flood, and never resurrects occurrences
  older than 7 days. `ASK_USER` waits for the notification stage.
- Overlap default `SKIP` — the only v1 policy. `QUEUE` /
  `CANCEL_PREVIOUS` / `ALLOW_CONCURRENT` are refused at validation.
- Minimum recurrence 5 minutes, enforced for interval AND cron schedules.

### D4 — Desktop idempotency without distributed machinery

Every occurrence gets `"{task_id}:{scheduled_utc_ms:013}"`. Exactly-once
per occurrence comes from: the persisted cursor (`next_run_at_ms`), the
pending-occurrence slot (rebuilt exactly after restart), and a
belt-and-braces rule that only a `SCHEDULED` task may gain an execution.
Unique DB constraints, locks, and leader election arrive with the
server/cloud stages — the occurrence identity is designed to survive that
move unchanged.

### D5 — Timezone name preserved, offset math in v1, no new dependencies

The IANA name is stored verbatim and never discarded; wall-clock arithmetic
runs at the stored fixed offset (civil-date math, zero new crates). Full
DST rule evaluation is documented as deferred to the server stage, which
reinterprets the same persisted names. Cron is a minimal in-house five-field
parser (no new crate); the default UI exposes presets only, per
"choose, don't configure".

### D6 — Lifecycle: SCHEDULED / DISABLED / EXPIRED

Finished scheduled occurrences return to `SCHEDULED` (one-time ones to
`EXPIRED`); manual tasks keep terminal states plus explicit re-arm.
`EXPIRED` re-arms to `READY` with the exhausted schedule dropped.
Schedule pause freezes the cursor; disable switches the task off while
retaining the definition. Cancel of a scheduled occurrence returns to the
schedule — only manual tasks end at `CANCELLED`.

### D7 — Permission and enterprise boundaries unchanged

Tasks still carry no permission policy (ADR-024 D4); the scheduler performs
lightweight eligibility only, and execution re-validates agent/profile at
dispatch. All schedule mutations guard as `TaskUpdate`; the RBAC matrix is
unchanged. Schedule changes are audited (`schedule.created/updated/…
/triggered/missed/skipped`) with ids only — never goals or prompts.

## Consequences

- `TASK_SCHEDULE_UNSUPPORTED` is retired as a refusal; unsupported kinds
  (event/webhook triggers, queue overlap policies) are refused
  individually with human-readable `SCHEDULE_INVALID` issues.
- Attempt records carry a `trigger` stamp (`manual` | `scheduled` +
  occurrence id); pre-24 attempts read as manual.
- One deterministic schedule engine powers scanner and UI preview; every
  timing behavior is a unit test with fixed timestamps.
- Deferred explicitly: distributed scheduler, leader election, sharding,
  event/webhook triggers, `ASK_USER` missed policy, multi-schedule tasks,
  holiday/business-hour calendars, DST rule evaluation.
