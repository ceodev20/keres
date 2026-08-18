> **Implementation status — Stage 6 (2026-08):** The engine-neutral layer below
> is implemented in `src-tauri/src/engines/core/` (`registry`, `selection`,
> `capabilities`, `compatibility`, `config`, `descriptor`, `diagnostics`,
> `events`, `mapping`, `contract`, `dependency`, `manager`, `browser`) and
> `src-tauri/src/engines/protocol/` (CDP/BiDi adapters returning a normalized
> `ProtocolStatus`). `EngineRegistry` replaced the old `Engines` struct; selection
> never silently overrides an explicit engine choice; compatibility is enforced
> before startup; the capability matrix is additive and honest (network_control
> `Unsupported` for both engines until Stage 8). See
> `decisions/ADR-005-engine-architecture.md` and `stages/stage6.md`.

```text
Keres
  │
  ├── Engine Abstraction
  │       │
  │       ├── Chromium Adapter
  │       │      ├── Open-source Chromium base
  │       │      ├── ShardX components
  │       │      ├── CloakBrowser components
  │       │      └── Keres components
  │       │
  │       └── Gecko Adapter
  │              ├── Firefox/Gecko base
  │              ├── Camoufox components
  │              └── Keres components
  │
  └── Keres Runtime
```

This is much better than hard-coding the architecture around one project. If one upstream project stops being useful, Keres can replace that component without rewriting the entire browser.

I would replace the previous `ENGINE_ARCHITECTURE.md` with the following:

````markdown
# Keres Browser — Engine Architecture

**Version:** 1.1  
**Status:** Planning  
**Date:** August 2026

---

## 1. Purpose

ENGINE_ARCHITECTURE.md defines how Keres integrates, manages, and extends browser engines.

Keres supports:

- Chromium-based runtimes
- Gecko-based runtimes
- Open-source engine projects
- Keres-owned engine modifications
- Multiple engine providers over time

The architecture must avoid making Keres dependent on a single upstream project.

---

## 2. Core Principle

> Keres owns the browser platform experience, while browser engines remain replaceable implementation layers.

Keres should reuse mature open-source work wherever legally and technically appropriate instead of rebuilding existing engine capabilities unnecessarily.

---

## 3. Engine Architecture

```text
                         Keres
                           │
                    Engine Abstraction
                           │
              ┌────────────┴────────────┐
              │                         │
       Chromium Family            Gecko Family
              │                         │
       Chromium Adapter           Gecko Adapter
              │                         │
       Engine Provider            Engine Provider
              │                         │
       ┌──────┴──────┐          ┌───────┴──────┐
       │             │          │              │
   Open Source    Keres      Open Source    Keres
   Components    Components  Components    Components
```
````

The exact upstream projects used may change over time.

---

## 4. Provider Model

An engine provider is a concrete browser runtime used by Keres.

```text
Engine Provider
├── Source
├── Binary
├── Version
├── Platform
├── Architecture
├── Capabilities
├── Protocol Support
├── Fingerprint Capabilities
└── License Metadata
```

Examples may include:

```text
Chromium Provider
├── Chromium
├── ShardX-derived components
├── CloakBrowser-derived components
└── Keres modifications

Gecko Provider
├── Firefox/Gecko
├── Camoufox-derived components
└── Keres modifications
```

These are architectural examples, not permanent dependencies.

---

## 5. Reuse Strategy

Keres follows this priority:

```text
1. Reuse mature upstream implementation
2. Adapt it behind Keres interfaces
3. Add Keres-specific functionality
4. Replace upstream components only when necessary
```

Keres should not duplicate functionality that can safely be reused.

---

## 6. Open-Source Integration

Open-source projects may be integrated at different levels.

### Level 1 — Runtime

Use an existing compatible binary.

```text
Keres
  ↓
Provider Binary
```

### Level 2 — Source Integration

Build from an upstream source tree.

