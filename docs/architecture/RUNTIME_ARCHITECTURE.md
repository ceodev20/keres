````markdown
# Keres Browser — Runtime Architecture

**Version:** 1.0  
**Status:** Partially implemented (runtime management layer — Stage 2)  
**Date:** August 2026

> **Implementation status:** Stage 2 implements the runtime management layer:
> Application Core wiring (`lib.rs`), Runtime/Engine Manager + `RuntimeProvider`
> abstraction, Process Manager (`runtime/process.rs`), event system
> (`runtime/events.rs`), runtime state + launch/shutdown/crash paths
> (`runtime/state.rs`, `runtime/manager.rs`), and concurrency-safe registry
> (`runtime/registry.rs`). Profile Manager (Stage 3), Network Manager,
> Automation Manager, and MCP Runtime are later-stage contracts and are **not**
> implemented yet.

---

## 1. Runtime Overview

The Keres Runtime is the Rust-based core responsible for managing browser engines, profiles, sessions, automation, networking, and MCP.

```text
Keres Desktop
      │
      ▼
Tauri
      │
      ▼
Keres Runtime
      │
 ┌────┼──────────────┐
 │    │              │
Profiles Sessions   Services
 │    │              │
 └────┼──────────────┘
      │
 Engine Manager
      │
 ┌────┴─────┐
 │          │
Chromium   Gecko
```
````

---

## 2. Runtime Responsibilities

The runtime owns:

- Browser processes
- Profile lifecycle
- Session lifecycle
- Engine selection
- Network configuration
- Automation connections
- MCP access
- Runtime configuration
- Diagnostics
- Resource cleanup

The UI must not directly perform these operations.

---

## 3. Runtime Components

```text
Keres Runtime
├── Application Core
├── Profile Manager
├── Session Manager
├── Engine Manager
├── Process Manager
├── Network Manager
├── Automation Manager
├── MCP Server
├── Configuration Manager
├── Storage Manager
└── Diagnostics
```

---

## 4. Application Core

The Application Core coordinates runtime services.

Responsibilities:

- Startup
- Shutdown
- Service initialization
- Service dependencies
- Global runtime state
- Event routing

```text
Startup
  ↓
Initialize Configuration
  ↓
Initialize Storage
  ↓
Initialize Services
  ↓
Runtime Ready
```

---

## 5. Profile Manager

The Profile Manager owns profile lifecycle.

```text
Create
  ↓
Validate
  ↓
Persist
  ↓
Ready
```

It provides operations such as:

```text
create_profile
get_profile
update_profile
delete_profile
list_profiles
```

The Profile Manager does not directly control browser processes.

---

## 6. Session Manager

A session represents an active browser instance.

```text
Profile
   ↓
Session
   ↓
Browser Process
```

Responsibilities:

- Create sessions
- Track active sessions
- Associate sessions with profiles
- Detect terminated sessions
- Prevent conflicting launches
- Clean up session state

---

## 7. Engine Manager

The Engine Manager selects and launches the appropriate browser engine.

```text
Engine Manager
      │
 ┌────┴─────┐
 │          │
Chromium   Gecko
```

Engine-specific behavior must remain inside the corresponding engine implementation.

---

## 8. Engine Interface

Conceptually:

```rust
trait BrowserEngine {
    fn launch(&self, config: LaunchConfig);
    fn stop(&self, session_id: SessionId);
    fn status(&self, session_id: SessionId);
    fn capabilities(&self);
}
```

Implementations:

```text
ChromiumEngine
GeckoEngine
```

The rest of the runtime communicates through the abstraction.

---

## 9. Process Manager

The Process Manager owns operating-system browser processes.

Responsibilities:

- Spawn processes
- Track process IDs
- Monitor processes
- Detect crashes
- Terminate processes
- Clean up orphaned processes

```text
Runtime
   ↓
Process Manager
   ↓
Browser Process
```

---

## 10. Network Manager

The Network Manager resolves profile network configuration before launch.

```text
Profile
   ↓
Network Manager
   ↓
Launch Configuration
   ↓
Browser
```

Supported configurations include:

```text
Direct
HTTP
HTTPS
SOCKS5
```

Credentials must never be exposed through ordinary logs.

---

## 11. Automation Manager

The Automation Manager provides a unified interface for browser control.

```text
Automation Manager
       │
 ┌─────┴─────┐
 │           │
 CDP        BiDi
 │           │
Chromium    Gecko
```

Responsibilities:

- Connect to browser sessions
- Execute browser actions
- Manage automation sessions
- Handle protocol errors
- Normalize results

---

## 12. MCP Runtime

MCP runs as a runtime service.

```text
AI Agent
   ↓
MCP Server
   ↓
Permission Check
   ↓
Automation Manager
   ↓
Session Manager
   ↓
Browser
```

MCP must use the same runtime APIs available to other clients rather than implementing a separate browser-control path.

---

## 13. Event System

Runtime components should communicate through structured events where appropriate.

Example:

```text
ProfileCreated
ProfileUpdated
SessionStarted
SessionStopped
BrowserCrashed
AutomationConnected
AutomationDisconnected
McpConnected
RuntimeError
```

Events should not contain sensitive data.

---

## 14. Runtime State

The runtime maintains authoritative state for:

```text
Runtime
├── Profiles
├── Sessions
├── Browser Processes
├── Automation Connections
└── Services
```

The UI reflects runtime state rather than becoming the source of truth.

---

## 15. Launch Sequence

```text
Launch Profile
      ↓
Profile Manager
      ↓
Validate Profile
      ↓
Session Manager
      ↓
Network Manager
      ↓
Engine Manager
      ↓
Process Manager
      ↓
Browser Started
      ↓
Automation Endpoint
      ↓
Session Ready
```

---

## 16. Shutdown Sequence

```text
Stop Session
      ↓
Stop Automation
      ↓
Stop Browser
      ↓
Process Cleanup
      ↓
Persist State
      ↓
Session Closed
```

---

## 17. Crash Recovery

```text
Browser Crash
      ↓
Process Manager Detects
      ↓
Session Marked Failed
      ↓
Automation Disconnected
      ↓
Resources Cleaned
      ↓
User Notified
```

Automatic restart must be controlled and must not create duplicate sessions.

---

## 18. Runtime Security

The runtime is the primary security boundary.

It must:

- Validate requests
- Enforce profile permissions
- Protect sensitive data
- Validate filesystem paths
- Control browser processes
- Restrict MCP access
- Prevent unauthorized session access

---

## 19. Concurrency

The runtime must support multiple independent sessions.

```text
Runtime
 ├── Session A → Chromium
 ├── Session B → Chromium
 ├── Session C → Gecko
 └── Session D → Gecko
```

Operations on one session should not unnecessarily block unrelated sessions.

---

## 20. Shutdown

Runtime shutdown must:

1. Stop accepting new operations.
2. Disconnect automation clients.
3. Stop managed browser processes.
4. Persist required state.
5. Release resources.
6. Exit cleanly.

---

## 21. Runtime Goal

> **The Keres Runtime provides one reliable control plane for isolated browser profiles, regardless of browser engine, automation client, or AI-agent interface.**

```

```
