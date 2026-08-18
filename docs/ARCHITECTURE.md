````markdown
# Keres Browser — Architecture

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Architecture Overview

Keres is a local-first desktop browser platform built around a Rust runtime and Tauri desktop application.

The architecture is divided into independent layers:

```text
┌─────────────────────────────────────────────┐
│                 Keres UI                    │
│          React + TypeScript                 │
└──────────────────────┬──────────────────────┘
                       │
                 Tauri IPC/API
                       │
┌──────────────────────▼──────────────────────┐
│              Keres Runtime                  │
│                   Rust                      │
├─────────────────────────────────────────────┤
│ Profile Manager                             │
│ Runtime Manager                             │
│ Engine Manager                              │
│ Network Manager                             │
│ Session Manager                             │
│ Automation Manager                          │
│ MCP Server                                  │
│ Storage                                     │
└───────────────┬─────────────────────────────┘
                │
        Browser Engine Layer
                │
       ┌────────┴────────┐
       │                 │
┌──────▼──────┐   ┌──────▼──────┐
│  Chromium   │   │    Gecko    │
│   Runtime   │   │   Runtime   │
└──────┬──────┘   └──────┬──────┘
       │                 │
      CDP               BiDi
       │                 │
       └────────┬────────┘
                │
        Automation Layer
                │
          External Tools
       ┌────────┼────────┐
       │        │        │
   Playwright  MCP    Keres API
```
````

---

## 2. Technology Stack

| Layer               | Technology              |
| ------------------- | ----------------------- |
| Desktop             | Tauri                   |
| Backend             | Rust                    |
| Frontend            | React + TypeScript      |
| Styling             | Tailwind CSS            |
| Chromium            | Custom Chromium runtime |
| Gecko               | Custom Gecko runtime    |
| Chromium Automation | CDP                     |
| Gecko Automation    | WebDriver BiDi          |
| AI Integration      | MCP                     |
| Persistence         | Local storage           |

---

## 3. Core Components

### 3.1 Desktop UI

Responsible for:

- Profiles
- Browser launch
- Settings
- Sessions
- Automation status
- Diagnostics

The UI must not directly manage browser processes.

```text
React
  ↓
Tauri API
  ↓
Rust Runtime
```

---

### 3.2 Rust Runtime

The Rust runtime is the core of Keres.

Responsibilities:

- Process management
- Profile management
- Engine management
- Session management
- Network configuration
- Automation
- MCP
- Storage
- Security-sensitive operations

---

### 3.3 Profile Manager

Owns the lifecycle of browser profiles.

```text
Create
  ↓
Configure
  ↓
Launch
  ↓
Running
  ↓
Stop
  ↓
Delete
```

Each profile has independent persistent browser data.

---

### 3.4 Runtime Manager

Controls browser processes.

Responsibilities:

- Start browser
- Stop browser
- Monitor processes
- Detect crashes
- Manage runtime state
- Clean up resources

---

### 3.5 Engine Manager

Provides a common interface for browser engines.

```text
Engine Manager
      │
 ┌────┴─────┐
 │          │
Chromium   Gecko
```

Engine-specific implementation must remain isolated from the rest of the application.

---

### 3.6 Network Manager

Handles per-profile network configuration.

Supported network types include:

- Direct
- HTTP
- HTTPS
- SOCKS5

Network configuration belongs to the profile.

---

### 3.7 Session Manager

Tracks active browser sessions.

```text
Profile
   ↓
Session
   ↓
Browser Process
```

A session represents a currently running browser instance.

---

### 3.8 Automation Manager

Provides a unified browser automation interface.

```text
Automation Manager
       │
 ┌─────┴─────┐
 │           │
 CDP        BiDi
 │           │
Chromium    Gecko
```

The rest of Keres should use the Keres automation abstraction rather than directly depending on CDP or BiDi.

---

### 3.9 MCP Server

The MCP server exposes Keres capabilities to AI agents.

```text
AI Agent
   ↓
MCP
   ↓
Keres Automation API
   ↓
Session Manager
   ↓
Browser
```

MCP must not bypass Keres' permission and security layers.

