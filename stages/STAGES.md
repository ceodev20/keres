Yes. Since **Stages 1–5 are now defined**, I would update `STAGES.md` so it reflects the architecture we've actually settled on—especially the decision to **reuse existing Chromium/Gecko infrastructure rather than build browser engines from scratch**.

````markdown
# Keres Browser — STAGES

**Version:** 1.1  
**Status:** Planning  
**Date:** August 2026

---

## Development Philosophy

Keres is a browser runtime platform, not a browser-engine project.

Keres should:

- Reuse mature open-source browser infrastructure where practical.
- Avoid unnecessary Chromium/Gecko forks.
- Keep browser engines replaceable.
- Own the profile, runtime, automation, MCP, and UX layers.
- Prefer choices over configurations.
- Keep engine-specific complexity behind adapters.
- Build the system from the inside out.
- Validate licensing before integrating third-party projects.
- Never make "undetectable" guarantees.

---

# Stage 1 — Foundation

Build the Keres desktop application foundation.

### Deliverables

- Tauri 2.x
- Rust backend
- React + TypeScript frontend
- Application shell
- Project structure
- React ↔ Rust communication
- Configuration system
- Storage foundation
- Structured logging
- Unified error system
- Platform detection
- Security foundation
- Testing foundation
- CI/build pipeline

### Exit Criteria

Keres launches successfully and the application foundation works without depending on a browser engine.

---

# Stage 2 — Core Runtime

Build the engine-independent runtime management layer.

### Deliverables

- Runtime Manager
- Runtime abstraction
- Runtime Provider interface
- Process Manager
- Runtime state machine
- Runtime registry
- Runtime identity
- Runtime endpoints
- Runtime capabilities
- Runtime health monitoring
- Runtime events
- Runtime configuration
- Resource-management foundation
- Runtime cleanup
- Runtime API

### Exit Criteria

Keres can manage browser runtime lifecycles through a generic interface without knowing Chromium or Gecko internals.

---

# Stage 3 — Profile System

Build persistent isolated browser profiles.

### Deliverables

- Profile model
- Profile CRUD
- Profile repository
- Profile storage
- Profile isolation
- Profile identity
- Engine selection
- Identity configuration foundation
- Network configuration foundation
- Profile states
- Profile locking
- Profile duplication
- Profile import/export foundation
- Profile validation
- Profile API
- Profile events

### Exit Criteria

Users can create and manage isolated profiles independently of any browser engine.

---

# Stage 4 — Chromium Engine

Integrate Chromium as the first production browser engine.

### Deliverables

- Chromium Engine Provider
- Chromium runtime management
- Runtime validation
- Profile → Chromium integration
- Chromium launch configuration
- CDP integration
- Chromium lifecycle
- Chromium capabilities
- Window management
- Storage isolation
- Network integration boundary
- Chromium version management
- Crash recovery
- Diagnostics
- Chromium compatibility tests

### Open-Source Strategy

Reuse suitable Chromium-based projects and components where technically and legally appropriate.

Keres should not maintain a Chromium fork unless there is a clear product requirement that cannot reasonably be satisfied otherwise.

### Exit Criteria

Keres can reliably launch and manage isolated Chromium profiles through the generic runtime architecture.

---

# Stage 5 — Gecko Engine

Integrate Gecko as the second production browser engine.

### Deliverables

- Gecko Engine Provider
- Gecko runtime management
- Runtime validation
- Profile → Gecko integration
- Gecko profile adapter
- Gecko launch configuration
- WebDriver BiDi integration
- Gecko lifecycle
- Gecko capabilities
- Window management
- Storage isolation
- Network integration boundary
- Gecko version management
- Crash recovery
- Diagnostics
- Gecko compatibility tests

### Open-Source Strategy

Evaluate and reuse suitable Gecko/Firefox projects and components, including compatible projects such as Camoufox where appropriate.

All third-party integrations must pass licensing and compatibility review.

### Exit Criteria

Keres can reliably launch and manage isolated Gecko profiles through the same runtime architecture used by Chromium.

---

# Stage 6 — Engine Architecture

Unify Chromium and Gecko behind a stable engine abstraction.

### Deliverables

- Engine Provider API
- Engine Adapter API
- Engine capability system
- Engine compatibility layer
- Cross-engine contracts
- Engine-specific configuration boundaries
- Version compatibility system
- Engine discovery
- Engine selection
- Common browser abstractions

### Architecture

