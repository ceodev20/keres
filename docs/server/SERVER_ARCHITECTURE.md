````markdown
# SERVER_ARCHITECTURE.md

**Project:** Keres  
**Status:** Planning

---

## 1. Purpose

The Keres Server runs Keres Core in a headless environment for:

- Cloud deployment
- VPS deployment
- Dedicated servers
- 24/7 autonomous agents
- Remote profile management
- Remote task execution
- API and PWA access

The server must not require the Keres Desktop application.

---

## 2. Architecture

```text
                    Keres Server
                         │
                 ┌───────┴───────┐
                 │   Keres Core  │
                 └───────┬───────┘
                         │
        ┌────────────────┼────────────────┐
        ↓                ↓                ↓
    Profiles          Agents           Tasks
        │                │                │
    Sessions         Scheduler        Automation
        │                │                │
        └────────────────┼────────────────┘
                         ↓
                  Browser Engines
                         │
                    Real Websites
````

Remote interfaces connect through authenticated APIs:

```text
CLI ───────┐
PWA ───────┼──→ Secure API ──→ Keres Server
API Client ─┘
```

---

## 3. Core Principles

### Headless

The server must operate without a desktop UI.

### Persistent

Profiles, tasks, schedules, and agent state must survive process restarts.

### Remote Manageability

Administrators must be able to manage the server through CLI, API, and PWA.

### Isolation

Profiles, sessions, agents, and users must be isolated according to their permissions.

### Secure by Default

Remote access must require authentication and encrypted transport.

### Resource Aware

Browser and agent workloads must respect server CPU, memory, storage, and concurrency limits.

---

## 4. Server Components

```text
Keres Server
├── API Server
├── Keres Core
├── Profile Manager
├── Session Manager
├── Engine Manager
├── Agent Runtime
├── Task Manager
├── Scheduler
├── MCP Runtime
├── Connector Manager
├── Notification Manager
├── Storage Manager
├── Authentication
├── Authorization
├── Audit System
└── Health Monitor
```

---

## 5. Server Lifecycle

```text
Start
  ↓
Load Configuration
  ↓
Initialize Storage
  ↓
Initialize Security
  ↓
Initialize Core Services
  ↓
Load Profiles
  ↓
Recover Pending Tasks
  ↓
Start Scheduler
  ↓
Start API
  ↓
Ready
```

---

## 6. Profile Lifecycle

Profiles remain stored on the server until explicitly removed.

```text
Imported
   ↓
Available
   ↓
Started
   ↓
Active
   ↓
Stopped
   ↓
Available
```

A profile must not automatically run merely because it exists.

---

## 7. Agent Lifecycle

```text
Created
   ↓
Configured
   ↓
Ready
   ↓
Running
   ↓
Completed
   │
   ├── Paused
   ├── Waiting Approval
   └── Failed
```

The server must persist agent state so interrupted executions can be safely recovered or marked for review.

---

## 8. Task Execution

```text
Scheduler
    ↓
Task Manager
    ↓
Validate Permissions
    ↓
Acquire Profile
    ↓
Start Session
    ↓
Agent Runtime
    ↓
Browser Engine
    ↓
Execute Task
    ↓
Verify Result
    ↓
Store Result
    ↓
Emit Events
    ↓
Output / Notification
```

---

## 9. Concurrency

The server must control concurrent:

* Profiles
* Browser sessions
* Agents
* Tasks
* Engine processes

Concurrency limits must be configurable but should have safe defaults.

A task must not start when its required resources cannot be safely allocated.

---

## 10. Resource Management

Keres Server monitors:

* CPU
* Memory
* Disk
* Browser processes
* Active sessions
* Agent executions
* Task queue
* Network usage

When resources become constrained, the server should prioritize stability over starting additional workloads.

---

## 11. Task Recovery

After an unexpected shutdown:

```text
Server Restart
     ↓
Load Task State
     ↓
Find Interrupted Tasks
     ↓
Determine Recovery Policy
     ↓
