# ADR-012 — Playwright Compatibility via the Automation Gateway

**Status:** Accepted
**Date:** August 2026
**Stage:** 12 (`stages/stage12.md`)
**Depends on:** ADR-010 (Automation API), ADR-011 (native MCP)

---

## Context

Stage 12 must let Playwright developers drive Keres browsers without making
Playwright the foundation of Keres. The governing rule is fixed in
`stages/STAGES.md`:

> «Playwright is a compatibility interface. Keres Automation API remains the
> source of truth.»

Three connection strategies were evaluated against the verified capabilities of
the Playwright ecosystem (August 2026) and Keres' own architecture rules.

### The external facts

1. **`chromium.connectOverCDP(url)`** attaches vanilla Playwright to any
   running Chromium over CDP. It works against Keres' existing
   `--remote-debugging-port` today — but the client speaks straight to the
   engine: no Keres session, no permission pipeline, no audit trail.
2. **Firefox over WebDriver BiDi** exists in Playwright through hidden,
   experimental `moz-firefox` channels (~92% of its core suite passing as of
   July 2026) — but those paths **launch their own browser**; there is no
   public attach-to-running-endpoint API for BiDi.
3. **Camoufox's official automation surface is Juggler** — a stdio-pipe
   protocol (`--juggler-pipe`, fds 3/4) that requires _Playwright to launch
   the browser process_. Whoever holds the pipe owns the lifecycle; it cannot
   attach to an already-running runtime at all.

### The internal facts

- Stage 10 produced exactly one browser-control surface:
  `AutomationManager::execute(AutomationOperation)` with per-session
  permission enforcement and per-engine capability honesty.
- Stage 11 proved the interface pattern: MCP consumes managers through the
  `ToolBackend` seam, authorizes connections with one user-chosen access
  preset, and keeps secrets keyring-scoped.

---

## Decision

### 1. The compatibility layer is a Keres-owned gateway, not a protocol passthrough

Keres hosts an **Automation Gateway** (`src-tauri/src/gateway/`) — a loopback
WebSocket server speaking a minimal versioned JSON envelope whose operation
payloads are `AutomationOperation` values verbatim. A dependency-free
TypeScript package (`@keres/playwright`, `compatibility/playwright/`)
implements Playwright-familiar objects (Browser/Context/Page/Locator) on top
of that wire protocol.

```text
Playwright script → @keres/playwright → Automation Gateway (loopback WS)
                                          → Automation API → Session → Runtime → Engine
```

Consequences:

- One browser-control implementation serves three interfaces (UI IPC, MCP,
  gateway). No engine-specific or Playwright-specific logic leaks into shared
  layers.
- Chromium, Gecko, and Camoufox get identical coverage automatically — the
  gateway sits above the engine abstraction, so Camoufox needs zero separate
  adapter code (it rides the shared BiDi backend, per ADR-007).
- Permissions, capability honesty, cancellation, timeouts, and disconnect
  semantics are enforced once, in the managers, not re-implemented per client.
- Playwright never becomes a build dependency of the core; the package is an
  optional npm artifact.

### 2. Raw CDP/BiDi endpoints remain a documented escape hatch, never the compatibility layer

Vanilla `connectOverCDP` against Chromium profiles works today and will keep
working; Keres does not prevent it. But it bypasses sessions, permissions, and
audit, so Stage 12 ships it only as **Developer access**: a default-off
disclosure toggle that surfaces copyable CDP/BiDi connection details on the
Runtimes page with an explicit warning. Honest framing (AGENTS §48): this is a
disclosure of what already exists at loopback level, not a firewall. Engines
always launch with loopback-bound debug ports because Keres itself drives them;
the loopback bind is the actual boundary, and same-user local processes remain
a documented residual risk — the same class of honesty as the Stage 11 keyring
model.

### 3. Camoufox stays on BiDi; Juggler is out of scope

Using Camoufox's native Juggler path would require Playwright to own the
browser process, abandoning managed runtimes, profile isolation, network
configuration, and every governance layer. Keres drives Camoufox over WebDriver
BiDi like stock Gecko (validated live since Stage 7A); the Stage 12 gateway
inherits that contract unchanged.

### 4. First-frame authentication alongside header auth

Browser-standard WebSocket clients cannot set an `Authorization` header at the
upgrade. The gateway therefore accepts bearer tokens two ways: the upgrade
header (curl-style clients) or a first frame `{type:"auth", token}` answered by
an ack correlated under id `@auth`. Tokens live under their own keyring entry
(`gateway::local`) so rotation of the MCP surface never silently breaks the
gateway surface, and vice versa.

### 5. One authorization choice governs both interfaces

Gateway connections receive exactly the permissions of the user-chosen access
preset (`observe_only` / `browse_and_interact` / `fully_automate`) through the
same `create_session_with_permissions` path MCP uses. Tier classification of
individual operations (`gateway::core::operation_tier`) adds defense in depth;
the manager-level permission pipeline remains authoritative underneath.
Connecting clients can never self-authorize.

### 6. Profile ≠ Context

A Playwright `BrowserContext` maps to views inside ONE Keres session; a Keres
profile remains the persistent identity (cookies, storage, network, browser
environment). The adapter never spawns a second browser process for a context
and never merges persistent profile state across profiles. `browser.close()`
disconnects the client only — sessions and profiles stay alive because Keres
owns lifecycle.

---

## Alternatives considered

| Alternative                                  | Why rejected                                                                                                                                             |
| -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Document raw CDP attach as "the" integration | Works for Chromium only; leaves Gecko/Camoufox without support; bypasses permissions/audit; contradicts stage11.md §61.                                  |
| Implement Juggler server-side                | Reimplementing Playwright's private pipe protocol; still launch-only; makes Playwright the process owner; enormous maintenance against upstream churn.   |
| Wrap `playwright-core` internals             | Couples the package to Playwright's private driver API; upstream breaks it routinely; violates "high-value compatibility, not compatibility theater".    |
| Speak MCP from the package                   | MCP's request/response tool shape fits poorly with event streaming (dialogs/console/downloads); conflates the AI interface with the developer interface. |

## Consequences / risks

- The wire envelope is a public contract; it is pinned (`KERES_GATEWAY_V1`) and
  documented in `api/PLAYWRIGHT_API.md`. Changes require a version bump.
- Hand-rolled WS transport risk is mitigated by delegating framing to
  tokio-tungstenite and covering auth/caps/cleanup with real-socket tests.
- Playwright API drift is contained inside the package; core never imports it.
- Event-bus subscribers cannot be removed (Stage 9/10 design), so each
  transport lifetime installs one pump guarded by an `alive` flag; stale pumps
  exit without touching live transports.

## Status of claims

No undetectability claims are made anywhere in the gateway or package
(AGENTS §4). Capability responses and the generated matrix report what each
engine honestly supports; unsupported cells fail with typed errors naming the
engine.
