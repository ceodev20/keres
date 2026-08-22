````markdown
# Keres Browser — AUTOMATION_API

**Version:** 2.0  
**Status:** Implemented (Stage 10, 2026-08)  
**Date:** August 2026

> **Stage 10 status (2026-08):** the operations below are implemented behind
> the typed `automation_execute` IPC command
> (`src-tauri/src/commands/automation.rs`) and the `AutomationManager` pipeline
> (`src-tauri/src/automation/`). Consumers send an `AutomationOperation` tagged
> enum and receive a structured `ActionResult` (`actionId`, `status`,
> `durationMs`, `data`, `error`). Capability-dependent features (downloads
> observation, network interception) return `CAPABILITY_UNSUPPORTED` honestly;
> see `automation/capabilities.rs` and `docs/engines/ENGINE_COMPATIBILITY.md`.
> Camoufox rides the same BiDi backend as Gecko. Live contract gates:
> `KERES_TEST_CHROMIUM=1` / `KERES_TEST_GECKO=1` / `KERES_TEST_CAMOUFOX=1`.

---

## 1. Purpose

AUTOMATION_API.md defines the engine-neutral browser automation interface used by Keres.

It provides one consistent automation layer for:

- Native MCP
- Playwright compatibility
- Tauri UI
- Internal automation
- Future automation clients

---

## 2. Core Principle

> Automation clients should control Keres through one API regardless of whether the underlying browser is Chromium or Gecko.

```text
MCP
Playwright
Tauri
Internal Services
      ↓
Automation API
      ↓
Session API
      ↓
Runtime API
      ↓
Engine Adapter
 ┌────┴────┐
CDP       BiDi
 │          │
Chromium   Gecko
```
````

---

## 3. Responsibilities

The Automation API owns:

- Navigation
- Page interaction
- Element operations
- Keyboard and mouse input
- DOM inspection
- Snapshots
- Screenshots
- JavaScript evaluation
- Frames
- Tabs/pages
- Cookies
- Storage
- Downloads
- Selected network operations
- Automation tasks
- Capability-aware execution

It does not own:

- Profiles
- Browser process lifecycle
- Fingerprint configuration
- Proxy configuration
- MCP transport
- Playwright-specific APIs
- AI reasoning

---

## 4. Design Goals

The API must be:

1. Engine-neutral.
2. Async-first.
3. Type-safe.
4. Capability-aware.
5. Session-scoped.
6. Permission-aware.
7. Easy for MCP to consume.
8. Compatible with Playwright semantics where practical.
9. Efficient for AI agents.
10. Independent of CDP and BiDi internals.

---

## 5. Automation Context

Every automation operation belongs to a session.

```text
Profile
   ↓
Runtime
   ↓
Session
   ↓
Automation API
```

An operation without a valid session must be rejected.

---

## 6. Page Model

```text
Session
├── Page A
├── Page B
└── Page C
```

A page represents a browser tab/document.

Every page has:

```text
page_id
session_id
url
title
state
```

---

## 7. Core Operations

The initial API should provide:

```text
navigate()
reload()
back()
forward()

click()
fill()
type()
press()
hover()
scroll()

snapshot()
screenshot()

evaluate()

find_element()
find_elements()

create_page()
close_page()
list_pages()
```

---

# 8. Navigation API

## `navigate`

```text
navigate(page_id, url)
```

Example:

```json
{
  "page_id": "page_01",
  "url": "https://example.com"
}
```

Returns:

```json
{
  "page_id": "page_01",
  "url": "https://example.com",
  "title": "Example",
  "status": "completed"
}
```

---

## 9. Reload

```text
reload(page_id)
```

Optional:

```text
wait_until
timeout_ms
```

---

## 10. History

```text
back(page_id)
forward(page_id)
```

---

## 11. Navigation Events

The API should emit:

```text
navigation_started
navigation_completed
navigation_failed
navigation_timeout
```

---

# 12. Element API

Elements are temporary references.

```text
Page
 ↓
Element
```

An element contains:

```text
element_id
page_id
selector_metadata
```

Element references are session-scoped.

