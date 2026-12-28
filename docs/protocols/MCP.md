# Keres Browser — MCP

**Version:** 1.4  
**Status:** Implemented (Stage 11 — see `api/MCP_API.md` and `decisions/ADR-011-native-mcp.md`)  
**Date:** December 2026
**Changelog:** 1.4 adds always-visible authoring tools with call-time grant enforcement, `system_status`, `system_logs`, `system_help`, and `task_studio_state`; replay/try responses include warning and step-fix diagnostics; sign-in/email errors are specific. 1.2 added `workflow_list` / `workflow_get` / `workflow_replay`, `browser_double_click`, `browser_activate_page`, `browser_upload`, clipboard tools, and capture warnings. 1.3 removes OS clipboard tools from MCP, adds read-only `browser_session`, `browser_downloads`, and `browser_wait_for_download`, restricts `browser_upload` to workspace-relative files, and documents local watch/PWA notification behavior. `browser_open` is the automation entry point (`profile_launch` is desktop-only and creates no MCP session).

---

## 1. Purpose

MCP.md defines Keres' native Model Context Protocol integration.

Keres provides a built-in MCP server so AI agents can control browser profiles without users manually configuring Playwright, Puppeteer, CDP, or WebDriver connections.

---

## 2. Core Principle

> Keres should be an MCP-native browser platform, not a browser that happens to expose MCP.

The user should be able to:

```text
Install Keres
    ↓
Create Profile
    ↓
Launch Profile
    ↓
Connect AI Agent
    ↓
Use Browser
```
````

No manual browser-driver configuration should be required.

---

## 3. Architecture

```text
AI Agent
   │
   │ MCP
   ▼
Keres MCP Server
   │
   ▼
MCP Tool Router
   │
   ▼
Automation Manager
   │
   ▼
Engine Adapter
   │
   ├── Chromium → CDP
   │
   └── Gecko → BiDi
   │
   ▼
Browser Session
```

---

## 4. Supported Agents

Keres should be compatible with MCP clients that support standard MCP connections.

Examples may include:

- Claude
- Cursor
- OpenClaw
- Custom MCP clients
- Internal AI agents

Keres should not implement agent-specific browser APIs.

---

## 5. Transport

The initial implementation should prioritize local MCP communication.

Preferred transport:

```text
AI Agent
   ↓
Local MCP Connection
   ↓
Keres MCP Server
```

Possible transports:

```text
STDIO
Local HTTP
Local network transport
```

The transport layer must remain independent from browser automation.

---

## 6. Local-First Design

By default:

```text
AI Agent
   ↓
127.0.0.1
   ↓
Keres
   ↓
Local Browser
```

Keres should not require a cloud service for browser automation.

---

## 7. MCP Server Lifecycle

The MCP server is managed by Keres.

```text
Keres Starts
    ↓
MCP Server Starts
    ↓
Server Ready
    ↓
Agent Connects
    ↓
Tools Available
```

When Keres shuts down:

```text
MCP Server
    ↓
Graceful Shutdown
```

---

## 8. Tool Architecture

MCP tools should map to Keres' automation abstraction.

```text
MCP Tool
   ↓
Tool Handler
   ↓
Automation API
   ↓
Engine Adapter
```

MCP handlers must not directly call CDP or BiDi.

---

## 9. Core Tools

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

---

## 10. Profile Tools

Keres may expose:

```text
list_profiles
get_profile
create_profile
update_profile
delete_profile
launch_profile
close_profile
```

Profile management tools should enforce Keres permissions and isolation rules.

---

## 11. Session Tools

```text
list_sessions
get_session
close_session
```

A session represents one active browser instance.

---

## 12. Navigation

Conceptually:

```text
navigate({
  session_id,
  url
})
```

The tool should return useful navigation state without exposing unnecessary engine details.

---

## 13. Interaction

Core interaction tools:

```text
click
type
fill
scroll
```

Example:

```text
click({
  session_id,
  selector
})
```

Selectors and element references should be handled consistently across engines.

Concrete interaction tools also include `browser_double_click` (a real
`dblclick` event — `browser_click`'s `clickCount` is only a low-level count
and is not a double-click on every engine), `browser_activate_page` (bring a
tab to the front, Standard tier), `browser_upload` (set an
`<input type=file>`; absolute, must-exist paths read by the browser process;
Advanced tier), and `browser_clipboard_read` / `browser_clipboard_write`
(OS clipboard text; Advanced tier — clipboard content is routinely secret).

---

## 14. Snapshot

`snapshot` provides the agent with a structured representation of the current page.

```text
Page
├── URL
├── Title
├── Elements
├── Text
└── Interactive Targets
```

The format should be engine-neutral.

---

## 15. Screenshot

`screenshot` captures the current browser viewport.

The result should be usable by multimodal AI agents.

---

## 16. Element References

Keres should provide stable temporary element references where practical.

```text
element_1
element_2
element_3
```

Example:

```text
snapshot()
    ↓
element_7
    ↓
click(element_7)
```

References must be scoped to the appropriate session/page.

---

## 17. Batch Actions

Keres may provide:

```text
batch
```

Example:

```text
batch([
  navigate(...),
  click(...),
  fill(...),
  click(...)
])
```

Batch operations should support controlled execution and structured failure reporting.

---

## 18. Browser State

The MCP server should expose only the state necessary for the requested operation.

Possible state:

```text
URL
Title
Pages
Active Page
Viewport
Session State
```

Sensitive browser data should not automatically be exposed.

---

## 19. Cookies and Storage

Cookie and storage access should be treated as privileged operations.

Possible tools:

```text
get_cookies
set_cookie
clear_cookies
get_storage
```

These should not be enabled by default unless required.

---

## 20. Network Tools

Advanced network tools may include:

```text
get_network_requests
inspect_request
block_request
```

Availability depends on engine/provider capabilities.

Unsupported capabilities must return structured MCP errors.

---

## 21. Downloads

Possible tools:

```text
list_downloads
get_download
```

File access must respect Keres security policies.

---

## 22. JavaScript Evaluation

An advanced tool may expose:

```text
evaluate
```

This is a privileged operation.

It must not be enabled automatically for every agent configuration.

---

## 23. Tool Permission Model

Keres should support permission levels.

```text
Safe
Standard
Advanced
Privileged
```

Example:

```text
Safe
├── snapshot
├── screenshot
└── navigation

Standard
├── click
├── type
├── fill
└── scroll

Advanced
├── evaluate
├── network controls
└── downloads

Privileged
├── profile management
├── cookies
└── storage
```

---

## 24. User Approval

Sensitive MCP operations may require user approval.

Example:

```text
Agent requests:
Delete Profile

        ↓

Keres
"Allow this action?"

[Allow] [Deny]
```

Approval requirements should be configurable.

---

## 25. Agent Authentication

Local MCP connections should be authenticated or bound to the local user session where appropriate.

Keres must not expose unrestricted browser control to arbitrary local processes.

---

## 26. Remote MCP

Remote browser control is disabled by default.

If enabled:

```text
Agent
  ↓
Authenticated Connection
  ↓
Keres MCP Server
```

Remote access must require explicit configuration and strong authentication.

---

## 27. Session Isolation

Every MCP-controlled browser session must have:

```text
Session ID
Profile ID
Engine
Runtime
Automation Connection
```

Example:

```text
Agent
 ├── Session A → Profile A → Chromium
 ├── Session B → Profile B → Chromium
 └── Session C → Profile C → Gecko
```

An agent must not accidentally operate on another session.

---

## 28. Concurrent Sessions

Keres must support multiple independent sessions.

```text
MCP Server
│
├── Session A
├── Session B
├── Session C
└── Session D
```

Each session has independent browser state.

---

## 29. Session Ownership

Each session should have an owner:

