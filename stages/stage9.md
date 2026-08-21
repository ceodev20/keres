````markdown
# Stage 9 — Session System

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 9 — Session System)
**Companion docs:** `docs/architecture/SESSION_ARCHITECTURE.md`, `api/SESSION_API.md`,
`decisions/ADR-009-session-architecture.md`, `docs/ERROR_HANDLING.md`,
`docs/protocols/CDP.md`, `docs/protocols/BIDI.md`, `docs/engines/CHROMIUM.md`,
`docs/engines/GECKO.md`, `docs/engines/ENGINE_COMPATIBILITY.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Session module foundation (`session/`: model, errors, events, page ids) | Done |
| B | Protocol session adapters (`BrowserSession`, `ProtocolClient`, `CdpSession`, `BidiSession` shared Gecko + Camoufox) | Done |
| C | Session Manager + registry + lifecycle (one active session per runtime) | Done |
| D | Pages (Keres ids → CDP targets / BiDi contexts, lifecycle bookkeeping) | Done |
| E | Ownership, permissions, capabilities (honest per engine incl. Camoufox) | Done |
| F | Events (`session://event`, session + page + browser events) | Done |
| G | Runtime integration (crash → Interrupted→Failed; stop → closed; profile-lock reuse) | Done |
| H | IPC commands (`commands/session.rs`) + AppState + `lib.rs` wiring | Done |
| I | Frontend (types, service, store, `SessionSection`, Runtimes integration) | Done |
| J | Tests (Rust 521 + TS 55) + clippy/fmt/release + docs + ADR-009 | Done |

---

## Objective

Establish the stable, engine-neutral **Session System** that sits between a persistent
profile runtime and the pages, automation operations, and AI agents that operate on it.

```text
Profile  →  Runtime  →  Session  →  Pages
```

- One active session per running runtime, with a deterministic lifecycle.
- Keres-level page identities (never raw CDP targets / BiDi contexts).
- Explicit ownership, per-operation permissions, and honest per-engine capabilities.
- Live protocol connections over CDP (Chromium) and **BiDi (Gecko AND Camoufox)** behind
  one engine-neutral `BrowserSession` interface.
- Structured events on `session://event`; crash/stop handling with honest recovery
  boundaries.
- The foundation the Automation API (Stage 10), MCP (11), and agents build on.

> **User goal:** "I can open an active automation session on a running browser, see and
> manage its pages, know who owns it and what it is allowed to do — without ever dealing
> with CDP targets, BiDi contexts, or protocol details."

---

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Subsystem location | Top-level `src-tauri/src/session/` (model, errors, events, manager) + protocol sessions in `engines/protocol/` (`session.rs`, `client.rs`, `cdp_session.rs`, `bidi_session.rs`) |
| Session model | **One active session per running runtime** in Stage 9 (BiDi binds a session to its WebSocket). Data model already supports multiple for the Playwright-style context stage (12). |
| Persistence | **Transient / in-memory**, exactly like runtimes. A session lives only while its runtime is alive and never stores profile data. |
| Scope of page ops | Lifecycle only: create / list / close / get page. Navigation, input, evaluate, cookies → Stage 10. |
| Ownership | `user / agent / task / system / api_client`. Permissions default: local users + system get full control; programmatic owners (agent/task/api client) get read + observe only (central auth grants more later; AGENTS.md §19). |
| Recovery | Runtime crash → sessions `Interrupted → Failed` (no silent auto-restore). Runtime stop → sessions closed. Reconnection = re-subscribe on the same runtime. |
| Protocol sessions | `chromium` → `CdpSession` (browser-level CDP); `gecko` **and `camoufox`** → `BidiSession` (same adapter; ADR-007 — never a silent protocol substitution). Camoufox's stock-BiDi contract is validated by the `KERES_TEST_CAMOUFOX=1` live gate. |
| Camoufox honesty | `navigator.webdriver` is always `false` on Camoufox → `webdriverDisclosure` Unsupported with an honest note; `webdriverValue` `false`. |
| Events | `session://event` channel; session + page + normalized browser events; payloads carry ids/states, never secrets. |
| Errors | New `ErrorCategory::Session` + stable codes (see `docs/ERROR_HANDLING.md`). Interrupted sessions report `SESSION_INTERRUPTED`, not "already closed". |
| Frontend | Minimal: `SessionSection` on the Runtimes page (create session per running runtime, session cards, expandable pages, new/close page, close session). Full session UX is Stage 14. |
| Dependencies | None new. `tokio` features `macros` + `sync` added (already transitive via Tauri; made explicit for `select!`/channels). |

