# ADR-009 — Session Architecture

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 9 — Session System
- **Related:** `docs/architecture/SESSION_ARCHITECTURE.md`, `api/SESSION_API.md`,
  `decisions/ADR-007-engine-variant-and-hardening-policy.md`

---

## Context

Keres needs a stable concept of "an active browser interaction" that sits between a
running profile runtime and the pages/automation that operate on it. The design
questions were:

1. How does a session relate to a profile and a runtime without duplicating either?
2. How do we expose a live connection to CDP (Chromium) and BiDi (Gecko) — including
   the **Camoufox** variant — behind one engine-neutral interface?
3. How many sessions may share a runtime, and what does "close" mean when the browser
   protocol differs (CDP target sessions vs BiDi one-session-per-WebSocket)?
4. What happens to sessions when the runtime stops or crashes?
5. How are ownership, permissions, and capabilities separated and enforced?

## Decisions

### 1. A Session is an active automation context; Profile and Runtime stay separate

`Profile` owns persistent identity, `Runtime` owns the browser process, `Session` owns
the active interaction and its pages. Sessions are **transient** (in-memory) and live
exactly as long as their runtime — they are never persisted, and a session cannot outlive
its runtime.

### 2. Sessions speak one engine-neutral protocol contract

`BrowserSession` (`src-tauri/src/engines/protocol/session.rs`) is the only interface the
Session Manager uses:

- `chromium` → `CdpSession` (persistent browser-level CDP WebSocket)
- `gecko` and `camoufox` → `BidiSession` (persistent WebDriver BiDi WebSocket)

Both ride the shared `ProtocolClient`, which sends commands **one at a time** and awaits
each response (BiDi drops responses when flooded; harmless for CDP), routes responses by
id, and broadcasts events for session bookkeeping. Camoufox is an explicit Gecko variant
and uses the **same** BiDi adapter — never a silent protocol substitution (ADR-007).

### 3. One active session per runtime in Stage 9

BiDi binds a session to its WebSocket; supporting several sessions per runtime would
require multiple connections with no additional capability. Stage 9 enforces **one active
session per running runtime** (`SESSION_ALREADY_EXISTS`), which also reuses the existing
one-active-runtime-per-profile lock as the profile lock. The data model already supports
multiple sessions per runtime for the Playwright-style context stage (12).

### 4. Crash/stop handling: sessions are invalidated, never silently restored

- `RuntimeStopped` / `RuntimeFailed` → its sessions are **closed** (connections dropped).
- `RuntimeCrashed` → its sessions become `Interrupted → Failed`. A crashed runtime's
  state is gone; silently recreating the session would fabricate continuity. Recovery is
  explicit: a new runtime (or restarted runtime) gets a new session.

### 5. Ownership and permissions are separate from capabilities

- `owner` (user/system/agent/task/api_client) answers "who owns this session".
- `permissions` (session read/control, page list/create/close) answer "what the owner may
  do"; Stage 9 defaults grant agents/tasks/API clients read+observe only. The central
  authorization layer that grants more arrives later (AGENTS.md §19).
- `capabilities` describe the **runtime**, honestly per engine (see the session matrix in
  `ENGINE_COMPATIBILITY.md`); Camoufox reports `navigator.webdriver = false` because the
  engine patches it to always be false — the disclosure setting is not representable.

## Consequences

- The Session Manager stays engine-agnostic; Stage 10 (Automation API) builds page-level
  automation on top of `BrowserSession` (per-target CDP sessions and BiDi input/DOM).
- Session events (`session://event`) give the desktop UX, PWA, CLI, and monitoring a
  stable, secret-free view of active sessions and pages.
- Sessions are never a second profile model, never a place to store persistent data, and
  never a backdoor to browser processes: all access goes through ownership + permission
  checks and the engine-neutral adapter.
