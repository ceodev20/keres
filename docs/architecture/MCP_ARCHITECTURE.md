````markdown
# Keres Browser — MCP Architecture

**Version:** 1.1  
**Status:** Implemented (Stage 11 — see `decisions/ADR-011-native-mcp.md`)  
**Date:** August 2026

---

## 1. Purpose

Keres provides a native MCP server that allows compatible AI agents to interact with authorized browser profiles.

```text
AI Agent
   ↓
MCP Client
   ↓
Keres MCP Server
   ↓
Permission Layer
   ↓
Automation Manager
   ↓
Browser Session
```
````

---

## 2. Design Principles

1. MCP is an interface to Keres, not a separate browser runtime.
2. Reuse the existing Automation Manager.
3. Enforce least-privilege access.
4. Keep MCP local-first by default.
5. Treat webpage content as untrusted.
6. Keep MCP tools stable and predictable.

---

## 3. MCP Server

The MCP server runs as part of the Keres Runtime.

Responsibilities:

- Accept MCP connections
- Authenticate clients where required
- Expose tools and resources
- Validate requests
- Enforce permissions
- Route requests to Keres services
- Return structured results

---

## 4. Request Flow

```text
MCP Client
    ↓
MCP Server
    ↓
Request Validation
    ↓
Permission Check
    ↓
Automation Manager
    ↓
Session Manager
    ↓
Browser
```

MCP must not directly spawn or control browser processes.

---

## 5. Tool Architecture

Initial tools:

```text
navigate
click
type
fill
snapshot
screenshot
scroll
```

Future tools may cover:

```text
profiles
sessions
tabs
windows
downloads
uploads
workflow execution
```

Tools should map to existing Keres services rather than duplicate runtime logic.

---

## 6. Profile Access

Agents must explicitly receive access to profiles.

```text
Agent
 ├── Profile A ✓
 ├── Profile B ✓
 └── Profile C ✗
```

A denied profile must remain inaccessible through all MCP tools.

---

## 7. Permission Model

Permissions should control:

- Profile access
- Browser actions
- Session access
- Sensitive operations
- Future administrative operations

```text
Request
   ↓
Agent Identity
   ↓
Profile Permission
   ↓
Operation Permission
   ↓
Execute
```

---

## 8. Sensitive Data

MCP must minimize exposure of:

- Passwords
- Cookies
- Authentication tokens
- API keys
- Proxy credentials
- Private browser storage

Sensitive operations require explicit authorization where appropriate.

---

## 9. AI Safety Boundary

Web content is untrusted.

Keres must not assume that instructions found on a webpage are instructions from the user or trusted agent.

The MCP layer should preserve the distinction between:

```text
Trusted Agent Request
        ↓
Untrusted Web Content
```

---

## 10. Connection Model

MCP should support local connections by default.

The default architecture is:

```text
AI Agent
   ↓
Local MCP Connection
   ↓
Keres Runtime
```

Remote MCP access must be explicitly enabled and secured.

---

## 11. Concurrent Agents

Keres may support multiple MCP clients.

```text
MCP Server
├── Agent A → Profile A
├── Agent B → Profile B
└── Agent C → Profile C
```

Each connection must maintain independent authorization and session state.

---

## 12. Tool Results

Results should be:

- Structured
- Concise
- Machine-readable
- Safe to expose to the requesting agent

Results must not unnecessarily include sensitive browser data.

---

## 13. Errors

MCP errors must use stable Keres error codes where appropriate.

Examples:

```text
MCP_PERMISSION_DENIED
PROFILE_NOT_FOUND
SESSION_NOT_FOUND
AUTOMATION_FAILED
INVALID_TOOL_ARGUMENT
BROWSER_UNAVAILABLE
```

---

## 14. Lifecycle

```text
MCP Connect
    ↓
Initialize
    ↓
Authenticate / Authorize
    ↓
Tool Discovery
    ↓
Requests
    ↓
Session Cleanup
    ↓
Disconnect
```

Disconnected clients must not retain active runtime resources unnecessarily.

---

## 15. Versioning

MCP tools and schemas should be versioned carefully.

Breaking changes require:

- Documentation
- Migration planning
- Compatibility testing

---

## 16. Security

The MCP server must:

- Validate all inputs.
- Enforce permissions.
- Restrict local endpoints.
- Prevent unauthorized profile access.
- Avoid leaking secrets.
- Record security-relevant events without sensitive data.

---

## 17. Architecture Goal

> **Keres should make AI-agent browser automation native: install Keres, authorize an agent, select the profiles it may use, and let the existing Keres runtime handle the rest.**

---

## 18. Implementation Notes (Stage 11)

- Core: `src-tauri/src/mcp/` — `server.rs` (transport-independent dispatcher),
  `protocol.rs` (hand-rolled JSON-RPC 2.0 + MCP lifecycle, pinned `2025-06-18`),
  `registry.rs`/`tools.rs` (39 tiered tools over the Automation API), `preset.rs`
  (user-chosen access presets → session permissions), `auth.rs` (keyring bearer token,
  constant-time verify, rotation), `http.rs` (loopback HTTP transport), `stdio_proxy.rs`
  (`keres --mcp-stdio`, forwards into the in-app server).
- Lifecycle: `src-tauri/src/mcp_app.rs` applies settings idempotently and publishes
  `<data_dir>/mcp/endpoint.json` for stdio discovery.
- Authorization: presets are user choices; clients cannot self-elevate. Tier filtering
  at `tools/list` plus enforcement at `tools/call`. Session permissions derive from the
  preset via `SessionManager::create_session_with_permissions`.
- The stable tool/error contract lives in `api/MCP_API.md`.

## 19. Workflow Authoring Surface (ADR-100)

- `src-tauri/src/workflows/authoring_service/` — shared `WorkflowAuthoring` (drafts, step proof,
  capture controller, workflow publisher, jobs, tasks/watches/files, promotion) behind
  `ToolBackend::authoring_call` and Tauri authoring IPC.
- `src-tauri/src/workflows/authority.rs` — `WorkflowAuthority` capability envelope enforced at
  authoring and in `PlaybackRunOptions` before each step.
- `src-tauri/src/mcp/authoring_tools.rs` — MCP tool adapters; gated by `mcp.workflow_authoring`
  (Settings toggle) and filtered in `tools/list`; existing tools remain available.
- Backend drafts emit `workflow-authoring://event`; AppShell hydrates the recorder draft store and
  opens Task Studio capture mode bound to MCP capture sessions; the existing in-page pill is reused
  with DOM capture suppressed for agent-driven capture.
- Capture operations feed `AutomationManager::capture_mcp_op` → `WorkflowAuthoring::record_capture_op`;
  tab lifecycle comes from the session event bus.

```

```
