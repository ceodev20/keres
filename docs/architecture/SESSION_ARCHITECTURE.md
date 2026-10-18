# Keres Browser — Session Architecture

**Version:** 1.0
**Status:** Implemented (Stage 9, August 2026)
**Companion docs:** `api/SESSION_API.md`, `decisions/ADR-009-session-architecture.md`,
`docs/ERROR_HANDLING.md`, `docs/protocols/CDP.md`, `docs/protocols/BIDI.md`,
`docs/engines/CHROMIUM.md`, `docs/engines/GECKO.md`, `docs/engines/ENGINE_COMPATIBILITY.md`

---

## 1. Purpose

The Session Layer is the stable, engine-neutral abstraction for an **active interaction**
with a running browser runtime. It sits between the Runtime (the browser process) and the
pages, automation operations, and AI agents that operate on it (AGENTS.md §9/§11).

```text
Profile  →  Runtime  →  Session  →  Pages
   │          │           │
 persistent   browser     active automation context
 identity     process     (lifecycle, ownership, pages)
```

A profile may exist without a runtime; a runtime may exist without a session. A session
exists only while its runtime is alive.

---

## 2. What a Session Owns

```text
Session
├── session_id        unique, never reused (runtime::id::next_session_id)
├── runtime_id        the runtime this session is bound to
├── profile_id        inherited from the runtime, when profile-bound
├── engine            chromium | gecko | camoufox
├── state             deterministic lifecycle state machine
├── owner             user | agent | task | system | api_client
├── permissions       what the owner may do
├── capabilities      what the runtime can actually do (honest per engine)
├── pages             Keres-level page records (session-scoped ids)
└── activity          created/started/last_activity timestamps
```

Sessions are **transient**: they carry only live automation state. Persistent profile data
belongs to the Profile layer; browser-process state belongs to the Runtime layer.

---

## 3. Module Layout

```text
src-tauri/src/session/
├── mod.rs          # module wiring + SESSION_EVENT_CHANNEL
├── model.rs        # SessionState/SessionModel/PageModel/owner/permissions/capabilities
├── errors.rs       # ErrorCategory::Session + structured codes
├── events.rs       # SessionEvent + SessionEventBus
└── manager.rs      # SessionManager (lifecycle, pages, ownership, crash handling)

src-tauri/src/engines/protocol/
├── session.rs      # BrowserSession trait + session_for(engine, endpoint)
├── client.rs       # ProtocolClient (persistent WS, one command at a time)
├── cdp_session.rs  # CdpSession (Chromium, browser-level CDP)
└── bidi_session.rs # BidiSession (Gecko + Camoufox, WebDriver BiDi)
```

---

## 4. Session Lifecycle

Sessions use a deterministic state machine with explicit failure states:

```text
Created → Starting → Ready ⇄ Active/Idle → Closing → Closed
                       ↘ Failed  (start failure)
Active → Interrupted → Failed    (runtime crash / dead connection)
```

Transitions are enforced by the Session Manager; no session relies on implicit state.
`SessionState` is serialized `SCREAMING_SNAKE_CASE` over IPC.

---

## 5. Protocol Sessions (CDP / BiDi / Camoufox)

The Session Manager never talks to a browser protocol directly. `session_for(engine,
endpoint)` resolves a [`BrowserSession`]:

```text
chromium  → CdpSession    (persistent WebSocket to /devtools/browser/<id>)
gecko     → BidiSession   (persistent WebSocket to /session)
camoufox  → BidiSession   (same adapter; ADR-007 — no silent protocol substitution)
```

Both adapters share `ProtocolClient`:

- one long-lived WebSocket with a background reader/writer task,
- commands are sent **one at a time** and awaited (required by BiDi — flooding drops
  responses; harmless for CDP),
- responses are routed back by command id; events are broadcast to the session's event
  forwarder,
- a session ends when the connection closes (for BiDi there is no working `session.end`).

### Page mapping

```text
Keres Page (page_<id>, session-scoped)
   ├── Chromium → CDP Target.targetId
   └── Gecko/Camoufox → BiDi browsingContext id
```

