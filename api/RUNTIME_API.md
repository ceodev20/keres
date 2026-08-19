````markdown
# Keres Browser — RUNTIME_API

**Version:** 1.0  
**Status:** Partially implemented (runtime management layer — Stage 2; Chromium engine — Stage 4; Gecko engine — Stage 5)  
**Date:** August 2026

> **Implementation status:** This document is the target contract for the full
> Runtime API. Stage 2 implements the **runtime management layer** below
> (sections 4–16 and 37–40): runtime identity, runtime manager, provider
> abstraction, process manager, state machine, registry, endpoints,
> capabilities, health, events, and structured errors. Stage 4 adds the real
> **Chromium engine**: `engine_status` (runtime availability/source/version),
> `engine_install` (managed Chrome for Testing acquisition), `runtime_cdp_status`
> (short-lived WebSocket `Browser.getVersion`), async `runtime_start`/
> `runtime_restart`/`profile_launch`, and the `Engine` error category.
> Stage 5 adds the **Gecko engine**: `engine_status` and `engine_install` now take
> an `engine` argument (`chromium`/`gecko`); managed Gecko acquisition is
> Windows-only MSI administrative extraction (see
> `decisions/ADR-004-gecko-runtime-acquisition.md`); `runtime_bidi_status`
> performs a short-lived BiDi session probe (`session.new` +
> `browsingContext.getTree`) on the WebSocket endpoint, and readiness probing
> branches on the endpoint protocol (`cdp` → HTTP `/json/version`, `bidi` → TCP
> connect).
> Stage 7A adds the **Camoufox variant**: `engine` now also accepts `camoufox`.
> Camoufox is registered in the engine registry (discoverable via `engine_discover`),
> resolves through `KERES_CAMOUFOX_PATH` → managed installation, uses the BiDi
> protocol (same `runtime_bidi_status` readiness), and is never auto-selected. A
> resolved Camoufox runtime that does not exist fails with
> `ENGINE_VARIANT_UNAVAILABLE` (no silent stock downgrade). Managed acquisition
> downloads the GitHub release asset and verifies its `sha256:` digest.
> Page/element/navigation/snapshot/input/cookies/session-automation operations
> (sections 18–36) are later-stage contracts and are **not** implemented yet.

---

## 1. Purpose

RUNTIME_API.md defines the internal API between Keres application components and active browser runtimes.

The Runtime API provides a stable interface above Chromium/CDP and Gecko/BiDi.

---

## 2. Core Principle

> Application code must communicate with browser runtimes through the Runtime API, never directly through CDP or BiDi.

```text
UI / MCP / Playwright
        ↓
Automation API
        ↓
Runtime API
        ↓
Engine Adapter
   ┌────┴────┐
  CDP      BiDi
   │         │
Chromium   Gecko
```
````

---

## 3. Responsibilities

The Runtime API manages:

- Runtime discovery
- Runtime launch
- Runtime shutdown
- Browser sessions
- Pages/contexts
- Navigation
- Input
- DOM interaction
- Screenshots
- Runtime capabilities
- Runtime health
- Runtime events
- Error translation

It does not manage:

- User accounts
- Billing
- AI reasoning
- MCP transport
- Profile persistence
- Fingerprint generation

---

## 4. Runtime Model

A runtime represents one active browser engine process.

```text
Runtime
├── Runtime ID
├── Profile ID
├── Engine
├── Provider
├── Process
├── Automation Connection
├── Capabilities
├── State
└── Health
```

---

## 5. Runtime States

```text
STARTING
READY
BUSY
STOPPING
STOPPED
CRASHED
FAILED
```

Typical lifecycle:

```text
STOPPED
   ↓
STARTING
   ↓
READY
   ↓
BUSY
   ↓
READY
   ↓
STOPPING
   ↓
STOPPED
```

---

## 6. Runtime Identity

Every runtime receives a unique identifier.

```text
runtime_id
profile_id
engine
provider
created_at
```

