````markdown
# CORE_ARCHITECTURE.md

**Project:** Keres  
**Status:** Planning

---

## 1. Purpose

Keres Core is the shared, headless foundation used by every Keres interface.

It contains the actual browser, profile, session, automation, agent, networking, storage, and security capabilities.

User interfaces must not duplicate core functionality.

---

## 2. Architecture

```text
                    Keres Core
                        │
        ┌───────────────┼────────────────┐
        ↓               ↓                ↓
     Desktop           CLI              API
     Tauri             Terminal          Remote
        │               │                │
        └───────────────┼────────────────┘
                        ↓
              ┌───────────────────┐
              │   Core Services   │
              ├───────────────────┤
              │ Profiles          │
              │ Sessions          │
              │ Browser Engines   │
              │ Automation        │
              │ Agents            │
              │ Tasks             │
              │ Scheduler         │
              │ MCP               │
              │ Network           │
              │ Storage           │
              │ Connectors        │
              │ Security          │
              └───────────────────┘
````

---

## 3. Core Principles

### Headless First

Keres Core must operate without a graphical interface.

### Interface Independence

Desktop, CLI, API, and remote clients consume the same core capabilities.

### Service Boundaries

Core functionality is divided into independently testable services.

### Event Driven

Important state changes emit structured events.

### Secure by Default

Credentials, profiles, sessions, agents, and remote access are isolated and protected.

### Choices Over Configuration

User interfaces should expose simple choices while the Core handles technical configuration automatically.

---

## 4. Core Responsibilities

Keres Core owns:

* Browser engine lifecycle
* Profile lifecycle
* Session management
* Browser automation
* Agent execution
* Task execution
* Scheduling
* MCP tool execution
* Network configuration
* Storage
* Profile import/export
* Connector execution
* Notifications/events
* Permissions
* Audit logging
* Runtime health

---

## 5. Interface Layer

Interfaces are adapters around the Core.

### Desktop

Provides the primary visual experience.

```text
Tauri + React
      ↓
Keres Core API
```

### CLI

Provides technical administration and server operation.

```text
CLI
 ↓
Keres Core
```

### API

Provides remote and programmatic access.

```text
REST/WebSocket/API
        ↓
    Keres Core
```

### PWA

Provides remote monitoring and human approval.

```text
PWA
 ↓
Authenticated API
 ↓
Keres Core
```

---

## 6. Core Execution Flow

```text
User / Agent
     ↓
Task
     ↓
Profile
     ↓
Session
     ↓
Browser Engine
     ↓
Website
     ↓
Result / Event
     ↓
Output / Notification
```

---

## 7. Service Communication

Services communicate through defined interfaces and events rather than directly accessing each other's internal state.

Example:

```text
Scheduler
   ↓
Task Service
   ↓
Agent Runtime
   ↓
Profile Service
   ↓
Session Service
   ↓
Engine Runtime
```

---

## 8. State Ownership

Each service owns its state.

```text
Profile Service  → Profile state
Session Service  → Session state
Task Service     → Task state
Agent Runtime    → Agent execution state
Scheduler        → Schedule state
Engine Runtime   → Engine state
Connector System → Connector state
```

Other services access state through defined APIs.

---

## 9. Runtime Modes

Keres Core must support:

### Desktop Mode

```text
Local machine
+ GUI
+ Browser
+ Agents
```

### Headless Mode

```text
Server
+ CLI/API
+ Browser
+ Agents
```

### Remote Mode

```text
Keres Server
      ↕
PWA / CLI / API
```

The same Core is used in each mode.

---

## 10. Extensibility

Core components must support future:

* Chromium engines
* Gecko engines
* AI providers
* MCP tools
* Output connectors
* Storage backends
* Authentication providers
* Deployment environments

Extensions must use defined interfaces rather than modifying unrelated Core services.

---

## 11. Non-Goals

Keres Core must not contain:

* UI-specific logic
* React components
* Tauri window management
* CLI presentation logic
* Platform-specific UI behavior
* Provider-specific business logic

These belong in their respective interface or integration layers.

---

## 12. Architectural Rule

**Keres Core is the product's brain.**

Desktop, CLI, API, and PWA are interfaces to that brain—not separate implementations of Keres.

```
```
