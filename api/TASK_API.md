# TASK_API.md

**Status:** Implemented (Stages 23–25)
**Stability:** Stable; additive changes only
**Channel:** Tauri IPC (`invoke`) + `task://event`

---

## 1. Scope

The task surface manages durable work: create a task that describes WHAT
should happen (goal + agent + constraints), decide WHEN it runs (manual
"run now" or an embedded schedule), and keep its attempt history, results,
and retries. Tasks never execute browser work themselves —
every attempt dispatches through the agent runtime under the referenced
agent's permission policy (ADR-024 D2/D4). The scheduler (ADR-029) only
decides when occurrences become eligible.

Task ids look like `task_<ms>_<n>`; attempt ids like `att_<ms>_<n>`. A task's
lifecycle: DRAFT → READY → QUEUED → RUNNING → COMPLETED (plus FAILED,
RETRYING, PAUSED, CANCELLING, CANCELLED). Scheduled tasks idle at SCHEDULED
between occurrences, switch off at DISABLED, and exhaust at EXPIRED
(one-time fired or window closed). Terminal tasks re-open only through
an explicit re-arm; finished scheduled occurrences return to the schedule.

### Scheduling model

One schedule per task, embedded in the definition (`schedule`, schema v2).
Kinds: `once` / `daily` / `weekly` / `monthly` / `interval` / `cron`.
The UI exposes human presets ("Every weekday at 09:00"), never cron, by
default. Every occurrence has id `{task_id}:{scheduled_utc_ms}` and creates
exactly one execution; attempts carry a `trigger` stamp (`manual` |
`scheduled` + occurrence id). Missed runs default to SKIP with opt-in
run-on-recovery (single catch-up); overlapping occurrences are skipped.

Recording tasks (`executionTarget: "recording"` + `recordingId`) replay a
captured flow LLM-free and schedule exactly like agent tasks — the primary
way to automate a human recording on a cadence. Canonical workflow tasks
(`executionTarget: "workflow"` + `workflowId`/`workflowRevision`) replay the
same way and need no agent; `recordingId` remains a compatibility alias.

---

## 2. Commands

All requests/responses use camelCase; errors serialize as `KeresErrorDto`
(category `TASK` unless noted).

| Command                      | Args                         | Returns            | Notes                                                                                  |
| ---------------------------- | ---------------------------- | ------------------ | -------------------------------------------------------------------------------------- |
| `task_create`                | `request: TaskCreateRequest` | `TaskDefinition`   | Creates a DRAFT task; registers ownership                                              |
| `task_update`                | `taskId`, `request`          | `TaskDefinition`   | Refused while queued/running/cancelling; bumps version                                 |
| `task_get`                   | `taskId`                     | `TaskDefinition`   |                                                                                        |
| `task_list`                  | —                            | `TaskDefinition[]` | Oldest first                                                                           |
| `task_delete`                | `taskId`                     | `void`             | Removes history; refused while running/cancelling                                      |
| `task_validate`              | `taskId`                     | `string[]`         | Human-readable issues; empty = valid                                                   |
| `task_activate`              | `taskId`                     | `TaskDefinition`   | DRAFT → READY without queueing: arming step for scheduled tasks                        |
| `task_run`                   | `taskId`                     | `TaskDefinition`   | "Run now": drafts activate through validation, terminal tasks re-arm first, then queue |
| `task_rearm`                 | `taskId`                     | `TaskDefinition`   | Terminal/expired → READY, history preserved                                            |
| `task_cancel`                | `taskId`                     | `TaskDefinition`   | Propagates to the live execution via the agent runtime                                 |
| `task_pause` / `task_resume` | `taskId`                     | `TaskDefinition`   | Mapped onto agent-execution pause/resume safe points                                   |
| `task_duplicate`             | `taskId`                     | `TaskDefinition`   | Fresh DRAFT copy: new id, empty history                                                |
| `task_attempts`              | `taskId`                     | `AttemptRecord[]`  | Newest first; immutable once terminal                                                  |
| `task_attempt_get`           | `taskId`, `attemptId`        | `AttemptRecord`    |                                                                                        |
| `task_deliveries`            | `taskId`                     | `DeliveryRecord[]` | Oldest first; decoupled from task status (Stage 25)                                    |
| `task_set_schedule`          | `taskId`, `schedule`         | `TaskDefinition`   | Attach/replace schedule, arm → SCHEDULED                                               |
| `task_clear_schedule`        | `taskId`                     | `TaskDefinition`   | Remove schedule → READY, history kept                                                  |
| `task_pause_schedule`        | `taskId`                     | `TaskDefinition`   | Freeze in place; scanner ignores, cursor kept                                          |
| `task_resume_schedule`       | `taskId`                     | `TaskDefinition`   | Unfreeze; next run recomputed from now                                                 |
| `task_disable_schedule`      | `taskId`                     | `TaskDefinition`   | SCHEDULED → DISABLED, definition retained                                              |
| `task_enable_schedule`       | `taskId`                     | `TaskDefinition`   | DISABLED → SCHEDULED, next run recomputed                                              |
| `task_schedule_preview`      | `schedule`, `count?`         | `number[]`         | Read-only upcoming runs (UTC ms), same engine as scanner                               |