Example:

```json
{
  "runtime_id": "rt_01",
  "profile_id": "profile_123",
  "engine": "chromium",
  "provider": "keres-chromium"
}
```

---

## 7. Runtime Manager

The Runtime Manager owns runtime lifecycle.

```text
Runtime Manager
├── create_runtime()
├── start_runtime()
├── get_runtime()
├── list_runtimes()
├── stop_runtime()
└── restart_runtime()
```

It must prevent duplicate runtimes for the same exclusive profile unless explicitly supported.

---

## 8. Launch Request

A runtime launch request should contain only the required configuration.

```json
{
  "profile_id": "profile_123",
  "engine": "chromium"
}
```

Optional runtime settings may include:

```text
headless
window_size
startup_url
automation_enabled
```

---

## 9. Engine Selection

The Runtime API accepts:

```text
chromium
gecko
```

The engine provider is selected internally.

```text
Runtime API
     ↓
Engine Registry
     ↓
Chromium Provider / Gecko Provider
```

Users should normally select an engine through Keres UI rather than configuring provider internals.

---

## 10. Provider Selection

Providers remain implementation details.

```text
Chromium
├── Provider A
├── Provider B
└── Provider C

Gecko
├── Provider A
├── Provider B
└── Provider C
```

The Runtime API exposes capabilities, not provider-specific internals.

---

## 11. Runtime Start

```text
start_runtime(profile_id)
```

Flow:

```text
Request
  ↓
Validate Profile
  ↓
Resolve Engine
  ↓
Resolve Provider
  ↓
Prepare Runtime
  ↓
Launch Process
  ↓
Connect CDP/BiDi
  ↓
Validate Capabilities
  ↓
READY
```

---

## 12. Runtime Stop

```text
stop_runtime(runtime_id)
```

Flow:

```text
Stop Request
    ↓
Stop New Operations
    ↓
Close Sessions
    ↓
Close Protocol Connection
    ↓
Stop Browser
    ↓
Cleanup
    ↓
STOPPED
```

---

## 13. Runtime Restart

```text
restart_runtime(runtime_id)
```

Restart should:

1. Stop the existing runtime safely.
2. Preserve the profile.
3. Recreate the runtime.
4. Reconnect automation.
5. Report the new runtime state.

---

## 14. Runtime Health

The Runtime API should expose:

```text
process_alive
automation_connected
browser_responsive
active_pages
memory_usage
uptime
last_error
```

Example:

```json
{
  "runtime_id": "rt_01",
  "state": "READY",
  "process_alive": true,
  "automation_connected": true,
  "browser_responsive": true
}
```

---

## 15. Runtime Health Checks

Health checks should be lightweight.

```text
Runtime
   ↓
Process Check
   ↓
Protocol Check
   ↓
Browser Check
```

Failed health checks transition the runtime into an appropriate failure state.

---

## 16. Session Model

A runtime may contain one or more automation sessions depending on the engine architecture.

```text
Runtime
├── Session A
├── Session B
└── Session C
```

Each session receives a unique ID.

```text
session_id
runtime_id
profile_id
created_at
```

---

## 17. Session Lifecycle

```text
CREATING
READY
ACTIVE
CLOSING
CLOSED
FAILED
```

---

## 18. Page Model

A page represents an active browser document.

```text
Page
├── Page ID
├── Session ID
├── URL
├── Title
└── State
```

The Runtime API must not expose CDP target IDs or BiDi context IDs as the primary identifiers.

---

## 19. Page Operations

Core operations:

```text
create_page()
close_page()
list_pages()
get_page()
```

---

## 20. Navigation API

```text
navigate(page_id, url)
reload(page_id)
go_back(page_id)
go_forward(page_id)
```

Example:

```json
{
  "page_id": "page_01",
  "url": "https://example.com"
}
```

---

## 21. Navigation Result

A navigation result may contain:

```text
url
title
status
duration
```

Example:

```json
{
  "url": "https://example.com",
  "title": "Example",
  "status": "completed"
}
```

---

## 22. Element API

The Runtime API should provide engine-neutral element operations.

```text
find_element()
find_elements()
click()
fill()
type()
focus()
hover()
scroll()
```

---

## 23. Element References

Elements should receive temporary Keres references.

```text
element_id
page_id
created_at
```

Example:

```text
page_01
 ├── element_01
 ├── element_02
 └── element_03
```

Element references are not persistent identifiers.

---

## 24. Stale Elements

If an element is no longer valid:

```text
ELEMENT_STALE
```

The client should reacquire the element.

---

## 25. Snapshot API

```text
snapshot(page_id)
```

Returns a compact representation:

```text
URL
Title
Visible Text
Interactive Elements
Element References
```

---

## 26. Snapshot Options

Possible options:

```text
visible_only
interactive_only
include_text
include_attributes
max_elements
```

Defaults should favor small responses.

---

## 27. Screenshot API

```text
screenshot(page_id)
```

Possible modes:

```text
viewport
full_page
element
```

---

## 28. Script Evaluation

```text
evaluate(page_id, script)
```

This is a privileged operation.

The Runtime API must enforce permissions before forwarding the request to CDP or BiDi.

---

## 29. Input API

Supported operations:

```text
mouse_move()
click()
double_click()
press()
type()
key_down()
key_up()
scroll()
```

The Runtime API converts these into engine-neutral actions.

---

## 30. Cookies API

Possible operations:

```text
get_cookies()
set_cookie()
delete_cookie()
clear_cookies()
```

Cookie operations must remain profile-scoped.

---

## 31. Storage API

Possible operations:

```text
get_storage()
set_storage()
clear_storage()
```

Supported storage types may include:

```text
localStorage
sessionStorage
IndexedDB
```

---

## 32. Network API

Advanced network capabilities may include:

```text
list_requests()
inspect_request()
intercept_request()
continue_request()
abort_request()
```

Support is capability-dependent.

---

## 33. Download API

```text
list_downloads()
get_download()
cancel_download()
```

File access remains controlled by Keres security policies.

---

## 34. Capability API

Every runtime exposes its capabilities.

```text
get_capabilities(runtime_id)
```

Example:

```json
{
  "navigation": true,
  "screenshots": true,
  "network_interception": false,
  "downloads": true,
  "javascript": true
}
```

---

## 35. Capability Categories

Capabilities should include:

```text
navigation
dom
input
screenshots
javascript
cookies
storage
downloads
network
extensions
events
```

---

## 36. Capability Negotiation

Before an operation:

```text
Request
  ↓
Capability Check
  ↓
Supported?
 ┌──┴──┐
Yes   No
 ↓     ↓
Run   Error
```

---

## 37. Runtime Events

The Runtime API should emit engine-neutral events.

Examples:

```text
runtime_started
runtime_ready
runtime_stopped
runtime_crashed
session_created
session_closed
page_created
page_closed
navigation_started
navigation_completed
download_started
download_completed
```

---

## 38. Event Subscription

Internal components may subscribe to runtime events.

```text
Runtime Event Bus
       │
 ┌─────┼─────┐
 UI   MCP   Diagnostics
```

Consumers must not subscribe directly to CDP/BiDi events.

---

## 39. Errors

All runtime operations return structured Keres errors.

```text
RUNTIME_NOT_FOUND
RUNTIME_NOT_READY
RUNTIME_CRASHED
SESSION_NOT_FOUND
PAGE_NOT_FOUND
ELEMENT_NOT_FOUND
ELEMENT_STALE
CAPABILITY_UNAVAILABLE
TIMEOUT
PERMISSION_DENIED
PROTOCOL_ERROR
```

---

## 40. Error Structure

```json
{
  "code": "CAPABILITY_UNAVAILABLE",
  "message": "Network interception is not available for this runtime.",
  "operation": "intercept_request",
  "recoverable": true
}
```