---

## Verified Current State (grounding for the implementer)

All of the following were confirmed in the repo at Stage 8 close; re-verified before editing.

- `runtime/session.rs` had only the Stage 2 foundation: `SessionState` (7 states) +
  `allocate_session_id()` behind `#[allow(dead_code)]`. `runtime::id::next_session_id`
  exists; no page ids.
- `engines/protocol/mod.rs` had the status-only `BrowserProtocol` trait
  (`probe_status`, `event_translator`, and a `subscribe` default returning
  `ENGINE_FEATURE_UNSUPPORTED`). `adapter_for(Engine::Camoufox)` already routed to the
  BiDi adapter.
- `engines/protocol/cdp.rs` / `bidi.rs` had event translators
  (`CdpEventTranslator`, `BidiEventTranslator`) onto the `BrowserEventKind` vocabulary
  in `engines/core/events.rs` (Stage 6).
- `engines/chromium/cdp/client.rs` + `engines/gecko/bidi/client.rs` were short-lived
  command clients (status probes only); no persistent connection.
- `engines/core/browser.rs` (Stage 6) defined `Page`, `Target`, `Frame`, `Cookie`, ...
  as type foundation with `#![allow(dead_code)]`.
- `RuntimeManager` had no `events()` accessor; `RuntimeEvent` already had
  `RuntimeCrashed`/`RuntimeStopped`/`RuntimeFailed` published by the health monitor and
  stop path. One-active-runtime-per-profile was already enforced
  (`RUNTIME_ALREADY_RUNNING`).
- `ErrorCategory` (errors/mod.rs) had no `Session` variant. Event bus pattern:
  `EventBus`/`ProfileEventBus`/`NetworkEventBus` (subscriber list + Tauri emit).
- AppState wiring pattern: `build_*` helpers in `lib.rs`, `AppState` in `state/mod.rs`,
  commands registered in the `invoke_handler!`.
- Frontend: `Engine` union includes `"camoufox"`; services/stores pattern in
  `services/runtime.ts` + `stores/runtimeStore.ts`; Runtimes page renders runtime rows +
  engine banners; Runtimes.test mocks stores.
- Validation gate baseline: 498 Rust + 48 TS tests.

---

## Phase A — Session Module Foundation (`src-tauri/src/session/`)

- `model.rs` — authoritative model: `SessionState` (Created/Starting/Ready/Active/Idle/
  Closing/Closed/Failed/Interrupted/Recovering), `SessionOwner` (tagged `user|agent|task|
  system|apiClient`), `SessionPermission` + `SessionPermissions` (defaults per owner),
  `SessionCapabilities` (honest per engine, incl. the Camoufox row), `PageModel`/
  `PageState`, `SessionModel`, `SessionDescriptor`, `allocate_session_id`/`allocate_page_id`.
- `errors.rs` — `ErrorCategory::Session` (`errors/mod.rs`) + constructors. All
  recoverable; forward-contract codes marked `#[allow(dead_code)]` per repo convention.
- `events.rs` — `SessionEvent` (session + page + `BrowserEvent` variants) and
  `SessionEventBus`. Unused-but-contract variants (Idle/Recovering/Recovered/PageCrashed)
  marked `#[allow(dead_code)]` until their feature stages.
- `runtime/id.rs` — added `next_page_id()` (`page_<millis>_<counter>`).
- `runtime/session.rs` — reduced to a doc stub (superseded by `crate::session::model`).

