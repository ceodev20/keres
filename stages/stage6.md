````markdown
# Stage 6 — Engine Architecture

**Status:** Implemented (2026-08)

## Stage 6 status

This stage is implemented and verified:

- Dedicated engine-neutral layer at `src-tauri/src/engines/core/`: `registry`
  (`EngineRegistry`, ordered Chromium → Gecko, `register_into` for provider
  registration), `selection` (`EngineSelector`/`RegistrySelector`, automatic
  prefers Chromium → Gecko among usable engines, explicit choice never silently
  switched), `capabilities` (additive canonical matrix — navigation, tabs,
  windows, input, screenshots, snapshots, evaluation, downloads, cookies, storage,
  extensions, headless, network_control), `compatibility` (Chromium ≥ 120, Gecko
  ≥ 128, checked before startup), `config` (`EngineConfig`/`EngineLaunchSpec`/
  `EngineConfigTranslator`), `descriptor`/`diagnostics` (`EngineDescriptor` +
  `EngineDiagnostics`), `events` (`BrowserEventKind` + CDP/BiDi translators),
  `mapping`, `contract` (`assert_engine_contract`), `dependency`, `manager`, and
  common browser abstractions (`browser.rs`, type foundation for the Automation
  API — documented `allow(dead_code)` until Stages 9–10).
- `engines/mod.rs`: the old `Engines` struct replaced by
  `pub use core::registry::EngineRegistry`; `engines/protocol/{mod,cdp,bidi}.rs`
  adds the `BrowserProtocol` trait + normalized `ProtocolStatus` (status-only;
  sessions/subscriptions return `ENGINE_FEATURE_UNSUPPORTED` until Stage 9).
- Commands: new `engine_discover` (batch descriptors) and `engine_diagnostics`
  (standardized, no profile/session data); `runtime_cdp_status`/`runtime_bidi_status`
  now both return the unified `ProtocolStatus` through `adapter_for(engine)`.
- Profile integration: `profile::manager` holds an `Arc<dyn EngineSelector>`
  (`RegistrySelector`), calls `ensure_launchable` before launch; runtime selection
  is validated, never substituted. `runtime::manager::available_engine` removed.
- Errors: `ENGINE_INCOMPATIBLE`, `ENGINE_FEATURE_UNSUPPORTED`,
  `ENGINE_PROTOCOL_UNSUPPORTED` added; capability honesty fix — Gecko
  `network_control` corrected to `Unsupported` (until Stage 8).
- Frontend: new types (`EngineDescriptor`, `EngineDiagnostics`, `CapabilityReport`,
  `CompatibilityReport`, `ProtocolStatus`); engine store loads via batch
  `discoverEngines()`; Runtimes banners render descriptor source/version/compatibility;
  endpoint probe shows the unified `ProtocolStatus` (version + page/context count).
- Tests: engine-layer contract tests (2) + registry/selection/capability/
  compatibility/config/diagnostics/events/mapping unit tests; `EnvGuard` reentrant
  per-thread env lock eliminates the parallel env-override flake; 285 Rust tests.
- Verified: `cargo fmt`, `cargo clippy --all-targets -D warnings`, `cargo test`,
  `cargo check --release`; `npm lint/typecheck/format:check/test/build` all green.

## Objective

Unify Chromium and Gecko behind a stable Keres engine architecture.

The rest of Keres must interact with browsers through engine-independent interfaces while allowing each engine to use its native implementation internally.

---

## 1. Engine Registry

Create the central engine registry.

```text
Engine Registry
├── Chromium
└── Gecko
````

Responsibilities:

* Register engines
* Discover installed engines
* Query engine versions
* Query capabilities
* Validate compatibility
* Select an engine
* Report engine status

---

## 2. Engine Provider Interface

Define the primary engine contract.

```text
EngineProvider

