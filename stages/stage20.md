# Stage 20 — Agent Execution

**Status:** Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 20 — Agent Execution)
**Companion docs:** `docs/agent/AGENT_RUNTIME.md`, `docs/agent/AGENT_EXECUTION.md`,
`api/AGENT_API.md`, `decisions/ADR-019-agent-platform-integration.md` (prior),
`decisions/ADR-020-agent-execution-engine.md` (new), `docs/MEMORY.md`

> **Positioning guard (AGENTS.md §4):** unchanged from Stage 19. Keres is web
> browser, profile management, and automation software that exposes bounded,
> user-directed browser agents as one capability. Nothing in this stage may
> turn agents into the product's identity.

## Objective

Turn the Stage 19 proof-of-integration loop into **reliable autonomous
execution machinery**: an explicit execution state machine, bounded recovery
with a real retry policy, layered timeouts, observation levels, a context
budget, persisted execution traces, a concurrency cap, and agent metrics —
all on top of the existing seams (Automation API, Session API, Runtime API,
permission presets). No new architecture is created: no second permission
system, no memory subsystem, no task system.

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Pause/resume | **Deferred to Stage 22** (STAGES.md assigns Pause/Resume/Stop there). The state machine reserves `Paused` / `WaitingForPermission` as defined-but-unreachable states with pinned transition rules. |
| Observation levels | **Minimal + Standard** only. Visual (screenshot→model) stays a documented non-goal until vision input is deliberately added to provider adapters. |
| Traces | Backend JSONL trace per execution + `agent_execution_get` / `agent_execution_trace` IPC + minimal UI (live phase indicator, per-step drill-down in existing run panel). |
| Concurrency | Internal runtime cap (`MAX_CONCURRENT_EXECUTIONS = 3`), structured error when full. No config-schema change. |
| Compaction | Token-budget-based history trimming replaces the fixed 40-message count rule; semantic summarization/compression remains Stage 21. |

## Verified Current State (Stage 19 close)

What already exists and is reused untouched:

- Bounded observe → context → model → tools loop (`agent/runtime.rs`) with
  limits checked before every external call; tier filtering mirrors MCP.
- Provider-neutral adapter seam + OpenAI-compat/Anthropic/Gemini/Mock;
  normalized `ChatResponse`/`NormalizedToolCall`.
- Preset permissions via the shared `mcp::preset` matrix (parity-pinned);
  execution only through `AutomationManager::execute`.
- Cooperative cancellation (AtomicBool pair), cleanup on every path,
  shutdown order (mcp/gateway → agents → sessions → runtime).
- Metadata-only execution records persisted at completion; events on
  `agent://event`; `/agents` UI + wizard + run panel.

Gaps this stage closes:

1. No explicit state machine: status assigned once at exit; no phase
   visibility; no distinct `timed_out` terminal (collapses into
   `limit_reached`).
2. Recovery = exactly one retry, provider-transport errors only, no backoff,
   no session-health/reconnect path, no tool-result classification.
3. Timeout layers missing: model HTTP timeout hardcoded 120 s and can
   overrun the global deadline; no per-tool bound (e.g. unbounded
   `wait_for_load`).
4. Single-level observation; context trimming counts messages, not tokens;
   returned token usage ignored; duplicate observations re-sent verbatim.
5. No persisted trace (a crash loses all progress); no single-execution /
   trace lookup commands.
6. No cross-agent concurrency cap; no agent metrics.
7. Dead code: `StepStatus::Denied`, `FailureCategory::{ValidationError,
   NetworkError}` never produced; live records carry a misleading
   placeholder status.

## Phases

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Groundwork: ADR-020 | Done |
| B | Explicit execution state machine, phases/events, `timed_out`, honest statuses | Done |
| C | Bounded recovery: retry budget + backoff, session reconnect, timeout layers | Done |
| D | Observation levels + context budget/dedupe/token accounting | Done |
| E | Trace persistence, get/trace IPC, concurrency cap, agent metrics | Done |
| F | Frontend: phase indicator, step timeline, retries/observation choices, metrics readout | Done |
| G | Tests (hermetic loop harness + extended live gate) and docs closure | Done |

### Implementation record (2026-08)

- **Phase A:** `decisions/ADR-020-agent-execution-engine.md` records D1–D6
  (validated phase machine; one shared retry budget with side-effect safety;
  deadline-derived child timeouts; sanitized during-run JSONL traces;
  internal concurrency cap; clean stage boundaries). No new error codes.
