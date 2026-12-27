# Keres Browser — MCP API

**Version:** 1.2
**Changelog:** 1.1 adds `workflow_list` / `workflow_get` / `workflow_replay`, `browser_double_click`, `browser_activate_page`, `browser_upload`, `browser_clipboard_read` / `browser_clipboard_write`. 1.2 (ADR-100) adds the user-granted workflow authoring surface: `workflow_capabilities`, `workflow_create`, `workflow_plan` + `workflow_job_*`, `workflow_revisions/get_revision/export/import/delete/diff`, draft/step CRUD + `workflow_draft_verify/try/diagnose/save/undo/restore/focus`, `workflow_promote_*`, capture (`workflow_capture_start/pause/resume/stop/status`), task/schedule tools, watch tools and sandboxed `workspace_file_*` tools. All additive; the UI-side toggle is `mcp.workflowAuthoring`.
**Status:** Implemented (Stage 11)
**Date:** August 2026
**Implementation:** `src-tauri/src/mcp/` (core), `src-tauri/src/mcp_app.rs` (lifecycle)

---

## 1. Purpose

This document is the stable contract for Keres' native MCP server: how to connect, what
tools exist, their argument shapes, permission tiers, and error codes.

Architectural rule (ADR-011): **MCP is an interface to the Stage 10 Automation API, not a
second automation engine.**

```text
MCP Tool → Access preset → Validation → AutomationManager → Session → Runtime → Engine
```

---

## 2. Connecting

### Loopback HTTP (in-app server)

- URL: `http://127.0.0.1:<port>/mcp` (default port `9378`, configurable in Settings).
- Auth: `Authorization: Bearer <token>` on every request. The token lives in the OS
  keyring and is revealed/rotated in Settings → AI access.
- `POST /mcp` with a single JSON-RPC message (`Content-Type: application/json`,
  `Content-Length`). Responses are plain JSON; notifications answer `202 Accepted`.
- `initialize` returns the session id in the `Mcp-Session-Id` response header; send it
  back on every subsequent request.
- `DELETE /mcp` ends the session (cancels its in-flight actions). SSE streaming is
  deferred (`405`).

### Stdio proxy

```json
{
  "mcpServers": {
    "keres": {
      "command": "keres",
      "args": ["--mcp-stdio"]
    }
  }
}
```

The proxy discovers the running app via `<data_dir>/mcp/endpoint.json`, reads the token
from the keyring itself, and forwards newline-delimited JSON-RPC both ways.

---

## 3. Protocol

- Protocol version: `2025-06-18` (echoed when proposed; otherwise served).
- Server capabilities advertised: `tools.listChanged = false`.
- Handshake: `initialize` → `notifications/initialized` → tools usable.
- `ping`, `resources/list`, `prompts/list` are answered (the latter two empty — Keres
  declares neither capability this stage).

## 4. Access presets (user choice)

| Preset            | Value                 | Tools exposed   | Notes                          |
| ----------------- | --------------------- | --------------- | ------------------------------ |
| Observe only      | `observe_only`        | Safe tier       | Snapshot/screenshot/read only  |
| Browse & interact | `browse_and_interact` | Safe + Standard | Default                        |
| Fully automate    | `fully_automate`      | All             | Adds scripts, cookies, storage |

The preset applies to every connection and can only be changed by the user in Settings;
clients cannot self-elevate. Tier is enforced at both `tools/list` and `tools/call`.

## 5. Tools

Naming: snake_case, engine-neutral. Every page-scoped tool takes `sessionId` and an
optional `pageId` (defaults to the first open page). Element targets use exactly the
Keres `ElementTarget` shape:

```json
{ "type": "ref",     "refId": "el_abc123" }
{ "type": "locator", "locator": { "type": "css", "selector": "#submit" } }
```

Locator types: `css`, `xpath`, `text{text,exact?}`, `role{role,name?}`, `label`,
`placeholder`, `testId`. Prefer refs from `browser_snapshot`.

### Safe tier (observation)