initialize()
validate()
start()
stop()
restart()
health()
capabilities()
version()
endpoint()
diagnostics()
```

The interface must remain independent of CDP, BiDi, Chromium, and Gecko implementation details.

---

## 3. Engine Adapter

Separate engine lifecycle from browser protocol implementation.

```text
Engine Provider
      │
      ├── Runtime Adapter
      │
      └── Protocol Adapter
```

Example:

```text
Chromium
├── Chromium Provider
└── CDP Adapter

Gecko
├── Gecko Provider
└── BiDi Adapter
```

This allows the engine lifecycle and automation protocol to evolve independently.

---

## 4. Common Browser Abstractions

Define common concepts shared by both engines.

```text
Browser
BrowserContext
Page
Frame
Target
Window
Cookie
Storage
Download
NetworkRequest
```

These become the foundation for the Keres Automation API.

---

## 5. Capability System

Create a capability matrix.

```text
Engine
   ↓
Capabilities
   ├── Supported
   ├── Unsupported
   ├── Partial
   └── VersionDependent
```

Example:

```text
                    Chromium      Gecko
Screenshots            ✓            ✓
Navigation             ✓            ✓
JavaScript             ✓            ✓
CDP                    ✓            —
BiDi                   —            ✓
Feature X              ✓            Partial
```

Keres must never pretend that engines have identical capabilities.

---

## 6. Engine Selection

Create an engine-selection service.

Selection may be based on:

* User choice
* Profile configuration
* Required capability
* Platform
* Installed runtime
* Compatibility
* Runtime availability

Example:

```text
Profile
   ↓
Engine Preference
   ↓
Compatibility Check
   ↓
Engine
```

The user should normally see:

```text
Browser Engine

○ Recommended
○ Chromium
○ Firefox
```

rather than technical protocol settings.

---

## 7. Engine Compatibility

Create the compatibility layer.

Track:

```text
Keres Version
Engine Version
Engine Provider Version
Protocol Version
Platform
Architecture
```

Compatibility should be evaluated before runtime startup.

```text
Engine
   ↓
Compatibility Manager
   ↓
Compatible?
   ├── Yes → Start
   └── No  → Explain / Update
```

---

## 8. Engine Configuration Translation

Keres configuration must be expressed at the product level.

Example:

```text
Keres Profile
├── Language
├── Timezone
├── Screen
├── Network
└── Identity
```

The selected engine translates these into its own implementation.

```text
Keres Configuration
        ↓
Engine Adapter
        ↓
Chromium Configuration
```

or:

```text
Keres Configuration
        ↓
Engine Adapter
        ↓
Gecko Configuration
```

Raw engine flags must not become the public Keres configuration model.

---

## 9. Protocol Abstraction

Define a generic browser protocol interface.

```text
BrowserProtocol

connect()
disconnect()
is_connected()
create_session()
close_session()
send()
subscribe()
capabilities()
```

Implement:

```text
Chromium → CDP Adapter
Gecko    → BiDi Adapter
```

Protocol-specific messages must remain inside their adapters.

---

## 10. Browser Object Mapping

Create a mapping between protocol objects and Keres objects.

```text
Keres Page
   ├── Chromium → CDP Target
   └── Gecko    → BiDi Browsing Context
```

```text
Keres Session
   ├── Chromium → CDP Connection
   └── Gecko    → BiDi Session
```

Application code should interact with the Keres abstraction rather than protocol-specific objects.

---

## 11. Event Abstraction

Normalize common browser events.

Example:

```text
PageCreated
PageClosed
NavigationStarted
NavigationFinished
NavigationFailed
ConsoleMessage
DownloadStarted
DownloadFinished
NetworkRequest
NetworkResponse
```

Engine adapters translate native events into Keres events.

---

## 12. Error Translation

Create standardized engine errors.

```text
EngineError
├── StartupFailed
├── ConnectionFailed
├── ProtocolError
├── UnsupportedFeature
├── VersionMismatch
├── ProcessCrashed
└── Timeout
```

Native Chromium/CDP and Gecko/BiDi errors must not leak directly through the public Keres APIs.

---

## 13. Engine Diagnostics

Every engine must provide standardized diagnostics.

```text
EngineDiagnostics
├── Engine
├── Version
├── Provider
├── Platform
├── Architecture
├── Process
├── Protocol
├── Endpoint
├── Capabilities
└── Health
```

Diagnostics must respect the security and privacy rules defined in `SECURITY.md` and `LOGGING.md`.

---

## 14. Engine Discovery

Keres should be able to discover available engines.

```text
Engine Discovery
      ↓