- **Phase B:** `agent/state.rs` — `ExecutionPhase`
  (Initializing/Running/WaitingForModel/ExecutingTool/ProcessingResult/
  Recovering + Stage 22-reserved WaitingForPermission/Paused) and a total
  `can_transition` table pinned by an exhaustive test; live phase stored
  atomically per execution and surfaced via `ExecutionDescriptor.phase` +
  `PHASE_CHANGED` events. `ExecutionStatus::TimedOut` added; deadline
  exhaustion resolves `timed_out` (+`limit_hit:"runtime"`), step/tool
  ceilings keep `limit_reached`. New sanitized events:
  OBSERVATION_CREATED / MODEL_COMPLETED / TOOL_REQUESTED /
  RECOVERY_STARTED / RECOVERY_COMPLETED. Honesty fixes: denied pipeline
  results now record `StepStatus::Denied`; `classify_failure` produces
  `ValidationError` (Ipc/Configuration) and `NetworkError` (non-provider);
  the running-record placeholder status never reaches the wire.
- **Phase C:** tool failures classify via code (`PERMISSION/CAPABILITY` →
  denied; provider trio + SESSION_INTERRUPTED +
  ENGINE_BIDI_RESPONSE_TIMEOUT → retryable). One shared budget
  (`maxRetries`, ceiling 10) with capped exponential backoff
  (`retryDelayMs·2^(n−1)`, max 10 s), cancellable in 50 ms slices;
  session-interrupted calls trigger one page re-resolution reconnect out of
  the same budget. Model-call timeout = min(120 s, remaining) threaded
  through `ChatRequest.timeout_secs` into all three adapters;
  `wait_for_load` bounded by min(remaining, 15 s); post-call overrun checks.
- **Phase D:** `ObservationLevel` (standard default / minimal digest) on the
  definition + wizard choice. Context builder: chars/4 token estimation,
  budget from declared context window minus reserve (fallback 12k, ceiling
  32k, floor 2k), oldest-first trim into the existing summary marker,
  identical consecutive observations collapse to `[observation unchanged]`,
  usage tokens recorded to metrics.
- **Phase E:** `agent/trace.rs` — structurally-sanitized `TraceEvent` +
  append-only `TraceWriter` (monotonic seq, per-line flush); mirrored from
  the single emit funnel so bus and trace cannot drift. Store gained
  `load_execution`, `read_trace` (torn-line tolerant), `prune_traces`
  (newest 20/agent). IPC: `agent_execution_get` / `agent_execution_trace`.
  `MAX_CONCURRENT_EXECUTIONS = 3` enforced with a structured busy error.
  `AgentCounters` (12 counters incl. token sums) wired into
  `metrics_snapshot.agents` at start/finish/model/tool/retry points.
- **Phase F:** TS types/services/store updated (timed_out status, descriptor
  phase, new event variants, TraceEvent, limits fields, observation level);
  run panel shows a live phase badge and past runs expand into a per-step
  trace timeline (`describeTrace` plain-language rendering); wizard advanced
  drawer gains retry-budget + observation-detail choices; Diagnostics gains
  an Agents counter card fed by `metrics_snapshot.agents`.
- **Phase G:** the loop core was extracted behind a narrow `LoopIo` trait —
  production `RunContext` and hermetic `FakeIo` run byte-for-byte the same
  orchestration. New suites cover valid/invalid transitions, lifecycle
  paths, reserved states, limits/timeouts/cancellation, retry-then-succeed,
  budget exhaustion, non-retryable immediate failure, bounded reconnect,
  denied steps, observation dedupe, history trimming, trace round-trip +
  sanitization pin + writer sequencing + pruning, single-record lookup,
  concurrency cap, and counter accumulation. Live gates (both env-gated,
  serial): the real `AgentRuntime` completes a Mock-scripted
  navigate→snapshot→finish task over real headless Chromium end-to-end
  (record `completed`, steps completed, summary persisted, trace ends
  `finished`, browser cleaned up), and the observe-preset probe measures the
  permission boundary on a live browser. **Fix en route:** the session
  layer's cfg(test) connect ceiling (200 ms) also strangled env-gated live
  checks — it now returns the production 90 s ceiling when
  `KERES_TEST_AGENT_LIVE=1` is set; hermetic behavior unchanged.
- **Gates:** fmt clean; clippy `--all-targets -D warnings` green;
  **976 Rust tests green** (hermetic); npm lint/typecheck/format/test/build
  green; both live gates green over real Chromium.

Honest deviations & boundary statements:

- Pause/resume/approvals do not exist (Stage 22); the machine reserves their
  states with pinned rules but nothing produces them.
- Semantic compression/summarization stays Stage 21; the static marker
  remains inside the new token-budget fitter.
