````markdown
# Keres Browser — BiDi

**Version:** 1.1  
**Status:** Implemented (status + session, Stage 9, 2026-08)  
**Date:** August 2026

> **Stage 9 status (2026-08):** BiDi sessions are implemented as a live protocol
> connection behind the engine-neutral `BrowserSession` adapter
> (`src-tauri/src/engines/protocol/bidi_session.rs` over the shared
> `ProtocolClient`). The adapter is shared by **stock Gecko and the Camoufox
> variant** (ADR-007: variants never substitute protocols silently). A session
> is established with `session.new`, subscriptions with `session.subscribe`, and
> page lifecycle maps onto `browsingContext.getTree/create/close` plus the
> `contextCreated/contextDestroyed/navigationStarted/navigationCommitted/
> domContentLoaded/load` events. The session ends when the WebSocket closes (no
> working `session.end`); commands are sent one at a time. Full page-level
> automation arrives with the Automation API (Stage 10). The Camoufox stock-BiDi
> contract is validated by the `KERES_TEST_CAMOUFOX=1` live gate. See
> `docs/architecture/SESSION_ARCHITECTURE.md`.

> **Stage 10 status (2026-08):** the BiDi adapter now implements the full
> `AutomationBackend` (`src-tauri/src/engines/protocol/automation.rs`), shared
> by **stock Gecko and Camoufox** (ADR-007). Navigation (`browsingContext.navigate/
> reload/traverseHistory`), evaluation (`script.evaluate`), locators (shared ids
> from `script.evaluate` with `maxDomDepth:0`), element actions
> (`script.callFunction` + `input.performActions`), snapshots/screenshots
> (`browsingContext.captureScreenshot`), cookies (`storage.*`), storage, frames
> (`browsingContext.getTree`), and dialogs (`browsingContext.handleUserPrompt` +
> `userPromptOpened` event tracking) are engine-neutral via `AutomationManager`.
> Downloads observation, network observation, and interception are
> `CAPABILITY_UNSUPPORTED` until a stable BiDi contract is exercised by the live
> gate (including Camoufox).

> **Stage 5 status (2026-08):** a minimal BiDi integration exists for the Gecko
> engine in `src-tauri/src/engines/gecko/bidi/`. Empirical findings from a live
> Firefox 153.0.4 instance:
>
> - Firefox's remote agent exposes **only** a WebSocket endpoint at
>   `ws://127.0.0.1:<port>/session` — there is no HTTP `/json/version` (unlike
>   Chromium), so readiness/health is a TCP connect to the debug port
>   (`runtime/health.rs` branches on `endpoint.protocol`).
> - `session.new` returns a `sessionId` and capabilities (`browserName`,
>   `browserVersion`, `moz:headless`, `userAgent`).
> - **A BiDi session ends when the WebSocket connection closes**; Firefox has no
>   working `session.end` for this transport, so the client simply closes the
>   connection.
> - Commands must be sent one at a time, awaiting each response; flooding
>   in-flight commands causes Firefox to close the connection before all
>   responses arrive.
>
> The implemented client sends `session.new` and `browsingContext.getTree`
> (status probing). Page/element/navigation automation and full session
> management are later-stage contracts and remain **not** implemented.


---

## 1. Purpose

BIDI.md defines Keres' WebDriver BiDi integration for Gecko-based browsers.

BiDi is an internal Gecko automation transport. It must remain behind the Keres automation abstraction.

---

## 2. Core Principle

> BiDi is the Gecko implementation layer, not Keres' public automation API.

```text
MCP / Automation API
        ↓
Automation Manager
        ↓
Gecko Adapter
        ↓
BiDi Client
        ↓
Gecko Runtime
```
````

---

## 3. Responsibilities

The BiDi layer handles:

- Gecko connection
- Browser session creation
- Browsing contexts
- Navigation
- Input
- DOM interaction
- Screenshots
- JavaScript evaluation
- Events
- Network capabilities where supported
- Session lifecycle

It must not own:

- Profiles
- MCP
- AI logic
- Fingerprint configuration
- UI
- Persistent storage