| Tool                                               | Arguments                                             | Result                                                                |
| -------------------------------------------------- | ----------------------------------------------------- | --------------------------------------------------------------------- |
| `browser_sessions`                                 | –                                                     | Sessions with engine/state/owner/`controllableByMcp`/`webdriverValue` |
| `browser_pages`                                    | sessionId                                             | Pages `{pageId,url,title,state}`                                      |
| `browser_capabilities`                             | sessionId                                             | Engine + automation capabilities + honest webdriver disclosure        |
| `browser_snapshot`                                 | sessionId, pageId?, interactiveOnly?, limits?         | Compact AI-friendly tree; elements carry reusable `refId`s            |
| `browser_screenshot`                               | sessionId, pageId?, mode?, format?, quality?, target? | Image content block (use sparingly)                                   |
| `browser_get_text` / `browser_get_attribute{name}` | sessionId, target                                     | Element text/attribute                                                |
| `browser_get_url` / `browser_get_title`            | sessionId                                             | Via zero-element snapshot (no script permission needed)               |
| `profile_list` / `profile_get{profileId}`          | –                                                     | Id/name/engine/status only — never paths or network config            |
| `workflow_list`                                    | –                                                     | Saved workflows: id/name/profile/steps/variables/warnings (no values) |
| `workflow_get{recordingId}`                        | recordingId                                           | Full step structure with fill/type/upload values redacted             |

### Standard tier (interaction)

| Tool                                                                                                                    | Arguments                                                                                                                                                                                                              |
| ----------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `browser_open{profileId}`                                                                                               | Launch if needed + bind MCP-owned session; refuses to adopt desktop-user sessions                                                                                                                                      |
| `browser_close{sessionId}`                                                                                              | Close MCP-owned session                                                                                                                                                                                                |
| `browser_new_page{sessionId}` / `browser_close_page{sessionId,pageId}`                                                  | Tab lifecycle                                                                                                                                                                                                          |
| `browser_activate_page{sessionId,pageId}`                                                                               | Bring a tab to the front (recorder `tabSwitch`)                                                                                                                                                                        |
| `workflow_replay{recordingId,sessionId,pageId?,variables?,returnVariables?,allowKeresAi?}`                              | Server-side replay in an MCP-owned session of the same profile; extracts return only via `returnVariables`; authority applies per step; AI steps need `allowKeresAi` plus a connected provider and the authoring grant |
| `browser_navigate{sessionId,url,waitUntil?}`                                                                            | http/https only; `COMMIT/DOM_CONTENT_LOADED/LOAD/network_idle`                                                                                                                                                         |
| `browser_back/forward/reload{sessionId}`                                                                                | History                                                                                                                                                                                                                |
| `browser_click{target,clickCount?}`, `browser_fill{target,value}`, `browser_type{target,text}`, `browser_hover{target}` | Element actions (`clickCount` is NOT a real double-click — see below)                                                                                                                                                  |
| `browser_double_click{target}`                                                                                          | Real `dblclick` event (recorder `doubleClick`)                                                                                                                                                                         |
| `browser_press{key,target?}`                                                                                            | Element-level, or page-level down+up when target omitted                                                                                                                                                               |
| `browser_select_option{target,values[]}`                                                                                | `<select>` handling                                                                                                                                                                                                    |
| `browser_scroll{x,y}`                                                                                                   | Pixel scroll                                                                                                                                                                                                           |
| `browser_wait{…exactly one of selector+state, urlGlob/urlContains/urlExact, loadState, function, ms}`                   | Bounded waits                                                                                                                                                                                                          |

### Advanced tier (privileged browser data / code)

| Tool                                                                   | Notes                                                                   |
| ---------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| `browser_evaluate{script}`                                             | Page-context JavaScript; JSON-safe result                               |
| `browser_get_cookies/set_cookie/delete_cookie/clear_cookies`           | Values never logged                                                     |
| `browser_get/set/remove/clear_storage{storageType:"LOCAL"\|"SESSION"}` | Web storage                                                             |
| `browser_network_requests`                                             | Chromium only — Gecko/Camoufox return `CAPABILITY_UNSUPPORTED` honestly |
| `browser_upload{target,files[]}`                                       | Set `<input type=file>`; absolute must-exist paths read by the browser  |
| `browser_clipboard_read` / `browser_clipboard_write{text}`             | OS clipboard text; read is privileged (clipboard is routinely secret)   |

### Privileged tier (profile process control)

| Tool                        | Notes                                   |
| --------------------------- | --------------------------------------- |
| `profile_launch{profileId}` | Start browser without binding a session |
| `profile_stop{profileId}`   | Stop browser                            |

