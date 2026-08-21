````markdown
# Keres Browser — SESSION_API

**Version:** 1.1
**Status:** Implemented (Stage 9, August 2026)
**Date:** August 2026

> **Stage 9 status (2026-08):** the Session API is implemented in
> `src-tauri/src/session/` (`SessionManager`, `SessionModel`, pages, ownership,
> permissions, capabilities, events) with protocol sessions over CDP (Chromium) and
> BiDi (Gecko **and Camoufox**). IPC commands: `session_create`, `session_get`,
> `session_list`, `session_close`, `session_pages`, `session_create_page`,
> `session_close_page`, `session_permissions_for_owner`. Sessions are **one per
> running runtime** in Stage 9 and **transient** (in-memory; they live exactly as long
> as their runtime). Full automation semantics (navigation/input/evaluate) arrive with
> the Automation API (Stage 10). The doc below is the contract; the implemented surface
> is the subset listed here plus page lifecycle.

---

## 1. Purpose

SESSION_API.md defines the lifecycle and management of active browser automation sessions.

A session represents an active automation connection to a Keres runtime.

---

## 2. Core Principle

> A session is a controlled automation context inside a running profile runtime.

```text
Profile
   ↓
Runtime
   ↓
Session
   ↓
Pages
```
````

The Session API does not own the browser process or profile data.

---

## 3. Responsibilities

The Session API manages:

- Session creation
- Session lifecycle
- Session ownership
- Session permissions
- Page association
- Session capabilities
- Session state
- Session events
- Session cleanup

It does not manage:

- Profile configuration
- Browser process lifecycle
- Fingerprint configuration
- Proxy configuration
- MCP transport
- Playwright implementation
- CDP/BiDi directly

---

## 4. Architecture

```text
MCP / Playwright / UI
        ↓
Automation API
        ↓
Session API
        ↓
Runtime API
        ↓
Engine Adapter
   ┌────┴────┐
  CDP      BiDi
   │         │
Chromium   Gecko
```

---

## 5. Session Model

```text
Session
├── Session ID
├── Runtime ID
├── Profile ID
├── Owner
├── State
├── Pages
├── Capabilities
├── Created At
└── Last Activity
```

---

## 6. Session Identity

Every session receives a unique immutable ID.

```json
{
  "session_id": "session_01",
  "runtime_id": "runtime_01",
  "profile_id": "profile_01"
}
```

The session ID must never be reused.

---

## 7. Session Ownership

Every session has an owner.

Possible owners:

```text
user
mcp
playwright
internal
```

Ownership is used for authorization and cleanup.

---

## 8. Session States

```text
CREATING
READY
ACTIVE
IDLE
CLOSING
CLOSED
FAILED
```

Typical lifecycle:

```text
CREATING
   ↓
READY
   ↓
ACTIVE
   ↓
IDLE
   ↓
ACTIVE
   ↓
CLOSING
   ↓
CLOSED
```

---

## 9. Session Creation

```text
create_session(runtime_id)
```

Example:

```json
{
  "runtime_id": "runtime_01",
  "owner": "mcp"
}
```

The Runtime must be ready before a session can be created.

---

## 10. Session Creation Flow

```text
Request
   ↓
Validate Runtime
   ↓
Validate Permission
   ↓
Create Session
   ↓
Initialize Engine Context
   ↓
Register Session
   ↓
READY
```

---

## 11. Session Retrieval

```text
get_session(session_id)
```

Returns session metadata and current state.

Example:

```json
{
  "session_id": "session_01",
  "runtime_id": "runtime_01",
  "profile_id": "profile_01",
  "state": "ACTIVE",
  "page_count": 2
}
```

---

## 12. Session Listing

```text
list_sessions()
```

Filtering may include:

```text
runtime_id
profile_id
owner
state
```

---

## 13. Session Closing

```text
close_session(session_id)
```

Flow:

```text
Close Request
      ↓
Reject New Operations
      ↓
Close Pages
      ↓
Release Engine Context
      ↓
Remove Session
      ↓
CLOSED
```