---

## 4. Connection Model

Keres launches the Gecko runtime and establishes a BiDi connection.

```text
Keres
  ↓
Gecko Process
  ↓
BiDi Endpoint
  ↓
Keres BiDi Client
```

The endpoint should normally remain local to the Keres runtime.

---

## 5. Session Isolation

Every active Gecko browser session receives its own BiDi connection.

```text
Profile A
    ↓
Gecko A
    ↓
BiDi Connection A

Profile B
    ↓
Gecko B
    ↓
BiDi Connection B
```

Connections must never be shared accidentally between profiles.

---

## 6. Session Creation

The Gecko adapter is responsible for:

```text
Launch Runtime
     ↓
Create BiDi Session
     ↓
Validate Capabilities
     ↓
Register Session
```

The resulting session is exposed to the rest of Keres through the common automation interface.

---

## 7. Browsing Contexts

BiDi organizes browser activity around browsing contexts.

```text
Browser
├── Context A
│   ├── Page
│   └── Child Context
│
└── Context B
```

Keres should map these to its engine-neutral page/session model.

---

## 8. Context Lifecycle

The adapter must handle:

```text
Context Created
Context Navigated
Context Destroyed
Context Loaded
Context Failed
```

These are translated into Keres events.

---

## 9. Navigation

The BiDi layer should support:

```text
navigate(url)
reload()
go_back()
go_forward()
```

Where supported by the active Gecko provider.

---

## 10. Navigation Events

Keres should translate BiDi navigation events into:

```text
navigation_started
navigation_committed
navigation_completed
navigation_failed
```

The application must not depend directly on BiDi event names.

---

## 11. DOM Interaction

The BiDi adapter should support the common automation operations:

```text
query
click
type
fill
focus
scroll
```

The Automation Manager determines the high-level behavior.

BiDi handles Gecko-specific execution.

---

## 12. Element References

Keres may maintain temporary element references.

```text
snapshot()
   ↓
element_12
   ↓
click(element_12)
```

References must be scoped to:

```text
Session
Browsing Context
Page State
```

Stale references must return structured errors.

---

## 13. Locator Strategy

Keres should maintain an engine-neutral locator model.

Possible locator types:

```text
CSS
XPath
Text
Accessibility
Element Reference
```

The Gecko adapter translates supported locators into BiDi operations.

---

## 14. Snapshot

The BiDi layer may collect:

```text
DOM
Text
Attributes
Interactive Elements
Element Bounds
Accessibility Information
```

The result is converted into the common Keres snapshot format.

---

## 15. JavaScript Evaluation

BiDi may provide script evaluation for advanced automation.

```text
evaluate(script)
```

This is a privileged operation and must follow Keres permission policies.

Raw BiDi script APIs must not be exposed to normal MCP users.

---

## 16. Screenshots

The adapter should support:

```text
Viewport Screenshot
Element Screenshot
Full Page Screenshot
```

Availability depends on the Gecko provider and supported BiDi features.

---

## 17. Input

The BiDi layer should support:

```text
Mouse
Keyboard
Pointer
```

where supported.

Input operations must be exposed through the engine-neutral Automation API.

---

## 18. Browsing Context State

The adapter may expose:

```text
URL
Title
Context ID
Active Page
Navigation State
```

Only information required by the higher-level automation layer should be returned.

---

## 19. Cookies

Where supported, BiDi may provide:

```text
get_cookies
set_cookie
delete_cookie
```

Cookie access is privileged.

Keres must preserve profile isolation.

---

## 20. Storage

Storage access should remain behind the common Keres abstraction.

Possible capabilities include:

```text
localStorage
sessionStorage
IndexedDB
```

Support may differ by Gecko provider and BiDi implementation.

---

## 21. Network

Where supported, BiDi may provide access to:

```text
Requests
Responses
Redirects
Failures
Network Events
```

Network interception is an advanced capability.

The Gecko adapter must report actual provider capabilities instead of assuming feature parity with Chromium.

---

## 22. Downloads

The BiDi adapter may expose download events and state.

