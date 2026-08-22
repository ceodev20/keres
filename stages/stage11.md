````markdown
# Stage 11 — Native MCP

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 11 — Native MCP)
**Companion docs:** `docs/architecture/MCP_ARCHITECTURE.md`, `docs/protocols/MCP.md`,
`api/MCP_API.md`, `decisions/ADR-011-native-mcp.md`, `docs/ERROR_HANDLING.md`,
`docs/architecture/SESSION_ARCHITECTURE.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | MCP module foundation (`mcp/`: protocol, preset, auth, registry, backend) | Done |
| B | Tool surface (39 tools over Session/Profile/Automation managers) | Done |
| C | Transport-independent server core (`ServerCore`) + hermetic tests | Done |
| D | Loopback HTTP transport (hand-rolled HTTP/1.1, token-gated) | Done |
| E | Stdio proxy (`keres --mcp-stdio`) + endpoint discovery file | Done |
| F | App lifecycle (`McpState`), IPC commands, config schema v2 | Done |
| G | Frontend: Settings → AI access card (`McpCard`, mcpStore) | Done |
| H | Tests (47 new MCP tests incl. live HTTP round-trips) | Done |
| I | Docs + ADR-011 + validation gate | Done |

---

## Objective

Expose the Stage 10 Automation API through a native Model Context Protocol server so
MCP-compatible AI clients can discover and operate Keres browsers. The central rule:

> «MCP is an interface to Keres automation, not a second automation engine.»

```text
MCP Tool → Access preset → Validation → AutomationManager → Session → Runtime → Engine
```

---

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Protocol implementation | **Hand-rolled minimal core** (JSON-RPC 2.0 + initialize/tools-list/tools-call), pinned `2025-06-18`; zero new crates; `rmcp` recorded as fallback if client compatibility fails |
| Transports | **Both**: in-app loopback HTTP on `127.0.0.1:<port>` with bearer token, plus `keres --mcp-stdio` child process acting as a faithful stdio⇄HTTP proxy so all logic stays in-app |
| Tool surface | **Full §76 set**: sessions/profiles/runtime, navigation, interaction, inspection, snapshot/screenshot, evaluate/cookies/storage/network — every tool permission-classified |
| Approvals | Permission presets decide allow/deny now; `APPROVAL_REQUIRED` exists as a structured code path reserved for Stage 23 HITL (no fake flow) |

---

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 10 close; re-verified before editing.

- `automation/manager.rs::execute/capabilities/open_dialogs/cancel` — the single
  browser-control surface every tool wraps; the IPC layer already mapped ~1:1 onto
  future tools.
- `session/` layer enforced one session per runtime, owners, per-owner permissions;
  `SessionOwner::ApiClient` defaulted to observation-only.
- MCP docs (`architecture/MCP_ARCHITECTURE.md`, `protocols/MCP.md`) defined tool
  categories, permission tiers, module layout — still "Planning".
- Cargo deps minimal (no web framework, no MCP SDK); precedent of hand-rolled protocol
  clients (BiDi WS, SOCKS bridge) and std-only entropy (fingerprint seed).
- Camoufox rode the shared `BidiSession`/`AutomationBackend` — engine-neutral tools cover
  it automatically; its relevance was honest capability surfacing plus live gates.
- Validation gate baseline: 592 Rust tests + 61 TS tests.

---

## Phase A — Module Foundation (`src-tauri/src/mcp/`)

- `mod.rs` — constants: pinned protocol version (`2025-06-18`), body cap (2 MB),
  concurrency cap (4), keyring credential id (`mcp::local`), server name.
- `protocol.rs` — JSON-RPC 2.0 envelope types, MCP lifecycle types (initialize/tools),
  content blocks (text/image), `ToolCallResult` with compact JSON serialization,
  stable extension error codes (-32001/-32002/-32003-reserved/-32004). CamelCase serde
  everywhere clients see it (`refId`, `mimeType`, `isError`).
- `preset.rs` — `ToolTier` ordering (Safe < Standard < Advanced < Privileged);
  preset→tier ceilings; preset→`SessionPermissions` mapping (observation baseline shared
  by all presets: snapshots, screenshots, network metadata; escalation per tier).
- `auth.rs` — token generation via the repo's std-only entropy pattern (nanos + pid +
  counter + ASLR anchor → FNV/SplitMix64 → 32 hex chars); storage through the existing
  `CredentialStore` keyring abstraction; constant-time compare; `Bearer` parsing;
  cached verification (keyring I/O never on the request path after warm-up).
- `backend.rs` — `ToolBackend` trait (the seam): list/session/create/close sessions,
  pages, profiles, launch/stop, execute automation, capabilities, cancel. Production
  `ManagerToolBackend` delegates to real managers; hermetic fakes keep every MCP test
  browser-free (same DI pattern as Stage 9/10 factories).
- `registry.rs` — `ToolDef` (name/description/tier/schema/handler fn pointer),
  `ToolError` (JSON-RPC code + message + structured Keres DTO under `data`),
  classification table (`PERMISSION_DENIED`→-32001, capability/variant errors→-32002,
  `APPROVAL_REQUIRED`→-32003), shared `target_schema()` mirroring `ElementTarget`
  serde shape exactly so arguments deserialize without translation.

## Phase B — Tool Surface (`tools.rs`, 39 tools)

- Safe tier: `browser_sessions`, `browser_pages`, `browser_capabilities`,
  `browser_snapshot`, `browser_screenshot`, `browser_get_text`, `browser_get_attribute`,
  `browser_get_url`, `browser_get_title`, `profile_list`, `profile_get`.
- Standard tier: `browser_open`, `browser_close`, `browser_new_page`,
  `browser_close_page`, `browser_navigate`, `browser_back`, `browser_forward`,
  `browser_reload`, `browser_click`, `browser_fill`, `browser_type`, `browser_press`,
  `browser_hover`, `browser_select_option`, `browser_scroll`, `browser_wait`.
- Advanced tier: `browser_evaluate`, cookies ×4, storage ×4, `browser_network_requests`
  (Chromium-only honestly).
- Privileged tier: `profile_launch`, `profile_stop`.
- Design points: optional `pageId` defaults to first ready page; snapshot refs usable as
  click/fill targets unchanged from Stage 10; URL/title reads use zero-element snapshots
  (stay available under observation-only permissions); press without target synthesizes
  KeyDown+KeyUp batch; profile summaries never expose filesystem paths or network config;
  lenient enum parsing (`load`/`LOAD`/`network_idle`).

## Phase C — Server Core (`server.rs`)

- `MessageOutcome::{Respond{body, session_id}, Accepted, Reject{status,error}}`.
- Connection registry keyed by `Mcp-Session-Id`; initialize allocates ids
  (`mcp_<hex>`, std-only entropy) and negotiates protocol version (echo supported,
  else serve pinned latest); everything except initialize requires a known session;
  tools require the `notifications/initialized` flag.
- Authorization: tier filtering at `tools/list`, enforcement re-check at `tools/call`
  against the current preset (defense in depth).
- Cancellation: pre-allocated action id registered per request id;
  `notifications/cancelled` reaches the cooperative cancel flag mid-flight;
  `remove_connection` cancels that connection's outstanding actions (safety-first
  disconnect policy, stage11.md §64).
- Concurrency guard → `-32004 SERVER_BUSY`. Graceful empty answers for
  `resources/list`/`prompts/list` (capabilities not advertised).

## Phase D — Loopback HTTP Transport (`http.rs`)

- Hand-rolled minimal HTTP/1.1 over tokio `TcpListener`, bound `127.0.0.1` only
  (peer loopback re-checked). POST `/mcp` single-message JSON responses; DELETE ends
  sessions; GET/OPTIONS → honest `405` (SSE deferred); chunked encoding rejected
  (`501`); body/header caps (`413`/`431`); idle read timeout.
- Auth gates every method including initialize; wrong/missing token → `401`.
- Handlers run via `spawn_blocking` (waits block by design); handler panic → structured
  `-32603` envelope, connection closed.

## Phase E — Stdio Proxy (`stdio_proxy.rs`)

- Branches before Tauri/logging in `run()` (`--mcp-stdio`) so stdout speaks pure
  JSON-RPC. Newline-delimited framing both ways; faithful forwarder (no logic, no
  caching beyond the session id captured from initialize).
- Discovery: `KERES_MCP_ENDPOINT` env override → `<data_dir>/mcp/endpoint.json`
  (`{"port":…,"pid":…}`, no secrets) written atomically by the app; platform app-data
  resolution mirrors Tauri without Tauri (`APPDATA` / macOS path / XDG).
- Token read directly from the OS keyring; unreachable server → synthesized JSON-RPC
  error preserving the request id (clients fail fast instead of hanging); stdin EOF →
  best-effort `DELETE /mcp` then exit 0.

## Phase F — Lifecycle, IPC, Config v2

- `config` schema v1→v2: `McpSettings { enabled(default true), port(default 9378),
  default_preset(browse_and_interact) }`; additive migration keeps v1 configs intact;
  port validation ≥1024.
- `session::create_session_with_permissions` — explicit permission injection for
  user-granted presets (documented refinement of Stage 9 owner defaults; AGENTS §19).
- `mcp_app.rs::McpState` — idempotent `apply_settings` (preset always; listener
  start/stop/port-migration; endpoint file publish/clear); status snapshot without
  secrets; stop wired into `RunEvent::ExitRequested` before session/runtime shutdown.
- Commands (`commands/mcp.rs`, spawn_blocking off the UI thread): `mcp_status`,
  `mcp_configure` (validates + persists + applies), `mcp_rotate_token`,
  `mcp_reveal_token` (explicit reveal only; rotation hides any shown copy).
- Errors: `ErrorCategory::Mcp` + codes (`MCP_PERMISSION_DENIED`, `MCP_TOOL_NOT_FOUND`
  reserved, `MCP_TRANSPORT_ERROR`, `APPROVAL_REQUIRED` reserved, `MCP_INVALID_ARGUMENT`
  reserved).

## Phase G — Frontend (minimal; full UX is Stage 14)

- Types (`McpAccessPreset`, `McpSettings`, `McpStatus`, `McpUpdates`;
  `ErrorCategory += "MCP"`; `AppConfig.mcp`); `services/mcp.ts`; `stores/mcpStore.ts`.
- `components/McpCard.tsx` in Settings: running/off badge + URL + active connections,
  enable toggle, three-preset choice grid («choose, don't configure»), advanced drawer
  (port apply, show/copy/rotate token, stdio client JSON snippet), dismissible errors.
- Tests mock `services/mcp`; Settings fixture bumped to schema v2 with `mcp` section.

## Phase H — Tests

- **Rust (+51 → 643):** protocol serde/negotiation/content blocks; preset→tier and
  preset→permission matrices; token generation format/uniqueness/persistence across
  service instances/rotation/constant-time compare/Bearer parsing; registry error
  classification; server core end-to-end hermetic suite (initialize negotiation,
  initialized-flag gate, unknown session/method/tool, invalid params, tier filtering +
  call-time enforcement, successful calls shaped as content blocks, capability failure
  carrying the structured DTO, cancellation notification reaching a blocked backend,
  disconnect cleanup); full-stack HTTP integration over real sockets (401s, initialize
  header round-trip, notifications 202, filtered tools/list, 405/404 paths, DELETE then
  404); stdio proxy (flag detection, endpoint env/file resolution via EnvGuard, forward +
  session-header tracking against a one-shot mock server, unreachable-server structured
  error); config migration v1→v2 gaining default `mcp`.
- **TS (+5 → 66):** McpCard render/status, preset save, toggle-off, reveal+rotate
  (token hidden after rotation), error banner dismiss; Settings suite extended.
- Live engine gates remain those of Stage 10 (`KERES_TEST_CHROMIUM=1` /
  `KERES_TEST_GECKO=1` / `KERES_TEST_CAMOUFOX=1`); the MCP layer adds no separate fake
  runtime — hermetic coverage runs against the `ToolBackend` seam, never fake success.

## Phase I — Docs

- `decisions/ADR-011-native-mcp.md` (hand-rolled core; two transports; user-owned
  presets; explicit permission injection; honest local auth model; 1:1 tool mapping;
  deterministic failure/disconnect semantics).
- `docs/architecture/MCP_ARCHITECTURE.md` → Implemented + implementation notes;
  `docs/protocols/MCP.md` → Implemented; new `api/MCP_API.md` (connection guide, tool
  tables per tier, argument shapes, error code table, lifecycle/limits);
  `docs/ERROR_HANDLING.md` (Mcp category + JSON-RPC mapping); `stages/stage11.md` →
  Implemented; `docs/MEMORY.md`.

---

## Camoufox in Stage 11 (explicit)

- Zero separate adapter: every engine-neutral tool covers Camoufox via the shared BiDi
  backend (ADR-007 — variants never substitute protocols silently).
- Honest capability rows surface through MCP: e.g. `browser_network_requests` on
  Camoufox returns `-32002 CAPABILITY_UNSUPPORTED` (Chromium-only observation),
  matching the Stage 10 matrix.
- `browser_open`/`profile_*` expose the profile's engine; an explicitly requested
  Camoufox profile that cannot resolve surfaces `ENGINE_VARIANT_UNAVAILABLE` — never a
  silent stock downgrade.
- `browser_capabilities` and session summaries carry honest `webdriver` disclosure
  (Camoufox always reports false; disclosure setting not representable).
- The pending Camoufox validation evidence (README §6) is exercised at this layer too:
  any MCP tool flow over `KERES_TEST_CAMOUFOX=1` drives the same shared BiDi contract.
- Tool descriptions describe environment consistency, never «undetectability»
  (AGENTS.md §4).

---

## Non-Goals

Stage 11 must not implement:

- Human-in-the-loop approval UX (Stage 23) — `APPROVAL_REQUIRED` stays a code path.
- Per-profile/per-agent ACLs (Stages 16/23) — global user-chosen preset now.
- Task-architecture long-running operations (Stage 24) — automation timeouts/cancellation
  bound everything today.
- Prompts/resources surfaces, SSE streaming responses, remote/non-loopback exposure,
  rate limiting beyond the concurrency cap (server/cloud stages).
- Playwright compatibility (Stage 12), multiple sessions per runtime (Stage 12).
- Any fake runtime/success: live behavior requires real engines via existing gates.

---

## Exit Criteria

Stage 11 is complete when:

- A native MCP server exists inside Keres above the Automation API, never bypassing
  sessions/permissions/isolation.
- Local connections work over loopback HTTP (token-gated) and stdio proxy; discovery is
  automatic; the token never appears in logs/config/command lines/tool results.
- Tool discovery, schemas, and version negotiation work; the full §76 tool set is
  exposed with tier classification and preset filtering/enforcement.
- Session binding and ownership are enforced; desktop-user sessions are never adopted.
- Capability filtering is honest per engine (incl. Camoufox rows); unsupported
  capabilities fail explicitly with `-32002`.
- MCP errors are normalized onto stable extension codes carrying structured Keres
  errors; disconnect behavior is deterministic (cancel in-flight, keep sessions).
- Security boundaries are tested: auth rejection, unknown-session rejection, privilege
  self-elevation refusal, malformed input handling, concurrency guard.
- Desktop hosts the whole implementation; CLI/server reuse `ServerCore` with different
  transports only.
- ADR-011 records the architecture; companion docs updated; validation gate green.

---

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| Hand-rolled HTTP/protocol edge cases | Content-Length-only bodies, loopback bind, caps on headers/bodies/concurrency; full-socket integration tests; `rmcp` escape hatch documented behind `ServerCore`. |
| Client compatibility variance | Pinned spec version with fallback negotiation; stdio proxy covers Claude-style configs; compat checklist lives in `api/MCP_API.md`. |
| Local token threat model | Same-user processes can read the OS keyring (OS design) — documented, not hidden; loopback bind + token excludes other users/remotes; rotation one click away. |
| Full §76 scope | Tools are thin 1:1 wrappers over already-tested `AutomationOperation`s; no browser logic in the MCP layer. |
| Runaway agents | Bounded concurrent executions (`SERVER_BUSY`), wait deadlines from Stage 10, disconnect cancels in-flight actions. |
| Preset misunderstanding | Three named choices with plain-language hints; enforcement is server-side regardless of what the client claims. |
````