---

## 13. Finding Elements

```text
find_element(page_id, locator)
find_elements(page_id, locator)
```

Supported locator types may include:

```text
css
xpath
text
role
label
placeholder
test_id
```

---

## 14. Locator Example

```json
{
  "type": "role",
  "value": "button",
  "name": "Submit"
}
```

The API should prefer semantic locators when available.

---

# 15. Click

```text
click(element_id)
```

Options may include:

```text
button
click_count
timeout_ms
force
```

---

# 16. Fill

```text
fill(element_id, value)
```

`fill()` replaces the existing value.

---

# 17. Type

```text
type(element_id, text)
```

`type()` simulates sequential input rather than replacing the entire field.

---

# 18. Keyboard

```text
press(page_id, key)
key_down(page_id, key)
key_up(page_id, key)
```

Examples:

```text
Enter
Escape
Tab
ArrowDown
Control+A
```

---

# 19. Mouse

```text
mouse_move(page_id, x, y)
click_at(page_id, x, y)
double_click_at(page_id, x, y)
```

Coordinate operations should be used only when semantic element targeting is unavailable.

---

# 20. Hover

```text
hover(element_id)
```

---

# 21. Focus

```text
focus(element_id)
```

---

# 22. Scroll

```text
scroll(page_id, options)
```

Possible options:

```json
{
  "x": 0,
  "y": 800
}
```

Element scrolling:

```text
scroll_into_view(element_id)
```

---

# 23. Snapshot API

```text
snapshot(page_id)
```

The snapshot is optimized for automation and AI agents.

It should contain:

```text
URL
Title
Visible text
Interactive elements
Element references
Relevant attributes
Page structure
```

---

## 24. Snapshot Example

```json
{
  "page_id": "page_01",
  "url": "https://example.com/login",
  "title": "Login",
  "elements": [
    {
      "id": "el_01",
      "role": "textbox",
      "label": "Email"
    },
    {
      "id": "el_02",
      "role": "textbox",
      "label": "Password"
    },
    {
      "id": "el_03",
      "role": "button",
      "name": "Sign in"
    }
  ]
}
```

---

# 25. Snapshot Philosophy

Snapshots should be:

- Small
- Deterministic
- Structured
- Easy for AI models to understand

Avoid returning the entire DOM unless explicitly requested.

---

# 26. Screenshot API

```text
screenshot(page_id)
```

Modes:

```text
viewport
full_page
element
```

---

# 27. Screenshot Options

```json
{
  "mode": "viewport",
  "format": "png",
  "quality": 90
}
```

Quality applies only where supported.

---

# 28. JavaScript Evaluation

```text
evaluate(page_id, script)
```

Example:

```json
{
  "page_id": "page_01",
  "script": "document.title"
}
```

Returns the serialized result.

---

# 29. Evaluation Security

JavaScript evaluation is privileged.

It requires:

```text
Session Permission
+
Runtime Capability
```

Keres must not expose unrestricted evaluation to unauthorized remote clients.

---

# 30. Frames

The API supports frame-aware automation.

```text
list_frames(page_id)
get_frame(frame_id)
```

Operations may target:

```text
page_id
frame_id
```

---

# 31. Tabs and Pages

```text
create_page(session_id)
list_pages(session_id)
get_page(page_id)
close_page(page_id)
```

Pages remain owned by their session.

---

# 32. Page State

Possible states:

```text
LOADING
READY
NAVIGATING
CLOSED
CRASHED
```

---

# 33. Cookies

```text
get_cookies(page_id)
set_cookie(page_id, cookie)
delete_cookie(page_id, cookie)
clear_cookies(page_id)
```

Cookie operations are profile-scoped through the owning runtime.

---

# 34. Storage

Supported storage APIs may include:

```text
get_local_storage()
set_local_storage()
clear_local_storage()

get_session_storage()
set_session_storage()
clear_session_storage()
```

IndexedDB access may be added where engine support permits.

---

# 35. Downloads

```text
list_downloads(session_id)
get_download(download_id)
cancel_download(download_id)
```

Keres controls the download destination.

