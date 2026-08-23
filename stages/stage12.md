# Stage 12 — Playwright Compatibility

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 12 — Playwright Compatibility)
**Companion docs:** `docs/protocols/PLAYWRIGHT.md`, `api/AUTOMATION_API.md`,
`api/PLAYWRIGHT_API.md`, `docs/architecture/MCP_ARCHITECTURE.md`,
`decisions/ADR-011-native-mcp.md`,
`decisions/ADR-012-playwright-compatibility.md`, `docs/ERROR_HANDLING.md`,
`docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Gateway module foundation (`gateway/`: protocol, auth, core over the existing `ToolBackend`) | Done |
| B | Loopback WebSocket transport (tokio-tungstenite server, token-gated) + event fan-out pump | Done |
| C | Config schema v2→v3 (gateway settings, developer-access disclosure) + lifecycle/IPC wiring | Done |
| D | `@keres/playwright` package (`compatibility/playwright/`): connect/Browser/Context/Page/Locator | Done |
| E | Tier 1–2 operation mapping + error/timeouts/cancellation translation | Done |
| F | Developer Access disclosure (Settings card + per-runtime endpoint rows) | Done |
| G | Tests: hermetic Rust suites, TS package tests, full-stack contract test, live engine gates | Done (live gates ride engine env flags) |
| H | Docs: ADR-012, `api/PLAYWRIGHT_API.md`, capability matrix, companion-doc updates | Done |

### Implementation record (2026-08)

- `src-tauri/src/gateway/`: `mod.rs` (constants: `KERES_GATEWAY_V1`, 2 MiB
  caps, concurrency 4, `AUTH_TIMEOUT_SECS=30`, credential id
  `gateway::local`), `protocol.rs` (auth/request/cancel + response/event
  frames; `AutomationRequest` passes through verbatim), `auth.rs`
  (`mcp::auth::TokenService` parameterized by credential id — MCP and gateway
  rotate independently), `core.rs` (connection registry with explicit session
  tracking, tier classification `operation_tier` over the full operation enum,
  attach-guard mirroring MCP `browser_open`, pre-allocated action ids with
  disconnect cancellation, atomic concurrency slots), `ws.rs` (loopback-only
  tokio-tungstenite acceptor; header auth at upgrade OR first-frame auth with
  `@auth` ack; one event fan-out pump per transport guarded by an `alive`
  flag — bus subscribers cannot be removed).
- `errors`: `ErrorCategory::Gateway` + `GATEWAY_PERMISSION_DENIED`,
  `GATEWAY_INVALID_REQUEST`, `GATEWAY_SERVER_BUSY`, `GATEWAY_TRANSPORT_ERROR`;
  `Display for ErrorCategory` added.
- Config v2→v3: `GatewaySettings {enabled, port=9379}` +
  `DeveloperAccessSettings {showEndpoints=false}`; migration accepts v1 and v2.
- Wiring: shared `ManagerToolBackend` instance behind both `ServerCore` (MCP)
  and `GatewayCore`; preset changes propagate to both;
  `commands/gateway.rs` (`gateway_status/configure/rotate_token/reveal_token`,
  `dev_access_configure`); exit ordering stops gateway beside MCP before
  sessions/runtimes.
- `UrlPattern` converted from newtype to struct variants
  (`{"type":"glob","value":…}`) — internally-tagged newtype variants carrying
  plain strings fail serde round-trips; latent bug surfaced by the wire path,
  fixed with a regression test.
- Package `@keres/playwright` (zero runtime deps; Node built-in WebSocket):
  `connect({profile, endpoint?, token?})` with endpoint.json/env resolution,
  first-frame auth, correlated requests, event emitter; Browser/Context/Page/
  Locator mapping Tier 1–2 onto operations; structured-error → typed-error
  translation preserving Keres codes; auto-waiting delegated to the Automation
  API.
- Frontend: `GatewayCard` in Settings (status, enable, port, token
  reveal/copy/rotate, package snippet) including the Developer-access
  disclosure toggle with honest bypass warning; Runtimes rows show copyable
  CDP/BiDi URLs only when disclosure is enabled.
- Validation gate at close: **679 Rust + 115 TS tests**, fmt/clippy(-D
  warnings)/release-check/lint/typecheck/format/build all green. Live gates
  (`KERES_TEST_PLAYWRIGHT_{CHROMIUM,GECKO,CAMOUFOX}=1`) drive package →
  gateway → real engines; skipped without real runtimes, never fake-success.

---

## Objective

Expose the Stage 10 Automation API to Playwright developers without making Playwright
the foundation of Keres. The central rule is fixed in `stages/STAGES.md` Stage 12:

> «Playwright is a compatibility interface. Keres Automation API remains the source of truth.»

```text
Playwright script → @keres/playwright → Automation Gateway (loopback WS) → Automation API → Session → Runtime → Engine
```

The gateway becomes the third consumer of the single browser-control surface:

```text
UI (IPC) · AI (MCP) · Developers (Automation Gateway)
        └──────────────┬──────────────┘
                       ▼
            Keres Automation API