```text
session_id
agent_id
profile_id
created_at
```

An agent should only access sessions it owns unless explicitly authorized.

---

## 30. Engine Independence

MCP must not expose:

```text
CDP commands
BiDi commands
Chromium internals
Gecko internals
```

as the primary interface.

Instead:

```text
MCP
 ↓
Keres Automation API
```

This allows the same agent workflow to work across engines.

---

## 31. Engine Capability Handling

Before executing an operation:

```text
MCP Request
    ↓
Session
    ↓
Capability Check
    ↓
Supported?
 ┌──┴──┐
Yes   No
 ↓     ↓
Run   MCP Error
```

---

## 32. Structured Errors

Errors should contain:

```text
code
message
operation
session_id
recoverable
```

Example:

```json
{
  "code": "CAPABILITY_UNAVAILABLE",
  "message": "This operation is not supported by the active engine.",
  "operation": "network_interception",
  "recoverable": true
}
```

Do not expose internal paths, secrets, or implementation details.

---

## 33. Timeouts

Every MCP operation must have a timeout.

```text
Request
   ↓
Timeout
   ↓
Cancel Operation
   ↓
Return Structured Error
```

Timeouts should be configurable.

---

## 34. Cancellation

Long-running operations must support cancellation.

Example:

```text
Agent
  ↓
Navigate
  ↓
Cancel
  ↓
Keres
  ↓
Abort Operation
```

Cancellation must not leave the browser session in an inconsistent state.

---

## 35. Event Architecture

Keres may expose session events:

```text
session_started
session_closed
page_created
page_closed
navigation_started
navigation_completed
download_started
download_completed
browser_crashed
```

Events should remain engine-neutral.

---

## 36. MCP Resources

Keres may expose read-only resources for:

```text
Profile Information
Session Information
Browser State
Page State
Capabilities
Diagnostics
```

Resources must follow the same permission model as tools.

---

## 37. MCP Prompts

Keres may provide optional MCP prompts for common workflows.

Examples:

```text
browser_research
website_testing
form_completion
page_extraction
```

Prompts should remain optional and must not hide dangerous actions.

---

## 38. Natural Language Automation

Keres does not need its own proprietary AI model.

Instead:

```text
User
 ↓
AI Agent
 ↓
MCP
 ↓
Keres
 ↓
Browser
```

Example:

> "Open the website and find the latest pricing."

The agent decides which MCP tools to call.

---

## 39. Workflow Execution

A typical workflow:

```text
User Request
     ↓
AI Agent
     ↓
navigate
     ↓
snapshot
     ↓
click
     ↓
fill
     ↓
snapshot
     ↓
screenshot
```

Keres remains the execution layer.

Recorded workflows are callable skills over the same interface, so an agent
replays what is already known instead of re-driving every step:

```text
workflow_list        # Safe: id, name, profile, step count, variables, warnings (never values)
workflow_get         # Safe: full step structure with fill/type/upload values redacted
workflow_replay      # Standard: server-side replay inside an MCP-owned session
```

`workflow_replay` boundaries:

- The session must be MCP-owned and its profile must match the recording's
  profile; anything else is refused, never silently adopted.
- Deterministic fast replay: per-step resilience and restarts apply, but no
  model repair — the outcome reports `completed/total`, `failedStep` +
  `error`, `repaired/skipped/restarted` counts, and the recording's fidelity
  warnings for the agent to work with.
- `variables` seeds workflow inputs; only the names listed in
  `returnVariables` are returned — extracted values leave the runtime solely
  through that explicit allow-list.
- Workflows containing AI steps are refused (they need a provider-wired
  desktop replay).

MCP auto-record fidelity: runs driven over MCP are saved as replayable
recordings. Pure observers (snapshots, reads) are skipped silently;
state-changing ops with no step form (cookies, storage, routes, dialogs, raw
evaluates, unbound text/keys) are declared as `warnings` on the saved run,
which is then marked `partial` even when the session closed cleanly. History
moves fold to plain-navigate steps tagged `foldedFrom: back|forward|reload`;
a multi-click via `clickCount >= 2` is captured as a real `doubleClick` step;
page-level key batches replay as targetless `press` steps.

