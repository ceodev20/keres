````markdown
# Keres Browser — CDP

**Version:** 1.1  
**Status:** Implemented (status + session, Stage 9, 2026-08)  
**Date:** August 2026

> **Stage 9 status (2026-08):** CDP sessions are implemented as a live protocol
> connection behind the engine-neutral `BrowserSession` adapter
> (`src-tauri/src/engines/protocol/cdp_session.rs` over the shared
> `ProtocolClient`). The adapter owns a persistent browser-level WebSocket
> (`/devtools/browser/<id>`), exposes page lifecycle (list via
> `Target.getTargets`, create via `Target.createTarget`, close via
> `Target.closeTarget`), and forwards `Target.targetCreated/targetDestroyed/
> targetInfoChanged` events for page bookkeeping. Full page-level automation
> (DOM/navigation/input/evaluate) requires per-target sessions and arrives with
> the Automation API (Stage 10). See `docs/architecture/SESSION_ARCHITECTURE.md`.

> **Stage 10 status (2026-08):** the CDP adapter now implements the full
> `AutomationBackend` (`src-tauri/src/engines/protocol/automation.rs`) using
> **per-target flattened sessions**: `Target.attachToTarget { flatten: true }`
> returns a per-target `sessionId`, and automation commands are dispatched
> through `ProtocolClient::command_with_session` on that session. Navigation
> (`Page.navigate/reload`, `Page.getNavigationHistory` +
> `navigateToHistoryEntry`), evaluation (`Runtime.evaluate` / `Runtime.callFunctionOn`),
> locators (object ids from `Runtime.evaluate`), input (`Input.dispatchMouseEvent`/
> `dispatchKeyEvent`/`insertText`), snapshots/screenshots (`Page.captureScreenshot`),
> cookies (`Network.*`), storage, frames (`Page.getFrameTree`), and dialogs
> (`Page.handleJavaScriptDialog` + event tracking) are engine-neutral via
> `AutomationManager`. Download tracking and request interception are
> `CAPABILITY_UNSUPPORTED` this stage.

---

## 1. Purpose

CDP.md defines Keres' Chromium DevTools Protocol integration.

CDP is an internal Chromium automation transport. It must remain behind the Keres automation abstraction.

---

## 2. Core Principle

> CDP is an engine implementation detail, not Keres' public automation API.

Architecture:

```text
MCP / Automation API
        ↓
Automation Manager
        ↓
Chromium Adapter
        ↓
CDP Client
        ↓
Chromium Runtime
```
````

---

## 3. Responsibilities

The CDP layer handles:

- Chromium connection
- Target discovery
- Page control
- Navigation
- Input
- DOM inspection
- Screenshots
- JavaScript evaluation
- Network events
- Browser events
- Session lifecycle

It must not own:

- Profiles
- MCP
- AI logic
- Fingerprint configuration
- User interface
- Persistent storage

---

## 4. Connection Model

Keres launches Chromium with an isolated automation endpoint.

```text
Keres
  ↓
Chromium Process
  ↓
CDP Endpoint
  ↓
Keres CDP Client
```

The endpoint must normally bind to localhost.

---

## 5. Endpoint Discovery

The CDP endpoint should be discovered dynamically.

Keres must not assume a fixed port.

```text
Launch Chromium
      ↓
Allocate/obtain endpoint
      ↓
Discover CDP
      ↓
Connect
      ↓
Validate
```

---

## 6. Session Isolation

Each browser session gets its own CDP connection.

```text
Profile A
    ↓
Chromium A
    ↓
CDP Connection A

Profile B
    ↓
Chromium B
    ↓
CDP Connection B
```

Connections must never be accidentally shared between profiles.

---

## 7. Target Management

The CDP client must support:

```text
Browser
 ├── Target
 │    ├── Page
 │    ├── Worker
 │    └── Other supported targets
```

Keres should expose only the targets required by its automation API.

---

## 8. Page Lifecycle

The adapter handles:

```text
Page Created
Page Navigated
Page Loaded
Page Closed
Page Crashed
```

These events are translated into engine-neutral Keres events.

---

## 9. Navigation

Keres should provide:

```text
navigate(url)
reload()
go_back()
go_forward()
```

The CDP implementation translates these operations into Chromium commands.

---

## 10. DOM Interaction

Supported operations should include:

```text
query
click
type
fill
focus
scroll
```

The higher-level automation layer decides how elements are identified.

CDP should only provide the underlying Chromium implementation.

---

## 11. Element References

Keres may maintain temporary element references.