Resume / Retry / Pause
```

Tasks involving sensitive actions must not automatically repeat an action unless the system can safely determine that it was not already completed.

---

## 12. API Layer

The server exposes authenticated APIs for:

* Profiles
* Sessions
* Agents
* Tasks
* Schedules
* Notifications
* Connectors
* Server status
* Logs
* Backups
* Administration

The API must call Keres Core rather than implementing separate business logic.

---

## 13. CLI Access

The CLI connects directly to the local Core or to the authenticated server API.

```text
Local:

CLI → Keres Core

Remote:

CLI → Secure API → Keres Server
```

The same commands should behave consistently in both modes.

---

## 14. PWA Access

The PWA provides remote human interaction.

```text
Keres Server
     ↕
Authenticated API
     ↕
Keres PWA
```

The PWA can:

* View tasks
* View agent status
* Receive notifications
* Approve actions
* Pause agents
* Resume tasks
* Inspect results
* Review activity

The PWA must not bypass server authorization.

---

## 15. Authentication

Remote server access requires authentication.

Supported mechanisms may include:

* Account authentication
* Device pairing
* API tokens
* Session tokens

Credentials must be stored securely and must never be exposed through logs or normal API responses.

---

## 16. Authorization

Authorization must be enforced by the server.

Permissions should control access to:

* Profiles
* Sessions
* Agents
* Tasks
* Credentials
* Connectors
* Backups
* Server administration

A client must never be trusted simply because it is connected to the server.

---

## 17. Storage

Persistent server state includes:

```text
Profiles
Sessions
Tasks
Agents
Schedules
Credentials
Connector configuration
Execution history
Audit records
Server configuration
```

Storage must support backups and controlled migration.

---

## 18. Profile Import

Profiles created on Keres Desktop may be imported into the server.

```text
Desktop
   ↓
.kprofile
   ↓
Upload / CLI
   ↓
Validation
   ↓
Migration if required
   ↓
Server Profile
```

The server must validate:

* Profile format
* Schema version
* Engine compatibility
* Platform compatibility
* Required components
* Encrypted secrets

---

## 19. Networking

The server must support:

* Local API access
* LAN deployment
* Remote access
* Secure external access

Remote communication must use encrypted transport.

The server must not expose administrative interfaces publicly without authentication.

---

## 20. Browser Runtime

The server may run Chromium or Gecko-based browser environments according to profile and engine requirements.

Browser processes are managed by Keres Core.

The server must treat browser processes as controlled runtime resources rather than allowing arbitrary clients to launch unmanaged processes.

---

## 21. Health Monitoring

The server exposes health information for:

* Core services
* Browser engines
* Storage
* Scheduler
* Agent runtime
* API
* Network
* Resource availability

Example:

```text
Keres Server

Core        ✓ Healthy
Storage     ✓ Healthy
Scheduler   ✓ Running
Chromium    ✓ Available
Gecko       ✓ Available
Agents      3 Running
Tasks       12 Queued
Memory      62%
```

---

## 22. Graceful Shutdown

Before shutdown, the server should:

1. Stop accepting new work.
2. Notify running services.
3. Persist task state.
4. Safely stop agents.
5. Close browser sessions.
6. Flush logs.
7. Close storage.
8. Exit.

Forced termination must still allow recovery during the next startup.

---

## 23. Security Boundaries

The server must isolate:

```text
User
 ↓
API
 ↓
Authorization
 ↓
Keres Core
 ↓
Profile / Agent / Session
 ↓
Browser
```

No remote client should directly access:

* Browser process internals
* Profile files
* Credential stores
* Internal databases
* Engine processes

unless explicitly exposed through a controlled Core API.

---

## 24. Deployment Modes

Keres Server should support:

### Single Machine

```text
Server
└── Keres
```

### VPS

```text
VPS
└── Keres Server
```

### Containerized

```text
Container
└── Keres Server
```

Container support must account for browser sandboxing, persistent storage, shared memory, and required system dependencies.

---

## 25. Non-Goals

The server must not:

* Require Tauri
* Require the Desktop UI
* Duplicate Keres Core
* Allow unauthenticated remote browser control
* Automatically execute imported profiles
* Assume unlimited server resources

---

## 26. Architectural Rule

**Keres Server is Keres Core running as a persistent, remotely managed, headless service.**

Desktop, CLI, PWA, and API clients are interfaces to the server—not separate implementations of its runtime.

```
```