### TaskCreateRequest

```jsonc
{
  "name": "Find headlines",            // required
  "description": "",
  "agentId": "agent_173…",             // required — the executor
  "goal": "Collect ten headlines",     // required — primary objective
  "instructions": "",                  // optional task-only rules
  "priority": "low" | "normal" | "high" | "critical",
  "outputPolicy": "save_result",
  "executionTarget": "auto" | "desktop" | "workflow" | "recording",
  "workflowId": "wf_...",              // canonical workflow (ADR-074)
  "workflowRevision": 1,
  "recordingId": "rec_…",               // required iff executionTarget = "recording"
  "constraints": { "timeoutMs": 600000, "requiredEngine": "chromium" },
  "retry": { "maxAttempts": 3, "backoffMs": 5000 },
  "dependsOn": [],                     // validated, non-gating this stage
  "delivery": { "channels": [...] },   // Stage 25; absent = Keres-only
  "watches": [{ "event": "child_added", ... }] // optional live triggers (ADR-088)
}
```

### TaskDelivery (Stage 25: external delivery via Composio)

Up to 4 channels per task. On every terminal `completed`/`failed` attempt
(cancelled/interrupted attempts never deliver), each channel renders its
static `arguments` — `{task}`, `{status}`, `{summary}` placeholders expand
inside any string value — and invokes one Composio tool on a detached worker
with bounded retries. Delivery has its own records, retries, and events; a
task is COMPLETED even when its notification FAILED (decoupling is
structural: the worker can only append `DeliveryRecord`s + `DELIVERY_FINISHED`
events, never rewrite task state).

```jsonc
{
  "channels": [
    {
      "id": "del_ops", // stable per task (idempotency key = attempt:channel)
      "toolkit": "slack", // account preflight + honest skips
      "toolSlug": "SLACK_SEND_MESSAGE",
      "connectedAccountId": "ca_…", // optional; omit for the default account
      "arguments": { "text": "{task} {status}: {summary}", "channel": "#ops" },
    },
  ],
}
```

### DeliveryRecord

```jsonc
{
  "deliveryId": "del_…",
  "taskId": "task_…",
  "attemptId": "att_…",
  "channelId": "del_ops",
  "toolSlug": "SLACK_SEND_MESSAGE",
  "status": "pending" | "delivered" | "failed" | "skipped",
  "attempts": 1,
  "idempotencyKey": "att_…:del_ops",
  "errorCode": "CONNECTOR_RATE_LIMITED",  // normalized connector code, if any
  "createdAtMs": 0, "finishedAtMs": 0
}
```