Internal protocol details remain in diagnostics.

---

## 41. Timeouts

Every operation should support a timeout.

```json
{
  "timeout_ms": 30000
}
```

Keres must enforce a maximum safety timeout.

---

## 42. Cancellation

Operations should return cancellable tasks.

```text
Operation
   ↓
Task ID
   ↓
cancel(task_id)
```

Cancellation must clean up protocol operations safely.

---

## 43. Concurrency

The Runtime API must support independent concurrent operations.

```text
Runtime
├── Page A → Operation 1
├── Page B → Operation 2
└── Page C → Operation 3
```

Operations must not block unrelated sessions.

---

## 44. Resource Limits

Runtime resource policies may limit:

```text
Maximum Sessions
Maximum Pages
Memory
CPU
Concurrent Operations
Operation Duration
```

---

## 45. Security Boundary

Every Runtime API request must pass through authorization.

```text
Caller
  ↓
Authorization
  ↓
Profile Permission
  ↓
Runtime Permission
  ↓
Runtime API
```

Privileged operations include:

- Script evaluation
- Cookies
- Storage
- Network interception
- Downloads
- Profile operations

---

## 46. Secrets

The Runtime API must never return secrets unnecessarily.

Never expose automatically:

- Passwords
- Authentication tokens
- Proxy credentials
- Private cookies
- Encryption keys

---

## 47. Profile Binding

A runtime must always belong to a profile.

```text
Runtime
   ↓
Profile
```

A runtime cannot silently switch profiles.

Changing profile requires creating a new runtime.

---

## 48. Runtime Isolation

Each runtime should have isolated:

```text
Process
Profile Data
Cookies
Storage
Network Configuration
Automation Connection
```

---

## 49. Proxy Binding

Proxy configuration is resolved before runtime startup.

```text
Profile
   ↓
Proxy Configuration
   ↓
Runtime Launch
```

Changing proxy configuration normally requires runtime restart.

---

## 50. Fingerprint Binding

Fingerprint configuration is resolved before runtime startup.

```text
Profile
   ↓
Fingerprint Configuration
   ↓
Engine Provider
   ↓
Runtime
```

Runtime automation must not arbitrarily modify the profile fingerprint.

---

## 51. Engine Abstraction

The Runtime API defines a common interface:

```text
BrowserRuntime
├── ChromiumRuntime
└── GeckoRuntime
```

Both must implement the required common operations.

---

## 52. Chromium Runtime

```text
Runtime API
    ↓
Chromium Adapter
    ↓
CDP
    ↓
Chromium Provider
```

---

## 53. Gecko Runtime

```text
Runtime API
    ↓
Gecko Adapter
    ↓
BiDi
    ↓
Gecko Provider
```

---

## 54. Playwright

Playwright must connect above the Runtime API.

```text
Playwright
    ↓
Playwright Compatibility
    ↓
Runtime API
```

It must not bypass the Runtime Manager.

---

## 55. MCP

MCP follows the same model.

```text
MCP
 ↓
Automation API
 ↓
Runtime API
```

This ensures MCP and Playwright use the same browser behavior.

---

## 56. Tauri Integration

Tauri commands may expose selected Runtime API operations to the React frontend.

```text
React
 ↓
Tauri Command
 ↓
Runtime Manager
 ↓
Runtime API
```

The frontend must not communicate directly with CDP/BiDi.

---

## 57. IPC Boundary

Tauri IPC should use typed request/response structures.

Avoid exposing internal Rust objects directly.

---

## 58. Runtime API and UI

The UI should consume simplified state:

```text
Runtime Status
Profile
Engine
Pages
Health
```

The UI should not need to understand:

- CDP
- BiDi
- WebSocket endpoints
- Process IDs
- Protocol commands

---

## 59. Runtime API and MCP

MCP should receive agent-friendly results.

```text
Runtime API
 ↓
Automation Result
 ↓
MCP Formatter
 ↓
AI Agent
```