```text
                 Keres
                   │
             Engine Layer
              /         \
             ↓           ↓
        Chromium       Gecko
           ↓              ↓
          CDP            BiDi
````

### Exit Criteria

The rest of Keres can operate without directly depending on Chromium or Gecko implementation details.

---

# Stage 7 — Fingerprint Architecture

Build the browser identity and fingerprint consistency system.

### Deliverables

* Fingerprint model
* Fingerprint seed
* Identity generation
* Identity persistence
* Browser/OS coherence
* Screen characteristics
* WebGL characteristics
* Canvas characteristics
* Font characteristics
* Locale
* Timezone
* Hardware characteristics
* Engine-specific fingerprint adapters
* Fingerprint validation
* Fingerprint regression testing

### Principle

Keres should prioritize coherent, internally consistent browser identities rather than independently randomizing individual browser properties.

### Exit Criteria

A profile has a deterministic identity that remains consistent across launches and is correctly represented by the selected engine.

---

# Stage 8 — Network Architecture

Build profile-level network management.

### Deliverables

* Direct connection
* HTTP proxy
* HTTPS proxy
* SOCKS5 proxy
* Proxy authentication
* Per-profile proxy configuration
* Proxy testing
* DNS configuration
* Network state
* Network capability reporting
* Engine-specific network adapters

### Exit Criteria

Profiles can use independent network configurations without cross-profile leakage.

---

# Stage 9 — Session System

Build the browser session abstraction.

### Deliverables

* Session lifecycle
* Session ownership
* Session permissions
* Page management
* Session events
* Session cleanup
* Task management
* Reconnection handling
* Session health
* Runtime ↔ session relationship

### Architecture

```text
Profile
   ↓
Runtime
   ↓
Session
   ↓
Pages / Contexts
```

### Exit Criteria

Multiple profiles and sessions can operate concurrently with predictable lifecycle and isolation.

---

# Stage 10 — Automation API

Build Keres' engine-neutral browser automation API.

### Deliverables

* Navigation
* Locators
* Click
* Fill
* Type
* Keyboard
* Mouse
* Scroll
* Frames
* Wait conditions
* Screenshots
* Snapshots
* JavaScript evaluation
* Cookies
* Storage
* Downloads
* Network inspection
* Event handling
* Batch operations
* Task cancellation

### Architecture

```text
Automation API
       ↓
Session API
       ↓
Runtime API
       ↓
Engine Adapter
```

### Exit Criteria

Core browser automation works through a Keres-owned API without exposing CDP or BiDi to application-level consumers.

---

# Stage 11 — Native MCP

Make Keres natively accessible to AI agents.

### Deliverables

* Native MCP server
* MCP transport
* Browser tools
* Profile tools
* Runtime tools
* Session tools
* Navigation tools
* Interaction tools
* Snapshot tools
* Screenshot tools
* Automation tools
* Tool discovery
* Permissions
* Authentication
* Session authorization

### Architecture

```text
AI Agent
   ↓
Native MCP
   ↓
Keres Automation API
   ↓
Keres Runtime
```

Users should not need to separately install and configure Playwright MCP.

### Exit Criteria

An MCP-compatible agent can discover Keres, select/create a profile, launch a runtime, and perform browser tasks.

---

# Stage 12 — Playwright Compatibility

Provide compatibility for Playwright users without making Playwright the Keres core.

### Deliverables

* Playwright adapter
* Browser connection
* Context mapping
* Page mapping
* Locator mapping
* Navigation mapping
* Input mapping
* Screenshot mapping
* Event mapping
* Error translation

### Architecture

```text
Playwright
    ↓
Keres Adapter
    ↓
Keres Automation API
```

### Exit Criteria

Common Playwright workflows can operate through Keres while Keres remains independent of Playwright internally.

---

# Stage 13 — Compatibility & Detection Lab

Build the testing infrastructure for browser compatibility, identity consistency, and automation behavior.

### Deliverables

* Browser compatibility tests
* Fingerprint consistency tests
* Web API tests
* Canvas tests
* WebGL tests
* Font tests
* WebRTC tests
* Browser behavior tests
* Automation-signal regression tests
* Cross-engine regression tests
* Version regression tests
* Compatibility snapshots

### Principle

Testing should measure behavior and consistency.

Keres must not promise universal invisibility or guaranteed bypass of third-party detection systems.

### Exit Criteria

Engine and fingerprint changes can be regression-tested before release.

---

# Stage 14 — Desktop UX

Build the production Keres user experience.

### Deliverables

* Profile dashboard
* Profile creation wizard
* Engine selection
* Network configuration
* Profile settings
* Launch interface
* Browser window management
* Session management
* Runtime status
* Activity indicators
* Error recovery
* Settings
* Diagnostics
* Updates

### UX Principle

> Choices over configurations.

Users should select sensible options rather than manually configuring browser internals.

### Exit Criteria

A non-technical user can create a profile and launch a browser without understanding engines, CDP, BiDi, fingerprints, or runtime processes.

---

# Stage 15 — AI Automation Experience

Build the user-facing AI automation experience.

### Deliverables

* AI automation interface
* Natural-language tasks
* Agent sessions
* Task visualization
* Approval controls
* Action history
* Task cancellation
* Browser observation
* Screenshots
* Snapshots
* Automation permissions
* Workflow recording
* Workflow replay

### Example

```text
User
 ↓