Only transport/provider failures retry (`RATE_LIMITED`, `TIMEOUT`,
`NETWORK_ERROR`, `PROVIDER_ERROR`; 3 attempts, 10s backoff). Missing config,
expired auth, invalid requests, and unknown tools record honest `skipped`
without retrying.

Unknown fields are rejected (`deny_unknown_fields`). Definitions contain no
machine-specific state by construction (no paths, ports, container ids).

### ScheduleRequest (authoring half; runtime fields are scheduler-owned)

```jsonc
{
  "kind": "daily", // once|daily|weekly|monthly|interval|cron
  "timezone": "Africa/Lagos", // IANA name, preserved verbatim
  "utcOffsetMinutes": 60, // wall-clock offset for v1 math
  "hour": 9,
  "minute": 0, // daily/weekly/monthly
  "daysOfWeek": [0, 1, 2, 3, 4], // weekly: 0 = Monday
  "dayOfMonth": 1, // monthly (short months: skip or month-end by policy)
  "intervalMs": 7200000, // interval (≥ 5 min)
  "cronExpr": "0 9 * * 1-5", // cron (advanced; same frequency floor)
  "runAtMs": 0, // once
  "startAtMs": null,
  "endAtMs": null, // optional eligibility window
  "missedPolicy": "skip", // skip | run_on_recovery
  "misfireGraceMs": 900000,
  "maxCatchUp": 1,
}
```

### AttemptRecord

```jsonc
{
  "attemptId": "att_…",
  "taskId": "task_…",
  "taskVersion": 3,                    // definition version this attempt ran
  "attemptNumber": 1,                  // 1-based within one run request
  "agentId": "agent_…",
  "agentExecutionId": "exec_…",
  "prompt": "goal + instructions snapshot",
  "trigger": { "source": "scheduled", "scheduledForMs": 0, "occurrenceId": "task_…:…" },
  "status": "running" | "completed" | "failed" | "cancelled" | "interrupted",
  "queuedAtMs": 0, "startedAtMs": 0, "finishedAtMs": 0,
  "error": { "category": "network_error", "code": null, "message": "" },
  "resultSummary": "10 of 10 headlines found"
}
```

---

## 3. Events (`task://event`)

Tagged payloads carry ids, statuses, and timestamps only — never goal text,
prompts, results, or page content.

| Event                                    | Meaning                                                                                                        |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| `CREATED` / `UPDATED` / `DELETED`        | Definition lifecycle                                                                                           |
| `VALIDATED`                              | DRAFT passed activation validation                                                                             |
| `QUEUED`                                 | Entered the local queue (`priority`)                                                                           |
| `STARTED`                                | Dispatch produced a live attempt (`attemptId`, `attemptNumber`)                                                |
| `PAUSED` / `RESUMED`                     | User pause/resume of the running attempt                                                                       |
| `CANCELLING` / `CANCELLED`               | Cancellation propagation state                                                                                 |
| `COMPLETED`                              | An attempt finished successfully                                                                               |
| `FAILED`                                 | Terminal failure after retry policy exhausted (`errorCode`)                                                    |
| `RETRYING`                               | Retry scheduled (`nextAttemptNumber`, `backoffMs`)                                                             |
| `REARMED`                                | Terminal/expired task re-opened for another run                                                                |
| `ATTEMPT_FINISHED`                       | One attempt reached terminal status                                                                            |
| `DELIVERY_FINISHED`                      | One channel reached terminal state (`deliveryId`, `channelId`, `status`, `errorCode`) — task status unaffected |
| `SCHEDULE_SET` / `SCHEDULE_CLEARED`      | Schedule attached / removed (`nextRunAtMs`)                                                                    |
| `SCHEDULE_PAUSED` / `SCHEDULE_RESUMED`   | Schedule frozen / unfrozen                                                                                     |
| `SCHEDULE_DISABLED` / `SCHEDULE_ENABLED` | Schedule switched off / on                                                                                     |
| `SCHEDULE_TRIGGERED`                     | One execution created for an occurrence (`occurrenceId`)                                                       |
| `SCHEDULE_MISSED` / `SCHEDULE_SKIPPED`   | Occurrence passed unexecuted / skipped while occupied                                                          |
| `SCHEDULE_EXPIRED`                       | Schedule exhausted                                                                                             |