---

# 36. Network Inspection

Where supported:

```text
list_requests(page_id)
get_request(request_id)
get_response(request_id)
```

Network interception is capability-dependent.

---

# 37. Network Interception

Optional operations:

```text
intercept_request()
continue_request()
abort_request()
modify_request()
```

These operations require explicit permissions.

---

# 38. Wait API

Automation frequently requires waiting for browser state.

Supported operations:

```text
wait_for_element()
wait_for_url()
wait_for_navigation()
wait_for_load_state()
wait_for_timeout()
```

Prefer state-based waiting over arbitrary delays.

---

# 39. Wait Conditions

Examples:

```text
element_visible
element_hidden
element_enabled
url_matches
text_present
load_complete
network_idle
```

---

# 40. Assertions

The Automation API should expose state queries rather than owning a testing framework.

Examples:

```text
is_visible()
is_enabled()
is_checked()
get_text()
get_attribute()
get_value()
get_url()
get_title()
```

Playwright may translate these into its assertion system.

---

# 41. Text Extraction

```text
get_text(element_id)
```

The API should return visible, normalized text where possible.

---

# 42. Attributes

```text
get_attribute(element_id, name)
```

Example:

```json
{
  "name": "href"
}
```

---

# 43. Element State

```text
is_visible(element_id)
is_enabled(element_id)
is_checked(element_id)
is_editable(element_id)
```

---

# 44. Form Operations

Convenience operations may include:

```text
select_option()
check()
uncheck()
upload_file()
clear()
```

Only supported capabilities should be exposed.

---

# 45. File Uploads

```text
upload_file(element_id, file_reference)
```

The API should receive controlled file references rather than unrestricted filesystem paths.

---

# 46. Automation Tasks

Long-running operations should return task IDs.

```json
{
  "task_id": "task_01",
  "state": "RUNNING"
}
```

Operations:

```text
get_task()
cancel_task()
```

---

# 47. Batch Operations

Keres should support controlled batches.

```text
execute_batch()
```

Example:

```json
{
  "actions": [
    {
      "type": "navigate",
      "url": "https://example.com"
    },
    {
      "type": "click",
      "element_id": "el_01"
    },
    {
      "type": "fill",
      "element_id": "el_02",
      "value": "example"
    }
  ]
}
```

---

# 48. Batch Safety

Each action must be validated before execution.

The batch should report:

```text
completed actions
failed action
remaining actions
```

---

# 49. Batch Atomicity

Browser actions are generally not transactional.

If action 3 fails:

```text
Action 1 → completed
Action 2 → completed
Action 3 → failed
Action 4 → not executed
```

The API must report this explicitly.

---

# 50. Automation Plans

Higher-level automation may use plans:

```text
Plan
 ├── Action
 ├── Action
 ├── Condition
 └── Action
```

Plans belong above the low-level Automation API.

---

# 51. AI Agent Optimization

The API should provide operations optimized for AI agents:

```text
snapshot()
find_element()
get_text()
get_page_state()
execute_batch()
```

Avoid forcing agents to retrieve unnecessary raw browser data.

---

# 52. Native MCP

Native MCP maps directly to the Automation API.

```text
MCP Tool
   ↓
Automation API
```

Example:

```text
keres_navigate
keres_snapshot
keres_click
keres_fill
keres_screenshot
```

---

# 53. MCP Tool Design

MCP tools should expose simple arguments.

Prefer:

```json
{
  "profile": "Client A",
  "url": "https://example.com"
}
```

over exposing:

```text
CDP target IDs
WebSocket URLs
BiDi context IDs
browser process IDs
```

---

# 54. Playwright Integration

Playwright maps its API to the Automation API.

```text
Playwright
    ↓
Compatibility Adapter
    ↓
Automation API
```

This keeps Playwright optional.

---

# 55. Tauri Integration

The UI uses Automation API operations through Tauri services.

```text
React
 ↓
Tauri
 ↓
Automation API
```

The UI does not communicate directly with browser protocols.

---

# 56. Engine Independence

The same operation must work across engines where supported.

