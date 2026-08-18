```markdown
# ADR-001 — Runtime Architecture

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 2 — Core Runtime

---

## Context

Keres must manage browser engine processes (Chromium and Gecko, added in later
stages) without the rest of the application depending on either engine. We need a
runtime layer that can: start, stop, restart, and track isolated runtimes; detect
crashes; expose engine-neutral endpoints/capabilities/health; and emit engine-neutral
events. The layer must be testable before any real engine exists.

## Decisions

### 1. Engine-neutral `RuntimeProvider` abstraction

All engine control goes through a trait (`RuntimeProvider`:
`id`, `family`, `version`, `capabilities`, `spawn(config) -> SpawnedRuntime`).
A `ProviderRegistry` maps engine family → provider. Nothing outside the runtime
layer, the frontend, or the MCP surface may reference Chromium/Gecko specifics.
Engine-specific flags (`--user-data-dir`, Gecko prefs, etc.) belong to providers.

### 2. Process management via `std::process` + small platform code

No new dependency was introduced. `ManagedProcess` wraps `std::process::Child`
with:

- platform tree configuration on spawn (Windows: `CREATE_NEW_PROCESS_GROUP |
CREATE_NO_WINDOW`; Unix: `process_group(0)`),
- tree termination (Windows: `taskkill /PID <pid> /T /F`; Unix: `kill -<pid>`),
- exit-code polling for crash detection,
- a `Drop` guard that kills any still-running child so no orphaned processes remain.

Only processes tracked by a `ManagedProcess` instance can be controlled; the
runtime never kills arbitrary processes.

### 3. Development-only runtime provider

A `DummyProvider` exists only under `#[cfg(debug_assertions)]`. It spawns a real,
long-lived OS process (`ping -n 2147483647 127.0.0.1` on Windows, `sleep` on Unix)
so lifecycle, health, crash, and cleanup code is exercised against real processes
in tests and `tauri dev`. It is impossible to register it in release builds, and it
is never presented as production functionality.

### 4. Explicit runtime state machine

States `Created → Starting → Running → Stopping → Stopped` plus failure states
`Failed` and `Crashed`. Invalid transitions are rejected with
`STATE_TRANSITION_INVALID`. States serialize as `SCREAMING_SNAKE_CASE` so the
frontend contract is stable.

### 5. Internal typed resource limits

`ResourceLimits` (max active runtimes, max uptime) are internal Rust types with
validation at create time. No config schema change this stage; CPU/memory/network
enforcement is deferred until real engines exist.

### 6. Engine-neutral events

An in-process `EventBus` publishes `RuntimeCreated/Starting/Started/Stopping/
Stopped/Crashed/Failed/Restarted`. The Tauri layer subscribes and re-emits on the
`runtime://event` channel. Event payloads contain only runtime identifiers and
engine-neutral state — never cookies, tokens, or page data.

## Consequences

- **Positive:** the application, frontend, automation, and MCP layers can be built
  without engine dependencies; real engines slot in as providers; the runtime is
  testable today via real processes.
- **Trade-off:** the dev provider means debug builds contain a small amount of
  non-production code, gated by `debug_assertions`.
- **Future work:** real Chromium/Gecko providers (engine stages), network
  configuration before launch (network stage), profile binding (profile stage),
  automation sessions and page/element APIs (automation stage).

## References

- `AGENTS.md` §8 (engine abstraction), §11-12 (lifecycle/process), §16 (automation
  boundary), §34 (ADRs).
- `stages/stage2.md`, `architecture/RUNTIME_ARCHITECTURE.md`,
  `api/RUNTIME_API.md`.
- Implementation: `src-tauri/src/runtime/`.
```