Agent-level execution events stay on `agent://event`; the two vocabularies
are deliberately separate (stage23.md §33).

---

## 4. Error codes

Category `TASK`: `TASK_NOT_FOUND`, `TASK_INVALID`, `TASK_STATE_INVALID`,
`TASK_ALREADY_QUEUED`, `TASK_VALIDATION_FAILED` (message lists human-readable
issues), `TASK_CONCURRENCY_LIMIT`, `TASK_ATTEMPT_NOT_FOUND`,
`TASK_DATA_CORRUPTED`, `TASK_AGENT_UNAVAILABLE`, `TASK_RETRY_EXHAUSTED`,
`SCHEDULE_INVALID` (human-readable schedule issues),
`SCHEDULE_STATE_INVALID` (control refused for current state).
`TASK_SCHEDULE_UNSUPPORTED` is retired. Underlying causes are
preserved on attempts via the agent layer's structured failure categories —
failures are never flattened into a generic "task failed".

---

## 5. Authorization

Create/duplicate require `task.create`; edit/delete/re-arm/activate/schedule
controls require `task.update`; cancel/pause/resume and run require
`task.cancel` / `task.create` respectively (Member-role compatible set from
Stage 18). Schedule preview and all reads are unguarded. Every guarded
operation lands in the enterprise audit log with its actual outcome.

---

## 6. Live watch (ADR-088)

A task may carry one or more `watches` triggers. They may coexist with a
schedule. All watched areas currently share the same profile, page, and
optional frame; each watch requires a workflow/recording task and
`retry.maxAttempts = 1`. Each trigger carries `openMode`: `same_tab`,
`new_tab`, or `new_tab_close_after`.

Commands:

- `watch_configure(taskId, { watch })` � save or clear the trigger.
- `watch_arm(taskId)` / `watch_disarm(taskId)` � start/stop watching.
- `watch_pause(taskId)` / `watch_resume(taskId)` � mute/unmute detection.
- `watch_status(taskId)` / `watch_list()` � live status.
- `watch_history(taskId, limit)` � recent in-memory events.
- `watch_test(taskId)` � synthetic event, no workflow run.
- `watch_pick_area(profileId, pageUrl)` � point-and-click selector picker.
- `watch_release_target(taskId)` � release a prepared picker target.

Events use `watch://event`: `ARMED`, `DISARMED`, `PAUSED`, `RESUMED`,
`TRIGGERED`, `QUEUED`, `NEEDS_ATTENTION`.

A triggered workflow receives `event_type`, `event_text`, `event_match`,
`event_key`, `event_href`, `event_url`,
(`event.text`, `event.type`, `event.match`, `event.key`, `event.url`).

A step may bind its click target to the event item:

```jsonc
{
  "seq": 2,
  "kind": "click",
  "selector": "a.item[data-id=recorded]",
  "dynamic": {
    "containerSelector": "ul.feed",
    "itemSelector": null,       // null/omitted = direct children
    "keyAttribute": "href",     // or data-testid, data-id, text, ...
    "value": "{{event_key}}",   // any run-variable template
    "matchMode": "attribute",   // attribute | text | contains
    "actionSelector": null      // optional descendant of the matched item to click
  }
}
```

Replay resolves the item at run time and never persists the fresh selector.
If `actionSelector` is set, the action is resolved inside the matched item
(comment reply buttons, "open" links) instead of on the item itself.
Zero matches wait for the normal target timeout; multiple matches fail with
`DYNAMIC_TARGET_FAILED` rather than guessing.
