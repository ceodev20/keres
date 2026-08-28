# ADR-024: Task System — Durable Work Above the Agent Runtime

**Status:** Accepted
**Date:** August 2026
**Stage:** 23
**Supersedes:** none
**Related:** ADR-019 (agent platform), ADR-020 (execution engine), ADR-022
(permissions/HITL), `stages/stage23.md`, `docs/agent/TASK_ARCHITECTURE.md`

## Context

Stages 19–22 gave Keres an agent runtime with bounded executions, memory, and
a permission engine. What is missing is the durable unit of work: a user says
WHAT should happen once and Keres keeps the definition, history, retries, and
results — independent of which process executes it. Stage 24 (scheduler) will
decide WHEN work becomes eligible; Stage 23 must own WHAT is queued.

## Decisions

### D1 — Task ≠ Attempt; both have stable identities

`TaskDefinition` (schema v1) is durable configuration: goal, instructions,
agent reference, priority, retry policy, constraints. An `AttemptRecord` is
one execution attempt with its own id (`task_…` / `att_…`), pinned task
version, exact composed prompt, status, structured failure, and result
summary. Tasks survive attempts; attempts are immutable once terminal.
Storage mirrors the agent store: `<data>/tasks/<id>/task.json` +
`attempts/att_<n>.json`, atomic writes, loud corruption errors.

### D2 — Dispatch through AgentService; no second runtime

The task manager never touches browsers. It composes the prompt
(goal + optional instructions), calls `AgentService.run(agent_id, prompt)`
through the `TaskRunner` seam, polls liveness via `list_running()`, and reads
outcomes from the SAME execution records the desktop UI uses. Cancellation,
pause/resume propagate through existing agent-runtime contracts. The agent
runtime's caps (3 executions, one per agent) remain authoritative; tasks add
only their own small cap (`MAX_RUNNING_TASKS = 2`).

### D3 — Lifecycle vocabulary: stage-doc set now

v1 implements exactly: DRAFT → READY → QUEUED → RUNNING → COMPLETED plus
FAILED, RETRYING, PAUSED, CANCELLING, CANCELLED, with an exhaustive pinned
transition table. COMPLETED/FAILED/CANCELLED re-open only via explicit RE-ARM
(→ READY) so "run again" creates fresh numbered attempts — never a direct
terminal→RUNNING edge. DISABLED/SCHEDULED/EXPIRED/WAITING_FOR_* arrive with
the Stage 24 scheduler as documented extensions.

### D4 — Tasks carry no permission policy

A task runs strictly under its referenced agent's Stage 22 approval policy.
The schema has no permission field by construction, so a task can never grant
or loosen authority, and no second evaluator exists to drift. The UI shows
the agent's effective permissions read-only at creation time.

### D5 — Queue without scheduler

The queue is the set of QUEUED tasks (rebuilt from disk on startup) ordered
by priority then FIFO. Only explicit user action ("Run now") enqueues in this
stage. Retry backoff is a timer between FAILED and QUEUED, not a scheduler.
Retryable = network/model/browser/profile-unavailable failures; permission,
policy, validation, and cancellation never retry (stage23.md §14).

### D6 — Recovery is deterministic

After restart: persisted RUNNING/PAUSED/CANCELLING tasks record their live
attempts honestly as INTERRUPTED ("Keres exited while running") and pass them
through the retry policy — never silently completed. QUEUED tasks rejoin the
rebuilt queue; RETRYING timers restart.

### D7 — Enterprise integration reuses pre-declared primitives

Tasks register in the existing ownership registry (`ResourceKind::Task`,
declared in Stage 18 for exactly this). IPC guards use the existing task
permission set (TaskCreate/TaskUpdate/TaskCancel); the RBAC matrix is NOT
changed in this stage. Reads are unguarded, matching the agent surface.

### D8 — Single automation surface

Agents and Tasks share one page ("Agents & Tasks") with two tabs: agents run
immediately, tasks add durable history/retries/rerun. No separate navigation
destination, no queue internals exposed.

## Consequences

- `-32003 APPROVAL_REQUIRED` stays reserved; MCP-side interactive approvals
  are explicitly deferred (desktop approvals already cover all executions).
- Schedule references are refused until Stage 24 (`TASK_SCHEDULE_UNSUPPORTED`
  validation issue) rather than silently stored.
- Dependencies are data-model-only: existence + cycle validated, execution
  gating deferred (no workflow engine).
- Portable definitions contain no machine-specific fields by construction;
  ExecutionTarget stores AUTO/DESKTOP only today.