```text
click()
   ↓
Automation API
 ┌─┴─┐
CDP BiDi
 │    │
Chromium Gecko
```

---

# 57. Capability Matrix

Every runtime exposes capabilities.

Example:

```text
Feature                  Chromium    Gecko
-------------------------------------------
Navigation                  ✓          ✓
Click                       ✓          ✓
Fill                        ✓          ✓
Keyboard                    ✓          ✓
Snapshot                    ✓          ✓
Screenshot                 ✓          ✓
JavaScript                  ✓          ✓
Cookies                     ✓          ✓
Storage                     ✓          ✓
Downloads                   ✓          ✓
Network inspection          ✓          △
Network interception        ✓          △
Extensions                  ✓          △
```

`△` means provider/version dependent.

---

# 58. Capability Checks

Before executing an operation:

```text
Request
  ↓
Session Permission
  ↓
Runtime Capability
  ↓
Execute
```

Unsupported operations return:

```text
CAPABILITY_UNAVAILABLE
```

---

# 59. Error Model

Standard errors include:

```text
PAGE_NOT_FOUND
ELEMENT_NOT_FOUND
ELEMENT_STALE
INVALID_LOCATOR
NAVIGATION_FAILED
NAVIGATION_TIMEOUT
ACTION_TIMEOUT
CAPABILITY_UNAVAILABLE
PERMISSION_DENIED
SCRIPT_ERROR
FRAME_NOT_FOUND
DOWNLOAD_FAILED
NETWORK_ERROR
SESSION_CLOSED
RUNTIME_UNAVAILABLE
TASK_CANCELLED
```

---

# 60. Error Structure

```json
{
  "code": "ELEMENT_NOT_FOUND",
  "message": "No matching element was found.",
  "operation": "click",
  "recoverable": true
}
```

---

# 61. Timeouts

Operations may specify:

```json
{
  "timeout_ms": 30000
}
```

Keres enforces maximum safety limits.

---

# 62. Cancellation

Every long-running operation should support cancellation.

```text
Task
 ↓
cancel(task_id)
 ↓
Operation stopped
```

Cancellation must not terminate the session.

---

# 63. Concurrency

Operations across independent pages may execute concurrently.

Operations affecting the same page may be serialized where required.

```text
Session
├── Page A → Task A
├── Page B → Task B
└── Page C → Task C
```

---

# 64. Rate Limits

Automation clients may be limited by:

```text
operations/second
concurrent operations
screenshots
network interception
script evaluation
```

Limits prevent accidental resource exhaustion.

---

# 65. Security Boundary

Every operation passes through:

```text
Caller
 ↓
Authentication
 ↓
Session Authorization
 ↓
Capability Check
 ↓
Automation API
 ↓
Runtime
```

---

# 66. Sensitive Operations

Additional authorization is required for:

```text
JavaScript evaluation
Cookies
Storage
Network interception
File upload
Download access
```

---

# 67. Secrets

Automation results must not unnecessarily expose:

- Passwords
- Session tokens
- Authentication cookies
- Proxy credentials
- API keys
- Private storage

Sensitive values should be redacted where possible.

---

# 68. Logging

Automation logs may contain:

```text
session_id
page_id
operation
duration
result
error
```

Logs must not contain sensitive browser data by default.

---

# 69. Performance

The API should minimize:

- Protocol round trips
- DOM serialization
- Screenshot duplication
- Large snapshots
- Repeated element lookup
- Unnecessary IPC

---

# 70. Snapshot Efficiency

For AI automation:

```text
Bad:
Entire DOM → Agent

Preferred:
Relevant page state → Agent
```

The snapshot system should support limits such as:

```text
max_elements
max_text_length
interactive_only
visible_only
```

---

# 71. Automation Context

Each operation should contain enough context to identify its target:

```json
{
  "session_id": "session_01",
  "page_id": "page_01",
  "element_id": "element_01"
}
```

Clients should not need engine-specific IDs.

---

# 72. API Versioning

The Automation API must be versioned.

```text
Automation API v1
```

Breaking changes require a new major version.

---

# 73. Contract Testing