## Phase B — Protocol Session Adapters (`engines/protocol/`)

- `session.rs` — `NativePage` (`native_id`, `url`, `title`), the `BrowserSession` trait
  (`protocol`, `list_pages`, `create_page`, `close_page`, `subscribe_events`, `close`),
  and `session_for(engine, endpoint)`:
  - `Engine::Chromium` → `CdpSession`
  - `Engine::Gecko | Engine::Camoufox` → `BidiSession` (shared; ADR-007)
- `client.rs` — `ProtocolClient`: a persistent WebSocket with a background
  reader/writer task (`tokio::select!`). Commands are sent **one at a time** and awaited
  (BiDi requirement); responses route by id; events (no id) broadcast to a
  `broadcast::channel` the session forwarder subscribes to. Protocol-specific error
  mapping ("cdp" vs "bidi"). `close()` sends a graceful shutdown message.
- `cdp_session.rs` — connects via `/json/version`'s `webSocketDebuggerUrl`;
  `Target.getTargets` (filtered to type `page`) / `Target.createTarget` +
  `Target.getTargetInfo` / `Target.closeTarget`.
- `bidi_session.rs` — connects to `ws://<host>:<port>/session`, runs `session.new`,
  then `session.subscribe` (page-lifecycle events). `browsingContext.getTree/create/
  close`. Session ends when the connection closes (no `session.end`).
- `protocol/mod.rs` — `BrowserProtocol` keeps status probing; `subscribe` default stays
  `ENGINE_FEATURE_UNSUPPORTED` (sessions supersede it). `event_translator`/`engine`/
  `protocol` allows removed (now used by the forwarder).

## Phase C — Session Manager + Lifecycle (`session/manager.rs`)

- `SessionManager` (engine-agnostic) owns the registry, the injected `SessionFactory`
  (production = `session_for`; tests inject an in-memory fake), and the event bus.
- `create_session(runtime_id, owner)`: requires a **Running** runtime with an endpoint
  (`RUNTIME_UNAVAILABLE` otherwise), enforces one active session per runtime
  (`SESSION_ALREADY_EXISTS`) and the global limit (`SESSION_LIMIT_REACHED`), connects
  the protocol session (failures → `SESSION_START_FAILED`), registers, publishes
  `SESSION_CREATED`/`SESSION_READY`, and spawns the event forwarder (a dedicated std
  thread using `blocking_recv` — no dependency on the Tauri async runtime).
- `close_session`: idempotent (`close_requested` flag), `SESSION_CLOSING` → drop the
  connection → mark pages closed → `SESSION_CLOSED` → remove from registry.
- `get_session` / `list_sessions` / `shutdown_all`.
- Injected `SessionFactory` keeps the whole manager hermetic in tests (no real browser).

## Phase D — Pages

- Keres-level `page_id` (`page_<id>`) is assigned by the manager and mapped to the
  native id (CDP `targetId` / BiDi `context`) stored on the `PageModel`.
- `list_pages` refreshes from the browser and reconciles the model (tabs opened by the
  browser become tracked pages; closed ones are dropped).
- `create_page` / `close_page` go through the adapter; failures mark the session
  `Interrupted → Failed`.
- Protocol lifecycle events update the model via `update_pages_from_event`
  (CDP `Target.targetCreated/targetDestroyed/targetInfoChanged`; BiDi
  `contextCreated/contextDestroyed/navigationStarted/navigationCommitted/
  domContentLoaded/load`) and publish `PAGE_CREATED`/`PAGE_UPDATED`/`PAGE_CLOSED`.

## Phase E — Ownership, Permissions, Capabilities

- `SessionPermissions::for_owner`: `User`/`System` → full; `Agent`/`Task`/`ApiClient` →
  read + observe (page list) only, denied `SessionControl`/`PageCreate`/`PageClose`.
- `ensure_permission` gates every operation (`SESSION_PERMISSION_DENIED` with the owner
  label and operation).