```text
Download Started
      ↓
Download Progress
      ↓
Download Completed
```

File access must remain controlled by Keres.

---

## 23. Events

BiDi events must be translated into engine-neutral Keres events.

```text
BiDi Event
    ↓
BiDi Adapter
    ↓
Keres Event
```

Examples:

```text
context_created
context_destroyed
navigation_started
navigation_completed
download_started
download_completed
browser_crashed
```

---

## 24. Capability Detection

Every Gecko provider must report its supported BiDi capabilities.

```text
Gecko Provider
      ↓
BiDi Capabilities
      ↓
Keres Capability Model
```

Capabilities may vary between Gecko versions.

---

## 25. Capability Negotiation

Before executing an operation:

```text
MCP Request
    ↓
Gecko Session
    ↓
Capability Check
    ↓
Supported?
 ┌──┴──┐
Yes   No
 ↓     ↓
Run   Structured Error
```

Unsupported capabilities must never be silently emulated unless explicitly supported by Keres.

---

## 26. Protocol Versioning

BiDi evolves independently from Keres.

Keres should track:

```text
Gecko Version
BiDi Version
Provider Version
Keres Compatibility Version
```

Runtime activation requires compatibility validation.

---

## 27. Connection Health

The BiDi client must monitor:

```text
Connection
Browser Process
Active Session
Active Context
Command Responses
```

If the connection fails:

```text
BiDi Failure
   ↓
Session Failure
   ↓
Recovery / Reconnect
```

---

## 28. Reconnection

Where safe:

```text
Connection Lost
      ↓
Check Gecko Process
      ↓
Process Alive?
   ┌──┴──┐
  Yes    No
   ↓      ↓
Reconnect Session Failed
```

Operations that cannot safely resume must return an error.

---

## 29. Timeouts

Every BiDi operation must have a timeout.

```text
Command
  ↓
Timeout
  ↓
Cancel / Fail
```

Timeout values are controlled by the automation layer.

---

## 30. Cancellation

Long-running operations should support cancellation where possible.

Cancellation must clean up:

- Pending tasks
- Temporary resources
- Event subscriptions
- Session state

---

## 31. Error Translation

Raw BiDi errors must be converted into Keres errors.

```text
BiDi Error
    ↓
Gecko Adapter
    ↓
Keres Error
    ↓
MCP / API
```

Normal users should not see raw protocol details.

---

## 32. Example Error

```json
{
  "code": "CONTEXT_NOT_FOUND",
  "message": "The requested browsing context no longer exists.",
  "recoverable": true
}
```

Detailed protocol information may be recorded in diagnostics.

---

## 33. Logging

BiDi logging should include:

```text
Connection
Session
Context
Operation
Duration
Result
Error
```

Never log:

- Passwords
- Cookies
- Authentication tokens
- Proxy credentials
- Sensitive page content

---

## 34. Performance

The BiDi layer should minimize:

- Protocol round trips
- Large DOM serialization
- Repeated context discovery
- Unnecessary screenshots
- Excessive event subscriptions

Batch or combined operations should be used where practical.

---

## 35. Concurrent Sessions

Keres must support multiple independent Gecko sessions.

```text
BiDi Manager
│
├── Session A
├── Session B
├── Session C
└── Session D
```

Failure of one session must not affect unrelated sessions.

---

## 36. Async Model

The implementation should use asynchronous I/O.

Conceptually:

```text
Tokio Runtime
      ↓
BiDi Connection Tasks
      ↓
Session Tasks
      ↓
Context Tasks
```

Blocking operations must not block the Tauri application.

---

## 37. Browser Process Ownership

The Engine Manager owns the Gecko process.

The BiDi layer owns only the protocol connection.

```text
Engine Manager
    └── Gecko Process

BiDi Client
    └── BiDi Connection
```

This keeps process lifecycle separate from protocol lifecycle.

---

## 38. Shutdown

Normal shutdown:

```text
Automation
   ↓
Close Contexts
   ↓
Close BiDi Session
   ↓
Close Connection
   ↓
Stop Gecko
```

Unexpected shutdown:

```text
Gecko Exit
   ↓
BiDi Disconnect
   ↓
Session Failure
   ↓
Cleanup
```

---

## 39. Security

The BiDi endpoint must:

- Bind locally by default
- Use dynamic endpoints where practical
- Never be publicly exposed by default
- Reject unauthorized connections
- Be terminated with the browser session

BiDi is a privileged browser-control interface.

---

## 40. Remote Access

Keres must not expose raw BiDi directly over the network.

Preferred:

```text
Remote Agent
     ↓
Authenticated Keres MCP/API
     ↓
Keres
     ↓
Local BiDi
```

Not:

```text
Remote Agent
     ↓
Public BiDi Endpoint
```

---

## 41. BiDi and MCP

MCP must never communicate directly with BiDi.

```text
MCP
 ↓
Automation Manager
 ↓
Gecko Adapter
 ↓
BiDi
```

This keeps MCP independent from Gecko.

---

## 42. BiDi and CDP

Keres maintains two independent protocol adapters:

```text
              Automation API
                    │
              ┌─────┴─────┐
              │           │
             CDP         BiDi
              │           │
          Chromium      Gecko
```

The Automation API defines the common behavior.

CDP and BiDi implement it independently.

---

## 43. Feature Parity

Keres should aim for a common core:

```text
Navigation
Input
Snapshot
Screenshot
Tabs/Contexts
Cookies
Downloads
Events
```

Advanced capabilities may remain engine-specific.

Keres must never pretend that Chromium and Gecko have identical capabilities.

---

## 44. Provider Compatibility

Multiple Gecko providers may exist.

```text
Gecko Adapter
      ↓
Provider Manager
 ┌────┼────┐
 A    B    C
```

All providers must pass the Gecko/BiDi contract tests.

---

## 45. Provider Contract

A compatible provider must implement:

```text
Launch
Connect
Create Session
Navigate
Interact
Snapshot
Screenshot
Events
Shutdown
```

Additional capabilities are optional.

---

## 46. Runtime Independence

The BiDi layer must not assume a specific Gecko distribution.

It should work through the provider abstraction with:

```text
Firefox
Camoufox-derived Runtime
Keres Gecko Runtime
Other Compatible Gecko Provider
```

Only validated providers may be activated.

---

## 47. Repository Structure

```text
protocols/
└── bidi/
    ├── client.rs
    ├── connection.rs
    ├── session.rs
    ├── contexts.rs
    ├── navigation.rs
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

## 48. Responsibility Boundaries

### BiDi Client

Owns:

- Protocol connection
- Command execution
- Event handling
- BiDi serialization

### Gecko Adapter

Owns:

- BiDi-to-Keres translation
- Gecko-specific behavior
- Capability mapping

### Automation Manager

Owns:

- Engine-neutral browser operations
- Session state
- Action orchestration

### Engine Manager

Owns:

- Gecko process
- Runtime lifecycle

---

## 49. What BiDi Must Not Own

BiDi must not own:

- MCP
- Profiles
- AI agents
- User interface
- Fingerprint configuration
- Billing
- Cloud synchronization
- Provider selection

---

## 50. Testing

BiDi tests must cover:

### Connection

- Endpoint discovery
- Connection
- Session creation
- Disconnect
- Reconnection

### Browser

- Launch
- Navigation
- Context creation
- Context destruction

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

## 51. Provider Contract Tests

Every Gecko provider must pass the same BiDi contract suite.

```text
BiDi Contract
     ↓
Provider A
Provider B
Provider C
```

Provider-specific behavior must remain inside the provider adapter.

---

## 52. Architectural Goal

> **BiDi should give Keres a reliable Gecko automation transport while remaining completely hidden behind the common engine abstraction.**

The architecture prioritizes:

1. Gecko compatibility.
2. Provider independence.
3. Session isolation.
4. Async operation.
5. Capability negotiation.
6. Structured errors.
7. Local-first security.
8. MCP compatibility.
9. Efficient protocol usage.
10. Independent Gecko runtime evolution.

> **Keres speaks automation. Gecko speaks BiDi.**

```

```