Every engine provider must pass the same automation contract.

```text
Automation Contract
       ↓
 ┌─────┴─────┐
Chromium    Gecko
   ↓          ↓
  CDP        BiDi
```

This is essential for maintaining cross-engine consistency.

---

# 74. Example Flow

AI agent:

```text
Navigate
   ↓
Snapshot
   ↓
Identify Element
   ↓
Click
   ↓
Snapshot
   ↓
Fill
   ↓
Click
   ↓
Read Result
```

Internally:

```text
AI Agent
   ↓
MCP
   ↓
Automation API
   ↓
Session API
   ↓
Runtime API
   ↓
Engine Adapter
   ↓
Chromium / Gecko
```

---

# 75. Example Internal Interface

Conceptually:

```rust
trait AutomationService {
    async fn navigate(
        &self,
        request: NavigateRequest,
    ) -> Result<NavigationResult>;

    async fn snapshot(
        &self,
        request: SnapshotRequest,
    ) -> Result<PageSnapshot>;

    async fn click(
        &self,
        request: ClickRequest,
    ) -> Result<ActionResult>;

    async fn fill(
        &self,
        request: FillRequest,
    ) -> Result<ActionResult>;

    async fn screenshot(
        &self,
        request: ScreenshotRequest,
    ) -> Result<ScreenshotResult>;

    async fn evaluate(
        &self,
        request: EvaluateRequest,
    ) -> Result<EvaluationResult>;
}
```

The final implementation may differ.

---

# 76. Repository Structure

```text
automation/
├── api.rs
├── service.rs
├── navigation.rs
├── elements.rs
├── locators.rs
├── input.rs
├── keyboard.rs
├── mouse.rs
├── frames.rs
├── snapshot.rs
├── screenshot.rs
├── evaluate.rs
├── cookies.rs
├── storage.rs
├── downloads.rs
├── network.rs
├── waits.rs
├── tasks.rs
├── batch.rs
├── capabilities.rs
├── permissions.rs
├── errors.rs
└── tests/
```

Exact structure may evolve.

---

# 77. Responsibility Boundaries

### Automation API

Owns:

- Browser actions
- Browser state queries
- Engine-neutral automation semantics

### Session API

Owns:

- Session lifecycle
- Session ownership
- Page ownership
- Session permissions

### Runtime API

Owns:

- Browser runtime
- Engine connection
- Runtime lifecycle

### Engine Adapter

Owns:

- CDP translation
- BiDi translation
- Engine-specific implementation

### MCP

Owns:

- MCP protocol
- Agent-facing tools
- MCP formatting

### Playwright Adapter

Owns:

- Playwright compatibility

---

# 78. What Automation API Must Not Own

It must not own:

- Browser processes
- Profile storage
- Fingerprint generation
- Proxy configuration
- MCP transport
- AI reasoning
- Billing
- Cloud synchronization
- Engine binaries

---

# 79. Testing

Tests must cover:

### Navigation

- Navigate
- Reload
- Back
- Forward
- Timeout
- Failed navigation

### Elements

- Locate
- Click
- Fill
- Type
- Hover
- Scroll
- Stale references

### Pages

- Create
- Close
- Multiple pages
- Page crashes

### Snapshots

- Interactive elements
- Visibility
- Limits
- Large pages

### Screenshots

- Viewport
- Full page
- Element

### Scripts

- Evaluation
- Errors
- Permissions
- Timeout

### Cross-Engine

- Chromium
- Gecko
- Capability differences

---

# 80. Architectural Goal

> **The Automation API is the single engine-neutral language through which Keres controls browsers.**

```text
                  AI Agents
                      │
                Native MCP
                      │
               Playwright
                      │
                    Tauri
                      │
                      ▼
               Automation API
                      │
                  Session API
                      │
                  Runtime API
                      │
             ┌────────┴────────┐
             ▼                 ▼
      Chromium Adapter    Gecko Adapter
             ▼                 ▼
            CDP               BiDi
             ▼                 ▼
         Chromium            Gecko
```

**One automation API. One session model. Multiple engines. Multiple clients.**
