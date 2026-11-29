````markdown
# Keres Browser — System Architecture

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. System Overview

```text
┌──────────────────────────────────────────────┐
│                 Keres Desktop               │
│             React + TypeScript              │
└───────────────────────┬──────────────────────┘
                        │
                    Tauri IPC
                        │
┌───────────────────────▼──────────────────────┐
│                Keres Runtime                 │
│                    Rust                      │
├──────────────────────────────────────────────┤
│ Profile Manager                              │
│ Session Manager                              │
│ Engine Manager                               │
│ Network Manager                              │
│ Automation Manager                           │
│ MCP Server                                   │
│ Storage                                      │
└───────────────┬──────────────────────────────┘
                │
         Browser Runtime Layer
                │
        ┌───────┴────────┐
        │                │
┌───────▼──────┐ ┌───────▼──────┐
│   Chromium   │ │    Gecko     │
│    Engine    │ │    Engine    │
└───────┬──────┘ └───────┬──────┘
        │                │
       CDP              BiDi
        │                │
        └───────┬────────┘
                │
        External Automation
                │
       ┌────────┼─────────┐
       │        │         │
   Playwright   MCP   Keres API
```
````

---

## 2. Architectural Layers

### Layer 1 — Presentation

**React + TypeScript**

Responsible for:

- Profiles
- Sessions
- Settings
- Browser controls
- Automation controls
- Diagnostics

The UI never directly controls browser processes.

Presentation follows ADR-070: the default surface is agency-first (Home,
Profiles, Workflows, Cloud, Browsers, Backups, Files, Guide, Settings).
Developer surfaces — MCP/AI access, the SDK/Playwright gateway, raw protocol
endpoints, and Diagnostics — render only when the persisted
`developer_access.developer_mode` flag is on. The flag changes disclosure,
never permissions, and is set through the audited `dev_access_configure`
command.

---

### Layer 2 — Desktop Bridge

**Tauri**

Provides:

- Frontend/Rust communication
- Application lifecycle
- Window management
- Secure IPC

---

### Layer 3 — Runtime

**Rust**

The central application layer.

Responsible for:

- Profile lifecycle
- Browser lifecycle
- Session management
- Network configuration
- Automation
- MCP
- Storage
- Security

---

### Layer 4 — Browser Runtime

Provides a common abstraction over:

```text
Chromium
Gecko
```

Each engine implementation manages its own:

- Binary
- Launch configuration
- Process lifecycle
- Automation protocol
- Engine-specific capabilities

---

### Layer 5 — Automation

```text
Automation API
      │
 ┌────┴─────┐
 │          │
 CDP       BiDi
 │          │
Chromium   Gecko
```

The application interacts with a unified automation abstraction rather than directly depending on a specific protocol.

---

## 3. Core Runtime Components

```text
Keres Runtime
├── Profile Manager
├── Session Manager
├── Engine Manager
├── Network Manager
├── Automation Manager
├── MCP Server
├── Storage Manager
├── Configuration Manager
├── Process Manager
└── Diagnostics
```

---

## 4. Profile Architecture

Each profile is an isolated workspace.

```text
Profile
├── Identity
├── Engine
├── Environment
├── Network
├── Browser Data
├── Extensions
└── Permissions
```

Persistent browser data must remain isolated between profiles.

---

## 5. Process Architecture

```text
Keres Desktop
      │
      ▼
Rust Runtime
      │
 ┌────┴─────┐
 │          │
Profile A  Profile B
 │          │
 ▼          ▼
Browser    Browser
Process    Process
```

The runtime owns all browser processes and their lifecycle.

---

## 6. AI Architecture

```text
AI Agent
   │
   ▼
MCP
   │
   ▼
Keres MCP Server
   │
   ▼
Permission Layer
   │
   ▼
Automation Manager
   │
   ▼
Browser Session
```

AI agents never receive unrestricted access to the runtime.

---

## 7. External Automation

Keres should support external automation without requiring Keres-specific implementations where standard protocols are sufficient.

```text
Playwright
    │
    ▼
Browser Automation Endpoint
    │
    ▼
Keres Browser
```

MCP provides the higher-level AI-agent interface.

---

## 8. Data Flow

### Profile Launch

```text
User
 ↓
UI
 ↓
Tauri
 ↓
Profile Manager
 ↓
Engine Manager
 ↓
Network Manager
 ↓
Process Manager
 ↓
Browser
 ↓
Session Ready
```

### AI Automation

```text
AI Agent
 ↓
MCP
 ↓
Permission Check
 ↓
Automation Manager
 ↓
Browser
 ↓
Result
 ↓
MCP
 ↓
AI Agent
```

---

## 9. Storage Architecture

```text
Keres Data
├── Application Configuration
├── Profile Metadata
├── Profile Browser Data
├── Session State
├── Logs
└── Cache
```

Sensitive credentials must receive additional protection.

---

## 10. Security Boundaries

```text
┌──────────────┐
│ Web Content  │
└──────┬───────┘
       │
┌──────▼───────┐
│ Browser      │
└──────┬───────┘
       │
┌──────▼───────┐
│ Rust Runtime │
└──────┬───────┘
       │
┌──────▼───────┐
│ Tauri / UI   │
└──────────────┘
```

Additional boundary:

```text
AI Agent
   ↓
MCP
   ↓
Permissions
   ↓
Runtime
```

Every boundary must validate inputs and enforce permissions.

---

## 11. Design Rules

1. Rust owns system-level operations.
2. React owns presentation.
3. Tauri provides the controlled bridge.
4. Engines remain behind an abstraction.
5. Profiles remain isolated.
6. Automation remains protocol-independent at the application layer.
7. MCP remains an interface to the runtime, not the runtime itself.
8. Browser processes are owned by the runtime.
9. Core functionality remains local-first.
10. Security-sensitive operations remain in Rust.

---

## 12. Architectural Goal

```text
Simple UI
    ↓
Stable Application API
    ↓
Unified Runtime
    ↓
Isolated Profiles
    ↓
Engine Abstraction
    ↓
Chromium / Gecko
```

> **Keres should hide system complexity from users while preserving full control and extensibility for developers.**

```

```