┌───────────────┐
│ Chromium      │
│ Gecko         │
└───────────────┘
```

Each result should contain:

* Engine
* Version
* Source
* Installation state
* Compatibility
* Availability
* Capabilities

---

## 15. External Engine Integration

External browser projects remain replaceable dependencies.

For each integration maintain:

```text
Engine Dependency
├── Source
├── Version
├── License
├── Checksum
├── Modifications
├── Compatibility
└── Update Channel
```

Keres must not make assumptions that a specific upstream project will exist indefinitely.

---

## 16. Future Engine Support

The architecture must allow another engine to be added without modifying the core runtime or profile system.

Example:

```text
Engine Provider
├── Chromium
├── Gecko
└── Future Engine
```

Adding an engine should primarily require:

```text
New Engine Provider
+
Protocol Adapter
+
Capability Mapping
+
Configuration Adapter
```

---

## 17. Cross-Engine Tests

Create a shared engine test contract.

```text
Engine Test Suite
        │
   ┌────┴────┐
   ↓         ↓
Chromium    Gecko
```

Where supported, both engines must pass tests for:

* Startup
* Shutdown
* Health
* Navigation
* Page creation
* Page closing
* Screenshots
* JavaScript
* Cookies
* Storage
* Downloads
* Events
* Sessions
* Error handling

Engine-specific tests remain separate where behavior legitimately differs.

---

## Architecture

```text
                         Keres
                           │
                  ┌────────┴────────┐
                  ↓                 ↓
            Engine Registry    Compatibility
                  │                 │
                  └────────┬────────┘
                           ↓
                    Engine Provider
                    /             \
                   ↓               ↓
              Chromium            Gecko
                   │               │
             CDP Adapter       BiDi Adapter
                   │               │
                   └───────┬───────┘
                           ↓
                   Common Browser API
                           ↓
                    Automation Layer
```

---

## Important Boundaries

### Runtime Layer

Controls:

* Processes
* Lifecycle
* Health
* Resources

### Engine Layer

Controls:

* Engine selection
* Engine configuration
* Engine capabilities
* Engine compatibility

### Protocol Layer

Controls:

* CDP
* BiDi
* Connections
* Protocol events
* Protocol translation

### Automation Layer

Controls:

* Navigation
* Interaction
* Pages
* Frames
* Screenshots
* Browser tasks

No layer should bypass these boundaries without a documented reason.

---

## Non-Goals

Stage 6 must not implement:

* New fingerprint spoofing techniques
* Advanced network features
* MCP
* AI agents
* Natural-language automation
* Full Playwright compatibility
* Enterprise features
* Cloud synchronization
* Detection guarantees

Stage 6 is an architectural consolidation stage.

---

## Exit Criteria

Stage 6 is complete when:

* Chromium and Gecko implement the same high-level engine contract.
* Engines can be discovered and selected.
* Engine compatibility is validated before startup.
* Engine capabilities are normalized.
* Engine-specific configuration remains isolated.
* CDP and BiDi remain isolated behind protocol adapters.
* Browser objects have common Keres abstractions.
* Browser events are normalized.
* Engine errors are normalized.
* Engine diagnostics are standardized.
* Cross-engine tests execute through a shared contract.
* A future engine can be added without redesigning the Runtime or Profile systems.

---

## Stage 6 Principle

> **One Keres API, multiple browser engines.**

Chromium and Gecko may behave differently internally and use different protocols, but those differences should not leak into the rest of the Keres platform.

```
```