- Visual observation remains unsupported (vision input is a non-goal until
  adapters deliberately gain it).
- Traces record metadata only; a crash yields a partial trace, never a fake
  final record (final records still persist only on completion).
- Concurrency cap is an internal constant, not user configuration.

### Phase A — Groundwork

- `decisions/ADR-020-agent-execution-engine.md`: D1 explicit state machine
  with validated transitions; D2 one shared bounded retry budget for model
  transport failures and session interruptions (never for side-effecting
  browser actions); D3 child timeouts derived from the global deadline
  (`min(remaining, class_bound)`); D4 sanitized JSONL traces written during
  the run (crash leaves partial truth, never fake completeness); D5 internal
  concurrency cap default 3; D6 boundary map (pause/approvals → 22,
  compression/memory → 21).
- No new error codes required (`EXECUTION_NOT_FOUND`,
  `EXECUTION_LIMIT_REACHED`, `AGENT_*`, `PROVIDER_*` cover the surface).

### Phase B — Execution state machine

- `agent/state.rs`: `ExecutionPhase` (`Initializing, Running,
  WaitingForModel, WaitingForPermission*, ExecutingTool, ProcessingResult,
  Recovering, Paused*`; * reserved for Stage 22, documented `dead_code`) +
  total `can_transition(from, to)` function pinned by an exhaustive test
  including invalid-transition rejection.
- Live phase stored atomically per running execution; surfaced via
  `ExecutionDescriptor.phase` and `PHASE_CHANGED` events.
- `ExecutionStatus::TimedOut` added (serde `timed_out`, additive); deadline
  exhaustion maps to it instead of `limit_reached`. Old records parse
  unchanged.
- New sanitized event kinds: `PHASE_CHANGED`, `OBSERVATION_CREATED`,
  `MODEL_COMPLETED`, `TOOL_REQUESTED`, `RECOVERY_STARTED`,
  `RECOVERY_COMPLETED` (ids/statuses/durations only).
- Honesty fixes: permission-denied tools record `StepStatus::Denied`;
  `classify_failure` produces `ValidationError` (Ipc/Configuration inputs)
  and `NetworkError` (non-provider Network-category faults); the running
  record's placeholder status is removed from the wire shape.

### Phase C — Bounded recovery & timeout layers

- Tool-result classification helper mapping failure codes onto
  `Success / Recoverable / Permanent / PermissionDenied / Cancelled /
  Timeout` classes; drives retry decisions and step outcomes.
- `ExecutionLimits` += `maxRetries` (default 2, ceiling 10) +
  `retryDelayMs` (default 1000, ceiling 30 000), serde defaults so stored
  v1 definitions keep parsing; sanitized at IPC like existing fields.
- Model-call retries consume the shared budget with capped exponential
  backoff (`retryDelayMs · 2^(n−1)`, max 10 s), cancellable during waits;
  entering/exiting recovery publishes `RecoveryStarted/Completed`.
- Session-interrupted tool calls trigger one bounded reconnect
  (`ensure_page` re-resolution) inside the same budget; unrecoverable
  failures propagate honestly.
- Timeout layers: model call timeout = `min(120 s, remaining)` threaded via
  `ChatRequest.timeout_secs`; `wait_for_load` bounded by
  `min(remaining, 15 s)`; post-call deadline overruns resolve to
  `TimedOut`.

### Phase D — Observation & context construction

- `ObservationLevel { standard (default), minimal }` on the definition
  (advanced choice). Minimal = URL/title/element-count digest for cheap
  iterations; Standard = today's bounded snapshot render.
- Context builder: `estimate_tokens` (chars/4), per-model budget derived
  from declared `context_window` (conservative default when unknown),
  oldest-first trimming into the existing summary marker, duplicate
  consecutive observation collapse (`[observation unchanged]`),
  `input_tokens/output_tokens` accumulated into metrics.

### Phase E — Traces, history, concurrency, metrics

- `agent/trace.rs`: append-only JSONL
  `<data>/agents/<id>/executions/<exec>.trace.jsonl`, written during the
  run; tolerant reads (torn lines skipped with count); retention prune to
  the newest 20 traces per agent; content limited to ids/kinds/statuses/
  durations/error codes by construction.
- IPC: `agent_execution_get(agentId, executionId)`,
  `agent_execution_trace(agentId, executionId)`; store gains
  `load_execution` + trace helpers.
- `MAX_CONCURRENT_EXECUTIONS = 3` enforced in `run()` with a structured
  busy error; one-per-agent rule unchanged.