```text
Keres Build
    ↓
Upstream Source
    +
Keres Changes
    ↓
Engine Binary
```

### Level 3 — Component Integration

Reuse selected implementation components.

```text
Keres Engine
├── Upstream Component A
├── Upstream Component B
└── Keres Component C
```

### Level 4 — Keres Fork

Maintain a Keres-controlled fork when deeper modifications are required.

---

## 7. Dependency Independence

Keres must not expose upstream implementation details to the rest of the application.

Bad:

```text
Profile Manager
    ↓
CloakBrowser API
```

Good:

```text
Profile Manager
    ↓
Keres Engine API
    ↓
Chromium Adapter
    ↓
Provider
```

This makes provider replacement possible.

---

## 8. Chromium Architecture

```text
Keres
 │
 └── Chromium Adapter
       │
       └── Chromium Provider
             │
             ├── Chromium
             ├── Reusable Open-Source Components
             └── Keres Extensions/Patches
```

The Chromium provider is responsible for Chromium-specific implementation.

---

## 9. Chromium Provider Sources

The Chromium implementation may incorporate suitable work from:

```text
Chromium
ShardX
CloakBrowser
Other compatible open-source projects
Keres-owned modifications
```

Before integration, each component must pass:

- License review
- Source compatibility review
- Security review
- Maintenance review
- Build compatibility review
- Behavioral testing

---

## 10. Chromium Build Strategy

Keres should support multiple build modes.

### Provider Binary

```text
Use prebuilt compatible runtime
```

Useful for:

- Development
- Rapid prototyping
- Early releases
- Provider experimentation

### Provider Build

```text
Fetch Source
    ↓
Apply Keres Integration
    ↓
Build Chromium
    ↓
Package Runtime
```

Useful when Keres needs control over the final runtime.

---

## 11. Chromium Modifications

Keres modifications should be separated from upstream code where practical.

```text
chromium/
├── upstream/
├── providers/
├── keres/
│   ├── patches/
│   ├── integrations/
│   └── configuration/
└── build/
```

The exact repository structure may change.

---

## 12. Chromium Patch Management

Keres should avoid maintaining an unstructured collection of modifications.

Each modification should have:

```text
Patch
├── Purpose
├── Upstream Location
├── Keres Reason
├── Compatibility Notes
├── Security Impact
└── Tests
```

Upstream changes must be evaluated before reapplying patches.

---

## 13. Gecko Architecture

```text
Keres
 │
 └── Gecko Adapter
       │
       └── Gecko Provider
             │
             ├── Firefox/Gecko
             ├── Camoufox-derived components
             └── Keres Components
```

The Gecko provider remains independent from Chromium.

---

## 14. Gecko Provider Sources

The Gecko implementation may incorporate suitable work from:

```text
Firefox
Gecko
Camoufox
Other compatible open-source projects
Keres-owned modifications
```

Every external component must undergo the same integration review as Chromium components.

---

## 15. Gecko Build Strategy

Keres should support:

```text
Prebuilt Provider
        OR
Source-Based Provider
```

The choice is determined by:

- Licensing
- Build complexity
- Update frequency
- Runtime requirements
- Distribution rights
- Required Keres modifications

---

## 16. Engine Abstraction

The rest of Keres communicates through a common interface.

```text
Engine
├── launch()
├── shutdown()
├── capabilities()
├── version()
├── health()
├── create_session()
└── diagnostics()
```

Engine-specific behavior remains inside the adapter.

---

## 17. Browser Session

```text
BrowserSession
├── session_id
├── engine
├── runtime
├── profile
├── process
├── automation_endpoint
└── state
```

A session is bound to one engine runtime.

---

## 18. Engine Manager

The Engine Manager owns:

- Provider discovery
- Runtime availability
- Engine lifecycle
- Engine health
- Session creation
- Runtime selection
- Crash detection

It does not own profile data.

---

## 19. Provider Manager

The Provider Manager handles:

```text
Provider Discovery
Provider Registration
Provider Validation
Provider Versioning
Provider Compatibility
Provider Selection
```

Example:

```text
Chromium
 ├── Provider A
 └── Provider B

Gecko
 ├── Provider A
 └── Provider B
```

Only compatible providers may be selected.

---

## 20. Provider Registry

Conceptually:

```text
ProviderRegistry
├── chromium
│   ├── provider_a
│   └── provider_b
└── gecko
    ├── provider_a
    └── provider_b
```

The registry must record:

- Provider name
- Engine family
- Version
- Supported platforms
- Capabilities
- License
- Source
- Integrity metadata
- Keres compatibility

---

## 21. Provider Selection

Selection should follow:

```text
Profile Preference
        ↓
Required Capabilities
        ↓
Platform Compatibility
        ↓
Runtime Availability
        ↓
Provider Compatibility
        ↓
Best Provider
```

Users normally should not need to select a provider.

---

## 22. Recommended Provider

For normal users:

```text
Engine: Recommended
Provider: Automatic
```

Keres chooses the best compatible provider.

Advanced users may explicitly select one.

---

## 23. Provider Failure

If a provider fails validation:

```text
Provider
   ↓
Validation Failed
   ↓
Mark Unavailable
   ↓
Select Compatible Provider
```

If no compatible provider exists, Keres reports the failure.

---

## 24. No Silent Engine Switching

If a user explicitly chooses:

```text
Firefox
```

Keres must not silently switch to Chromium.

If the selected engine is unavailable:

> Firefox runtime is unavailable. Install or enable a compatible Firefox runtime.

Automatic fallback is allowed only for `Recommended` selection.

---

## 25. Fingerprint Integration

Fingerprint-related implementation remains engine-specific.

```text
Fingerprint Configuration
          ↓
Engine Adapter
     ┌────┴────┐
 Chromium     Gecko
     │          │
Provider      Provider
```

A Chromium environment must never be blindly applied to Gecko.

---

## 26. Environment Model

Keres maintains a logical environment model:

```text
Environment
├── Display
├── Locale
├── Timezone
├── Platform
├── Browser
├── Graphics
├── Network
└── Other Engine Capabilities
```

Each engine converts the logical model into its native implementation.

---

## 27. Engine-Specific Environment

```text
Logical Environment
        │
        ├── Chromium Translation
        │
        └── Gecko Translation
```

This allows one profile model to support both engines without pretending they are technically identical.

---

## 28. Automation Architecture

Automation must operate through the Keres abstraction.

```text
Automation API
      ↓
Engine Adapter
      ├── Chromium → CDP
      └── Gecko → BiDi
```

MCP must never depend directly on an upstream browser project's API.

---

## 29. Protocol Independence

Protocol implementation belongs to the engine adapter.

```text
protocols/
├── cdp/
└── bidi/
```

The rest of Keres should use:

```text
Keres Automation API
```

rather than directly calling CDP or BiDi.

---

## 30. Engine Capability Model

Each provider reports:

```text
Capabilities
├── navigation
├── tabs
├── windows
├── input
├── screenshots
├── snapshots
├── evaluation
├── downloads
├── cookies
├── storage
├── extensions
└── advanced_features
```

Capabilities may differ between providers.

---

## 31. Capability Negotiation

```text
Requested Feature
       ↓
Provider Capabilities
       ↓
Supported?
   ┌───┴───┐
  Yes      No
   ↓        ↓
Execute   Error
```

Keres must not assume capability parity.

---

## 32. Runtime Isolation

Each browser profile must have its own runtime session.

```text
Keres
│
├── Profile A → Chromium Session
├── Profile B → Chromium Session
├── Profile C → Gecko Session
└── Profile D → Gecko Session
```

Runtime processes must not share profile state.

---

## 33. Process Architecture

```text
Keres Desktop
      │
 Engine Manager
      │
 ┌────┴───────────────┐
 │                    │
Chromium Runtime   Gecko Runtime
 │                    │
Browser Process    Browser Process
 │                    │
Automation        Automation
Endpoint          Endpoint
```