- `SessionCapabilities::for_engine`: pageOps/navigationEvents supported everywhere;
  `webdriverDisclosure` supported only on Chromium; `webdriverValue` `true`/`true`/`false`
  for Chromium/Gecko/Camoufox. Asserted in tests; matrix in `ENGINE_COMPATIBILITY.md`.

## Phase F — Events

- `SessionEventBus` mirrored the runtime/profile/network bus pattern; Tauri emits on
  `session://event` (`SESSION_EVENT_CHANNEL`).
- The forwarder translates native events with the adapter's `EventTranslator`
  (existing `CdpEventTranslator`/`BidiEventTranslator`) → `SessionEvent::BrowserEvent`,
  and feeds raw events into page bookkeeping.
- `SessionActive` emitted on the first page operation.

## Phase G — Runtime Integration & Recovery

- `RuntimeManager::events()` exposes the event bus; `arm_runtime_monitor` subscribes.
- `RuntimeStopped`/`RuntimeFailed` → close the runtime's sessions.
- `RuntimeCrashed` → sessions `Interrupted → Failed` (kept in the registry for
  observability; `ensure_ready` surfaces `SESSION_INTERRUPTED`, not "already closed").
- Profile locking is reused: the existing one-active-runtime-per-profile rule means a
  profile already bound to a runtime cannot launch a second one, so sessions never race
  profile data.

## Phase H — IPC + Wiring

- `commands/session.rs`: `session_create` (async, `spawn_blocking`), `session_get`,
  `session_list`, `session_close`, `session_pages`, `session_create_page`,
  `session_close_page` (network ops off the UI thread), `session_permissions_for_owner`.
- Registered in `lib.rs`; `AppState.sessions`; `build_sessions` wires the event bus to
  Tauri; exit path closes sessions before stopping runtimes.

## Phase I — Frontend (minimal)

- `src/types/index.ts` — `ErrorCategory += "SESSION"`; `SessionState`, `SessionOwner`,
  `SessionPermissions`, `SessionCapabilities`, `SessionDescriptor`,
  `CreateSessionRequest`, `PageModel`, `PageState`, `SessionEventType`,
  `SessionEventPayload`.
- `src/services/session.ts` — invoke wrappers + `subscribeSessionEvents`.
- `src/stores/sessionStore.ts` — sessions list, per-session page cache, create/close
  session, create/close page, event-driven reload.
- `src/components/SessionSection.tsx` — create-session per running runtime (with
  "Session active" guard), session cards (owner/engine/state/capabilities line incl.
  honest `navigator.webdriver` note), expandable pages with new/close, close session.
- Rendered on the Runtimes page below the instances. `Runtimes.test.tsx` updated to mock
  the session store; new `SessionSection.test.tsx`.

## Phase J — Tests, Docs, ADR

- **Rust (25 new → 521 total):** model serde + permissions + capabilities honesty;
  session errors; manager hermetic tests against an injected fake `BrowserSession` and a
  test provider yielding a running runtime with an endpoint: create requires running
  runtime, one-session-per-runtime, agent read-only, page lifecycle, close removes,
  concurrent isolation, runtime-stop closes sessions, runtime-crash marks Failed and
  subsequent ops return `SESSION_INTERRUPTED`.
- **TS (7 new → 55 total):** `SessionSection` empty state, create session, active guard,
  session card rendering, page expand/create/close, close session, error banner.
- **Docs:** `docs/architecture/SESSION_ARCHITECTURE.md` (new, Implemented);
  `api/SESSION_API.md` → Implemented; `docs/ERROR_HANDLING.md` (Session category);
  `docs/protocols/CDP.md` + `BIDI.md` (session status incl. Camoufox);
  `docs/engines/CHROMIUM.md` + `GECKO.md` + `ENGINE_COMPATIBILITY.md` (session matrix
  incl. the Camoufox row); new `decisions/ADR-009-session-architecture.md`;
  `docs/MEMORY.md`.

### Validation gate (all green)