---

## 4. Profile Isolation

Each profile receives its own browser data directory.

```text
profiles/
├── profile-a/
│   └── browser-data/
├── profile-b/
│   └── browser-data/
└── profile-c/
    └── browser-data/
```

Profiles must never accidentally share:

- Cookies
- Local storage
- Sessions
- Browser preferences
- Extensions
- Authentication state

---

## 5. Browser Engine Abstraction

The application communicates with engines through a common interface.

Conceptually:

```rust
trait BrowserEngine {
    launch()
    stop()
    status()
    capabilities()
}
```

Implementations:

```text
ChromiumEngine
GeckoEngine
```

This prevents engine-specific code from spreading across the application.

---

## 6. Browser Launch Flow

```text
User
 ↓
Create/Select Profile
 ↓
Rust Runtime
 ↓
Profile Manager
 ↓
Engine Manager
 ↓
Network Manager
 ↓
Browser Process
 ↓
Automation Endpoint
 ↓
Session Manager
 ↓
Ready
```

---

## 7. Automation Flow

### Chromium

```text
Keres Automation API
        ↓
       CDP
        ↓
    Chromium
```

### Gecko

```text
Keres Automation API
        ↓
       BiDi
        ↓
      Gecko
```

External automation:

```text
Playwright
    ↓
Keres Runtime
    ↓
Browser
```

AI automation:

```text
AI Agent
    ↓
MCP
    ↓
Keres Runtime
    ↓
Browser
```

---

## 8. IPC Architecture

Frontend communication follows:

```text
React
  ↓
Tauri Commands
  ↓
Rust Services
  ↓
Core Components
```

The frontend must not:

- Spawn browser processes
- Access profile directories directly
- Execute arbitrary shell commands
- Manage engine lifecycle

---

## 9. Storage Architecture

Keres uses local persistence.

Conceptually:

```text
Keres Data
├── Application Configuration
├── Profiles
├── Browser Data
├── Sessions
├── Logs
└── Cache
```

Sensitive data must be handled separately from ordinary configuration where appropriate.

---

## 10. Security Boundary

The main security boundaries are:

```text
Frontend
   │
   ▼
Tauri IPC
   │
   ▼
Rust Runtime
   │
   ├── Profile Storage
   ├── Browser Processes
   └── MCP
```

All boundaries must validate inputs and permissions.

AI agents must not receive unrestricted access to the entire runtime.

---

## 11. MCP Permission Flow

```text
AI Agent
   ↓
MCP Request
   ↓
Authentication / Permission Check
   ↓
Profile Permission Check
   ↓
Automation API
   ↓
Browser Session
```

Permissions should support restricting agents to specific profiles and capabilities.

---

## 12. Process Architecture

Keres consists of multiple operating-system processes.

```text
Keres Desktop
     │
     └── Rust Runtime
             │
       ┌─────┴─────┐
       │           │
 Chromium       Gecko
 Process        Process
```

Each active profile should run in an appropriately isolated browser process.

The runtime owns the lifecycle of those processes.

---

## 13. Error Flow

Errors should propagate through structured layers:

```text
Browser Error
      ↓
Engine Layer
      ↓
Runtime Layer
      ↓
Tauri API
      ↓
Frontend
```

Internal errors must not expose sensitive information to users.

---

## 14. Architectural Rules

1. Rust owns runtime logic.
2. React owns presentation.
3. Browser engines remain isolated behind an abstraction.
4. Profiles remain isolated.
5. Automation remains protocol-independent at the application layer.
6. MCP remains an interface layer, not the runtime.
7. Core functionality remains local-first.
8. Security-sensitive operations remain in Rust.
9. Low-level configuration should not leak into the normal UI.
10. Significant architectural changes require an ADR.

---

## 15. Architectural Goal

Keres should maintain this separation:

```text
UI
 ↓
Application API
 ↓
Runtime
 ↓
Profile / Session / Network
 ↓
Engine Abstraction
 ↓
Chromium / Gecko
 ↓
Automation Protocol
```

This allows each layer to evolve independently while keeping the overall system understandable, testable, and maintainable.

```

```