"Collect the prices from this website."
 ↓
Keres Agent Runtime
 ↓
Profile
 ↓
Browser
 ↓
Automation API
 ↓
Result
```

### Exit Criteria

Users can perform useful browser automation without writing code or manually configuring browser automation infrastructure.

---

# Stage 16 — Reliability & Performance

Optimize the complete runtime.

### Deliverables

* Startup optimization
* Runtime memory optimization
* IPC optimization
* Browser process optimization
* Snapshot optimization
* Concurrent runtime optimization
* Crash recovery
* Resource limits
* Diagnostics
* Performance benchmarks
* Long-running session tests

### Exit Criteria

Keres remains stable and predictable under multiple concurrent profiles and long-running sessions.

---

# Stage 17 — Security & Privacy Hardening

Perform the final security and privacy hardening.

### Deliverables

* Local security model
* MCP authorization
* Session authorization
* Filesystem access controls
* Secret protection
* Credential protection
* IPC validation
* Network security
* Update verification
* Dependency auditing
* Threat-model review
* Privacy review

### Exit Criteria

Sensitive operations are authorized, secrets are protected, and browser automation cannot arbitrarily access unrelated local resources.

---

# Stage 18 — Updates & Distribution

Build production runtime and application distribution.

### Deliverables

* Installers
* Code signing
* Application updates
* Chromium updates
* Gecko updates
* Runtime updates
* Rollback
* Release channels
* Version compatibility checks
* Runtime integrity verification

### Architecture

```text
Keres
├── Application
├── Chromium Runtime
└── Gecko Runtime
```

Engine updates should be independently manageable where practical.

### Exit Criteria

Users can safely install, update, rollback, and recover Keres and its browser runtimes.

---

# Stage 19 — Enterprise Foundation

Add organizational capabilities.

### Deliverables

* Organizations
* Teams
* Users
* Roles
* Permissions
* Shared profiles
* Profile locking
* Audit logs
* Central configuration
* Deployment controls
* Optional synchronization
* Enterprise policies

### Exit Criteria

Organizations can manage Keres across multiple machines while preserving the local-first architecture.

---

# Stage 20 — Public Release

Prepare Keres for v1.0.

### Deliverables

* Final compatibility matrix
* Documentation
* Installers
* Licensing
* Privacy documentation
* Security documentation
* Support infrastructure
* Crash monitoring
* Release monitoring
* Upgrade path

### v1.0 Requirements

* Stable Chromium runtime
* Stable Gecko runtime
* Profile isolation
* Network configuration
* Fingerprint architecture
* Session system
* Automation API
* Native MCP
* Playwright compatibility
* Reliable updates
* Security review
* Production UX

---

# Development Order

```text
Stage 1
Foundation
   ↓
Stage 2
Core Runtime
   ↓
Stage 3
Profiles
   ↓
Stage 4
Chromium
   ↓
Stage 5
Gecko
   ↓
Stage 6
Engine Architecture
   ↓
Stage 7
Fingerprint Architecture
   ↓
Stage 8
Network
   ↓
Stage 9
Sessions
   ↓
Stage 10
Automation API
   ↓
Stage 11
Native MCP
   ↓
Stage 12
Playwright
   ↓
Stage 13
Compatibility Lab
   ↓
Stage 14
Desktop UX
   ↓
Stage 15
AI Automation
   ↓
Stage 16
Performance
   ↓
Stage 17
Security
   ↓
Stage 18
Updates
   ↓
Stage 19
Enterprise
   ↓
Stage 20
Public Release
```

# Architectural Ownership

Keres should own:

```text
Profile System
Runtime Management
Engine Abstraction
Session System
Automation API
Native MCP
UX
Permissions
Updates
Enterprise Layer
```

Keres should preferably reuse:

```text
Chromium
Gecko
CDP
WebDriver BiDi
Playwright
MCP Specification
Open-Source Browser Infrastructure
```

The goal is to **compose and productize existing browser technology**, not unnecessarily rebuild it.

# Core Rule

> **Keres owns the orchestration layer, not the browser engines.**

Browser engines are replaceable infrastructure.

Profiles, runtime orchestration, automation, AI integration, and the user experience are the core Keres platform.

```
```
