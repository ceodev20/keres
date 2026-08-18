````markdown
# Stage 2 — Core Runtime

**Status:** Implemented  
**Last Updated:** August 2026  
**Companion docs:** `docs/MEMORY.md`, `api/RUNTIME_API.md`, `architecture/RUNTIME_ARCHITECTURE.md`, `architecture/SYSTEM_ARCHITECTURE.md`, `docs/ERROR_HANDLING.md`, `docs/TESTING.md`, `decisions/ADR-001-runtime-architecture.md`

---

## Objective

Build the runtime management layer that controls browser engine processes without depending on Chromium or Gecko.

> **The runtime should control engines, not understand them.**

The runtime layer never knows what a browser engine does. It only understands:
"start this engine runtime", "give me its endpoint", "is it healthy?", "stop it".

---

## Pinned Technology Decisions (Stage 2)

| Area                  | Choice                                                                 |
| --------------------- | ---------------------------------------------------------------------- |
| Engine abstraction    | `RuntimeProvider` trait + `ProviderRegistry` (engine-neutral)           |
| Dev runtime provider  | `DummyProvider`, gated behind `#[cfg(debug_assertions)]` — never ships   |
| Process management    | `std::process` + small platform code (no new crates)                    |
| Tree termination      | `taskkill /T /F` (Windows, process-group/`CREATE_NO_WINDOW`), `kill -pid` (Unix) |
| Runtime state         | Explicit state machine (`Created → Starting → Running → Stopping → Stopped` + `Failed`/`Crashed`) |
| Resource limits       | Internal typed `ResourceLimits` with validation; no config schema change |
| Events                | In-process `EventBus` + Tauri emit on channel `runtime://event`          |
| Frontend page         | Minimal Runtimes page (create/list/start/stop/restart + live state)      |

### Dependency Policy (unchanged)

No new dependencies were added in Stage 2. Process management uses `std::process`
plus small per-platform helper functions.

---

## Implemented Deliverables

### 1. Runtime Manager — `runtime/manager.rs`

Central orchestration service:

```text
create_runtime / start_runtime / stop_runtime / restart_runtime
get_runtime / list_runtimes / capabilities / endpoint / health
shutdown_all
```

Guards:
- One runtime per profile (duplicate → `RUNTIME_ALREADY_RUNNING`).
- Resource limit validation on create (`RUNTIME_LIMIT_REACHED`).
- Structured errors for unknown runtimes (`RUNTIME_NOT_FOUND`) and missing providers (`ENGINE_PROVIDER_NOT_FOUND`).

### 2. Runtime Abstraction — `runtime/model.rs`

```text
RuntimeDescriptor
├── runtime_id
├── engine
├── provider_id
├── version
├── state
├── process_id
├── endpoint
├── started_at_ms
├── created_at_ms
├── capabilities
├── health
└── profile_id
```

No Chromium- or Gecko-specific logic exists in the runtime layer.

### 3. Runtime Provider — `runtime/provider.rs`

```text
Runtime Manager
       ↓
Runtime Provider (trait)
       ├── Chromium Provider (later stage)
       └── Gecko Provider (later stage)
```

Stage 2 defines the interface: `id`, `family`, `version`, `capabilities`, `spawn(config) -> SpawnedRuntime{process, endpoint}`.
`DummyProvider` (debug builds only) is the single registered provider and spawns a
real, tracked OS process (`ping -n 2147483647` on Windows, `sleep 2147483647` on Unix)
so lifecycle, health, and cleanup are exercised against real processes.

### 4. Process Manager — `runtime/process.rs`

- Spawn with platform tree configuration (`CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW` on Windows; `process_group(0)` on Unix).
- PID tracking, exit-code polling, crash detection (`try_wait`).
- Termination: graceful `kill` then forced `taskkill /T /F` / `kill -pid`.
- Drop guard kills any still-running child (no orphaned processes).
- Only processes tracked by a `ManagedProcess` can be controlled.

### 5. Runtime State Machine — `runtime/state.rs`

```text
Created → Starting → Running → Stopping → Stopped
Starting → Failed
Running → Crashed
Failed / Crashed → Stopped
Created → Stopped
Stopped → Starting
```

Invalid transitions are rejected with `STATE_TRANSITION_INVALID`. States serialize
as `SCREAMING_SNAKE_CASE` for the frontend.

### 6. Runtime Registry — `runtime/registry.rs`

