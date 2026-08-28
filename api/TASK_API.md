# TASK_API.md

**Status:** Implemented (Stage 23)
**Stability:** Stable within Stage 23; additive changes only
**Channel:** Tauri IPC (`invoke`) + `task://event`

---

## 1. Scope

The task surface manages durable work: create a task that describes WHAT
should happen (goal + agent + constraints), run it, and keep its attempt
history, results, and retries. Tasks never execute browser work themselves —
every attempt dispatches through the agent runtime under the referenced
agent's permission policy (ADR-024 D2/D4).

Task ids look like `task_<ms>_<n>`; attempt ids like `att_<ms>_<n>`. A task's
lifecycle: DRAFT → READY → QUEUED → RUNNING → COMPLETED (plus FAILED,
RETRYING, PAUSED, CANCELLING, CANCELLED). Terminal tasks re-open only through
an explicit re-arm.

Scheduling (cron/recurring) arrives in Stage 24; `schedule_id` is refused
until then.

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
| `task_run`                   | `taskId`                     | `TaskDefinition`   | "Run now": drafts activate through validation, terminal tasks re-arm first, then queue |
| `task_rearm`                 | `taskId`                     | `TaskDefinition`   | Terminal → READY, history preserved                                                    |
| `task_cancel`                | `taskId`                     | `TaskDefinition`   | Propagates to the live execution via the agent runtime                                 |
| `task_pause` / `task_resume` | `taskId`                     | `TaskDefinition`   | Mapped onto agent-execution pause/resume safe points                                   |
| `task_duplicate`             | `taskId`                     | `TaskDefinition`   | Fresh DRAFT copy: new id, empty history                                                |
| `task_attempts`              | `taskId`                     | `AttemptRecord[]`  | Newest first; immutable once terminal                                                  |
| `task_attempt_get`           | `taskId`, `attemptId`        | `AttemptRecord`    |                                                                                        |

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
  "executionTarget": "auto" | "desktop",
  "constraints": { "timeoutMs": 600000, "requiredEngine": "chromium" },
  "retry": { "maxAttempts": 3, "backoffMs": 5000 },
  "dependsOn": []                      // validated, non-gating this stage
}
```

Unknown fields are rejected (`deny_unknown_fields`). Definitions contain no
machine-specific state by construction (no paths, ports, container ids).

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

| Event                             | Meaning                                                         |
| --------------------------------- | --------------------------------------------------------------- |
| `CREATED` / `UPDATED` / `DELETED` | Definition lifecycle                                            |
| `VALIDATED`                       | DRAFT passed activation validation                              |
| `QUEUED`                          | Entered the local queue (`priority`)                            |
| `STARTED`                         | Dispatch produced a live attempt (`attemptId`, `attemptNumber`) |
| `PAUSED` / `RESUMED`              | User pause/resume of the running attempt                        |
| `CANCELLING` / `CANCELLED`        | Cancellation propagation state                                  |
| `COMPLETED`                       | An attempt finished successfully                                |
| `FAILED`                          | Terminal failure after retry policy exhausted (`errorCode`)     |
| `RETRYING`                        | Retry scheduled (`nextAttemptNumber`, `backoffMs`)              |
| `REARMED`                         | Terminal task re-opened for another run                         |
| `ATTEMPT_FINISHED`                | One attempt reached terminal status                             |

Agent-level execution events stay on `agent://event`; the two vocabularies
are deliberately separate (stage23.md §33).

---

## 4. Error codes

Category `TASK`: `TASK_NOT_FOUND`, `TASK_INVALID`, `TASK_STATE_INVALID`,
`TASK_ALREADY_QUEUED`, `TASK_VALIDATION_FAILED` (message lists human-readable
issues), `TASK_CONCURRENCY_LIMIT`, `TASK_ATTEMPT_NOT_FOUND`,
`TASK_DATA_CORRUPTED`, `TASK_SCHEDULE_UNSUPPORTED`,
`TASK_AGENT_UNAVAILABLE`, `TASK_RETRY_EXHAUSTED`. Underlying causes are
preserved on attempts via the agent layer's structured failure categories —
failures are never flattened into a generic "task failed".

---

## 5. Authorization

Create/duplicate require `task.create`; edit/delete/re-arm require
`task.update`; cancel/pause/resume and run require `task.cancel` /
`task.create` respectively (Member-role compatible set from Stage 18).
Reads are unguarded. Every guarded operation lands in the enterprise audit
log with its actual outcome.