```text
snapshot()
   ↓
element_12
   ↓
click(element_12)
```

References must be associated with the correct page/session.

Stale references must return a structured error.

---

## 12. Snapshot

The CDP layer may collect:

```text
DOM
Text
Attributes
Interactive Elements
Element Bounds
```

The result is converted into the Keres snapshot format.

---

## 13. JavaScript Evaluation

CDP may provide JavaScript evaluation for privileged automation.

```text
evaluate(script)
```

This capability must be permission-controlled.

It must not automatically expose unrestricted execution to every MCP client.

---

## 14. Screenshots

The CDP layer should support:

```text
Viewport Screenshot
Full Page Screenshot
Element Screenshot
```

The Automation API determines which mode is requested.

---

## 15. Input

CDP should support:

```text
Mouse
Keyboard
Touch
```

Where supported by the active Chromium provider.

---

## 16. Network Events

The CDP layer may collect:

```text
Request
Response
Redirect
Failure
Finished
```

Network interception should be treated as an advanced capability.

---

## 17. Downloads

The CDP adapter may expose download events to the automation layer.

```text
Download Started
      ↓
Download Progress
      ↓
Download Completed
```

File access must be controlled by Keres security policies.

---

## 18. Browser Context

Keres profiles use isolated browser processes and user-data directories.

The CDP layer must not create uncontrolled shared state.

```text
Profile
  ↓
User Data Directory
  ↓
Chromium Process
  ↓
CDP
```

---

## 19. Cookies

CDP may provide cookie operations to the Profile/Automation layers.

Possible operations:

```text
get_cookies
set_cookie
delete_cookie
```

Access is privileged.

---

## 20. Storage

CDP may expose:

```text
localStorage
sessionStorage
IndexedDB
```

Only where required.

Storage access must respect profile isolation.

---

## 21. Browser Events

The CDP adapter should translate relevant Chromium events into Keres events.

```text
CDP Event
   ↓
CDP Adapter
   ↓
Keres Event
```

The rest of the application must not depend directly on CDP event names.

---

## 22. Capability Detection

The adapter must detect supported CDP features.

```text
Provider
   ↓
CDP Capabilities
   ↓
Keres Capability Model
```

Different Chromium providers or versions may expose different capabilities.

---

## 23. Provider Compatibility

Keres may use different Chromium providers.

```text
Chromium Adapter
      ↓
Provider
 ┌────┼────┐
 A    B    C
```

The CDP implementation must tolerate supported protocol differences.

---

## 24. Protocol Versioning

CDP changes alongside Chromium.

Keres must record:

```text
Chromium Version
CDP Version
Provider Version
Keres Compatibility Version
```

Compatibility must be tested before activating a new runtime.

---

## 25. Connection Health

The CDP client must monitor:

```text
Connection
Browser Process
Active Target
Command Response
```

If the connection becomes unavailable:

```text
CDP Failure
   ↓
Session Failure
   ↓
Recovery / Reconnect
```

---

## 26. Reconnection

Keres may reconnect when safe.

```text
Connection Lost
      ↓
Check Browser
      ↓
Browser Alive?
   ┌──┴──┐
  Yes    No
   ↓      ↓
Reconnect  Session Failed
```

Operations that cannot safely resume must return an error.

---

## 27. Timeouts

Every CDP command must have a timeout.

```text
Command
  ↓
Timeout
  ↓
Cancel / Fail
```

Timeout values should be configurable by the automation layer.

---

## 28. Cancellation

Long-running CDP operations must support cancellation where possible.

Cancellation must not leave:

- Open locks
- Invalid session state
- Orphaned tasks
- Untracked browser processes

---

## 29. Error Translation

CDP errors must be translated into Keres errors.

Example:

```text
CDP Error
    ↓
Chromium Adapter
    ↓
Keres Error
    ↓
MCP / API
```

Keres must not expose raw CDP errors to normal users.

---

## 30. Example Error

```json
{
  "code": "ELEMENT_NOT_FOUND",
  "message": "The requested element could not be found.",
  "recoverable": true
}
```

Internal CDP details may be recorded in diagnostics when appropriate.

---

## 31. Logging

CDP logging should include:

```text
Connection
Target
Operation
Duration
Result
Error
```

It must not log:

- Passwords
- Cookies
- Tokens
- Page secrets
- Proxy credentials
- Full sensitive page content

---

## 32. Performance

The CDP layer should minimize:

- Protocol round trips
- DOM serialization
- Screenshot frequency
- Large response payloads
- Repeated target discovery

Batch operations should be preferred where appropriate.