---

## 40. Browser Automation vs AI

Keres should not attempt to become a general-purpose AI agent.

Keres provides:

```text
Browser Runtime
+
Automation
+
MCP
```

The external agent provides:

```text
Reasoning
Planning
Natural Language Understanding
```

---

## 41. Playwright Compatibility

Keres should not require Playwright MCP.

Instead:

```text
Traditional
AI Agent
   ↓
Playwright MCP
   ↓
Playwright
   ↓
Browser
```

Keres provides:

```text
Keres-Native
AI Agent
   ↓
Keres MCP
   ↓
Keres Automation
   ↓
Browser
```

This removes the need for users to separately install and configure Playwright for Keres-native workflows.

---

## 42. Optional External Automation

Keres may still support external automation clients.

Possible architecture:

```text
Playwright
    ↓
Keres-Compatible Endpoint
    ↓
Keres Session
```

This should remain optional.

---

## 43. MCP Configuration

Normal users should not edit configuration files.

Preferred:

```text
Keres
 ↓
Settings
 ↓
AI / MCP
 ↓
Enable
```

Keres should generate required configuration automatically where supported.

---

## 44. Agent Connection

Preferred experience:

```text
Keres
   ↓
Connect AI Agent
   ↓
Choose Agent
   ↓
Authorize
   ↓
Connected
```

The user should not need to copy ports, WebSocket URLs, or protocol configuration manually.

---

## 45. Developer Mode

Advanced developers may access:

```text
MCP Endpoint
Transport
Session IDs
Capabilities
Logs
Protocol Diagnostics
```

These remain hidden from the default UI.

---

## 46. MCP Security Boundary

The MCP server is a privileged control interface.

Therefore:

```text
AI Agent
    ↓
MCP Permission Layer
    ↓
Automation Manager
    ↓
Browser
```

The MCP server must never bypass Keres security controls.

---

## 47. Secrets

MCP must not automatically expose:

- Saved passwords
- Authentication tokens
- Proxy credentials
- Session cookies
- Private profile data

Secrets should require explicit authorization.

---

## 48. Proxy Information

Agents should normally receive only:

```text
Proxy Status
Connection Status
```

not:

```text
Proxy Password
Private Credentials
```

unless explicitly authorized.

---

## 49. Profile Protection

An MCP agent must not automatically:

```text
Delete profiles
Export profiles
Copy profile data
Change sensitive profile settings
```

without the required permission.

---

## 50. Audit Events

Privileged MCP actions should generate audit events:

```text
mcp_session_created
mcp_tool_called
mcp_permission_granted
mcp_permission_denied
mcp_privileged_action
mcp_session_closed
```

Logs must avoid sensitive content.

---

## 51. Rate Limits

Keres may limit:

```text
Tool Calls
Concurrent Sessions
Screenshot Frequency
Navigation Frequency
Resource Usage
```

Limits protect the local machine from runaway agents.

---

## 52. Resource Limits

Each session may have:

```text
CPU Limit
Memory Limit
Timeout
Maximum Pages
Maximum Concurrent Actions
```

Limits should be configurable.

---

## 53. MCP Server Failure

If MCP crashes:

```text
MCP Server Failure
      ↓
Browser Sessions Continue
```

where technically possible.

The browser runtime must not depend on MCP remaining alive.

---

## 54. Browser Failure

If the browser crashes:

```text
Browser Crash
    ↓
Session Failure
    ↓
MCP Reports Error
```

The MCP server remains available for other sessions.

---

## 55. MCP Versioning

Keres should version its own MCP tool contracts.

```text
Keres MCP
v1
v2
...
```

Breaking changes must be versioned rather than silently changing existing behavior.