Closing a session must not automatically stop the browser runtime.

---

## 14. Runtime vs Session

The distinction is important.

```text
Runtime
= Browser process

Session
= Automation connection/context

Page
= Browser document
```

Example:

```text
Runtime A
├── Session A
│   ├── Page 1
│   └── Page 2
│
└── Session B
    └── Page 3
```

---

## 15. Session Isolation

Sessions must not accidentally share:

- Session state
- Automation permissions
- Temporary element references
- Active tasks
- Event subscriptions

Persistent profile data belongs to the profile.

---

## 16. Page Ownership

Every page belongs to exactly one session.

```text
Session
 ├── Page A
 └── Page B
```

A page cannot be moved between sessions.

---

## 17. Page Creation

```text
create_page(session_id)
```

Example:

```json
{
  "session_id": "session_01"
}
```

Returns:

```json
{
  "page_id": "page_01",
  "session_id": "session_01"
}
```

---

## 18. Page Listing

```text
list_pages(session_id)
```

Returns only pages owned by the session.

---

## 19. Page Closing

```text
close_page(page_id)
```

Closing a page does not close its session.

---

## 20. Active Page

A session may track an active page:

```json
{
  "active_page_id": "page_01"
}
```

The active page is a convenience for UI and automation clients.

---

## 21. Session Navigation

Navigation is delegated to the Runtime API.

```text
Session API
    ↓
Runtime API
    ↓
Page
```

The Session API verifies ownership before forwarding the operation.

---

## 22. Session Context

A session may maintain temporary automation context:

```text
Current Page
Current Frame
Temporary Element References
Pending Tasks
Subscriptions
```

This state must disappear when the session closes.

---

## 23. Element References

Element references are session-scoped.

```text
Session A
 └── Element A1

Session B
 └── Element B1
```

`Element A1` must never be valid in Session B.

---

## 24. Frames

Sessions may maintain frame contexts.

```text
Page
├── Main Frame
├── Frame A
└── Frame B
```

Frame references must be scoped to their owning page/session.

---

## 25. Session Capabilities

A session inherits runtime capabilities but may have additional restrictions.

```text
Runtime Capabilities
        ↓
Session Policy
        ↓
Effective Capabilities
```

Example:

```json
{
  "screenshots": true,
  "javascript": false,
  "network_interception": false
}
```

---

## 26. Capability Checking

Every privileged operation must perform a capability check.

```text
Operation
   ↓
Session Permission
   ↓
Capability
   ↓
Runtime Capability
   ↓
Execute
```

---

## 27. Session Permissions

Possible permissions:

```text
session.read
session.close
page.create
page.close
navigation.execute
input.execute
script.execute
storage.read
storage.write
network.inspect
network.intercept
screenshot.capture
download.manage
```

---

## 28. MCP Sessions

MCP creates sessions through the same API.

```text
AI Agent
   ↓
MCP
   ↓
Session API
   ↓
Session
```

MCP must not create hidden browser processes outside the Runtime system.

---

## 29. Playwright Sessions

Playwright compatibility also uses the Session API.

```text
Playwright
   ↓
Playwright Adapter
   ↓
Session API
```

This ensures both automation interfaces behave consistently.

---

## 30. Multiple Agents

Multiple agents may operate separate sessions.

```text
Agent A
   ↓
Session A
   ↓
Profile A

Agent B
   ↓
Session B
   ↓
Profile B
```

Access to the same profile requires explicit policy.

---

## 31. Concurrent Operations

A session may have multiple operations in progress where supported.

```text
Session
├── Navigation Task
├── Screenshot Task
└── DOM Task
```

Operations affecting the same page may require serialization.

---

## 32. Task Management

Long-running operations receive task IDs.

```json
{
  "task_id": "task_01",
  "session_id": "session_01",
  "state": "RUNNING"
}
```

Operations:

```text
get_task()
cancel_task()
```

---

## 33. Cancellation

Cancelling a task must not close the entire session.