The Runtime API should not contain MCP-specific formatting.

---

## 60. Runtime API and Diagnostics

Diagnostics may inspect:

```text
Runtime State
Health
Engine
Provider
Capabilities
Errors
Performance
```

Sensitive browser content remains excluded.

---

## 61. API Versioning

The Runtime API must be versioned.

```text
Runtime API v1
Runtime API v2
```

Breaking changes require a new major version.

---

## 62. Compatibility Contract

Every engine provider must satisfy the Runtime API contract.

```text
Runtime API Contract
       ↓
Chromium Provider
       ↓
Gecko Provider
```

Provider-specific features are exposed through capabilities.

---

## 63. Example Internal Flow

```text
MCP: navigate(page, url)
          ↓
Automation API
          ↓
Runtime API
          ↓
Runtime Manager
          ↓
Chromium Adapter
          ↓
CDP
          ↓
Chromium
          ↓
Result
          ↑
```

The same request for Gecko becomes:

```text
MCP
 ↓
Automation API
 ↓
Runtime API
 ↓
Runtime Manager
 ↓
Gecko Adapter
 ↓
BiDi
 ↓
Gecko
```

---

## 64. Repository Structure

```text
runtime/
├── manager.rs
├── runtime.rs
├── session.rs
├── page.rs
├── element.rs
├── navigation.rs
├── input.rs
├── snapshot.rs
├── screenshot.rs
├── cookies.rs
├── storage.rs
├── network.rs
├── downloads.rs
├── capabilities.rs
├── events.rs
├── errors.rs
├── permissions.rs
├── tasks.rs
└── tests/
```

Exact structure may evolve.

---

## 65. Responsibility Boundaries

### Runtime Manager

Owns:

- Runtime lifecycle
- Runtime registry
- Runtime ownership

### Runtime API

Owns:

- Common browser operations
- Sessions
- Pages
- Capabilities
- Runtime errors

### Engine Adapter

Owns:

- CDP/BiDi translation
- Engine-specific behavior

### Engine Manager

Owns:

- Browser process lifecycle

---

## 66. What Runtime API Must Not Own

The Runtime API must not own:

- MCP transport
- AI reasoning
- UI state
- Billing
- Cloud synchronization
- Fingerprint generation
- Provider implementation
- Persistent profile storage

---

## 67. Testing

Tests must cover:

### Lifecycle

- Start
- Ready
- Stop
- Restart
- Crash

### Sessions

- Create
- Close
- Isolation
- Concurrent sessions

### Pages

- Create
- Close
- Navigation
- State

### Interaction

- Click
- Fill
- Type
- Scroll

### Capabilities

- Detection
- Unsupported features
- Provider differences

### Reliability

- Timeout
- Cancellation
- Protocol failure
- Browser failure

---

## 68. Contract Tests

Every engine must pass the same Runtime API contract.

```text
Runtime API Contract
       │
 ┌─────┴─────┐
 │           │
Chromium    Gecko
 │           │
 CDP        BiDi
```

This is the primary mechanism for maintaining cross-engine consistency.

---

## 69. Architectural Goal

> **The Runtime API is the stable center of Keres browser automation.**

It allows:

- Chromium to evolve independently.
- Gecko to evolve independently.
- CDP to remain internal.
- BiDi to remain internal.
- MCP to remain engine-neutral.
- Playwright to remain optional.
- Providers to be replaced.
- The UI to remain simple.

```text
              Keres Applications
          ┌─────────┴─────────┐
         MCP             Playwright
          │                   │
          └─────────┬─────────┘
                    ↓
             Automation API
                    ↓
               Runtime API
                    ↓
          ┌─────────┴─────────┐
          ↓                   ↓
   Chromium Adapter      Gecko Adapter
          ↓                   ↓
         CDP                 BiDi
          ↓                   ↓
      Chromium              Gecko
```

> **One Runtime API. Multiple engines. Multiple automation interfaces. One consistent Keres experience.**

```

```