```

---

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Connection architecture | **Both tracks**: a governed adapter (Rust Automation Gateway + `@keres/playwright` TS package) as the real deliverable, **plus** documented raw CDP attach for Chromium profiles as an explicitly-labeled Developer-access escape hatch |
| Developer access | A **disclosure control**, default off: Settings toggle reveals per-runtime raw CDP/BiDi connection details with an honest warning. It does not pretend to firewall the debug ports — loopback binding is the actual boundary; same-user residual risk documented like Stage 11's keyring note (AGENTS §48: no fake implementations) |
| Exit scope | **Tiers 1–2**: connect/browser/context/page/goto/locator/click/fill/type/press/screenshot/text/attribute/wait **plus** cookies/storage/downloads-observe/frames/popups/dialogs/events. Tier 3 (tracing/video/PDF/advanced routing) deferred |
| Transport | Hand-rolled WebSocket server on `tokio-tungstenite` (already a dependency client-side), bound to `127.0.0.1` only, bearer-token gated at the upgrade handshake |
| Authorization | The existing user-chosen automation access preset (`observe_only` / `browse_and_interact` / `fully_automate`) governs gateway connections exactly as it governs MCP. One choice, two interfaces («choose, don't configure») |

---

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 11 close; re-verified before editing.

- `mcp/backend.rs::ToolBackend` — the seam between interfaces and managers.
  The gateway reuses this trait and `ManagerToolBackend` **as-is**: sessions,
  pages, profiles, launch/stop, `execute_automation(AutomationRequest)`,
  capabilities, cancellation. No second backend.
- `automation/model.rs::AutomationOperation` — fully typed serde-tagged enum;
  `AutomationRequest { sessionId, actionId?, operation }` round-trips as JSON,
  so the gateway passes operations through verbatim (same trick as the MCP
  registry's `target_schema()`).
- `mcp/preset.rs` — `ToolTier`, `allows_tier(preset, tier)`,
  `session_permissions(preset)`. Reused unchanged by the gateway.
- `session/manager.rs::create_session_with_permissions` — explicit permission
  injection for user-granted presets (ADR-011). Gateway-created sessions are
  `SessionOwner::ApiClient { id: <connection-id> }`.
- Event buses (`automation/events.rs`, `session/events.rs`) support subscribe
  only — no unsubscribe. Therefore the gateway owns **one global fan-out pump**
  subscribed once at startup, dispatching into per-connection channels that are
  removed on disconnect. Never subscribe per connection.
- `tokio-tungstenite 0.24` is already a dependency (client side); its acceptor
  covers the server role. Zero new crates.
- External facts verified August 2026:
  - `chromium.connectOverCDP` attaches to an existing Chromium over CDP — works
    against Keres' existing `--remote-debugging-port`, but bypasses Keres
    sessions/permissions/audit entirely (stage11.md §61 forbids treating that
    as the compatibility layer).
  - Playwright drives stock Firefox over WebDriver BiDi via hidden experimental
    `moz-firefox` channels (~92 % of its own core suite passing, July 2026),
    but those paths are **launch-based**; there is no public attach-to-running-
    browser-over-BiDi API.
  - Camoufox's official automation surface is **Juggler over stdio pipes**
    (`--juggler-pipe`, fds 3/4): launch-only by design; whoever holds the pipe
    owns the browser lifecycle. Incompatible with attaching to a Keres-managed
    running runtime.

Conclusion: the governed gateway is the *only* path that can cover Chromium,
Gecko, and Camoufox uniformly under one security model.

---

## Phase A — Module Foundation (`src-tauri/src/gateway/`)

- `mod.rs` — constants: pinned protocol version (`KERES_GATEWAY_V1`), max
  message bytes (2 MB inbound cap; snapshots/screenshots flow outward),
  concurrency cap (4 in-flight operations across all connections, mirroring
  MCP's SERVER_BUSY posture), keyring credential id (`gateway::local`),
  server name, default port (9379).
- `auth.rs` — thin wrapper reusing `mcp::auth::{generate_token,
  constant_time_eq, bearer_token}`; `TokenService` gains a parameterized
  credential id + label constructor (additive; MCP keeps its current
  constructor behavior). Gateway tokens live under their own keyring entry so
  rotation of one surface never silently breaks the other.
- `protocol.rs` — envelope types (serde, camelCase on the wire):
  - Client frames: `{type:"request", id, method, params}` and
    `{type:"cancel", actionId}`.
  - Server frames: `{type:"response", id, ok:true, result}` /
    `{type:"response", id, ok:false, error:{code, message, category, details}}`
    carrying the structured `KeresErrorDto`; `{type:"event", channel, payload}`.
  - Methods: `connect {profileId}`; `sessions.list`; `pages.list {sessionId}`;
    `page.create` / `page.close {sessionId[, pageId]}`; `session.close
    {sessionId}`; `profiles.list`; `profile.launch` / `profile.stop
    {profileId}` (privileged); `automation.execute {request: AutomationRequest}`
    ; `automation.capabilities {sessionId}`; `automation.cancel {actionId}`;
    `connection.info`.
- `core.rs` — `GatewayCore` over `Arc<dyn ToolBackend>`:
  - Connection registry keyed by gateway-allocated connection ids; each
    connection tracks the session ids it owns.
  - `connect` mirrors the MCP `browser_open` semantics exactly: never adopt
    desktop-user sessions (privilege guard), attach idempotently to
    ApiClient-owned ones, launch when needed, bind preset permissions via
    `create_session_with_permissions`, auto-create the first page.
  - Tier enforcement: pure function `operation_tier(&AutomationOperation) ->
    ToolTier` classifying observation ops Safe, navigation/input/waits/dialogs/
    batch Standard, evaluate/cookies/storage Advanced. Enforced at call time
    against the live preset (defense in depth — the Automation Manager's own
    permission pipeline remains authoritative underneath).
  - Cancellation map `(connection_id, request_id) -> action_id`;
    disconnect cancels outstanding actions cooperatively (sessions persist).
  - Concurrency guard returns structured `SERVER_BUSY` error.
- `tier.rs` (or inside `core.rs`) — the operation→tier table with unit tests.

## Phase B — WebSocket Transport (`ws.rs`) + Events

- `serve(port, core, tokens, events...) -> GatewayTransport` mirroring
  `mcp/http.rs` lifecycle: tokio `TcpListener` bound `127.0.0.1` only (peer
  address re-checked after accept), tokio-tungstenite acceptor, HTTP upgrade
  request must carry `Authorization: Bearer <token>` — wrong/missing → HTTP
  401 before any frame flows.
- Per connection: reader task feeds frames to `GatewayCore` handlers executed
  off the reactor (blocking waits are by design), writer task drains an mpsc
  outbound channel; message-size caps enforced on both directions; malformed
  frames produce a response-frame error, never a panic.
- Event fan-out pump: ONE subscriber on the automation and session event buses
  (installed when the transport starts), forwarding serialized events into the
  outbound channels of connections whose owned sessions match the event's
  `sessionId`. Channels removed on disconnect; senders to dead channels are
  dropped silently. No bus subscriptions leak.
- Disconnect semantics: remove connection, cancel its in-flight actions,
  keep sessions alive (Keres owns lifecycle; stage11.md §48 semantics).

## Phase C — Config v3, Lifecycle, IPC

- Config schema v2→v3 (additive, `#[serde(default)]`, migration chain accepts
  v1 and v2):
  - `gateway: GatewaySettings { enabled(default true), port(default 9379) }`
  - `developerAccess: DeveloperAccessSettings { showEndpoints(default false) }`
  - Port validation ≥1024; migration validates both sections.