```text
Task
 ↓
Cancel
 ↓
Cleanup Operation
 ↓
Session remains active
```

---

## 34. Timeouts

Sessions should enforce:

- Operation timeout
- Navigation timeout
- Idle timeout
- Session lifetime limit

Defaults should be conservative and configurable.

---

## 35. Idle Sessions

An idle session contains no active operations.

```text
ACTIVE
  ↓
No activity
  ↓
IDLE
```

Idle sessions may remain available until explicitly closed or until a configured timeout expires.

---

## 36. Automatic Cleanup

Keres may clean up abandoned sessions.

```text
Session
 ↓
Owner disconnected
 ↓
Grace period
 ↓
Cleanup
```

Cleanup must not terminate the underlying profile runtime unless explicitly configured.

---

## 37. Client Disconnect

If an MCP or Playwright client disconnects unexpectedly:

```text
Client
  X
Session
  ↓
Detect disconnect
  ↓
Grace period
  ↓
Close or retain according to policy
```

---

## 38. Session Reconnection

Where supported, a client may reconnect to an existing session using its session ID.

Reconnection requires:

- Valid session ID
- Valid authorization
- Active runtime
- Session still alive

---

## 39. Session Events

The Session API emits:

```text
session_created
session_ready
session_active
session_idle
session_closing
session_closed
session_failed
session_reconnected
session_disconnected
```

---

## 40. Page Events

Session consumers may receive:

```text
page_created
page_closed
page_navigated
page_crashed
page_updated
```

Events are session-scoped.

---

## 41. Event Subscription

```text
subscribe_session(session_id)
```

Consumers receive only events they are authorized to see.

---

## 42. Session Health

Session health may include:

```text
engine_connected
runtime_ready
active_pages
pending_tasks
last_activity
last_error
```

Example:

```json
{
  "session_id": "session_01",
  "healthy": true,
  "active_pages": 2,
  "pending_tasks": 0
}
```

---

## 43. Session Errors

Standard errors:

```text
SESSION_NOT_FOUND
SESSION_CLOSED
SESSION_NOT_READY
SESSION_PERMISSION_DENIED
SESSION_LIMIT_REACHED
RUNTIME_UNAVAILABLE
PAGE_NOT_FOUND
PAGE_NOT_OWNED
CAPABILITY_UNAVAILABLE
TIMEOUT
TASK_CANCELLED
```

---

## 44. Error Structure

```json
{
  "code": "PAGE_NOT_OWNED",
  "message": "The page does not belong to this session.",
  "recoverable": false
}
```

---

## 45. Runtime Crash

If the underlying runtime crashes:

```text
Runtime
   ↓
CRASHED
   ↓
Sessions
   ↓
FAILED
```

Sessions must not continue accepting browser operations.

---

## 46. Runtime Restart

If the Runtime Manager restarts a browser:

```text
Old Runtime
    ↓
Restart
    ↓
New Runtime
```

Existing sessions should be invalidated unless explicit session restoration is supported.

---

## 47. Session Restoration

Session restoration is optional.

If implemented, Keres must restore only reconstructible state.

It must not assume that:

- DOM references remain valid
- Element IDs remain valid
- JavaScript objects remain valid
- Protocol context IDs remain valid

---

## 48. Session Security

Sessions must enforce:

- Authentication
- Authorization
- Profile ownership
- Runtime ownership
- Capability restrictions
- Rate limits

---

## 49. Sensitive Data

Session state must not log:

- Passwords
- Authentication tokens
- Cookies
- Proxy credentials
- Private storage
- Page contents unless explicitly enabled for diagnostics

---

## 50. Rate Limiting

Sessions may have limits for:

```text
Operations / second
Concurrent operations
Screenshots
Network inspection
Script evaluation
```

Limits should prevent accidental resource exhaustion.

---

## 51. Session Quotas

Keres may limit:

```text
Sessions per runtime
Sessions per profile
Sessions per user
Sessions per MCP client
```

Free and paid tiers may use different limits.

---

## 52. Session Affinity

A session remains bound to its runtime.