In-memory registry of runtimes with per-field mutexes (`state`, `process`, `endpoint`, `started_at`). Supports
`insert`, `get`, `list`, `update_state`, `active_count`, `find_active_by_profile`.
The registry is not the permanent source of profile data.

### 7. Runtime Identity — `runtime/id.rs`

```text
runtime_<millis>_<counter>
session_<millis>_<counter>
```

Unique, stable for the runtime lifetime, independent of OS process IDs, safe to expose through APIs.

### 8. Runtime Endpoints — `runtime/model.rs`

```text
RuntimeEndpoint
├── protocol
├── host
├── port
└── address
```

Generic and engine-neutral. Stage 2 providers may return `None` (no endpoint yet).
Later: Chromium → CDP, Gecko → BiDi.

### 9. Runtime Capabilities — `runtime/model.rs`

```text
RuntimeCapabilities
├── automation
├── screenshots
├── snapshots
├── javascript
├── downloads
├── network_control
└── protocol
```

Discovered from the provider (`provider.capabilities()`), never hard-coded in the UI.

### 10. Runtime Health — `runtime/health.rs`

```text
RuntimeHealth
├── process_alive
├── endpoint_available
├── state
├── last_check_at_ms
├── last_error
└── uptime_ms
```

`HealthMonitor` runs periodic checks; `check_once` for single probes. A dead process
with a running runtime transitions the runtime to `Crashed`.

### 11. Runtime Events — `runtime/events.rs`

Engine-independent events:

```text
RUNTIME_CREATED / RUNTIME_STARTING / RUNTIME_STARTED / RUNTIME_STOPPING
RUNTIME_STOPPED / RUNTIME_CRASHED / RUNTIME_FAILED / RUNTIME_RESTARTED
```

`EventBus` in Rust; the Tauri layer subscribes and re-emits on channel `runtime://event`.

### 12. Runtime Configuration — `runtime/model.rs`

```text
RuntimeConfig
├── engine
├── profile_id
├── headless
├── startup_url
└── resource_limits
```

Engine-specific flags belong to engine adapters later.

### 13. Resource Management — `runtime/resources.rs`

`ResourceLimits` (max_active_runtimes, max_runtime_uptime_ms) with `validate()`.
Abstraction and validation only — enforcement of CPU/memory/quotas arrives with real engines.

### 14. Cleanup — `runtime/manager.rs` + `lib.rs`

- Normal stop, restart, crash, startup failure → explicit `Stopping`/`Stopped`/`Failed` transitions.
- Application exit (`RunEvent::ExitRequested`) → `shutdown_all()` before the process ends.
- Drop guards kill any surviving child processes. Keres does not leave unmanaged browser processes behind.

### 15. Runtime API — `commands/runtime.rs`

Typed Tauri commands (all validate input, return structured errors):

```text
runtime_create / runtime_start / runtime_stop / runtime_restart
runtime_get / runtime_list / runtime_health
runtime_capabilities / runtime_endpoint
```

Frontend communicates through these commands via `src/services/runtime.ts`, never directly touching runtime internals.

### 16. Frontend — `src/pages/Runtimes.tsx`

Minimal Runtimes page: create form (engine, optional profile, optional start page, headless),
live instance list with state badges, and start/stop/restart actions. Zustand store
(`src/stores/runtimeStore.ts`) subscribes to `runtime://event` and refreshes automatically.

---

## Architecture

```text
                    Keres
                      │
                      ↓
               Runtime Manager
                      │
          ┌───────────┼───────────┐
          ↓           ↓           ↓
     Process       Registry    Health
     Manager                    Monitor
          │           │           │
          └───────────┼───────────┘
                      ↓
                Runtime Provider
                      │
              ┌───────┴───────┐
              ↓               ↓
          DummyProvider    Chromium/Gecko
          (debug only)     (later stages)
```

Frontend:

```text
React (Runtimes page)
   ↓
Tauri command (runtime_*)
   ↓
Runtime Manager
   ↓
Runtime Provider / Process
```

---

## Error Surface (Stage 2)