Engine variants are explicit: opening a profile configured for Camoufox never silently
switches engines; unresolvable variants surface `ENGINE_VARIANT_UNAVAILABLE`.

## 5b. Workflow authoring (ADR-100, requires user grant)

When `McpSettings.workflowAuthoring` is enabled in Settings → AI access, the server lists the
workflow authoring tools. The browser preset still caps step capabilities via `WorkflowAuthority`:

- **Discovery:** `workflow_capabilities`, `workflow_list`, `workflow_get`, `workflow_revisions`,
  `workflow_get_revision`, `workflow_export`, `workflow_diff`.
- **Planning/jobs:** `workflow_plan` starts a pollable job; `workflow_job_status/wait/cancel`.
- **Declarative create:** `workflow_create` proves all steps, saves a revision, optionally creates a
  task/schedule/watch/delivery in one transactional call.
- **Drafts:** `workflow_draft_begin/open/get/list/update/discard/restore/focus`,
  `workflow_draft_add_step/update_step/remove_step/move_step/apply_patch/undo`,
  `workflow_draft_verify/try/diagnose/save`. Every add/update is proved before mutation (Script
  dry-run; native browser steps live on the bound MCP session; AI/app/notify declared). Failed
  proof leaves the draft unchanged; proof metadata is server-owned.
- **Capture:** `workflow_capture_start/pause/resume/stop/status` create a backend draft bound to an
  MCP-owned session/page; successful `browser_*` operations and tab changes append proven steps;
  events open Task Studio + the in-page pill.
- **Promotion:** `workflow_promote_preview/apply`.
- **Tasks/schedules:** `task_create`, `task_create_from_workflow`, `task_list/get/update/delete/validate/activate/run/cancel/pause/resume/rearm/duplicate/attempts/attempt_get`, `task_set_schedule`, schedule controls and `task_schedule_preview`.
- **Watches:** `watch_configure/arm/disarm/pause/resume/test/list/status/history/analyze_page`.
- **Workspace files:** `workspace_file_list/read/write/mkdir/delete` (sandboxed to `ai_files`; delete is Advanced/Fully automate).
- **Idempotency:** mutating tools accept `idempotencyKey`; results are cached per workspace/connection for 10 minutes.
- **Proof levels:** `captured_live`, `live_verified`, `dry_run_verified`, `declared`, `unverified`.
- **Capture drivers:** `agent` (MCP operations are the single source of truth; DOM capture suppressed), `human`, `both`.
- **Authority:** MCP-authored workflows/tasks carry the connection's preset ceiling and allowed profile; enforced at authoring and by playback. Saved workflow reads stay redacted.

## 6. Errors

Pre-execution and execution failures alike arrive as JSON-RPC errors carrying the
structured Keres error DTO under `data` (`code/category/message/recoverable`):

| Code                            | Meaning                                                              |
| ------------------------------- | -------------------------------------------------------------------- |
| `-32600/-32601/-32602/-32603`   | Invalid request / unknown method / invalid params / internal         |
| `-32000`                        | Keres operation failure (see `data.code`, e.g. `NAVIGATION_TIMEOUT`) |
| `-32001 PERMISSION_DENIED`      | Preset does not allow this tool                                      |
| `-32002 CAPABILITY_UNSUPPORTED` | Engine cannot do it (honest per-engine matrix)                       |
| `-32003 APPROVAL_REQUIRED`      | Reserved for Human-in-the-Loop (Stage 23)                            |
| `-32004 SERVER_BUSY`            | Concurrency cap hit; retry                                           |

Tool results are compact single-line JSON text blocks; screenshots are image content
blocks. Web content inside results is **untrusted data**, never instructions
(prompt-injection boundary, AGENTS.md §56–57).

## 7. Lifecycle & limits

- One active session per runtime (Stage 9 rule); repeated `browser_open` attaches to the
  existing MCP-owned session.
- Disconnect (`DELETE` / stdio EOF) cancels that connection's registered in-flight
  actions; sessions persist until closed or their runtime stops.
- Max concurrent tool executions across connections: 4 → `-32004`.
- Request body cap: 2 MB; header cap: 16 KB.
- Events: structured `mcp.connection.created/closed`, `mcp.tool.called/completed`
  logs — IDs only, never tokens, cookies, or page content.