```text
Session
   ↓
Runtime
```

It cannot silently move to another runtime.

---

## 53. Session and Profile Relationship

```text
Profile
   ↓
Runtime
   ↓
Session
```

A session cannot outlive the profile runtime it belongs to.

---

## 54. Session and Fingerprint

The session inherits the runtime's profile identity.

Automation operations must not modify fingerprint configuration.

```text
Profile Fingerprint
        ↓
Runtime
        ↓
Session
```

---

## 55. Session and Network

The session inherits the runtime's network configuration.

```text
Profile Network
      ↓
Runtime
      ↓
Session
```

Network changes normally require runtime restart.

---

## 56. Session and Storage

Persistent storage belongs to the profile.

Temporary session state belongs to the session.

```text
Profile
├── Persistent Browser Data
│
└── Runtime
    └── Session
        └── Temporary Automation State
```

---

## 57. API Example

Create:

```json
{
  "runtime_id": "runtime_01",
  "owner": "mcp"
}
```

Response:

```json
{
  "session_id": "session_01",
  "state": "READY"
}
```

Create page:

```json
{
  "session_id": "session_01"
}
```

Response:

```json
{
  "page_id": "page_01",
  "session_id": "session_01"
}
```

Close:

```json
{
  "session_id": "session_01"
}
```

---

## 58. Internal Interface

Conceptually:

```rust
trait SessionService {
    fn create(&self, request: CreateSession) -> Result<Session>;
    fn get(&self, id: SessionId) -> Result<Session>;
    fn list(&self, query: SessionQuery) -> Result<SessionList>;
    fn close(&self, id: SessionId) -> Result<()>;

    fn create_page(&self, id: SessionId) -> Result<Page>;
    fn list_pages(&self, id: SessionId) -> Result<Vec<Page>>;
    fn close_page(&self, page_id: PageId) -> Result<()>;
}
```

The final implementation may differ.

---

## 59. Repository Structure

```text
session/
├── api.rs
├── model.rs
├── manager.rs
├── lifecycle.rs
├── pages.rs
├── permissions.rs
├── capabilities.rs
├── tasks.rs
├── events.rs
├── cleanup.rs
├── errors.rs
└── tests/
```

Exact structure may evolve.

---

## 60. Responsibility Boundaries

### Session API

Owns:

- Session lifecycle
- Session ownership
- Session permissions
- Page association
- Temporary automation state

### Runtime API

Owns:

- Browser runtime
- Engine connection
- Runtime lifecycle
- Browser operations

### Profile API

Owns:

- Profile identity
- Persistent browser configuration
- Profile data

### MCP

Owns:

- Agent-facing protocol
- Tool definitions
- MCP transport

### Playwright Adapter

Owns:

- Playwright compatibility
- Playwright-specific semantics

---

## 61. What Session API Must Not Own

The Session API must not own:

- Browser process lifecycle
- Profile storage
- Fingerprint generation
- Proxy configuration
- CDP implementation
- BiDi implementation
- MCP transport
- AI logic
- Billing

---

## 62. Testing

Tests must cover:

### Lifecycle

- Create
- Ready
- Close
- Reconnect
- Cleanup

### Isolation

- Session separation
- Page ownership
- Element ownership
- Permission boundaries

### Reliability

- Runtime crash
- Client disconnect
- Timeout
- Cancellation
- Concurrent operations

### Security

- Unauthorized access
- Cross-profile access
- Cross-session access
- Privileged operations

---

## 63. Architectural Goal

> **The Session API provides a clean, isolated automation context while keeping browser runtime and profile ownership in their respective layers.**

```text
                    Keres
                      │
          ┌───────────┴───────────┐
          │                       │
      MCP / Agent             Playwright
          │                       │
          └───────────┬───────────┘
                      ↓
                 Session API
                      ↓
                  Runtime API
                      ↓
             ┌────────┴────────┐
             ↓                 ↓
          Chromium            Gecko
```

**Profile owns identity. Runtime owns the browser. Session owns automation context.**

```

```