| Code                          | Category | Recoverable |
| ----------------------------- | -------- | ----------- |
| `RUNTIME_NOT_FOUND`           | Runtime  | yes         |
| `RUNTIME_ALREADY_RUNNING`     | Runtime  | yes         |
| `RUNTIME_NOT_READY`           | Runtime  | yes         |
| `RUNTIME_START_FAILED`        | Runtime  | yes         |
| `RUNTIME_STOP_FAILED`         | Runtime  | yes         |
| `RUNTIME_CRASHED`             | Runtime  | yes         |
| `RUNTIME_CAPABILITY_UNAVAILABLE` | Runtime | yes      |
| `RUNTIME_ENDPOINT_UNAVAILABLE` | Runtime | yes       |
| `RUNTIME_LIMIT_REACHED`       | Runtime  | yes         |
| `STATE_TRANSITION_INVALID`    | Runtime  | yes         |
| `ENGINE_PROVIDER_NOT_FOUND`   | Runtime  | yes         |
| `PROCESS_SPAWN_FAILED`        | Process  | yes         |
| `PROCESS_TERMINATION_FAILED`  | Process  | yes         |

Error categories added: `RUNTIME`, `PROCESS` (mirrored in `src/types/index.ts`).

---

## Security Notes (Stage 2)

- No shell plugin, no new capabilities, no arbitrary command execution.
- `DummyProvider` is `#[cfg(debug_assertions)]`-gated and can never be registered in release builds.
- Only runtimes tracked in the registry are controllable; process killing is limited to owned `ManagedProcess` instances.
- Runtime event payloads contain only runtime identifiers and engine-neutral state — never cookies, tokens, or page data.
- IPC commands validate input (engine enum, non-empty IDs) and return structured errors.

---

## Testing

- **Rust:** unit tests across state machine, ids, registry, provider registry,
  process manager (real spawn/kill), resources, events, health, session ids, errors,
  and RuntimeManager lifecycle (create → start → stop, restart preserves id,
  duplicate-profile rejection, missing-provider error, multi-runtime independence).
  Lifecycle tests exercise **real OS processes** via `DummyProvider`. **79 tests pass.**
- **TypeScript:** store- and page-level tests for the Runtimes page (render, create,
  start/stop, error banner) plus existing foundation tests. **22 tests pass.**
- Verified locally: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, `npm run lint`, `npm run typecheck`, `npm run format:check`,
  `npm test`, `npm run build`, and `cargo check --release` (release has no warnings).

---

## Milestone Status

| Milestone | Content                                           | Status |
| --------- | ------------------------------------------------- | ------ |
| M1        | Runtime model, state machine, ids, error codes    | Done   |
| M2        | Provider abstraction + process manager            | Done   |
| M3        | Registry, manager, health monitor, event bus      | Done   |
| M4        | Cleanup, Tauri lifecycle hook, runtime IPC        | Done   |
| M5        | Frontend runtime types/service/store/page         | Done   |
| M6        | Rust + TypeScript tests                           | Done   |
| M7        | Documentation, memory, ADRs                       | Done   |

---

## Exit Criteria

Stage 2 is complete when (all verified):

- [x] Runtime lifecycle is fully implemented (`create/start/stop/restart`).
- [x] Runtime states are deterministic (explicit state machine, invalid transitions rejected).
- [x] Processes can be safely started and stopped (real process tests, tree cleanup, Drop guards).
- [x] Crashes are detected (exit-code polling → `Crashed`).
- [x] Runtime cleanup works (normal stop, restart, app shutdown).
- [x] Multiple runtimes can be tracked simultaneously.
- [x] Runtime events work (EventBus + Tauri `runtime://event` channel).
- [x] Runtime health monitoring works (process alive/uptime/last error).
- [x] Runtime capabilities are represented generically.
- [x] Runtime endpoints are represented generically.
- [x] Tauri can interact with the Runtime Manager through typed commands.
- [x] No Chromium- or Gecko-specific assumptions exist in the runtime layer.

---

## Non-Goals

Stage 2 does **not** implement: browser engines, browser binaries, profiles,
fingerprinting, proxy configuration, CDP, BiDi, Playwright, MCP, browser
automation, AI agents, detection testing, page/element/snapshot/input APIs,
cookies/storage/network/download APIs. Those belong to later stages.

---

## Risks & Notes

- **DummyProvider purpose:** the debug-only provider exists so process lifecycle,
  health, crash handling, and cleanup are tested against real OS processes without
  bundling a browser. It is never registered in release builds.
- **Health monitor:** periodic monitoring runs during runtime tests; production
  tuning (interval, backoff) is deferred until real engines arrive.
- **Resource limits:** enforced at creation time only (count validation). Memory/CPU
  enforcement is deferred to real engines.
- **RUNTIME_API.md:** the file is a forward contract. Stage 2 implements its
  runtime-management sections; page/element/session-automation sections are future
  stages (see the status note at the top of that document).
````