- `AgentCounters` in the metrics registry (started/completed/
  partial_success/failed/cancelled/timed_out/limit_reached/model_calls/
  tool_calls/retries/input_tokens/output_tokens) surfaced through
  `metrics_snapshot.agents`.

### Phase F — Frontend

- Types/services/store updates for new statuses, descriptor phase, event
  variants, trace types, extended limits.
- Run panel: live phase badge beside Stop; past-run rows expand into a
  per-step timeline fetched from `agent_execution_trace`; `timed_out`
  rendered everywhere statuses are listed.
- AgentWizard advanced drawer: Max retries input + Observation level
  choice; Settings/Diagnostics unaffected except the Diagnostics agent
  metrics tile fed by `metrics_snapshot.agents`.

### Phase G — Tests, gates, docs closure

- Hermetic loop harness: the orchestration core is extracted behind a
  narrow I/O trait so the full loop (limits, phases, retries, backoff,
  reconnect, finish handling, completion validation, budget compaction)
  runs against scripted fakes — no browser, no network.
- Required suites: valid/invalid transitions; start/complete/fail/cancel/
  timeout/limit; unknown tool; denied steps; retry-then-succeed; retry
  exhaustion; non-retryable immediate fail; reconnect recovery; context
  budget + dedupe; trace write/read/prune + sanitization pin; concurrency
  cap; counters.
- Completion validation: `finish(success=true)` after zero successful tool
  steps downgrades to `partial_success`.
- Live gate upgraded (`KERES_TEST_AGENT_LIVE=1`): the real `AgentRuntime`
  runs a Mock-scripted navigate→verify→finish task over real headless
  Chromium end-to-end (definition store → preflight → launch → agent-owned
  session → loop → record + trace on disk), plus the existing
  observe-preset denial probe. Skipped, never faked, without the flag.
- Gates: fmt/clippy `-D warnings`/hermetic suite/npm lint+typecheck+format+
  test+build (cargo commands run detached via `run-detached.ps1`, serially).
- Docs: AGENT_RUNTIME.md + AGENT_EXECUTION.md → Implemented (Stage 20
  sections); `api/AGENT_API.md` additive v1.1; ERROR_HANDLING notes;
  SECURITY/PRIVACY trace-sanitization rows; STORAGE_ARCHITECTURE tree;
  stage record; MEMORY journal.

## Non-Goals

Stage 20 does not implement:

- Approvals/HITL, ASK decisions, pause/resume, emergency stop (Stage 22).
- Working/task/long-term memory or semantic compression (Stage 21).
- Tasks, queues, schedulers (Stages 23–24); outputs/connectors (25–27).
- Vision/screenshot-to-model input; streaming responses.
- Multi-profile agents, distributed workers/leases, remote execution.

## Exit Criteria

Stage 20 is complete when:

- Every execution moves through the explicit phase machine with observable,
  validated transitions; invalid transitions are rejected by construction
  and pinned by tests.
- An agent can autonomously complete a bounded task with predictable
  limits: deadline exhaustion reports `timed_out`, step/tool ceilings report
  `limit_reached`, retries are bounded with backoff, and interrupted
  sessions get one honest reconnect attempt within the same budget.
- Observations honor Minimal/Standard levels; context growth is bounded by
  a token budget with duplicate collapse; usage tokens are counted.
- Executions persist sanitized traces during the run and complete records
  at the end; both are retrievable over IPC; crashes leave partial traces,
  never fabricated results.
- At most `MAX_CONCURRENT_EXECUTIONS` runs simultaneously; each keeps its
  isolation (one per agent, profile locking authoritative underneath).
- Agent counters flow into `metrics_snapshot` without identifiers or page
  content anywhere in events/traces/records/logs.
- All gates pass hermetically; the env-gated live gate drives a real
  headless Chromium through the complete runtime path.

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| Retry logic turns into an uncontrolled loop | One shared budget across model + session recovery; hard ceilings; backoff capped; budget-exhaustion fails loudly |
| Child timeouts silently exceed the global deadline | Every external call derives its timeout from remaining wall clock; post-call overrun checks resolve `timed_out` |
| Traces become a sensitive-data store | Writer accepts only typed sanitized fields; sanitization pinned by test against prompt/page-content shapes |
| State machine drifts from reality | Transitions published from the single place phases change; exhaustive table test; descriptor reflects live atomic phase |
| Loop refactor changes Stage 19 behavior | Production impl delegates to the same extracted core; existing parity/tier pins must stay green |

## Final Principle

> The agent decides what to do; the execution engine orchestrates how that
> decision becomes an authorized Keres operation. Stage 20 adds execution
> reliability — not another architecture.