---

## 33. Concurrent Sessions

The CDP client must support multiple independent connections.

```text
CDP Manager
│
├── Connection A
├── Connection B
├── Connection C
└── Connection D
```

A failure in one connection must not affect unrelated sessions.

---

## 34. Threading / Async Model

The implementation should use asynchronous I/O.

Conceptually:

```text
Tokio Runtime
      ↓
CDP Connection Tasks
      ↓
Session Tasks
```

Blocking operations must not block the main Tauri process.

---

## 35. Browser Process Ownership

The Engine Manager owns the Chromium process.

The CDP layer only owns the protocol connection.

```text
Engine Manager
    └── Browser Process

CDP Client
    └── Protocol Connection
```

This separation allows process lifecycle and protocol lifecycle to be managed independently.

---

## 36. Shutdown

Normal shutdown:

```text
Automation
   ↓
Close Sessions
   ↓
Close CDP Connection
   ↓
Stop Chromium
```

Unexpected shutdown:

```text
Chromium Exit
   ↓
CDP Disconnect
   ↓
Session Failure
   ↓
Cleanup
```

---

## 37. Security

The CDP endpoint must:

- Bind locally by default
- Use dynamically assigned ports where appropriate
- Never be publicly exposed by default
- Be inaccessible to unauthorized remote clients
- Be terminated when its browser session ends

CDP is a highly privileged browser-control interface.

---

## 38. Remote Access

Keres should not expose raw CDP directly over the network.

Preferred:

```text
Remote Agent
     ↓
Authenticated Keres MCP/API
     ↓
Keres
     ↓
Local CDP
```

Not:

```text
Remote Agent
     ↓
Public CDP Port
```

---

## 39. CDP and MCP

MCP never communicates directly with CDP.

```text
MCP
 ↓
Automation Manager
 ↓
Chromium Adapter
 ↓
CDP
```

This is mandatory for engine independence.

---

## 40. CDP and Gecko

CDP is Chromium-specific.

Gecko uses:

```text
WebDriver BiDi
```

Therefore:

```text
Automation API
      │
 ┌────┴────┐
CDP       BiDi
 │          │
Chromium   Gecko
```

The higher-level API remains shared.

---

## 41. Repository Structure

```text
protocols/
└── cdp/
    ├── client.rs
    ├── connection.rs
    ├── browser.rs
    ├── targets.rs
    ├── pages.rs
    ├── input.rs
    ├── dom.rs
    ├── network.rs
    ├── downloads.rs
    ├── cookies.rs
    ├── screenshots.rs
    ├── events.rs
    ├── errors.rs
    ├── capabilities.rs
    └── tests/
```

Exact structure may evolve.

---

## 42. Responsibility Boundaries

### CDP Client

Owns:

- Protocol connection
- Command execution
- Event handling
- CDP serialization

### Chromium Adapter

Owns:

- CDP-to-Keres translation
- Chromium-specific behavior
- Capability mapping

### Automation Manager

Owns:

- Engine-neutral browser operations
- Session state
- Action orchestration

### Engine Manager

Owns:

- Chromium process
- Runtime lifecycle

---

## 43. What CDP Must Not Own

CDP must not own:

- MCP
- Profiles
- AI agents
- User interface
- Fingerprint configuration
- Billing
- Cloud synchronization
- Engine provider selection

---

## 44. Testing

CDP tests must cover:

### Connection

- Endpoint discovery
- Connection
- Reconnection
- Disconnect

### Browser

- Launch
- Navigation
- Page creation
- Page destruction

### Interaction

- Click
- Type
- Fill
- Scroll

### Data

- Cookies
- Storage
- Downloads

### Media

- Screenshots

### Reliability

- Browser crash
- Timeout
- Cancellation
- Concurrent sessions

---

## 45. Provider Contract Tests

Every Chromium provider must pass the same CDP contract tests.

```text
CDP Contract
     ↓
Provider A
Provider B
Provider C
```

This prevents provider-specific behavior from leaking into Keres.

---

## 46. Architectural Goal

> **CDP should provide Keres with a reliable Chromium automation transport while remaining completely hidden behind the engine abstraction.**

The architecture prioritizes:

1. Chromium compatibility.
2. Provider independence.
3. Session isolation.
4. Async operation.
5. Strong error handling.
6. Local-only security by default.
7. Engine-neutral automation APIs.
8. Compatibility with MCP.
9. Efficient protocol usage.
10. Replaceability as Chromium and providers evolve.

> **Keres speaks automation. Chromium speaks CDP.**

```

```