The exact process topology may vary by provider.

---

## 34. Runtime Packaging

Engine runtimes should be packaged independently from the Tauri application where practical.

```text
Keres Application
       +
Chromium Runtime
       +
Gecko Runtime
```

This reduces application update size and allows independent engine updates.

---

## 35. Runtime Updates

Engine updates are handled by `ENGINE_UPDATES.md`.

```text
Update Manager
      ↓
Provider Runtime
      ↓
Validation
      ↓
Activation
```

A provider update must not require a complete Keres application update unless necessary.

---

## 36. Upstream Updates

For source-based providers:

```text
Upstream Release
      ↓
Compatibility Analysis
      ↓
Apply Keres Integration
      ↓
Build
      ↓
Test
      ↓
Release
```

Keres must maintain a clear record of upstream versions.

---

## 37. Upstream Drift

Upstream changes may invalidate Keres modifications.

Therefore each provider should track:

```text
Upstream Version
Keres Integration Version
Patch Set Version
Compatibility Status
```

---

## 38. Open-Source Dependency Rules

Keres may depend on open-source projects when:

1. Their licenses permit the intended use.
2. Their redistribution requirements can be satisfied.
3. Their source/build model is compatible.
4. Their security posture is acceptable.
5. Their maintenance burden is reasonable.

No dependency should be adopted solely because it provides a desired feature.

---

## 39. License Tracking

Every external component must have recorded:

```text
Project
Version
License
Copyright
Source Location
Modification Status
Distribution Requirements
```

Keres must preserve required notices and attribution.

---

## 40. Dependency Replacement

No external project should become an irreplaceable architectural dependency unless explicitly approved.

```text
Keres Interface
      ↓
External Provider
```

not:

```text
Keres Core
      ↓
External Project API
      ↓
Everything
```

---

## 41. Provider Adapters

Provider-specific code must live behind adapters.

```text
engines/
├── chromium/
│   ├── adapter/
│   ├── providers/
│   └── capabilities/
│
└── gecko/
    ├── adapter/
    ├── providers/
    └── capabilities/
```

---

## 42. Provider Implementations

Example:

```text
chromium/providers/
├── chromium/
├── cloakbrowser/
├── shardx/
└── keres/
```

Example:

```text
gecko/providers/
├── firefox/
├── camoufox/
└── keres/
```

These names represent integration slots. A provider is included only after technical, legal, security, and maintenance review.

---

## 43. Do Not Fork Prematurely

Keres should not immediately create a permanent Chromium or Gecko fork.

Preferred progression:

```text
Existing Provider
       ↓
Adapter
       ↓
Keres Integration
       ↓
Required Modifications
       ↓
Controlled Fork
```

A deep fork becomes justified only when Keres requires changes that cannot reasonably be maintained externally.

---

## 44. Provider Independence

Keres must be able to replace:

```text
CloakBrowser
```

with another compatible Chromium provider without changing:

- Profile Manager
- MCP
- Automation API
- Storage
- UI
- Network Manager

The same principle applies to Gecko providers.

---

## 45. Testing

Every provider must pass:

### Runtime

- Installation
- Launch
- Shutdown
- Crash recovery

### Automation

- Navigation
- Input
- Snapshot
- Screenshot
- Evaluation

### Profile

- Isolation
- Persistence
- Cookies
- Storage

### Environment

- Configuration
- Stability
- Compatibility

### Performance

- Startup
- Memory
- CPU
- Concurrent sessions

---

## 46. Provider Contract Tests

Every provider must implement the same contract.

```text
Provider Contract
       ↓
Chromium Provider A
Chromium Provider B
Gecko Provider A
Gecko Provider B
```

This makes providers interchangeable.

---

## 47. Security Boundary

External engine code is treated as a high-privilege dependency.

Provider updates require:

```text
Integrity Verification
License Verification
Security Review
Compatibility Tests
Runtime Tests
```

A compromised provider must not automatically become the active runtime.

---

## 48. Failure Isolation

Engine failure should not crash the Keres desktop application.

```text
Engine Crash
    ↓
Session Failure
    ↓
Keres Detects Failure
    ↓
Session Recovery
```

The desktop control plane remains operational.

---

## 49. Diagnostics

Engine diagnostics should expose:

```text
Engine
Provider
Version
Runtime Path
Platform
Architecture
Capabilities
Protocol
Health
Last Failure
```

Sensitive profile information must not be included.

---

## 50. UI Abstraction

Normal users see:

```text
Browser

[ Recommended ]
```

Advanced users may see:

```text
Engine

○ Recommended
○ Chromium
○ Firefox
```

Provider selection should normally remain hidden.

---

## 51. Advanced Provider Controls

Advanced users may access:

```text
Engine
Provider
Runtime Version
Protocol
Capabilities
```

These controls should not appear in the default experience.

---

## 52. Architecture Directory

```text
engines/
├── core/
│   ├── engine.rs
│   ├── session.rs
│   ├── capabilities.rs
│   └── provider.rs
│
├── chromium/
│   ├── adapter/
│   ├── providers/
│   ├── environment/
│   └── tests/
│
├── gecko/
│   ├── adapter/
│   ├── providers/
│   ├── environment/
│   └── tests/
│
└── common/
    ├── lifecycle.rs
    ├── health.rs
    └── diagnostics.rs
```

The final repository structure may evolve during implementation.

---

## 53. Responsibility Boundaries

### Engine Manager

Owns:

- Runtime lifecycle
- Provider selection
- Session creation
- Engine health

### Provider Manager

Owns:

- Provider registry
- Provider compatibility
- Provider discovery
- Provider validation

### Profile Manager

Owns:

- Profile identity
- Profile data
- Profile configuration

### Automation Manager

Owns:

- Browser automation
- Engine-neutral browser actions

### Protocol Layer

Owns:

- CDP
- WebDriver BiDi
- Protocol-specific communication

### Fingerprint System

Owns:

- Environment model
- Engine-specific environment translation

### Update Manager

Owns:

- Runtime updates
- Installation
- Activation
- Rollback

---

## 54. What Engine Architecture Must Not Own

It must not own:

- User interface state
- Billing
- MCP transport
- Profile storage
- AI-agent logic
- Cloud synchronization
- Application authentication

---

## 55. Final Architecture

```text
                              Keres
                                │
                         Engine Abstraction
                                │
                 ┌──────────────┴──────────────┐
                 │                             │
             Chromium                       Gecko
              Adapter                       Adapter
                 │                             │
          Provider Manager              Provider Manager
                 │                             │
       ┌─────────┼─────────┐          ┌────────┼────────┐
       │         │         │          │        │        │
   Chromium   ShardX   Other      Firefox  Camoufox  Other
       │         │      Provider      │        │      Provider
       └─────────┴─────────┘          └────────┴────────┘
                 │                             │
            Runtime                       Runtime
                 │                             │
              CDP                           BiDi
                 │                             │
                 └──────────────┬──────────────┘
                                │
                       Automation Abstraction
                                │
                ┌───────────────┼───────────────┐
                │               │               │
               UI              MCP          Internal API
```

---

## 56. Architectural Goal

> **Keres should combine the best available open-source browser-engine work without becoming architecturally dependent on any single project.**

The architecture prioritizes:

1. Reuse over unnecessary reinvention.
2. Provider abstraction over hard dependencies.
3. Chromium and Gecko independence.
4. Open-source integration where legally and technically appropriate.
5. Keres-owned interfaces.
6. Replaceable providers.
7. Independent runtime updates.
8. Strong compatibility testing.
9. Simple user experience.
10. The ability to progressively take deeper ownership of the engines when justified.

> **Use the ecosystem. Own the platform.**

```

```
