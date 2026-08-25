# ADR-020: Agent Execution Engine

**Status:** Accepted
**Date:** August 2026
**Stage:** 20 — Agent Execution
**Supersedes:** none (refines ADR-019 D4 "basic recovery")
**Related:** ADR-019 (agent platform integration), ADR-009/010 (session and
automation seams), `docs/agent/AGENT_RUNTIME.md`,
`docs/agent/AGENT_EXECUTION.md`

## Context

Stage 19 proved the complete agent-to-browser path with a deliberately simple
loop: snapshot → decide → act, one silent retry for provider transport
errors, status recorded only when the run ends. That is honest but not yet
_reliable autonomous execution_: there is no visibility into what a running
execution is doing, no bounded recovery beyond a single provider retry,
child timeouts can exceed the global deadline, context growth is counted in
messages rather than tokens, a crash discards all progress, and nothing caps
how many executions run at once.

Stage 20 closes those gaps without creating new architecture: the permission
engine, automation pipeline, session model, provider seam, and storage
conventions are consumed exactly as they exist.

## Decisions

### D1 — An explicit, validated execution state machine

The runtime maintains an `ExecutionPhase` per running execution
(`Initializing → Running ⇄ {WaitingForModel, ExecutingTool,
ProcessingResult, Recovering}`) plus terminal statuses on the record.
Transitions go through one total function; invalid transitions are rejected
(logged, phase retained) and the full table is pinned by an exhaustive test.
`Paused` and `WaitingForPermission` are defined now with their future
transition rules but nothing produces them until Stage 22 owns approvals —
reserved states are documented `dead_code`, never simulated. Deadline
exhaustion becomes a distinct terminal status (`timed_out`) instead of
collapsing into `limit_reached`.

### D2 — One shared retry budget; side effects never auto-retry

Model-transport failures (`PROVIDER_NETWORK_ERROR/TIMEOUT/UNAVAILABLE`) and
session interruptions share a single per-execution budget
(`maxRetries`, default 2, ceiling 10) with capped exponential backoff
(`retryDelayMs · 2^(n−1)`, max 10 s), cancellable during waits. A
session-interrupted tool call triggers one reconnect attempt
(page re-resolution inside the same session) that consumes the same budget.
Failed _browser actions_ are never retried by the engine: they are returned
to the model as observations so the agent can correct or give up — the
runtime retries infrastructure, not intentions.

### D3 — Child timeouts derive from the global deadline

Every external call receives `min(class_bound, remaining_wall_clock)`:
model calls cap at 120 s, `wait_for_load` at 15 s. Post-call overrun checks
resolve the run as `timed_out`. A child timeout can therefore delay, but
never extend, the execution boundary.

### D4 — Traces are written during the run and sanitized by construction

Each execution appends typed JSONL events (ids, kinds, phases, tool names,
statuses, durations, error codes) to
`<data>/agents/<id>/executions/<exec>.trace.jsonl` as they happen. A crash
leaves a partial trace — partial truth, never a fabricated result — while
final records still persist only on completion (ADR-019). Traces are capped
(20 newest per agent), read tolerantly (torn lines skipped and counted), and
carry no prompts, snapshots, page content, or credentials; the type system
has no field for them.

### D5 — Concurrency is capped internally

`MAX_CONCURRENT_EXECUTIONS = 3`, an internal constant like the Stage 15
resource limits (not user configuration). Exceeding it returns a structured
busy error; one-execution-per-agent and profile locking stay authoritative
underneath.

### D6 — Boundaries remain clean

Approvals, ASK decisions, pause/resume, emergency stop → Stage 22. Memory
and semantic compression → Stage 21 (this stage ships token-budget trimming
with the existing summary marker only). Tasks/scheduler/output/connectors →
Stages 23–27. No config-schema change; no new dependencies; events keep the
identifiers-and-statuses-only contract.

## Consequences

- The loop's orchestration core is extracted behind a narrow I/O trait so
  the full reliability behavior is hermetically testable; production wires
  the same core to real managers (behavior-preserving refactor).
- `metrics_snapshot` gains an `agents` counter family (counts and token
  sums only).
- Old v1 definitions parse unchanged via serde defaults on the two new
  limit fields; old records parse unchanged because `timed_out` is additive.