The Keres page id is assigned by the Session Manager and never exposed as a raw protocol
identifier. Page state (Created/Loading/Ready/Active/Closing/Closed/Failed) is tracked per
page and kept in sync with protocol lifecycle events (CDP `Target.targetCreated/
targetDestroyed/targetInfoChanged`; BiDi `browsingContext.contextCreated/contextDestroyed/
navigationStarted/navigationCommitted/domContentLoaded/load`).

---

## 6. Ownership and Permissions

Ownership answers "who owns this session"; permissions answer "what that owner may do".

```text
SessionOwner
  ├── user / system        → full permissions
  └── agent / task / api_client → read + observe only (default)
```

Stage 9 enforces a per-operation permission boundary for the session's own operations
(session read/control, page list/create/close). The central authorization layer that grants
agents more rights arrives in later stages (AGENTS.md §19); the boundary here is the honest
default, not a product promise about future agent capabilities.

**Stage 10:** `SessionPermission` is extended with automation scopes
(`AutomationNavigate`, `AutomationInput`, `AutomationScreenshot`,
`AutomationSnapshot`, `AutomationEvaluate`, `AutomationCookies`,
`AutomationStorage`, `AutomationDownloads`, `AutomationNetworkObserve`). Local
users/system get everything; programmatic owners (agent/task/api_client) default
to **observation only** (snapshot + network observe) — they cannot drive the
browser or read sensitive data until the central authorization layer grants more
(AGENTS.md §19). The protocol session adapters also implement the Stage 10
`AutomationBackend`, so the session's live connection serves both the session
layer and the Automation Manager (`session_for` returns
`Box<dyn AutomationSession>`).

---

## 7. Capabilities (honest per engine)

Capabilities describe the runtime, not the caller. Every engine row is asserted in tests.

| Capability | Chromium | Gecko | Camoufox |
| ---------- | -------- | ----- | -------- |
| pageOps (create/list/close) | ✓ | ✓ | ✓ |
| navigationEvents | ✓ (targetInfoChanged) | ✓ (BiDi lifecycle) | ✓ (BiDi lifecycle) |
| webdriverDisclosure | ✗ (retired: clean launches only) | ✗ (BiDi forces true) | ✗ (always false) |

| webdriverValue | false | true | false |
Camoufox reports `navigator.webdriver = false` because the engine patches it to always be
false — the disclosure setting is not representable (ADR-007/§5 of the Camoufox contract).

---

## 8. Events

Emitted on `session://event` (payloads carry identifiers and states, never secrets):

```text
SESSION_CREATED / SESSION_READY / SESSION_ACTIVE / SESSION_IDLE
SESSION_INTERRUPTED / SESSION_RECOVERING / SESSION_RECOVERED / SESSION_FAILED
SESSION_CLOSING / SESSION_CLOSED
PAGE_CREATED / PAGE_CLOSED / PAGE_UPDATED / PAGE_CRASHED
BROWSER_EVENT            (normalized CDP/BiDi events, scoped to the session)
```

`BROWSER_EVENT` reuses the Stage 6 `BrowserEventKind` vocabulary; the protocol adapters'
event translators normalize native events so consumers never depend on CDP/BiDi names.

---

## 9. Runtime Integration and Recovery

The Session Manager subscribes to the runtime event bus:

- `RuntimeStopped` / `RuntimeFailed` → its sessions are **closed** (connections dropped).
- `RuntimeCrashed` → its sessions are marked `Interrupted → Failed` (no silent
  auto-restore; a session is bound to a runtime and a crashed runtime's state is gone).

One active session per runtime is enforced (`SESSION_ALREADY_EXISTS`), which also reuses the
existing one-active-runtime-per-profile lock as the profile lock. Recovery boundaries:

```text
Recoverable            → session reconnection by re-subscribing (same runtime)
Not recoverable        → runtime crashed → new runtime + new session
```

---

## 10. Security

- A session id alone is not authorization: ownership + permissions gate every operation.
- Protocol endpoints bind locally; connections are owned by the runtime/session and torn
  down on close.
- Events and descriptors never carry cookies, tokens, page contents, or proxy credentials.
- IPC commands validate inputs and are engine-neutral (no CDP/BiDi shapes leak to the UI).

---

## 11. What Stage 9 Does Not Own

Automation semantics (navigation/click/fill/evaluate — Stage 10), MCP (11), Playwright (12),
the detection lab (13), full session UX (14), session persistence, remote reconnection,
quotas, and the central permission engine. Those belong to later stages.