- `gateway_app.rs` mirroring `mcp_app.rs`: `GatewayState` owns the transport,
  applies settings idempotently (preset passthrough, listener start/stop/port
  migration), publishes `<data_dir>/gateway/endpoint.json`
  (`{"port":…,"pid":…}`, no secrets) and clears it on stop. Env override
  `KERES_GATEWAY_ENDPOINT` honored by clients.
- Commands (`commands/gateway.rs`, spawn_blocking off the UI thread):
  `gateway_status`, `gateway_configure`, `gateway_rotate_token`,
  `gateway_reveal_token`, `dev_access_configure`. Status never includes the
  token; reveal is an explicit user action.
- Exit ordering: gateway stop runs beside MCP stop before session/runtime
  shutdown in `RunEvent::ExitRequested`.

## Phase D — `@keres/playwright` Package (`compatibility/playwright/`)

New npm workspace member; zero runtime dependencies (hand-rolled WS client on
Node's built-in `http`+`crypto` for the RFC 6455 handshake — no playwright-core
internals, no bundling of Keres runtime code).

```
compatibility/playwright/
├── package.json          (@keres/playwright, type: module)
├── tsconfig.json
├── src/
│   ├── index.ts          (export { keres })
│   ├── connect.ts        (endpoint/token resolution: params → env → endpoint.json)
│   ├── wsclient.ts       (request/response correlation, event emitter, cancel)
│   ├── errors.ts         (KeresError base; TimeoutError, UnsupportedCapabilityError,
│   │                      PermissionDeniedError, TargetClosedError, ProfileError,
│   │                      ConnectionError — Playwright-familiar names)
│   ├── browser.ts        (Browser: contexts(), newPage(), close() = disconnect)
│   ├── context.ts        (Context: pages(), newPage(), closePage(); Profile ≠ Context rule)
│   ├── page.ts           (Page: goto/back/forward/reload/screenshot/title/url/$/$$ …)
│   ├── locator.ts        (Locator: click/dblclick/fill/type/press/check/uncheck/
│   │                      selectOption/hover/focus/textContent/getAttribute/
│   │                      isVisible/isEnabled/isChecked/waitFor)
│   ├── capabilities.ts   (typed capability matrix fetch)
│   └── internal/         (operation builders mapping onto AutomationOperation JSON)
└── test/                 (vitest suites against an in-process mock gateway)
```

