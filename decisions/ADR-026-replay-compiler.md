# ADR-026 — Replay Compiler (value flow + locator regeneration)

- **Status:** Accepted
- **Date:** 2026-08
- **Related:** ADR-025 (task recording + playback), ADR-020 (execution engine), ADR-024 (task system)

## Context

ADR-025 defined playback as *re-executing the recorded step stream through the
same tool dispatch*. That made replays deterministic but **literal**: a
recording that generated a fresh temporary email, read it, and pasted it into a
registration form replayed the *compiled* email, not a freshly generated one —
so re-runs of any task with dynamic values silently failed or produced stale
output. The agent's brain is a loop of `(query the page → act on the page)`;
the LLM only chooses the next query/action and supplies literal constants.
A replay that "behaves like the agent" must re-run the same queries against the
live page and flow the live results into the same actions.

## Decision

**Introduce a compiler: a pure, offline pass that turns a recording into a
declarative IR (a `CompiledTask`), which the replay interpreter executes.**

1. **Compiled artifact** — `agent::compiler::CompiledTask`, stored at
   `recordings/<id>.compiled.json` beside the raw recording (which stays the
   authoritative source). Declarative JSON *describes* conditions and value
   flow; it never executes. The Rust interpreter supplies the executable
   semantics (branching on live state, retries, fallbacks) — JSON is data, the
   runtime is the conditional engine.
2. **Value flow** — `compile_recording` classifies steps into re-runnable
   **queries** (`evaluate`, `snapshot`, `read_table`, `read_file`, `list_tabs`)
   and actions, extracts each query's expression and produced string leaves
   (unquoting the stringified-JSON results evaluate scripts return), and emits
   `FlowEdge`s for every produced value a later action embedded (exact,
   case-normalized with a recorded `transform`, or containment). Replay
   re-runs each query, reads the live value at the recorded path, and flows it
   into the consuming actions instead of the compiled literal.
3. **Locator regeneration** — at record time every snapshot ref resolves to a
   stable CSS selector *and* its element's semantic identity
   (tag/role/name/text). If a replayed action fails with `ELEMENT_NOT_FOUND`
   (a drifted page moved a positional selector), the interpreter re-snapshots
   the page, finds the element by its recorded identity — the agent's way of
   finding it — and retries once with the regenerated selector.
4. **Fallback ladder** — for each step: compiler edges (precise, path- and
   role-addressed) → positional result diff (universal) → recorded literal with
   a logged deviation. No step is harder than the recording itself.
5. **Scheduler seam unchanged** — compiled tasks are the same runnable unit as
   before (ADR-025 §5); the compiler only enriches what replay interprets.

## Non-goals

- No LLM, no replanning, no invented branches. The recording's linear flow *is*
  the control flow; only the branch the agent took exists. If live state
  diverges beyond the recorded premise, replay aborts honestly rather than
  fabricate steps.
- No mini virtual machine / branch-node IL. The recorded flow is already
  linear; a control-flow graph would be speculative complexity.
- Agent-declared `@role` hints (the agent explicitly telling the compiler its
  dynamic logic) are deferred: the compiler infers roles and value flow
  automatically, and the automatic tracing must never depend on model
  cooperation.

## Replay robustness (2026-08)

Production replay against ad-heavy sites on constrained hosts exposed several
gaps that the interpreter now bridges:

- **Failed/denied recording steps are skipped.** A step the agent failed (or
  was denied) during recording belongs to its *recovery path*, not the
  successful flow — it usually carries no captured selector, and re-running it
  only reproduces the failure. Replay (and the compiled model) follows the
  completed flow.
- **Wait-retry with escalating patience.** The recording's inter-step pauses
  (the LLM reading a page, waiting for an inbound email) are absent from replay,
  so replay runs far ahead of the recording's pacing. A missing target is now
  retried with escalating poll intervals (~45 s total, 10 attempts) with locator
  re-derivation on each attempt, plus a small bounded retry for transient
  navigation aborts (`net::ERR_ABORTED`). When a step finally gives up, the
  live page URL + a body-text excerpt are logged so the failure is diagnosable.
- **Drift-tolerant identity matching.** A dynamic list row's recorded text
  embeds volatile details (relative timestamps like `1 mins ago`). Matching now
  prefers the full recorded text but falls back to the first-line
  sender/title discriminator, which survives page drift.
- **Overlay-obstructed clicks (CDP).** Ad banners and cookie bars cover the
  element at its center point; a coordinate click would silently hit the
  overlay. The CDP click path detects obstruction via `elementFromPoint`,
  scrolls into view, re-checks, and falls back to a DOM click (which bypasses
  hit-testing) when still covered.
- **URL-encoded and case-transformed value flow.** `FlowEdge.recorded_value` is
  the value *exactly as the consumer embedded it* (the substitution key). This
  fixes case-normalized consumers (the recorded lowercase username was never
  found in the arguments because the stored key kept the original case) and
  adds `Transform::UrlEncode` so a produced email embedded as
  `user%40domain` in a query string is regenerated the same way.
- **Engine launch flags for GPU-less hosts.** `--disable-gpu` forces software
  rendering (the GPU process crashes on VMs/remote hosts with no usable GPU and
  takes the browser down mid-run), and `--renderer-process-limit=2` bounds
  renderer processes on ad-heavy pages that would otherwise exhaust memory on
  constrained hosts (documented in the launcher; site isolation stays enabled).

## Consequences

- Replays of tasks with dynamic values (temp emails, generated passwords,
  confirmation links, timestamps) now regenerate and reuse the *fresh* values —
  the observable difference between "replay" and "the agent's run" narrows to
  the recorded control flow itself.
- Locator regeneration fixes the class of replay failures caused by DOM drift
  for ref-based targets; selector-based targets without a recorded semantic
  identity still abort honestly.
- Compiled artifacts are declarative (recorded values only as references) and
  are re-compilable; the raw recording remains the source of truth.
- New recordings gain semantic locator data; existing recordings (schema v1)
  replay with value flow but without locator regeneration until re-recorded.
- Replay on memory-constrained hosts is still subject to the host's resource
  limits: a heavy ad page can starve the browser, and inbound-email timing
  varies run to run. The interpreter retries and diagnoses, but it cannot
  manufacture content the site never delivered.
