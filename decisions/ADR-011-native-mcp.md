# ADR-011 — Native MCP

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 11 — Native MCP
- **Related:** `docs/architecture/MCP_ARCHITECTURE.md`, `docs/protocols/MCP.md`,
  `api/MCP_API.md`, `decisions/ADR-010-automation-api.md`,
  `decisions/ADR-009-session-architecture.md`, `decisions/ADR-007-engine-variant-and-hardening-policy.md`

---

## Context

Stage 10 delivered the engine-neutral Automation API — the single browser-control system.
Stage 11 must expose it to MCP-compatible AI clients. The governing rule from
`stages/stage11.md`:

> «MCP is an interface to Keres automation, not a second automation engine.»

The design questions were:

1. Hand-roll the protocol or adopt the official Rust SDK (`rmcp`)?
2. Which transports, and where does the server run?
3. How are connections authorized when the central authorization layer does not exist yet?
4. How do presets map onto the Stage 9 permission model without weakening it?
5. What is the local authentication model, stated honestly?

## Decisions

### 1. Hand-rolled minimal protocol core; zero new dependencies

`src-tauri/src/mcp/protocol.rs` implements exactly the JSON-RPC 2.0 envelope and the MCP
methods Keres serves (`initialize`, `tools/list`, `tools/call`, `ping`, graceful empty
answers for `resources/list` / `prompts/list`). One pinned protocol version
(`2025-06-18`) with spec-recommended fallback negotiation. This matches the repo's
zero-dependency precedent (hand-rolled BiDi WebSocket client, SOCKS bridge); `rmcp`
would pull an HTTP framework for one loopback endpoint. Escape hatch: if compatibility
testing against real clients ever fails on protocol details, adopting `rmcp` behind
`ServerCore` is contained (the core is transport-independent).

### 2. One implementation, two transports: in-app loopback HTTP + stdio proxy

All logic lives inside the desktop process ([`ServerCore`], [`ManagerToolBackend`]).

- **Loopback HTTP** (`mcp/http.rs`): minimal hand-rolled HTTP/1.1 over a tokio
  `TcpListener` bound to `127.0.0.1:<port>` only. `POST /mcp` carries single JSON-RPC
  messages (Streamable-HTTP "JSON response mode"); `DELETE /mcp` ends a session;
  `GET /mcp` (SSE) is deferred with an honest `405`. Chunked transfer encoding and
  oversized bodies are rejected.
- **Stdio proxy** (`keres --mcp-stdio`, `mcp/stdio_proxy.rs`): a faithful
  newline-delimited JSON-RPC ⇄ HTTP forwarder so Claude Desktop-style configs work while
  every tool executes in-app. It branches *before* Tauri initializes, so the logging
  plugin can never pollute stdout. Discovery: `<data_dir>/mcp/endpoint.json` written by
  the app (no secrets); token read directly from the OS keyring.

### 3. The access preset is a user choice, never a client choice

The preset («Observe only», «Browse & interact», «Fully automate») lives in config,
changed only through Settings/IPC. Connecting clients cannot self-elevate: tier checks
run at `tools/list` (filtering) **and** `tools/call` (enforcement). Per-profile and
per-agent ACLs remain a forward contract for the central authorization layer (Stage 23).

### 4. Presets override ApiClient defaults explicitly

MCP sessions are owned by `SessionOwner::ApiClient` (Stage 9 defaults: observation
only). `SessionManager::create_session_with_permissions` lets the user-granted preset
supply explicit permissions — a documented, auditable refinement of the Stage 9
contract, not a silent escalation (AGENTS.md §19/§51). Observe-only keeps snapshot +
screenshot + network observation; Browse & interact adds navigate/input/session/page
control; Fully automate adds evaluate/cookies/storage/downloads.

### 5. Local authentication: loopback bind + bearer token in the OS keyring

The token gates local processes: generated with the repo's std-only entropy pattern
(nanos + pid + counter + ASLR address → SplitMix64), stored via the existing
`CredentialStore` keyring abstraction (`com.keres.browser` / `mcp::local`), verified with
a constant-time compare, rotatable from Settings. Residual risk stated honestly:
same-user processes can read the OS keyring by OS design; loopback binding plus the
token still excludes other users and remote machines. Tokens never appear in logs
(`token`/`authorization` are redacted), config files, command lines, or tool results.

### 6. Tool surface maps 1:1 onto AutomationOperation

39 tools (`browser_*`, `profile_*`), each classified Safe / Standard / Advanced /
Privileged. Element targeting reuses `ElementTarget` serde shape verbatim — snapshot
refs (`el_...`) work across engines unchanged. URL/title reads use zero-element
snapshots instead of script evaluation so they stay available under observation-only
permissions. Camoufox needs no adapter: shared BiDi backend covers it; unsupported
capabilities surface as structured `-32002 CAPABILITY_UNSUPPORTED` (e.g. network
observation on Gecko/Camoufox); explicit Camoufox profiles never silently downgrade
(`ENGINE_VARIANT_UNAVAILABLE` passes through); `browser_capabilities` reports honest
`navigator.webdriver` disclosure per engine.

### 7. Deterministic failure and disconnect semantics

Pre-execution failures (validation, permissions, capabilities) → JSON-RPC errors with
stable extension codes (-32001/-32002/-32003-reserved) carrying the structured Keres
error DTO. Execution failures → same envelope with `-32000` + DTO, preserving
`code/category/recoverable`. Disconnect policy is safety-first: removing a connection
cooperatively cancels its registered in-flight actions; sessions themselves persist
(owned by the application, not the transport). Concurrency guard bounds simultaneous
tool executions (`SERVER_BUSY -32004`).

## Consequences

- Desktop and (future) CLI/server share `ServerCore`; only transports differ.
- `APPROVAL_REQUIRED` exists as a code path but no approval flow ships until Stage 23.
- SSE/streaming responses, prompts, resources, and rate limiting beyond the concurrency
  cap are deferred with honest capability reporting today.
