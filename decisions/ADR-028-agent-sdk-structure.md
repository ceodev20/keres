# ADR-028 — Agent Runtime as Internal SDK Structure

- **Status:** Accepted
- **Date:** 2026-09
- **Related:** ADR-020 (execution engine), ADR-027 (agents-sdk patterns, Rust-native), AGENTS.md §16 (automation abstraction), §33 (architectural changes)
- **Source:** Facebook comment task post-mortem (logged-in feed present; agent clicked Home twice, crashed 6/7 `evaluate` probes on guessed selectors, probe breaker stopped it) — breakers work, grounding doesn't; patch accretion in `run()` must end.

## Context

The agent run loop (`agent::runtime::run`, ~7.8k LOC file) owns reasoning
turns, tool execution, history budgeting, auto-scaffolding, phase tracking,
retry/backoff, AND every behavioral guardrail (stall, same-page, probe,
failure-streak, empty-turn, auto-turn breakers) as inline `if` blocks with
module-level constants. Each new model failure mode adds another block.
This is the patch treadmill: policy is indistinguishable from mechanism,
untestable in isolation, and every fix risks the whole loop.

Meanwhile the actual Facebook failure is NOT a missing breaker — it is a
grounding gap: the model guesses DOM selectors in `evaluate` (which throws
on empty matches) instead of acting on snapshot refs, and whatever
`evaluate` finds is not clickable. No guardrail can fix that; only a
first-class grounding capability can.

## Decision

1. **Internal SDK structure, no external dependency.** We do NOT adopt
   `openai-agents-rs` (community port, OpenAI-first provider layer, no
   browser grounding; migration would rewrite recordings/replay/repair
   contracts). Instead `agent/` gains the SDK shape natively, stepwise:
   - `agent::run_guardrails` (this ADR, step 1) — every loop breaker
     becomes a **policy object**: `StallPolicy`, `SamePagePolicy`,
     `ProbePolicy`, `FailurePolicy`, each owning its budget, directive
     text, and finish-summary builder, evaluated against an explicit
     `LoopState` snapshot. `run()` keeps counters, delegates decisions.
   - Step 2 (next) — `agent::runner`: move the turn loop mechanics
     (observe → complete → invoke → record) behind a `Runner` type with a
     `LoopIo` boundary already in place; `runtime.rs` keeps orchestration.
   - Step 3 (next) — semantic `find` tool: "the third post's Comment
     button" resolved deterministically via the Tier-2 identity-scoring
     machinery, closing the `evaluate` grounding dead-end. THIS is what
     fixes Facebook-class tasks, not another breaker.
   - Step 4 (later) — enforced specialists: phase-scoped toolsets
     (NAVIGATE/INTERACT/VERIFY as runner states, not prompt prose).
2. **Zero behavior change for step 1.** Policy objects produce
   byte-identical directives and summaries; the existing hermetic loop
   tests move with them unchanged in expectation.
3. **Tools stay schema'd in `agent::tools`** (already the Tool module);
   providers stay behind the adapter trait (no OpenAI-first coupling).

## Consequences

- New model failure modes get a new or tuned **policy object with its own
  unit tests** — never another inline block in `run()`.
- `run()` shrinks toward pure orchestration; review burden drops.
- Step-3 `find` tool is the acceptance milestone for grounding (Facebook
  comment task becomes the regression test, live).
- Rejected alternative recorded: adopting `openai-agents-rs` — revisited
  only if our provider/tool layer needs upstream alignment.