---

## 56. Tool Naming

Tool names should be:

- Short
- Predictable
- Engine-neutral
- Consistent

Example:

```text
browser_navigate
browser_click
browser_type
browser_fill
browser_snapshot
browser_screenshot
browser_scroll
```

---

## 57. Tool Schema

Every tool must define:

```text
Name
Description
Input Schema
Output Schema
Required Permissions
Required Capabilities
Error Codes
```

Schemas must be deterministic.

---

## 58. Output Design

MCP responses should be optimized for agents.

Prefer:

```text
Structured
Compact
Predictable
Machine-readable
```

Avoid unnecessarily large responses.

---

## 59. Snapshot Optimization

Snapshots should avoid sending an entire page when unnecessary.

Keres should support:

```text
Relevant DOM
Interactive Elements
Visible Text
Focused Region
```

This reduces model context usage.

---

## 60. Screenshot Optimization

Keres may support:

```text
Viewport Screenshot
Full Page Screenshot
Element Screenshot
```

The default should be the smallest useful image.

---

## 61. Browser State Synchronization

After actions, Keres should provide enough state for the agent to continue safely.

Example:

```text
click()
   ↓
Action Result
   +
Updated Page State
```

The agent should not need to repeatedly request unnecessary state.

---

## 62. Architecture Directory

```text
mcp/
├── server/
│   ├── server.rs
│   ├── transport.rs
│   └── lifecycle.rs
│
├── tools/
│   ├── navigation.rs
│   ├── interaction.rs
│   ├── snapshot.rs
│   ├── screenshot.rs
│   ├── sessions.rs
│   └── profiles.rs
│
├── resources/
├── prompts/
├── permissions/
├── schemas/
├── errors/
└── tests/
```

Exact structure may evolve.

---

## 63. Responsibility Boundaries

### MCP Server

Owns:

- MCP transport
- Tool registration
- Resource registration
- MCP sessions
- MCP permissions

### Automation Manager

Owns:

- Browser actions
- Browser state
- Session execution

### Engine Adapter

Owns:

- CDP
- BiDi
- Engine-specific communication

### Profile Manager

Owns:

- Profile lifecycle
- Profile data

### Security Manager

Owns:

- Authorization
- Secrets
- Permission enforcement

---

## 64. What MCP Must Not Own

MCP must not own:

- Browser process lifecycle
- Fingerprint generation
- Profile storage
- Engine implementation
- Proxy implementation
- AI reasoning
- Billing

---

## 65. Final Architecture

```text
                         AI Agent
                            │
                            │ MCP
                            ▼
                    ┌─────────────────┐
                    │  Keres MCP      │
                    │     Server      │
                    └────────┬────────┘
                             │
                       Permission
                           Layer
                             │
                             ▼
                    ┌─────────────────┐
                    │  Tool Router    │
                    └────────┬────────┘
                             │
                             ▼
                    ┌─────────────────┐
                    │  Automation     │
                    │     Manager     │
                    └────────┬────────┘
                             │
                    Engine Abstraction
                             │
                ┌────────────┴────────────┐
                │                         │
             Chromium                   Gecko
                │                         │
               CDP                      BiDi
                │                         │
                └────────────┬────────────┘
                             │
                     Browser Sessions
                             │
                ┌────────────┼────────────┐
                │            │            │
             Profile A    Profile B    Profile C
```

---

## 66. Architectural Goal

> **An AI agent should be able to use Keres as a browser through MCP without the user installing, configuring, or understanding browser automation infrastructure.**

The MCP layer should prioritize:

1. Native integration.
2. Zero-config onboarding.
3. Engine independence.
4. Profile isolation.
5. Permission boundaries.
6. Structured tool contracts.
7. Concurrent sessions.
8. Efficient agent context usage.
9. Local-first operation.
10. Compatibility with standard MCP clients.

> **The agent brings the intelligence. Keres provides the browser.**

```

```
