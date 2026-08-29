# ADR-025 — Task Recording and Playback

- **Status:** Accepted
- **Date:** 2026-08
- **Related:** ADR-019 (agent platform), ADR-020 (execution engine), ADR-024 (task system)

## Context

Agent executions are expensive (model tokens, wall-clock time, real browser
work) and inherently non-deterministic. A successful task — the exact sequence
of tool calls that worked — is valuable as an artifact on its own: it can be
re-run without the LLM, debugged step-by-step, and later scheduled. The task
system (ADR-024) describes and manages work; it does not currently distinguish
between "run the agent" and "run the recorded result".

## Decision

**Every agent execution compiles a task recording; a playback engine
re-executes recordings deterministically with no model.**

1. **Recording format** — a new versioned artifact `TaskRecording`
   (`agent::recording`), capturing each tool call's exact arguments, exact
   result, page context, and resolved stable selectors for every snapshot ref.
   Kept separate from `StepRecord`/`TraceEvent`, which stay metadata-only and
   sanitized (AGENTS.md §22).
2. **Capture seam** — the recording writer wraps `RunContext::invoke_tool`
   (the single funnel every tool call passes through) plus the `finish` call.
   Always on; persisted always, tagged `completed`/`partial`.
3. **Storage** — `<data>/recordings/<id>.json`, top-level (independent of the
   task system), so ad-hoc agent runs are recordable without a task.
4. **Playback** — `AgentRuntime::playback` replays the step stream through the
   exact same `invoke_tool` dispatch (permission engine, workspace/tab/browser
   handlers). Ref targets are restored to stable CSS selectors; recorded page
   ids are mapped onto the fresh session's pages by creation/URL identity.
   Result drift is a logged deviation, never fatal; a genuinely failed step
   aborts. Ask decisions fail closed (no human in a replay).
5. **Scheduler seam** — `TaskDefinition.execution_target = Recording` +
   `recording_id`; `TaskRunner::start_recording`; the production
   `RecordingRunner` runs replays and persists a normal `ExecutionRecord`.

## Consequences

- A successful task becomes a reusable, deterministic artifact. Re-runs cost no
  model tokens and are reproducible.
- Recordings are sensitive (they contain credentials and page payloads) — an
  opt-in local artifact with the same protections as profile data.
- Determinism is best-effort: sites change, so playback validates structurally
  and tolerates payload drift rather than promising bit-identical runs.
- The scheduler (Stage 24) gains a ready execution mode; nothing about the
  agent runtime's security model is weakened for it.