- `keres.connect({ profile, endpoint?, token?, timeoutMs? })`: profile selection
  is explicit and required. Endpoint resolution order: param → env
  `KERES_GATEWAY_ENDPOINT` → `<data>/gateway/endpoint.json`. Token: param → env
  `KERES_GATEWAY_TOKEN` (never read from disk files that could leak it into
  backups).
- Auto-waiting delegates to the Automation API's wait operations and deadlines;
  the package builds **no second waiting engine** (stage11.md §19 rule).
- `browser.close()` closes the connection, not the profile or session
  (documented disconnect semantics). An explicit `disconnect({ stopProfile })
  escape hatch may exist later; not in Tier 1–2.

## Phase E — Mapping, Errors, Timeouts, Cancellation

- Navigation: `goto(url, {waitUntil})` → `Navigate`; back/forward/reload
  direct mappings; result carries url/status/duration.
- Locators: `getByRole/getByText/getByLabel/getByPlaceholder/getByTestId/
  locator(css|xpath)` build typed `Locator`s; actions resolve through
  `ElementTarget::Locator`; snapshot refs stay usable via
  `ElementTarget::Ref` for power users.
- Screenshots: viewport/full-page/element modes map onto the three Keres
  screenshot operations; base64 returned.
- Cookies/storage/downloads/frames/dialogs/events (Tier 2): direct operation
  mappings; events translated from the gateway event stream into Page/Context
  emitter callbacks where supported.
- Errors: every structured `KeresErrorDto` maps to a typed package error;
  `CAPABILITY_UNSUPPORTED` becomes `UnsupportedCapabilityError` carrying
  engine + feature; timeouts map to `TimeoutError` with the original code
  preserved under `cause`.
- Timeouts: caller-supplied deadlines flow into operation `timeout_ms` fields;
  Keres' internal safety timeouts remain authoritative.
- Cancellation: package-side abort maps to a gateway `cancel` frame; gateway
  disconnect cancels outstanding actions.

## Phase F — Developer Access Disclosure (honest, default-off)

- Settings advanced drawer: "Developer access" card — disclosure toggle
  (persisted in config v3), plain-language warning: raw protocol endpoints are
  privileged, bypass Keres session permissions, and are reachable by local
  processes while a browser runs; loopback-only binding is the boundary.
- Runtimes page: when disclosure is enabled, each running runtime row shows
  copyable connection details (CDP URL for Chromium engines, BiDi endpoint for
  Gecko/Camoufox) sourced from existing `runtime_endpoint` data.
- Docs state plainly: vanilla `chromium.connectOverCDP(<cdp-url>)` works
  against Chromium profiles today; there is no equivalent native attach path
  for Gecko/Camoufox (launch-based BiDi channels; Juggler pipes), which is why
  the governed gateway exists.

## Phase G — Tests

- **Rust (+~55):** envelope serde round-trips incl. `AutomationOperation`
  pass-through; tier classification table exhaustive over the enum; token
  service isolation from the MCP credential; core handler suite against a
  `FakeBackend` (connect attach-guard, idempotent reattach, tier enforcement
  per operation, permission errors surfaced, cancel-on-disconnect reaching a
  blocked backend, concurrency cap); full-stack WS integration over real
  sockets (401 missing/wrong token, connect→execute→event→cancel round-trip,
  malformed frames, oversize frames rejected, disconnect cleanup).
- **TS (~25):** wsclient correlation/timeout/error mapping; locator→operation
  builder shapes (JSON equality against golden values); page/context/browser
  behavior against a mock gateway server; endpoint/token resolution order;
  capability-error surfacing.
- **Contract:** one full-stack test running the packaged client against the
  real Rust server with the FakeBackend (Node test spawns nothing; the Rust
  integration test speaks the exact wire protocol the package emits — golden
  frames shared via fixtures).
- **Live gates** (unchanged pattern): `KERES_TEST_PLAYWRIGHT_CHROMIUM=1`,
  `KERES_TEST_PLAYWRIGHT_GECKO=1`, `KERES_TEST_PLAYWRIGHT_CAMOUFOX=1` run the
  identical Tier-1 workflow (navigate → fill → click → evaluate → screenshot →
  cookies) through package → gateway → real engine. Skipped, never fake-success.
  The Camoufox gate doubles as the pending live-validation evidence carried
  since Stage 7A.

## Phase H — Docs

- `decisions/ADR-012-playwright-compatibility.md` — gateway-not-Juggler
  rationale; why raw CDP attach stays a documented escape hatch rather than the
  compatibility layer; Profile ≠ Context rules; developer-access honesty
  framing; one-preset-two-interfaces decision.
- `api/PLAYWRIGHT_API.md` (new) — install/connect guide, method tables,
  wire-protocol reference, error table, machine-readable capability matrix
  (Chromium / Gecko / Camoufox columns × Tier 1–2 rows), version policy.
- `docs/protocols/PLAYWRIGHT.md` → Implemented notes; `docs/ERROR_HANDLING.md`
  (gateway category additions if any); `stages/stage12.md` status flips to
  Implemented with a completion record; `docs/MEMORY.md`.

---

## Camoufox in Stage 12 (explicit)

- **Zero separate adapter**: Camoufox rides the shared BiDi backend
  (`engines/protocol/bidi_session.rs`) exactly as it does for MCP — every
  Tier 1–2 operation works identically through the gateway (ADR-007: variants
  never substitute protocols silently).
- **Why not the official camoufox-python route**: Juggler is a stdio-pipe,
  launch-only protocol; using it would make Playwright the process owner
  (violating the runtime-first rule), bypass profile isolation/network
  configuration, and force Keres to abandon managed runtimes. Recorded in
  ADR-012.
- **Honest capability rows** surface through `automation.capabilities` and the
  generated matrix: network observation unsupported (Chromium-only → typed
  error), PDF unsupported (Tier 3 anyway), `fingerprint.behavior` disclosure
  not representable (`navigator.webdriver` always false). Capability errors
  name the engine — never silent fallbacks, never stock downgrades
  (`ENGINE_VARIANT_UNAVAILABLE` passes through the whole chain).
- **No undetectability claims** anywhere in tool text, package README, or docs
  (AGENTS §4): descriptions speak of consistent browser environments.
- Live gate `KERES_TEST_PLAYWRIGHT_CAMOUFOX=1` exercises the full stack on the
  real variant, completing the validation evidence pending since Stage 7A.

---

## Non-Goals

Stage 12 must not implement:

- Juggler support, or launching browsers *by* Playwright through Keres binaries.
- `@playwright/test` runner integration (fixtures/assertions remain
  Playwright-side); tracing/video/PDF (Tier 3).
- Multiple sessions per runtime (still one active session per runtime;
  concurrent gateway connections attach to shared sessions with independent
  action-id spaces).
- Remote/non-loopback exposure, multi-user ACLs, rate limiting beyond the
  concurrency cap (server/cloud stages).
- Any second permission system: the gateway consumes the same preset →
  `SessionPermissions` machinery as MCP.
- Any fake runtime/success: live behavior requires real engines via gates.

---

## Exit Criteria

Stage 12 is complete when:

- `@keres/playwright` connects to the loopback gateway with explicit profile
  selection; auth is enforced at the handshake; wrong/missing tokens fail fast.
- Sessions created through the gateway carry exactly the user-chosen preset
  permissions; desktop-user sessions are never adopted; disconnect cancels
  in-flight work and leaves sessions/profiles alive.
- Tier 1 operations (connect/page/goto/locator/click/fill/type/press/screenshot/
  text/attribute/wait) work on Chromium, Gecko, and Camoufox wherever the
  engine supports them, through the single Automation API.
- Tier 2 operations (cookies/storage/download-observation/frames/popups/
  dialogs/events) work per the published capability matrix; unsupported cells
  fail with typed `UnsupportedCapabilityError` naming the engine.
- Errors, timeouts, and cancellation translate correctly in both directions;
  no operation outlives its caller.
- The capability matrix is generated by tests, not hand-written prose.
- Hermetic suites green; live gates exercised on demand (Chromium + Gecko +
  Camoufox) with zero fake successes.
- Developer Access disclosure ships default-off with honest warnings; raw
  endpoints are documented as an escape hatch, never as the compatibility
  layer; no undetectability claims anywhere.
- Validation gate grows from 643 Rust + 66 TS with fmt/clippy(-D warnings)/
  lint/typecheck/format/build all green; ADR-012 and companion docs landed.

---

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| Hand-rolled WS server edge cases | tokio-tungstenite (battle-tested crate already in tree) handles framing; hand-rolled surface limited to routing/auth/caps; real-socket integration tests incl. oversized/malformed frames. |
| Playwright API drift | Package implements only Tier 1–2 public API shapes; no playwright-core imports; version-support statement lives in `api/PLAYWRIGHT_API.md`; adapter isolates changes. |
| Scope explosion of Tiers 1–2 | Matrix-driven development; partial support declared honestly instead of half-working features; Tier 3 hard-deferred. |
| Token/secret hygiene | Separate keyring entry (`gateway::local`); token never in endpoint.json/logs/config; redaction list already covers `token`/`authorization`; reveal/rotate mirror MCP UX. |
| Event-bus subscriber leaks | Single pump subscription owned by the transport lifetime; per-connection channels dropped on disconnect (buses have no unsubscribe — documented constraint). |
| Camoufox BiDi quirks resurface | Shared backend already hardened through three live-fix rounds (Stage 10); the new live gate re-proves the whole stack end-to-end. |
| Users assume full Playwright parity | «High-value compatibility, not compatibility theater» (stage11.md §70): matrix + typed unsupported errors keep the contract honest. |
