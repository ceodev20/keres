# ADR-010 — Automation API

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 10 — Automation API
- **Related:** `docs/architecture/AUTOMATION_ARCHITECTURE.md`, `api/AUTOMATION_API.md`,
  `decisions/ADR-009-session-architecture.md`, `decisions/ADR-007-engine-variant-and-hardening-policy.md`

---

## Context

Keres needs one engine-neutral way to turn a live session into a controllable browser.
Stage 9 delivered the session contract (page lifecycle only). Stage 10 must add
navigation, locators, input, waits, snapshots, screenshots, evaluation, cookies, storage,
frames, dialogs, and network observation — while keeping CDP (Chromium) and BiDi
(**Gecko and Camoufox**) below one stable boundary. The design questions were:

1. Where does the automation layer live, and who owns the action pipeline?
2. How do automation operations reach the browser without leaking protocol identifiers?
3. How are elements targeted: locators at operation time, ephemeral snapshot refs, or both?
4. How do timeouts, cancellation, and batch execution behave when commands are synchronous?
5. What is the honest per-engine capability matrix, including Camoufox?
6. How do permissions separate "drive the browser" from "observe" for programmatic owners?

## Decisions

### 1. A top-level `automation/` module owns the engine-neutral automation layer

`src-tauri/src/automation/` contains the model (`model.rs`), structured errors
(`errors.rs`), the per-engine capability matrix (`capabilities.rs`), the normalized event
vocabulary (`events.rs`), the ephemeral element-ref registry (`refs.rs`), the wait/URL
helpers (`waits.rs`), and the action pipeline (`manager.rs`). The Automation Manager is
the **single browser-control system**: desktop UX, CLI, MCP (Stage 11), agents, and
Playwright compatibility all go through it (AGENTS.md §16/§18).

### 2. Automation operations reuse the session's live connection via one backend contract

The protocol session adapters (`CdpSession`, `BidiSession`) implement both the Stage 9
`BrowserSession` (page lifecycle) and the Stage 10 `AutomationBackend`
(`src-tauri/src/engines/protocol/automation.rs`). `session_for` now returns
`Box<dyn AutomationSession>` (`BrowserSession + AutomationBackend`), so automation and
session layers share the same persistent WebSocket and the same one-command-at-a-time
discipline. The manager talks only to `AutomationBackend`; CDP object ids and BiDi
shared ids never reach consumers.

### 3. Elements are targeted by locators AND ephemeral snapshot refs

- **Locators** (`css / xpath / text / role / label / placeholder / test_id`) are resolved
  at operation time by the engine adapter (CDP object ids, BiDi shared ids).
- **Snapshot refs** (`el_...`) are produced by `snapshot()`, stored per session in an
  `ElementRefRegistry` mapped to a stable CSS path, scoped to the page, TTL'd, and
  invalidated on navigation. Using a stale ref yields `ELEMENT_STALE`; callers re-snapshot
  or fall back to a locator. This gives agents/AI the Playwright-MCP style "snapshot then
  act on ref" workflow.

### 4. Timeouts, cancellation, and batch are cooperative and deterministic

Protocol commands are synchronous through `ProtocolClient` (which enforces its own
timeout). The manager therefore:

- enforces explicit timeouts for every wait operation (`wait_for_*`) by polling with a
  deadline, never blocking the connection for the full duration;
- tracks running actions by `action_id` (`action_<millis>_<counter>`) with a cancellation
  flag; `cancel(action_id)` sets the flag and waits check it at each safe point
  (`ACTION_CANCELLED`), so cancellation takes effect deterministically without tearing
  down the session;
- executes batches sequentially, stopping at the first failure and reporting exactly what
  ran (`BatchResult`). Batching is not an alternative execution engine (AGENTS.md §15).

### 5. Capabilities are honest per engine, including Camoufox

`AutomationCapabilities::for_engine` claims only what the adapter genuinely implements
and the live gates exercise:

- **Chromium** (per-target CDP): navigation, locators, input, keyboard, mouse, waits,
  snapshots, screenshots, evaluation, cookies, storage, frames, dialogs, network
  observation. Downloads observation and network interception are `Unsupported` this
  stage (deferred, capability-gated).
- **Gecko and Camoufox** (shared BiDi adapter): the same core set. Network observation,
  interception, and download tracking are `Unsupported` until a stable BiDi contract is
  exercised by the shared live gate (including Camoufox; ADR-007).

Unsupported operations return `CAPABILITY_UNSUPPORTED` — never a silent fallback to
different behavior.

### 6. Automation permissions extend SessionPermissions with observation vs control

`SessionPermission` gains `AutomationNavigate/Input/Screenshot/Snapshot/Evaluate/Cookies/
Storage/Downloads/NetworkObserve`. Defaults follow the Stage 9 boundary (AGENTS.md §19):
local users and system get everything; programmatic owners (agents, tasks, API clients)
get **observation only** (snapshot + network observe) until the central authorization
layer grants more. Sensitive operations (evaluate, cookies, storage, downloads) are
explicitly separate from navigation/input.

### 7. Operation outcomes are structured ActionResults, not ad-hoc errors

`automation_execute` returns an `ActionResult` (`action_id`, `status`, `duration_ms`,
`data`, `error`) for every operation outcome, including failures. This is a deterministic
contract for MCP tools and agents: the command succeeded, the action failed, with a
structured error to correlate. Infrastructure errors (unknown session, panics) still
propagate as top-level errors.

### 8. Frontend console stays minimal (Stage 14 owns the real UX)

A small `AutomationConsole` renders inside each session page row: URL bar + navigate,
snapshot view with click/fill refs, screenshot preview, and an evaluate box. It is
permission- and capability-aware only where the backend already enforces it; the full
automation UX is Stage 14.

## Consequences

- One automation contract to teach MCP (Stage 11) and Playwright compatibility (Stage 12).
- Protocol details stay below `AutomationBackend`; the manager and consumers never see
  CDP/BiDi identifiers.
- Operation outcomes are uniformly structured for audit/observability (Stage 38 consumes
  the `automation://event` vocabulary).
- Camoufox continues to ride the same BiDi adapter; its stock-BiDi contract is validated
  by the shared live gate (`KERES_TEST_CAMOUFOX=1`), never silently substituted.
- Programmatic owners are observation-only by default; the central permission engine
  (Stage 23) grants more later without changing the pipeline shape.