```text
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test                       # 521 Rust tests
cargo check --release
npm lint / typecheck / format:check / test / build   # 55 TS tests
```

---

## Camoufox in Stage 9 (explicit)

- Sessions for `Engine::Camoufox` go through the **same `BidiSession`** as stock Gecko
  (`adapter_for` already routed Camoufox to BiDi; `session_for` now returns a live
  `BidiSession`). Engine variants never substitute protocols silently (ADR-007).
- Session capability row for Camoufox: `pageOps`/`navigationEvents` Supported;
  `webdriverDisclosure` Unsupported (`navigator.webdriver` is always `false` there);
  `webdriverValue` `false`. Asserted in unit tests and surfaced in the UI note
  "navigator.webdriver = false (fixed by the engine)".
- The Camoufox **stock-BiDi validation gate** (`engines/gecko/camoufox/README.md` §6) is
  carried into the live test contract: `KERES_TEST_CAMOUFOX=1` must exercise
  `session.new`, `browsingContext.getTree/create/close`, navigation events, and cleanup
  against a real Camoufox runtime — skipped, never fake-success, until one is resolvable.
- If a Camoufox build stops speaking stock BiDi, session support must be reported
  honestly (capability/`ENGINE_FEATURE_UNSUPPORTED`), never a silent substitution.

---

## Non-Goals

Stage 9 must not implement:

- Automation semantics — navigation, locators, input, evaluate, cookies, storage,
  screenshots (Stage 10; page ops are lifecycle-only).
- Per-target CDP sessions / BiDi input-DOM automation (Stage 10).
- MCP tools and Playwright compatibility (Stages 11–12).
- Session persistence, remote reconnection, quotas/rate limits (later stages).
- The central authorization/permission engine (later stages; Stage 9 defaults are the
  honest boundary).
- Multiple sessions per runtime / incognito contexts (Stage 12).
- Full session UX (Stage 14).
- Any fake runtime/session: live engine tests are gated and never fake-success.

---

## Exit Criteria

Stage 9 is complete when:

- A session is a stable engine-neutral abstraction bound to a running runtime; profile,
  runtime, and session stay separate (ADR-009).
- Sessions have deterministic lifecycle states, unique ids, explicit owners, and
  per-operation permission enforcement.
- Pages have Keres-level ids mapped to CDP targets / BiDi contexts; page lifecycle is
  tracked and kept in sync with protocol events.
- CDP (Chromium) and BiDi (Gecko **and Camoufox**) sessions work through one
  `BrowserSession` contract; capabilities are honest per engine.
- Runtime stop closes sessions; runtime crash marks them `Interrupted → Failed` with no
  silent restoration; subsequent ops return `SESSION_INTERRUPTED`.
- Session/page/browser events flow on `session://event` without secrets.
- Multiple runtimes/sessions operate concurrently and independently (isolation tests).
- IPC + minimal UI let a user create, inspect, page-manage, and close sessions.
- ADR-009 records the architecture; companion docs are updated; validation gate green.
- No scope creep into Stages 10–14 (non-goals enforced).

---

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| BiDi's one-session-per-WebSocket limits concurrency | One active session per runtime in Stage 9; data model supports more for Stage 12 contexts. |
| Camoufox rides Juggler, not guaranteed stock BiDi | Same adapter as stock Gecko + `KERES_TEST_CAMOUFOX=1` gate; honest capability reporting if a build diverges (ADR-007). |
| Long-lived connections leaking if cleanup missed | Sessions owned by the manager; `close()` drops the connection; runtime stop/crash paths close or fail sessions; `shutdown_all` on app exit. |
| Blocking WS calls could stall a thread | `ProtocolClient` uses a background task; commands run inside `spawn_blocking`; every command has a timeout. |
| Permission defaults could look like a promise to agents | Documented as the Stage 9 boundary (AGENTS.md §19); central auth grants more later. |
| Session id alone must not authorize | Ownership + permission checks on every operation; events carry no secrets. |
````
