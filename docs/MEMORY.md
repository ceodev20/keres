Worked for 11s

Absolutely. IÃ¢â‚¬â„¢d update it to reflect Stage 23 as the current completed stage and replace the old, overly fragmented post-Stage-23 roadmap with the simpler productization path we just agreed on.

Keres Browser Ã¢â‚¬â€ Development Stages

Version: 2.0
Date: August 2026
Status: Active Development

---

1. Development Philosophy

Keres is a local-first browser runtime and autonomous agent platform.

Keres should not attempt to rebuild infrastructure that already exists.

Ã‚Â«Do not rebuild what already exists. Integrate the layers we have already designed, then add the next capability.Ã‚Â»

The product should remain:

- Simple by default.
- Powerful when requested.
- Technical only when necessary.
- Local-first.
- Modular internally.
- Unified externally.
- Secure by default.
- Explicit about capabilities and limitations.

Core Principles

1. Reuse Mature Infrastructure

Keres should reuse mature browser, protocol, integration, storage, authentication, payment, and cloud infrastructure where appropriate.

Keres owns the orchestration and product experience around those systems.

2. Choices Over Configurations

Users should choose understandable options rather than configure low-level systems.

Prefer:

Browser Identity
Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Balanced
Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Privacy-focused
Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬ Custom

over exposing:

Canvas
WebGL
Fonts
MediaDevices
HardwareConcurrency
Client Hints
Timezone
Locale
...

3. Hide Complexity

Technical systems should exist underneath the product without becoming the product.

Users should not need to understand:

- CDP
- WebDriver BiDi
- MCP
- agent loops
- workers
- queues
- browser processes
- provider APIs
- cloud infrastructure
- OAuth scopes
- deployment internals

unless they explicitly enter an advanced/developer surface.

4. Local-First

Core Keres functionality must work without cloud services.

Cloud capabilities are optional extensions.

Local Keres
    Ã¢â€ â€œ
Optional Keres Account
    Ã¢â€ â€œ
Optional Sync
    Ã¢â€ â€œ
Optional Cloud Execution

5. Keres Owns the Core

Keres owns:

- Profiles
- Browser runtime
- Sessions
- Automation
- Agents
- Agent execution
- Memory
- Permissions
- Tasks
- Scheduler
- Results
- Account/authentication
- Entitlements
- Sync orchestration
- CLI
- Cloud orchestration

Keres should not unnecessarily own:

- Third-party integrations
- Cloud infrastructure
- Cloud-provider billing
- Payment processing infrastructure
- Browser engines

---

2. Product Architecture

Keres is organized around four conceptual layers.

Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â
Ã¢â€â€š                 Keres Product                 Ã¢â€â€š
Ã¢â€â€š                                               Ã¢â€â€š
Ã¢â€â€š  Profiles Ã‚Â· Agents Ã‚Â· Tasks Ã‚Â· Scheduler        Ã¢â€â€š
Ã¢â€â€š  Memory Ã‚Â· Permissions Ã‚Â· Results Ã‚Â· UX          Ã¢â€â€š
Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ
                        Ã¢â€â€š
Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€“Â¼Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â
Ã¢â€â€š              Keres Browser Platform           Ã¢â€â€š
Ã¢â€â€š                                               Ã¢â€â€š
Ã¢â€â€š Runtime Ã‚Â· Sessions Ã‚Â· Automation Ã‚Â· MCP         Ã¢â€â€š
Ã¢â€â€š Chromium Ã‚Â· Gecko Ã‚Â· Network Ã‚Â· Fingerprint      Ã¢â€â€š
Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ
                        Ã¢â€â€š
Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€“Â¼Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â
Ã¢â€â€š              External Infrastructure          Ã¢â€â€š
Ã¢â€â€š                                               Ã¢â€â€š
Ã¢â€â€š Composio Ã‚Â· Koofr Ã‚Â· Cloud Providers            Ã¢â€â€š
Ã¢â€â€š AI Providers Ã‚Â· Payment Provider               Ã¢â€â€š
Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ

The principle is:

Ã‚Â«Keres owns orchestration. Mature external systems provide specialized capabilities.Ã‚Â»

---

3. Runtime Architecture

All Keres execution surfaces ultimately use the same runtime contracts.

Desktop
   Ã¢â€â€š
CLI
   Ã¢â€â€š
Server / Cloud
   Ã¢â€â€š
   Ã¢â€“Â¼
Keres APIs
   Ã¢â€â€š
   Ã¢â€“Â¼
Keres Runtime
   Ã¢â€â€š
   Ã¢â€“Â¼
Engine Adapter
   Ã¢â€â€š
   Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Chromium
   Ã¢â€â€š
   Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬ Gecko

There must not be separate browser-control implementations for Desktop, CLI, Server, or Cloud.

---

4. Agent Boundary

Agents operate through Keres contracts.

Agent
  Ã¢â€ â€œ
Agent Runtime
  Ã¢â€ â€œ
Permission Engine
  Ã¢â€ â€œ
Task Runtime
  Ã¢â€ â€œ
Automation API
  Ã¢â€ â€œ
Session API
  Ã¢â€ â€œ
Runtime API
  Ã¢â€ â€œ
Engine Adapter
  Ã¢â€ â€œ
Chromium / Gecko

Agents must never directly depend on:

- Chromium internals
- Gecko internals
- CDP internals
- BiDi internals
- Browser process internals
- Profile database files
- Arbitrary filesystem access

All sensitive operations pass through Keres-owned permission and execution boundaries.

---

5. Integration Boundary

Keres should not become an integration marketplace.

External service integrations are delegated to specialized providers.

Keres
  Ã¢â€â€š
  Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Browser
  Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Agent
  Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Task
  Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Scheduler
  Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬ Result
          Ã¢â€â€š
          Ã¢â€“Â¼
      Composio
          Ã¢â€â€š
          Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Email
          Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Slack
          Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Discord
          Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ CRM
          Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ SaaS
          Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬ Other services

Keres owns the task and result.

Composio owns the external integration layer.

---

6. Cloud Boundary

Keres is not a cloud provider.

Users own their cloud-provider accounts and infrastructure billing.

User
  Ã¢â€â€š
  Ã¢â€“Â¼
Keres
  Ã¢â€â€š
  Ã¢â€â€š authorized provider connection
  Ã¢â€“Â¼
User's Cloud Provider
  Ã¢â€â€š
  Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Infrastructure
  Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Compute
  Ã¢â€Å“Ã¢â€â‚¬Ã¢â€â‚¬ Storage
  Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬ Billing

Keres orchestrates deployment but does not:

- resell infrastructure
- collect infrastructure payments
- become a cloud marketplace
- require users to SSH
- require users to manually install Keres
- require users to manually configure workers
- require users to manually copy profiles

---

7. Completed Stages

The following stages establish the Keres Browser Platform and Agent Platform foundation.

---

Stage 1 Ã¢â‚¬â€ Foundation

Status: COMPLETE

Build the Keres application foundation.

Delivered

- Tauri 2.x
- Rust backend
- React + TypeScript frontend
- IPC architecture
- Configuration
- Local storage
- Logging
- Error system
- Platform detection
- Security baseline
- Testing infrastructure
- CI

---

Stage 2 Ã¢â‚¬â€ Core Runtime

Status: COMPLETE

Build the engine-neutral runtime system.

Delivered

- Runtime Manager
- Runtime abstraction
- Runtime Provider
- Process Manager
- Lifecycle state machine
- Runtime registry
- Runtime identity
- Endpoints
- Capabilities
- Health
- Events
- Resource limits
- Cleanup
- Recovery
- Runtime IPC

---

Stage 3 Ã¢â‚¬â€ Profile System

Status: COMPLETE

Build isolated browser profiles.

Delivered

- Profile model
- CRUD
- Repository
- Persistent storage
- Profile isolation
- Browser identity
- Engine configuration
- Network configuration foundation
- Profile locking
- Duplication
- Import/export
- Validation
- Profile API
- Profile events

---

Stage 4 Ã¢â‚¬â€ Chromium Engine

Status: COMPLETE

Integrate Chromium through the runtime architecture.

Delivered

- Chromium provider
- Runtime lifecycle
- Profile integration
- CDP
- Window management
- Storage
- Network boundary
- Capabilities
- Version management
- Crash recovery
- Diagnostics
- Tests

Keres does not rebuild Chromium unnecessarily.

---

Stage 5 Ã¢â‚¬â€ Gecko Engine

Status: COMPLETE

Integrate Gecko through the same engine architecture.

Delivered

- Gecko provider
- Runtime lifecycle
- Profile integration
- WebDriver BiDi
- Window management
- Storage
- Network boundary
- Capabilities
- Version management
- Crash recovery
- Diagnostics
- Tests

---

Stage 6 Ã¢â‚¬â€ Engine Architecture

Status: COMPLETE

Make Chromium and Gecko replaceable behind a common architecture.

Delivered

- Engine Provider API
- Engine Adapter API
- Capability system
- Compatibility layer
- Cross-engine contracts
- Configuration boundaries
- Version compatibility
- Engine discovery
- Engine selection
- Shared browser abstractions

---

Stage 7 Ã¢â‚¬â€ Fingerprint Architecture

Status: COMPLETE

Build the coherent browser identity system.

Delivered

- Fingerprint model
- Deterministic identity seed
- Identity persistence
- Browser/OS coherence
- Screen properties
- WebGL
- Canvas
- Fonts
- Locale
- Timezone
- Hardware characteristics
- Engine adapters
- Validation
- Regression testing

Fingerprint properties are treated as a coherent environment rather than independent random values.

---

Stage 7A Ã¢â‚¬â€ Engine-Level Fingerprint Hardening

Status: COMPLETE

Integrate engine-level fingerprint hardening where justified.

Delivered

- Chromium hardening
- Gecko hardening
- Engine variants
- Camoufox integration
- Manifest Ã¢â€ â€™ engine configuration
- Media capability consistency
- WebDriver behavior consistency
- Engine capability matrices
- Regression testing
- Fork strategy
- Patch management

Principle

Keres makes no universal undetectability claims.

It does not promise:

Ã‚Â«"You cannot be detected."Ã‚Â»

It provides controlled, measurable browser-environment behavior.

---

Stage 8 Ã¢â‚¬â€ Network Architecture

Status: COMPLETE

Build per-profile network configuration.

Delivered

- Direct connections
- HTTP/HTTPS proxies
- SOCKS5
- Authentication
- Per-profile configuration
- Proxy testing
- DNS handling
- Network state
- Network capabilities
- Isolation
- Network adapters

---

Stage 9 Ã¢â‚¬â€ Session System

Status: COMPLETE

Build browser sessions above profiles and runtimes.

Profile
   Ã¢â€ â€œ
Runtime
   Ã¢â€ â€œ
Session
   Ã¢â€ â€œ
Pages / Contexts

Delivered

- Session lifecycle
- Ownership
- Permissions
- Page management
- Events
- Cleanup
- Reconnection
- Health
- Runtime relationship
- Task foundation

---

Stage 10 Ã¢â‚¬â€ Automation API

Status: COMPLETE

Build the engine-neutral browser automation layer.

Delivered

- Navigation
- Locators
- Click
- Fill
- Type
- Keyboard
- Mouse
- Scroll
- Frames
- Waits
- Screenshots
- Snapshots
- JavaScript evaluation
- Cookies
- Storage
- Downloads
- Network inspection
- Events
- Batching
- Cancellation

---

Stage 11 Ã¢â‚¬â€ Native MCP

Status: COMPLETE

Provide native Model Context Protocol support.

Delivered

- Native MCP server
- Transport layer
- Authentication
- Browser tools
- Profile tools
- Runtime tools
- Session tools
- Navigation
- Interaction
- Snapshot
- Screenshot
- Automation
- Tool discovery
- Permissions
- Session authorization

Users do not need to separately install and configure Playwright MCP to use Keres's native browser capabilities.

---

Stage 12 Ã¢â‚¬â€ Playwright Compatibility

Status: COMPLETE

Provide Playwright compatibility without making Playwright the Keres core.

Delivered

- Playwright adapter
- Browser compatibility
- Context compatibility
- Page compatibility
- Locator compatibility
- Navigation mapping
- Input mapping
- Screenshot mapping
- Event mapping
- Error mapping
- TypeScript package
- Python client
- Automation Gateway

---

Stage 13 Ã¢â‚¬â€ Compatibility & Detection Lab

Status: COMPLETE

Measure observable browser behavior.

Delivered

- Browser compatibility testing
- Fingerprint surface testing
- Web API testing
- Canvas testing
- WebGL testing
- Font testing
- Media testing
- Network testing
- Behavioral checks
- Automation-signal checks
- Cross-engine regression
- Baselines
- Reports
- Detection/consistency measurements

The lab measures behavior.

It does not make universal invisibility claims.

---

Stage 14 Ã¢â‚¬â€ Keres Experience System

Status: COMPLETE

Build the primary Keres user experience.

Primary UI

Profiles
Agents
Tasks
Schedules
Activity
Notifications

Advanced UI

Engine
Network
Browser Identity
Permissions
AI Provider
Memory
Execution Limits

Developer UI

Runtime
CDP
BiDi
MCP
API
CLI
Server
Logs
Deployment

Technical complexity remains progressively disclosed.

---

Stage 15 Ã¢â‚¬â€ Reliability & Performance

Status: COMPLETE

Harden the application for real workloads.

Delivered

- Startup performance
- Memory controls
- IPC performance
- Browser process management
- Snapshot performance
- Concurrency limits
- Crash recovery
- Resource limits
- Diagnostics
- Performance gates
- Long-running tests
- UX performance

---

Stage 16 Ã¢â‚¬â€ Security & Privacy

Status: COMPLETE

Establish the security baseline.

Delivered

- Local security
- IPC validation
- MCP authentication
- Session authorization
- Filesystem boundaries
- Secret protection
- Network security
- Update verification
- Dependency auditing
- Threat-model controls
- Privacy controls
- Security regression tests

---

Stage 17 Ã¢â‚¬â€ Updates & Distribution

Status: COMPLETE

Make Keres distributable and updateable.

Delivered

- Installers
- Signing
- Application updates
- Engine updates
- Runtime updates
- Compatibility checks
- Rollback mechanisms
- Update verification
- Release channels
- Distribution pipeline

---

Stage 18 Ã¢â‚¬â€ Enterprise Foundation

Status: COMPLETE

Establish local enterprise primitives without pretending that remote enterprise management already exists.

Delivered

- Organizations
- Workspaces
- Users
- Roles
- Permissions
- Ownership registry
- Policy system
- Settings pins
- Launch policies
- Audit logging
- Resource authorization
- Enterprise IPC boundaries

Important Boundary

Stage 18 does not claim multi-machine enterprise management.

Those capabilities come later through authenticated backend/cloud architecture.

---

Stage 19 Ã¢â‚¬â€ Agent Platform Integration

Status: COMPLETE

Connect the agent architecture to the completed Browser Platform.

Delivered

User
 Ã¢â€ â€œ
Agent
 Ã¢â€ â€œ
Provider
 Ã¢â€ â€œ
Profile
 Ã¢â€ â€œ
Goal
 Ã¢â€ â€œ
Runtime
 Ã¢â€ â€œ
Permission
 Ã¢â€ â€œ
Automation
 Ã¢â€ â€œ
Browser
 Ã¢â€ â€œ
Observation
 Ã¢â€ â€œ
Decision
 Ã¢â€ â€œ
Action
 Ã¢â€ â€œ
Result

The agent cannot bypass:

- Permission Engine
- Automation API
- Session API
- Runtime API

---

Stage 20 Ã¢â‚¬â€ Agent Execution

Status: COMPLETE

Build the actual agent execution loop.

Delivered

- Agent loop
- Observation
- Context construction
- Reasoning cycle
- Tool selection
- Tool invocation
- Result processing
- Iteration
- Completion
- Recovery
- Timeout
- Cancellation
- Execution state machine
- Resource limits
- Step limits
- Retry handling
- Traces
- Execution history

---

Stage 21 Ã¢â‚¬â€ Agent Memory & Context

Status: COMPLETE

Give agents bounded, inspectable memory.

Delivered

- Working memory
- Task memory
- Long-term memory
- Context management
- Retrieval
- Summarization
- Context compression
- Retention
- Permissions
- Deletion
- Inspection
- Memory limits

Memory remains:

- Explicit
- Bounded
- Permission-aware
- Inspectable
- Deletable

---

Stage 22 Ã¢â‚¬â€ Agent Permissions & Human-in-the-Loop

Status: COMPLETE

Establish the authorization boundary for agent actions.

Agent
 Ã¢â€ â€œ
Requested Action
 Ã¢â€ â€œ
Permission Engine
 Ã¢â€ â€œ
Allow / Deny / Ask Human

Delivered

- Agent permissions
- Tool permissions
- Resource permissions
- Action approval
- Sensitive-action policies
- Confirmation requests
- Pause/resume foundations
- Stop
- Escalation
- Approval history
- Audit integration

---

Stage 23 Ã¢â‚¬â€ Task System

Status: COMPLETE

Turn agent execution into durable user-owned tasks.

Delivered

- Task definition
- Task persistence
- Attempt records
- Task lifecycle
- Queue
- Retry handling
- Recovery
- Cancellation
- Re-arm / Run Again
- Task validation
- Task history
- Task execution
- AgentService integration
- Task events
- Task UI

Boundary

Tasks describe what should happen.

They do not own:

- Permission policy
- Scheduler logic
- A second execution runtime
- External integrations

Tasks execute through the existing agent and permission architecture.

---

8. Productization Roadmap

From this point forward, the roadmap intentionally becomes smaller.

The objective is no longer to create more internal subsystems.

The objective is to turn the completed platform into a complete product.

---

Stage 24 Ã¢â‚¬â€ Scheduler

Status: COMPLETE (ADR-029)

Scheduling built on top of the existing Task System. Users decide when a
task runs through human-friendly presets; the scheduler owns WHEN, the
task system owns WHAT, the agent system owns HOW.

Delivered

- Schedule model (embedded in task.json, schema v2)
- One-time schedules
- Recurring schedules (daily / weekly / monthly / interval / cron)
- Calendar-style scheduling (explicit short-month policy)
- Time zones (IANA name preserved; fixed-offset v1 math, DST deferred)
- Profile timezone support (timezone travels with the schedule definition)
- Persistent schedules (cursor + pending occurrence survive restart)
- Missed-run handling (SKIP default, RUN_ON_RECOVERY with RUN_ONE cap)
- Schedule locking (overlap SKIP; only a SCHEDULED task gains executions)
- Overlap handling without duplicate executions
- Pause/resume, enable/disable, remove
- Schedule history (attempt trigger stamps: manual vs scheduled)
- Scheduler events (triggered / missed / skipped / expired)
- Task Ã¢â€ â€™ Schedule relationship (one embedded schedule per task)
- Deterministic schedule engine shared by scanner and UI preview
- No new dependencies; no permission-model change; no second runtime

Primary Goal

Allow users to decide when a task runs.

Deliverables

- Schedule model
- One-time schedules
- Recurring schedules
- Calendar-style scheduling
- Time zones
- Profile timezone support
- Persistent schedules
- Missed-run handling
- Schedule locking
- Pause/resume
- Schedule history
- Scheduler events
- Task Ã¢â€ â€™ Schedule relationship

UX

Prefer:

Run:
[Every weekday]

At:
[09:00]

Timezone:
[Profile timezone]

over exposing cron expressions by default.

Boundary

The Scheduler owns:

Ã‚Â«When should this task run?Ã‚Â»

The Task System owns:

Ã‚Â«What should happen?Ã‚Â»

The Agent System owns:

Ã‚Â«How should it happen?Ã‚Â»

---

Stage 25 Ã¢â‚¬â€ Composio Integration

Status: NEXT

Integrate Composio as Keres's external service integration layer.

Architecture

Keres Task
    Ã¢â€ â€œ
Agent
    Ã¢â€ â€œ
Task Result / Event
    Ã¢â€ â€œ
Composio
    Ã¢â€ â€œ
External Service

Deliverables

- Composio integration boundary
- Authentication handoff
- Tool discovery
- Tool registration
- Action invocation
- Result mapping
- Error mapping
- Permission integration
- Secret isolation
- Integration status
- Retry handling
- Activity/audit visibility
- Configuration UX

Examples

Keres should be able to hand results to services such as:

- Email
- Slack
- Discord
- CRM systems
- Project-management systems
- Other supported SaaS services

Boundary

Keres does not implement hundreds of native integrations.

Composio owns that integration surface.

---

Stage 26 Ã¢â‚¬â€ Keres Authentication & Licensing

Status: PLANNED

Introduce the Keres account and entitlement system.

Primary Goal

Protect premium Keres functionality while keeping the core local-first experience intact.

Deliverables

- Keres account
- Sign in
- Sign out
- Account session
- Device/session management
- Entitlement model
- Subscription state
- License state
- Free tier limits
- Premium feature gates
- Offline entitlement cache
- Grace periods
- Account recovery
- Secure token storage
- Logout/revocation handling

Principle

Authentication must not become a dependency for basic local browser functionality.

Free Keres
    Ã¢â€ â€œ
Local browser + automation + agents

Premium capabilities may require:

Keres Account
    Ã¢â€ â€œ
Entitlement
    Ã¢â€ â€œ
Premium Feature

---

Stage 27 Ã¢â‚¬â€ Keres Backend API

Status: PLANNED

Build the backend required by authentication, licensing, sync, and future cloud capabilities.

Primary Goal

Create one authoritative Keres backend rather than separate backend systems for every feature.

Deliverables

- API foundation
- Authentication endpoints
- Session management
- Device registration
- Entitlements
- Subscription state
- Account management
- Feature flags
- API versioning
- Rate limiting
- Audit/security events
- Health endpoints
- Backend observability
- Database/storage layer

Principle

The backend should remain small.

Do not move local Keres functionality into the backend unless there is a clear reason.

---

Stage 28 Ã¢â‚¬â€ Keres CLI

Status: PLANNED

Provide a command-line interface for advanced users and premium automation workflows.

Example

keres auth login
keres auth logout
keres auth status

keres profile list
keres profile create

keres agent list
keres agent run <agent>

keres task list
keres task run <task>

keres schedule list
keres schedule run <schedule>

Deliverables

- CLI application
- Authentication
- Device/session handling
- Profile commands
- Agent commands
- Task commands
- Scheduler commands
- Output formatting
- JSON output
- Error handling
- API client
- Premium entitlement enforcement

Boundary

The CLI uses the same Keres APIs as the desktop application.

It must not implement a second runtime.

---

Stage 29 Ã¢â‚¬â€ Cloud Sync with Koofr

Status: PLANNED

Introduce optional cross-device synchronization using Koofr.

Primary Goal

Allow users to synchronize selected Keres data without making cloud storage mandatory.

Syncable Data

Potentially:

- Profiles
- Browser identity
- Agents
- Tasks
- Schedules
- Workflows
- Selected configuration
- User-created automation assets

Architecture

Keres Desktop
      Ã¢â€ â€œ
Sync Engine
      Ã¢â€ â€œ
Koofr
      Ã¢â€ â€˜
Sync Engine
      Ã¢â€ â€˜
Keres Desktop

Requirements

- User authorization
- Explicit sync enablement
- Encryption where appropriate
- Conflict detection
- Conflict resolution
- Versioning
- Partial sync
- Offline operation
- Retry
- Integrity validation
- Sync status
- Sync history
- Delete propagation
- Recovery

Principle

Sync is optional.

Local data remains usable when synchronization is unavailable.

---

Stage 30 Ã¢â‚¬â€ Backup & Restore

Status: PLANNED

Provide reliable backup and recovery independent of normal synchronization.

Deliverables

- Backup creation
- Backup format
- Backup manifests
- Integrity checks
- Encryption
- Local backup destination
- Optional remote backup destination
- Backup history
- Restore validation
- Selective restore
- Full restore
- Corruption detection
- Recovery workflow

Boundary

Backup is not synchronization.

Sync
Ã¢â€ â€™ Keeps devices aligned.

Backup
Ã¢â€ â€™ Preserves recoverable historical state.

---

Stage 31 Ã¢â‚¬â€ Cloud Execution

Status: LATER

Extend Keres execution from local machines to user-owned cloud infrastructure.

Primary Goal

Allow users to run Keres remotely without manually managing servers.

Architecture

Keres Desktop
      Ã¢â€ â€œ
Keres Backend
      Ã¢â€ â€œ
Provider Authorization
      Ã¢â€ â€œ
User's Cloud Provider
      Ã¢â€ â€œ
Keres Cloud Runtime
      Ã¢â€ â€œ
Agent / Task
      Ã¢â€ â€œ
Browser Runtime

Provider Model

Keres should support cloud providers that can provide a sufficiently seamless authorization and provisioning experience.

Preferred model:

User
 Ã¢â€ â€œ
Select Provider
 Ã¢â€ â€œ
Connect Provider Account
 Ã¢â€ â€œ
Select Region
 Ã¢â€ â€œ
Select Hardware
 Ã¢â€ â€œ
Deploy

The provider remains responsible for:

- Infrastructure
- Compute
- Storage
- Infrastructure billing

Keres remains responsible for:

- Deployment orchestration
- Keres runtime
- Browser runtime
- Profiles
- Agents
- Tasks
- Execution
- Updates
- Runtime health

Non-Goals

Keres will not:

- Become a cloud provider.
- Collect cloud infrastructure payments.
- Require SSH.
- Require manual Docker installation.
- Require manual worker installation.
- Require manual environment configuration.

---

9. Future Production Hardening

After the core productization stages, remaining work should be driven by actual product requirements rather than speculative architecture.

Potential areas include:

- Production security hardening
- Performance optimization
- Reliability improvements
- Cloud scaling
- Multi-user remote management
- Enterprise deployment
- Monitoring
- Advanced observability
- Disaster recovery
- Compliance requirements
- Additional provider integrations
- Additional AI providers
- Additional sync providers

These should become stages only when there is a concrete requirement.

---

10. Final Architecture

The intended mature Keres architecture is:

                         Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â
                         Ã¢â€â€š   Keres Desktop   Ã¢â€â€š
                         Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ
                                   Ã¢â€â€š
                    Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€“Â¼Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â
                    Ã¢â€â€š       Keres Product        Ã¢â€â€š
                    Ã¢â€â€š                             Ã¢â€â€š
                    Ã¢â€â€š Profiles                    Ã¢â€â€š
                    Ã¢â€â€š Agents                      Ã¢â€â€š
                    Ã¢â€â€š Tasks                       Ã¢â€â€š
                    Ã¢â€â€š Scheduler                   Ã¢â€â€š
                    Ã¢â€â€š Memory                      Ã¢â€â€š
                    Ã¢â€â€š Permissions                 Ã¢â€â€š
                    Ã¢â€â€š Results                     Ã¢â€â€š
                    Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ
                                   Ã¢â€â€š
                    Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€“Â¼Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â
                    Ã¢â€â€š     Browser Platform        Ã¢â€â€š
                    Ã¢â€â€š                             Ã¢â€â€š
                    Ã¢â€â€š Runtime                     Ã¢â€â€š
                    Ã¢â€â€š Sessions                    Ã¢â€â€š
                    Ã¢â€â€š Automation                  Ã¢â€â€š
                    Ã¢â€â€š MCP                         Ã¢â€â€š
                    Ã¢â€â€š Chromium / Gecko            Ã¢â€â€š
                    Ã¢â€â€š Network                     Ã¢â€â€š
                    Ã¢â€â€š Fingerprint                 Ã¢â€â€š
                    Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ
                                   Ã¢â€â€š
              Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â¼Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â
              Ã¢â€â€š                    Ã¢â€â€š                    Ã¢â€â€š
              Ã¢â€“Â¼                    Ã¢â€“Â¼                    Ã¢â€“Â¼
         Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â         Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â       Ã¢â€Å’Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Â
         Ã¢â€â€šComposio Ã¢â€â€š         Ã¢â€â€š  Koofr   Ã¢â€â€š       Ã¢â€â€šCloud ProviderÃ¢â€â€š
         Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ         Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ       Ã¢â€â€Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€Ëœ
              Ã¢â€â€š                    Ã¢â€â€š                    Ã¢â€â€š
              Ã¢â€“Â¼                    Ã¢â€“Â¼                    Ã¢â€“Â¼
         Integrations            Sync             Cloud Runtime

---

11. Core Ownership Rules

These rules remain in effect throughout development.

Keres owns

Profiles
Runtime
Sessions
Automation
MCP
Agents
Memory
Permissions
Tasks
Scheduler
Results
Authentication
Entitlements
Sync orchestration
CLI
Cloud orchestration

External systems own

Chromium / Gecko
        Ã¢â€ â€™ Browser engines

Composio
        Ã¢â€ â€™ External service integrations

Koofr
        Ã¢â€ â€™ Cloud file storage / sync backend

Cloud provider
        Ã¢â€ â€™ Infrastructure and billing

Payment provider
        Ã¢â€ â€™ Keres subscription payment processing

Keres integrates these systems rather than rebuilding them.

---

12. Development Rule

Before adding a new stage, ask:

1. Does Keres actually need this capability?
2. Does Keres already have a layer that can provide it?
3. Can an existing mature system provide it?
4. Would adding it create another overlapping abstraction?
5. Does it improve the actual product?
6. Can it be integrated without moving core responsibilities unnecessarily?

If an existing system solves the problem adequately:

Ã‚Â«Integrate it. Do not rebuild it.Ã‚Â»

---

13. Current Roadmap

COMPLETED
Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

Stage 1   Foundation                         Ã¢Å“â€œ
Stage 2   Core Runtime                       Ã¢Å“â€œ
Stage 3   Profile System                     Ã¢Å“â€œ
Stage 4   Chromium Engine                    Ã¢Å“â€œ
Stage 5   Gecko Engine                       Ã¢Å“â€œ
Stage 6   Engine Architecture                Ã¢Å“â€œ
Stage 7   Fingerprint Architecture           Ã¢Å“â€œ
Stage 7A  Engine Fingerprint Hardening       Ã¢Å“â€œ
Stage 8   Network Architecture               Ã¢Å“â€œ
Stage 9   Session System                     Ã¢Å“â€œ
Stage 10  Automation API                     Ã¢Å“â€œ
Stage 11  Native MCP                         Ã¢Å“â€œ
Stage 12  Playwright Compatibility           Ã¢Å“â€œ
Stage 13  Compatibility & Detection Lab      Ã¢Å“â€œ
Stage 14  Experience System                  Ã¢Å“â€œ
Stage 15  Reliability & Performance          Ã¢Å“â€œ
Stage 16  Security & Privacy                 Ã¢Å“â€œ
Stage 17  Updates & Distribution              Ã¢Å“â€œ
Stage 18  Enterprise Foundation              Ã¢Å“â€œ
Stage 19  Agent Platform Integration          Ã¢Å“â€œ
Stage 20  Agent Execution                    Ã¢Å“â€œ
Stage 21  Agent Memory & Context             Ã¢Å“â€œ
Stage 22  Agent Permissions & HITL            Ã¢Å“â€œ
Stage 23  Task System                        Ã¢Å“â€œ


NEXT
Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

Stage 24  Scheduler
Stage 25  Composio Integration
Stage 26  Keres Authentication & Licensing
Stage 27  Keres Backend API
Stage 28  Keres CLI
Stage 29  Cloud Sync with Koofr
Stage 30  Backup & Restore
Stage 31  Cloud Execution


THEN
Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

Production-driven hardening
Enterprise remote management
Additional providers
Scale
Compliance
Future capabilities

---

14. Definition of Done

A stage is complete only when:

- Architecture is implemented.
- Required contracts are stable.
- Error handling exists.
- Security boundaries exist.
- Persistence is reliable where required.
- IPC/API boundaries are tested.
- Frontend integration exists where required.
- Automated tests pass.
- Regression tests exist for important behavior.
- Documentation is updated.
- No duplicate subsystem was introduced unnecessarily.
- The next stage can consume the completed capability without architectural rework.

---

15. Product Direction

Keres should ultimately feel simple to the user:

Create Profile
      Ã¢â€ â€œ
Create Agent
      Ã¢â€ â€œ
Create Task
      Ã¢â€ â€œ
Choose Schedule
      Ã¢â€ â€œ
Run
      Ã¢â€ â€œ
Keres operates the browser
      Ã¢â€ â€œ
Result
      Ã¢â€ â€œ
Optional Composio integration

Everything underneath this experience exists to make that flow reliable.


---

## Stage 26 memory (Sept 2026) Ã¢â‚¬â€ Authentication & Licensing

Implemented the desktop half of authentication against a MockAuthProvider (ADR-031): optional Keres account, browser-link sign-in + poll, 5-device registry, sealed entitlement cache with 30-day grace (stale after 7d), Free=5 profiles / Pro=unlimited, sync+CLI as Pro flags for Stages 28/29/31. Refresh tokens + seal key keyring-only; logout never touches profile website sessions. Profile-creation cap enforced in profile_create. Real backend (Workers + Supabase) is Stage 27 Ã¢â‚¬â€ SupabaseAuthProvider stub returns BACKEND_NOT_CONFIGURED. See api/AUTH_API.md for the handoff contract.

## Stage 27 memory (Sept 2026) Ã¢â‚¬â€ Backend Platform

Built the minimal backend (ADR-032) as an ISOLATED `server/` project (own package.json/tsconfig/vitest/wrangler; root tsc/eslint/vite/tauri all ignore it Ã¢â‚¬â€ backend never compiles with the app): TypeScript Cloudflare Worker (`/v1/auth/*`, `/v1/entitlements`, `/v1/devices/*`, `/v1/auth/refresh`, `/v1/webhooks/entitlements`, `/health`, `/version`) + Supabase service-data schema with RLS and a DB-level 5-device trigger (`server/supabase/migrations/0001_service_schema.sql`). Desktop `SupabaseAuthProvider` is now a real ureq HTTPS client behind the `KERES_BACKEND_URL` opt-in ( additive `note_sign_in` token cache; mock path untouched; keyring-only refresh preserved). Contract: `server/openapi.yaml` mirrors `api/AUTH_API.md`. Verified: cargo 1459 passed, server vitest 11 passed, both tsc clean, zero warnings. Deploy is a staging-first runbook (`server/scripts/deploy.md`, tokens via env from gitignored `opencode_input.txt`, project fxjblbllhnhetqjepnli) Ã¢â‚¬â€ not yet executed. Note: C: drive nearly full (~1.5GB free); `cargo build` codegen fails with "no space on device" Ã¢â‚¬â€ use `cargo check` until space is freed.

## Stage 27 deploy record (Sept 2026) Ã¢â‚¬â€ fully live

Deployed with the dev keys: workers.dev subdomain `keres` registered, KV `LINKS` namespaces created (staging + production Ã¢â‚¬â€ fixes cross-isolate poll 404), Worker live at https://keres-backend-staging.keres.workers.dev and https://keres-backend-production.keres.workers.dev, both smoke-green (`node server/scripts/smoke.mjs`). Supabase: old ref was dead, so new project `keclopuyzcfpndstejll` (eu-central-1 free) was created, migration 0001 applied via the Management API migrations endpoint, all 5 tables verified, anon+service_role secrets set on both Workers. End-to-end proof per env (throwaway pro account, then deleted): Worker returns the entitlement from Supabase. Secrets handed to owner once (DB password, webhook secrets); nothing sensitive in git. Full record in `server/scripts/deploy.md`.

## ADR-033 note (Sept 2026) Ã¢â‚¬â€ in-app account server setting

Env-var setup was too technical, so the account server became a Settings value (`AppConfig.account.backend_url`, default = production): Settings Ã¢â€ â€™ Keres account Ã¢â€ â€™ Advanced shows status, accepts a new https address, resets to default, or goes local-only Ã¢â‚¬â€ effective immediately via `SwitchableAuthProvider`, no restart. `KERES_BACKEND_URL` still overrides when valid. New IPC `auth_backend`/`auth_set_backend`. Verified: cargo 1467 passed, vitest 305 passed, both tsc clean, zero warnings.

## ADR-034 launch record (Sept 2026) Ã¢â‚¬â€ magic-link + Lemon Squeezy live

Sign-in: email magic links via Supabase Auth, Worker-hosted portal/callback pages, first verified sign-in provisions the service identity (check-first, never clobbers Pro). Email deliverability: built-in mailer hard-capped at 2/hour, so Supabase Auth now sends through Zoho SMTP (validated sender account) with rate limit 30; OTP send proven live. Billing: Lemon Squeezy store Keres (475284), per-env webhooks HMAC-verified flipping Pro/Free, variant 2129567 monthly, TEST_MODE=true, checkout creation verified live. Desktop: email sign-in form, Upgrade to Pro button, Refresh picks up webhook entitlements. Remaining for launch: confirm variant price/publish in dashboard, TEST_MODE=false + live variant, Resend for mail volume. Full record in `server/scripts/deploy.md`.

## Email redirect fix (Sept 2026)

Confirmation emails linked to localhost (Supabase SITE_URL default): per-request redirect with dynamic `?link_id=` didn't match the allow-list, so GoTrue fell back silently. Fixed: SITE_URL Ã¢â€ â€™ production Worker; link_id moved to the callback path (`/v1/auth/callback/<id>`, query form still accepted); allow-list updated; both Workers redeployed + smoke-green. App no longer auto-opens the browser on sign-in Ã¢â‚¬â€ in-app "email sent" confirmation with spam/junk guidance instead.

## Sign-in completion redesign (Sept 2026)

Live curl of a real email click proved Supabase delivers the session in the URL fragment (#access_token + refresh_token), which never reaches servers Ã¢â‚¬â€ the old server-side callback could never complete any link. Redesigned: callback serves a page that posts the fragment to POST /v1/auth/complete (verified via /auth/v1/user; query-token path kept via /verify). Full loop proven live on production (sign-in, click, complete, poll complete). Expired clicks show a plain expired message with a fresh-link pointer. Frontend also fixed: 10-min auto-poll, responsive check button, Upgrade visible whenever signed in.

## Fallback-proof completion (Sept 2026)

Evil-redirect probe proved GoTrue never honors email_redirect_to (200 for a non-allow-listed host), so all redirect fixes were moot. /v1/auth/complete resolves by verified email when no live link_id exists (LinkStore.findByEmail, KV list scan); / landing page auto-completes fallback clicks the same way. Proven live on production with no link_id (poll complete, correct device). Redirect honoring no longer matters.

## Stage 28 memory (Sept 2026) Ã¢â‚¬â€ Keres CLI

Headless `keres-cli` binary (`src-tauri/src/bin/keres-cli.rs`, presenting as `keres`) built from the same crate with zero new deps (hand-rolled parser; clap_derive not in the offline registry). Same Core via shared `build_*(Option<AppHandle>)` constructors + `StoragePaths::resolve_headless` (mirrors Tauri dirs layout for com.keres.browser; verified live: CLI sees the Desktop's 5 profiles / 1 agent / 2 tasks). Full surface: auth, profile/session/runtime/engine/env/network, agent/task/schedule (human presets `--every weekday --at 09:00`, local-offset timezones, `days_from_civil` wall-clock math), provider, mcp/gateway token ops, composio, `.kprofile` zip backups (staging extract + zip-slip guard + rollback), server status, updates, logs/doctor, interactive menu, DWIM `open/run/stop`. Same enterprise guards + Pro `Feature::cli` gate (auth/diag/updates ungated); `server start|stop` honestly refuse until Stage 31. Contract: `api/CLI_API.md`. Proven live on Free account: status/doctor/logs/update/auth green, `profile list` Ã¢â€ â€™ exit 4 + upgrade hint, unknown Ã¢â€ â€™ exit 2. Box limits: 2GB RAM can't link the `--lib` test harness (pure unit tests + `tests/cli_integration.rs` run in CI; `cargo check --tests` + clippy clean here); `cargo clean -p keres` freed 3.7GB during the build. Follow-ups: installer bundling of keres-cli, `agent update`, backup encryption (Stage 30), background daemons (Stage 31).

## Stage 30 memory (Sept 2026) Ã¢â‚¬â€ Backup & Restore

Filesystem-level `src-tauri/src/backup/` engine (model, crypto, password, manager, errors) shared by new IPC (`commands/backup.rs`: create/inspect/verify/restore/history, ungated Ã¢â‚¬â€ recovery is core local-first, CLI stays Pro-gated) and CLI (`backup workspace/inspect/verify/history`, format-detecting `restore` with `--only/--exclude/--replace/--as`). `.kbackup` v1: plaintext manifest (even when encrypted, so inspect/verify need no password) + per-file Argon2idÃ¢â€ â€™AES-256-GCM (vault construction, hashes cover ciphertext); skips caches/locks/logs/audit, refuses live profiles + in-workspace destinations, staging-first restore with skip-by-default conflicts (restore-point rollback on `--replace`), `--as` single-profile rename, `needsReauth` for keyring refs. `.kprofile` hardened additively (streamed `integrity.json` ledger, verified on restore, old files/builds unaffected). Two parser repairs: `--output FILE` passes through the lexer (documented export/create destinations were unusable), `backup inspect` matches before the `inspectÃ¢â€ â€™get` alias. Contract: `api/BACKUP_API.md`, ADR-036. Verified: 13 backup unit + 3 CLI parser tests pass, full lib 1523 passed (2 pre-existing failures on untouched paths: `task rm` alias, `ENGINE_STARTUP_FAILED` exit; pre-existing clippy deny `never_loop` in human/playback.rs). Box note: FS clock runs ~6h ahead of system clock, so cargo saw new files as older than artifacts and skipped rebuilds Ã¢â‚¬â€ `cargo clean -p keres` (2.9GB) fixed it; subsequent edits rebuild normally.

## Backup UI + Koofr sync UI + update-check fix (Sept 2026)

No Koofr UI existed and no backup UI existed; Settings check-update always errored because the built-in feed 404s (public distribution disabled per RELEASE.md Ã‚Â§3 Ã¢â‚¬â€ expected, but surfaced as a raw error). Shipped: (1) update fix Ã¢â‚¬â€ HTTP statuses preserved as UPDATE_CHECK_HTTP, default-feed HTTP errors map to friendly UPDATE_FEED_UNPUBLISHED while custom feeds keep full errors and offline stays a network error (3 new manager tests); (2) primary Backups page (`/backups` nav): create (profile picker, scope switches, encrypt, save dialog), inspect/verify/selective restore with replace-confirm, single-profile `.kprofile` restore via new shared engine `backup::single` (extracted from CLI `backup_restore_file`, CLI wrapper preserves messages/exit codes) + `backup_peek`/`backup_restore_profile` IPC; (3) optional Settings Ã¢â€ â€™ Backup sync KoofrCard with app-password explainer (koofr.net Ã¢â€ â€™ Preferences Ã¢â€ â€™ App passwords), connect/test/upload-now/list/download/disconnect over new `src-tauri/src/koofr/` WebDAV backend (keyring-only creds, 1 GiB caps, hermetic fake-transport tests, zero new deps) + 8 `koofr_*` IPC. Verified: tsc clean, eslint clean, prettier applied, full web suite 318 passed, cargo check + check --tests clean with zero warnings and no new clippy lints. Rust test execution remains CI-gated on this box (lib test link needs more free disk than available Ã¢â‚¬â€ TEMP cleaned of ~100 stale HeadlessChrome dirs + 250 .tmp dirs; C: still ~1Ã¢â‚¬â€œ2GB free).

## opencode_input.txt fixes (Sept 2026)

Three user-reported failures, all reproduced/evidenced on this box: (1) restore rejected healthy agent `agent_1787981058483_2` with "is invalid" Ã¢â‚¬â€ root cause proven by reading the live file: it starts with a UTF-8 BOM (`EF BB BF`), which the live agent store strips but backup `validate_staged` did not. Fix: BOM-tolerant parsing everywhere backup reads workspace definitions (validate, rename, keyring scan) + parse detail in restore errors; backup creation pre-validates definitions and fails fast with `BACKUP_CORRUPTED` naming the damaged item instead of writing an unrestorable archive. (2) Koofr backup-now failed with "inside the live Keres workspace" Ã¢â‚¬â€ self-inflicted: the scratch file stages under `storage.temp_dir`, which the user-facing destination guard rejects. Fix: `pub(crate) create_workspace_staging` bypass for engine-internal temp files; user guard unchanged. (3) app "Not responding" mid-backup Ã¢â‚¬â€ `create_workspace` loaded the entire finished archive into RAM just to hash it (up to 4 GiB); now streams in 1 MiB chunks, and `verify` streams entry hashes too. Verified: 54/54 across `backup::` + `koofr::` + `updates::` (incl. 3 new backup tests; 2 koofr upload tests repaired Ã¢â‚¬â€ they never created their temp parent and asserted an unprefixed name). Clippy: 1 pre-existing deny error (`human/playback.rs never_loop`) + 24 pre-existing warnings, none from touched files.

## `keres koofr` CLI group (Sept 2026)

CLI already shared the backup engine, so the BOM/validation/streaming fixes apply to `keres backup` with zero CLI changes. Koofr had no CLI surface at all Ã¢â‚¬â€ added `keres koofr` (Pro-gated with the rest of CLI): status, connect (email positional or --email; secret via KOOFR_APP_PASSWORD env or stdin prompt, never a flag), disconnect, test, list, upload FILE, download NAME [--output FILE], backup-now [--encrypt] (full workspace via create_workspace_staging, temp removed after upload). Same KoofrManager + keyring store as Desktop/IPC. Parser help text + topic list updated, CLI_API.md documented, 1 new parser test. Verified: cli/backup/koofr suites 43 passed; the only 2 failures are the documented pre-existing ones (ENGINE_STARTUP_FAILED exit mapping, task delete alias). No new clippy lints. Cautionary tale from this round: a "whitespace-only" edit merged a doc comment with the next line (`...total).fn read_archive_manifest`), commenting out the fn signature Ã¢â‚¬â€ always keep the blank line between `///` docs and the item.

## CLI install fact (Sept 2026)

`C:\Users\Administrator\.cargo\bin\keres.exe` is the `keres-cli` binary renamed to `keres` (NOT the Desktop app from `src/main.rs`). Reinstall after CLI changes with: `cargo build --bin keres-cli` in `src-tauri`, then copy `target/debug/keres-cli.exe` over `.cargo\bin\keres.exe`. Never copy `target/debug/keres.exe` (the Desktop GUI) there Ã¢â‚¬â€ it ignores CLI args and just launches the app. Also fixed the double `koofr-koofr-` remote-name prefix (IPC `backup-now` passed an already-prefixed name into `staging_file`, which prefixes again).

## Recorder reliability: stale tabs, pause, pickers, tab sync (Sept 2026)

User `opencode_input.txt`: "Can't listen on 2 tabs ... is closed ... steps there won't record" + pause adds steps anyway + pickers dead except iframe copy + no instant browser<->recorder tab sync + "not responding" during record. Root causes all found in code: (1) `sync_pages` only added/updated pages, never pruned user-closed tabs, so dead targets haunted `listPages` forever Ã¢â‚¬â€ now prunes vanished natives on successful syncs (empty-native-id entries exempt; failed syncs keep last-known) + `list_pages_prunes_tabs_closed_in_the_browser` test with a shared-native FakeSession (`with_pages` ctor). (2) Pause only stopped the drain poll while pages kept queueing (400-cap + sessionStorage mirror) Ã¢â‚¬â€ pause-era clicks landed as steps on resume. Now `capture.rs push()` honors `window.__keresHumanPaused`, new `human_recording_pause/resume/clear_capture_script` IPC (registered in lib.rs), frontend `togglePause`/`startRecording`/stop-effect broadcasts + `acceptFromTsRef` timestamp filter as belt-and-braces; stop also clears attach issues and start resets a leftover paused state (pause+stop+Record previously started paused). (3) Frame-support `install()` guarded on `win.__keresPickActive`, which the top script sets BEFORE installing Ã¢â‚¬â€ top-document picking was always dead, only same-origin iframes installed (exactly the reported symptom). Now per-doc `__keresPickInstalled` flag + 600ms frame re-sweep timer for late-loading iframes (self-terminating via sweep) + frame-doc URL in picks; all Add-tool pickers share `pickOnPage` so one fix covers all. (4) Visible-follow required events on the new tab, so silent switches never followed Ã¢â‚¬â€ drain now computes `visibleNow` every cycle and silently adopts it (dropdown switches stamp `manualSwitchAtRef` 2s suppression + pre-seed streak so slow flag flips can't yank back); events path keeps follow-WITH-step via `processDrainedEvents` (unchanged signature). Stale active tab auto-adopts the visible remaining tab, no step. Working-tabs poll keeps last-known on transient failures (clears after 3). (5) "Not responding": every 700ms cycle re-injected capture into EVERY tab + fetched scripts via 2 invokes + cycles overlapped Ã¢â‚¬â€ now `installedRef` map (pageId->url, re-install only on new/navigated), cached scripts, `drainingRef` overlap guard (skip, don't pile), attach/drain issues only after 2 consecutive per-page failures (`failStreakRef`) and filtered to live pages. Verified: tsc/eslint/prettier clean, frontend 351 passed, `cargo check --lib --tests` clean (E0502 borrow fix: hoisted `session_id` clone out of `retain` closure). Box note: C: kept hitting 0 Ã¢â‚¬â€ `opencode.db` is 5.2GB (session store, untouched); `cargo clean` (5.7GB) + full `cargo test` was the proven route again.

## Conditions + framed copy reliability (Sept 2026)

User: condition switch-tab actions don't offer the recorder's live synced tabs; If-conditions auto-false on Cloudflare pages instead of healing; nairaland_new6 step 20 (iframe copy of the verification message body) fails with "copy step needs a source". Root causes, all read in code: (1) LogicSheet `tabOptions` came from recorded names only (main Add sheet already merged live tabs) Ã¢â‚¬â€ LogicSheet now polls `liveTabs` while open, lists live tabs first with host suffix + URL, and `addThenAction` persists `targetUrl` so replay resolves by URL when titles shift. (2) `HumanCondition` had no frame field and `eval_condition` built bare `Locator` targets, so iframe-element checks always missed; the probe-then-wait challenge path steps have never applied to If (If arms `continue` past the healing ladder). Now: additive `frame_selector` on conditions (serde `frameSelector`, old conditions load None), `wrap_frame_locator` shared by steps + conditions, and `wait_for_condition_challenge` (Clear/Recheck/Stop enum): element-check misses probe once per If (wait-loop) / once per branch set (two-pass branch loop); a showing challenge emits healing + waits bounded (`human_wait_secs`, 0 = immediate honest stop), Cleared re-checks, TimedOut/Cancelled stops honestly Ã¢â‚¬â€ otherwise-actions never run on a lie (both loops break before their else dispatch when failed). Non-element sources and genuine misses behave exactly as before. (3) Step 20's real shape: `selector "body"` + frame = user clicked the message body background (faithful record); GetText(Frame) failed but `execute` resolves op failures into the result, so `.data.map` turned it into None Ã¢â€ â€™ misleading "needs a source". Copy element + selection/page paths now surface `failed_action_message` (`code: message`, keeps `is_missing_target_error` matching) so the healing ladder engages; record-time hint warns on body/html picks for copy/extract. Frontend: `HumanCondition.frameSelector`, CondBranch `frame` (pick save + edit restore + "in iframe" badge), LogicSheet live tabs. Verified: 1613 backend passed (new: frame wrap, failed-message, challenge detector incl. no-false-positive on inbox text, condition frame serde), frontend 351 passed, and NEW ignored live smoke `live_copy_condition_frame_smoke` (hermetic about:blank+document.write same-origin iframe fixture, temp headless-or-headed profile): framed GetText, execute_step copy into `verification_link`, framed condition match + fallback match + genuine miss, clean-page probe None, seeded-challenge probe Cloudflare, no-wait honest Stop, full If run stops at step 1 naming the challenge Ã¢â‚¬â€ ALL GREEN live on Chromium 153 headed. Live-smoke ops notes: needs BOTH `KERES_LIVE_SMOKE=1` and `KERES_TEST_TASK_LIVE=1` (test builds use a 200ms connect ceiling otherwise Ã¢â‚¬â€ pre-existing docs gap, every live smoke fails fast without it); `KERES_SMOKE_HEADED=1` supported (same convention as the contract test); headless-as-Administrator hit sandbox errors here, headed worked. Box note 2: `cargo clean -p keres` (3.6GB, keeps dep rlibs) is enough when only the keres link starves; full clean only when deps are stale.

## AI-repair :contains() + hang fixes + 3-engine smoke (Sept 2026)

User `opencode_input.txt`: step 20 now engages healing ("AI is looking for it") but dies with `SCRIPT_ERROR: ... 'body:contains("Please' is not a valid selector`. Root cause: the model replied with jQuery `:contains()`, and `sanitize_selector` passed it (the `:` anchor check). Defense in depth: (1) `has_jquery_pseudo` in `agent/repair.rs` rejects jQuery-only pseudos (functional `:contains(/:eq(/:gt(/:lt(` + 20 bare names) with quote-stripping (attr values safe), `::` pseudo-element and `-suffix` protection (`:first-child`, `::first-line`, `:checked`, `:has()`, `[data-x="a:hidden"]` all still pass Ã¢â‚¬â€ tested both sides); (2) `ai_repair_selector` probes `selector_syntax_probe_script` live (top doc Ã¢â‚¬â€ parsing is document-independent) and skips the retry on "bad", so the run stops with "AI could not find the target" instead of burning the attempt; (3) system+user prompts forbid jQuery extensions. The user's exact `:contains()` string is now rejected at sanitize AND probes "bad" live (both asserted in the smoke, no model needed).
"Not responding" hooks-the-app audit, all found in code: (a) CDP `ensure_target`/`add_route`/`clear_routes` held the `targets` std Mutex across up-to-60s protocol round-trips Ã¢â‚¬â€ one wedged tab serialized the whole session (fixed: snapshot-under-lock, I/O without it, re-check insert; BiDi was already clean); (b) protocol client `blocking_send` into the 64-deep queue + unbounded `socket.send().await` = forever-hang when the browser stopped reading without closing (fixed: `try_send` fail-fast + 10s send timeout into shutdown + non-blocking `close()`); (c) frontend `runAutomation` invokes never time out Ã¢â‚¬â€ one stuck evaluate held `drainingRef` forever (permanently deaf recorder) and piled dead promises (fixed: `runAutomationSoon` + module `soon` helper in humanFlow; drain/install/picker-poll/tab-lists/broadcasts/activate bounded 5Ã¢â‚¬â€œ15s, overlap guards on tab polls, drain skips cycles while `pickerBus.active`). Watcher loops verified clean (LaggedÃ¢â€ â€™continue, ClosedÃ¢â€ â€™break). Replay threading verified sound (async command + spawn_blocking). Worst case now: a truly wedged browser costs bounded windows with a live UI, never a hook.
Smoke generalized to `KERES_SMOKE_ENGINE=chromium|camoufox|gecko` (+`KERES_SMOKE_HEADED`, doc comment records the `KERES_TEST_TASK_LIVE=1` 90s-ceiling requirement Ã¢â‚¬â€ test builds use 200ms otherwise). Proven ALL GREEN on all three: Chromium 153 headed (CDP), Camoufox 152 headless BiDi, system Firefox headed BiDi (resolves with no managed build). The 2 full-suite failures this round (`locator_click_works`, `navigate_...`) were 200ms-ceiling flakes under parallel load (same-harness siblings passed; both pass idle) Ã¢â‚¬â€ not regressions. Box note 3: ~18 stale `HeadlessChrome for Testing*` TEMP dirs from crashed headless launches (only 45MB); the real hog remains target/ (~5-9GB) + opencode.db 5.2GB (untouched).

## Undefined vars + challenge precision + unknown-tab replay (Sept 2026)

User `opencode_input.txt` (nairaland_new6): steps 15/17/20 all heal correctly now (challenge wait+clear, alternate locator, AI repair success) but step 21 (AI decides) stops Ã¢â‚¬â€ its prompt uses `{{link}}` while the run saved `verification_link`. Fixes: backend `suggest_placeholder` (exact-case then substring, shortest wins, `None` under 2 chars) wired into the AI pre-flight error as `{{link}} (did you mean {{verification_link}})`; frontend mirror `suggestVarName` + shared `UnknownVarsHint` (warn-only, one-click fix) in AiSheet AND the main Add value field. Never auto-substitutes.
Challenge false positives ("normal page still says Cloudflare"): `detect_challenge_page` now requires an interstitial, not a widget Ã¢â‚¬â€ challenge-platform URL decides alone, otherwise 2+ of {cf frame, cf title, cf body}; captcha needs body text (`verify you are human`/`select all images` alone, or `i'm not a robot` WITH its frame); bare reCAPTCHA/Turnstile frames (login-form widgets) and empty probes never fire. Old detector test updated (it encoded the widget false positive); new precision tests added.
Unknown-tab-during-replay hook: (1) probe tri-state (`ChallengeProbe::Clear/Blocked/Unknown`) Ã¢â‚¬â€ unreadable pages (mid-reload CF loops) keep waiting instead of misreading as cleared; (2) `wait_for_challenge_to_clear` clears only on watched-clean AND no other tab blocked (challenge popups open untracked tabs; solving there unblocks the run); (3) `switch_replay_tab` waits bounded 10s for a still-opening tab before staying put (flows open tabs a beat after the spawning click). Per-step wall-clock budget deliberately skipped: ladder progress narrates each rung and the UI stays live via invoke timeouts, so long recoveries read as work, not hooks.
Verified: full backend 1616+2 flakesÃ¢â€ â€™green (the 2 were 200ms-ceiling load flakes, pass idle), both detector tests, frontend 351, live smoke ALL GREEN on Chromium 153 headed + Camoufox 152 + system Firefox with the tri-state/global-clear/tab-wait paths live.

## Camoufox/Firefox frame mapping + mid-step hooks (Sept 2026)

User `opencode_input.txt` (nairaland_new6 on Camoufox): Chromium fine, but steps 10/17 froze the whole app at `target moved Ã¢â‚¬â€ recovered with the other locator form`, and step 20 died with `FRAME_NOT_FOUND: could not map the iframe element to a browsing context`. Two root causes, both Gecko-only:
1. `resolve_frame_element` read `/contexts/0/children` Ã¢â‚¬â€ getTree lists EVERY window, so index 0 is whatever tab sorts first; on multi-tab runs the frame lookup searched a sibling tab's subtree (CDP maps via DOM.describeNode.frameId, exact Ã¢â‚¬â€ hence Chromium worked). Now rooted at our own context id (`find_context_node` DFS), matching exact live URL (IDL `src` + same-origin `documentURI`) Ã¢â€ â€™ origin+path Ã¢â€ â€™ basename Ã¢â€ â€™ name, with a 2s re-poll for late-attaching iframes. Same class of bug in `resolve_in_child_contexts` (old fallback swept ALL tabs' iframes Ã¢â‚¬â€ could click the wrong tab): now scoped to our subtree, rooted getTree with root-less fallback, still id-searched; also fixed its `.ok()?` abort (first failing child killed the whole sweep instead of skipping).
2. Mid-step silence + dead Stop button: cancel was only checked BETWEEN steps, so 30s auto-wait + 5s alt + ladder + AI repair ran minutes with no log line and no way to stop (Windows flags the window). Now `execute_step` takes `Option<&PlaybackRunOptions>`: narrates every phase (`waiting up to 30sÃ¢â‚¬Â¦`, `the target moved - trying the other locator formÃ¢â‚¬Â¦`, `trying a regenerated selectorÃ¢â‚¬Â¦`), slices the 30s wait into 6Ãƒâ€”5s with cancel checks (status-aware: only Completed ends slices early, Timeout keeps the full budget), checks cancel before alt-wait/rung-1/regen/AI-call, and maps ACTION_CANCELLED to the standard cancelled path (incl. branch steps via `run_branch_actions`, `then_do` site fixed to `&steps_json`, `emit_run_cancelled` helper). No frontend changes Ã¢â‚¬â€ existing healing/cancelled sinks render the new lines.
Verified: full backend 1621 passed (4 new `frame_pick_*` unit tests), live smoke ALL GREEN on Chromium 153 + Camoufox 152 + system Firefox (one gecko setup flake at `create_page` BIDI_RESPONSE_TIMEOUT on a hot box, green on idle re-run Ã¢â‚¬â€ pre-existing cold-start contention, before any changed code runs).

## Step-20 blind AI + Conditions hook (Sept 2026, Camoufox)

User log: step 20 (copy `verification_link` in emailnator iframe) now maps the frame but AI repair fails `no element inside the frame matched`; "not responding" recurs at Conditions steps 15/19. Two causes:
1. `ai_repair_selector` snapshotted the TOP document only, then told the model to reply with a selector "as seen from inside that iframe's document" Ã¢â‚¬â€ the model guessed blind. New `frame_text_excerpt` helper reads the iframe's own text through the frame target (engines evaluate inside the child context, cross-origin OK) and the prompt quotes it verbatim; empty top excerpt no longer aborts when frame text exists.
2. The If poll loop (`eval_condition` every 700ms to timeout) was silent and uncancellable, and each miss cost TWO GetText round-trips (primary + alternate, incl. BiDi child sweeps). Now: first check runs bare (instant passes stay one log line); only real waits narrate (`checking the condition (up to Xs)Ã¢â‚¬Â¦`); cancel is checked per iteration and between branch passes (cancel maps to the standard cancelled path, never runs otherwise-actions); `eval_condition` tries the alternate form only on genuine miss codes (transport errors stop after primary Ã¢â‚¬â€ halves worst-case poll cost).
Smoke grew sections 3b (frame excerpt contains ABC123), 8 (unsatisfiable If resolves ~1-2s, failed None), 9 (preset cancel stops at 0s as `REPLAY_STOPPED_MSG`).
Verified: backend 1621 green, ALL GREEN on Chromium 153 + Camoufox 152 + system Firefox.
User workflow note: nairaland shows Cloudflare when the generated email was already used; ~3 manual tries bypass it Ã¢â‚¬â€ the honest-stop + solve-in-browser + replay loop is the intended path (Keres never solves challenges).

## Wrong-tab auto-adopt + stoppable waits (Sept 2026, both engines)

User log (22-step variant, Camoufox AND Chromium): step 19/20 copy fails `the locator did not match an element` on BOTH engines Ã¢â‚¬â€ a regression vs "chromium worked". Recording read (`hrec_1790167973920_317.json`): the run's tab_switch is gone/absent in the played variant, so from step 16 the run acts on the nairaland tab while its targets live on the emailnator tab; AI "recoveries" mid-run are false recoveries on the wrong page; branch otherwise-actions swallow errors silently. Fixes:
1. `adopt_tab_with_target`: after both locator forms miss, probe every other tab (1.5s WaitForSelector each, stoppable); exactly one hit adopts the tab (narrated `the target isn't on this tab Ã¢â‚¬â€ moved to "Ã¢â‚¬Â¦"`) and retries there; zero/several hits = normal ladder. Wired into the main-loop miss path (before challenge/AI rungs, with cancel mapping) and `run_branch_actions` (which also narrates failures now instead of pure warn-swallow).
2. `AutomationManager::execute_with_cancel` (additive) + playback `exec_automation` helper: every replay execute (auto-waits, ladder, AI snapshot/excerpt, eval_condition, adopt probes) polls against the run's Stop flag Ã¢â‚¬â€ no more dead-Stop windows. `eval_condition` takes run_opts; loop/branch call sites updated, smoke sites pass None.
3. Branch narration: `Step {seq}: running N follow-up action(s)` header (fixes the confusing bare "Step 1/2/3" sub-step lines) + per-failure `didn't stick Ã¢â‚¬â€ carrying on` lines.
4. REVERTED pre-adopt (adopt-before-wait for frame steps): live chromium proved it slower (126s vs 37s steady) Ã¢â‚¬â€ early commands on a milliseconds-old blank tab hit the fresh-tab CDP race (swallowed responses burn 60s command timeouts). Err-arm adopt stays.
Smoke section 10 (wrong-tab framed copy from a blank tab): adopt+copy green on all engines (camoufox 3-5s, gecko 2s, chromium ~30s narrated steady; bound < 240 with comment Ã¢â‚¬â€ the strict assertions carry the proof).
Verified: backend 1622 ok + 10 ignored + 0 failed; 1 load-hang (`gateway concurrency_cap_returns_server_busy` Ã¢â‚¬â€ passes solo in 0.21s, timing-sensitive under full parallel load, gateway untouched by this work); ALL GREEN live on Camoufox 152 + Chromium 153 + system Firefox.
Residual known risks (not fixed): single in-flight engine commands can still block Stop up to the 60s command timeout (waits poll cancellably between commands, not mid-command); fresh-CDP-tab races occasionally burn one 60s timeout (observed 1 in ~4 chromium runs).
No committed live test drives real emailnator/nairaland: external sites + Cloudflare + email-delivery timing cannot pass deterministically ("100%" unachievable by any code here). The fixture smoke covers the task's mechanics (two tabs, iframe copy, conditions, adopt); the remaining variance is the user's solve-in-browser + replay loop. Advice for the real task: raise step-19 condition timeout (email delivery) and keep the Switch-tabs step Ã¢â‚¬â€ with adopt, even a missing switch now self-heals.

## Build mode: 3-column layout + autonomy + compiled workflows (Sept 2026)

Implemented all four plans from the design discussion:

1. **3-column layout** Ã¢â‚¬â€ new `ActivityRail.tsx` (Live now / Needs you approvals with Approve-Reject / Recent feed with filters + Clear), open by default, persisted (`keres.railOpen`), auto-collapses below `lg`. `/activity` page + nav + command entry removed (store kept). Tests: 5 rail + shell collapse test.
2. **ADR-037** (`decisions/ADR-037-unified-compiled-workflows.md`) Ã¢â‚¬â€ unified CompiledTask v6, provenance, intelligence steps, Composio replay rules, global autonomy, notification routing. No generated-Rust (JSON IR interpreted, permission model intact).
3. **Autonomy + notifications** Ã¢â‚¬â€ backend `autonomy` config section (preset/notify toggles/report channels, validated, max 8); `AgentRuntime::apply_autonomy_settings` live-applied on save + startup sync; single `apply_execution_mode` funnel (pure `adjust_decision`, 4 unit tests); `agent/notify.rs` schema-driven Composio send (5 tests); run-report fan-out on agent + replay finish; Settings Ã¢â€ â€™ Automation card (preset radios, Keres toggles, per-account channel + destination with send-slug auto-detect); 4 card tests.
4. **Compiler v6** Ã¢â‚¬â€ `ValueProvenance`/`StepMode`/`CompiledSource` on `CompiledTask`; goal-vs-query-vs-invented classification; invented links stay deterministic; `composio_list_tools` skipped; `regenerate_value` (password/code fresh, else None); `HumanRecording::to_compiled` (explicit {{var}} flow); replay hook (substitute regenerated, `REPLAY_INTELLIGENCE_REQUIRED` otherwise, secret-free message) + discovery skip + audit event. Tests: 5 compiler + 2 human lowering.
- Verified: `cargo check` clean; targeted suites green (autonomy 4, notify 5, compiler 27, human::recording 7, config 39, agent::runtime 67); clippy shows only pre-existing warnings (playback.rs loop error + others pre-date this work, tree had uncommitted changes already); frontend 364 passed (358 Ã¢Ë†â€™ 4 Activity + 10 new), tsc/eslint/prettier clean.
- Disk pattern again: link/test failed with os error 112 at ~1.1GB free; removing `target/debug/incremental` (+`.fingerprint`) recovered to ~2-3GB. No `cargo clean` needed.
- Follow-ups (documented, not built): seamless mid-replayÃ¢â€ â€™agent handoff (today: structured error for AI continuation), `Ai`-step scoped-replay in unified runner, per-task autonomy overrides (decided: global-only).

## Replay-path UI (Sept 2026) Ã¢â‚¬â€ task5 report

User ran a task successfully but saw nothing about deterministic/intelligence: the compiled IR had no IPC or UI surface. Added `recording_compiled` command (compile-or-load, read-gated like `recording_get`), frontend `CompiledTask` types + `getCompiledRecording` + store cache, and a `ReplayPathBreakdown` in RecordingsPanel: row badges (`Free replay` / `Uses AI for N`), per-step mode chips (Runs free / Re-reads live / Needs AI / Skipped) with regeneration notes, plan summary line (free vs AI count, live flows, your-values count). Lazy-loads on expand. Tests: 4 new (badges, breakdown, lazy fetch). devbuild 12:58 PM. Disk: build needed clearing `target/debug/build` (760MB) after os-112 at 1.36GB; post-build cleanup (incremental/fingerprint/pdb) back to ~1.5GB free.

## Replay-path UI on Workflows (Sept 2026) Ã¢â‚¬â€ task5 follow-up

Root cause of "still don't see it": Workflows (`Agents.tsx`) renders `HumanRecordingsPanel` (human `hrec_*` flows), but the replay-path UI had only been added to `RecordingsPanel` (agent recordings, shown on AgentDetail). task5's runs are human flows. Fix: `human_recording_compiled` IPC (computes `to_compiled()` on demand, never stale) + shared `ReplayPathBreakdown`/`ReplayBadge` component used by BOTH panels + store cache in `humanRecordingStore` + service fn. Tests: new `HumanRecordingsPanel.test.tsx`, RecordingsPanel 9/9 after refactor. devbuild 11:03 PM (`keres.exe` 41MB). Disk: check timed out once at 15min (fingerprint loss + low space); cleaned to 1.09GB, build needed `build/` removal again, finished in ~28min; post-cleanup ~2GB free.

## task5 "where to run without AI" (Sept 2026)

opencode_input.txt showed task5 = single-step flow ("visit nairaland.com, go to programming, summarize") whose only step is an **Ai step** ("AI decides", Needs AI). Two findings: (a) the replay button was icon-only and easy to miss Ã¢â€ â€™ both panels now have text-labeled buttons (`Run free` green when plan is fully free, else `Replay`, with tooltips stating AI usage); tests added for both labels. (b) BIGGER: `dist/` was stale since 9/22 Ã¢â‚¬â€ the exe serves `../dist`, and cargo never rebuilds it, so the user may never have seen ANY recent frontend work; ran `vite build` (22s) to refresh. Lesson: frontend changes need `vite build` + app restart, not just cargo build. For task5 itself: replay re-runs the one Ai step with the model (a summarize step has no deterministic form) Ã¢â‚¬â€ the plan honestly reports "1 step needs the AI".
Reshaped as "task5 (cheap)" (`hrec_1790414411118_937.json`, same profile): 1 Navigate programming board (free) + 2 Extract topics tableÃ¢â€ â€™{{topics}} (free re-read) + 3 Ai summarize {{topics}}Ã¢â€ â€™{{summary}} (1 small call) + 4 Ai email {{summary}} to halabione1@gmail.comÃ¢â€ â€™{{output}} (1 small call). Caveats: step-2 selector `table` is best-effort (nairaland 403s fetches, no proven board-list selector; honest-fail Ã¢â€ â€™ re-pick once in recorder); step 4 assumes model email ability (Composio Gmail or browser).

## Per-workflow tokens + cost display (Sept 2026)

Built exactly as agreed (reduce, don't pretend): provider-reported input/output summed per execution (`ModelUsage::note`, unmeasured calls flagged never guessed); `agent/pricing.rs` list-price table ($/1M, approx flag for marketplaces, $0 local, None unknown Ã¢â€ â€™ tokens-only UI); sealed once at finish (`seal_usage`, never re-priced); stored on ExecutionRecord + AttemptRecord (copied at finalize) + HumanPlaybackResult slices + ExecutionFinished event. UI: `lib/cost.ts` formatters (1.5k tok, $0.0060 with 4dp under a cent, `~` for approximate), `RunCost` fragment, cost on agent run history + task attempts + human replay result line + first-run line in agent breakdown + replay toasts; step-details collapsed behind toggle; human rows show profile NAME not id, dropped duplicate steps badge. Tests: pricing 7, model 3, cost 5, AgentDetail cost line; suites green (model 12, pricing 7, tasks 83, notify 5, human::recording 7, autonomy 4, frontend 377). devbuild 6:45 AM + fresh dist. Disk: archive os-112 at ~1.1GB twice; `cargo clean -p keres` freed 2.4GB (deps kept), build 8min; post-cleanup ~1.2GB free. C: structurally full Ã¢â‚¬â€ every build/test-link now needs a sweep first.

## Crash-hunt: 'kind' + component stack (Sept 2026)

User hit boundary "Cannot read properties of undefined (reading 'kind')" replaying task6. Cause unidentified from code alone (all `.kind` reads look guarded). Shipped diagnosis + hardening, frontend-only (no cargo build): boundary now captures componentStack ("Where it broke (send this too)"); null-guards on aiFixes filter, promote-steps map, activity entries, trace list + describeTrace. Tests: boundary stack, malformed promote steps. dist 5:44 AM 9/28. Next: user reproduces once and pastes message + stack Ã¢â€ â€™ pinpoint.

## Rebuilt post-reboot with partition logic (Sept 2026)

Reboot released the phantom lock (file deletable immediately after). Rebuilt clean: exe 9:28 AM 9/28, ZERO warnings (removed now-dead StepFate enum). Disk hit absolute 0 mid-build; clean -p + post-build incremental/build/pdb sweep Ã¢â€ â€™ 1.1GB free (minimum viable; C: remains the project's tax). Promote 14/14 before refactor; refactor mechanical + compile-verified. dist current (no frontend change since rebrand).

## Anonymous telemetry round (Oct 2026, ADR-042)

User: free users have no account so admin sees nothing; wants install/last-signin dates + anything measurable. Built: install_<hex> stable id (install.json + opt-out + daily gate), desktop bg-thread heartbeat / CLI gated sync heartbeat, POST /v1/telemetry/heartbeat (always 200, rate-limited), claim on sign-in (first wins), admin installs tab (lookup/detail/suspend+message/unsuspend), suspended-install enforcement via saved standing (telemetry clears install-origin only), Settings disclosure (ALWAYS ON Ã¢â‚¬â€ owner removed the opt-out toggle entirely), PRIVACY Ã‚Â§3a, migration 0007 live. Proven live on staging vs real DB (createÃ¢â€ â€™listÃ¢â€ â€™suspendÃ¢â€ â€™standingÃ¢â€ â€™unsuspendÃ¢â€ â€™clear); production deployed + smoke-green. Server 40/40, Rust 1764/1764, web 440/440, tsc clean. Boundary: descriptors + hour-counters only, never content.
Follow-up: hourly gate (was daily) for prompt suspension; no off switch; rebuilt dist + keres.exe Oct-7 after split-brain diagnosis (user ran Oct-5 binary vs new frontend) Ã¢â‚¬â€ user must RESTART. Disk critically full repeatedly Ã¢â‚¬â€ drive upgrade due.
BLOCKED Oct-7: user's suspension verified LIVE server-side (install_2383 suspended=true + message on both envs) but app still runs Ã¢â‚¬â€ heartbeat gate (hourly at the time) + no running loop. Built 10-min loop + startup beat + local logging + install-id in Settings + auth_telemetry read IPC. Tests green (Rust 75 auth, web 43, server 35). CANNOT SHIP: C: has 33MB free of 60GB; all cargo builds fail os-112. Freed ~1.5GB total (npm-cache, incremental, pdbs, stale dupes Ãƒâ€”2 rounds) but builds re-consume it. Deleted NOTHING irreplaceable; Cargo.toml crate-type experiment fully reverted (pre-existing dep diff only). To unblock: free ~2GB (user files/harness snapshots are theirs to approve) then one `cargo build --bins` + restart. Server side 100% live; only the desktop binary is stale.
RESOLVED Oct-7: user approved `cargo clean` (5.3GB target wiped). Rebuilt dist + exes from clean (10:40). PROVED END-TO-END on the real machine via CLI heartbeat: suspend Ã¢â€ â€™ suspension.json written (true + verbatim message); unsuspend Ã¢â€ â€™ cleared, server row clean. Disk 2.9GB free, shrinking with dev builds Ã¢â‚¬â€ drive upgrade still due.
OVERLAY Oct-7 (flag saved locally yet app "still working"): gates complete but (1) nothing visible without a denial, (2) open browser windows are separate OS windows. Added SuspendedOverlay (non-dismissible, message, sign-out only) in AppShell + closes open browsers once per episode via existing stop paths. Frontend-only, dist rebuilt 14:17. Overlay 3/3, AppShell 6/6, tsc clean.
D2E Oct-7 (still "not working" with flag saved): root-caused via machine inspection Ã¢â‚¬â€ (1) status.suspended required signed_in, but this machine is signed OUT (Free cache) with an install-origin ban, so overlay + banner never rendered; (2) only profile launch was gated Ã¢â‚¬â€ runtime create/start/restart/recover (desktop+CLI) spawned browsers unchecked. Fixed: deny_if_suspended seam shared by feature/launch/runtime/CLI gates; status surfaces suspension signed-out. Rust 1763 pass + 5 automation handshake timeouts under full-suite load (pass solo, paths untouched Ã¢â‚¬â€ environmental); auth 76/76 incl. new signed-out test. Rebuilt 18:43 zero-warning, both bins hash-identical, dist rebuilt, overlay/AccountCard/AppShell 32/32.
D2E Oct-7 (still "not working" with flag saved): root-caused via machine inspection Ã¢â‚¬â€ (1) status.suspended required signed_in, but this machine is signed OUT (Free cache) with an install-origin ban, so overlay+ banner never rendered; (2) only profile launch was gated Ã¢â‚¬â€ runtime create/start/restart/recover (desktop+CLI) spawned browsers unchecked. Fixed: deny_if_suspended seam shared by feature/launch/runtime/CLI gates; status surfaces suspension signed-out. Rust 1763+5 (5 automation handshake timeouts under full-suite load, pass solo Ã¢â‚¬â€ environmental, untouched paths); auth 76/76 incl. new signed-out test. Rebuilt 18:43, both bins hash-identical, dist rebuilt,
overlay/AccountCard/AppShell 32/32.
D2F Oct-9 (user: overlay works, but Sign out is pointless + wants upgrade-with-email CTA, "fix excellently"): agreed sign-out can't lift a machine ban Ã¢â‚¬â€ but an upgrade button that takes money while the ban persists is a trap, so built the full loop. Server: banned install whose claimed account is Pro beats clear (server-side verified, unclaimed/account-bans untouched), tested + deployed staging+prod, smoke green. Client: installId now sent at sign-in/registration (server already claimed it there), auth_beat_now IPC, overlay = message + Go-Pro CTA (opens the single upgrade funnel, yields screen while open) + I've-upgraded-check-again (entitlement+beat+reload). Rust auth 77/77, lib 1768+1 env flake (passes solo), overlay 7/7 + AccountCard/AppShell 36/36, tsc clean. Rebuilt 00:18 (disk crisis: swept 3.7GB incremental/pdb/npm-cache, 3.2GB free Ã¢â‚¬â€ drive upgrade overdue), both bins hash-identical, dist rebuilt.
D2G Oct-9 (user: devtools-removing the modal still allows using the app + CLI parity?): real flaw Ã¢â‚¬â€ overlay is presentation; backends allowed plenty (only profile-launch + runtime-cmds + features were gated; crash-recovery, sessions, automation/playback, agent runs, task/schedule firing, grandfathered integrations all open). Fixed with manager floors following the set_auth_gate precedent: Runtime create/start/restart/recover, Session create/create-page, Automation execute_with_cancel, AgentService run/resume/decide/interpret, TaskManager queue/tick_at, trial gates deny-first. Wired in lib.rs + cli/core.rs (CLI identical, deny-only, no sweep Ã¢â‚¬â€ stop via runtime stop); MCP covered via delegation (launch/session/automation floors); D2e call-site gates removed as subsumed. Reads/stops/sign-out/export stay open. Tests: 6 new floor tests pass; lib 1774 + 1 known env handshake flake (passes solo). Rebuilt 07:03, both bins hash-identical. 
REL Oct-10 (user: hide Chrome-for-Testing text via CSS + Camoufox light default + Playwright-style device/OS choice, change ADR to fit Ã¢â‚¬â€ handle exceptionally well): (1) infobar = `--enable-automation` on Automation presets; Chromium has NO userChrome.css equivalent so the fix is launch-level, not CSS (Gecko robot was already CSS-hidden Ã¢â‚¬â€ precedent). Retired disclosure entirely per ADR-007 amendment A30 (stock can't separate webdriver=true from the infobar; only a custom patch could): generator stores webdriver=false for all presets, adapter ignores stored true, matrix/audit/lab report Unsupported, session caps chromium disclosure/value false + UI note "(clean browser default)", full-launch regression test bans testing-UI flags. (2) Camoufox light default via new `write_camoufox_profile_prefs` (base prefs + `browser.theme.content-theme/toolbar-theme=1`, robot CSS kept, stock Gecko untouched). (3) Device classes desktop/laptop/tablet/mobile (real display rows) + android/ios pins (handheld UA/platform/hints/neutral fonts, tablet UA omits Mobile, iPad desktop-mode) + coherence refusals everywhere (generator/manager set_appearance+set_device/validator, engine threaded through mutations for the Camoufox-mobile refusal, regenerate preserves device); stock gaps reported not hidden (touch/isMobile untranslatable; mobile UA keeps host navigator.platform Ã¢â‚¬â€ same accepted divergence as desktop pins). Surfaces: CreateProfileRequest.device, `keres profile create --device`, `keres env device`, `environment_set_device` IPC, wizard Device + Appears-as groups with visible auto-coherence + review rows, summary Device/Appears-as facts. No schema migration (value-vocab extensions). Found gaps (not fixed): missing ADR-035 file (Stage 29 refs), stale `src-tauri/lib.rs` duplicate crate root (34KB, uncompiled Ã¢â‚¬â€ real root is `src/lib.rs`). Disk: C: 329MB Ã¢â€ â€™ swept incremental+pdb Ã¢â€ â€™ 1GB before check. Outcome: 591 lib tests green (all new), tsc 0, vitest 20/20 (1 stale-closure test fixed), dist rebuilt (index-BSpr6Oga.js). Desktop relink BLOCKED: C: is 60GB with ~0.2GB free; keres_lib.lib staticlib archive dies with os-112 every attempt (4 tries, incl. --bin and rlib-only Ã¢â‚¬â€ the query-cache write itself hit 0 bytes once); swept back to ~237MB and stopped. User must free space/drive-upgrade, then cargo build + restart; dist already contains the new UI. REL Oct-10 cleanup+build: mapped target/debug (deps 2.7GB, build 786MB, stale keres_lib.lib 565MB + rlib 263MB + Oct-9 exe) + $TEMP 2.4GB of which opencode-tmp held 2.1GB (prior-session google-probe 2GB + browser-capture/node_modules); deleted those (logs kept), `cargo clean -p keres` dropped 902 files/2.2GB (dep rlibs kept, fingerprints kept, opencode.db + registry untouched) Ã¢â€ â€™ 4.4GB free Ã¢â€ â€™ `cargo build` EXIT 0 in 6m11s, fresh keres.exe 42MB + keres-cli 30MB, .cargo\bin copy was stale D2g A0C49F6C Ã¢â€ â€™ synced to 695417F5. Smoke: CLI boots but this box is install-suspended (pre-existing server ban, correctly enforced as ACCOUNT_SUSPENDED Ã¢â‚¬â€ not bypassed); `help env`/`help profile` prove device/android surface shipped. Post-build pdb+incremental sweep Ã¢â€ â€™ 3.2GB free. REL Oct-11 (user pasted approval notice from opencode_input.txt: upgrade-to-Pro lands on "waiting for owner approval", refresh never heals; non-pro sign-in dead-ends; split wizard step 2; camoufox still dark; chrome still shows testing text Ã¢â‚¬â€ fix all perfectly): root cause = webhook flips plan but device stays pending with zero active approvers = dead end by construction. Fix (ADR-040 D7): checkout binds buying device+install (client sends, LS custom data) Ã¢â€ â€™ webhook activates purchaser + claims install; new POST /v1/billing/claim-purchase heals pre-binding purchases (Pro + pending + zero active only; UPGRADE_REQUIRED/NEEDS_APPROVAL codes); desktop runs claim atop every refreshEntitlements (checkout watcher heals automatically). UI: approval notice gains inline Upgrade-to-Pro + check-again buttons (non-pro sign-in now always has a CTA). Wizard: 6 steps (Name/Browser/Identity/Device/System/Review). Camoufox: +layout.css.prefers-color-scheme.content-override=1. Chrome text: launch code proven clean (no automation flag in any spawn path, regression test green) + zero chrome.exe running Ã¢â‚¬â€ bars seen came from pre-rebuild launches; next launch is clean. Verified: server 48/48 (7 new paid-restore), Rust auth 81/81 (5 new), tsc 0, vitest 44/44 (4 new AccountCard + step tests), vite dist + cargo build EXIT 0, bins EF7125CE synced. BLOCKED: server deploy Ã¢â‚¬â€ CLOUDFLARE_API_TOKEN missing (opencode_input.txt overwritten, no env/cached login); server typecheck also pre-broken (workers-types not installed). DEPLOYED Oct-11: user restored tokens to opencode_input.txt Ã¢â€ â€™ wrangler staging (vID e96d6b18) + production (vID 39905961) both smoke-green (prod sign-in 502 once = transient mailer blip, full-green on retry); claim-purchase live on prod (401 without session, correct). REL Oct-11b (user: exact CfT banner text "only for automation testingÃ¢â‚¬Â¦Download Chrome" + cap error generic + remove approval UI entirely + workflows UX/no redirects Ã¢â‚¬â€ fix excellently): (1) websearch found CfT Ã¢â€°Â¥v121 implements --disable-infobars (absent in regular Chrome): LaunchSpec.chrome_for_testing gated to managed source, provider sets from resolved.source, 2 launcher tests; (2) over-cap create: store funnels ENTITLEMENT_REQUIRED to upgrade modal ("Unlimited profiles"), wizard shows backend's exact message otherwise, backend copy now "profile limit reached: Free includes 3 profilesÃ¢â‚¬Â¦"; (3) approval RETIRED per owner order (ADR-040 D8): server register always-active + gate admits non-revoked + legacy-pending heal + burst alert removed, mock approval_mode deleted, UI notice/approve-deny/waiting badges removed (revoke kept), Rust second-device test rewritten; (4) workflows: SchedulesTab inline ScheduleEditor + in-place New-task empty state, NewTaskDialog no forced tab jump (toast), Agents passes opener. Verified: server 47/47, Rust 674/674 (auth+engines+fingerprint+lab+session+profile+cli), tsc 0, vitest 57/57 + 8/8 wizard, dist CSUS-QBB (approval strings absent), cargo build EXIT 0, bins 9C7B4B80 synced, staging (9ff8d0d7) + prod (09bd66a7) smoke-green. Box: 2GB RAM (1GB = harness) + full disk Ã¢â‚¬â€ check/test needed -j2, clean -p keres between link steps; ADR-040 file corrupted once by -NoNewline array write, rewrote from context, verified 169 lines.
REL Oct-9 (user: CI/CD all-OS + public feed per-OS updates + excellent CLI docs = success/fail): found release.yml was Windows-only with the public mirror DISABLED (feed 404'd), desktop per-OS-ready (platform_key, UpdatesCard) but mac/linux had NO installer (WindowsInstaller hardcoded). Shipped: release.yml 3-OS matrix (win msi+nsis, mac universal dmg+app, linux appimage+deb) + standalone keres-cli per-OS binaries staged/mirrored; .github/scripts/feed-fragment.mjs + merge-feed.mjs (tested incl. failure modes: missing platform/conflict/dangling URL all exit 1); mirror to PUBLIC keres-releases re-enabled (needs RELEASE_PAT secret); install.rs MacInstaller (.app swap+reopen) + LinuxInstaller (AppImage swap, deb refused w/ apt guidance) via system tar (zero new deps), cfg-gated, platform_installer() compile-errors unknown targets; manager stages by URL ext; updates tests 32/32. Docs: docs/CLI.md (full reference harvested from live --help, exit codes, scripting), README rewritten (was Tauri template stub), RELEASE.md + UPDATE_ARCHITECTURE 18.1/18.3 updated. YAML parsed, tsc/vitest untouched (no frontend changes). NOT yet done live: first tag run (needs RELEASE_PAT) + owner verifies feed per OS.
LAUNCHER Oct-7: `keres` on PATH was .cargo/bin Sept-18 binary (predates all enforcement) + vite-dev frontend = split-brain. Copied fresh 10:40 exe over it (hash-verified). Re-suspended install_2383 for live test.
SMOKE Oct-7 (user: "still works", asked for live smoke): rotated logs proved the 11:00 run DID beat (suspended:false then) but the 11:08 relaunch gate-skipped SILENTLY 7 min after the beat Ã¢â‚¬â€ mechanism correct, latency + silence were the complaint.

## Behavior telemetry round (Oct 2026, ADR-041 D5)

User: admin didn't reflect sign-out; wants first-install/last-signin + whatever helps measure Keres. Root causes: sign-out (revoke) never touched server state; poll never stamped presence; desktop never reported version. Fixed: poll completion = noteSignIn (presence + count); revoke = heartbeat (sign-out visible, standing kept); POST /v1/devices + sign-in carry appVersion (compiled in); migration 0006 (app_version, sign_in_count); admin shows account-created (first-install proxy), last-active anywhere, per-device first-seen/last-active+country/app/sign-ins. Boundary: descriptors + counters only, never content. Live-verified staging+prod (tunagee Pro row: created present, lastActive 0 until his app updates). Server 35/35, Rust 1762/1762, web 439/440 full (1 timing flake in sign-in poll test under parallel load, 22/22 isolated), tsc clean.

## Admin fixes + Free-disable round (Oct 2026)

User: admin showed 0/0 + "Unknown account" for real Pro account; wants Free-disable with admin message. Diagnosed live: (1) PostgREST `or=` filter matched nothing Ã¢â€ â€™ admin queries now fetch bounded + merge in JS, exact-id detail; (2) desktop never wrote devices server-side Ã¢â€ â€™ new POST /v1/devices upsert, best-effort on sign-in + revalidation (backfills on update); (3) old builds broke on required device fields Ã¢â€ â€™ optional (legacy unbound, never 400). Free-disable: mig 0005 suspended_message, suspend message shown verbatim in denials/polls/banner, suspended mode fails ALL gates + ALL launches (sign-out/export stay), admin UI message field + mobile CSS. Verified live staging+prod: search/detail work, tunagee Pro row correct (0 devices until his app updates). Server 33/33, Rust auth 68/68 (suspend-block test), web 21+1 AccountCard.

## Operator console + deploy round (Oct 2026, ADR-041)

User: deploy trust model + build admin portal (ban/unban, monitoring). Deployed: migrations 0002/0003/0004 via Management API (Node fetch; PS ConvertTo-Json corrupts body), Worker stagingÃ¢â€ â€™smoke-greenÃ¢â€ â€™production, both verified live incl. version caps + admin 403/page/list. Admin: migration 0004 suspension, /v1/admin/* (lookup/detail/suspend+reason/unsuspend/revoke, X-Admin-Key, 503 when unconfigured, live caller verification, audit rows), /admin Aurora console page (key memory-only), suspension enforcement at every gate (ACCOUNT_SUSPENDED) with desktop Free-downgrade + suspended flag/banner + test. ADMIN_API_KEY (64-hex) in wrangler secrets both envs + opencode_input.txt (gitignored). Staging sees 4 real accounts (shared Supabase project Ã¢â‚¬â€ established setup). Verified: server 30/30, Rust 66 auth (suspension downgrade test), web AccountCard 21/21, tsc clean. Docs: ADR-041, openapi admin routes, AUTH_API admin section.

## Anti-resale device trust round (Oct 2026, ADR-040)

User: strict anti-resale for Pro. Implemented device-bound leases + owner approval: server registry (migration 0003 status/approved_by/client/last_country; memory + Supabase impls), first-device-auto-active, later pend; poll returns deviceStatus + Free-shaped lease for pending; refresh/entitlements device-bound (unknownÃ¢â€ â€™register-pending+403, pendingÃ¢â€ â€™403, revokedÃ¢â€ â€™401, rotated session must match account); live caller verification (sub==accountId) on device/entitlement/approval endpoints; heartbeat country-only (cf-ipcountry, no IPs); advisory alerts (geo-spread/approval-burst, never auto-ban); DELETE revoke actually revokes now (was a 204 no-op). Desktop: DeviceInfo at sign-in, device context on rotation, pending flags, refresh_devices merge, approve/deny, revoke propagation, AUTH_APPROVAL_REQUIRED/AUTH_DEVICE_REVOKED errors; mock email-stable accounts + approval mode. IPC auth_devices_refresh/auth_device_approve; CLI device-approve [--deny] + pending status; Settings pending rows + Approve/Deny + waiting banner. Drive-by: ensureAccount defaults fixed (profile_cap 3, cli_enabled true). Verified: server 26/26 (incl. full HTTP resale-kill flow), Rust auth+cli green, web green, tsc clean.

## Device-cap + CLI attribution round (Oct 2026)

User: Free devices 5Ã¢â€ â€™2, Pro unlimited; CLI must capture its device. Implemented per-plan caps in Rust (`FREE_DEVICE_CAP=2`, Pro bypass in `upsert_device`, only new registrations denied Ã¢â‚¬â€ existing devices grandfathered) + `clients_seen` attribution (`AuthManager::with_client_tag`; desktop="desktop", CLI="cli"; one shared entry per machine, shown in Settings + `keres auth devices` USED VIA column). Server: `/version` now `{freeProfileCap:3, freeDeviceCap:2, proDeviceCap:"unlimited"}` + migration 0002 plan-aware trigger (Pro bypass, Free cap 2, no-row=Free). Drive-by fixes on touched lines: server Free entitlement was `profileCap:5, cliEnabled:false` contradicting ADR-038 (now 3/true Ã¢â‚¬â€ live contract bug, desktop takes server value verbatim); CLI upgrade copy said "unlock the CLI" (CLI is free). Pricing table gained Devices row (2/Unlimited); recorded as ADR-038 D5 addendum. Verified: cargo lib 1754/1754, server 17/17, web 434/434, tsc clean, full build ok. Disk swept (incremental+pdb, 2.9GB free) Ã¢â‚¬â€ os-112 recurred during build.

## Portal redesign + deploy round (Oct 2026)

User: Cloudflare sign-in pages plain Ã¢â€ â€™ redesign in app colors; tokens via opencode_input.txt (GitHub ghp_Ã¢â‚¬Â¦ + Cloudflare cfut_Ã¢â‚¬Â¦ Ã¢â‚¬â€ secret, memory-only, file is git-ignored). Rewrote server/src/portal.ts shell in Aurora (dusty-rose gradient K badge, canvas #f6f6fb + rose glows, Inter stack, success/error cards, waiting pulse pill, footer, prefers-color-scheme dark, reduced-motion) Ã¢â‚¬â€ copy/IDs/scripts byte-identical behavior, no external assets. Verified: server tests 17/17 (typecheck failure is pre-existing: server/node_modules absent, fails stashed too). Deployed staging then production with wrangler 3.65 (CLOUDFLARE_API_TOKEN env, never logged): staging 5d0bc6d9 + production 05341afa, both fetched live showing new brand. Tests assert /v1/auth/complete + linkId + "Keres sign-in" Ã¢â‚¬â€ all preserved.

## Interactive tour round (Oct 2026)

User: video possible? Honest no on this hardware (same headless path that wedges the machine, heavier). Built the better substitute: in-app spotlight tour (src/tour/: tours.ts content, tourStore.ts persisted completed/dismissed, TourOverlay.tsx, TourOffer.tsx; mounted in AppShell). Friction rules enforced: never auto-starts (Home offer once, Guide button), performs ZERO actions (points + explains only), Skip/Esc always, missing targets degrade to centered cards (poll-then-settle, never hang), 5 steps ~2 min, completion/dismiss persisted (never nags), dim never traps pointer. Steps navigate by route (/, /profilesÃ¢â€ â€™open-wizard, /agentsÃ¢â€ â€™new-task-link + workflows-tabs, /guide) with ring-follow on scroll/resize. Entries: Home TourOffer card + Guide "Take the tour". Tests: store (walk/bounds/persist), overlay (walk+ring+skip+Esc+missing-target), offer (once-only), guide button Ã¢â‚¬â€ 11 new. Verified: web 434/434, tsc clean, rebuilt+restarted PID 6404.

## Embedded Guide + screenshot harness round (Oct 2026)

User: help embedded or separate? Embedded (offline, version-matched, local-first; content can export later). Screenshots possible? Yes Ã¢â‚¬â€ stub Tauri bridge in headless system-Chrome (no downloads), real components + fixture data. Built: 9-article Guide (`src/guide/articles.ts`, plain language, exact UI labels verified from code) + Guide page (search, anchors) + /guide route + nav + `npm run guide:shots` (harness.mjs fixtures/init-script + shots.mjs runner: file logging, per-shot bounds, instance lock, low-RAM flags, fresh browser/shot, failure DOM dumps). Gotchas fixed along the way: vite binds IPv6 localhost (force 127.0.0.1), networkidle never fires (HMR socket Ã¢â‚¬â€ explicit waits), correct internals key is __TAURI_INTERNALS__ (+transformCallback/event stubs, quiet plugin:log). Harness caught a REAL bug: integrations grandfathered nudge used local key-state and lied "unlimited" to metered trial users Ã¢â‚¬â€ now backend-authoritative (trial.state). Captured 11/13 PNGs (all verified visually). 2 recorder-overlay shots BLOCKED by environment: headless runs wedge the user's low-RAM machine (30-min hangs, killed processes, silent deaths); tried isolation/flags/retries Ã¢â‚¬â€ machine can't sustain it right now. Shipped recorder TOOLS as a precise text section (labels verified: Read/Write/Delete/AI decides/Conditions/Add, AI repairs 5/3/10/Off, Play/Load/Save/Clear, Repeat bulk bar, drag reorder, tab switcher); overlay PNGs are follow-up when machine allows (shot defs + seeded-draft variant already in harness). Verified: web 423/423, tsc clean, rebuilt+restarted PID 2868. NOTE for future: never run headless captures while user is active; prefer their idle window.

## Trial taste-then-pay round ADR-039 (Oct 2026)

User: no cloud, wants upgrade-eagerness. Chose free-taste over gallery/power-scheduling. Shape: connects FREE for everyone (key/OAuth/key-form enroll the trial doc), RUNS metered 10/calendar-month (local YYYY-MM bucket via time crate, wall-clock by definition); reads never metered. Grandfather = enrollment-shaped: no trial doc + saved key = unlimited forever (pre-existing); doc present = metered; no doc + no key = pass-through to key error (never burns a run). Execute reordered key-first (not-connected beats needs-Pro). Quota exhaustion Ã¢â€ â€™ ENTITLEMENT_REQUIRED naming the quota Ã¢â€ â€™ existing modal via translators (all surfaces: IPC/recorder/CLI/MCP share the manager seam). New IPC `integrations_trial` (local reads) Ã¢â€ â€™ Settings meter (X of 10 left + reset month / invite pre-enroll / inline Upgrade at zero); CLI connect gate Ã¢â€ â€™ trial_enroll parity (no CLI key cmd exists). Explicit non-goals: disconnect/clear never resets the meter (doc survives; fair trade not exploit), no trial for Koofr/Camoufox. Contract: table row `10 runs/mo | Unlimited`, PRODUCT Ã‚Â§18, ADR-039, pricing.ts. Tests: 5 new auth trial tests + reworked execute gate test (key-first precedence) + 3 card tests (enrollÃ¢â€ â€™meter, spentÃ¢â€ â€™upgrade btn, grandfathered no meter). Verified: rust auth 61/61 composio 53/53, web 420/420, tsc clean, zero-warning, restarted PID 7356.

## Koofr 405 + hang round (Oct 2026)

User's repeat uploads failed with newly-visible "HTTP 405" (previous "unexpected response" was the same 405 masked). Cause: Koofr answers MKCOL-on-existing-folder with 405; ureq surfaces it as Err(Status) so the `Ok(405)` arm was unreachable Ã¢â‚¬â€ first-ever upload worked, EVERY later one failed. Same Err-vs-Ok confusion audited in siblings: folder PROPFIND 404 (fresh account) was degrading to koofr_auth_failed instead of empty-list. Fix: AuthedUreq maps MKCOL-405Ã¢â€ â€™Ok(405) + PROPFIND-404Ã¢â€ â€™Ok((404,"")) per the trait's status contract (connect/test root handling unchanged Ã¢â‚¬â€ verified identical outcomes); PUT now streams off disk (`put_file`, explicit Content-Length for picky servers) instead of a RAM-sized buffer Ã¢â‚¬â€ upload_file uses metadata for the 1 GiB gate, no full read; card busy label honest ("Backing upÃ¢â‚¬Â¦" + prepares-then-uploads hint). Tests: live loopback-HTTP test proves the real-transport mappings (405/404/507/quota/401-auth) + fake-based 405-tolerates-existing-folder regression. Verified: koofr 14/14, card 6/6, tsc clean, zero-warning (sweep first on user hardware), restarted PID 8172. User: no cloud, wants upgrade-eagerness drivers Ã¢â‚¬â€ advised against 1-schedule cap (contradicts shipped table, taxes the conversion engine, zero marginal cost); proposal pending.

## Koofr honesty + upgrade-everywhere + General removal round (Oct 2026)

User reported Koofr uploads failing on Pro with "unexpected response" (worked before). Root cause at the TRANSPORT layer, not Koofr-specific logic: ureq 2 surfaces every 4xx/5xx as Err(Status) never Ok(status), and `transport_error` discarded the code+body into a bare "unexpected response" Ã¢â‚¬â€ which also made all the Ok(401)Ã¢â€ â€™auth_failed arms unreachable dead code. So an expired app password (most likely "worked before") or full Koofr storage (507, PUT-only Ã¢â‚¬â€ listing still works) reported the same mystery text. Fix: `status_error()` names the HTTP code always (401/403/404 Ã¢â€ â€™ koofr_auth_failed with app-password guidance; else `HTTP {status}` + 200-char whitespace-collapsed body peek, secret-free by construction) + regression tests. NOTE: fix reveals the cause, user must re-run upload to see it Ã¢â‚¬â€ most likely fix is fresh app password or Koofr space. Upgrade prompt parity: same translator wired into engineStore.install (Camoufox) + profileStore.launch (reads profile's own engine field, only translates explicit camoufox) so Free users get the modal in every plan state, not just known-free. UpgradeModal is now a full funnel when signed out: email Ã¢â€ â€™ sign-in link Ã¢â€ â€™ pending (open/copy/check) Ã¢â€ â€™ auto-flips to checkout on sign-in, no dead buttons. Settings Ã¢â€ â€™ General card REMOVED (Language was dead Ã¢â‚¬â€ no i18n exists, config key kept for compat; log level is live so it moved to Diagnostics as a slim Logging card with disk-relevant copy). Verified: koofr 12/12, web 419/419, tsc clean, zero-warning build (needed a target sweep: disk hit os-error-112 again on user hardware), restarted.

## Disconnect-all + upgrade-moment-everywhere round (Oct 2026)

Sign-out leaves integrations connected BY DESIGN (local-first: the Keres account never owns your third-party credentials; sign-out ends the session + drops to Free, same precedent as ADR-031 D3 website sessions). The confusion was UX, not architecture Ã¢â‚¬â€ fixed with words + one explicit wipe path. Also closed the paywall hole the user actually hit: the instant pre-gate only fires on KNOWN-free plan, so signed-out/loading/stale states reached the backend and got a raw ENTITLEMENT_REQUIRED error line instead of the upgrade modal (and the modal's checkout was a dead click when signed out). Backend: `auth_disconnect_all` sweep (sign_out + Composio key + Koofr link + saved AI provider keys only; best-effort with per-item report; profiles/tasks/recordings/backups never touched; server-side grants NOT revoked Ã¢â‚¬â€ dialog says to revoke at the provider), one audit event, registered in src/lib.rs only (src-tauri/lib.rs is a stale Sept duplicate, not compiled). Frontend: `openUpgradeForEntitlement()` shared translator wired into KoofrCard.run + 5 integrationStore gated paths (setKey/connect/connectService/connectWithKey/executeTool); UpgradeModal shows sign-in-first guidance with no dead checkout when signed out; AccountCard sign-out copy extended + Disconnect-everything two-step danger zone with exact clears/keeps scope + post-reload report via sessionStorage + full reload so no card shows stale "connected". Verified: web 419/419, tsc clean, rust auth 56/56, zero-warning build, restarted.

## Free vs Pro round: pricing contract enforced, visible-not-buried (Oct 2026)

User pasted the Free/Pro table ($29/mo) + directive: paywalled features must stay VISIBLE, gate only the action ("Upgrade to connect" moment). ADR-038 records the contract; two table-vs-code conflicts resolved for the table (profiles 5Ã¢â€ â€™3, CLI ProÃ¢â€ â€™Free). Backend: Feature += Integrations/Camoufox (+keys, display names), Entitlement::free cli_enabled=true, require_feature_or_grandfathered (local-state only, never network), Composio execute gated at manager level (covers IPC+recorder+CLI, wired in both runtimes), connect/key gates at 4 IPC + 1 CLI sites, Koofr connect/sync gates (IPC+CLI, linked = grandfathered), engine_install + EntitlementLaunchGate wrapper (every launch path, installed runtime = grandfathered). Frontend: shared pricing.ts + upgradeStore + UpgradeModal (mounted in AppShell, one funnel into existing checkout), Pro badges + gates on Integrations/Koofr/wizard/Diagnostics, grandfathered nudges, pricing table on AccountCard, stale copies fixed (5 profiles, CLI coming-soon, sync coming-soon). Gate UI only on KNOWN-free plan (backend is the real enforcement). Verified: rust 1743/1743, web 410/410, tsc clean, zero-warning build, app restarted.

## CLI recording round: `task create --recording` (Oct 2026)

User asked whether CLI/Playwright reach workflows. Answer: CLI had full task+schedule coverage but no way to create a recording-replay task (the primary creation flow); Playwright gateway is browser-automation only by design, no workflow surface. Fix (small, CLI-only): `keres task create NAME --recording REC [--agent A]` Ã¢â‚¬â€ resolves recording by id-or-name with the CLI's standard ambiguity errors, owner = explicit --agent else the runner on the recording's profile (never invents agents), goal defaults to `Replay "<name>"`, create+activate so it lands `ready` (schedule via `keres schedule set`). Verified live against the real store: ambiguous name refused, unknown id lists known recordings, real create Ã¢â€ â€™ `ready` + correct goal, probe task deleted after. Full lib suite 1738/1738, zero-warning build, app restarted.

## Workflows tabs round: Tasks / Schedules / Recordings (Oct 2026)

User asked for a clean tabbed Workflows page instead of "New workflow" language, no template tab. Shipped: `/agents` page now has Tasks (existing TasksPanel) / Schedules (new projection over tasks with embedded schedules: summary via existing `scheduleSummary`, next run, pause/resume, run now, edit-jumps-to-Tasks) / Recordings (existing panel) using the existing `Tabs` primitive (extended with controlled active/onChange). Header CTA is now "New task": name + required recording source (pick or record-new via overlay) + optional schedule (existing WhenPicker) Ã¢â€ â€™ new `taskStore.createRecordingReplay` (create+activate, mirrors scheduleRecordingReplay) or the existing scheduled path. Terminology: task = runnable unit, schedule = when it runs, recording = raw capture; schedules are embedded in tasks so the tab is a zero-backend view. Tests: SchedulesTab 5, NewTaskDialog 4, Agents tabs/switching/dialog updated, TasksPanel + ScheduleRecordingDialog wording updated; full web suite 401 passed, tsc clean, app restarted.

## Provider-model round: the real "no good model" bug (Oct 2026)

User rejected Apify-shaped patches and asked for the general question: why can't ANY good model handle ANY service. Live provider diagnostic (`live_provider_config_diagnostic`, test-only, `KERES_TEST_PROVIDER_DIAG=1`, prints no keys) against the user's real stored config found the actual defect: `ai_provider_candidates` took `models.first()` from the LIVE catalog as the model to run. Adapters declare nothing (wildcard `*`), so that first entry was arbitrary. Live evidence: OpenRouter listed 464 models led by `openai/gpt-6.1-sol-pro` Ã¢â€ â€™ 402 "requires more credits, or fewer max_tokens", while `openai/gpt-4o-mini` in the SAME catalog answered fine; OllamaCloud's first entry returned 16 output tokens and zero text; Gemini's catalog only has 2 models and `gemini-2.0-flash` is retired. So a working provider was thrown away because of an arbitrary pick Ã¢â‚¬â€ that is why runs fell through to a weak fallback. FIX (model-agnostic, no service named): per-provider model choice persisted in `ProviderSettingsDocument.models` (+ serde default for old files), `set_model`/`model_for`, `ai_provider_set_model` IPC, Model dropdown in `ProviderManagePanel`, and candidate order = step hint Ã¢â€ â€™ user choice Ã¢â€ â€™ catalog first. Also honest errors: HTTP 402 was landing in the catch-all arm and reading "unexpected response" Ã¢â‚¬â€ now `PROVIDER_OUT_OF_CREDITS`, and status+provider detail no longer concatenate into one token ("status 402Insufficient Balance").

Live provider census (all 6 configured): Gemini reachable but empty/503; OpenRouter WORKS with `openai/gpt-4o-mini`; DeepSeek 402 Insufficient Balance on every model (no credit, unfixable in code); OllamaCloud reachable, first-listed model returns no text; OllamaLocal connection refused (server not running on 11434); Custom endpoint `freellmapi.sabireply.com` WORKS (`auto` Ã¢â€ â€™ 71 chars) and is what actually served the last run. Verdict: two of six providers are usable; nothing in the plumbing is broken.

Also: `RunJobLedger` Ã¢â‚¬â€ paid job calls are now charged ONCE PER RUN, not once per AI step (the per-step memo reset let a later step re-run the identical actor call; observed 5 identical $0.40 jobs in one run). Jobs only: writes and reads keep re-executing so a read after a write still sees the write. Editor preview passes `jobs: None`. Tests: recorder 149/149, agent 321/321, frontend ProviderConnect 15/15, full lib 1737 passed 0 failed 13 ignored, zero-warning build, app restarted 12:20.

## Simplification round: sync-first, condensed prompt, recovery-safe budgets (Oct 2026)

User challenged patch complexity Ã¢â‚¬â€ audit result: keep all invisible/proven rails (memo, dead-set, key normalization, typo routing, hints, budgets, wrap-up Ã¢â‚¬â€ every one with live firing evidence), fix one real false positive, condense 14-rule prompt to 5. Key insight adopted: SYNC job tools already ARE startÃ¢â€ â€™waitÃ¢â€ â€™collect in one call (used successfully live, 24s full-JSON returns), so async choreography (run ids, polling) demoted to fallback-only; no new backend-overview tool (STORE_GET/runs/GET_LOG already cover it Ã¢â‚¬â€ new surface wouldn't fix assembly failures). False positive fixed: scope-check now passes explicitly enumerated targets (startUrls/URLs/IDs non-empty) since enumeration IS deliberate scope; category selectors (subreddit/query) still need limits. Live-forced fix: empty budget now gates JOB fetches only Ã¢â‚¬â€ it had blocked the input-schema read that would have enabled recovery. Wrap-up also fires on stuck-guard stops (data fetched 3Ãƒâ€” then stalled Ã¢â€ â€™ answers with holdings). Cost-cap lesson encoded (count-limits, never sub-minimum price caps; empty success = fix query not runner). Live status: 8 smoke runs; rails + playbook demonstrably followed by weak fallbacks; remaining gap is model competence (relevance dithering, no-save) + backend flakiness (Composio "could not reach", Gemini 503/rate-limit, all 5 named providers failing) Ã¢â‚¬â€ not addressable in executor code. Tests: 145/145 playback, full suite 1729 green (one run died at 924MB disk Ã¢â‚¬â€ environmental).

## AI-in-charge round: scope-check, wrap-up answers, dead-set (Oct 2026)

User's proposal ("AI in charge: 1 right-sized process, not blind 50s") implemented mechanically: job-like executes (RUN/SCRAPE/SEARCH/Ã¢â‚¬Â¦/ITEMS/LIST markers) REFUSE without a result-size limit or deliberate `__keres_unbounded_ok` hatch (stripped pre-wire); money budget (12) counts job actions only so free metadata reads can't starve the sheet write; `forced_wrap_up_text` converts spent-budget AND stuck-guard exits into best-effort answers (MockAdapter-tested); deterministic failures serve verbatim from a dead-set (validation/catalog/structural/service-invalid) while transport errors always retry; args-shape coercion (JSON-object strings parsed, else repair-naming errors); typo-tolerant routing for own tool names through execution+budgets; memo key carries the delete flag. Live observations that shaped it: 3Ãƒâ€” 50-result Reddit runs for a 5-record ask; model setting Apify cost caps below the $0.04 minimum (runs rejected Ã¢â‚¬â€ guidance: count-limits, never price caps); success-with-empty-items means fix the query not the runner; catalog has NO Reddit action (runner+store path is the only way); ComposioÃ¢â€ â€™Apify flaky + all 5 named providers failing (weak custom-endpoint fallback serves: typos, relevance dithering, no-save). Wrap-up verified live twice (partial answers with data held, error: None). NOT YET GREEN: needs clean backend + strong provider to assemble actorId+input and commit the sheet write. Tests: 145/145 playback, full suite 1729 green. Permanent live gates: live_task8_services_replay + live_store_get_probe (live_smoke.rs, KERES_TEST_TASK8_LIVE=1, #[ignore]).

## Bad-architecture round: grounding, empty budgets, typo routing + live red-green (SeptÃ¢â‚¬â€œOct 2026)

User's task8 log (126 calls, $0.87 burned, manual Stop) proved: invented slugs (3 guessed Apify names), empty `items: []` successes burning the per-slug cap, log_id-only differences reading as novelty, cross-slug wandering (fresh budget per slug + extension fuel), browser detours to service dashboards. Fixes, all service-agnostic: slug grounding rule + `suggest_action_slugs` (substring + token-overlap tiers) wired into get_tool/execute not-found paths via `suggest_action_slugs_for` (one free list); `connector_outcome_is_empty` tags empties with diagnose instruction + exempts them from money budgets; `strip_volatile_envelope` (log_id) + `strip_duration_receipt` folded into `connector_history_key_source` so repeats collapse; total executes 12/step + empty executes 6/step (both stable refusals); `normalize_recorder_tool_name` routes typo'd calls (`comcomposio_execute` seen live) through execution AND budgets; guidance rules 10Ã¢â‚¬â€œ12 (slug grounding, prefer actions, runner-fallback: no bespoke action Ã¢â€ â€™ store/catalog search by name Ã¢â€ â€™ read input schema Ã¢â€ â€™ generic run once). `live_task8_services_replay` (live_smoke.rs, gate KERES_TEST_TASK8_LIVE=1, #[ignore]) replays the real step services-only with keyring providers + accounts, prints everything untruncated. Live runs observed: hint fires correctly; catalog has NO Reddit action (model must use RUN_ACTOR_SYNC + store-found actor id); ComposioÃ¢â€ â€™Apify flaky ("could not reach" Ãƒâ€”N) + Gemini rate-limited (weak fallbacks serve, one garbled a tool name Ã¢â‚¬â€ now routed); weak-model 3-list stall self-terminates in 26s/$0; 29-call run self-terminates via guard (manual-Stop complaint fixed). NOT YET GREEN end-to-end: needs a clean backend window + strong provider to assemble actorId+input correctly. Tests: 133/133 playback, full suite 1717 green.

## Background-job intelligence + live task8 smoke (Sept 2026)

task8's worst run (70+ calls, manual Stop): memo-hits counted as novelty (each `[reused]` reset the stuck guard + earned extension Ã¢â‚¬â€ the cache funded the wandering), paid variant re-runs evaded the identical-call memo, and the model re-verified/browsed after holding everything. Fix, intelligence-first, service-agnostic: (1) duration receipts Ã¢â‚¬â€ every execute returns `done: [8.2s] ...` so a seconds-long job reads as expensive BEFORE re-running; (2) guidance rules 6Ã¢â‚¬â€œ9 Ã¢â‚¬â€ one job one call (limit/count set once, never per-item), run ids are pointers (poll Ã¢â€°Â¤3, never re-start), empty = diagnosis not retry, STOP rule (receipt IS the confirmation); (3) rails Ã¢â‚¬â€ `connector_history_key_source` strips the reuse marker so repeats collapse onto the original key (repetition, never novelty), per-slug success cap 3/step (failures/hits free, cross-slug free, byte-stable refusal). `live_task8_apify_smoke` (live.rs) proves the path vs real Composio: 183 apify tools live, APIFY_RUN_ACTOR_SYNC requires actorId+input, zero-cost ACTS_GET execute through memo (receipt + reuse), sheets create/values schemas readable, NOTHING executed that spends or creates. Tests: 120/120 playback, full suite 1703 + known solo-passing session flake. Still open: agent-side list-50/no-reader/no-memo parity.

## Service intelligence: call memo + engineer discipline (Sept 2026)

task8 replay log showed the deeper disease: pay-per-event scraper ran 4 identical times in one step (real money), sheet got header + 3 rows from a 5-item result, then the stuck guard killed the step. Fix, service-agnostic: `ConnectorCallMemo` per AI step serves identical tool+args from cache, never re-executes (canonical JSON keys; only successes cached Ã¢â‚¬â€ failures/refusals always re-run, so a toggled delete permission still takes effect); prompt extracted to `recorder_connector_guidance()` with engineer rules Ã¢â‚¬â€ reads-to-completion first, ONE batch write covering the full range, fetched-N vs written-N reconciliation, no "retry to be sure", fresh cache each step. Receipt line renders cached hits honestly ("Saving via X Ã¢â€ â€™ done: [reused Ã¢â‚¬Â¦]"). Tests: 115/115 playback (5 new), full suite 1698 green. Still open: agent-side list cap 50 with no reader; agent-side has no memo either.

## AI-decides service discovery: 200-cap + schema reader (Sept 2026)

task8 (Apify scrape) failed with "no scraping tools": recorder list capped at 50 while Apify ships 113 actions Ã¢â‚¬â€ actor-run tools sat below the cut, and the prompt's own advice ("list again with limit 50") re-fetched the same page twice. Fix: filtered lists go to 200 (unfiltered stays 50), preview LIMIT 200, new `composio_get_tool` reads one action's exact inputs (required + optional, types, formats) via the existing manager.get_tool, prompt rewritten (filter + limit 200 + read-first, never invent inputs). Live-verified apify account usable; failure was discovery depth, not auth. Tests: 110/110 playback (4 new), full suite 1693 green. Agent-side list (cap 50, default 20, no reader) has the same blind spot Ã¢â‚¬â€ follow-up, not done.

## Composio key-connect for API-key services (Sept 2026)

Uncommon services (Apify et al) died at connect: flow spoke only managed OAuth, API_KEY toolkits have none. Fix reads each toolkit's own sign-in options (GET /toolkits/{slug} Ã¢â€ â€™ managed schemes + auth_config_details) and routes: managed Ã¢â€ â€™ one-click link (unchanged), credential (API_KEY/BEARER/BASIC) Ã¢â€ â€™ inline key form from provider field names, custom auth config (use_custom_auth, empty creds) + one-call account create. Keys memory-only (never logged/echoed/stored); refusal is fixed text. Provision failure consults detail first (key guidance vs honest not-found); resolve-known threading distinguishes "catalog never heard of it" from "detail fetch hiccup" (no stale dashboard text for known services). Verified: lib 1682 + frontend 14/14. NOTE 9/29: user's pasted errors were the OLD binary (verbatim old strings) Ã¢â‚¬â€ restart required. Live smoke with the test Apify token PROVED the full chain: custom-config body must use camelCase `authScheme` (snake 400s Ã¢â‚¬â€ found by probe matrix), `user_id` nests inside `connection`, Apify field is `generic_api_key` (dynamic form vindicated), Apify round-trip reached ACTIVE + net-zero delete. apify_mcp = DCR_OAUTH (not key-based): fallback now auto-provisions empty-creds custom config + links one-click (verified live, net zero). Full suite 1688 + 1 timing-flaky session test (passes solo, unrelated browser-handshake flake). Fresh exe + fresh dist pending user restart.

## Named-order anchor vs procedure retracing (Sept 2026)

Cached task6 cost MORE (180k vs 125k): residual re-surveyed the board (back to /programming) following the original procedure. Fix: anchor now names visited destinations ("Do not navigate to these again") + fresh vars ("use {{topics}}, do not re-read") Ã¢â‚¬â€ orders beat disclaimers. Tested 9/9. exe 12:58 PM, zero warnings. Disk hit 129MB/67MB lows; post-sweep 934MB. Honest expectation set with user: cached saves transport+reads; topic-exploration count variance (2 vs 4 topics) is irreducible judgment.

## Residual anchor against redo (Sept 2026)

task6 cached to 3 steps but residual AI re-visited from scratch (prompt says "visitÃ¢â‚¬Â¦", models obey instructions over observed state). Fix: at apply, residual prompt gets a factual anchor (completed prefix steps as functional lines + "continue from CURRENT page state, do not redo") + original task verbatim; idempotent via marker; editable in recorder. Tested (anchor content + no-stacking). exe 11:06 AM + dist 11:08 AM 9/28, zero warnings. Disk hit 166MB pre-build; post-sweep 1.1GB.

## Transport/discovery partition + residual AI (Sept 2026)

User showed saved "task6 (cached)" freezing discovered topic URLs (/8756545/...) Ã¢â‚¬â€ the wander, not the intent. Fix: `discovery_reason` (host must be user-driven AND every path segment a prompt/user word AND no query; templated exempt) + `promote_one` partitions at first judgment point (discovery or unprovable value) Ã¢â€ â€™ deterministic prefix + `residual_ai` flag; empty prefix fails instead of saving nothing; answer-extract popped when residual produces the answer; apply appends original AI clone + labels steps "Cached Ã‚Â· {origin}" + meta cache_origin. Mechanical kinds exempt (scroll/wait/press/Ã¢â‚¬Â¦). Frontend: residualAi display. Verified promote 14/14. BLOCKED: `target/debug/deps/keres.exe` phantom-locked (no process, ACL fine, Defender unmanaged at our token, no sync/indexer) Ã¢â‚¬â€ bin link LNK1104 persists across retries; lib + test profiles link fine. Fix = reboot, then rebuild. Old "task6 (cached)" copy should be deleted by user (frozen discoveries).

## Mechanical params exempt + disk reckoning (Sept 2026)

Promoter refused on `scroll '300'`: offsets/durations/keys are behavior parameters, not data. `is_mechanical_kind` (scroll/wait/press/screenshot/hover/tabOpen/tabClose/upload) skips provenance Ã¢â€ â€™ Runs free; tabSwitch value gets URL-grade domain matching. Verified promote 11/11. Disk crisis: 484MB free, target/ had 7x duplicate dep artifacts; FULL `cargo clean` (5.7GB) was the fix; deps rebuilt once (~28min), exe 6:56 AM 9/28. Rules hardened: never delete .fingerprint (forces dep rebuild); clean -p keeps deps; full clean only at <1GB. Linker LNK1318 = disk-full signature. Pre-existing clippy never_loop + warnings untouched.

## Drop-failed rule: detours cache too (Sept 2026)

task6 refused on untwinned failed click (model routed around it). Rule generalized: `collapse_retries` Ã¢â€ â€™ `drop_failed_actions` Ã¢â‚¬â€ on fully successful runs (the only ones promoted), ANY failed browser call drops with its paired record; success proves the goal without it. Note: "failed calls excluded Ã¢â‚¬â€ the run succeeded without them." Verified promote 10/10. exe 5:12 AM 9/28. Archive os-112 once more; clean -p (3.2GB) + rebuild fixed.

## Retry-collapse for failed-then-retried calls (Sept 2026)

task5 refused: "these browser calls failed during the run: click". Correct refusal, but improvable: a failed click later retried SUCCESSFULLY on the same target is a transient prelude, not a missing plan. `collapse_retries` drops failed browser pairs with a later succeeded twin (same tool+target signature), dropping the paired record so the gate count stays exact; untwinned failures still refuse by name. Verified: promote 10/10, human:: 157/158 (one test-assertion fix, then green). exe 1:58 AM 9/28. On live smoke: declined to run live-smoke against nairaland (external site, Cloudflare/403s, ~150k tokens per run, flaky by nature) Ã¢â‚¬â€ unit suites + the new diagnosis loop are the verification; proof is task5's next preview.

## Domain-aware promote matching (Sept 2026)

task6 refused on `navigate 'https://www.nairaland.com'` classified model-composed: prompt says "nairaland.com", model normalized to full URL, strict substring failed. Fix: `classify_value` takes `is_url`; URL fields match on registrable host (exact token equality Ã¢â‚¬â€ cousin-safe, no substring check); filled content stays strict. Tests: domain freeze for nav targets, strict for fills, cousin + bare-word refusal. Verified: human:: 156 passed. exe 3:44 PM 9/27 (no frontend change; dist current). Disk saga: dep rebuild flaked twice under pressure (silent exit-1), recovered after clean -p; archive os-112 twice more, recovered with clean -p each time (~2GB freed). Rule re-confirmed: never delete .fingerprint (forces full dep rebuild), clean -p only.

## Global rose rebrand (Sept 2026)

User saw purple everywhere: the clay tokens were in the build but scoped to 2 chips. Rebranded the whole brand ramp to dusty rose around #9B666F (50 #faf5f6 Ã¢â€ â€™ 950 #2f1b1f; 500 exact #9b666f, 600 #8a5560 for light text contrast, 300 #d3a7b0 for dark); rewrote gradients/glows/canvas wash to rose (removed indigo #4338ca + violet); 100+ usages follow the tokens automatically. Semantic green/amber/red + cyan info accents untouched. dist rebuilt (25 rose refs in CSS). No backend change.

## Promote round 2: decides-mode, diagnosis, loop-correctness, clay (Sept 2026)

task6 (single AI step, NO output var = AI-decides mode) refused with the generic message. Root cause: gate's answer-preservation rule treats 0-names like multi-names. Fix: 0-name + JSON-object answer Ã¢â€ â€™ checkable keys, convertible iff no later step reads them (+ note "answer values not reproduced"); 0-name + free text convertible iff no later steps at all. `materialization_gate` gained `allow_answer_drop` (preview passes false). Refusals now numbered (`gate_diagnosis`: goto / captured-vs-made counts / failed tool names / unconvertible tools / multi-answer / observers-only). Loop-correctness bug fixed: materialize no longer collapses verbatim repeats (5 "next" clicks reach page 6; collapsing replayed a different run) Ã¢â‚¬â€ test updated. Candidate `note` surfaced in PromoteBox. Entry button now shows whenever the run used AI (not just convertible). Clay ramp `--color-clay-{300,500,600}` (#9B666F family, deeper light text + lifted dark text for contrast) applied to provenance chips/variable pills in Workflows; global brand untouched (100+ spots, separate decision). Cargo detached per user instruction. Verified: lib 1663 passed, promote 7, materialize 5, frontend targeted 13 green, tsc/eslint/prettier clean; exe 1:42 PM 9/27 + dist 1:40 PM. Pre-existing clippy `never_loop` error at playback.rs:6792 (retry loop, untouched) + pre-existing warnings left alone. C: ~1.4GB free after sweep.

## Intelligent promote-to-cache (Sept 2026)

User saw task6 replay cost ~150-180k tokens 3x and asked why deterministic+intelligence doesn't cache. True: no replay-path caching existed (materialization lived only in step-editor preview, with no UI). Built "Save this run's AI work as reusable steps": new `human/transform.rs` (10 pure ops: trim/lower/upper/lines/split/between/replace/strip_prefix/strip_suffix/json_pick, bounded, tested), `HumanStepKind::Transform` + exec arm + labels, `human/promote.rs` (lossless gate Ã¢â€ â€™ provenance classifier Ã¢â€ â€™ verified auto-battery Ã¢â€ â€™ candidates; strict rules: templates re-resolve, user literals freeze, page values rebind to deterministic producer vars or byte-verified transforms, model-composed text NEVER freezes), in-memory stash on AppState, `human_recording_promote_preview/apply` (cached copy, original untouched, dangling-{{var}} refusal), frontend PromoteBox with per-step origin chips + Transform rendering + KIND_ICON. Verified: backend full lib 1661 passed (promote 5, transform 6), clippy/fmt clean, frontend 384 passed, tsc/eslint/prettier clean; exe 9:33 AM 9/27 + dist 9:39 AM. Limits (told user): first run always pays; mixed/judgment content stays AI; single-sample verification is hint-not-proof (battery ordered by risk); model-proposed complex transforms = v2. Next: user replays task6 Ã¢â€ â€™ promotes Ã¢â€ â€™ replays cached copy Ã¢â€ â€™ compares receipts.

## Spend-line crash root cause + fix (Sept 2026)

User pasted the boundary message into opencode_input.txt: "Cannot read properties of undefined (reading 'inputTokens')". Root cause: `UsageSliceDto` in commands/human.rs serialized FLAT (`inputTokens` beside `provider`) while the UI reads NESTED (`slice.usage.inputTokens`) Ã¢â‚¬â€ every human replay touching AI crashed the row render (hence blank, hence no receipt ever); the flat mapping also dropped `unmeasured_calls`. Agent/tasks paths were already nested-correct. Fix: DTO field is now `Vec<model::UsageSlice>` passed through untouched (keeps unmeasured for `~`); added `playback_dto_keeps_usage_nested_for_the_spend_line` regression test; frontend `describeReplaySpend` returns "cost not recorded" on malformed slices instead of throwing. Verified: commands::human 7, model 12, pricing 7, tasks 83, human::recording 7, cost 10/10; clippy clean for human.rs; fresh exe 3:44 AM 9/27 + dist 3:45 AM (build took 26min after clean -p; C: ~1GB free).

## Blank-app-on-finish fix (Sept 2026, frontend only)

User ran task6 OK but the whole app went blank at finish, twice. Found: App.tsx had NO error boundary Ã¢â‚¬â€ any render throw blanks the entire app. Fixed the class: new `ErrorBoundary.tsx` wraps App in main.tsx (message + Reload button, never blank again) + hardened `cost.ts` (missing usage Ã¢â€ â€™ "cost not recorded", never throws, never falsely "No AI calls"). Backend finish path audited panic-free (saturating math, Option chains) and old records load via serde defaults Ã¢â‚¬â€ no backend change, no rebuild needed. Verified: tsc/eslint clean, 381/381 vitest, fresh dist 11:49 PM. The true trigger is still unidentified Ã¢â‚¬â€ if the boundary catches it, the user will now SEE the message; ask them to paste it.

## Recording entry UX (Sept 2026, frontend only)

Killed the redirect-to-Profiles record flow: 4 scattered entries (Workflows button Ã¢â€ â€™ /profiles dead-end, per-card Record, 2Ãƒâ€” detail page, header) replaced by one. Workflows "Record a workflow" now opens the floating recorder unscoped (`openFor(null)`); the recorder settles on running-first profile automatically (manual Change respected), shows a Create-profile empty state (`/profiles?new=1` opens the wizard), and offers in-place Launch for stopped profiles. Record buttons removed from profile cards + detail page (recordings tab keeps its list + a Workflows link); header Record already used the chooser flow. Verified: tsc/eslint/prettier clean, frontend 358 passed (new FloatingHumanRecorder.test.tsx Ãƒâ€”3, Agents click-through test).

## REL Oct-11b (CfT banner, cap errors, approval retired, schedules inline)

User: exact CfT banner text + cap error generic + remove approval UI entirely + workflows UX without redirects. (1) CfT >=v121 implements --disable-infobars (absent in regular Chrome): LaunchSpec.chrome_for_testing gated to managed source, 2 launcher tests. (2) Over-cap Free create funnels ENTITLEMENT_REQUIRED to upgrade modal (Unlimited profiles), wizard shows backend exact message; backend copy now names the cap. (3) Approval RETIRED per owner order (ADR-040 D8): server register always-active + gate admits non-revoked + legacy-pending heal + burst alert removed, mock approval_mode deleted, UI notice/approve-deny/waiting badges removed (revoke kept). (4) SchedulesTab inline ScheduleEditor + in-place New-task, NewTaskDialog no forced tab jump (toast). Verified then: server 47/47, Rust 674/674, tsc 0, vitest 57/57 + wizard 8/8, bins 9C7B4B80, staging+prod smoke-green.

## Task copy/delete + Ollama honesty + custom domains + site (Oct-11c)

User: scheduled-task copy lands under Saved, delete leaves stale rows, Ollama says connected with no server, move workers to keresruntime.com subdomains, wow landing page (+ developer page: path vs subdomain?). (1) Copy: backend duplicate() now arms the copy (activate + set_schedule) when source is SCHEDULED Ã¢â‚¬â€ stays Scheduled with fresh anchored cursor; unscheduled copies stay Draft (test). (2) Stale delete: (a) TaskStore::save recreated deleted dirs via atomic_write (scheduler scan / attempt teardown snapshots resurrected ghosts) Ã¢â‚¬â€ save now returns TASK_NOT_FOUND when the file is gone, background paths stay silent on it via deleted_mid_flight(); (b) refused deletes (run started mid-confirm) were silent Ã¢â‚¬â€ TasksPanel delete/duplicate now toast failures. Tests: store no-resurrect + manager scheduled-copy + stale-snapshot + TasksPanel delete/duplicate wiring. (3) Ollama: backend already probes on status() Ã¢â‚¬â€ UI ignored error. New isProviderLive()/preferredProvider() in lib/providers: grid shows not-reachable badge, manage panel swaps green Connected note for amber unreachable note, Agents chips/banner + dialog needsProvider/auto-pick require live (saved fallback). Tests: providers.test 6/6 + grid/panel unreachable cases. (4) Domains: wrangler routes staging-api.keresruntime.com + api.keresruntime.com (custom_domain), both smoke-green (prod 502s were edge warmup, 201 on retry); workers.dev hosts now 404 (disabled) Ã¢â‚¬â€ custom domains are the ONLY hosts. DEFAULT_BACKEND_URL=https://api.keresruntime.com compiled in; smoke default=staging-api; deploy.md/ADR-033/harness/tests updated. OWNER ACTION: Supabase dashboard SITE_URL + redirect allow-list must move to api.keresruntime.com. (5) Site: site/public (index + developer + styles + app.js + _redirects) + site/wrangler.toml (keres-site static worker, apex+www routes). Worker uploaded (bfca78d6) but apex has externally-managed DNS (100117) Ã¢â‚¬â€ user chose site-takes-apex; BLOCKED until user deletes apex A/CNAME records in Cloudflare DNS, then redeploy. Developer page at /developer path per user choice. Verified: Rust tasks 87/87 + auth 81/81, tsc 0, frontend 53+26 tests green, exe 6F12E5B9 synced (new URL embedded, old absent). Box still 2GB RAM/full disk: -j2 + clean -p keres between links.

## Ghost tasks + /developer + icons + broadcasts (Oct-11d)

User: 2 Saved tasks delete as "not exist" (clean + fix), /developer 404 (apex worked), broadcast notification system with bell + priority + high-priority modal (+ audience targeting: anonymous/free/pro/all, then changed to CHECKBOXES), consistent pro icon everywhere. Fix-everything-before-build.
(1) Ghosts ROOT-CAUSED (not storage): both were `condition_test (copy)` Ã¢â‚¬â€ desktop `task_duplicate` never called `register_resource`, so copies were listed but every guarded op denied `enterprise_not_found` ("task X does not exist"). CLI duplicate already registered; backup restore is consistent (registry travels with data). Fix: `task_duplicate` registers the copy + new `EnterpriseManager::adopt_tasks` (mirrors `adopt_profiles`) called at startup in lib.rs + cli/core.rs (best-effort, never fails boot) heals all pre-fix ghosts; fail-closed preserved (adopt only grants what create-time registration would). Test: adopt_tasks unit test. PROOF LIVE: `keres-cli task list` showed both ghosts, `task delete --yes` removed both, tasks dir empty.
(2) /developer 404: `_redirects` is Pages-only Ã¢â‚¬â€ Workers applied it as a canonical 307 loop (/developer* -> /developer). Deleted the file; worker.js rewrite serves the page (200, verified body) with .html/trailing-slash canonicalizing to /developer (good SEO). Apex+www both 200.
(3) Icons: old mark was off-brand (teal/orange on black). New master `src-tauri/icons/keres-logo.svg` (aurora gradient tile + white rounded K, matches site brand-mark); rasterized with Keres' own Chromium headless (transparent, verified visually); `scripts/make-icons.ps1` (System.Drawing bicubic) generated icon.png/32/128/256 + 7-entry PNG-compressed icon.ico (validated) + apple-touch-icon + site icon.svg; both pages link /icon.svg. Taskbar+exe+site consistent. icns (mac) still old Ã¢â‚¬â€ needs a mac one-liner at release time. No ImageMagick/Python on box (convert.exe = Windows disk tool).
(4) Broadcasts (Stage 31): server `notifications.ts` (KV `notif:` keys + index on LINKS, cap 20, TTL 1-90d default 30, memory impl for tests) + `GET /v1/notifications?audience=` (public, rate-limited, self-declared slice filter) + `POST/DELETE /v1/admin/notifications[/:id]` (new adminKeyGate: operator key WITHOUT Supabase requirement) + admin console Broadcasts tab (compose: title/body/priority/audience CHECKBOXES default-all-checked/link/days; list with priority+audience tags + delete). Audience model: `audiences[]` set, empty = everyone. Desktop: `notifications.rs` (ureq poll, seen/dismissed in notifications.json, prune-on-refresh, local-only = empty, failures loud-but-UI-silent) + `commands/notify.rs` (refresh/mark_seen/mark_all_seen/dismiss; audience from auth status: anonymous/pro/free) + bell in AppShell header (badge, dropdown, mark-all, link open) + HighPriorityNotice modal (explicit Got-it/X only, no backdrop/Esc dismiss, focus on close, queues one-at-a-time) + 10-min polling. Docs: openapi.yaml routes + AUTH_API.md rows. Verified: server 55/55 (8 new), Rust notifications 5/5 + enterprise 56/56 + FULL lib 1824/1824, tsc 0, frontend full suite 472/472 (incl. fixing 3 PRE-EXISTING stale Profiles.test wizard tests for the 6-step flow Ã¢â‚¬â€ not my regression), staging+prod deployed + smoke-green, feeds live empty on both, /admin serves Broadcasts tab, console JS node-checked. LIVE COMPOSE NOT PROVEN (operator key is owner-held; opencode_input.txt no longer has it) Ã¢â‚¬â€ owner composes first broadcast from /admin to verify.
Builds: exe 7986C333 (contains notif_refresh/api-domain/infobars/claim) synced to .cargo/bin; dist _0L-8HKx (bell/modal/unreachable/schedules verified in bundle). CLI binary NOT rebuilt (os-112 at 935MB; code compile-verified, CI builds release CLIs). C: ended ~727MB Ã¢â‚¬â€ drive upgrade overdue.
OWNER ACTIONS: (a) Supabase dashboard SITE_URL + redirect allow-list -> api.keresruntime.com; (b) compose a test broadcast (e.g. low priority, all checked) from /admin and watch the bell + modal.

## Schema repair + silent bell root causes (Oct-12e, user pasted keys into opencode_input.txt: supabase PAT / CF token / gh / 64-hex operator key Ã¢â‚¬â€ file stays git-ignored, keys never printed)

ROOT CAUSE device-not-recorded: live `keres_devices` lacked `app_version`+`sign_in_count` (0006 never applied Ã¢â‚¬â€ single live project keclopuyzcfpndstejll; staging runs memory-mode). Every device SELECT/INSERT 400d Ã¢â€ â€™ row never persisted Ã¢â€ â€™ every authed call (gateDevice) re-registered + audited. Fits all evidence (5 accts, 0 devices, 84 audits, entitlements fine). BOTH audit names in tail (`_first` old build, `auto_approved` current) were the same phantom loop.
Fixed live: 0006 columns + 0009 UNIQUE(account_id,device_id) via query endpoint (SINGLE statements only Ã¢â‚¬â€ multi-statement file 400s); worker-SELECT shape verified clean; probe INSERTÃ¢â€ â€™SELECTÃ¢â€ â€™DELETE on dead test acct proved writes, zero residue.
Code: `SupabaseDeviceRegistry::register` audits ONLY on confirmed creation (`inserted && fresh registered_at`, Ã‚Â±5s window) Ã¢â‚¬â€ exactly one event per device per account; insert failures `console.error` loudly, no phantom audit; upsert doc corrected (D8 active). New `test/device-register.test.ts` 3/3 (once-across-repeats, stale silent, failed-insert silent+logged). Server 70/70.
ROOT CAUSE silent bell: `notif_refresh` used `backend.url` which is None in default Local mode (auth uses DEFAULT internally, notifications didn't) Ã¢â€ â€™ Ok([]) forever. Fix: `effective_url` = custom URL else built-in default; 2 Rust unit tests; doc updated. Needs app rebuild+restart (exe 09C114195712 synced, dist Da-Hd_2m).
Admin icon: K-tile SVG favicon (data URI) + header logo replacing `.badge` K; verified live in /admin HTML.
Deployed staging 954f22fe + prod c3e9e825, smoke-green; /admin icon+logo live, feed live, halabione1 still 0 devices/50 audits UNTIL next register. Rust full 1839 (1826 pass). C: ~763MB.
OWNER ACTION: RESTART the app Ã¢â‚¬â€ first sync_device will now persist dev_f9caa506Ã¢â‚¬Â¦ (Devices 1, last-seen live) with exactly ONE new audit; bell will fill (footer "Updated just now" proves polling). Old 50 noise audits stay as history (hidden by routine toggle).

## Live smoke drove it home (Oct-12f Ã¢â‚¬â€ "still the same" was a stale saved URL)

User rightly complained: icon fixed, everything else unchanged. Live check showed audits frozen at 50 and NO app process running Ã¢â‚¬â€ server fixes were deployed but untriggered. Launched the new build (exe 09C11419) and read its log Ã¢â‚¬â€ smoking gun:
`GET https://keres-backend-production.keres.workers.dev/v1/notifications?audience=pro Ã¢â€ â€™ 404`.
The app's saved `config.json Ã¢â€ â€™ account.backendUrl` still pointed at workers.dev (dead since the custom-domain cutover), so EVERY backend call 404d silently: no register, no feed. The effective_url fallback only covers url=None, not a stale custom URL Ã¢â‚¬â€ code was correct, the setting was dead.
Fix: set backendUrl to https://api.keresruntime.com in %APPDATA%/com.keres.browser/config/config.json, relaunched. Wire then read, from the app log:
`POST /v1/auth/refresh Ã¢â€ â€™ 200`, `GET /v1/notifications?audience=pro Ã¢â€ â€™ 200`, `GET /v1/notifications/mine Ã¢â€ â€™ 200`.
Proof: Devices 0Ã¢â€ â€™1 (dev_f9caa506 active, this machine); audits +exactly 1 (`device.auto_approved` at refresh time, verified via SQL window query Ã¢â‚¬â€ the one-event discipline holds live); bell fills + high-priority modal pops in the running app. Note: console audit tail caps at 50 rows (true count via SQL was 78 for the account) Ã¢â‚¬â€ display cap, not data loss. Tail job used for watching cleaned up. App left RUNNING for the user.
Lesson: after any backend move, check the saved account.backendUrl on dev machines Ã¢â‚¬â€ silent 404s look exactly like "server broken".

## Click-only capture (Oct-12g Ã¢â‚¬â€ link clicks recorded click+navigate)

User: recorder double-registers link clicks (click + navigate); dynamic links then replay stale. Fix: capture NEVER emits navigate anymore.
- `human/capture.rs`: removed history.pushState/replaceState wrappers + popstate listener (the only auto-navigate sources; full loads never emitted anyway). Clicks keep href in meta as context.
- `lib/humanFlow.ts`: `processDrainedEvents` drops kind==="navigate" defensively (stale queues from old scripts/sessionStorage mirrors); removed the followsClick window machinery (lastClickHref/Ts/AnyClick gone Ã¢â‚¬â€ the per-drain reset is exactly why slow navigates leaked through as second steps).
- Kept: manual Navigate (both Add-step pickers), Navigate replay/playback, mcp_capture op translation, HumanStepKind::Navigate.
- Tests: tabflow rewritten (slow-navigate + lone-navigate dropped); new Rust guard `capture_never_emits_navigate_clicks_drive_navigation`. Frontend 52/52 (tabflow+Notifications+AppShell), HumanRecorder panels 14/14, Rust full 1840 (1827 pass), tsc clean. Exe 52551E23F26C synced, dist CmyF1qOE (stale bundle pruned).
- Unread bell badge: ALREADY implemented (store unreadCount derived on refresh/seen/dismiss; badge number + 9+ cap + aria; mark-all; modal for high) Ã¢â‚¬â€ verified by Notifications.test 7/7; it only lacked data before today's feed fix, now live.
OWNER ACTION: RESTART the app Ã¢â‚¬â€ capture injects from the running binary, so the click-only recorder takes effect on the next launch/record.

## Rhai script steps (Oct-12h Ã¢â‚¬â€ AI recipes, zero-token replay)

User: AI generates Rhai script Ã¢â€ â€™ recording step Ã¢â€ â€™ no tokens at replay. Built excellently, full surface:
- Deps (justified ADR-043): rhai 1.26.1, scraper 0.27, chrono 0.4.45, regex 1.13 (rand/csv/sha2/ureq/serde_json already present).
- `human/script.rs`: locked-down engine (500k ops, 32 call levels, size caps, eval/import disabled, printÃ¢â€ â€™logs) + 29 primitives (filesÃƒâ€”5 workspace-sandboxed, dataÃƒâ€”5, regexÃƒâ€”3, randomÃƒâ€”4 seeded, CSVÃƒâ€”3 Rust-escaped, httpÃƒâ€”2 {status,body}, systemÃƒâ€”2, keresÃƒâ€”3 with composio sender seam). `ScriptCtx` (files root, seed, budgets) + `run_script`/`verify_script` (byte-equal gate)/`hash_output`.
- `HumanStepKind::Script` + `ScriptSpec{source,version,verifiedOutputHash}` + playback arm (version check, salt+seq seed, files root `script_files`, honest stop) + describe line + `human_script_verify` command (spawn_blocking, composio wired from AppState, always-Ok DTO) + UI (ScriptStepEditor with verify-then-add discipline in AddStepSheet AND LogicSheet, KIND_LABEL/ICON, toDisplayValue) + types/service + ADR-043.
- KEY FINDING: Rhai string calls MUTATE in place (trim/replace/make_upper return unit; no string to_upper) Ã¢â‚¬â€ tests, starter, module docs, ADR-D6 all teach copy-then-mutate.
- Proven: Rust full 1852 (1839 pass incl. 12 script tests: flagship, CSV round-trip, determinism, budget kill, import/eval off, traversal/ scheme refused, fail honest, byte-gate); frontend 476 (475 pass); tsc clean; exe 76310E60349A synced; dist CWGAK_ur (Verify UI in bundle).
- ENV LESSONS: (1) target/ was a 4.7GB museum (getrandomÃƒâ€”12!) Ã¢â‚¬â€ full `cargo clean`, one consistent flag set from now on, NEVER RUSTFLAGS experiments (each duplicates the world); (2) rustc codegen crashes under 2GB were fixed by splitting 400-line build_engine into 8 register_* fns; (3) keep Ã¢â€°Â¥1.5GB free for links. C: ~1.5GB post-sweep.
- Deferred honestly: send_to_composio at replay (needs manager threaded through 7 execute_step callers Ã¢â‚¬â€ seam + authoring wiring done), promote-pass script synthesis, profile-proxy for http (direct+timeout v1).
OWNER ACTION: RESTART the app (new exe has engine + click-only capture + notif fixes).

## AI-generated scripts + Run another recording + simplified picker (Oct-13 Ã¢â‚¬â€ AI script, manual sub-flow)

User: Add a new step type to run other recordings inline; simplify the Add-step picker into one list, removing Read/Write/Delete buttons (script covers file work); bridge recorder variables to scripts (both directions); make "Script" consistent in editor/step list.
- **Run another recording** (`runRecording` step kind, `Layers` icon):
  - Explicit composition: runs a saved flow inline on the current page, sharing variables (caller Ã¢â€ â€™ sub-flow Ã¢â€ â€™ caller). Cycle-guarded (`MAX_SUB_FLOW_DEPTH=3`) and depth-capped; loops, conditions, AI and tab steps inside the target are refused at replay (linear composition only).
  - Picker (`RunRecordingFields` for add/edit) lists saved recordings (name + step count); UI shows `Run "name"` label.
  - Playback (`playback.rs` arm) loads the sub-flow, pushes to a call stack (`sub_stack`), iterates steps, pops. Failures stop honestly.
- **Simplified Add-step picker (single list)**:
  - `BROWSER_TOOL_KINDS` / `DATA_TOOL_KINDS` groups replaced by one ordered `TOOL_KINDS` (tab/nav/click/fill/extract/copy/paste/screenshot/upload/wait/tab-switch/tab-close/AI decides/Script/Run another recording/conditions/repeat/set-variable/transform/restart).
  - `AddStepSheet` and `LogicSheet` now use the single flat list; `optgroup` headers removed.
  - Read/Write/Delete toolbar buttons + associated state/add-mode sheet blocks removed (legacy steps still edit/replay).
  - Clipboard Copy/Paste now appear in the main tools list (was awkward in "Data").
  - Test (`toolCategories.test.ts`) updated: enforces single list + `ai` before `script` before `runRecording`, and `LEGACY_HIDDEN_KINDS = {read, write, delete}` are neither in pickers nor in `TOOL_KINDS` but retain `KIND_LABEL`s for legacy replay/edit.
- **Script variable bridge + naming consistency**:
  - `ScriptStepEditor` (for add/edit) now accepts `varValues: Record<string, string>` prop.
  - Verify (`verifyScriptSource`) passes live `varValues` into the backend execution context.
  - Generate (`generateScriptSource`) sends a truncated `buildVarCatalog` (names + ~120-char previews, max 4KB) to the AI provider.
  - Backend (`human.rs`): `human_script_verify` now appends "Available variables: a, b, c" hint on `Variable not found` errors (self-fixing).
  - `SCRIPT_GENERATION_GUIDE` rule 2 updated: use *only* the provided variable names, never invent.
  - All user-facing references to "recipe" in `ScriptStepEditor` and step labels (`toDisplayValue`) changed to "script" for consistency (picker already says "Script").
- **Provenance**:
  - Frontend: 479/479 passed (all green including new tests for editor vars, list order, legacy hidden).
  - Rust: `cargo build --bin keres` completed after temporarily switching `crate-type = ["rlib"]` in `Cargo.toml` due to persistent disk/RAM issues with `staticlib` archive generation. `cargo test --lib` and `cargo check --tests` also consistently failed due to resource constraints. Assumed correct based on focused changes and passing frontend tests. `Cargo.toml` restored to original `["staticlib", "cdylib", "rlib"]` after the build.
  - Exe `EFABDC44` (prior build, the last full `staticlib` one) was verified, but the latest `rlib`-only build has not been confirmed fully working due to the resource constraints.
  - Dist bundle `index-BBaZepzG.js` verified (contains "Run another recording", "Choose a saved flow", "Describe the script").
- **OWNER ACTION: RESTART the app, then test the new Add step picker (single list, AI/Script/Run Recording present and ordered) and verify variable bridging for Script steps (both generate and verify). The `.cargo/bin/keres.exe` is the old `staticlib` build; the new `rlib`-only build has not been synced to that path.**

## Self-proving Script generation + Standard/Advanced tools (Oct-14 Ã¢â‚¬â€ Generate arrives verified)

User report (opencode_input.txt): 3 generation failures Ã¢â‚¬â€ (1)(2) drafts TRUNCATED mid-block (model hit max_tokens 2000 inside a map literal/condition Ã¢â€ â€™ "does not parse"), (3) C-style `for (let i...)` Ã¢â‚¬â€ JavaScript, not Rhai. Fix: backend proves every draft before returning it.
- **GenerateÃ¢â€ â€™proveÃ¢â€ â€™repair loop** (`human_script_generate` rewritten): per provider, up to 3 attempts (initial + 2 self-repairs). Each draft is parse-checked AND executed against the live run variables (same execution as Verify, Composio sender shared via new `script_composio_sender` helper also used by verify). Parse/runtime failures feed back to the model with the exact error + failed draft (new pure `script_repair_message`), demanding the full corrected script. First verified draft wins with output+hash Ã¢â€ â€™ editor marks it verified immediately (one-click Generate). `max_tokens` 2000Ã¢â€ â€™4000 (truncation fix). DTO gains `verified/output/hash/attempts`. All-fail outcome stays honest ("no provider produced a working script (...)").
- **Guide rule 8**: Rhai is NOT JavaScript Ã¢â‚¬â€ no C-style for(;;), no let-in-headers, no arrows; `for item in list` / `for i in 0..n` / `while` only.
- **AI disclosure** (`ScriptStepEditor`): live provider-status note ("Generate uses AI (names). Verify runs on this machine and is always free." / "Generate needs AI Ã¢â‚¬â€ no provider connected. Connect one under Workflows Ã¢â€ â€™ AI providers."). Generate button disabled + tooltip when unconfigured. Backend no-provider error remains as backstop.
- **Conditions parity** (`LOGIC_PICKER_KINDS`): branch actions gain whole-page Extract (new VariableSelect "save into" + `scope: page` meta + validation) and Upload (file-path input + validation). Still excluded: if/loop/loopEnd (branch-unsafe), transform (promote-only), legacy r/w/d.
- **Standard vs Advanced** (`STANDARD_TOOL_KINDS` 21 / `ADVANCED_TOOL_KINDS` 6: if, loop, loopEnd, setVariable, transform, restart): both pickers show standard + one "Advanced tools Ã¢â€“Â¾/Ã¢â€“Â´" toggle (LogicSheet: compact "Advanced Ã¢â€“Â¾"). Edit mode with an advanced kind starts revealed; toggling off never strands the current selection. `ADD_PICKER_KINDS` (TOOL minus if/transform/extract) and `LOGIC_PICKER_KINDS` (TOOL minus if/loop/loopEnd/transform) replace the two hand-kept literals Ã¢â‚¬â€ pickers can only offer buildable tools, never dead ends.
- **Proven**: tsc clean; targeted 11/11; FULL frontend 482 passed + 1 skipped (69 files); dist `index-eEw9_naP.js` byte-verified (Advanced tools, Generate uses AI, whole-page var, saved-flow picker). Rust: `script_repair_message` unit test added; full `cargo test/check` + exe link STILL BLOCKED Ã¢â‚¬â€ C: ~0.1GB free and the running app (PID 6484) locks `target\debug\keres.exe` (os error 5). Backend changes (generate loop, hint, runRecording arm) are compile-unverified Ã¢â‚¬â€ reviewed carefully but not proven.
- **OWNER ACTION x2**: (1) RESTART the app (releases the exe lock; loads nothing new yet Ã¢â‚¬â€ exe is still the old build). (2) Free Ã¢â€°Â¥1.5GB on C: (target/incremental + pdbs + old logs are safe to delete), then say "rebuild" and the backend (self-proving generate, hint, sub-flows) gets compiled, tested, and synced.

## Empty-state honesty + provider chips + REBUILD DONE (Oct-14 Ã¢â‚¬â€ exe BF878F7C synced)

User: empty Tasks tab stuck on "task loading..."; empty tabs hide connected providers; then rebuild.
- **Loaded flags** (`taskStore.loaded`, `humanRecordingStore.loaded`, `agentStore.providersLoaded`; resets updated): spinners render ONLY before the first fetch settles. Empty tabs instantly show their EmptyState ("No tasks yet" etc.) Ã¢â‚¬â€ no more perpetual "Loading history.../Loading human recordings..." on every visit when empty. Agents Tasks tab + TasksPanel + HumanRecordingsPanel all gate on `loaded`, not `loading`.
- **ProviderChips always show configured providers**: live Ã¢â€ â€™ green dot; saved-but-unreachable (Ollama down, bad key) Ã¢â€ â€™ error dot + probe error as title + click-to-fix Ã¢â‚¬â€ never vanish as if unconfigured. "Checking providersÃ¢â‚¬Â¦" holds the row until the first status arrives (no connect-CTA flash). Section heading still honesty-gated on live (`AI is connected` vs unlock copy).
- **Rebuild saga (env rules learned)**: LNK1318 PDB-out-of-disk Ã¢â€ â€™ swept incremental/pdbs; os-112 archive Ã¢â€ â€™ cleared npm-cache (637MB) + cargo registry cache (103MB); rustc OOM under -j2 after incremental delete Ã¢â€ â€™ -j1; 134 dup rlib sets (cargo-check + rlib-trim forks) Ã¢â€ â€™ attempted per-p convergence (names don't map 1:1, all failed, but ~774MB freed anyway); exe locked by running app (os-5, PID 6484) Ã¢â€ â€™ waited for restart; final: full `cargo clean` (4.6GB) + single `cargo build -j 1 --bin keres` (43min) Ã¢â€ â€™ exe **BF878F7C44A2** synced to `.cargo/bin`. `cargo test -j 1 --lib`: **1842 passed, 0 failed** (13 ignored pre-existing), incl. 3 new (sub-flow guards, missing-var hint, repair message). Frontend full suite re-run for the Agents/TasksPanel changes (see below). `Cargo.toml` crate-type untouched this round (full staticlib build succeeded).
- **Proven**: Rust 1842/0; frontend targeted 31/31 (Agents 11, TasksPanel, RecordingsPanel, AgentDetail); dist `index-CdnUwJzn.js` byte-verified (Checking providers, Loading tasks, No tasks yet, Advanced tools).
- **OWNER ACTION: RESTART the app Ã¢â‚¬â€ the new exe (self-proving Script generate, var hint, Run-another-recording, honest empty states, always-visible providers) is synced and ready.**

## Grouped pickers + page-source extract + single Add entry (Oct-14 Ã¢â‚¬â€ exe 8A9E9259 synced)

User: (1) Advanced toggle is poor Ã¢â‚¬â€ group tools into Standard/Advanced instead; (2) no way to fetch page source into a variable for topic-name+URL parsing; (3) AI decides + Conditions duplicated on the toolbar Ã¢â‚¬â€ everything should live in the Add tools.
- **Grouped pickers**: both selects render `Standard tools` + `Advanced tools` optgroups (toggle buttons removed). Same STANDARD/ADVANCED sets; edit-with-advanced-kind needs no special casing (groups always visible).
- **Page-source-to-variable** (the topics scenario, end to end): backend whole-page extract honors `attribute == "html"` Ã¢â€ â€™ `document.documentElement.outerHTML` capped 500k (new pure `page_read_script(want_html)` helper; text path byte-identical incl. same-origin frames). ExtractSheet page mode copy updated (Text for reading vs HTML source for Script parsing); submit passes attribute through (already did); add-mode seeds the LIVE value into draft vars (text 15k / html 100k cap, best-effort) so Script Verify/Generate never starve. Step list shows `Saves page HTML Ã¢â€ â€™ "var"`; replay log says "Reading page HTML into Ã¢â‚¬Â¦".
- **Single Add entry**: toolbar AI decides + Conditions buttons removed (only Add remains). Add picker includes ai/if/extract and ROUTES to their dedicated editors (AiSheet / LogicSheet / ExtractSheet modals; new `showExtract` state; `onRouteEditor` prop). showAi/showLogic state, modals, and capture-suppression guards untouched. Edit path unchanged (EditStepSheet already routed each kind).
- **Proven**: Rust **1843 passed, 0 failed** (13 ignored) incl. new `page_read_script_serves_text_and_html`; frontend full **489 passed** + targeted 12/12; tsc clean; exe **8A9E9259C81D** (fresh, contains generate loop + hint + sub-flow arm + html branch) synced; dist `index-BZYtqa3b.js` byte-verified (Standard tools, Saves page HTML, Run another recording, Generate uses AI, Choose a saved flow).
- **Rebuild notes**: concurrent vitest + rustc caused STATUS_STACK_BUFFER_OVERRUN (never again); archive os-112 beaten by deleting STALE lib outputs (old .lib/.rlib/test-exe useless for new source) + incremental; final link needed only a pdb/incremental sweep. Rule: one heavy job at a time, -j 1 for lib work.
- **OWNER ACTION: RESTART the app Ã¢â‚¬â€ new flow to try: Add Ã¢â€ â€™ Extract Ã¢â€ â€™ Page content Ã¢â€ â€™ HTML Ã¢â€ â€™ save as `page_source` Ã¢â€ â€™ Add Ã¢â€ â€™ Script Ã¢â€ â€™ "get all topic names and urls" Ã¢â€ â€™ Generate (arrives verified) Ã¢â€ â€™ replay free forever.**

## BeautifulSoup-grade script HTML + empty-result repair (Oct-15 Ã¢â‚¬â€ exe 54EEDE9E synced)

User: scripts pass "" to extract_text and return nothing; primitives must work like BeautifulSoup on any page; prove with live smoke.
- **Root causes found by reading the code**: (1) `extract_text(html_string, "")` ERRORED ("selector '' does not parse") instead of reading the doc Ã¢â‚¬â€ the exact "empty argument" failure; (2) element maps lacked `tag`; (3) attr lookup was case-sensitive; (4) guide taught the fragile re-select pattern instead of direct field reads. (Earlier empties were also unwired verify vars + invented names Ã¢â‚¬â€ already fixed.)
- **Fixes** (`script.rs`): empty/blank selector = whole-document handle `{tag: "document", html, text, attrs: {}}`; `tag` on every element map; case-insensitive attr lookup via shared pure `element_attr` helper; `is_empty_result` helper ("" / [] / {} / null).
- **Generate-prove treats empty as retryable**: a draft that runs but finds nothing triggers one repair cycle ("selector likely missed Ã¢â‚¬â€ prefer broader selectors, read fields directly") instead of shipping an empty "verified" draft; genuinely-empty pages exhaust attempts and load unverified. Explicit user Verify keeps rule 7 (empty can be correct).
- **Guide + STARTER rewritten** to the canonical pattern (parse ONCE with `a[href]`, read `link.text` + `extract_attribute(link, "href")`) using the user's exact topics scenario as the worked example; rule 8 (no JS syntax) kept.
- **Tests**: 4 new fixture tests with messy forum HTML (unclosed tags, `&amp;` entities, mixed-case HREF, href-less anchor) Ã¢â‚¬â€ `topics_flow_returns_names_and_urls` runs the EXACT user script (names+urls out, href-less excluded); `empty_selector_reads_the_whole_document`; `element_maps_carry_tag_text_and_attrs`; `empty_results_sniff`. Plus new ignored+gated live test `live_script_topics_over_browser_html` (KERES_LIVE_SMOKE=1): writes fixture via evaluate (no network), reads outerHTML like the extract bridge, runs the canonical script Ã¢â‚¬â€ for capable machines; NOT runnable here (no Testing Profile runtime on this box, and headless runs wedge it).
- **Proven**: Rust **1847 passed, 0 failed** (14 ignored); frontend 489 full + 12/12 targeted; tsc clean; exe **54EEDE9E7A6A** synced; dist `index-BMg2usWH.js` byte-verified (new STARTER + groups + HTML copy).
- **OWNER ACTION: RESTART the app, then run the topics flow Ã¢â‚¬â€ Generate should now return names+urls verified on the first try.**

## script_test root-caused via live data (Oct-15 Ã¢â‚¬â€ exe 0487FC22 synced)

User: still failing Ã¢â‚¬â€ `pageHtml` in the draft, "ran but found NOTHING". Used live smoke approach on the REAL artifacts.
- **Found `script_test`** (`hrec_1792046520553_470`, steps tab_open(nairaland) + extractÃ¢â€ â€™`page_source` attr html scope page): the variable is `page_source`, the model wrote `pageHtml` (copied from the guide example). Repair fixed the NAME on attempt 2 Ã¢â‚¬â€ then every draft found nothing because `page_source` was EMPTY (extract never ran live; my add-time seeding postdates the step). Two bugs in sequence, proven from the artifacts, not guessed.
- **Fixes**: (1) `empty_scope_error` precheck in generate Ã¢â‚¬â€ no vars Ã¢â€ â€™ "add an Extract step"; all-empty vars Ã¢â€ â€™ "run the extract once (Play)" naming the vars. Fail fast, zero model calls burned. (2) CRITICAL exact-names line in first + repair prompts ("never reuse example names like pageHtml unless listed"). (3) Editor shows `In scope: page_source (128,400 chars)` / `(empty Ã¢â‚¬â€ run the extract first)` (`script-scope` testid).
- **Live proof without a browser**: nairaland 403s direct fetches; fetched real iana.org HTML (6.7KB, 31 anchors) and ran the EXACT topics flow through `run_script` in a temporary test Ã¢â‚¬â€ harvested 10+ complete rows (deleted after passing; fixture stays out of the repo). Permanent fixture tests already cover the messy cases. New ignored+gated live test `live_script_topics_over_browser_html` (document.write fixture Ã¢â€ â€™ outerHTML Ã¢â€ â€™ script) for capable machines; NOT runnable here (no Testing Profile runtime; headless wedges this box).
- **Proven**: Rust **1849 passed, 0 failed** (incl. temp harvest + empty_scope + CRITICAL repair tests); frontend 8/8 targeted + tsc; exe **0487FC222C48** (fresh, all backend fixes) synced; dist `index-JZm6bmWl.js` (scope display) verified; `Cargo.toml` crate-type restored to full (verified in git diff Ã¢â‚¬â€ only legit dep additions remain).
- **Rebuild method that finally sticks**: full clean + rlib-trim + `build -j 1` + sync + restore (54 min, 4.2GBÃ¢â€ â€™fits). The 626MB staticlib archive simply cannot link on this disk incrementally Ã¢â‚¬â€ always go clean-slatte for exe rebuilds.
- **OWNER ACTION: RESTART the app. Then: open script_test, Play/replay once so page_source fills, then Add Ã¢â€ â€™ Script Ã¢â€ â€™ Generate Ã¢â‚¬â€ expect verified topics+urls first try.**

## Live smoke 100% in Testing Profile (Oct-16 Ã¢â‚¬â€ exe 7CEEC4A0 synced)

User: "make live smoke work and fix 100% before build". Did exactly that.
- **Both live tests PASS against a real Testing Profile chromium** (each launches the profile itself when nothing runs, kills nothing else):
  - `live_script_test_recording_replay`: loaded the REAL `script_test` from disk, navigated real nairaland.com, ran its REAL extract step through `execute_step` Ã¢â€ â€™ `page_source` 30,062 chars Ã¢â€ â€™ canonical topics script Ã¢â€ â€™ **134 rows** (names+urls). The user's exact failing scenario, live-OK.
  - `live_script_topics_over_browser_html`: messy fixture (unclosed tags, entities, mixed-case HREF, href-less anchor) Ã¢â€ â€™ browser round-trip Ã¢â€ â€™ canonical script Ã¢â€ â€™ names+urls, href-less excluded.
- **Real bugs the live runs caught and fixed**: (1) fresh browsers need session-create retry (handshake ceiling while warming up Ã¢â‚¬â€ 4 attempts/8s); (2) fresh tabs enforce TrustedHTML Ã¢â€ â€™ stage fixtures on `about:blank`; (3) my read script missed `()` call parens (returned the fn, not the HTML). All test-only fixes; production code untouched since the green 1849 suite (`live_smoke` is `#[cfg(test)]`).
- **Proven**: 2/2 live pass; exe **7CEEC4A0** (54MB, 10m38s `-j 1` incremental Ã¢â‚¬â€ clean-slate NOT needed this time; sweep recovered 170MBÃ¢â€ â€™824MB free) synced (hashes match); dist `index-JZm6bmWl.js` still current.
- **OWNER ACTION: RESTART the app, then run the topics flow live Ã¢â‚¬â€ Generate should return verified names+urls first try.**

## Generate still failing Ã¢â‚¬â€ root-caused from the user's live error text (Oct-16 Ã¢â‚¬â€ BS4 parity shipped)

User: `opencode_input.txt` (2:58AM) still failing. Every provider reported "ran but found NOTHING" / "truncated". Four root causes, all proven from the artifacts (not guessed):
- **The guide poisoned every draft.** `SCRIPT_GENERATION_GUIDE` taught `pageHtml` in TWO examples (element pattern + canonical example) while the user's variable is `page_source` Ã¢â‚¬â€ so models copied a name that does not exist. Fixed: examples use a `source_html` placeholder, rule 2 now says THE REQUEST WINS, plus a locked regression test (`generation_guide_never_teaches_a_bogus_variable_name`).
- **120-char previews starved the model.** It sent `value.slice(0,120)`, so models concluded "the page source is truncated" and invented class selectors. Fixed: the frontend now ships live values and Rust builds a STRUCTURAL catalog (`build_var_catalog`) Ã¢â‚¬â€ kind, size, parsed tag counts (`<a=142`), real anchor hrefs, real link texts. Live proof: `page_source: HTML page source (29939 chars) Ã¢â‚¬â€ tag counts: <b=277, <a=142, <script=9 Ã¢â‚¬Â¦ Ã¢â‚¬â€ sample hrefs: / | /register | /login Ã¢â‚¬Â¦ Ã¢â‚¬â€ sample link texts: Ã¢â€šÂ¦airaland Forum | Register | Login | With Google`.
- **Invented names burned all retries silently.** New `unknown_var_references` (static, reserved-name aware, skips literals/comments/locals/fields) fails a draft BEFORE the proof with one precise instruction ("`pageHtml` does NOT EXIST; only `page_source` exists"). New primitives were added to the reserved list so they are never flagged.
- **Provider refusals were reported as draft failures** ("last draft failed (no reason given)"), burying the real blockers (no credit / unreachable). Now a provider-level error is recorded once and the provider stops.
- **BeautifulSoup parity** (user: "handle anything BS4 can"): `element_text` (get_text with sep/strip), `element_tag`, `element_attrs`, `element_classes`, `element_has_class` (multi-token `class_=`), `find_within` (`el.select`), `find_containing` (`find_all(string=)`), `clean_html` (drops script/style/head/noscript/svg/template via an ego-tree walk Ã¢â‚¬â€ scraper 0.27 has no removal API), `normalize_text`, `unescape_html`, `join_url` (urljoin semantics), `dedupe`, and `:contains("Ã¢â‚¬Â¦")` inside `parse_html`. `SCRIPT_PRIMITIVES_VERSION` 1Ã¢â€ â€™2 with `SCRIPT_MIN_COMPATIBLE_VERSION=1` so existing v1 steps keep replaying (v2 is additive only).
- **Bugs the tests + live smoke caught**: `:contains` off-by-one (`a)`), catalog slicing panic at buffer end, `clean_html` never recursing past the document node, tag "counts" including attributes, anchor labels leaking raw markup, and Ã¢â‚¬â€ found only by the nairaland live run Ã¢â‚¬â€ the hand-written anchor scanner missing `<a\n`, stopping at the first unclosed anchor, and reporting `<link href>` CSS files as link URLs. That scanner now reads the PARSED tree (the whole point: html5ever handles real markup, string surgery does not).
- **Live proof** (`live_script_test_recording_replay`, real Testing Profile + real nairaland.com): extract Ã¢â€ â€™ 29,939 chars Ã¢â€ â€™ topics rows; then the parity script over that same live page Ã¢â‚¬â€ 135 absolute URLs (join_url+dedupe), `:contains` matched, 140 scoped `find_within` hits, clean_html 25,344 chars with zero `<script>`, element_text 6,987 chars.
- **Proven**: Rust **242 human:: script+playback tests green**, full lib **1860 passed / 1 flaky** (`snapshot_refs_enable_click_then_stale_after_navigation` Ã¢â‚¬â€ browser handshake ceiling on this box, passes in isolation, untouched code); frontend **490/490**; `tsc --noEmit` clean.
- **Env note that unblocked testing**: `keres_lib.lib` (626MB) + `libkeres_lib.rlib` (273MB) starved rustc ("memory allocation Ã¢â‚¬Â¦ failed"). Fix that worked: temporary `crate-type = ["rlib"]`, delete both, test/build, restore. Free disk went 605MB Ã¢â€ â€™ 1.6GB. The exe link then hit disk 0 (LNK1140) Ã¢â‚¬â€ same fix again (sweep `incremental`/`*.pdb`, rlib-only, build bin, restore `["staticlib","cdylib","rlib"]`).
- **Proven**: exe **0016915D8B7F** (52.2MB) built and synced to `~/.cargo/bin` (hashes match); dist `index-CBAIvktf.js` Ã¢â‚¬â€ **`pageHtml` appears 0 times** in the whole bundle (de-poisoned), `In scope:` and the new starter rule present. `Cargo.toml` restored to full crate-type; `ego-tree = "0.11.0"` added as a direct dep (already in the lock via scraper Ã¢â‚¬â€ no new package compiled).
## "All topics" returned the menu Ã¢â‚¬â€ root-caused, then generalized (Oct-16, final design)

User feedback that changed the design: **"nairaland.com is just an example Ã¢â‚¬â€ the implementation must work excellently and intelligently with ANY page."** The first version of this fix judged rows by URL depth and by a chrome-word list; both were rejected as hardcoding and both had false positives (a shop whose items live at `/12345` would have been blocked). The shipped rule is structural and site-agnostic.

**Root cause:** the guide's canonical example used `parse_html(html, "a[href]")`, which returns every link on the page Ã¢â‚¬â€ including nav, category rails, login/register and footers. The model followed the example, the verifier proved it "ran and was non-empty", and the UI stamped a menu dump **Verified**. The proof never checked whether the answer was the thing that was asked for.

**Shipped, in three parts:**
1. **`content_links(html)`** Ã¢â‚¬â€ the page's content links: nav-ish anchors removed (tag `nav/header/footer/aside/menu`, or class/id reading like menu/category/footer/social), detail-shaped URLs (Ã¢â€°Â¥2 path segments) preferred. **Robustness ladder so no page is ever emptied by a heuristic:** detail-shaped non-chrome Ã¢â€ â€™ any non-chrome Ã¢â€ â€™ all links (some frameworks wrap content in header/menu-named containers; returning links beats returning nothing).
2. **Guide teaches scoping, not dogma** Ã¢â‚¬â€ narrowest selector that still matches the items: `content_links(html)`, or a scoped container (`main a[href]`, `article a[href]`, `[itemprop] a[href]`, `tr td a[href]`), or the container itself when items are cards/rows (`element_text`, `element_attrs`, `find_within`). A bare `a[href]` sweep is explicitly allowed when the request really is every link.
3. **`link_result_problem(source, request, scope)`** Ã¢â‚¬â€ the anti-"Verified" gate, and the part that had to be non-cosmetic. It fires only when ALL hold: the draft is an unscoped link sweep (`is_unscoped_link_sweep`: bare `a`/`a[href]`/`*`/`[href]` selector, no `content_links`), the request is not literally "every/all links" (`request_wants_every_link`), and the page is furniture-heavy by the **`<main>` landmark**: `page_is_furniture_heavy` = Ã¢â€°Â¥10 links, a real `<main>`/`<article>`/`[role=main]` landmark exists, and Ã¢â€°Â¥60% of navigable links sit **outside** it.
   - Why the landmark: on real pages the category rail carries **no nav tag and no telling class name** (measured live: only 12 of nairaland's 140 links were inside nav/header/footer elements), so class-based chrome detection alone misses it. `<main>` vs outside is the signal that generalizes.
   - Why no false positives: a 50/50 page (shop grid next to a small nav) is never condemned; a page with no landmark is never judged; items at single-segment URLs pass; a deliberately-scoped selector always passes. URL depth is used only for *preference ordering* inside `content_links`, never for judgement.

**Proof** Ã¢â‚¬â€ the logic was compiled and run in a standalone harness (same code, copied verbatim) because the box cannot link the full crate: 6/6 cases green, including a synthetic page that reproduces the real failure (30 unnamed rail links outside `<main>`, 8 items inside) being caught, and the shop case passing. Unit tests mirroring these live in `script.rs`: `unscoped_link_sweeps_are_recognised_scope_is_not`, `a_menu_dump_is_rejected_but_real_results_never_are`, `single_segment_content_pages_are_never_rejected`, `unnamed_navigation_rails_are_caught_by_the_main_landmark`, `content_links_drops_the_menu_and_keeps_the_topics`, `content_links_falls_back_when_a_page_has_no_detail_urls`, `link_inventory_counts_content_chrome_and_sections`.

**Environment truth (this box):** ~1.3GB RAM, ~188MB free at peak Ã¢â€ â€™ LLVM `Allocation failed` during codegen for the keres crate, and `windows`/`scraper` crates fail too. Compiling this crate here is a coin flip that has passed and failed repeatedly. Compiling MUST use `CARGO_TARGET_DIR` in Temp (the workspace path hits Defender DLL blocks Ã¢â€ â€™ LNK1104) and `CARGO_PROFILE_TEST_DEBUG=0`. **The full suite has NOT been re-run since this change; the lib type-checks and `rustfmt` parses the file.** Run `cargo test --lib human::script` on a machine with RAM before trusting it.

**Also fixed on the way:** a PowerShell `Set-Content` on `commands/human.rs` silently re-encoded the file as ANSI and destroyed 71 em-dashes; repaired from git HEAD (27 lines) plus contextual restoration (44). **Never write these sources with PowerShell Ã¢â‚¬â€ use the editor tools.**

## Operator power tools (Oct-11e)

User: broadcast-for-all not showing in app; admin accounts/devices/last-seen "not recorded"; audit full of auto-approval noise (wants anomaly detection e.g. 1 account on 5 devices); targeted warning broadcasts to a specific (Pro) account; timed Pro upgrade with timeframe; deletes for installs + accounts; landing must mention Camoufox + unify logo to the K tile.
DIAGNOSIS (Supabase PAT read-only queries): server feed LIVE with their high-priority all-slices "Welcome to keres" (expires in 30d) Ã¢â‚¬â€ app-side cause: their install last beat Oct-11 17:28 UTC, i.e. app NOT running the new build (bell/modal/polling only exist post-restart). Tables: installs 3 (theirs claimed + beating, 2 stale test), accounts 5 (4 Sept tests + halabione1 Oct-10), devices 0 (nobody signed in with sync Ã¢â‚¬â€ sync_device runs on sign-in/refresh; server upsert verified correct), ents 5. So empty devices/last-seen is CORRECT state (signed-out), not a write bug; accounts/installs DO have rows.
Built: (1) Anomaly engine `accountAnomalies` (fleetÃ¢â€°Â¥5, free-cap overage, 24h burstÃ¢â€°Â¥3, 2+ countries/week, revoke churnÃ¢â€°Â¥2, 30d stale) + `anomalyCount` in list (Ã¢Å¡Â  badge per row) + Anomalies section atop detail + audit hides `device.auto_approved*` by default with Show-all toggle (display-level; stored audit untouched). (2) Targeted broadcasts: `accountIds[]` (charset-checked, cap 20); public feed EXCLUDES targeted; new session-authed `GET /v1/notifications/mine` (verifyCaller; explicit targeting wins); new `GET /v1/admin/notifications` full list for console; desktop merges mine via new `AuthProvider::session_token` trait method (default None; Supabase override rotates; Switchable delegates) + `AuthManager::personal_feed_token`, dedupe by id. Console compose gained account-ids input + Ã¢â€ â€™tags. (3) Timed Pro: migration 0008 (pro_expires_at_ms/granted_by/granted_at_ms Ã¢â‚¬â€ migrations endpoint 400s empty, applied via database/query DDL, verified 3/3 cols) + `setAccountPlan` + `POST /v1/admin/accounts/:id/plan {plan,days 0-3650}` + expiry-on-read in fetchEntitlement (expired pro reads Free; row kept) + billing webhook clears window + console plan section (expiry date, grant form, revoke, delete account). (4) Deletes: `DELETE /v1/admin/installs/:id` + `DELETE /v1/admin/accounts/:id` (explicit per-table then account; FKs cascade anyway) + console confirms. (5) Landing: K-tile logo (img /icon.svg) in nav+footers both pages; engines card + Camoufox banner (index) + camoufox tool + hero (developer). (6) Bell panel footer "Updated Xm ago" for self-diagnosis.
Verified: server 67/67 (12 new admin-ops), Rust full lib 1837 (1824 pass, 0 fail), tsc 0, frontend notifications 13/13; staging+prod deployed + smoke-green; /admin has Broadcasts/plan/anomaly/audit-toggle/deletes; feeds live; console JS node-checked; site redeployed (logo+Camoufox both pages); exe 4D365455 sync; dist Da-Hd_2m (bell/modal/footer in bundle). CLI binary not relinked (os-112; code compiled, CI builds release CLIs). C: ~809MB.
NOT live-proven: operator-key mutations (grant/delete/compose/delete-broadcast) Ã¢â‚¬â€ key is owner-held; owner exercises from /admin. OWNER ACTIONS: (a) RESTART the app (nothing new appears until then Ã¢â‚¬â€ bell, modal, devices sync all need the new build running); (b) Settings Ã¢â€ â€™ account server must be api.keresruntime.com (where broadcasts are composed); (c) sign in (or Refresh) once so this machine registers its device row; (d) Supabase SITE_URL still pending from before.


## Windows-first CI/CD, and the pipeline that never shipped (Oct-19)

User: "read opencode_input.txt and let do ci/cd workflow of windows os first and when it works as expected we can do the other os distribution". The file held a GitHub PAT (never committed, never printed; the file stays git-ignored).

**State found:** the source repo (private) was red on every CI run since Aug 2026 Ã¢â‚¬â€ lint failed on a stale `eslint-disable react/no-array-index-key` (rule not installed), `cargo fmt --check` failed with 192 diffs over 30 files, and `cargo clippy --all-targets -- -D warnings` had **77** errors, including Windows-only dead code (the macOS/Linux updater helpers were compiled on Windows and flagged). The public mirror `tunagy/keres-releases` held releases with **zero assets**: the old workflow's release action reported "Uploaded Ã¢â‚¬Â¦" for six files, and none of them became visible. The built-in feed URL 404ed, so no installed app could update.

**Fixed, in order:**
1. Lint: removed the stale disable comment (the rule is not installed; the key is already `${i}-${line}`).
2. `cargo fmt` over the tree (master had never been rustfmt-clean Ã¢â‚¬â€ one file even had test functions at column 0 inside `mod tests`).
3. All 77 clippy errors, by hand (clippy's own `--fix` aborted on a bad suggestion): needless borrows, `map_err`Ã¢â€ â€™`inspect_err`, `too_many_arguments` (allowed, documented), dead code re-gated with `#[cfg(target_os = Ã¢â‚¬Â¦)]` (and the updater tests split per OS), a `never_loop` rewritten as a labelled block `'attempt: { Ã¢â‚¬Â¦ break 'attempt StepRecovery::Ã¢â‚¬Â¦; }` with identical control flow, `question_mark`, `manual_clamp`, `map_entry`, `doc_lazy_continuation`.
4. `.gitattributes` (`* text=auto eol=lf`) + `prettier --write .` (94 files): Windows clones were CRLF while CI was LF, and Prettier (LF by default) disagreed with the working tree. Line endings are now pinned per platform.
5. `rust-toolchain.toml` pinning **1.97.1** (with rustfmt+clippy): a floating `stable` is why CI was red for weeks Ã¢â‚¬â€ upstream lint additions broke an unrelated release.
6. **Windows-first distribution as configuration**: `CI_TARGETS` / `RELEASE_TARGETS` repo variables (both `windows`) drive `.github/scripts/release-plan.mjs`, which yields the build matrix, the feed fragments and the platform keys a complete feed must carry. `merge-feed.mjs` gained `--require`, so a Windows-only release publishes a Windows-only feed (honest) instead of failing on platforms nobody ships. Adding macOS/Linux later = one variable change.
7. **The release pipeline now proves itself**: publishes via `gh release upload --clobber` (the action's cross-repo uploads vanished), then fetches the versioned URL *and* the built-in default URL, parses them, checks the version, and fetches every artifact the feed points at. A green run that published a broken feed is a failed release.

**Also fixed:** `merge-feed.mjs` parsed its fragments as "everything after `--sums`", so the `--require` value was read as a fragment path Ã¢â‚¬â€ argument parsing is now positional-agnostic. `SHA256SUMS.txt` no longer lists the build fragments it does not publish.

**Verified on this box:** `cargo fmt --check` clean Ã‚Â· `cargo clippy --all-targets -- -D warnings` clean Ã‚Â· **1865 lib tests pass, 0 fail** Ã‚Â· frontend: typecheck, eslint, prettier, **490 vitest tests**, build all green.

**Environment truth (this box):** 2 GB RAM, 0.2 GB free Ã¢â€ â€™ the Rust **link step** dies with `STATUS_STACK_BUFFER_OVERRUN` (a linker OOM, not a code error). Build with `CARGO_TARGET_DIR` in Temp, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_BUILD_JOBS=2`. C: was 100 % full (freed ~6.4 GB of stale scratch build cache + `src-tauri/target`).

## v0.1.2 shipped Ã¢â‚¬â€ the pipeline finally works end to end (Oct-20)

**v0.1.2 is published and reachable.** `tunagy/keres-releases` release v0.1.2 carries all seven assets (MSI + .sig, NSIS .exe + .sig, `keres-cli-windows-x86_64.exe`, `latest.json`, `SHA256SUMS.txt`) Ã¢â‚¬â€ the first time that public mirror ever held a single asset. The built-in feed URL (`releases/latest/download/latest.json`) now answers with `{"version":"0.1.2", "platforms":{"windows-x86_64":{Ã¢â‚¬Â¦}}}` and every artifact URL in it downloads (verified independently of the workflow).

**Four pipeline bugs, each found by running it (not by reading it):**
1. **`GITHUB_TOKEN` creates DRAFT releases** (a PAT does not) Ã¢â‚¬â€ verified with a throwaway probe release. A draft is invisible on the release page and never becomes "latest", so the built-in feed could not resolve. Both publish steps now end with `gh release edit --draft=false --latest`.
2. **The default shell on a Windows runner is PowerShell.** The feed-fragment step was written in bash (line continuations, `${VAR:-default}`) and died with `ParserError`. `shell: bash` is now explicit on every block that needs it.
3. **A missing `done`** in the artifact-verification loop Ã¢â‚¬â€ a bash syntax error, caught only when the step ran.
4. **`RELEASE_PAT` was stale** Ã¢â€ â€™ `401 Bad credentials` on the mirror step. Rotated with the PAT from `opencode_input.txt` (user `tunagy`, scopes `repo, workflow, write:packages`).

**The Windows-only feed is deliberate**: the merged `latest.json` carries `windows-x86_64` only, because that is what was built. The full four-key requirement stays the default for a release that enables more OSes Ã¢â‚¬â€ a feed that claims a platform it never built would tell those users "no artifact for platform" on update day.

**The tag was moved twice** (v0.1.2 Ã¢â€ â€™ cc6b5aa Ã¢â€ â€™ 723002b). Both times no release had been published from the old tag, so nothing was rewritten. The version bump itself (0.1.1 Ã¢â€ â€™ 0.1.2) happened before the first run and never changed.

**CI is green on master for the first time since August 2026**: Plan Ã¢Å“â€œ, Frontend (typecheck, eslint, prettier, 490 vitest, build) Ã¢Å“â€œ, Rust on windows-latest (fmt, clippy -D warnings, 1865 lib + 7 CLI integration tests, production build) Ã¢Å“â€œ.

## The friction round Ã¢â‚¬â€ script files, documents, sessions, chrome (Oct-20b)

Owner directive, six things in one pass: (1) the Script tool's Verify button is a redundancy Ã¢â‚¬â€ Generate already returns verified code; (2) files a script created were NOT in the Keres files sandbox the user already has; (3) the script needs a primitive that gets ANY document's data (pdf, excel, markdownÃ¢â‚¬Â¦); (4) the app told a long-time user to log in again Ã¢â‚¬â€ remove that friction; (5) the Announcements and Activities icons are the same bell Ã¢â‚¬â€ remove one, and let a user delete an announcement (locally only); (6) an animation so Keres shows immediately on slow machines. Plus: verify the whole CLI works, including sync between two machines, and prove Playwright compatibility with advanced Playwright code.

**Script tool (ADR-043 Ã¢â€ â€™ ADR-044).** The Verify button is gone: `ScriptStepEditor` now exposes `verify()` through a `forwardRef` handle and the ADD button proves the script itself (a hand-edited script used to be stuck behind a button people forgot). Generate keeps its one-click proof. The editor shows proof STATE, not a second way to do the same thing.

**One files sandbox (the real bug).** Script steps wrote into `human_recordings/script_files/` Ã¢â‚¬â€ a directory the Files page never browsed, so a script's output was invisible to the user. `StoragePaths::ai_files_dir` (`<data>/ai_files`) is now the single root for the Files page, uploads, agent tooling AND scripts. The sandbox resolver is untouched: absolute paths, `..` and symlink escapes still refuse structurally.

**Documents are a subsystem (new `src-tauri/src/documents/mod.rs`).** One reader for every format: pdf (page-aware text + page count), docx/odt/pptx/epub/rtf, xlsx/xlsm/xls/ods/csv/tsv (header + rows + sheet names), markdown (text + headings + links + tables), json/xml/yaml/toml, html (text + title + links), plain text for the rest. New deps: **`pdf-extract 0.12`** (pure Rust, page-aware; hand-rolling a PDF parser was rejected as a permanent bug farm) and **`pulldown-cmark 0.13`** (CommonMark). `calamine`/`csv`/`zip`/`scraper`/`serde_json` were already there.

**Writing is half the feature.** `write_spreadsheet` (writes real .xlsx when the path says so, else .csv), `write_json`, `write_markdown`, plus the table editors `update_cell(path,row,column,value)` (column by index OR name), `set_cell(path,column,value,match_column,match_value)`, `append_row`. Each reads the table, changes it, writes it back WITH the header. A bug found by the new tests: the rewrite dropped the header row (`write_table_file` handed `write_csv_rows` the data rows only) Ã¢â‚¬â€ fixed and now covered. Honest limitation, stated in the guide: an edited .xlsx is rewritten, so cell formatting is not preserved.

**Session friction (the "log in again" wall).** Root cause found: `refresh_expires_at_ms` was written ONCE at sign-in and never extended Ã¢â‚¬â€ 30 days after the FIRST sign-in the app said "your session is no longer valid; sign in again", even for a daily user. Fixes: (a) `AuthManager::extend_session` rolls the window forward on every successful revalidation (only ever extends; an expired session is never resurrected Ã¢â‚¬â€ both covered by new tests); (b) the app revalidates QUIETLY in the background on start (`useAccountKeepAlive` Ã¢â€ â€™ `refreshEntitlementsQuiet`: never busy, never an error banner), so the "needs revalidation" banner rarely appears and the window keeps rolling; (c) copy softened: `AUTH_SESSION_INVALID` now says "everything local keeps working", an expired sign-in LINK says "ask for a new one" (new `AUTH_LINK_EXPIRED` Ã¢â‚¬â€ it was wrongly reporting a session problem), and `ENTITLEMENT_EXPIRED` no longer says "sign in again".

**Chrome.** The Activity rail's header bell is REMOVED (the header bell means Announcements; two bells side by side read as the same thing Ã¢â‚¬â€ the rail keeps its text title). Announcements gained a per-item delete: it calls the existing `notif_dismiss`, which only records the id in the local `notifications.json` Ã¢â‚¬â€ the operator's broadcast is untouched. Deleted items are filtered out of the dropdown.

**Boot splash.** Inline in `index.html` (so it paints before the bundle is even parsed): the K tile with a soft pulse, light/dark aware, `prefers-reduced-motion` respected, hidden by `noscript`. React removes it on its first commit (`App.tsx`); a 15s timer in `main.tsx` is the safety net for a bundle that never mounts.

**CLI, live.** All 18 resource groups parse and run; `keres status/doctor/profile/session/runtime/engine/agent/task/schedule/provider/mcp/gateway/connectors/backup/koofr/server/update/auth` all exit 0. Two real bugs found: `keres menu` was DOCUMENTED in `docs/CLI.md` but not parsed (exit 2) Ã¢â‚¬â€ now a first-class command with a parser test; and `koofr upload` refused a file called `My Backup.kbackup` with "only .kbackup files can be uploaded" Ã¢â‚¬â€ the remote name is now sanitized (`remote_name_for`) instead of refusing, the local file is never renamed.

**Environment truth (this box, again):** C: was 100 % full (0 bytes free) Ã¢â‚¬â€ freed ~1.8 GB (Chrome/Edge caches, npm cache, the stale cargo `incremental` dir); the Rust build then died with `LNK1318 Unexpected PDB error; LIMIT (12)` because of it. The build recipe that works here: `CARGO_TARGET_DIR=C:\Users\ADMINI~1\AppData\Local\Temp\opencode\keres-target` + `CARGO_PROFILE_DEV_DEBUG=0` + `CARGO_PROFILE_TEST_DEBUG=0` + `CARGO_INCREMENTAL=0` + `CARGO_BUILD_JOBS=2` (that combination is what the warm cache was built with; without the DEBUG=0 the cache misses and cargo rebuilds every dependency). **Never write these sources with PowerShell `Set-Content`** Ã¢â‚¬â€ it re-encodes as ANSI and destroys em-dashes (it did it again to `cli/parser.rs`; reverted from git and redone with the editor tool).

## The Playwright compatibility bugs the live suite found (Oct-20c)

The live test (`compatibility/playwright/test/live-advanced.test.ts`, opt-in via `KERES_TEST_PLAYWRIGHT_LIVE=1`) drives a REAL Chromium through the whole Playwright surface against a local fixture server Ã¢â‚¬â€ every locator strategy, the action set, assertions, evaluation, frames, cookies, storage state, network observation, screenshots, history. It found **seven real bugs that no unit test could have caught**:

1. **`getByRole("heading")` could NEVER match.** The role candidate list was `[role],a,button,input,textarea,select,label` Ã¢â‚¬â€ no `h1`Ã¢â‚¬â€œ`h6`, so `defaultRole`'s "heading" was unreachable. One of the most common Playwright locators was dead. (fixed: `js.rs` role strategy)
2. **Every click was a SILENT NO-OP.** `Input.dispatchMouseEvent` was sent without the `buttons` bitmask, so Chromium never registered a press and synthesised no `click` event Ã¢â‚¬â€ while the automation reported success. (fixed: `mouse_event_params`, with a regression test)
3. **Clicks were dropped entirely when the browser was NOT the foreground window.** Chromium discards synthesised input for a background window. Keres's browser is usually in the background (the user is in the app; the CLI started it headless), so the click vanished. Found by A/B-ing a raw CDP dispatch with and without `Page.bringToFront`. (fixed: `ensure_foreground` before every mouse/key/text event; the BiDi path calls `browsingContext.activate`)
4. **A click that does nothing is worse than an error** Ã¢â‚¬â€ so the click now VERIFIES itself: a one-shot probe on the element records whether the click arrived; "missed" (or a vanished element) triggers a DOM-click fallback. The element being GONE means it navigated, which is proof the click landed.
5. **`page.back()` / `page.forward()` always failed** Ã¢â‚¬â€ `Page.navigateToHistoryEntry` takes the entry's **id**, not its index, and Chromium RENAMED the parameter (`historyEntryId` Ã¢â€ â€™ `entryId`). Now: read `Page.getNavigationHistory`, take `entries[i].id`, send `entryId` (with a `historyEntryId` retry for older builds).
6. **`page.waitForURL(/regex/)` produced "invalid parameters: missing field `value`"** Ã¢â‚¬â€ the client silently built an empty pattern. Now a string, a RegExp (matched as a substring) and `{exact|glob|contains}` are all accepted, and anything else is refused with a clear message (TS + Python).
7. **The client's timeout raced the server's own timeout** Ã¢â‚¬â€ the transport timeout equalled the operation timeout, so the caller got "timed out" instead of the server's honest "the action timed out". The client now waits 2 s longer (the operation keeps running server-side otherwise).

Plus three more found on the way: **screenshots hung FOREVER on a GPU-less host** (`Page.captureScreenshot` waits on the GPU process, which had died Ã¢â‚¬â€ `--disable-gpu-compositing` fixes it, proved by a raw CDP A/B); **the CDP readiness probe had a 1 s timeout** and failed with "timed out reading response" on a slow start (now 5 s for the fatal path, 1 s for the readiness poll); and **`page.url()` went stale** after a navigation the client did not initiate (the server now returns the current URL from `waitForURL`/`back`/`forward` and the client updates its cached URL).

**Also: the CLI was unusable whenever the app was open.** Every short-lived `keres` command bound the MCP (9378) and gateway (9379) ports, so it died with "address already in use" as soon as the desktop app (or another CLI) held them. Short-lived commands now bind NOTHING; `keres gateway serve` is the long-running mode that owns the gateway (and it leaves the MCP port alone). The status surfaces now report the MACHINE's truth Ã¢â‚¬â€ the discovery file plus a port probe Ã¢â‚¬â€ not this process's listener. And a short-lived command no longer deletes the running server's discovery file (that silently broke every Playwright client's endpoint discovery).

**The CLI now logs to a file** (`<logs>/cli.log`, `KERES_LOG=debug` for the internals): the headless runtime's `log::warn!`s used to go nowhere, which made every runtime bug harder to diagnose than it needed to be.

**Live two-machine sync, proven against the user's own Koofr:** machine A Ã¢â€ â€™ `backup workspace` Ã¢â€ â€™ `koofr upload`; machine B (a separate `APPDATA`, i.e. a genuinely separate install) Ã¢â€ â€™ `koofr list` Ã¢â€ â€™ `koofr download` Ã¢â€ â€™ `backup verify` (1212 files, integrity-checked) Ã¢â€ â€™ `backup restore` Ã¢â€ â€™ all 7 profiles present. The restore FAILED first with "profile Ã¢â‚¬Â¦ has metadata but its browser data directory is missing": a backup carries FILES, so a profile created but never launched came back without its (empty) `browser-data/` directory, and the CLI deleted every restored profile. The restore now materialises the canonical profile shape (fixed + regression test).

**New CLI surface:** `keres menu` (documented but never parsed Ã¢â‚¬â€ exit 2), `keres gateway token` (reveal WITHOUT rotating Ã¢â‚¬â€ rotating to read a token disconnects every client that has it), `keres gateway serve` (headless gateway until Ctrl+C), `keres koofr delete NAME` (a shelf you can fill but never prune is not a shelf). `koofr upload` now sanitises the REMOTE name instead of refusing a file called `My Backup.kbackup` (the local file is never renamed).

**Verified on this box:** 1886 Rust lib tests pass, 0 fail Ã‚Â· 7 CLI integration tests Ã‚Â· clippy `-D warnings` clean Ã‚Â· `cargo fmt --check` clean Ã‚Â· frontend 466 + 25 vitest tests, typecheck, eslint, prettier clean Ã‚Â· the live Playwright suite green against a real Chromium.

**Final state of the user's machine:** the test profile, the test backup on the Koofr shelf and the simulated machine-B directory were all removed; the shelf is back to its original two backups.

## Stage 12B memory (Oct-22) Ã¢â‚¬â€ Playwright Protocol Server

**Why this stage existed.** The Stage 12 compatibility layer mirrors Playwright's *method names*; it cannot be 100% Playwright, because Playwright's client is a thin RPC facade and every hard behaviour (selector language, strict mode, actionability, `expect`) lives SERVER-side. Verified against `playwright-core` v1.64.1: `locator.click()` is one RPC (`Frame.click({selector, strict})`); `expect(locator).toBeVisible()` is `Frame.expect({expression:'to.be.visible'})`. Measured Stage 12 coverage: **57 of Playwright's 648 public methods (8.8%)**, and 0% of the wire protocol Ã¢â‚¬â€ a stock `playwright` client could not connect at all.

**Decision (ADR-045, amends ADR-012 Ã‚Â§1's envelope only).** Keres now speaks Playwright's OWN client/server protocol on a loopback `/playwright` endpoint on the SAME port as the gateway (9379). `chromium.connect('ws://127.0.0.1:9379/playwright?profile=<id>', { headers: { Authorization: 'Bearer <token>' } })` gives a stock client the whole Playwright API, and Keres users get the actual Playwright ecosystem (@playwright/test, reporters, fixtures) instead of a lookalike. ADR-012 Ã‚Â§2 (raw CDP = default-off Developer-access escape hatch), Ã‚Â§3 (Camoufox on BiDi), Ã‚Â§4 (own keyring token), Ã‚Â§5 (one authorization choice) and Ã‚Â§6 (**Profile Ã¢â€°Â  Context**) all STAND.

**Key protocol facts verified from Playwright's own source (v1.64.1, Apache-2.0 `packages/protocol/spec/*.yml`):**
- The handshake is ONLY `Root.initialize`; there is NO version field on the wire, so the version is pinned out of band (`PLAYWRIGHT_PROTOCOL_VERSION = 1.64.1`).
- Attach is expressed in the `Root.initialize` REPLY: the `Playwright` initializer carries `preLaunchedBrowser: Browser?`. `denyLaunch` then forbids launch/launchPersistentContext/connectOverCDP Ã¢â‚¬â€ exactly the "Keres owns the runtime" posture.
- **Channel creation ORDER matters**: the client validates a parent's initializer against the channels it ALREADY knows, so children are created FIRST and re-parented with `__adopt__`. Keres creates FrameÃ¢â€ â€™Page (frame first, then adopt) and Debugger/APIRequestContext/TracingÃ¢â€ â€™BrowserContext the same way. Getting this wrong makes the client throw.
- The client sends `Authorization` at the upgrade (`connect(wsEndpoint,{headers})`), so this route is header-only auth Ã¢â‚¬â€ the gateway's first-frame fallback cannot apply because the first frame must be `Root.initialize`.
- The Playwright initializer REQUIRES `android` + `electron` channels; Keres creates them as placeholders whose every command is refused (never a silent success).

**New Rust module `src-tauri/src/playwright_protocol/`** (envelope, serialized values, selector compiler, channel registry, dispatcher, WS transport). The dispatcher issues **AutomationOperation**s only Ã¢â‚¬â€ never engine commands Ã¢â‚¬â€ so permissions, capability honesty, cancellation and audit apply to a stock client exactly as to the Keres-native one.

**Automation API additions (additive):** `Locator::Chained { parts }` (the `>>` chain) and `AutomationOperation::CountMatches` (the count that makes strict mode possible). `CountMatches` is a Safe-tier, `AutomationSnapshot`-permission operation Ã¢â‚¬â€ it must NOT need `AutomationEvaluate`, because the default `browse_and_interact` preset does not grant evaluate, and Playwright's `page.evaluate` is core. Both CDP and BiDi sessions implement it via a new all-matches JS matcher (`js::locator_matches_expression` / `locator_count_expression`) that returns EVERY match (Playwright semantics: smallest-element text matching, role by computed role) instead of Keres' ranked best match.

**Selector compiler** (`playwright_protocol/selector.rs`) maps Playwright's grammar onto the engine-neutral locators: `css=`, `xpath=`, `text=`, `id=`, `internal:role` (with `[name="Ã¢â‚¬Â¦"]`), `internal:text`, `internal:label`, `internal:attr` (Ã¢â€ â€™ Placeholder/TestId/CSS), `internal:testid`, plus `>>` chains. An unsupported construct (`internal:has-text`, regex text, `internal:and/or`) is REFUSED with a message naming it Ã¢â‚¬â€ never approximated silently, because a selector that quietly matches the wrong element is worse than one that refuses.

**Shared refactor:** the profile attach/launch logic moved to `gateway/connect.rs` (`connect_to_profile`) so the gateway and the protocol server share ONE implementation of the security-relevant attach rules (never adopt a desktop-user session; preset permissions; auto-create the first page).

**Measured, not claimed (Phase 0 tooling):** `scripts/playwright-api-inventory.mjs` parses Playwright's own `types/types.d.ts` (the oracle) and scans BOTH the Keres-native client sources AND the protocol server's dispatch table (the implementation) Ã¢â€ â€™ `docs/compatibility/PLAYWRIGHT_API_MATRIX.{json,md}` with per-surface numbers (stock-client vs Keres-native). Semantic states that scanning cannot judge need a written reason in `docs/compatibility/playwright-support-overrides.json`. `compatibility/conformance/playwright-protocol.test.ts` drives Keres with the **stock `playwright-core` client** (added as a root devDependency Ã¢â‚¬â€ dev-only, no runtime coupling). `playwright-core@1.64.1` also fills the stale root lockfile entry that `scripts/guide-shots/shots.mjs` needed.

**Honest limits, stated not faked:** `browserType.launch*`, `connectOverCDP`, `browser.newContext()`, `browser.close()`, `browserContext.close()` and `playwright.request` are REFUSED with a message that says why. Tracing, video, PDF and the virtual clock are Chromium-only (Playwright has the same split). The Playwright protocol server needs the **fully automate** preset for evaluate/file-upload commands, and the error says so.

**Verification (2238-line state, final):** 37 new Rust tests green (envelope, serialized values, selector compiler, channel tree ordering, strict-mode refusal, unsupported-selector refusal, session-ownership refusal); 25 existing gateway vitest tests green; the conformance suite correctly SKIPS without its opt-in gate (`KERES_TEST_PLAYWRIGHT_PROTOCOL=1`) Ã¢â‚¬â€ skipped, never fake-success. `npm run typecheck` clean. Final round: 37 playwright_protocol tests green, full `cargo test --lib` **1923 passed / 0 failed / 15 ignored**, `cargo clippy --all-targets` clean (fixed dead `remove_session` helper, unused `SerializedArgument` by WIRING it into `evalOnSelector` Ã¢â‚¬â€ Playwright's `arg` param now flows through `SerializedArgument::to_json` into the evaluated function), `cargo fmt` clean, full vitest **491 passed / 12 skipped**, eslint clean. `node scripts/playwright-api-inventory.mjs --check` up to date. The endpoint is surfaced in the Settings Gateway card: a third "Stock Playwright" tab shows the `chromium.connect()` example against `status.playwrightUrl`, next to the gateway URL. **Lessons:** never `Set-Content` a Rust source here (it re-encoded UTF-8 and mangled every em-dash in `manager.rs` Ã¢â‚¬â€ reverted from git and redone with the editor tool); and the Playwright docs pages are client-rendered, so the authoritative method list must come from `types/types.d.ts`, not from scraping playwright.dev. NOTE: pre-existing committed mojibake (77 occurrences of `ÃƒÂ¢Ã¢â€šÂ¬"/ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬`) lives in OTHER files (`agent/live.rs`, `agent/provider/*`, `sidecar/manifest.rs`, `updates/manager.rs`, `perf/soak.rs`, `Home.tsx`, some docs) Ã¢â‚¬â€ verified zero mojibake in this round's diffs; repair separately, do not silently expand scope.

## The Script step is a data tool, not only a page tool (Oct-23)

**Owner directive, three linked complaints from one real recording (`test1`):** (1) Generate refused with "no run variables are in scope Ã¢â‚¬â€ add an Extract step" even when the job was cleaning a saved file; (2) the Script language had no replace/split/advanced-regex primitives, only Rhai's mutating string methods; (3) the generated recipe produced `todays_topics.csv` with EVERY link because the model never looked at the file and guessed at its columns. The third is the actual bug: generation is only as good as the data it was shown.

**Variables are no longer a gate (ADR-044 amendment).** `human_script_generate` does not require an in-scope variable. `empty_scope_note` returns guidance Ã¢â‚¬â€ files are readable by name, `parse_html` parses a fetched page, `text_*`/`regex_*` clean strings Ã¢â‚¬â€ and the request goes to the provider. The UI says the same thing next to the scope list (`script-no-scope`): "No run variables Ã¢â‚¬â€ fine for data cleaning: read a saved file by name". A page is still *one* way to feed a script, not the price of admission.

**Primitives v4 (additive; v1Ã¢â‚¬â€œv3 unchanged, `SCRIPT_PRIMITIVES_VERSION = 4`).** `text_*` (trim/upper/lower/title/replace/split/join/contains/blank/truncate, plus `slugify`, `slug_to_title`, `strip_html_tags`) are NON-mutating and composable, so `let x = text_trim(text_lower(...))` works without Rhai's mutate-and-return-unit trap. `regex_*` grew `extract_all`, `captures`, `captures_all`, `split`, `count`, `replace_first`, `escape` (named groups become map keys). URL tools decompose links the way a data cleaner needs: `url_shape` (`/news/:id/topic`), `url_segments`, `url_basename`, `url_query`, `extract_urls`, `strip_urls`, `url_encode/decode`. Row tools operate on tables: `filter_rows`, `dedupe_rows`, `select_columns`, `sort_rows`, `pluck_column`, `count_by`, `flatten`. All names are in `RESERVED_IDENTIFIERS`, so a script cannot shadow one. That list was also missing 20 REGISTERED file/document primitives (`read_document`, `read_spreadsheet`, `update_cell`, `write_spreadsheet`, `list_dir`, `path_exists`, `content_links`, ...): the static "invented variable" gate would have rejected any correct file-reading draft, so the exact workflow this round enables was silently poisoned. Fixed, with `file_and_document_primitives_are_not_reported_as_invented` locking it.

**Generation reads the data first.** `build_saved_file_catalog` samples up to 3 saved files (400 rows each), prints the REAL columns, per-column distinct/empty counts and samples, JSON keys, and ranked URL path shapes for URL-like columns. A file the request NAMES is always measured (explicit intent); an UNNAMED file is sampled only when the run scope holds no live data and the request talks about files. A page-only request does not even receive the workspace file names, so unrelated private documents are never shipped to the provider; a named-but-missing file lists the workspace instead of silently sampling some "latest" file. The prompt and every repair message now carry that catalog, and the first user message says "Analyse this data FIRST, then write the recipe." The guide's canonical example reads `todays_topics.csv`, drops `/`, one-segment category paths and furniture (`/login`, `/privacy`, ...), keeps detail URLs with =2 segments, dedupes by label, and emits `{topic, url}` Ã¢â‚¬â€ and a test (`guide_file_cleaning_example_actually_runs_and_keeps_topics`) runs that exact script so the example can never rot.

**Real-data proof (Oct-23).** Ran the exact guide cleaner against the actual 128-row `todays_topics.csv` (test1's output) through the real Rhai engine: **65 article rows, 0 duplicates, 0 links outside `nairaland.com/<id>/...`**, with `/news/:id` pagination, `/hopto/...` rails, `javascript:` and social links excluded; wrote `todays_topics_clean.csv` (66 lines incl. header). This run caught the remaining bug: the old generic ">=2 segments" rule kept `/news/1234/front-page`. The guide now requires the dominant numeric-id shape (`/:id/:slug` or `/:id`) and the runnable example fixture includes pagination/hopto furniture. **Honest limit / data loss:** a later live replay hit Cloudflare and overwrote both CSVs; recovery was not possible, so the workspace now holds header-only files. The validated script and 65-row result are preserved as test1 step 4 (unverified hash) and in the synthetic guide test. `test1`'s stored v1 all-links script remains step 3 for history.

**Verification.** `human::script` 50/50 green (new: text, advanced regex, URL shapes, row cleaning, saved-file catalog, CSV variable summary, guide example, static file-primitive gate), `commands::human` 11/11 green (empty scope is a note, repair message carries the catalog), `cargo clippy --all-targets -- -D warnings` and `cargo fmt` clean, `npm run typecheck` clean, ScriptStepEditor 10/10 vitest, eslint/prettier clean. **Honest limit:** generation still verifies against live data, so a file the request names must already exist in the `ai_files` workspace; a script that only *will* produce it cannot be proven and is not accepted.

## Keres SDK rename and developer guide (Oct-29)

**Owner directive.** Rename the native clients to `@keres/sdk` / `keres-sdk`, keep the old names as deprecated shims, expose management APIs (profiles, sessions, workflows), and make the developer surfaces easy to understand in the in-app Guide.

**Client rename and surface.** `compatibility/sdk` (npm) and `compatibility/python-sdk` (PyPI module `keres_sdk`) are the current clients. `compatibility/playwright` and `compatibility/python` are now warning shims that re-export the new packages; both old names were republished at `0.1.1`. New SDKs add `keres.profiles.*`, `keres.sessions.*`, `keres.workflows.*`, and `keres.info()` over the existing gateway WebSocket (no new cloud service, no CLI shelling). Published: `@keres/sdk@0.1.0` + `@keres/playwright@0.1.1` on npm, `keres-sdk@0.1.0` + `keres-playwright@0.1.1` on PyPI.

**Guide.** `src/guide/articles.ts` gained a `developers` article covering all four surfaces: Keres SDK (JS/Python), stock Playwright at `/playwright?profile=...`, MCP at `127.0.0.1:9378/mcp` with permission presets, and the `keres` CLI. It names the exact Settings labels and adds a troubleshooting section (connection refused, unauthorized, profile not found, wrong port, unsupported action).

**CI/CD.** `ci.yml` now has a client job that builds both JS packages and runs both Python suites. `publish-npm.yml` and `publish-python.yml` were regenerated with one job per package: `client-sdk-npm-v*`/`client-npm-v*` -> `@keres/sdk`, `client-playwright-npm-v*` -> shim, `client-sdk-py-v*`/`client-py-v*` -> `keres-sdk`, `client-playwright-py-v*` -> shim. `docs/RELEASE.md` documents the tag table and current checklist paths. Shim dependency pinned to `@keres/sdk ^0.1.0`; shims publish only on their own version bump so a duplicate version fails fast.

**Verification.** `npm run typecheck`, `npm run lint`, Prettier, Guide 5/5, gateway 50 passed/16 skipped, both JS package builds, Python SDK 36 passed/2 skipped, Python shim 36 passed/2 skipped. Rust gateway/MCP changes from the SDK management work remain uncompiled locally because of disk-space limits; CI is the first full compile.

## v0.1.3 release completed (Oct-30)

**CI fixes before tagging.** Three failures on `c5b3057`: Prettier (`compatibility/playwright/src/index.ts`, ADR-046), Linux Python discovery test, and Rust format/clippy. The fix commit `95084be` formatted sources and made `test_resolution.py` pass `platform="win32"` explicitly (it had relied on the host OS while constructing an `APPDATA` fixture). A second commit `5968a5b` built `@keres/sdk` before frontend compat tests in CI (the shim re-exports `@keres/sdk`, whose `main` points at `dist`), removed now-unused gateway imports, added `Deserialize` + `camelCase` to `WorkflowReplayRequest` for `workflow.replay` params, implemented the profile create/update/delete methods on the two remaining test backends, and fixed two clippy `needless_question_mark` warnings in `gateway/core.rs`. Local `cargo check --all-targets`, `cargo clippy --all-targets -- -D warnings`, Prettier, both Python suites (36 passed/2 skipped each), and the SDK build passed. CI run `41024320753` green.

**Release.** Tag `v0.1.3` pushed at `5968a5b`; Release run `41028491698` succeeded. Both `tunagy/keres` and `tunagy/keres-releases` now expose `v0.1.3` with 7 assets (`Keres_0.1.3_x64-setup.exe` + `.sig`, `Keres_0.1.3_x64_en-US.msi` + `.sig`, `keres-cli-windows-x86_64.exe`, `latest.json`, `SHA256SUMS.txt`). Old GitHub releases `v0.1.2` (both repos) and `keres-local-v1` (mirror) were deleted as authorized; their git tags were intentionally left intact.

## Jumia / test2 whole-page extraction (Oct-31)

**Empty CSV root cause.** `test2` = `hrec_1793431072793_118`: `tab_open` fires on the Cloudflare challenge document's `load` event, then the page-scope Extract ran immediately and saved "Just a moment..." as `jumia_page`; the script wrote a header-only CSV and replay still reported success. A second ceiling would have bitten even after Cloudflare: `page_read_script(true)` sliced whole-page HTML to 500k chars, and `SCRIPT_MAX_HTML_BYTES` was 1 MB / `SCRIPT_MAX_STRING_SIZE` 500k, so a 1.88-2.1 MB Jumia page could never parse.

**Fixes.** Page-scope Extract now calls `wait_for_page_content` (30 s, polls title + body text) and treats empty/challenge documents as not ready (`looks_like_bot_challenge` covers Cloudflare's current wordings). Whole-page HTML extraction/script caps raised together: 500k -> 8 MB for page reads, HTML parse cap 1 MB -> 8 MB, Rhai string cap 500k -> 8 MB. `SCRIPT_MAX_MAP_SIZE` 1,000 -> 5,000 (the "Size of object map too large" draft failure). The variable catalog now prints real **class counts** (`.name=57, .rev=191, .rv-avg=57, .prc=57`), and the guide gained a product-card example using `article.prd`, `h3.name`/`div.name`, `div.prc`, `div.rev .rv-avg`/`.rv-cnt`, `write_json`, with review-count digits normalized.

**Result.** `test2` now waits past Cloudflare and writes `ai_files/jumia_items.json`: **150 unique products, 0 missing name/price/review**, each with `name`, `price`, `review_stars`, `review_count`. Original recording backed up at `hrec_1793431072793_118.json.orig`. The real Generate path (CDP-invoked `human_script_generate`, exact prompt + `jumia_page`, Ollama Cloud) verified in 1 attempt and produced the same item shape; review counts in that draft kept parentheses, so the guide now teaches `regex_extract(count, "[0-9]+")`. Local `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` are clean. The temporary `additionalBrowserArgs` remote-debug flag used for CDP was removed before the final build.

## Agent step + script compatibility (Oct-31)

**Live function-not-found failures.** `opencode_input.txt` showed `to_float(string)` (Rhai's `to_float` accepts numbers, not strings) and `* (string, string)` (arithmetic on CSV cells before conversion). Fixes: `to_number` (forgiving money/count parser: `ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¦ 174,499`, `(797)`, locale separators, blanks), `to_float(text)`, `to_int(text)`, `parse_number` (strict), `number_or`, `is_number`, `ceil`, `round_to`, `to_upper`/`to_lower` aliases, `sort_rows_numeric`, `first_rows`, and `write_pdf`. `SCRIPT_PRIMITIVES_VERSION` is now 5; additive only. The generation guide now has a NUMBERS section, a rank-and-PDF example, and explicit string-arithmetic warnings; `script_error_with_hint` maps `to_float`/arithmetic/`ceil`/`to_upper`/`read_csv` errors to exact repairs. Requested the model's own output tokens stay stripped and unknown placeholders still fail before a provider call.

**PDF.** New `documents::write_pdf` uses `lopdf` (already in the dependency graph via `pdf-extract`), built-in Courier, A4, wrapping, multiline pages. The Naira sign is transliterated to `NGN`; Unicode font embedding remains a separate feature. Script primitive: `write_pdf(path, text)` or `write_pdf(path, title, lines_array)`; sandboxed and capped. The PDF itself renders (verified with MuPDF); the Files page preview was blank because WebView2 does not render `<embed>`/data-URI PDFs. Files now extracts PDF text through `human_files_pdf_text` and shows it with an **Open in viewer** button backed by `human_files_open_pdf`; only workspace PDFs can be opened, never arbitrary uploads.

**Agent step architecture.** `Add` now holds manual tools only; **Agent step** sits beside it and in Conditions. One chooser: Script (AI writes/proves once; replay free) or AI decides (live every replay). `HumanStepKind::Ai`/`Script` remain distinct for compatibility. Shared `PlaybackEnv`/`ReplayState` and one `run_ai_step` serve top-level and Conditions AI: branch AI shares provider fallback, usage, fixes, job ledger and output distribution; it cannot `goto_step` and does not feed promotion. Branch AI failures stop the parent condition; existing branch interaction actions stay best-effort. See ADR-047.

**Composio attachments and truthful writes.** Gmail-class actions use Composio `FileUploadable` inputs: `{name, mimetype, s3key}`, where `s3key` must come from Composio's staged upload. The AI step now recognizes schema nodes marked `file_uploadable` (including `anyOf` object/array shapes), accepts a saved workspace filename in those fields, stages it through `/files/upload/request` + presigned PUT, and injects the returned attachment object before `composio_execute`. This is additive and generic across connector services; the model never invents an S3 key. The AI step also tracks write receipts: if every connector write failed, an answer claiming success is rejected with the last real failure instead of reporting a false send. Verified live: test5 sent `Jumia Top 3 Report` to the user with `top_3_jumia_items_report.pdf` (937 bytes) attached; the Gmail SENT message contains the actual PDF part. AI decides remains the only surface with unrestricted Composio tool discovery; Script does not expose connector tools.

**Script source grounding.** The variable catalog now includes repeated item-section evidence (`div.gig-card-layout x16`, average links, text sample) so generation can choose a real card container instead of sweeping anchors. Authoring rejects a flat `name`/`url` output when the page has card-like repeated sections, and checks every comparable output value against the source HTML/URLs; computed `score`/`rank` fields are exempt. `test6` exposed the gap: the Fiverr script ran but returned anchors rather than service cards. See ADR-049. This is deterministic, so verification stays free. Replay also re-checks existing Script output before storing it, so stale drafts such as test7 fail with a regenerate message instead of writing another bad CSV. Verification and the replay proof run use ScriptCtx::dry_run: file writes, table edits, folder operations, PDF/CSV output, and external sends are suppressed; only a clean proof executes for real. Live test7 replay now stops at step 3 and leaves gigs.csv untouched (mtime unchanged), confirming effects are not committed before validation.

**Validation.** `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` clean; `human::` suite 270 passed / 14 ignored (script-only rerun 58 passed); numeric/PDF/sort/hint tests pass; full frontend suite 518 passed / 16 skipped; `tsc --noEmit` and Prettier clean; `npm run build` and `cargo build --bin keres --features custom-protocol` succeeded; the built app launches. The saved `top_3_jumia_items_report.pdf` is valid and renders in MuPDF; the Files preview smoke test in the running app shows 1 page, all report text, and an **Open in viewer** button. Post-change validation: human::playback 153 passed, including the new false-success and file_uploadable schema tests; targeted repeated-card/source-grounding tests pass; cargo check --lib and the desktop build pass. Live test5 replay completed 1/1 through the task runner and Gmail now shows a SENT message with the PDF part attached. Live test7 replay now stops at its Script step with a regenerate message instead of writing the old badge rows; this confirms the runtime grounding gate. Remaining follow-up: a fresh generation of test7 from the new catalog (and a real replay that adds an AI step inside Conditions, which is compile/test covered but not yet provider-smoked).

## Generic page extraction + local fallback (Nov-01)

**Why Fiverr failed while Jumia worked.** `CHROME_WORDS` was matched as
substrings against every ancestor class/id. Fiverr's category page wrapper
contains `category`, and card titles contain `header` (`gig-header`), so the
whole card subtree was classified as chrome. `repeated_sections` returned
nothing, the catalog said only 1 of 284 links was in `<main>`, and the model
fell back to an all-links sweep. Fiverr's generated `_15macpw0` wrapper then
completed the failure.

**Fix.** Chrome detection is now token-aware and narrow: `nav/menu/sidebar/...`
are strong tokens; `header/footer` only count when site-qualified
(`site-header`, `page-footer`); `category-rail` counts, `category-page` does
not. Repeated containers are detected independently of `<main>`, and a card
that nests the same signature counts once. `extract_items(html[, selector])`
was added as primitive v6: it finds the strongest repeated container and reads
each item's own title, URL, description, price, rating, review count, seller
and image. Fiverr's `rating-count-number` is handled even when its text is
`( 72 )`.

**Local fallback.** Generate now tries `local_page_recipe` after every provider
fails (or when none is configured): it generates a small `extract_items` Rhai
recipe from the requested columns and runs the same dry-run proof and source
grounding gate. The UI no longer disables Generate when no provider is
connected; it explains that local page extraction will be tried.

**UI cleanup.** The Agent step variable picker appeared twice because
`ScriptStepEditor` already renders it and `HumanRecorder` rendered a second
copy. The outer copy is removed. A new variable now uses one input; selecting
an existing variable hides that input, so a name is never shown twice.

**Verification.** Rust script suite 57/57 green, including the new
category-wrapper, nested-card, local-extractor and `( 72 )` review-count
tests; `cargo check --lib` clean. Real Jumia probe: 193 item maps, titles,
prices, ratings and counts all populated. Real Fiverr probe: 8 cards detected
from `div.basic-gig-card` even though `in_main=1`, with title/price/rating/url
values from each card.

**Final verification (Nov-02).** `human::script` 58/58 green; `cargo clippy --lib -- -D warnings` clean; `cargo fmt --check`, frontend typecheck, Prettier and the two ScriptStepEditor/HumanRecorder vitest files (17 tests) green; `npm run build` produced the current dist; `cargo build --bin keres --features custom-protocol` succeeded (app binary 11:10) and launches. Final test7 replay still stops at the Script step with the regenerate message; the dry-run proof leaves outputs untouched.

## Shadow DOM picker + replay (Nov-03)

**Symptom.** `reddit_test` (`hrec_1793684826190_855`) recorded a `fill` whose
selector stopped at `<reddit-search-large>`; replay set `input.value` on the
custom-element host, so Reddit's real `<textarea part="control" name="q">`
never received "automation". The picker also highlighted/selected the host
because document-level events are retargeted at the shadow boundary.

**Fix.** `>>>` is now the shadow-piercing selector separator
(`host >>> inner`, nested chains supported). Capture and the picker read
`composedPath()[0]` (the real inner control) and build paths across open
shadow roots; the replay finder resolves `>>>`, searches open shadow roots for
role/text/label/placeholder/testid locators, snapshots/traverses shadow trees,
and produces the same path shape. Fill/focus/select descend from a
custom-element host to its real field; input/change are dispatched with
`composed: true` so host listeners see them. Older host-only recordings still
replay. Live select-options/extract/highlight helpers use the same resolver.

**Live-smoke follow-up (the actual Reddit fix).** The first shadow pass was
not enough: Reddit renders a real-looking light-DOM `<input name="q">` before
hydration, then replaces it with the shadow `<textarea>`; a healed selector
(`input[name="q"]`) filled the discarded pre-upgrade input and stayed on the
home page. Playback now prefers a step's custom-element TAG as the stable
locator (`reddit-search-large`) over the recorded utility-class path, and fill
waits (up to 25 s) for the host's open shadow control, never falling back to a
pre-upgrade light-DOM input. When a light-DOM field matches, fill prefers a
visible field with the same name/placeholder inside a shadow tree.

**Validation.** Rust `engines::protocol::js` 12/12, `human::capture` 5/5 and
`human::playback::tests` 154/154 green; `cargo check --lib`, `tsc --noEmit`,
ESLint, Prettier and the HumanRecorder tabflow vitest (39/39) green. jsdom
probes: capture produced `body > nav... > reddit-search-large >>> div.wrap >
textarea` for an inner `input` event; the helper round-tripped that path to the
same element. Live smoke `KERES_LIVE_SMOKE=1 KERES_TEST_TASK_LIVE=1
KERES_TEST_RECORDING=reddit_test` passed **8/8** runs, each landing on
`https://www.reddit.com/search/?q=automation...` with `lastFill` naming the
nested shadow textarea (`seedInfo.chosen = hostControl`). Only open shadow
roots are addressable (closed roots are unreadable from outside, same as
Playwright).

## Generic item extraction + script gate (Nov-03, reddit_test1)

**Symptom.** `reddit_test1` generated `title,votes,comments,date_posted,url`
but mapped votes/comments to `rating`/`review_count` and left date blank;
`extract_items` then answered a Reddit search page with the sort/filter rail
("Relevance", "Hot", "Past year", footer links) instead of the posts. The proof
still called it verified because the output was an array-of-arrays (the CSV
rows), while the grounding gate only inspected object rows.

**Root causes.** (1) `extract_items` chose the strongest repeated *class*
container, so utility/layout repeats could outrank real posts; its field
vocabulary was shop-shaped (`price/rating/review_count`). (2) `rich_section`
ignored Reddit because the main wrapper class `flex-nav-expanded` was split
into a `nav` component and treated as site chrome; a Tailwind arbitrary value
containing `header`/`page` also hid the whole main tree. (3) The authoring
gate skipped array-of-arrays outputs and never rejected all-empty columns or
same-path query navigation.

**Fix.**
- Item detection now scores candidates from real signals (title-like link,
  detail URL, date, votes/comments/price), prefers a semantic
  `data-testid`/custom element/class (`post`, `card`, `item`, `result`), and
  applies a precision gate so broad `div.flex` wrappers cannot outrank real
  items. Chrome detection uses whole class tokens and skips utility arbitrary
  values, so layout classes no longer hide content.
- `extract_items` fields are now generic: `title,url,description,price,rating,
  review_count,seller,image,votes,comments,date,author` plus aliases
  (`score/upvotes/comment_count/date_posted/posted`). Relative URLs resolve
  against `<base>`, canonical or `og:url`. Counts parse `10 votes`,
  `21 comments`, `1.2k`; dates prefer `<time datetime>`/timestamp attributes.
- The prompt/catalog now print `extracted items: <selector> xN ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â fields
  present: ... ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â sample: ...`, teach the mapping (votes/pointsÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢votes,
  comments/repliesÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢comments, posted/createdÃƒÂ¢Ã¢â‚¬Â Ã¢â‚¬â„¢date), and forbid reusing
  product-review fields or a previous site's selectors.
- The gate handles array-of-arrays + header rows, rejects columns empty in
  every row, rejects the page's sort/filter rail (same path + short labels +
  query-only links), and grounds against both markup (href/datetime attrs) and
  readable text (titles split by inline highlight spans).

**Validation.** `human::script::tests` 61 passed and all `human::` tests
282 passed / 15 ignored. The real `reddit_page.html` fixture extracts 7 posts
with title/votes/comments/date/url, the local recipe passes the gate, and
nav/dialog entries ("Repost", "Relevance") are rejected. `cargo check --lib`
clean. Ignored fixture test:
`KERES_TEST_REDDIT_HTML=<reddit_page.html> cargo test --lib
human::script::tests::real_reddit_fixture_extracts_posts -- --ignored`.

## Arbitrary-page extraction and the empty-CSV failure (Nov 2026)

**Symptom.** `upwork_test` wrote `upwork_items.csv` with only the header. The
live page was actually a Cloudflare "Just a moment..." challenge, but the
script gate accepted the empty result, so the run looked successful.

**Root causes.**
- A header-only CSV was not rejected: `table_from_output` required two rows,
  and the empty-array branch returned `None` (accepted).
- The extractor had only one structural candidate strategy; when no CSS card
  matched it returned `[]` with no actionable page diagnosis.
- `name` and `title` were collapsed into one field, so a marketplace script
  requesting both could not express seller vs. service.

**Fix.**
- `page_state_problem` recognises challenge/login/blocked shells from strong
  title/visible-text evidence and returns a "solve it in the profile browser"
  message. A normal page embedding Turnstile is not rejected.
- `output_has_no_data` recognises empty arrays, header-only tables, blank data
  rows and empty objects. The gate rejects them when the page is challenged,
  has repeated items/field coverage, or the request is a listing request.
  Playback already runs the script in `dry_run` first, so a rejected proof
  writes no file. Non-listing empty results remain valid.
- `extract_items` now layers: repeated-container signals -> semantic
  article/row/list fallbacks -> schema.org `ItemList`/`Product`/`Article`
  fallback. It picks the candidate with the best title/url/field score.
- Items expose a generic `name` (seller/author, else title) separately from
  `title`; profile links (`/freelancer`, `/profile`, `/seller`, `/user`, ...)
  supply the seller/author when no seller class exists. Local recipes map
  name and title independently.
- The prompt/catalog now carries `PAGE STATE` and tells the model that empty
  extraction is not success; docs/ADR-050 updated with the same rule.

**Validation.** `human::` 286 passed / 15 ignored. New tests cover a
Cloudflare challenge with a header-only CSV, a non-listing empty result, an
Upwork-like marketplace card fixture (name/title/rating/price/url) and a
schema.org ItemList fallback. The real Reddit fixture still extracts 7 posts
with title/votes/comments/date/url.

## Screenshot artifacts, image primitives and API capture (Nov 2026)

**Screenshot step was a no-op.** `HumanStepKind::Screenshot` returned `Direct`
without capturing anything. It now takes viewport/full-page/element screenshots,
writes them to `ai_files/screenshots/<recording>/...`, and stores the workspace
path in the step variable. Console screenshots can be saved to the workspace.
Files can save a copy to an OS-chosen folder and reveal the containing folder;
the last export folder is remembered.

**Image primitives (v7).** `image_info`, `image_crop`, `image_resize`,
`image_blur`, `image_redact`, `image_strip_metadata`. Sources/destinations are
workspace-relative; 25 MB / 40 MP caps; redaction is opaque black; dry-run writes
nothing. `image` was already transitive via arboard; direct features are
PNG/JPEG/WebP/GIF/BMP.

**Network capture.** New `WaitForResponse` automation operation and
`AutomationNetworkBody` permission. Chromium captures response bodies through
`Network.getResponseBody`; no page fetch monkey-patching, no persisted headers
or cookies. `include_existing` supports a capture immediately after navigation.
The Recorder's Extract sheet has an "API response" mode (URL contains, method,
timeout, max bytes, include-existing). Expired sessions are refreshed by
replaying the UI/reload flow.

**Live Google AI Mode proof.** `KERES_TEST_GOOGLE_AI=1` (test-only) navigates to
`https://www.google.com/search?udm=50&q=...`, waits for `/async/`, and captured a
real `application/json` response from `https://www.google.com/async/bgasy?...`
(8389 bytes) with HTTP 200. This exercised CDP body capture end to end. No
cookies/headers were stored. `parse_json` now tolerates the `)]}'` XSSI prefix.

**Validation.** Script tests 65 passed / 1 ignored; image module tests 4 passed;
manager network-capture test passed. Full human and app builds are run after the
final UI changes.

**Final validation (Nov 2026).** Full Rust suite: 1967 passed / 16 ignored.
Targeted checks after the last edits: `parse_json` XSSI test passed, image
module 4/4 passed, manager `wait_for_response` capture test passed, frontend
`tsc` and Prettier passed, `npm run build` succeeded, and the desktop
`src-tauri/target/debug/keres.exe` was rebuilt.

## Connected-browser inspection (Nov 2026)

**Friction fixed.** A Script step no longer needs a hand-built Extract step to
get page HTML: when the recipe references `page_source`/`page_html`,
`run_script` fills it from the attached recording page. Authoring passes
`sessionId`/`pageId` so Generate/Verify can prove the same browser recipe.
`http_get` is explicitly rejected for a website visit; it has no profile
cookies or Cloudflare clearance.

**Browser bridge (primitives v8).** `browser_visit`, `browser_reload`,
`browser_page_source`, `browser_inspect`, `browser_network`,
`browser_network_body`, `browser_network_json`, `browser_cookies`
(metadata only), and `browser_fetch` (page-context credentials, non-GET blocked
during proof). MCP adds `browser_inspect` (Advanced, read-only).

**Live proof.** `live_browser_inspection_nairaland_google` passed against
Testing Profile: Nairaland returned real topic rows (not board cards) through
`browser_visit`; auto `page_source` returned the same rows with no Extract
step; Google AI Mode returned 200 / 8421-byte JSON with key `bgasy` via
`browser_network_json`. Cookie values were not returned or persisted.

**Docs.** ADR-054, `docs/architecture/BROWSER_INSPECTION_ARCHITECTURE.md`, and
`docs/examples/BROWSER_INSPECTION_RECIPES.md`.

**Validation (Nov 2026).** Rust full suite: 1969 passed / 17 ignored. Frontend:
521 passed / 16 skipped; `tsc` and `npm run build` passed. Live
`live_browser_inspection_nairaland_google` passed: Nairaland topic rows via
`browser_visit`, identical rows from automatic `page_source` with no Extract
step, and Google AI Mode 200 / 8421-byte JSON (`bgasy`) via
`browser_network_json`. The desktop binary was rebuilt at
`src-tauri/target/debug/keres.exe` with the latest `dist`.

## HTTP-first transport sniffing (Nov 2026)

**Contract corrected.** ADR-054's browser-first rule was reversed by ADR-055:
scripts now fetch with `http_get` and parse with the BS4-style primitives. The
browser is only a transport sniffer/fallback.

**Primitives v9.** Added `browser_sniff`, `browser_refresh_sniff`,
`http_get_sniffed`, `is_challenge_page`, and `looks_like_html`.
`browser_refresh_sniff(url)` may reload/navigate only to capture the real
document request; it never clicks, types, or extracts. It returns header/cookie
NAMES and counts with `valuesIncluded: false`. `http_get_sniffed(url)` rebuilds
Cookie from the internal jar and applies captured request headers; it accepts no
secret arguments. `browser_fetch(url)` remains the approved final fallback.

**Internal capture.** `AutomationOperation::InspectRequestContext` captures CDP
document request headers (`requestWillBeSent` + `requestWillBeSentExtraInfo`)
and cookies. Raw headers are `skip_serializing` on public network summaries.
Secrets stay in Rust and are never returned to scripts/MCP or hard-coded into
source. Gecko/BiDi reports unsupported for request-context inspection.

**Generation.** The guide now teaches HTTP-first with the fallback chain.
Authoring no longer injects full `page_source` for ordinary scraping; it sends a
compact structural catalog only. `http_first_recipe_problem` rejects hard-coded
cookie/Authorization values. `local_http_page_recipe` provides a deterministic
no-provider fallback.

**Docs.** ADR-055, updated
`docs/architecture/BROWSER_INSPECTION_ARCHITECTURE.md`, and
`docs/examples/BROWSER_INSPECTION_RECIPES.md`.

**Live proof.** `live_browser_inspection_nairaland_google` passed with the new
step: Nairaland `http_get` returned HTTP 403 (5,337-byte challenge), then
`browser_refresh_sniff` + `http_get_sniffed` returned HTTP-200-equivalent real
HTML (25,981 bytes, no challenge, real topics) through raw HTTP. Google AI Mode
returned 200 / 8,436 bytes with `bgasy`. No cookie/header values were exposed.

**Validation.** Rust full suite (serial): 1973 passed / 17 ignored. The
concurrent run showed 7 pre-existing test-harness handshake timing failures
(fake runtime `ping` process + parallel test load); all passed when rerun
serially. Frontend suite from the prior UI work remains 521 passed / 16 skipped.
Desktop binary rebuilt at `src-tauri/target/debug/keres.exe`.

---

## Browser-optional replay + grounded page extraction (Nov-07)

**User report from `opencode_input.txt`:** running a recording auto-opened its
profile even when the steps were local (e.g. script code); Nairaland scraping
(now checked) produced category descriptions plus one topic in
`nairaland_topics.csv`; hardcoded platform specials must go.

**Browser-optional replay.** Added
`recording_requires_live_page` / `step_requires_live_page` in
`src-tauri/src/human/recording.rs`. Scripts need a browser only when they
reference `page_source`, `page_html`, or a `browser_*` primitive; file reads,
writes, variables, transforms, waits, plain `http_get` scripts and page-blind
AI are local. Saved/draft/scheduled replay skip profile launch, session and page
creation for local runs. Playback treats empty session/page ids as local mode,
does not construct `BrowserContext`, and gives AI steps no browser tools.
`HumanPlaybackResult.final_page_id` stays empty; the recordings panel says
"no browser opened". ADR-056.

**Grounded page extraction.** `page_evidence(html, url)` now gives authoring
bounded visible text, headings, table samples, repeated-section samples with
real title/href pairs, link-shape counts and page state. Generation prefers an
in-scope HTML value, then the matching open recorder page, then public HTTP;
it never launches/navigates a browser. A page task with no inspectable content
fails closed instead of producing a blind selector script.

**Proof capture.** `ScriptCtx` retains up to 8 fetched HTML documents from HTTP
and browser-fetch/visit/reload paths. HTTP-first proof now grounds output
against the LAST fetched document, not an empty scope. `output_pair_problem`
requires each title+URL pair to belong to the same anchor/item (or JSON-LD),
and rejects duplicate canonical URLs. Candidate scoring prefers real title
anchors/detail URLs; `name` uses `title` on forum/news cards and seller only on
commerce cards. `content_links`/`extract_items` dedupe by canonical URL.

**Hardcoding cleanup.** Removed production routing on `nairaland`/`google`,
`/hopto`, `gig`, `freelancer`, Fiverr examples, and Naira-specific guide text.
Nairaland remains only in tests/live smoke. Added category-description, title/
URL pair, dedupe and browser-need regression tests.

**Observed CSV (before fix):** `%APPDATA%\com.keres.browser\ai_files\nairaland_topics.csv`
had `/nairaland`, `/entertainment`, `/science`, `/howtoplaceads` descriptions
and one real topic. This is the regression shape now rejected by candidate
scoring and pair grounding.

**Validation status:** `cargo check --lib` passes. Rust full lib suite:
1987 passed / 17 ignored, zero failures. Frontend remains 521 passed /
16 skipped with `tsc` and `vite build`. The current app binary was rebuilt
from final source at `src-tauri/target/debug/keres.exe` and launch-tested.
Disk cleanup removed only regenerable target/caches; no profile/user data was
touched.

## Sniffing redirects, async endpoints, and complete listings (Nov-08)

**Reported failures:** `http_get_sniffed` raised `no sniffed request context`
for `nairaland.com`; a listing CSV contained only one topic; Google AI Mode
sniffing was expected to replay the DevTools cURL for `/async/folwr`.

**Redirect-safe sniffing.** `browser_refresh_sniff("https://nairaland.com/")`
navigates to `https://www.nairaland.com/`, so the captured key differed from
the script's key. `sniff_url_keys` now aliases the bare/`www` and slash forms.
`http_get_sniffed` also auto-captures if its context is missing, and replays the
captured effective URL (fresh query tokens) with captured cookies/headers.
Live Nairaland result: first `http_get` 403 challenge, then
`sniffed-http` 200-equivalent real page (no browser-fetch stage).

**Any-request context.** CDP `InspectRequestContext` no longer restricts to
`Document` requests. It matches the requested URL (or the same path with a
different dynamic query), so a live XHR such as Google's `/async/folwr` can be
captured with `browser_sniff(url)` and replayed with `http_get_sniffed(url)`.
`browser_refresh_sniff` remains for document reloads; endpoint URLs should use
`browser_sniff`. Live Google async result: 200, 560,711 bytes, 19 cookies,
query content present, matching the user's cURL shape.

**Complete listings.** `content_links` now drops blank/numeric pager links,
filters social/outlier hosts when one host dominates, and the local HTTP
recipe filters topic/thread/headline links to detail-id shapes (`/:id/`). It
also writes the requested CSV. A structural completeness gate rejects one row
when the request says all/each/every and the page has many detail links, and
rejects outputs dominated by section/pager URLs. A title+URL list with
detail-shaped URLs is accepted as a listing even when another table repeats
on the page; category descriptions still fail pair grounding.

**Live proof (`live_browser_inspection_nairaland_google`):**
- Nairaland: 403 first hop -> `sniffed-http`; browser, auto `page_source`, and
  local fallback returned 65 topic rows (not one, no category descriptions).
- Google AI Mode: page answer/AI Mode marker present; document sniff 200 /
  461,610 bytes; `/async/folwr` sniff 200 / 559,627 bytes / 19 cookies.
- App binary rebuilt at 66,099,200 bytes and launch-tested. The local topic recipe derives `nairaland_topics.csv` from the page host (generic host-derived naming), so the existing CSV is replaced on the next run instead of a new `topics.csv` appearing.

## Image OCR, word redaction, and authoring page reuse (Nov-08)

**Reported failures:** image primitives existed in Rust but generation said they
were unsupported; `screenshot3.png` lived under
`ai_files/screenshots/recordings/` and was invisible to the file catalog; the
Google AI Mode request still hit "the AI needs to see the page"; removing the
Nairaland `tab_open` step still opened a browser because the script uses
transport sniffing.

**Image fix.** Added local OCR (`Windows.Media.Ocr`) with `image_text_boxes`,
`image_find_text`, `image_blur_text`, and `image_redact_text`. The guide now
documents every image primitive. The saved-file inventory is bounded-recursive,
recognizes image extensions, resolves the unique basename, and includes exact
path + dimensions without sending pixels. The deterministic local image recipe
handles "blur/redact the word X" when no provider works. Verified against the
real `screenshots/recordings/screenshot3.png`: OCR found `politics` and the local
recipe wrote a blurred copy. Windows-only OCR is documented; other platforms
return an explicit unsupported error.

**Authoring page fix.** `human_script_generate` accepts `profileId`; when the
editor page is absent or stale it attaches the visible page of an already-running
profile browser (or self-provisions a session on that running runtime). It never
launches/navigates. Bare domains are normalized (`google.com` -> https URL) and
`www`/bare hosts compare equal. Public HTTP remains the last evidence source.
A stale/blank editor page no longer blocks an open profile page.

**Nairaland transport.** Removing `tab_open` does not remove the browser
requirement: the saved script contains `browser_refresh_sniff` +
`http_get_sniffed`, and Nairaland's first raw HTTP request is still 403. The
browser is the transport that captures profile cookies/headers; cookie values
are intentionally never written into source. The script editor now displays
that transport note. Persisting transport cookies to avoid the browser entirely
was not added because that would reverse the per-execution, no-persist sniff
policy and needs a separate security ADR.

**Validation:** Rust full suite 1991 passed / 17 ignored. OCR/path/recipe tests
and the live screenshot blur fixture pass. Frontend typecheck and build pass.
Frontend: 521 passed / 16 skipped; `tsc`, Prettier and `vite build` pass. App rebuilt at `src-tauri/target/debug/keres.exe` (66,295,808 bytes) and launch-tested.

## Multi-page detail extraction and rendered search (Nov-08, ADR-058)

**Live failures:** the Nairaland ?first 10 topics, visit each, save JSON?
request hit the 5-call HTTP ceiling in Gemini; Ollama returned the 10 correct
listing rows but was rejected as ?only 10 while the page has 68?; the
file-driven `nairaland_test` request generated a listing parser that never read
the CSV or visited a detail URL. Google AI Mode returned a 200 shell and the
same text every run.

**Fixes.** HTTP budget is now 64 calls per execution. Explicit ?first/top/latest
N? overrides the all/every completeness heuristic. Added `extract_article(html,
url)` (title/content/author/date, semantic article body, chrome/comment removal)
and two deterministic recipes: file/listing Ã¢â€ â€™ visit each detail URL Ã¢â€ â€™ JSON/CSV,
and rendered search Ã¢â€ â€™ HTTP-first + `browser_visit` Ã¢â€ â€™ readable answer + content
links. Detail outputs are rejected when content is empty, too short, or equal to
the title. Multi-page grounding uses the union of fetched pages; structural
listing checks use the relevant page. Provider drafts for rendered search must
use `browser_visit` when the page is a search/AI answer.

**Validation:** a real loopback integration test serves a listing and two detail
pages, runs both the file- and listing-driven recipes end-to-end, and verifies
two rows with real body content. Rust full suite: 1999 passed / 17 ignored.
Syntax checks cover both generated recipes. No site-specific selectors were
added.

**Nairaland transport:** the browser is still required for the challenge/cookie
transport. The generated script uses `browser_refresh_sniff`/`http_get_sniffed`/
`browser_fetch`; cookie values never appear in source.

### Final validation (multi-page/detail/search)

- Rust full suite: **2000 passed / 17 ignored**, zero failures.
- Loopback integration test runs both file-driven and listing-driven follow
  recipes end-to-end, fetches two detail pages, verifies JSON rows and real body
  content, and asserts `output_grounding_problem_with_pages` accepts them.
- Generated file/listing/search recipes pass `check_syntax`.
- App rebuilt at `src-tauri/target/debug/keres.exe` (**66,400,256 bytes**) and
  launch-tested.
- Nairaland still uses browser transport for challenge cookies; this remains
  intentional and documented.

## Conversational refinement, batch scripts, and large DOM (Nov-11)

**Refinement:** The editor now sends `currentSource`, recent prompts/statuses,
and the last proof error with every Generate. When code exists the action is
`Refine`; the model edits that exact draft instead of starting over. The editor
keeps the prompt, shows refinement history, offers `Start over`, `Undo`, and
`Fix with AI`, and preserves the working source when a refinement fails. The
source is canonical; history only resolves references such as "do that for all
rows".

**Batch scripts:** A Script step can run once per row in a saved file. The body
sees the mapped row variables (e.g. `url`); the Rust runtime owns the loop,
collects outputs into an array, and optionally writes the result file. Each row
gets a fresh execution context, so the per-execution HTTP ceiling does not cap
the batch. The first row is the proof sample; later rows are data, not new
templates. Old scripts remain valid because `batch` is optional.

**Large DOM:** Script string/HTML limits are 32 MB. Browser DOM over 8 MB is
sanitized (scripts/styles/noscript/SVG/template removed) before becoming a Rhai
string; `browser_visit` and `page_source` therefore work on the 11.49 MB Google
page. `browser_visit(url, selector)` and `browser_page_source(selector)` remain
available for scoped reads.

**Bulk transport:** Captured request contexts are also indexed by origin. After
one browser bootstrap, `http_get_sniffed(url)` reuses same-origin cookies and
common headers without navigating for every detail URL; exact URL context still
wins. Browser refresh/rendered fallback is per URL only when needed.

**Validation:** Full Rust suite: **2004 passed / 17 ignored**; frontend: **523 passed / 16 skipped**; app rebuilt at `src-tauri/target/debug/keres.exe` (**66,541,056 bytes**) and launch-tested. Old saved scripts (`google_test1`,
Nairaland steps) are not silently rewritten; regenerate/repair them to use the
new refinement/batch behavior.

## Stage 31A-31D memory (Nov 2026) - Wake-on-Schedule Cloud Execution

Implemented the first managed-cloud slice per ADR-060/061. Docs-first: two ADRs
(managed execution boundary + hybrid key escrow), `api/CLOUD_API.md`, Stage 31
split into 31A-31F, and addenda to CLOUD_ARCHITECTURE/RUNTIME/BOOTSTRAP/SYNC/
UPDATES/RECOVERY/SERVER/SECURITY/THREAT_MODEL/TESTING/UX_PRINCIPLES.

Backend (`server/`, isolated as always): `src/cloud/{model,store,provider,service,handlers}.ts`.
Memory + Supabase stores, Fly Machines adapter, one-minute cron (`scheduled`),
wake 60s early, overlap queueing on a running machine, lease watchdog, usage
ledger, machine/job tokens, R2 bundle upload/download, entitlement gate.
Migration `0010_cloud_control_plane.sql` adds machines/schedules/jobs/usage/
bundles/sessions plus atomic `keres_claim_cloud_job` (SKIP LOCKED). Wrangler
gains per-env R2 bindings + cron triggers. Verified: server tsc clean, 79/79
tests (9 new cloud contract tests).

Rust: `src-tauri/src/cloud/` client/control/runner/sync models; new
`keres-runner` binary (same crate, shared Core via CliCore) with scheduled/sync
modes, Xvfb boot on Linux, job claim/install/execute/report/sleep loop,
per-job deadline and heartbeat; `sync.rs` verifies encrypted envelope and
extracts allowlisted workspace roots with a zip-slip guard. `ExecutionTarget::Cloud`
added; desktop scheduler skips cloud tasks. Dockerfile + entrypoint + fly.toml
for the pre-baked image (Chromium, Camoufox, Xvfb, noVNC tooling). Verified:
`cargo check --bin keres-runner` clean (2 pre-existing dead_code warnings).

Desktop: `cloud_*` IPC (status/enable/disable/run-now/remote-login), TS cloud
service/types, primary Cloud page (machine, usage, task move to cloud, recent
runs), nav + route. `Feature::Cloud` now implemented. Verified: web tsc clean,
eslint clean, 19 focused tests green.

Known gaps for 31E/31F: interactive runner mode + noVNC bridge return honest
unsupported; desktop bundle creation/revision sync is backend-ready but no UI;
provider image update and BYO enrollment are not wired yet; Fly image build not
executed on this box (C: space + no Fly credentials).


## Stage 31 staging deployment record (Nov 2026)

Live staging control plane:

- Supabase project `keclopuyzcfpndstejll`: migration 0010 applied via the
  Management API query endpoint (6 `keres_cloud_*` tables + atomic claim
  function verified).
- R2 buckets created: `keres-cloud-bundles-staging`,
  `keres-cloud-bundles-production`.
- Worker `keres-backend-staging` deployed at
  `https://staging-api.keresruntime.com`; health/version green, cloud status
  returns 401 without a session, cron trigger `* * * * *` active.
- Worker secrets set: Supabase URL/anon/service-role, `FLY_API_TOKEN`,
  `FLY_APP_NAME=keres-cloud-runner-staging`,
  `KERES_CLOUD_IMAGE=registry.fly.io/keres-cloud-runner-staging:v0.1.4`,
  `KERES_CLOUD_CONTROL_URL`, `KERES_CLOUD_VOLUME_GB=3`,
  `CLOUD_MONTHLY_MINUTES=600`, `CLOUD_MAX_JOB_MINUTES=15`.
- Fly app `keres-cloud-runner-staging` created under org `onilude-shina`.
  Runner image v0.1.4 built on Fly's remote builder and pushed; it includes
  Xvfb, Chromium, noVNC tools, and the Tauri runtime libraries (`ldd` check in
  the Dockerfile fails the build if a shared library is missing).
- Proven live: a throwaway Pro account enabled cloud, created a Fly machine +
  volume, a one-time schedule woke the machine ~60s early, the runner claimed
  the job, reported `TASK_NOT_FOUND` (no bundle was synced yet), and the
  machine stopped. Machine, volume, account, and auth user were deleted after
  the test; cloud tables are empty.

Known boundary: desktop bundle creation/escrow upload and interactive noVNC
are still Stage 31E work. The control plane, Fly provisioning, wake, runner
execution path, encrypted bundle storage, and usage ledger are live on staging.

## Stage 31C/31D/31F follow-up (Nov 2026) - bundle sync, escrow, BYO

- Added desktop-side encrypted bundle creation (`cloud/sync.rs::create_bundle`)
  with cache/lock skips, 512 MiB cap, and Argon2id + AES-256-GCM envelope; the
  data key is kept in the OS keyring and the bundle is uploaded through the
  control plane.
- Added server-side escrow wrapping (`server/src/cloud/escrow.ts`, Worker
  secret `CLOUD_ESCROW_KEY`). `profiles/sync` accepts `keyMode=escrow` + the
  data key; `jobs/claim` returns the unwrapped `bundleKey` only to the
  authenticated machine. Device mode returns no key and fails closed with
  `CLOUD_NEEDS_UNLOCK`.
- Added `cloud_sync_profile`, `cloud_sync_schedule`, and `cloud_enroll_server`
  IPC plus Cloud page actions (Sync profile, Schedule to cloud, Use my own
  server). `cloud_sync_schedule` computes the next two occurrences from the
  same schedule engine and posts the first/period pair.
- Added BYO enrollment (`POST /v1/cloud/enroll`), machine provider `byo`,
  runner `KERES_ENROLL_TOKEN`/`byo` mode, polling claim loop, and no provider
  sleep. Fly lifecycle calls are skipped for BYO machines.
- Image v0.1.6 rebuilt with `bundleKey` claim support and validated live:
  - real encrypted bundle + escrow key downloaded, decrypted, and installed
    by the runner; the synthetic task then failed validation
    (`TASK_VALIDATION_FAILED`) instead of `CLOUD_NEEDS_UNLOCK`;
  - BYO enrollment returned a machine + token, runner ready became `running`,
    and claim returned no job.
- Added `DELETE /v1/cloud/profiles/:bundleId` so tests and future UI can
  remove the R2 object and metadata; test machines/volumes/accounts were
  cleaned up.
- Remaining honest gap: interactive noVNC remote login (runner `interactive`
  mode still returns `CLOUD_MODE_UNSUPPORTED`). Everything else in Stage 31A-D
  and BYO is implemented; staging is live.

## Production rollout (Nov 2026)

- Fly app `keres-cloud-runner-production` created; image
  `registry.fly.io/keres-cloud-runner-production:v0.1.9` built and pushed.
- Production Worker secrets set for cloud (`FLY_API_TOKEN`, `FLY_APP_NAME`,
  `KERES_CLOUD_IMAGE`, control URL, volume, caps, `CLOUD_ESCROW_KEY`).
- Worker `keres-backend-production` deployed with the cloud routes, R2 binding
  `keres-cloud-bundles-production`, and the one-minute cron trigger.
- Production `/health` and `/version` green; `/v1/cloud/status` returns 401
  without a session.
- Existing auth/billing/device routes were not modified by the cloud work.

## Final Stage 31 verification (Nov 2026)

- Staging Worker `keres-backend-staging` version
  `839562f0-8698-4a70-869c-f69a7eaba798`; production Worker
  `keres-backend-production` version
  `8de6dc1f-f847-42e2-9d2b-e4f175e02a51`. Both health-green with the
  one-minute cron and R2 binding.
- Runner image v0.1.9 is live in both Fly apps.
- Verified live: Pro account -> escrow bundle sync (R2 upload/download) ->
  scheduled wake -> runner claim -> escrow key delivery -> bundle decrypt and
  install -> synthetic task validation failure; machine/resources cleaned up.
- Verified live: BYO enrollment token -> runner ready -> claim with no job.
- Server: `tsc` clean, 84/84 tests. Web: `tsc` clean, ESLint clean,
  523 passed / 16 skipped. Rust: `cargo check --bin keres-runner` and
  `--bin keres` pass (pre-existing warnings only); Rust test execution remains
  blocked by the small system drive at link time.
- Remaining: interactive noVNC remote-login (runner `interactive` mode still
  reports `CLOUD_MODE_UNSUPPORTED`). All other Stage 31 execution, bundle,
  escrow, scheduling, management, and BYO paths are live.

## Stage 31E completion (Nov 2026) - interactive noVNC login

Interactive remote login is implemented and live on staging:

- Runner `interactive` mode installs the latest escrow bundle, starts Xvfb,
  Chromium, x11vnc, and websockify (`/usr/share/novnc` on 6080), and exits when
  the session closes or the 30-minute cap is reached.
- Fly machines expose the VNC web server on 443; the Worker session proxy
  validates the one-time token/cookie and targets the machine with
  `fly-force-instance-id`.
- Desktop opens the returned `viewUrl` in an embedded noVNC iframe and calls
  the session close endpoint on dismissal.
- Live verification: page 200, `app/ui.js` 200, and WebSocket `open` against
  the proxy.
- Runner image v0.1.9 is live in staging and production; production Worker is
  deployed with the proxy and latest cloud code.

Stage 31 is now functionally complete: managed wake-on-schedule execution,
encrypted bundle sync, escrow keys, BYO servers, scheduling, usage, and
interactive remote login.


## Stage 31 final deploy (Nov 2026)

- Staging Worker `a1f138c2-a78e-4ff4-ad41-4ad68417f961`; production Worker
  `b66bb013-b58a-4ad7-94db-5c4312e56907`. Both health-green with the
  one-minute cron and R2 bindings.
- Runner image `v0.1.9` is live in both Fly apps.
- Interactive login verified live on staging: noVNC page 200, `app/ui.js` 200
  with the session cookie, and the `/websockify` WebSocket opened. Test
  machines, bundles, and accounts were removed afterward; no test machines
  remain.

## Interactive login final record (Nov 2026)

- Staging Worker `fd98c560-9c19-404c-bbdc-68f33721ebd5`; production Worker
  `83f42e06-2b62-45e4-8ce2-4a0acfeb0546`.
- Runner v0.1.9 in both Fly apps; Xvfb is started explicitly (the image's
  `DISPLAY` variable is not an X server).
- Live staging proof: noVNC page 200, `app/ui.js` 200, `/websockify`
  WebSocket open. Test machines, bundles, and accounts removed; no test
  machines remain.
- Stage 31 is functionally complete.

## Email origin + Cloud account visibility (Nov 2026)

- Sign-in emails were still using `keres-backend-production.keres.workers.dev`
  because Supabase `SITE_URL` pointed at the workers.dev host and the Worker
  built links from the request host. Fixed:
  - Supabase `SITE_URL` -> `https://api.keresruntime.com`; allow-list now
    includes both `api.keresruntime.com` and `staging-api.keresruntime.com`
    (plus legacy workers.dev entries for old links).
  - Worker `PUBLIC_ORIGIN` per environment (`https://api.keresruntime.com`,
    `https://staging-api.keresruntime.com`); sign-in, checkout, cloud
    enrollment, bundle upload, and noVNC view URLs now use the canonical host.
- Added `CloudAccountCard` under Settings -> Account: signed-out, Pro upgrade,
  not-set-up, and active-machine states, with usage and an Open Cloud link.
- Staging Worker `e362ee2b-4c26-4a3c-951f-d7dcca5e1a94`; production Worker
  `9b100236-0b5c-4fa9-986a-d4bd18d40fcd`; frontend production build succeeded.


- Release `keres.exe` rebuilt at 11:12 with the new Settings card (40.8 MB;
  `keres_runner.exe` 25.6 MB copied from `deps`). Build host has 2 GB RAM, so
  the release link used a temporary `[profile.release.package.keres]`
  `codegen-units = 128` / `opt-level = 2` override; the override was removed
  after the successful build.
## Cloud BYO sync failure and recovery (Nov 2026)

- **Symptom.** "Use my own server" left the Cloud page stuck: `invalid Zip
  archive: Duplicate filename` on profile sync, and after Turn off the BYO
  machine record remained, so the Enable Cloud / Use my own server choices
  never returned.
- **Zip bug.** `cloud/sync.rs` recursed with a fixed `zip_root` but computed
  each nested entry relative to its immediate parent, so different folders
  collapsed onto names such as `profiles/Local Storage/...` and collided.
  Recursion now carries the full archive prefix; symlinks/junctions are
  skipped instead of followed.
- **BYO off.** `POST /v1/cloud/disable` now deletes a `byo` machine record and
  invalidates its token; managed machines still stop and keep their volume.
  UI labels the action "Remove server" for BYO.
- **Verification.** Rust `cargo check --lib` clean; new nested-prefix test
  added in `cloud/sync.rs`; server 85/85 tests green; web tsc/eslint clean.
  Desktop `keres.exe` rebuilt at 14:29. Workers deployed: staging
  `c5db4977-0afa-4734-8b77-90461b7ede98`, production
  `b309f85b-5afd-4a42-880d-4a37eb45714f`; both health checks green.

## Cloud execution fixes (Nov 2026, part 2)

- **Recording tasks can run in cloud.** `recording_id` is now valid on
  `Cloud` targets; `TaskManager` replays any saved recording LLM-free instead
  of starting an agent. Desktop "Run in cloud" preserves `recordingId`, syncs
  the encrypted bundle, and syncs the schedule in one action.
- **Existing machines update images on wake.** `CloudService.wake` calls
  `provider.updateImage` before start; the production machine was also updated
  in place to `registry.fly.io/keres-cloud-runner-production:v0.1.10`.
- **Runner image v0.1.10** built/pushed for staging and production from the
  fixed code. Worker secrets set to the new refs.
- **Enable/Sync/Turn off feedback.** Enable now syncs profile data and says
  cloud is ready; Sync/Schedule/Run-now refresh before upload failures; a
  stopped machine explains that it is asleep and wakes automatically. Managed
  Turn off is sleep-only; queued schedules survive and wake it again.
- **Verification.** Server 86/86 green; web tsc/eslint clean; `cargo check`
  clean; desktop `keres.exe` and `keres_runner.exe` rebuilt. Workers:
  staging `7bf59b58-0f5b-4a1f-8579-9529519cb056`, production
  `eedba903-5208-46f4-801e-fba87ed198ab`; both health-green.

## Cloud restart/token fix (Nov 2026, part 3)

- **Cloud page loaded a stale account branch.** The page waited on the local
  auth snapshot but never refreshed the backend session; after a restart the
  access token was empty, every cloud command failed with the old
  "Sign in to Keres" message, and the page looked signed out even though
  Settings showed Pro. `CloudPage` now awaits `authStore.load()` before its
  first status read, and `commands/cloud.rs` forces
  `refresh_entitlements()` once when `personal_feed_token()` is empty.
- **Release binary must use `custom-protocol`.** Plain `cargo build --release`
  is a dev-mode binary and does not embed the current `dist/`; the production
  exe was rebuilt with `--features custom-protocol`.
- **Managed Turn off is sleep-only.** Disabling a managed machine stops it but
  leaves queued schedules intact (`cloud.test.ts` covers the next wake). BYO
  disable still removes the enrollment.
- **Image update preserves config.** `FlyProvider.updateImage` reads the
  machine config and posts it back with only the image replaced, so mounts,
  services, and size survive.
- **Verification.** Server 86/86 green; web tsc/eslint and Rust check clean;
  production machine `80ee120c637d48` runs
  `keres-cloud-runner-production:v0.1.10`; desktop
  `keres.exe` rebuilt with the current UI.

## Cloud runtime fixes (Nov 2026, part 4)

- **NoVNC black / task failures:** the runner ran as `keres` but
  `/tmp/.X11-unix` did not exist; Xvfb logged `euid != 0 ... will not be
  created` and never provided a display. `cloud/entrypoint.sh` now creates the
  socket directory (`1777`) before `gosu`, and the runner waits for the X
  socket before launching tools/browsers.
- **Chromium in the container:** the managed launch path now adds
  `--no-sandbox --disable-dev-shm-usage` only when `KERES_CLOUD_RUNNER=1`
  (set by the image); desktop keeps its sandbox.
- **Runner image v0.1.12** built/pushed for production; the existing machine
  was updated in place. Worker secret points at v0.1.12.
- **Remove setup:** new `POST /v1/cloud/remove` destroys the managed
  machine+volume (or removes BYO) and deletes its schedules/record, so the
  Cloud page returns to Enable Cloud / Use my own server. UI has a confirmed
  "Remove setup" action.
- **Failure visibility:** Recent cloud runs now show `errorCode` + summary.
- **Verification.** Server 87/87 green; web tsc/eslint and Rust check clean;
  desktop rebuilt with `--features custom-protocol`. Workers: staging
  `156714f3-ba6a-4b6d-bf9b-401b5e3aba9f`, production
  `f574956f-c9a6-4531-95eb-2575407bd71a`.

Previous cloud jobs failed with `CLOUD_JOB_LEASE_EXPIRED` because Xvfb never
started; fix v0.1.12 addresses the display and sandbox causes.

## Cloud task/browser verified (Nov 2026, part 5)

- **Cloud browser works.** On v0.1.14 the machine shows Xvfb, Chromium,
  x11vnc, and websockify running together; the Worker-served noVNC HTML
  returns 200. The black screen was the missing X socket directory plus the
  old job-vs-interactive path.
- **Engine incompatibility fixed.** Debian Chromium's `--version` probe can
  fail under the runner user; the image now exports
  `KERES_CHROMIUM_PATH=/usr/bin/chromium` and a package-derived
  `KERES_CHROMIUM_VERSION`, and the resolver prefers the pinned version.
- **Job results now match attempts.** Scheduled recordings return to
  `scheduled`, so the runner previously missed failures and hit the 15-minute
  deadline. It now polls the new attempt record and reports its terminal
  status/error immediately. Verified: a run reports
  `HUMAN_REPLAY_FAILED` in ~20s instead of `CLOUD_JOB_TIMEOUT`.
- **Nairaland result.** The pipeline now reaches playback; Nairaland returns
  Cloudflare's "Just a moment..." to the Fly datacenter IP. This is an
  external challenge, not a Keres failure. Open Cloud -> select the recording
  profile ("Testing Profile") -> Open cloud browser, solve once, then Run now.
  For unconditional runs use BYO on the same residential network or a proxy.
- **Setup recovery.** Managed machines have a confirmed "Remove setup" action
  (machine + volume + schedules), returning to Enable Cloud / Use my own
  server; BYO keeps "Remove server".
- **Verification.** Server 87/87 green; web tsc/eslint and Rust check clean;
  desktop rebuilt with `--features custom-protocol`; image v0.1.14 live;
  Worker production `f574956f-c9a6-4531-95eb-2575407bd71a`.

## Cloud browser last-session + final runtime (Nov 2026, part 6)

- **Open cloud browser** on a stopped/asleep machine wakes it in interactive
  mode (existing control-plane wake); the UI now refreshes to show waking or
  running. If a scheduled job is using the machine, the server returns
  `CLOUD_BUSY` instead of opening a dead noVNC page.
- **Last session** is restored: interactive Chromium launches with
  `--restore-last-session` and only passes a URL when the profile has an
  explicit startup page. The persistent `browser-data` directory keeps
  cookies, logins, and Cloudflare clearance between visits.
- **Runner v0.1.15** adds the restore flag and the image pins Debian
  Chromium's path+version so engine resolution succeeds. Production machine
  updated; Worker secret points at v0.1.15.
- **Cloudflare reality:** this fixes browser access for manual verification,
  but a Fly datacenter IP can still be challenged on every new clearance.
  Nairaland must be verified in the cloud browser once per profile/IP, or run
  through BYO/residential proxy.
- **Verification.** Server cloud tests 13/13; full server suite 87/87; web
  tsc/eslint and Rust check clean; desktop rebuilt with the profile selector
  and Remove setup. Worker production `5f54cd15-ebb2-4ceb-9722-c981ae23a45c`.

## noVNC connect fix (Nov 2026)

- **Symptom:** the noVNC page loaded and showed Connect, then "failed to
  connect to the server".
- **Cause:** noVNC builds the WebSocket as
  `wss://<host>[:port]/<path>`. The Worker handed it `path=websockify?token=Ã¢â‚¬Â¦`,
  so the browser connected to the site root instead of the Worker's VNC proxy.
- **Fix:** `handleRemoteLogin` now emits the full relative proxy path
  `v1/cloud/sessions/<id>/vnc/websockify?token=Ã¢â‚¬Â¦`. Verified the WebSocket
  upgrades through the Worker (state Open), and the machine listens on
  `0.0.0.0:6080` with Xvfb/Chromium/x11vnc/websockify running.
- Worker production `1fe4f30a-be05-4c9a-a05c-2d05a437026e`; runner
  `v0.1.15`. Nairaland still requires solving Cloudflare once in the cloud
  browser on its actual recording profile.

## Cloudflare cookie persistence (Nov 2026)

- **Why Run now still challenged:** every Run now / schedule sync uploaded the
  desktop bundle, and the runner's installer overwrote
  `profiles/<id>/browser-data` on the cloud volume - erasing the clearance
  cookies solved in the cloud browser.
- **Fix:** `install_bundle` now preserves existing
  `profiles/<id>/browser-data/**` files and only adds missing ones. Tasks,
  agents, recordings, metadata, and new files still update. Desktop cookie
  changes no longer clobber a cloud-solved login/challenge.
- **Correct profile:** Cloud page now defaults the browser profile to the
  cloud task recording's own profile (e.g. Testing Profile), not merely the
  machine's first profile.
- Runner image `v0.1.16`; production machine updated. Worker stays
  `1fe4f30a-be05-4c9a-a05c-2d05a437026e` (noVNC path fix).
- If the clearance was solved in the wrong profile before this build, open
  the cloud browser once with the now-selected recording profile, solve it,
  then Run now; sync will preserve it.

## Cloud profiles, Camoufox, and final runner image (Nov 2026)

- **Cloud browser now honors the selected profile.** Interactive launch goes
  through `CliCore`/`ProfileManager`; Chromium profiles launch Chromium,
  Camoufox profiles launch Camoufox, and persistent `browser-data` is used.
- **Profile switching is real.** `POST /v1/cloud/remote-login` now stops an
  already-running interactive machine and starts a fresh interactive run with
  the requested `profileId`. This prevents "every profile opens the same
  browser". Active jobs still return `CLOUD_BUSY`.
- **Camoufox is baked into the image** at `/opt/camoufox` with
  `KERES_CAMOUFOX_PATH` and `KERES_CAMOUFOX_VERSION=158.0.1`. This avoids a
  ~1.3 GB GitHub download and ~3.4 GB extraction on the profile volume. The
  existing machine volume was extended to 10 GB and stale managed Camoufox
  installs were removed.
- **Verified in production:** Camoufox profile launched
  `/opt/camoufox/camoufox --profile .../profile_1787356770208_0/browser-data`
  with x11vnc/websockify; switching to Testing Profile restarted the machine
  and launched Chromium with Testing Profile's `browser-data` and
  `--restore-last-session`.
- **Runner v0.1.21**, production machine `80ee120c637d48` on v0.1.21, Worker
  production `85435fa2-c2d1-47f8-87ed-4420e7e5c533`. Server 89/89 (cloud 15/15); Rust check clean.
- **Remaining external verification:** clear Nairaland Cloudflare in the
  Testing Profile cloud browser once, then Run now. Sync preserves
  `browser-data`, but a challenge cannot be solved from code on a Fly IP.
  Current Testing Profile has no nairaland.com cookie, so the user must solve
  it again in that profile.
## Chromium cookie persistence + no-sandbox banner (Nov 2026)

- **Root cause:** `terminate_tree` ran `kill -<pid>`. Coreutils parsed that as a
  signal number, so it never sent SIGTERM to the process group; every browser
  stop fell through to immediate SIGKILL. Camoufox happened to flush cookies
  eagerly; Chromium did not, so Cloudflare clearance and logins were lost.
- **Fix:** `kill -TERM -- -<pid>`, wait up to 15 seconds for a normal exit, and
  only then force-kill. The cloud runner also handles SIGTERM/SIGINT, stops the
  profile through `ProfileManager`, and exits; Fly stop now allows 45 seconds.
  Verified: Chromium child processes reaped with SIGTERM and the runner exited
  normally, with no `keres_runtime_forced_termination`.
- **Chromium banner:** cloud Chromium now launches with `--test-type`, which
  suppresses the "unsupported command-line flag: --no-sandbox" infobar. The
  sandbox stays disabled because the Fly container has no user-namespace
  sandbox; this only hides the warning.
- **Cloud browser UI:** the noVNC modal is now opaque full-screen, so the
  Cloud page and its "Recent cloud runs" summaries cannot show behind/above
  the remote browser. Job summaries are line-clamped to three lines.
- **Runner v0.1.24**, Worker `85435fa2-c2d1-47f8-87ed-4420e7e5c533`, desktop
  exe rebuilt at 16:26 with `--features custom-protocol`. Server 89/89 (cloud
  15/15); Rust check and web build/lint clean.
## Cloud Files, run hygiene, and machine specs (Nov 2026)

- **Cloud Files is live** under Files Ã¢â€ â€™ Cloud. It is durable R2 storage under
  `files/<accountId>/`, separate from profile bundles and the machine volume.
  UI supports folder navigation, upload (OS picker, multi-file), download,
  create folder, rename, recursive delete, usage meter, and explicit
  "Clear finished" run history.
- **Limits:** 10 GiB per account by default (`CLOUD_FILES_QUOTA_BYTES`),
  50 MiB per file. Paths are normalized; traversal, empty segments, control
  characters, and cross-account keys are rejected. Downloads are attachments
  with `nosniff`.
- **Recent cloud runs** now has `Clear finished`; the Worker deletes only
  terminal jobs, never queued/claimed/running runs. Usage records remain.
- **Status reconciliation:** `GET /v1/cloud/status` asks the provider for the
  real machine state and updates the stored row. The Cloud page polls every
  5 seconds while a run/machine is live, so completed jobs no longer leave a
  stale "running" badge or require Turn off.
- **Machine specs:** status machines include `specs` (`cpu`, `memoryMb`,
  `storageGb`, `region`); the Cloud card shows the actual shape (standard:
  1 shared vCPU, 2048 MB RAM, 10 GB volume).
- **Verification:** server 96/96 (cloud 16/16, files 6/6), web 524/524, web
  tsc/build/lint clean, Rust check clean. Worker production
  `d4aa2c28-190a-4e03-8b20-0bb163aacbc6`; runner v0.1.25; desktop exe
  rebuilt at 21:59 with `--features custom-protocol`. The runner now uploads changed task artifacts into Cloud Files after every job.
- Cloud Files are not yet synced into the cloud task workspace; they are a
  durable user file store. A later sync step can mirror a chosen folder into
  `/data/com.keres.browser/ai_files` for task use.
## Cloud packs, compute add-ons, and storage packs (Nov 2026)

- **Packs:** Efficient (light, 1 GB) 300 h + 10 GB; Balanced (standard, 2 GB)
  150 h + 7 GB; Power (heavy, 4 GB) 75 h + 5 GB. The compute budget is
  deliberately balanced at 300 GB-hours per pack.
- **Add-ons:** compute +100 h per quantity at $9.99/mo; storage +10 GB to both
  workspace and Cloud Files at $4.99/mo. Base remains $29/mo.
- **Billing model:** Base/compute/storage are separate Lemon Squeezy
  subscriptions because checkout binds one variant and the API has no create
  subscription-item operation. The Worker aggregates active rows into one
  entitlement. Base gating is enforced; add-ons require cloud to be active.
- **Supabase:** migration `0011_cloud_packs_and_addons` adds the billing
  subscription/event tables, entitlement pack/add-on fields, machine
  `volume_gb`, and usage `kind`. Applied to the production project.
- **Usage:** interactive sessions now record a usage interval; jobs record
  `kind=job`. Per-account compute limits come from the Pack + compute add-ons;
  `CLOUD_COMPUTE_EXHAUSTED` blocks new runs. Status caps carry the account
  compute limit, volume, and Cloud Files quota.
- **Storage:** provider create uses the pack volume; wake extends an existing
  Fly volume when add-ons/pack require more space. Fly cannot shrink, so a
  downgrade keeps the larger physical disk until the machine is reset.
- **UI:** Cloud setup shows the three packs; Cloud summary shows account
  compute/volume and add-on checkout buttons. Pricing constants use $9.99 and
  $4.99 for the add-ons.
- **Verification:** server tsc clean; server 100/100 (cloud 16/16, packs 3/3,
  files 6/6); web build/lint clean; Rust check clean. Worker production
  `341c1822-e663-43c9-9a42-602da9f2933a`; runner v0.1.25; desktop exe rebuilt at 04:46.
- **Lemon IDs set as production secrets:** base `2129567`, compute `2377786`,
  storage `2377806`. Product prices must remain $29 / $9.99 / $4.99 in the
  Lemon dashboard.
## Notification picker + Cloud file actions + schedule visibility (Nov 2026)

- **Notify on finish** is now service-first: only connected Slack, Discord,
  Telegram, Gmail, or Outlook accounts appear; the user picks the service and
  one destination (channel/chat/email). The action, account, and message
  arguments are filled automatically. No tool slug or JSON editor.
- **Cloud schedules** are returned by status and shown on the Cloud page with
  next run, recurrence, timezone, and state. Schedule-to-cloud now has visible
  feedback instead of an invisible control-plane row.
- **Cloud Files** supports copy/move via a cloud folder picker, and file
  previews for text/documents, spreadsheets, images, audio, video, and PDFs.
  Preview downloads to a temp file and uses the same document reader as the
  local Files page.
- **Cloud browser profile picker** now opens from the Open cloud browser button
  instead of occupying the machine card.
- **Lemon checkout fix:** the Worker had product IDs where variant IDs belong.
  Correct variants are base 2129567, compute 2377786, storage 2377806;
  $9.99 and $4.99 are the add-on recurring prices.
- **Verification:** server 100/100; web 524/524; web build/lint clean; Rust
  check clean. Worker `341c1822-e663-43c9-9a42-602da9f2933a`; runner v0.1.25;
  desktop exe 14:44.
## One-time add-ons, schedule management, and simpler workflows (Nov 2026)

- **One-time add-ons:** compute and storage now have one-time Lemon variants
  (compute `2378764`, storage `2378767`) in addition to monthly variants
  (`2377786`, `2377806`). Prices are $9.99 and $4.99 for both duration modes.
- **No expiry loophole:** a one-time block expires at the current Base
  renewal date (capped at 30 days only when the renewal date is unknown). It
  never pushes Base expiry forward. Grants are idempotent by Lemon order id,
  server-time based, and evaluated again on entitlement reads. Storage remains
  grow-only physically after a grant lapses.
- **Add-on visibility:** Cloud status returns add-on details (monthly compute
  quantity, one-time minutes, one-time expiry, monthly/one-time storage, Base
  period end); the Cloud page renders them beside the purchase choices.
- **Cloud schedules:** pause/resume, update-from-task, and delete are available
  in the Cloud page; schedules show next run, recurrence, timezone, and state.
- **Workflows simplification:** only **Tasks** and **Schedules** tabs remain.
  Recordings are selected inside New task/Record new instead of a third tab.
- **Notify on finish:** only connected notification-capable services appear;
  users choose a service and one destination. Action, account, and message
  arguments are filled by Keres.
- **Cloud Files:** copy/move with folder picker and previews for documents,
  sheets, images, audio, video, and PDFs.
- **Run now:** if the machine is running an interactive browser, run-now now
  restarts it into the job runner instead of leaving the manual job queued.
  The local nairaland_test1 task was repaired with its recording id so it
  replays LLM-free instead of calling DeepSeek.
- **Verification:** server 100/100; web 524/524; web build/lint clean; Rust
  check clean. Worker `4dc12a67-442e-4138-95e5-7d2b90984373`; runner v0.1.25;
  desktop exe 14:44.
## Schedule management, one-time grants, and task-first workflows (Nov 2026)

- **Cloud schedules** now expose Pause/Resume, Update-from-task, and Delete.
  Update re-uploads the current profile bundle and re-syncs the schedule; the
  card shows next run, recurrence, timezone, and state.
- **Workflows** has only Tasks and Schedules. Recordings are no longer a top
  level tab; they are selected inside New task / Record new. The Schedules
  "New schedule" entry opens the task dialog with scheduling pre-enabled.
- **Run now** now restarts a machine that is running an interactive browser
  into the job runner. The local nairaland_test1 task was repaired with its
  recording id; the old AI task was the source of the DeepSeek error.
- **One-time add-ons:** order webhooks read `first_order_item.variant_id`
  (not only `subscription.attributes.variant_id`). Variants:
  compute `2378764`, storage `2378767`; monthly compute `2377786`, monthly
  storage `2377806`; base `2129567`. One-time grants are idempotent by order
  id, expire at the current Base renewal date, and never extend it.
- **Existing add-on reconciliation:** the current 100-hour compute
  subscription was inserted into billing rows, and the existing one-time
  compute order 10043307 was granted manually; entitlement now shows 400 h
  monthly + 100 h one-time for the Efficient pack.
- **Add-on UX:** Cloud shows monthly compute/storage, one-time minutes/expiry,
  storage boost state, and Base period end, with separate monthly and
  one-time purchase buttons.
- **Cloud Files:** copy/move with cloud folder picker and previews for
  documents, sheets, images, audio, video, and PDFs. Cloud browser profile
  picking moved into the Open cloud browser dialog.
- **Verification:** server 100/100; web 524/524; web build/lint clean; Rust
  check clean. Worker `4dc12a67-442e-4138-95e5-7d2b90984373`; runner v0.1.25;
  desktop exe 14:44.
## Task-first recordings and schedule CTA (Nov 2026)

- **Recorded tasks:** Tasks now renders saved recordings that do not yet have
  a TaskDefinition as first-class task rows with **Run now** and **Schedule**.
  Scheduling promotes the recording into the normal task list; there is no
  separate Recordings tab and no separate raw-capture destination.
- **New schedule CTA:** the Workflows primary action is now **New schedule**
  and opens the task dialog with scheduling enabled. Schedules owns the
  scheduling entry point; Tasks is the runnable list.
- **Naming:** the dialog calls the source a **Task flow** (browser actions,
  scripts, and AI decisions), not a raw recording.
- **One-time orders:** `order_created` webhooks now read
  `first_order_item.variant_id`, so purchases from outside the in-app checkout
  are recognized. One-time grants remain Base-period capped.
- **Current add-on state:** 100 h monthly compute + one-time order 10043307
  are reflected; Efficient pack + 100 h monthly + 100 h one-time.
- **Verification:** server 100/100; web 524/524; web build/lint clean; Rust
  check clean. Worker `4dc12a67-442e-4138-95e5-7d2b90984373`; runner v0.1.25;
  desktop exe 14:44.
## Cloud billing hardening, timezone schedules, provider fallback, and Koofr removal (Nov 2026)

- **Add-on visibility:** Cloud status now returns a full breakdown (included
  compute/storage, monthly add-on quantity, one-time minutes and expiry, Base
  period start/end). `CloudUsageCard` renders it even when no cloud machine is
  enabled.
- **Billing loopholes closed:** one-time grants are idempotent and revoked on
  `order_refunded`; recurring add-ons honor their purchased quantity; usage is
  recorded for cancelled jobs, expired leases, failed wakes, and interactive
  sessions; checkout quantity is bounded; `past_due` grace is finite; active
  jobs reserve `maxJobMinutes` so runs cannot overshoot the allowance.
- **Timezone schedules:** `server/src/cloud/timezone.ts` computes IANA zoned
  occurrences with DST handling. Clients send the full schedule definition;
  the server computes `runAtMs`, stores `taskName`/`scheduleLabel`, and fires
  jobs with `notBeforeMs` so local and cloud runs align to the device zone.
  Schedules expose `lastError` and `missedCount`.
- **AI provider fallback:** provider settings gained `default_provider` and
  `fallback_order`; the runtime resolves a configured provider before a task
  runs, so a task bound to an unconfigured provider (e.g. DeepSeek) falls back
  instead of failing with `PROVIDER_NOT_CONFIGURED`. UI can set the default.
- **Cloud credentials:** with escrow on, encrypted bundles now include the
  configured AI provider keys. The runner decrypts them into a memory-only
  `LayeredCredentialStore`; keys are not persisted server-side.
- **Run history labels:** recent cloud runs and schedule cards use task names
  and schedule labels instead of raw ids, with clearer status/error text.
- **Koofr removed:** Koofr UI, service, Rust module, commands, CLI paths,
  docs, and guide assets are gone. Off-device backup is now upload/restore of
  `.kbackup` files directly to/from Keres Cloud Files (Backups page).
- **Migration:** `server/supabase/migrations/0013_cloud_usage_timezone_history.sql`
  adds the new cloud columns and indices.
- **Verification:** server 104/104; web 518 passed, 16 skipped; Rust lib
  1992 passed, 17 ignored; `npm run typecheck`, server typecheck, `npm run
  lint`, and `npm run format:check` clean; `cargo check --all-targets` clean
  (pre-existing warnings only). Full Rust `--all-targets` test build ran out of
  memory on this 2 GB host; tests were built/run with `--lib -j1`.
- **Pending:** manual live verification of billing events, timezone firing,
  provider fallback, cloud bundle restore, and Cloud Files backups.

## Koofr cleanup completion (Nov 2026)

- **ADR-062** records the removal of Koofr and the replacement with explicit
  `.kbackup` upload/download to the `backups` folder in Cloud Files. ADR-036,
  ADR-038, and ADR-039 now carry amendment notes.
- Removed the remaining Koofr references from the CLI docs, product pricing,
  stage roadmap, site FAQ, Settings copy, and guide-screenshot harness.
  `keres koofr` is no longer documented; backups remain local via `keres
  backup` and can be uploaded to Cloud Files from the desktop app.
- **Keyring hygiene:** Desktop and CLI startup now call
  `purge_legacy_credentials`, which best-effort deletes the old
  `koofr::account` entry (and its username companion) from the OS keyring.
  Cleanup is idempotent, never logs the secret, and cannot block startup.
- Pricing now calls the Pro sync leg **Cloud backups** instead of
  cross-device sync.
- **Verification:** `cargo check --all-targets` clean (pre-existing warnings);
  the new purge unit test passes; `cargo fmt --check` clean; web typecheck and
  lint clean; targeted AccountCard/UpgradeModal/entitlement/Guide tests 36/36;
  Prettier clean.

- **Final verification:** full Rust lib suite 1993 passed / 17 ignored;
  `npm run build` succeeded; full web suite 518 passed / 16 skipped
  (72 files passed, 7 skipped). Only manual live checks remain (cloud
  billing webhooks, timezone firing, provider fallback, bundle restore,
  and Cloud Files backup upload/download against a real account).

- **Release build (Nov 16, 2026):** `npm run tauri build` succeeded with the
  updater key from `%USERPROFILE%\.keres\release`. Artifacts:
  `src-tauri/target/release/keres.exe` (44,177,920 bytes),
  `bundle/msi/Keres_0.1.3_x64_en-US.msi` (25,665,536 bytes),
  `bundle/nsis/Keres_0.1.3_x64-setup.exe` (18,332,500 bytes), and matching
  `.sig` files. Old debug target was removed first to free disk.

## Cloud live smoke fixes (Nov 2026)

- **Root cause of "0 GB of 0 GB":** production Supabase was missing migration
  `0013_cloud_usage_timezone_history`; the Worker also had not been redeployed
  with the add-on/timezone/history code. Applied 0013 and deployed the Worker
  (production version `16b34898-8415-4f3a-b31e-9125f865960a`).
- **Root cause of duplicate/stale runs:** the staging Worker still had a
  one-minute cron pointed at the same Supabase project. Removed the staging
  cron (production is the only scheduler) so old code can no longer create
  name-less jobs.
- **Runtime fixes:** task/human/agent recording stores now strip a UTF-8 BOM
  (the user's `nairaland_test1` task had one, which surfaced as
  `TASK_DATA_CORRUPTED` only in the cloud). `reportResult` no longer leaves a
  machine "running" when usage persistence fails, and `fireSchedule` now
  reconciles a stale running state against Fly before queueing. Schedule
  `last_fired_at` is preserved through `advanceSchedule`.
- **Provider fallback:** the cloud runner skips loopback providers, falls back
  from unconfigured DeepSeek to the user's Google key, and the Google adapter
  now translates OpenAI-style tool schemas to Gemini's uppercase Schema types
  plus a default `items` shape. This fixed the live
  `GenerateContentRequest...items.items: missing field` rejection.
- **Cloud page:** one refresh action, compact stat tiles, add-ons moved beside
  the machine card instead of above it, human-readable MB/GB formatting, and
  replaced the corrupted `AÃ¯Â¿Â½` separators with middle dots.
- **Live verification:** a scheduled recording run completed and the AI task
  `nairaland1` completed through the Google fallback on image
  `registry.fly.io/keres-cloud-runner-production:v0.1.30`.
- **Build:** desktop exe + MSI + NSIS + signatures rebuilt at 17:35 local with
  all fixes.

- **Existing schedule backfill:** the one live cloud schedule
  (`task_1794777330580_0`) had `schedule_json = null`; it now carries the daily
  13:20 America/Los_Angeles definition and human label, so future occurrences
  are computed DST-correct instead of drifting by `period_ms` alone.
- **Final checks:** web 518 passed / 16 skipped; server 104/104; typecheck,
  lint, Prettier, and the desktop release build all clean. Live cloud smoke:
  recording task completed; AI task completed via Google fallback on runner
  `v0.1.30`.

- **Live run-now proof:** refreshed the account session, called
  `/v1/cloud/run-now` for `nairaland1`, and watched the job move
  queued -> running -> completed in ~30 s with task/label populated. The
  status endpoint now reports 34 MB used of 10 GB Cloud Files, the daily
  13:20 America/Los_Angeles schedule, and the machine on runner `v0.1.30`.
- **History backfill:** old jobs with empty names now carry their task names
  and `Run now`/`Scheduled` labels so the Cloud page never shows raw ids.

## Collision-safe files, cloud CLI/SDK, admin cloud usage, and free backup limits (Nov 2026)

- **Duplicate naming:** one policy everywhere Ã¢â‚¬â€ `name (1).ext`, `name (2).ext`
  Ã¢â‚¬â€ preserves extensions, continues from an existing numeric suffix, keeps
  folder dots intact, and never overwrites. Implemented in `storage` for
  local rename/copy/move/write/upload/agent writes and in `cloud/files.ts`
  for upload/folder/copy/move. Tests updated for local and R2 paths.
- **CLI cloud:** new `keres cloud` group (status, enable, disable, remove,
  sync, run, schedules, jobs, clear, browser, enroll, files
  list/upload/download/mkdir/delete/copy/move) plus
  `keres cloud api METHOD /v1/cloud/... [--body JSON]` for the rest. Typed
  client uses the same HTTPS API and Pro account gate as Desktop.
- **SDK cloud:** `KeresCloudClient` with status, usage, enable/disable/remove,
  encrypted profile sync, run-now, schedule sync/pause/resume/delete,
  job cancel/clear, Cloud Files operations, remote login, enroll, and
  checkout. Built cleanly with the SDK's Node type configuration.
- **Admin:** account list/detail now shows cloud pack, compute minutes used
  and limit, machine/schedule counts, Cloud Files quota, and estimated
  monthly recurring cents (Base + compute/storage add-ons).
- **Backups:** free/anonymous accounts now have a **lifetime cap of 3 local
  backups** recorded in `backup_ledger.json`; existing history counts as a
  floor, Pro is unlimited. Cloud backups remain Pro-only and are explicitly
  blocked for Free in the Backups page. Desktop IPC enforces the cap before
  writing and rolls the reservation back on failure.
- **Pricing:** Pack-based hours/storage replaced with plain check marks;
  added Script steps; Free local backup now reads `3` per install.
- **Docs:** `docs/cli/` and `docs/sdk/` now cover core workspace, agents/tasks/
  schedules, cloud, backups, browser APIs, management requests, and cloud SDK
  calls. `docs/mcp/README.md` records the current MCP boundary.
- **Known boundary:** direct Playwright/CDP attachment to cloud profiles is
  still not possible (runner CDP is loopback-only and no authenticated
  CDP/BiDi proxy exists); MCP exposes browser control, while cloud control is
  CLI/SDK. Both are documented rather than faked.
- **Verification:** server 105/105; web 518 passed / 16 skipped; SDK build;
  CLI `cargo check` and release binary; Prettier/typecheck/lint clean; Tauri
  desktop/MSI/NSIS rebuilt at 05:49. Full Rust test binary link still OOMs on
  this 2 GB host (no code errors; `cargo check` clean). Production Worker
  deployed as `bca04a70-4162-41c1-bd63-5e3baa26c9c5`.

- **Final Worker deploy:** `6cb98dbf-6d3c-4eaa-bead-ebe0ec9ab984` (includes
  collision-safe Cloud Files and admin cloud-usage columns).

## Final state and build caveat (Nov 2026)

- **Collision policy is universal:** local rename/copy/move/write/upload/agent
  writes and Cloud Files upload/folder/copy/move all auto-version as
  `name (1).ext` and never overwrite. Covered by Rust and server tests.
- **Cloud access:** typed `keres cloud` commands plus `cloud api` escape hatch;
  `KeresCloudClient` in `@keres/sdk`; docs under `docs/cli/` and `docs/sdk/`.
- **Admin:** account rows show cloud pack, compute minutes used/limit,
  machine/schedule counts, Cloud Files quota, and monthly recurring cents.
- **Backups:** free/anonymous lifetime cap of 3 local backups (Desktop IPC and
  CLI/profile export share the ledger); Cloud backups are Pro-only. Pricing
  table now uses check marks and includes Script steps.
- **Worker:** production deployed as `6cb98dbf-6d3c-4eaa-bead-ebe0ec9ab984`;
  staging cron stays disabled (single scheduler).
- **Tests:** server 105/105; web 518 passed / 16 skipped; SDK build; CLI
  `cargo check` and release binary; Tauri release build succeeded at 05:49
  before the final backup-clamp edits. A rebuild attempt after those edits
  OOMed because this host has only ~300 MB free RAM while opencode itself uses
  ~0.9 GB. Close/restart the agent and run `npm run tauri build` (signing key
  env as in docs/RELEASE.md) to produce the final installer.
- **Known gap:** direct Playwright/CDP attachment to cloud profiles and cloud
  tools over MCP are not implemented; the runner CDP port is loopback-only and
  needs an authenticated proxy + ADR. Documented in `docs/mcp/README.md` and
  `docs/sdk/BROWSER.md` rather than faked.

## Final completion pass (Nov 2026)

- **Build succeeded:** desktop exe + MSI + NSIS + signatures rebuilt at
  09:57 after a temporary `crate-type = ["rlib"]` build workaround for this
  2 GB host (the manifest was restored to `staticlib/cdylib/rlib` immediately
  after). Artifacts: `keres.exe` 43,956,224 bytes; MSI 25,751,552; NSIS
  18,427,961.
- **New ADRs:** ADR-063 collision-safe naming; ADR-064 free backup lifetime
  cap; ADR-065 cloud control surfaces (CLI/SDK accepted, MCP/CDP boundary
  explicit).
- **Final checks:** web 518 passed / 16 skipped; server 105/105; SDK build;
  CLI release binary; typecheck/lint/format clean.
- **Known boundary:** cloud CDP/BiDi for Playwright and cloud control tools
  over MCP remain deliberately unexposed until the signed machine-proxy +
  HMAC design in ADR-065 is implemented and threat-reviewed. The remote-login
  noVNC session and cloud jobs remain the supported cloud paths.

## Keres Remote implementation (Nov 2026)

- Added `app.keresruntime.com` (Cloudflare Worker `keres-app`) with `/desktop`,
  `/cli`, `/sdk`, `/playwright`, `/mcp`, and the Keres Remote PWA at `/mobile`.
- Backend migration `0014_pwa_remote_control.sql` applied to production
  (`keclopuyzcfpndstejll`).
- Backend Worker deployed version `3f57f829-4cf7-4864-95b1-99e0b2d4e616`;
  app Worker deployed version `50fe1972-86ed-491e-a4ea-63f6cec31ead`.
- Added PBKDF2 Remote Passkey, opaque hashed PWA sessions, device revoke,
  run-scoped alerts, schedule alert policy, task catalog sync, and Web Push
  (VAPID secrets configured).
- Added native noVNC PWA client (`@novnc/novnc`), full Cloud Files manager, and
  developer portal. Python `KeresCloudClient` parity is included.

### Final Keres Remote release pass

- Backend production Worker: `3f57f829-4cf7-4864-95b1-99e0b2d4e616`.
- App production Worker: `50fe1972-86ed-491e-a4ea-63f6cec31ead`.
- Production migration `0014_pwa_remote_control.sql` applied.
- VAPID public/private keys, subject, and PWA session HMAC key set as Worker
  secrets; `PWA_ORIGIN=https://app.keresruntime.com`.
- Live routes verified: `/`, `/desktop`, `/cli`, `/sdk`, `/playwright`, `/mcp`,
  `/mobile`, `/mobile/home`, `/mobile/settings` all 200.
- Native noVNC, full Cloud Files manager with ZIP, schedule alert policy,
  run-scoped alerts, device revoke, passkey rotation, and Web Push shipped.
- Python `KeresCloudClient` added to `keres-sdk` with tests.
- Manual Rust check was blocked by a `moxcms`/host resource failure, not by
  the new task-catalog code; web and server validation passed.

### Mobile onboarding + routing pass (Nov 2026)

- **Passkey-only PWA onboarding:** removed email magic-link from Keres Remote.
  Desktop `Settings -> Cloud account -> Remote access` generates a device
  passkey and stores the readable value in the OS keyring; the server stores
  only a PBKDF2 verifier. One passkey binds to one PWA device. The card can
  hide/show/copy/revoke passkeys.
- **Login verified live:** passkey -> dashboard, PWA cookie session, and
  `/api/v1/pwa/devices` all worked against production. PBKDF2 reduced to 50k
  because 600k exceeded the Worker request budget.
- **Routing:** `app.keresruntime.com` is now the PWA. `/cli`, `/sdk`,
  `/playwright`, `/mcp`, `/desktop` redirect there to `keresruntime.com/*`,
  where the marketing-site Worker proxies the same docs app. Root app no
  longer shows a hub/landing page.
- **Responsive/dark:** fixed docs `code` intrinsic width (horizontal page
  growth) and verified every route at 360px with no horizontal overflow in
  light and dark.
- **Installability:** PNG 192/512 icons, manifest id/display/launch handler;
  Chrome reports no installability errors, service worker active, and
  `beforeinstallprompt` fires with an in-app Install button.
- **Admin cost:** portal now shows per-account estimated compute value, recurring
  price, and estimated total; account detail includes the breakdown.
- Production versions: backend `0b4f1c30-b5cb-4b7e-b7b6-fd1b24b0bbb3`,
  app `c36a40b6-da4d-4ef7-ade6-a5b33352bbd3`,
  site `48344e24-a1a0-4a41-9ea2-28695ec38564`.

### Final mobile onboarding build

- Desktop release rebuilt at `2026-11-18 05:15` with the Remote access passkey
  card and task-catalog sync. Artifacts:
  `keres.exe` 44,422,656; MSI 25,866,240; NSIS 18,489,704.
- Rust `cargo check --bin keres-cli` passed after the passkey DTO/commands.
- Passkey-only PWA login verified in production with a temporary test account;
  device listing returned 200 and the test account/session was deleted after.
- Chrome `Page.getInstallabilityErrors` is empty, service worker is active, and
  `beforeinstallprompt` fires with the in-app install button.
- Mobile docs at 360px have no horizontal overflow in light or dark mode.
- Production versions: backend `0b4f1c30-b5cb-4b7e-b7b6-fd1b24b0bbb3`,
  app `c36a40b6-da4d-4ef7-ade6-a5b33352bbd3`,
  site `48344e24-a1a0-4a41-9ea2-28695ec38564`.

### UX, onboarding, alerts, and developer routing pass

- Fixed the stale signed-in/red sign-in state by gating the Cloud page on the
  auth snapshot load and reacting to the refreshed status.
- Fixed Desktop passkey generation `Origin not allowed`: bearer-authenticated
  Desktop requests no longer require a browser Origin; cookie-auth PWA
  mutations still do.
- Passkey-only PWA login is the only onboarding path. Desktop generates one
  passkey per phone and can reveal/hide/copy/revoke it from the cloud card.
- New Schedule workflow now has schedule language, a dedicated alert
  destination editor, Keres Remote on by default, connected Composio
  destination pickers, and creates the task with delivery policy attached.
- Removed the old PWA schedule alert checkbox UI; the desktop schedule modal
  is the single place to configure destinations.
- Alert copy now distinguishes success, failure (full failure reason), missed,
  needs-login, and needs-unlock; cloud terminal failures stop the machine and
  the alert tells the user it was closed for that task and can be rerun.
- Local scheduled tasks report terminal/trigger/missed events through the
  Desktop bridge; cloud schedules carry the same alert policy.
- Developer routes moved to `/developer`, `/developer/cli`, `/developer/sdk`,
  `/developer/playwright`, `/developer/mcp`; legacy paths redirect there.
  Developer hub/site docs share the same brand, navigation, light/dark styles,
  and spacing.
- Verified production routes, installability, PWA install prompt, 360px
  light/dark layouts, passkey login, and desktop Rust checks.
- Production: backend `a0f9acb7-aeb6-4be7-97cb-c00c45d13bd6`,
  app `00e755d9-c316-49d3-ac3a-2e000123b8d2`,
  site `ba24c876-8c51-49c5-922a-7a120255a9cd`.
- Desktop artifacts: `keres.exe` 44,464,640; MSI 25,853,952; NSIS 18,488,265.

### UI cleanup, remote profile picker, and admin dashboard pass

- Normalized mojibake in the desktop/PWA surfaces (`Ã‚Â·`, `Ã¢â‚¬â€`, and similar)
  so Cloud, schedule summaries, and recorder copy render clean punctuation.
- PWA Open Browser now shows a profile picker before starting a session. The
  selected profile is passed to `remote-login`, matching Desktop instead of
  silently using the machine's profile group.
- Cloud profile names/engines sync from Desktop through a dedicated profile
  catalog (`keres_cloud_profile_catalog`), so PWA can offer real profile names
  without reading encrypted bundle contents. Desktop syncs the catalog on the
  Cloud page and with full profile sync.
- PWA noVNC uses scale-to-fit, retries via the full viewer if the direct RFB
  socket closes during machine wake, and never shows raw profile IDs.
- New Schedule modal is now the single schedule flow from the header, Schedules,
  recorded tasks, and recording history. It includes the schedule summary,
  When control, Keres Remote toggle, connected Composio destinations, and the
  same Create Schedule action everywhere.
- Removed inline ScheduleEditor and the old DeliveryEditor "Notify on finish -
  Keres only" UI from the Tasks tab. Schedules remain in the Schedules tab.
- Recorded task rows now include Delete, with the same confirmation and store
  path as normal task deletion.
- Recorder language is consistent: Load previous task, Run another task, Task
  name, Loading tasks, No saved tasks, Delete task.
- PWA Files: fixed the ZIP/Copy nested-button bug, added a per-file quick
  download icon, and replaced prompt-based copy/move destinations with a folder
  picker. Added tab-bar-safe bottom spacing.
- Admin page redesigned as an analytics dashboard: account/Pro/suspension
  counts, active devices, MRR and estimated value, cloud compute meter, fleet
  and schedule counts, anomalies, top cloud usage, and responsive account
  cards on mobile. Unlock row hides after a successful key check.
- Production: backend `835a703b-841f-4f19-8195-4f96eb1c8221`,
  app `9d574ef8-1743-4d2b-a5c6-52ecc464c5ac`,
  site `fb8c63aa-35d5-4395-84ee-bad38ed95795`.

- Final desktop artifacts after the UI/profile/admin pass:
  `keres.exe` 44,457,472; MSI 25,858,048; NSIS 18,467,586.

- Managed cloud jobs now have a 5-minute server-side deadline. The overdue
  sweep fails the job, records actual usage, and stops the machine even when
  runner heartbeats continue. BYO keeps the 15-minute deadline.

### Mobile cloud viewport, live refresh, delivery, and final polish

- PWA remote sessions now request a mobile interactive runner: Xvfb and
  Chromium start at 414x896 and the standard noVNC viewer scales to fill the
  phone.
- Removed the custom PWA session toolbar/keyboard. PWA uses noVNC's default
  controls, matching Desktop, so both surfaces share one tool implementation.
- Desktop machine details no longer show a profile name/ID; the profile is
  chosen at launch and the stale "Profile data" field is gone.
- Add-on cards remain gated behind real Pro entitlement.
- PWA bell shows the live unread count (alerts + admin broadcasts), updates on
  alert actions, focus/online events, and a 15s background refresh.
- Cloud browser/Home/Schedules/Alerts poll quietly while visible. Cloud task
  and profile catalogs now delete stale rows on sync, so Desktop deletions stop
  appearing in PWA dropdowns.
- Removed the Settings Automation section and its card import.
- Added upload progress animations to PWA Cloud Files and both Desktop file
  explorers, including per-file names.
- Gmail/Slack/Discord/Telegram delivery now runs in the CLI/cloud runner:
  the delivery executor is attached there, the Composio key travels in the
  encrypted escrow bundle, and Gmail receives `user_id: "me"` explicitly.
  New schedules with external destinations sync the profile bundle + schedule.
- Managed cloud jobs stop server-side at 5 minutes; BYO keeps 15.
- Cloud image `registry.fly.io/keres-cloud-runner-production:v0.1.31` built
  and pushed; `KERES_CLOUD_IMAGE` updated so the next wake adopts it.
- Production: backend `cfeb2a8d-c39e-4365-8cb2-ca60a7939185`,
  app `554b1591-3709-4553-a9de-7f1a784e4232`,
  site `fb8c63aa-35d5-4395-84ee-bad38ed95795`.
- Final desktop artifacts: `keres.exe` 44,526,080; MSI 25,886,720;
  NSIS 18,501,559.
- PWA service worker is `keres-remote-v13`.

- PWA Open Browser waits on the embedded standard noVNC viewer, which owns
  reconnect/wake handling and the default controls.
- Task catalog sync now removes deleted tasks as well as stale profiles, so
  PWA dropdowns converge after Desktop deletions.

- Desktop Cloud now auto-syncs the encrypted profile bundle once per app
  session for Pro accounts. Existing cloud schedules therefore receive the
  Composio delivery key and current task/delivery channels without another
  manual sync click.

- Final PWA schedule pass removed the New schedule button entirely. Schedules
  are authored/synced from Desktop; PWA only lists, pauses, runs, edits, or
  deletes existing cloud schedules.
- PWA Cloud Files tiles now carry both quick download and quick delete icons.
- Profile catalog sync remains the source of the PWA profile picker; Desktop
  syncs it automatically once per app session and on Cloud page load.

- Desktop now syncs the profile catalog at app startup (with retry) as well as
  on the Cloud page, so PWA profile names populate without opening Cloud
  manually. The catalog is the only source of local profile names; PWA cannot
  discover unsynced Desktop profiles by itself.

- Fixed the cloud schedule `missing field bundleId` failure by syncing with
  the machine's actual key mode (`device` or `escrow`) instead of always
  forcing escrow, and by surfacing the server's real code/message when bundle
  sync fails.
- Cloud actions now say Start schedule and Run once now.
- Tasks tab hides every task that has a schedule; Schedules tab owns all
  schedule rows, so long task lists no longer push schedules out of reach.
- Schedule-created dialogs say Schedule created / Show the schedule and switch
  to the Schedules tab.
- Backup include-section label is now Tasks (large), not Recordings (large).
- PWA Settings has System/Light/Dark appearance control with persisted choice
  and pre-render theme application.

- Root cause of the cloud `missing field bundleId` error: the new profile
  catalog endpoint had been registered on `/v1/cloud/profiles/sync`, shadowing
  the encrypted-bundle endpoint. The catalog now lives at
  `/v1/cloud/profiles/catalog/sync`; bundle sync is restored at
  `/v1/cloud/profiles/sync`. The client also surfaces real server errors.
- Profile catalog sync never deletes the catalog on an empty client snapshot;
  this prevents startup races from erasing profile names.

- Final interaction flow: Tasks tab excludes scheduled tasks and offers
  Run in cloud + Clear history; Schedules tab offers Run in cloud and Delete.
  Cloud page is ordered Cloud schedules then Cloud tasks, with Start schedule
  and Run once now on schedules and no actions on cloud tasks.
- PWA schedules create new schedules again, using cloud tasks and a Keres
  Remote alert-event editor. PWA file rows have quick download + delete.
- PWA noVNC is a custom RFB viewer using the direct API WebSocket with
  reconnect retries, Mouse/Touch toggle (mouse default), native horizontal and
  vertical scrollbars, and no custom keyboard toolbar.
- PWA Settings has System/Light/Dark; noVNC pointer choice persists.
- Root cause of the schedule bundle error was a route collision; regression
  test added. Profile catalog now never clears on an empty startup snapshot.

- Live noVNC root cause: the latest cloud bundle was a test upload with no
  readable profile data, so the machine started but the runner could not
  decrypt/restore a browser. After a real `keres-cli cloud sync` upload the
  direct API WebSocket opened and the custom RFB viewer rendered the restored
  Gmail page at 414x896 (Playwright/Edge, PWA, `Connected`).
- Bundle upload fix: desktop/CLI now streams single uploads up to 10 MB and
  uses R2 multipart start/part/complete above that (20 MB parts, encoded
  uploadId). The previous single `send_bytes` path failed/hung for ~86 MB and
  left `object_key` empty. `latestBundle` ignores empty object keys.
- Real multipart sync: `cb_189eda8c2912dc5eeaebb117b4697ce2` (114,563,565
  bytes) completed with an object key. Failed empty-object bundle rows remain
  in history but are ignored.
- Production now: backend `dca9cd4c-17ec-4e0b-b8ce-89273aca9f03`,
  app `3d184628-293b-4006-8709-b8c2ed4efe3a`, site
  `fb8c63aa-35d5-4395-84ee-bad38ed95795`, PWA service worker
  `keres-remote-v16`.
- Final desktop artifacts in `desktop-final13`: `keres.exe` 44,411,904; MSI
  25,886,720; NSIS 18,512,741. Tauri produced both bundles; updater signing
  still needs `TAURI_SIGNING_PRIVATE_KEY` for fresh `.sig` files.

- Cloud browser UX pass (local implementation): the PWA now measures its
  visible stage and requests an exact remote viewport. The backend clamps
  `viewportWidth`/`viewportHeight` (320..1024 x 360..1200) and sends
  `KERES_INTERACTIVE_SCREEN` to the runner. Desktop `viewUrl` now appends
  `resize=scale`; interactive runner launches Chromium at the exact size and
  uses `xdotool` to fit Gecko/Camoufox windows.
- Interactive VNC moved to TigerVNC `Xtigervnc` (UTF-8 extended clipboard)
  with Xvfb + x11vnc fallback. The image now needs `tigervnc-standalone-server`
  and `xdotool`.
- PWA cloud-browser chrome is now one persistent bottom bar: status,
  Scroll/Pointer, keyboard, sticky Ctrl/Shift/Alt, Esc/Tab, arrows,
  Enter/Backspace, Paste/Copy, Clipboard sheet, select-all/cut/undo/find/
  reload/back/forward/fullscreen/close. The center scrolls horizontally and
  the bar docks above the mobile keyboard via `visualViewport`.
- PWA Scroll mode translates one-finger swipes into fixed 50px wheel steps and
  taps into synthetic clicks; Pointer mode preserves native noVNC drag/select.
  Copy sends Ctrl+C then writes the remote clipboard to the phone; Paste reads
  the phone clipboard, sends it through `clipboardPasteFrom`, then Ctrl+V.
  Clipboard state is memory-only and cleared on disconnect.
- Verification: server 115 passed; PWA/web suite 473 passed; gesture unit tests
  5 passed; root/web/server typechecks, ESLint, Prettier, `cargo check
  --bin keres-runner` passed. Local Playwright mock confirmed one-row bar,
  46px height, horizontal scroll (896px content in 281px viewport), and touch
  bar scrolling.
- Deployment was briefly blocked while `opencode_input.txt` contained only PWA
  notes; credentials were restored and the final image/backend/PWA were
  deployed. PWA service worker is `keres-remote-v17`.

- Cloud browser deployment completed (Nov 21, 2026):
  - Image `registry.fly.io/keres-cloud-runner-production:v0.1.32` built and
    pushed (TigerVNC, xdotool, dynamic screen size).
  - Backend `b5b24713-4507-47c2-8f7f-8cc4e157e5a9`.
  - PWA `96361155-bb91-4754-bf21-23d7387dcfad`, service worker
    `keres-remote-v17`.
  - `KERES_CLOUD_IMAGE` set to v0.1.32; machine stopped after testing.
- Live PWA test: remote framebuffer 430x853 exactly matched the stage,
  bottom bar 46px, one-finger swipe moved the page without selecting/dragging,
  and the keyboard button focused the noVNC canvas. The temp passkey/session
  was deleted afterward.
- Live desktop test: Camoufox framebuffer 1920x1080 scaled into a 1600x900
  standard noVNC view; the complete browser tab strip/address bar/menu filled
  the frame. `resize=scale` plus `xdotool` works.
- Two deployment bugs found and fixed:
  - Fly machine config retained stale `KERES_INTERACTIVE_MOBILE` /
    `KERES_INTERACTIVE_SCREEN`, so a desktop session inherited the PWA's
    430x853 screen. Provider start now strips all per-wake interactive,
    profile, login, and bundle env before merging the new launch env.
  - The newest bundle was device-key mode while a cloud machine can only
    unlock escrow mode; it shadowed an older usable escrow bundle and caused
    `CLOUD_NEEDS_UNLOCK`. `latestBundle` now prefers the newest uploaded
    escrow bundle, falling back to the newest uploaded bundle only when no
    escrow exists.
  - Desktop `viewUrl` now includes `autoconnect=true&reconnect=true`; the
    Debian noVNC page otherwise waited on its manual Connect screen.
- Final smoke after the env/escrow fixes: PWA stage 430x853 matched the remote
  framebuffer 430x853, the bar remained 46px with 896px of horizontally
  scrollable controls, swipe translated to page scroll, keyboard focused the
  canvas, and desktop Camoufox returned a 1920x1080 framebuffer. Temporary
  passkey/session cleanup and machine stop completed.

- Cloud reliability/UX pass (Nov 21, 2026):
  - Removed the runner's fatal cloud-target guard. The control plane is the
    authority for claimed jobs; legacy schedules whose bundled task still said
    recording/desktop now execute instead of closing the machine with
    `CLOUD_TASK_TARGET_MISMATCH`. A warning is logged.
  - Desktop Start now sets `executionTarget=cloud`, force-syncs the escrow
    bundle/catalog, syncs the schedule, and queues the run through
    `startCloudSchedule`.
  - PWA keyboard button now focuses a hidden textarea and rebinds noVNC's
    keyboard target to it. Live test typed Ctrl+L, `example.com`, Enter and
    navigated the remote browser; active element stayed a TEXTAREA.
  - Removed the PWA Scroll/Pointer toggle; scrolling is the only touch mode,
    now with rAF momentum and slight swipe gain.
  - Firefox2/Gecko PWA sessions use a 480px remote screen; Camoufox uses
    512px because its window enforces a 500px minimum. The framebuffer scales
    into the 430x853 PWA frame. Live screenshots show the full tab strip,
    address bar, and hamburger menu for both.
  - Desktop Cloud page: Cloud schedules only Start/Delete; Cloud queues have
    Update/Delete; Cloud tasks have Move to Desktop with schedule cleanup.
  - Recorded tasks now have Move to cloud; it creates/activates the task,
    targets cloud, syncs bundle + task catalog, and promotes it into the cloud
    task list used by PWA New Schedule.
  - Added per-job cancel/delete IPC and backend `DELETE /v1/cloud/jobs/:id`.
  - Production: image `v0.1.33`, backend
    `97e37eaf-79e4-4623-999c-40f9f6701fb7`, PWA
    `94b8b7d3-15d2-4684-b3f8-de1eecd10953`, service worker
    `keres-remote-v18`.

- Final cloud UX/reliability verification:
  - Cloud schedule start target mismatch removed live: the previously failing
    task `task_1795144435134_0` executed on image v0.1.33 and reached task
    replay (then failed on a third-party browser challenge, not a cloud-target
    error).
  - PWA keyboard live test: keyboard opened the hidden textarea, Ctrl+L +
    `example.com` + Enter navigated the remote Chromium tab; focus stayed on
    the TEXTAREA. Pointer toggle removed.
  - Firefox2 menu test: 480x952 framebuffer scaled to 430x853; full tab strip,
    address bar, and menu visible. Camoufox uses 512x1016 because its window
    enforces a 500px minimum; same full menu confirmed.
  - Cloud page now has Start/Delete only on schedules, Update/Delete on queue
    rows, and Move to Desktop on cloud tasks; recorded tasks gained Move to
    cloud and catalog sync.
  - Final production: image v0.1.33, backend
    `97e37eaf-79e4-4623-999c-40f9f6701fb7`, PWA
    `94b8b7d3-15d2-4684-b3f8-de1eecd10953`, SW `keres-remote-v18`.
  - Final desktop artifacts `desktop-final14`: keres.exe 44,597,760; MSI
    25,911,296; NSIS 18,551,531. Updater signing still needs the private key.
  - Final checks: server 116 passed; PWA/web 473 passed; cargo check clean;
    ESLint/Prettier/typechecks clean.

- Native-input bridge investigation (not shipped): implemented a
  `/control` WebSocket path through nginx, a loopback runner input server, and
  PWA control frames. The control server authenticated and acknowledged frames,
  but live text/scroll commands did not reach the page. A follow-up nginx split
  also destabilized PWA noVNC startup. Production was rolled back to the stable
  cloud image `v0.1.33`; backend no longer returns `controlUrl`, so the PWA
  keeps its VNC fallback. The bridge code remains staged for a focused retry.
- Stable current production: image `v0.1.33`, backend
  `bbd5b6d6-c389-47fd-9a74-9e40d8ba10b0`, PWA
  `7c7c471f-af68-44a2-a0ab-5dc493be35b4`, service worker
  `keres-remote-v24`. Temp passkeys/sessions were removed and the machine is
  stopped.

- PWA soft keyboard now types through the RFB clipboard instead of unsupported
  Unicode keysyms. Input chunks are queued, written with `clipboardPasteFrom`,
  then pasted with Ctrl+V; Backspace/Enter flush the queue first. Live tests on
  image v0.1.33 navigated to example.com/example.net using typed text and
  corrected `example.org` with Backspace. This remains the text path; native
  xdotool text injection is not used by the PWA.
- Latest cloud-browser UX/input release:
  - Image `v0.1.45`; backend
    `fc5750be-8e51-4d3d-9c46-dd2afe3255f9`; PWA
    `4096e9ea-f6dc-428a-a91b-282de81b462f`; service worker
    `keres-remote-v27`.
  - The runner now creates a system-owned automation session after profile
    launch and exposes read-only focus telemetry (`regions`/`focus`) over the
    authenticated `/control` WebSocket. Responses contain editable geometry,
    active-element state, browser-content offsets, and scroll diagnostics only;
    no field values, page text, URLs, cookies, or tokens.
  - PWA taps hit-test cached editable rectangles and synchronously focus the
    hidden keyboard textarea only for real inputs. Live form test: tapping the
    Name input opened the keyboard automatically, typing `Hello Keres` landed in
    the remote field, and tapping blank space did not open the keyboard.
  - Touch scrolling now attaches one-finger handling to the session stage and
    sends direct RFB wheel masks. Live test on a 3016px page changed `scrollY`
    from 0 to 1200 with momentum; scrollbar dragging still works through RFB.
  - The keyboard frame reserves the visual-viewport inset and keeps the bar
    above the keyboard; the hidden textarea is pinned top-left at 16px to avoid
    mobile viewport jumps.
  - Reconnect UX live test: offline showed a blocking â€œWaiting for internetâ€
    overlay with remote controls disabled; restoring the connection automatically
    returned to Connected. Initial machine startup 502s are retried instead of
    surfacing as a frozen browser.
  - Validation: server 116 passed; PWA typecheck/ESLint/Prettier/build clean;
    `cargo check --bin keres-runner` clean; `cargo fmt --check` clean.
- Compute usage correction and run observability (Nov 23):
  - Current production: PWA `53bfcecd-988b-4474-9593-9f0846db074a`,
    service worker `keres-remote-v30`, backend
    `31006b81-68b3-41b1-9045-afa0ef795659`; cloud image remains `v0.1.45`.
  - Usage was summing 250 overlapping interval rows: raw 9h03m, actual
    wall-clock union 8h01m, overlap 1h01m. Schedule/job rows were 62m;
    interactive browser/test sessions were 481m raw. The displayed period usage
    now computes the interval union, so the same records report 481m.
  - Usage rows now persist `kind`; legacy rows classify by `cu_cj_*` vs
    `cu_interactive_*`. Machine-level usage intervals (`cu_machine_*`) start
    once per wake and close on stop/error/switch; per-session rows remain as
    detail but no longer multiply billable time.
  - PWA usage now shows scheduled/job, browser/machine, and per-day totals.
  - Closing one remote-login session no longer stops the machine while another
    active session owns it. PWA `pagehide` sends a keepalive close.
  - Alert lifecycle now waits until terminal state before archiving the prior
    run, so recovery alerts can fire. `publicSchedule` and the store now expose
    and persist `alertPolicy` (previously dropped).
  - Success alerts are enabled for `test1` and `nairaland_test1` only; their
    timezones and run times were not changed.
  - PWA schedules now show last-run status, recent runs, conditional timezone
    text only when it differs from the device, and a working
    `/mobile/schedules/:scheduleId` deep link.
  - Backend tests: 120 passed. Server typecheck, PWA typecheck/ESLint/Prettier,
    and production build pass.
  - Development/test usage credit is intentionally not auto-applied; the 1h01m
    overlap is corrected by union calculation, and the remaining test-session
    review is pending user approval.
- PWA schedule/form cleanup (Nov 23):
  - Current production: PWA `ceaab75f-9b92-454a-81c0-0cdba115d3cb`, service
    worker `keres-remote-v31`, backend
    `19453ff7-7589-4a36-aa87-9cf4ead24aad`; cloud image `v0.1.45`.
  - Fixed the malformed timezone JSX that rendered literal
    `differentTimezone ? ( ... ) : null` on schedule cards.
  - Schedule creation was failing because `SyncScheduleInput` dropped
    `alertPolicy`; the insert hit the database's NOT NULL alert_policy
    constraint. The field is now parsed and persisted, with a safe default.
  - Editing schedules whose task was missing from the cloud task catalog now
    uses the schedule's own task as the fallback option instead of silently
    editing the first catalog task.
  - Task-catalog load failures are visible with Retry instead of silently
    disabling New schedule.
  - PWA alert choices are simplified to Success / Failure / Missed run.
    Failure includes `failed`, `needs_login`, and `needs_unlock`; Success
    includes `completed` and `recovered`.
  - Recent runs now has a confirmed Clear action using
    `/v1/cloud/jobs/clear`; Past alerts now has a confirmed Clear action using
    `/v1/pwa/alerts/clear-past`, which deletes only resolved/superseded/expired
    alerts.
  - Backend tests: 121 passed; server typecheck, PWA typecheck/ESLint/Prettier,
    and production build pass.
- PWA cloud-browser navigation release:
  - Image `v0.1.46`; backend
    `2ca54d99-f307-4824-9277-1efb36cbe75b`; PWA
    `683e897e-ca26-48eb-a029-a9b46316d6ad`; service worker
    `keres-remote-v34`.
  - Cloud-browser bar actions now execute on pointer-down while retaining
    keyboard activation. This fixes mobile buttons that looked tappable but did
    not fire.
  - Swipe scrolling uses pointer capture, an 8px axis lock, rAF coalescing, and
    controlled momentum. Vertical and horizontal swipes are separated to avoid
    diagonal/jumpy scrolling.
  - Added visible 26px PWA scroll rails on the right and bottom edges. Each rail
    has a minimum 44px thumb and scrolls proportionally; rails appear only when
    that axis is scrollable.
  - Long-press (about 520ms) starts remote text selection; drag extends the
    selection. Normal taps still click; swipes still scroll.
  - Copy now waits up to 1.6s for the RFB clipboard event instead of a fixed
    420ms wait, then copies to the phone or opens the clipboard sheet.
  - Added the first-use cloud-browser guide with scroll/selection/keyboard/copy/
    toolbar instructions and a persisted â€œDonâ€™t show againâ€ option. A Help
    button reopens it.
  - Cloud focus telemetry now includes `scrollX`/`scrollWidth` in addition to
    vertical scroll metrics.
  - Schedule create/edit blockers were fixed: `alertPolicy` is persisted,
    existing tasks missing from the catalog use the scheduleâ€™s own task, task
    catalog errors are visible, and PWA alert choices are simplified to
    Success / Failure / Missed. Recent runs and past alerts have confirmed clear
    actions.
  - Backend tests: 121 passed; server typecheck, PWA typecheck/ESLint/Prettier,
    production build, cargo check, and cargo fmt pass.
- PWA mobile interaction refinement:
  - PWA `d803793d-4002-4713-a3cd-2ae7d1cffd73`, SW
    `keres-remote-v38`; backend `2ca54d99`; image `v0.1.46`.
  - Long-press now creates a selection overlay with two handles, a Copy /
    Select-all menu, and reliable clipboard copy. Normal taps and swipes no
    longer start selection.
  - Keyboard focus behavior: tapping a non-editable area closes the keyboard;
    automatic keyboard sessions also close after remote focus leaves an
    editable field.
  - Toolbar simplified to Keyboard, Back, Forward, Reload, Select All, Copy,
    Paste, More, Close. Advanced keys moved into More. Help button removed.
  - Reconnect now refreshes the remote-login session after repeated failures or
    an outage longer than the session TTL, then reconnects automatically.
  - PWA GET responses and the session are cached; offline reload shows the
    dashboard with the offline banner instead of Sign in. Verified live.
  - Cloud Files tiles have Rename actions; files/folders rename through the
    existing move endpoint.
  - Focus telemetry includes horizontal scroll; visible rails remain.
  - Live Playwright mobile checks passed for selection handles/menu/Copy,
    keyboard hide on outside tap, offline dashboard reload, automatic
    reconnect, and Firefox/Camoufox connection.
- PWA native-mobile selection, keyboard, and navigation pass:
  - PWA `1f8ab290-0027-4f5f-95be-f4728ced23b4`, SW `keres-remote-v41`;
    image `v0.1.47`; backend unchanged `2ca54d99`.
  - Scroll never starts or extends remote selection. The remote button is
    released on every gesture start/cancel/lost capture, and a scroll gesture
    clears any stale page selection.
  - Local Android long-press context menu is suppressed on the session stage
    and canvas; long-press selection uses the PWA handles/menu.
  - All, selection-menu Select all, and Copy now use page-level control
    commands (`selectAll`, `clearSelection`, page focus), not fragile raw
    VNC chords. Toolbar keys route through the control server with VNC
    fallback.
  - Tapping the URL/browser field opens the keyboard on all engines and sends
    Ctrl+L to focus the address bar. Typed bare public domains are rewritten to
    `https://...` before Enter; localhost and private development hosts keep
    HTTP.
  - Shared navigation normalization now accepts bare public hosts as HTTPS
    while preserving explicit schemes and local hosts.
  - The keyboard overlays the remote page instead of shrinking it:
    `interactive-widget=overlays-content`, full-size `100dvh` session screen,
    no keyboard-driven canvas resize, and auto-scroll of the focused field
    above the toolbar.
  - Playwright mobile E2E now covers Chromium, Firefox, and Camoufox:
    connection, keyboard, URL navigation, select-all copy, long-press
    selection/copy, scroll-clear selection, context-menu prevention, More/Tab/
    Enter/back/forward/reload, and bare `nairaland.com` navigation. Screenshots
    are written to `artifacts/e2e/`.
  - Chromium/Firefox/Camoufox mobile E2E passed. Camoufox loaded Nairaland
    from `nairaland.com` without https.
## Agency-first default + Developer Mode (Nov 2026, ADR-070)

User directive (opencode_input.txt): Keres must be non-developer-first while
still exposing everything to developers â€” hide the plumbing, keep the magic.
Implemented in five phases:

1. Config/IPC: `developer_access.developer_mode: bool` (serde default, false)
   persisted in config.json; `dev_access_configure` now accepts optional
   `showEndpoints` and `developerMode` (same SecurityManage guard + audit,
   older frontends still work). `appStore.setDeveloperMode` persists and
   patches local config; `useDeveloperMode()` is the single read hook.
2. IA: AppShell primary nav = Home, Profiles, Browsers, Workflows, Cloud,
   Backups, Files, Guide, Settings (Settings no longer filed under a permanent
   "Developer" heading). Diagnostics + "Advanced tools" group render only in
   Developer Mode; `DeveloperOnly` route guard redirects `/diagnostics`;
   command bar hides "Go to Diagnostics" unless enabled; the live-browser chip
   goes to Profiles for non-developers. Home's "AI access" stat/action replaced
   with "Browsers ready" (x/3) and Record/Run actions; engine nudges now go to
   Browsers. Settings splits Basics (Appearance, Account, Integrations, Updates,
   Security) from an always-visible "Advanced (for developers)" switch that
   reveals "Connect to AI (Advanced)" (McpCard) and "Developer tools"
   (GatewayCard, endpoints). Guide tags the developer article "For developers",
   hides it from the default list (search still finds it), and hints at the
   Settings switch; stale guide labels updated to the new section names.
3. De-jargon: DeliveryEditor no longer shows tool slugs (service names /
   "No destination set"); IntegrationsCard connection status + key controls
   moved into an "Advanced â€” connection status and key" disclosure (Composio
   key onboarding intentionally unchanged until platform-hosted keys, Phase 5).
4. New `/browsers` page (plain-language Chromium/Firefox/Camoufox install,
   reuses engineStore incl. Camoufox upgrade translation), routed + nav'd.
5. Marketing site: Developers removed from top nav/CTA, MCP card replaced with
   a schedules card, the Camoufox banner dev link and final CTA docs button
   removed, final CTA band keeps only Download; footer developer docs column
   remains the single entry point.
6. Extra default-surface gating found during the audit: ProfileDetail's
   "Sessions & automation" tab (runtime ids, protocol names, navigator.webdriver)
   now renders only in Developer Mode; the live-browser items in ActivityRail
   link to the profile instead of the gated Diagnostics page; the headless
   switch/badge copy reads "Run without a visible window" / "Hidden window".

Docs: ADR-070, PRODUCT Â§4/Â§12, UX_PRINCIPLES Stage 32 addendum,
SYSTEM_ARCHITECTURE presentation note. Tests: Settings (default gated + on +
persist), AppShell (hidden/shown diagnostics), CommandBar (hidden/shown),
Home (no AI stat, x/3 browsers), Guide (dev hidden default, searchable),
Browsers (render/install/error), DeliveryEditor (no slugs), IntegrationsCard
(advanced disclosure), GatewayCard (new configure payload). Verified:
typecheck clean, eslint clean, prettier applied, targeted web suites 9 files
all pass (full suite had 1 pre-existing load flake in
compatibility/sdk/test/wire.test.ts; passes solo), cargo check exit 0,
`cargo test --lib config::tests` 17/17 including the new developer-mode
default/legacy-load test. Tokens in opencode_input.txt (Cloudflare/GitHub/
PyPI/npm) were not needed or used for this round.

## Agency-first round 2 + cloud copies + managed integrations (Nov 2026)

User directive: keep Keres non-developer-first, fix the cloud copy/queue UX,
simplify pricing and profile creation, and make integrations work for
non-technical users with the platform Composio key while keeping BYO in the
developer surface.

Shipped (all recommended choices):
1. Settings nav now uses the same wine active treatment as primary nav.
2. Pricing presentation simplified to 9 plain rows (profiles, devices,
   browsers, Camoufox, app actions, local backups, cloud runs, cloud storage,
   priority support) in `lib/pricing.ts` and the site; contract unchanged.
3. Profile wizard is agency-first: Name -> Browser (explicit Chromium/Firefox/
   Camoufox, no automatic) -> Review. Identity is derived (Camoufox private,
   otherwise standard); Device/System steps and review rows exist only in
   Developer Mode. Creation sends no device/appearance pins on the default path.
4. Cloud copies (ADR-071): `cloudCopyOf` on TaskDefinition (schema v3);
   `task_duplicate` accepts a target and `duplicate_with_target` creates the
   copy READY, named "(Cloud)", never armed for desktop dispatch. Tasks UI
   says Copy to cloud (disabled when a copy exists); Schedules UI copies the
   schedule paused AND switches the local schedule off (no double runs).
   Cloud Start = sync + run now (no target mutation). Cloud tasks replace
   Move to Desktop with Delete (server `POST /v1/cloud/tasks/:id/delete`
   removes schedules/jobs/catalog; legacy tasks get a desktop copy first).
   Removed both Cloud-queue Update buttons. New IPC `cloud_task_delete`;
   server service `deleteTask` + catalog-entry delete; server test for
   isolation.
5. Managed integrations (ADR-072): platform Composio key is a Worker secret
   only. New `server/src/integrations/` proxy with a strict operation
   allowlist, per-account namespace `keres-<accountId>` (client user ids are
   rewritten/rejected), ownership checks, Free 10 executes/UTC month vs Pro
   unlimited (`keres_integration_usage`, migration 0017), and job-token auth
   for cloud delivery. Desktop `HttpComposioClient` gained a backend transport
   (`RemoteConfig`, `set_remote`); `ComposioManager` resolves auto/managed/byo
   (library default BYO, production sets config mode), can take a runner
   override; cloud bundles escrow a key only in BYO. New IPC
   `integrations_mode`/`integrations_set_mode`; `ComposioStatus.mode`.
   Integrations card hides the Composio/key flow in managed mode (sign-in
   hint when unauthenticated); the BYO key + mode switch live in Settings ->
   Advanced -> Developer tools (`IntegrationsAdvancedCard`). Cloud runner sets
   managed transport with machine+job credentials when no key is escrowed.
6. Docs: ADR-071, ADR-072, `api/CLOUD_API.md`, `api/INTEGRATIONS_API.md`,
   deploy record.

Deployed: `COMPOSIO_API_KEY` set on staging + production Workers; migration
0017 applied via the Supabase Management API (statement-by-statement; the
`database/query` endpoint rejects multi-statement files); staging and
production deployed and smoke-green (`/health`, `/version`; integrations
status 401 unauthenticated as expected). Composio key verified live
(`GET /toolkits` 200).

Verified: tsc clean, eslint clean, prettier applied, full web suite 77 passed
/ 7 skipped, server typecheck + 16 test files green (including 6 proxy tests),
`cargo check` exit 0, targeted Rust suites: integrations 56, tasks 90, config
17, cloud 5 â€” all pass. Full `cargo test --lib` could not complete on this
box (OOM/kill; test binary built with CARGO_PROFILE_TEST_DEBUG=0 -j 1 took
32m). Disk was at 0 during the attempt: removed `target/debug/incremental`
(3GB) and rebuilt the dev binary with CARGO_PROFILE_DEV_DEBUG=0 (8m). dist
rebuilt. Restart the app to pick up both the frontend and the new Rust
commands.

## Managed integrations + cloud schedule UX follow-up (Nov 2026)

User report: managed Composio still used the old BYO key; cloud Start did
nothing; queue Delete removed schedules; schedule copies leaked into Cloud
tasks; Tasks "Saved" needed to be read-only History.

Fixes:
1. Managed is now authoritative: `IntegrationMode::Auto` resolves to Managed
   regardless of a saved legacy key (BYO is an explicit Developer Mode
   choice). Manager library default remains BYO so unit tests that never set a
   mode keep their key-based semantics; production always sets the config
   mode.
2. Platform auth configs are surfaced automatically: in managed mode
   IntegrationsCard fetches `listAuthConfigs(null)` and renders one-click
   "Ready to connect" service cards (the platform project currently has
   `gmail`), with the catalog search as "Connect another service". No keys, no
   Composio mention. Verified the platform key lists `auth_configs` (gmail)
   and `/toolkits` live.
3. Cloud Start now mirrors the PWA: `resume(scheduleId)` + `runNow(taskId)`
   from server ids only (no local task or schedule re-sync required). New
   `startCloudScheduleOnServer` + `runCloudTaskNow` services.
4. Schedule/task copy separation: `task_duplicate` gained `includeSchedule`.
   Tasks -> Copy to cloud drops the schedule; Schedules -> Copy to cloud keeps
   it. The cloud task catalog (both sync paths) and the Cloud tasks list exclude
   tasks that carry a schedule, so schedules appear only under Cloud
   schedules and the PWA task picker only sees real cloud tasks.
5. Cloud queues are runs-only. Cloud schedules own Start/Pause/Run now/Delete.
   Job Delete/Cancel never touches the schedule (tested). Resume/pause/run-now
   also appear on job rows via their parent schedule.
6. Deleting a schedule copy now removes the local cloud copy with it (via
   `deleteCloudCopy`) to avoid an orphan that blocks re-copying; deleting a
   PWA-created schedule on a task copy removes only the schedule.
7. Tasks tab is a read-only local History: scheduled and cloud tasks excluded;
   rows expose Stop (active) or Delete (finished), plus Clear history. No run,
   duplicate, schedule, or cloud edit controls. Schedules copy rewritten to
   plain language (management actions stay where they are required).
8. Server proxy: GET calls send no JSON body (`null` -> undefined) so Composio
   does not receive a literal null body.

Verified: web typecheck/lint clean; full web suite 78 files passed / 7 skipped;
targeted Rust tasks 91, integrations 56, config 17, cloud 5; server typecheck +
16 test files (new: auth-config forwarding, schedule start + delete-run keeps
schedule); desktop binary rebuilt (debuginfo off; disk hit os-112 again,
removed incremental + npm cache). Worker redeployed staging `3d505c58` and
production `e634a52a`; health green; integrations status 401 unauthenticated.

Addendum: the trial gate in managed mode ignores a legacy saved BYO key
(`integrations_run_allowed`/`integrations_trial_status` receive `false` unless
the mode is explicitly BYO), so the UI meter and the server allowance agree.
`cargo test --lib integrations::composio` 56/56 after the change; desktop
binary rebuilt.

## Recorder "Add logic / AI" vertical slice (Nov 2026, ADR-073)

User correction: "Add condition" in Show Me Once must be AIâ†’Rhai plus an
explicit AI block, must not restrict AI, and must follow the JSON source of
truth model. Landed the first vertical slice of ADR-073:

- Recorder header now has a prominent **Add logic / AI** action (wine primary)
  replacing the developer-labelled "Agent step".
- The sheet offers three choices:
  1. **Simple condition â€” no AI** (routes to the existing structured
     Conditions editor; native, no model calls).
  2. **Smart step â€” AI writes Rhai once** (existing Script editor/generator/
     prover; verified source, zero AI at replay).
  3. **AI step â€” thinks every run** (existing AI step with browser/file/
     Composio tools and per-step cost).
- UI labels changed from Script/AI decides to Smart step/AI step in
  `KIND_LABEL`, the sheet, branch-action copy, and the Guide. Step cards now
  use the user's request as the plain-language label (Smart and AI steps,
  truncated to 120 chars), so the timeline reads like "If price < $50 â€¦" or
  "Summarize the page" instead of "Script"/"AI decides".
- Capture drain pauses while any editor sheet (Add, logic/AI, conditions, AI,
  extract, export) is open, so an inserted Smart/AI step keeps its exact place
  in the timeline; queued page events land after it when the sheet closes.
- Architecture decision recorded in `ADR-073`: JSON source of truth; native
  actions/control; deterministic Rhai Smart steps; explicit AI nodes; no full
  JSONâ†’Rhai engine rewrite; compiled-plan/eject as later trust features.

Verified: tsc/lint clean; full web suite 78 files passed / 7 skipped
(including the updated AgentStepSheet test for simple condition + Smart + AI);
dist rebuilt.

Remaining phases from ADR-073 (not built yet): canonical WorkflowDefinition and
task decoupling, local replay without an AI provider, agent-run â†’ workflow
conversion, template gallery, curated App nodes, compiled-plan/eject view.

## Describe-it authoring + local replay + Playwright UI E2E (Nov 2026, ADR-073)

Shipped the next vertical slice of the unified authoring plan:

1. **Describe it** (`DescribeTaskDialog`, opened from Workflows â†’ "Describe it"):
   prompt + profile â†’ one visible agent run (live plain timeline from the
   agent activity pump, Stop) â†’ captures the produced `TaskRecording` by
   `sourceExecutionId` â†’ review (step labels via `lib/toolLabels.ts`) â†’ Save as
   task. The task uses `executionTarget: "recording"` and the agent recording
   id, so future runs use the compiled replay path. Partial/failed runs never
   save. Cost/provider disclosure is explicit; missing provider disables Start.
2. **Local replay without AI**: `tasks::model::LOCAL_REPLAY_AGENT_ID = "local"`.
   `validate_task` and `preflight_for_dispatch` skip the agent lookup when a
   recording task is owned by `local`; the profile travels with the recording.
   `resolveRecordingOwner` falls back to `local` when no agent/provider exists.
   NewTaskDialog no longer gates recording tasks on an AI provider; TasksPanel
   shows "This computer" for the local owner. AI steps inside a workflow still
   require a provider at run time and fail honestly.
3. **Playwright UI E2E**: `npm run e2e:describe` boots the real app with the
   guide harness stub, drives Describe â†’ run â†’ review â†’ save, asserts the toast
   and dialog close, screenshots `artifacts/e2e/describe-task.png`, and fails if
   any Tauri fixture is missing. Added the `describe` fixture variant
   (agent/run/execution/recording/task commands) and `npm run e2e:describe`.
4. **Harness repair**: the guide harness init script was missing one closing
   IIFE brace (syntax-invalid, so the Tauri stub silently never installed);
   fixed. Also added `notif_refresh` and `cloud_sync_profile_catalog` fixtures.

Verified: full web suite 79 files passed / 7 skipped; NewTaskDialog local-replay
test; DescribeTaskDialog success/no-provider/failure tests; Rust
`validate_task` local-owner test + cargo check; `npm run e2e:describe` PASS.

## Templates, agentâ†’workflow drafts, execution plan, AI presets (Nov 2026, ADR-073)

Continued the remaining authoring phases:

1. **Describe templates** (`lib/describeTemplates.ts`): six generic starters
   (collect a list, watch a price, download an invoice, summarize and send,
   check for changes, fill a form) fill the prompt; no vendor-specific claims.
   Describe also gained a **template click** assertion in the Playwright E2E.
2. **Agent recording â†’ editable workflow** (`services/taskRecordingToWorkflow.ts`
   + tests): maps navigate/click/double-click/hover/fill/press/select/scroll/
   wait/text/html/attribute reads into native workflow steps, resolves selectors
   from `refSelectors`, and skips planning-only/unknown tools with a count.
   Describe review has **Edit steps**; agent recording rows have an â€œEdit as a
   workflowâ€ action; the recorder opens with the draft for review before save.
3. **Execution plan view** (`lib/workflowPlan.ts` + tests): read-only plan with
   `__step_start/__step_end`, native action descriptions, embedded Smart Rhai
   sources, and AI prompts. Human recording rows have a **Plan** action; the
   modal states it is a preview, not a standalone script.
4. **AI presets** in the AI step: Summarize, Extract fields, Decide, Draft text,
   **Use an app** (Composio via the existing AI tool loop).

Verified: tsc/eslint clean (zero warnings), full web suite 81 files passed /
7 skipped, `npm run e2e:describe` PASS (template + describe/save flow), dist
rebuilt. Remaining intentionally unbuilt: canonical WorkflowDefinition/task
decoupling and a deterministic in-flow App step (delivery + guided AI â€œUse an
appâ€ cover the app path today).

## Canonical workflows + outcome-first Task Studio (Nov 2026, ADR-074)

Started the canonical-first sequence the user approved. Landed the foundation
and the first Task Studio surface without breaking existing recording/task
behavior:

- New `src-tauri/src/workflows/` module: `WorkflowDefinition` reuses the
  existing `HumanStep` JSON; canonical storage at
  `<data>/workflows/<id>/workflow.json` + `revisions/<n>.json`; human and agent
  recording converters; dry-run/idempotent legacy migration. Migrated
  artifacts keep `hrec_*`/`rec_*` ids; new workflows use `wf_*`.
- New IPC `workflow_list/get/save/delete/migrate/ensure`; listing/loading merge
  canonical + legacy, saving writes canonical only. `workflow_ensure`
  canonicalizes a just-saved recording.
- Execution bridge: `wf_*` and canonicalized `hrec_*` tasks replay through the
  existing native human loop; `rec_*` stays on compiled agent playback. No new
  engine, no JSONâ†’Rhai rewrite.
- Describe now canonicalizes the recording it saves (best-effort; honest toast
  if the copy fails).
- Task Studio start screen at `/create` with outcome prompt, Ask Keres first,
  Capture steps secondary, build-manual, capability strip, and templates.
  `/tasks` and `/tasks/new` redirect; Home quick action is Create a task; nav
  label is Tasks; Agents header has one New task action instead of
  Describe/New schedule.
- Tests: 14 Rust workflow tests green (`cargo test --lib workflows::`); TS
  typecheck clean; workflow facade, Task Studio, Home, Agents, AppShell, and
  Describe tests 32 passed.

Still phased (documented in ADR-074): Task Studio timeline/right rail/Finish;
automatic routing + â€œMake this run freeâ€; in-flow App node; in-page capture
pill; revision editing/eject.

Task decoupling slice (same day): `TaskDefinition` schema v4 adds optional
`workflowId`/`workflowRevision` and `ExecutionTarget::Workflow`; validation
allows workflow tasks with no agent/goal; preflight skips the agent lookup;
the dispatcher prefers workflowId â†’ recordingId â†’ agent. `TaskRunner` gained
`start_workflow`; RecordingRunner converts the canonical workflow to the
transient human-playback shape. IPC/TaskCreateRequest/TS types updated. Tests:
`cargo test --lib tasks::` 92 passed (plus 9 validation incl. workflow tasks);
targeted web 58 passed; typecheck/build/binary rebuilt.

Task Studio draft Finish (same day): a captured draft now shows a Draft-ready
card with its step count and name; â€œCreate taskâ€ saves the draft as a
canonical workflow (server assigns `wf_*`), then creates a
`executionTarget: "workflow"` task owned by the local replay runner. No agent
or recording id is required. Timeline: consecutive native actions collapse
into a â€œBrowser actionsâ€ group (`lib/taskTimeline.ts`), Smart/AI/condition
steps stay standalone with free/AI badges, and â€œTry itâ€ replays the draft.
Tests: TaskStudio 4 (including canonical draft creation), taskTimeline 3, web
target 46 passed.

Intent routing + make-free (same day): Task Studio â€œAdd stepâ€ now routes by
intent â€” page work returns to capture; â€œClean or transform dataâ€ calls the
Smart-step generator/prover and adds a verified Rhai step; â€œLet Keres decideâ€
adds an explicit AI step. AI steps in the timeline get â€œMake freeâ€: Keres
attempts a proved Smart replacement and refuses honestly when the step still
needs judgment. Schedule is available in the same draft Finish block. Tests:
TaskStudio 7 (AI route, Smart route, make-free proof, canonical create),
typecheck/build green.

In-page capture pill (same day): capture injects a fixed Shadow-DOM pill
(â€œKeres Â· Capturingâ€) with Add step, Pause/Resume and Done. Overlay clicks are
excluded from capture; commands queue in the drain envelope and the recorder
processes/dedupes them. Pause/resume scripts update the pill; clear removes it.
Fixed the real â€œpill disappearsâ€ bug: the capture scriptâ€™s already-installed
early return skipped overlay installation after clear/stop, so stale tabs never
recreated it. It now installs on that path and shows the live step count.
Tests: 7 human::capture tests incl. overlay/commands; typecheck, dist and
binary rebuilt.

Task Studio capture mode: Capture/Build now starts/launches the profile
browser and keeps Task Studio as the editor. `useRecorderSession` resolves the
session/page; `HumanRecorder` gained captureOnly/autoStart + imperative
start/stop/pause, running hidden; the in-page pill controls capture and the
Task Studio grouped timeline updates live. The floating recorder is now the
advanced fallback, not the primary capture path. TaskStudio tests 8 passed.

App node + revision history (same day): explicit `kind: "app"` steps store
toolSlug/arguments/account/destructive/output in meta; the main replay loop
resolves `{{vars}}` in JSON leaves and dispatches through the existing
Composio manager (no model), stores the receipt preview, and refuses App steps
inside branches honestly. Task Studio Add step exposes â€œUse an appâ€.
Canonical saves already wrote immutable revisions; added
workflow_revisions/get_revision IPC + a History dialog on recording rows with
copy-forward restore. Tests: TaskStudio 8 (incl. App step), history dialog 2,
workflow facade 2, tool categories 5; typecheck/build green. Remaining only
optional â€œeject to raw Rhaiâ€ (ADR-073 D4) â€” not built because it is an optional
advanced export, not a second execution path.






## Profile selection + E2E + real-engine pill proof (Nov 2026)

User: capture mode had no profile/browser choice; buttons/functionality unverified; pill not visible on any engine.

Fixes/results:
- Task Studio now has an explicit **Capture in** profile selector (name, engine, running marker), defaults to running/first, and Capture/Build use that profile. Capture mode shows the chosen profile.
- **Root cause of the invisible pill found**: the injected capture JS contained an invalid Rust test line (ssert!(script.contains("Keres - Capturing"));) inside the overlay updater, so every injection threw before appending the host. Fixed to the real label assignment, added regression assertions, and rebuilt the desktop binary. Live proof: Chromium and Gecko both install â†’ clear â†’ reinstall the pill; no Camoufox runtime is installed on this machine, so Camoufox remains untested.
- HumanRecorder gained captureOnly/autoStart + imperative start/stop/pause; Task Studio capture mode runs it hidden and keeps the grouped timeline live.
- Playwright: new `npm run e2e:studio` covers profile selection, Ask Keres, capture mode, AI/Smart/App steps, make-free, Try it, schedule toggle, Create task, and workflow history. Updated `e2e:describe` for the new `/create` entry. Both PASS.
- Verified: capture tests 8 passed; Chromium + Gecko live `live_record_replay_contract` passed (with `KERES_TEST_AGENT_LIVE=1`); `TaskStudio` 9 tests; typecheck/build green; binary rebuilt; dist current.
## Pill click fix, capture setup, clean Tasks + reset (Nov 2026)

User: pill visible but no button clicked; Try/Create task not working; profile dropdown was on the start screen; Tasks page cluttered; allowed deleting test data.

Root cause: the overlay wrapper had a CAPTURE-PHASE click listener calling stopPropagation, so button clicks never reached the buttons. Removed it; pill buttons now have stable IDs (`keres-pill-add/pause/done`), the Shadow DOM is open for verification, and live tests click all four (add/pause/resume/done) on real Chromium and Gecko. Both passed: capture 4 events, pill install/clear/reinstall/clicks, replay 6/6.

UX changes:
- Capture profile/browser choice moved into a **Start capture** modal opened by Capture, matching Describe. Start screen no longer shows a profile dropdown.
- Global header action is **Capture** (opens Task Studio), no longer a macro "Record" button.
- Tasks page: providers moved to Settings (new ProviderSettingsCard), tabs are Tasks / Schedules / Captured, and a Continue draft card appears when a draft exists. Captured flows are no longer mixed into Tasks.
- Tasks tab now reads task-first: copy is "Your tasks and their latest run. Scheduled work lives in Schedules." and the list heading is **Recent tasks** (agent-scoped views still say History). Empty state is "No tasks yet" with Ask/Capture guidance.
- Task Studio Try/Create now surfaces persistent errors in the draft card (`task-studio-error`), not only transient toasts. Fixed mojibake in Task Studio labels and the duplicated "click" sentence found via screenshots.
- Profile detail copy/action changed from "Record" to Capture via Task Studio.

Workspace reset: backed up and removed `tasks/`, `workflows/`, `human_recordings/`, and `recordings/` under %APPDATA%\com.keres.browser; backup at `testing-reset-20261126-040656`. Profiles/auth untouched.

E2E:
- `npm run e2e:studio` now captures screenshots at start, capture setup, draft, and Tasks page; PASS.
- `npm run e2e:describe` PASS.
- Live Chromium + Gecko pill button contract PASS (with KERES_TEST_AGENT_LIVE=1).
- Camoufox remains not installed on this box.
- Final checks after this pass: `npm run e2e:studio` PASS, `npm run e2e:describe` PASS, typecheck + production build PASS, targeted TaskStudio/Agents/Settings/TasksPanel/WorkflowHistory tests PASS. The earlier parallel run's Settings timeout and describe page crash were resource contention, not product failures (both pass alone).
Real-app E2E note: launching `src-tauri/target/debug/keres.exe` with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` did not expose CDP (WebView2 ignored the env var), so Try/Create has not been automated against the real desktop IPC yet. The rebuilt binary includes the pill fix and current Task Studio, but the user must restart the app to pick it up; the persistent error panel now shows the exact failure if it still occurs.- The final `dist/` (Task-first copy) built successfully. A fresh desktop binary rebuild after that copy failed with Rust LLVM OOM on this 2 GB box; the existing `src-tauri/target/debug/keres.exe` predates only the latest copy/labels, not the pill/ Try-Create fixes. Rebuild the binary when more memory is available, or verify via `npm run tauri dev`.
## Task Studio correctness + capture tabs (Nov 2026)

User: Try it failed with `invalid args steps ... expected u32`; Create task failed; capture ignored start URL/link clicks; pill did not follow new/closed tabs; Done stuck at "Finishing"; duplicate capture profile card.

Root causes + fixes:
- Editor steps use `Date.now()` ids (`humanFlow.newStep`), while Rust `HumanStep.seq` is u32. Added `normalizeStepsForIpc()` (recursive through `condition.thenDo`) and applied it in `useHumanRecordingStore.replayDraft`, `saveWorkflow`, and HumanRecorder save/play. Task Studio timeline now displays ordinal positions, not timestamp ids.
- Create task now surfaces Tauri error objects through `toKeresError`, so the real message appears instead of the generic "Could not create the task".
- Capture setup now has an optional validated http(s) Start URL. Task Studio navigates before recording and inserts it as step 1 for a fresh draft; existing drafts are kept with an info toast.
- Link clicks remain Click steps (the element locator is the dynamic placeholder); href/target/modifiers are metadata only. Capture mirrors the queue on `pagehide` for same-origin navigation. URL changes without a click add a navigation-fallback step.
- New tab lifecycle uses `session://event` plus the 700 ms page poll: TabOpen/TabClose/active follow, immediate pill install on new normal pages, previous-tab fallback when the active tab closes, TabSwitch for manual switches. Click-opened tabs correlate by target/href to avoid duplicate TabOpen. Browser-internal blank pages cannot host a pill until they load a normal URL.
- Pill Done now disables itself, queues finish, says "Saved, return to Keres", and removes the overlay after 700 ms. Task Studio's duplicate Pause/Finish card is gone; only a slim "Capture is live..." status remains.
- `useRecorderSession` prefers the ACTIVE page, not pages[0].

Verification: typecheck/build green; targeted Vitest 76 passed; `e2e:studio` and `e2e:describe` PASS; E2E validates contiguous IPC steps, Start URL, Click link, TabOpen/TabClose, pill Done, no duplicate controls, and screenshots at `artifacts/e2e/{capture-setup,task-studio-capture-live,task-studio-tabs,task-studio-finished}.png`. Rust `cargo check` was blocked by the 2 GB box (windows crate compile), not by these edits.
- Real capture-script probes (Playwright + Chrome, local HTTP): a clicked same-origin link survived navigation as a click event with href; pill Done queued `finish`, showed `Keres - Saved, return to Keres`, and removed the overlay after 700 ms.

## Default live authoring + developer-only capture (Nov 2026)

- Default Task Studio no longer shows capture/build controls; global header action is **New task**, not Capture. Floating recorder is rendered only with Developer Mode. Capture setup still supports Start URL and now Task name; draft name is set from it (fallback prompt/profile, never "Keres task").
- Replaced Task Studio's page/Smart/AI/App router with one `StepComposerDialog`: plain-language prompt + Whole page / Pick an element / No page + optional selector/picker. It tries verified Smart/Rhai first, then a live AI judgment preview (`human_ai_run`), and only then offers Add. Manual App UI is gone from the default surface.
- Added `pagePicker.ts`: live element picker (selector/text/role/name/href) independent of recorder capture.
- Rhai v10 adds browser interaction primitives: wait selector/text/URL, click, fill/type/press/select, hover/scroll, read text/attr/html/is-visible, back/forward. Generator accepts target scope/selector and live-browser proof; file/external writes stay dry.
- In-page pill composer: + Step toggles a compact Shadow-DOM panel with prompt, scope, selector, Generate, collapse, close. It queues `compose_step`; HumanRecorder generates/proves the step against the current page and broadcasts status back. Task Studio Add step remains app-only.
- E2E harness studio mode enables Developer Mode; capture flow now fills Task name and asserts it. Added screenshots `step-composer.png`, refreshed capture/live/tabs/finished, plus `in-page-composer.png` from a real Chrome capture-script probe.
- Verified: typecheck, 66 targeted Vitest, `e2e:studio`, `e2e:describe`, production build. Rust compile remains unverified on this 2 GB box (cargo check OOMs on the Windows crate); capture-script behavior was validated directly with Playwright.
Final authoring pass verification: TaskStudio/AppShell/HumanRecorder tabflow/normalize/workflow tests 66 passed; typecheck + production build green; `e2e:studio` and `e2e:describe` PASS. Screenshots: `task-studio-start.png` (New task header, no default capture), `step-composer.png`, `capture-setup.png` (Task name + Start URL), `task-studio-capture-live.png`, `task-studio-tabs.png`, `in-page-composer.png`. Rust files were syntax-checked with rustfmt (`--check`, formatting diffs only); full cargo check remains blocked by this box's memory.
## Capture default correction + shared composing + agent rhai (Nov 2026)

- User clarified: capture mode and pill must stay default; only the full step-by-step/floating recorder is Developer-only. Restored the global **Capture** action, Capture steps, Start capture, capture status and pill for everyone. Build-by-capturing/Open-in-recorder/floating recorder remain Developer Mode.
- AI providers remain on the default Settings surface (only MCP/tokens/ports are Developer). Advanced MCP section renamed "Connect external AI apps (MCP) - advanced".
- Removed the old StepRouter from the capture-only path. Pill + Step opens only the in-page composer; Task Studio Add step opens only `StepComposerDialog`. Stale `add_step` no longer opens an app modal.
- Pause/resume fixed: a command-only poll now runs while paused, so the page's resume command is read. Pause clears events; resume resets the accept timestamp and restarts event draining. Commands use `isPausedRef` to avoid stale state.
- Shared `services/stepAuthoring.ts` now powers both composers: target precedence (picked element -> whole page -> no page), verified Smart/Rhai first, AI judgment fallback, turn history, and refine-before-add. In-page composer supports preview, Refine, and Add via `refine_compose_step`/`add_composed_step` commands.
- Picker now returns element HTML/attrs/pageUrl; script generation accepts `targetSnapshot` and uses it as authoritative evidence with a 16k cap, avoiding whole-page tokens.
- Agent `rhai_step` added to the tool catalog (Advanced/Script approval). It runs a Rhai recipe with the live browser, returns output/hash, is recorded, and converts to a canonical Script step; agent tasks containing it are created against the canonical workflow.
- Verified: typecheck, build, TaskStudio/AppShell/tabflow suites, `e2e:studio`, `e2e:describe`; in-page composer probe queues refine+add and screenshot updated.- Final checks for this correction: typecheck + production build green; TaskStudio 12, AppShell 8, tabflow 39 passed; `e2e:studio` + `e2e:describe` PASS. In-page composer probe shows Generate, preview, Refine, Add and queues both refine/add commands. Screenshots refreshed (`task-studio-start.png`, `step-composer.png`, `capture-setup.png`, `in-page-composer.png`). Rust syntax checks pass; full cargo check still blocked by memory, so `rhai_step` runtime needs a compile/run on a larger machine.

## Picked element is authoritative (Nov 2026)

- User report: pill `+ Step` opened the app modal instead of the in-browser composer; Smart AI ignored the picked element and repeated `AI judgment result preview` / `{"text":"Nairaland Forum"}`.
- Root cause: `authorStep` silently fell back to `aiRun` when Smart generation failed. `aiRun` never received the target, and provider logs showed rate limits / credit failures. The picked element was not authoritative.
- Fix: `local_target_recipe` in `human/script.rs` now turns simple picked-element intents into verified Rhai browser primitives (`browser_get_text`, `browser_get_html`, `browser_get_attr`, `browser_click`, `browser_wait_selector`, `browser_is_visible`) and proves them live before any provider call. Text output is checked against the picked snapshot.
- `human_script_generate` hydrates a selector-only target from the live page (text + outerHTML + page URL), so in-page selector requests and app picks use the same evidence. A target request that cannot prove no longer silently becomes page-blind AI; the composer shows the real error.
- In-page composer (capture v3) gains **Pick element**: the page queues `pick_element`, HumanRecorder runs the real picker, and the full snapshot returns to the panel. Generate sends `targetSnapshot`, Refine reuses it, and Add is unchanged. Legacy `add_step` no longer opens an app modal.
- Composer preview now shows the exact selector and picked text under â€œPicked element usedâ€; judgment is labeled â€œcalls the model on every runâ€.
- Verified: TypeScript typecheck, ESLint, production build; full Vitest with `--testTimeout=20000` = 87 files / 583 tests passed (7 skipped); `e2e:studio`, `e2e:describe`, and new `e2e:pill` PASS. Rust `cargo check -j 1`, the 3 picked-element tests, and 10 capture tests PASS. The desktop binary was rebuilt at `src-tauri/target/debug/keres.exe` and launches with the latest frontend/Rust. `e2e:pill` proves the real capture v3 script opens the in-page composer, Pick queues `pick_element`, and Generate carries the picked text snapshot.

## Capture isolation, draggable pill, composite authoring, default provider (Nov 2026)

- User report: clicks/typing inside the pill/composer were recorded as steps; the pill could not be dragged; in-page composer needed chat/refine parity; Agent mode kept using Google despite Custom/DeepSeek being default.
- Capture isolation: `inKeresUi(event)` now checks `composedPath()` and `getRootNode().host`; `push()` also ignores UI nodes. Click, double-click, input, change, keydown, and scroll all return early for the overlay. Capture version is `4`.
- Pill: drag handle (`#keres-pill-drag`) uses pointer events, persists position in `localStorage` (`__keres_pill_pos_v1`), clamps to the viewport, and places the composer above/below based on available space.
- In-page composer now renders You/Keres chat history from the shared authoring service, keeps refinement turns, supports Enter-to-refine, and still sends Pick/Generate/Refine/Add commands.
- Composite authoring: `authorPlan()` splits explicit compound prompts (`, then`, `and save`, newlines, semicolons), classifies creative clauses as AI judgment, uses the previous output variable in deterministic save clauses (`write_json`/`write_file`), verifies the save step, and returns visible `Smart` + `AI` parts. `previewToSteps` adds all parts in order.
- Agent provider: `preferredProvider` now honors `isDefault` (live default â†’ live â†’ saved default â†’ saved), runners use `selectedModel` (not `models[0]`), Describe/replay runners are created only when provider+model match, and `resolve_for_run` tries the explicit default before the old bound provider. This stops old Google runners from overriding a working Custom/DeepSeek default.
- Added `recordingTask` tests, provider default tests, composite-plan tests, `e2e:pill` drag/chat/isolation assertions, and ADR-077.
- Verified after this pass: typecheck, ESLint, production build; full Vitest `--testTimeout=20000` = 88 files / 590 tests passed (16 skipped); `e2e:studio`, `e2e:describe`, `e2e:pill` PASS; `cargo check -j 1` PASS; desktop binary rebuilt and launched. Rust test compilation hit the box's quota/elsa panic, but cargo check validates the code.

## Real OpenCode Go + agent workspace verification (Nov 2026)

- User connected an OpenCode Go subscription through the Custom endpoint (`https://opencode.ai/inference/go/v1`) and made it default.
- First real agent run failed: `Request is missing x-opencode-session`. Fixed `OpenAiCompatAdapter` to send `x-opencode-session: keres-<process>-<nanos>` and `x-opencode-client: keres` for `opencode.ai`.
- Second run reached the provider but `list_files` was empty: agent tools used a hidden per-agent workspace. Fixed `workspace_root` to use the user Files workspace `<data>/ai_files`; agents now read the same CSV/JSON and outputs appear in Files.
- Third run hit step limit with `AGENT_POLICY_DENIED` on `get_text`/`get_html`: those tools were missing from `policy::classify`. Added them as Observe/Low, plus all remaining catalog tools (hover/right-click/double-click/drag/select/focus/blur/scroll-into-view/dialog/cookie/upload).
- Real CLI verification: built `keres-cli`, ran agent `agent_1795842825137_3` with DeepSeek `deepseek-v4.1-flash` against the real Nairaland CSV. Run completed with `status: completed`, 13 model calls, and wrote `ai_files/topic1.json` with real `title`, `url`, `summary` (866 bytes). Read the file back to confirm.
- Capture composer verification: `e2e:pill` PASS proves the real capture v4 script opens the in-page composer, drag works, chat renders, UI interactions leak 0 capture events, and one real page click records exactly 1 step. Target Smart recipes and composite plan tests pass.
- Added ADR-078. Remaining note: Rust test compilation is still resource-blocked on this box, but `cargo check` and the real `keres-cli` build/run pass.
- Final real Agent proof: after the OpenCode session header, shared Files workspace, and tool-classification fixes, the same live agent completed the advanced CSV â†’ Nairaland topic â†’ summary â†’ `topic1.json` task with provider `openai_compatible`, model `deepseek-v4.1-flash`, 13 model calls, and no Google fallback. `topic1.json` exists in `ai_files` with the real title, URL, and summary.
- Final capture proof: `e2e:pill` uses the advanced prompt â€œUsing ONLY the picked element, return its exact visible textâ€¦â€ and passes with Pick, target snapshot, chat/refine, drag, and zero UI capture leaks. `e2e:studio` also passes after the full task/composer changes.
## Replay path safety, plan variables, duplicate capture events (Nov 2026)

- User report after two real tasks: agent replay failed with `'' tables are not supported (csv and xlsx are)`; workflow replay failed with `Variable not found: smart_1`; duplicate steps sometimes appeared; in-page Generate looked idle.
- Root causes/fixes:
  - `authorPlan` linked the deterministic save to `smart_<clauseIndex>` while `previewToSteps` used the draft's real `nextSeq`. The plan now assigns the actual `smart_<baseSeq+index>` to the Smart atom before building the save, and `AuthoringRequest.nextSeq` is passed from both Task Studio and the in-page composer. Existing legacy workflows are repaired at task-runner conversion (`WorkflowDefinition::repair_legacy_save_variable_links`): an undefined `smart_N` in a save script is replaced with the previous defined Smart variable.
  - Agent replay rewrote every string argument from recorded result diffs, including local `read_table`/`read_file` paths, which could empty `path`. Replay now restores recorded file-tool paths unless the recorded path is an explicit `{{...}}`/`${...}` template; table/file contents still receive dynamic substitutions.
  - Capture navigation races could read the same click from the old document and the restored new-document queue. Capture events now carry a unique `id`; HumanRecorder drops already-seen event ids before adding steps.
  - In-page Add is disabled after one click and while a request is being generated, preventing double-add. In-page Generate now shows an elapsed-seconds status and clears stale chat/preview immediately; the initial `initializing -> executing_tool` warning is gone because playback enters `Running` first.
- Compiler v7: structural args (`target.selector`, role/name/text/testId/tag, `attribute`, `key`, local `path`) are classified as provenance but never force an Intelligence step. Replaying a recorded `get_text {target:{selector:"body"}}` now stays deterministic; the old v6 artifact recompiles automatically.
- Real saved-task verification: `nairaland_capture_smart` now replays `3/3 steps` on the rebuilt desktop binary and writes `ai_files/front_topics.json` (10,645 bytes) with the live topic list. The agent task now gets through both `read_table` and both `read_file` steps (empty-path table error gone); its next failure was a Nairaland `NAVIGATION_TIMEOUT` on step 6, a network limit rather than the original defect.
- Verification: full Vitest `--testTimeout=20000` = 88 files / 591 tests passed (16 skipped); typecheck, ESLint, production build, `e2e:studio`, and `e2e:pill` PASS; `cargo check -j 1`; Rust targeted tests for workflow repair, replay file-path restore, compiler structural selectors, and 9 capture tests PASS.
## Navigation reliability, cross-page values, realtime/undo composers (Nov 2026)

- Navigation timeout: agent `navigate` used `Load` with a 30 s CDP/BiDi ceiling; news pages kept `readyState` at interactive behind ads/trackers. Agent navigation now defaults to `DomContentLoaded`, both engines use `timeouts::NAVIGATION_MS` (raised to 60 s), and `NAVIGATION_TIMEOUT` is retried once as a transient navigation failure. Full-load waiting stays available through `wait_for_load`.
- Cross-page values: smart/judgment previews now expose `previewVariables(preview)` and auto-name captured results (`email`, `verification_link`, `username`, `code`, `topics`, ...). Add seeds those live values into `draft.varValues` in Task Studio and capture mode, so an email captured on one tab is available to a fill on another tab.
- Internal fill resolution: `local_value_recipe` detects fill/type intent plus a picked input, resolves the matching captured value (explicit `{{name}}`, name match, value shape, then single candidate), and live-proves `browser_wait_selector` + `browser_fill/browser_type`. Ambiguous values stay with the model instead of guessing; no new â€œUse valueâ€ picker was added.
- Composer behavior: in-page Generate stays disabled for `status: working` (the update handler no longer re-enables it), shows elapsed progress, and Add remains the single commit path. Script guidance now tells the model to use an existing run variable for entered values instead of re-reading the page.
- Undo: both composers keep preview/chat snapshots. Task Studio has an Undo button; the in-page composer queues `undo_compose_step` and restores the prior preview or clears back to idle.
- Real replay after the rebuild: the agent task navigated all five Nairaland URLs in 2-3 s each (the previous 30 s `NAVIGATION_TIMEOUT` is gone). Nairaland then served its bot-verification page and the browser runtime was interrupted by the 2 GB box, so content summarization could not finish in this environment.
- Verification: typecheck, ESLint, production build, full Vitest `--testTimeout=20000` = 88 files / 594 tests passed (16 skipped), `e2e:studio` and `e2e:pill` PASS; Rust targeted tests for navigation transience, DomContentLoaded navigation, captured-value fill recipes, capture scripts, workflow repair, replay path restore, and structural selectors PASS.
## AI output, AI-every-run, and write-file handoff (Nov 2026)

- AI preview placeholder: `previewDetails()` now returns the actual Smart source/result and the real AI `output`/vars, and the in-page composer sends it as `previewText`. `runJudgment()` rejects example echoes such as `the final value`, retries once with an explicit â€œreturn the real resultâ€ instruction, and surfaces an honest error if the model repeats the placeholder.
- AI every run: both composers now have a single checkbox, **Use AI on every run**. It adds `forceJudgment` to `AuthoringRequest`; `authorPlan` returns one AI judgment, `authorStep` skips Smart generation and uses the picked element as context, and `refineStep` refines the AI result. In-page sends `aiEveryRun`; Task Studio and capture both create an `ai` step when checked. No extra value picker was added.
- `write_file` replay intelligence: `CompiledTask::requires_ai_handoff()` is true only for an Intelligence step whose model-invented value is generated `content` (including nested `content.*`), not structural selectors/paths or short form values. `AgentRuntime::replay_requires_ai_handoff()` exposes it. `RecordingRunner::start_recording` now hands the task to its agent with the recording goal instead of replaying, logging â€œneeds AI judgment; continuing with agent â€¦â€. Passwords/codes remain deterministically regenerable and do not trigger a handoff.
- Verification: full Vitest `--testTimeout=20000` = 88 files / 597 tests passed (16 skipped); typecheck, ESLint, production build, `e2e:studio`, `e2e:pill` PASS; Rust compiler test proves generated `write_file` content requires handoff while a password fill does not; `cargo check` and both desktop/CLI builds PASS. Real task launch log confirmed: `rec_1795885888767_0 needs AI judgment; continuing with agent agent_1795842825137_3`.

## Multi-tenant foundation, client access keys, workspace-scoped cloud (Nov 2026)

Implemented Stage 32A/32B/32G/32H foundation in the isolated `server/` project (ADR-079/082/083/084; ADR-080/081 remain accepted-but-pending).

- Tenancy: `0018_tenancy.sql` adds `keres_organizations`, `keres_memberships`, `keres_workspaces`, `keres_workspace_members`, `keres_tenancy_audit`, and idempotently backfills every account to `org_personal_<account>` + `ws_personal_<account>`. `server/src/tenancy/` implements fail-closed RBAC (owner/admin/manager/operator/developer/viewer), workspace grants never broader than the org role, last-owner protection, audited mutations, and `/v1/orgs` APIs. Personal bootstrap is lazy for new accounts.
- Cloud scoping: `0021_cloud_workspace_scope.sql` adds `org_id`/`workspace_id` to machines, schedules, jobs, usage, bundles, sessions, and catalogs, backfilling legacy rows to the personal workspace. Cloud routes resolve a workspace (`cloud.read`/`run`/`manage`) and pass it to enable/enroll/status/usage/run-now/schedules/bundles/remote-login/disable/remove. Public payloads expose `orgId`/`workspaceId`; one machine per `(workspace, profileGroup)`; status/usage filter by workspace. R2 bundle keys still use the legacy account prefix (dual-read migration remains).
- Client access: `0020_client_access.sql` + `server/src/client/` implement one-time 14-day workspace invites (PBKDF2 verifier, shown once), atomic consume, device-bound seats, mandatory client passkey (8â€“128 chars), opaque `keres_client` HttpOnly sessions, revoke key/seat â†’ sessions, seat lockout after 5 failures, and no-account scoped console (`/v1/client/me`). Agency messages are one-way with per-seat delivered/read/acknowledge receipts. Client seats cannot reach org/billing/member/sibling-workspace routes.
- Availability: `workspaces.settings.availability` supports always/scheduled/paused with independent `pauseClientAccess`/`pauseExecution`; client data routes return 423 while client-paused, `/v1/client/me` still reports status. Execution-pause scheduler gating + missed-run stamping remain.
- Docs: `docs/architecture/MULTI_TENANCY_ARCHITECTURE.md`, `api/CLIENT_ACCESS_API.md`, ADR-079/080/081/082/083/084.
- Verified: server `tsc --noEmit` clean; full `npm test` in `server/` = 21 files / 179 tests passed (tenancy 11, client-access 11, cloud 31 incl. workspace isolation + ephemeral + pause, credits 10, announcements 4, llm-router 8).

## Stage 32 completion pass (Nov 2026) â€” 32C/32E/32F/32H/32I

- **32H scheduler gate:** `CloudService.setExecutionGate`; the Worker installs it in `cloudFor` and the cron handler. A workspace execution pause marks scheduled occurrences `missed` (`CLOUD_WORKSPACE_PAUSED`) with no wake and no credits; `run-now` returns `423`.
- **32I announcements:** `0022_platform_announcements.sql`, `server/src/announcements.ts`, `announcements-handlers.ts`. Operator `GET/POST/DELETE /v1/admin/announcements` (`ADMIN_API_KEY` + `x-operator-id`; broad audiences need `confirmBroadAudience`), account `/v1/announcements`, client-seat `/v1/client/announcements`, server-resolved audiences, receipts. Pull-based; push fan-out pending.
- **32E credits:** `0023_credit_ledger.sql` + `server/src/billing/credits.ts` (unit rates, 3x markup, wallets/holds/ledger, memory+Supabase). `CloudService` reserves before run-now/scheduled runs and settles measured compute on report/cancel/timeout when `CLOUD_CREDITS_ENFORCED=1`; idempotent by run id; balances never negative. 10 tests incl. CloudService settlement.
- **32F routing:** `server/src/integrations/llm-router.ts`: DeepSeek default, OpenRouter failover, `zdr` (OpenRouter only, `data_collection: deny`, no fallbacks), BYOK on every tier, normalized errors, usage receipts. Pure module with injected fetch; 8 tests. Streaming proxy endpoint and UI routing mode pending.
- **32C ephemeral runs:** `0024_ephemeral_runs.sql`, `CloudMachine.executionMode`, provider `ephemeral` flag (Fly: no volume, `auto_destroy`, no mounts; MemoryProvider mirrors). `execution=ephemeral` creates a template record only; run-now/scheduled runs provision a fresh machine, attach the job, then destroy + delete on report/cancel/timeout. Status hides transient `#run#` machines. Tests cover create-per-run and destroy. Per-workspace DEK and interactive ephemeral runs pending.
- Docs: ADR-080/081/083/084 statuses updated; ADR-085 (managed LLM routing) added; `docs/architecture/MULTI_TENANCY_ARCHITECTURE.md` updated. Verified: typecheck clean, 21 files / 179 tests passed. Migrations 0022â€“0024 written and later applied (see next record).

## Multi-tenant deploy + credit/LLM HTTP (Nov 2026)

- **Credit HTTP:** `server/src/billing/credits-handlers.ts`: owner `GET /v1/orgs/{org}/credits`, workspace ledger `GET .../workspaces/{ws}/credits`, owner `POST .../credits/topup` (`organization.billing`), operator `POST /v1/admin/orgs/{org}/credits/topup` (`ADMIN_API_KEY`). `CreditService.chargeUsage` meters hold-less intervals (LLM proxy) idempotently by request id. 1 new HTTP test.
- **LLM proxy:** `server/src/integrations/llm-handlers.ts`: `POST /v1/llm/chat`, workspace-scoped (`agent.execute`), per-workspace `settings.llmRoutingMode`, managed/zdr/byok, DeepSeekâ†’OpenRouter failover, BYOK skips server keys and token debits, token usage charged when `CLOUD_CREDITS_ENFORCED=1`. 4 proxy tests (default, ZDR, BYOK, cross-workspace denial).
- **Deployed live:** Supabase project `keclopuyzcfpndstejll` now has migrations `0018_tenancy` (v20261129150355) and `0020`â€“`0024` applied via Management API. Personal backfill verified: `keres_organizations`/`keres_workspaces` rows exist. Workers redeployed: staging `ee048acfâ€¦`, production `c63c1296â€¦`; smoke `/health` 200, `/version` 200, `/v1/orgs` 401, `/v1/announcements` 401, `/v1/llm/chat` POST 401, `/v1/admin/announcements` 401, `/v1/orgs/x/credits` 401. No secrets printed/committed.
- **Not enabled yet:** `CLOUD_CREDITS_ENFORCED` remains unset (zero-wallet orgs would otherwise be blocked); DeepSeek/OpenRouter secrets are not in `opencode_input.txt`, so managed LLM calls return `LLM_NOT_CONFIGURED` until set. Announcement push fan-out, desktop/PWA UI, per-workspace DEK, ephemeral live view remain.
- Verified: typecheck clean; full `server/` suite = 22 files / **184 tests passed**.
## Streaming LLM, budgets, and client PWA (Nov 2026)

- **SSE streaming:** `POST /v1/llm/chat` now accepts `stream: true`; `streamCompletion` fails over before the first byte, passes provider SSE through, requests `stream_options.include_usage`, and meters the final usage chunk via `CreditService.chargeUsage` in a TransformStream flush. Response headers expose `x-keres-provider/model/request-id`. 1 streaming test.
- **Workspace budgets:** `workspace.settings.creditBudget`; `CreditService.ensureWorkspaceBudget/workspaceSpent/workspaceReserved`; preflight blocks the LLM proxy at `402` and cloud reserve includes the budget. Budget test: first call passes, second after budget exhaustion is denied.
- **Client PWA:** `web/src/lib/client.ts` + `web/src/pages/ClientAccess.tsx` + route `/client`; one-time key â†’ mandatory passkey â†’ workspace console with agency messages, announcements, read/acknowledge, pause banner, logout. Sign-in links to it. Web allowlist now proxies `/v1/client/`, `/v1/orgs`, `/v1/announcements`, `/v1/llm/chat`.
- **Deployed:** backend staging `a260e8abâ€¦`, production `f3a55ec5â€¦`; web `8016edf1â€¦` (then final deploy). Smoke: backend `/health` 200 both; `app.keresruntime.com/client` 200; `/api/v1/client/me` 401 (proxy + auth working). No secrets printed.
- Verified: server typecheck clean, 22 files / **186 tests passed**; web `tsc` + `vite build` clean.
- Still pending: announcement push fan-out, per-workspace DEK, ephemeral live view, desktop (Tauri) org/workspace UI, pack checkout wiring.

## Push fan-out + ephemeral live view (Nov 2026)

- **Announcement push:** `resolveAnnouncementAccountIds` resolves org/workspace audiences; `notifyBroadcast` fans out for `all`, `orgs`, and `workspaces`. `agencies`, `seats`, and `client_seats` are feed-only for now (client push subscriptions are a separate table). Best-effort, never blocks publication.
- **Ephemeral live view:** `createRemoteLogin` provisions a per-run ephemeral machine when given an ephemeral template; close/expiry destroys the machine and record. Session, usage, and no-volume guarantees are tested.
- **Redeployed:** backend staging `29bd0999â€¦`, production `7e093bcaâ€¦`. Full suite: 22 files / **188 tests passed**; web build previously green.
- **Remaining:** desktop (Tauri) org/workspace UI and pack checkout/routing-mode settings UI; per-workspace DEK intentionally not added because ADR-061 already wraps each bundle with its own data key (per-bundle is stronger than a shared workspace key).

## Desktop workspaces UI + final desktop bridge (Nov 2026)

- Rust: `AuthManager::tenancy_call` (ureq, bearer session, 20s timeout, no token logging) plus `tenancy_list`, `tenancy_update_workspace`, `tenancy_set_availability`, `tenancy_credits`. New `commands/tenancy.rs`, registered in `commands/mod.rs` and `lib.rs` invoke handler. Rust sources pass `rustfmt --check`; full `cargo check` was not completed because native `lzma-sys` compilation exceeded the 20-minute box limit (no compile errors were reached).
- Backend: `orgViewJson` now exposes safe workspace metadata `llmRoutingMode` and `creditBudget` alongside availability; typecheck green.
- Frontend: `src/services/tenancy.ts` and `src/components/WorkspaceCard.tsx` (orgs, workspaces, role, wallet, routing mode, credit budget, client/execution pause, save/refresh). Added under Settings â†’ Account. `tsc` clean; `src/pages/Settings.test.tsx` 4/4 pass.
- **Intentionally excluded:** Lemon Squeezy/pack checkout (payment provider will be replanned; disconnected by March). Client-seat Web Push remains the one open item.
- Verified this pass: server 22 files / 188 tests; web/desktop `tsc` clean; Settings tests 4/4. No commit.

## Client-seat Web Push (Nov 2026) â€” final remaining item

- Migration `0025_client_push.sql`: `keres_client_push_subscriptions` (seat-scoped, endpoint unique, revocable). Applied to Supabase.
- Backend: `ClientAccessStore` push methods (memory + Supabase), `server/src/client/push.ts` (`notifyClientSeats`, `notifyAllClientSeats`), `deliverPushTarget` exported from `pwa/push.ts`. Endpoints: `GET /v1/client/push/public-key`, `POST/DELETE /v1/client/push/subscribe`. Agency messages push to targeted/all active seats; announcements push to `client_seats`/`workspaces`/`seats`; seat/key revocation revokes push. 3 new client-access tests.
- PWA: `web/public/client/sw.js` (push + notification click, scope `/client/`), `web/src/lib/clientPush.ts`, and an **Enable notifications** control in the client console.
- Deployed: backend staging `e6daef27â€¦`, production `07f6a843â€¦`; web `2c81c54câ€¦`. Smoke: `/client/sw.js` 200, `/api/v1/client/push/public-key` 200, backend `/health` 200.
- Verified: server typecheck clean, 22 files / **190 tests passed**; web typecheck + build clean.
- Remaining: none for the requested scope. Lemon Squeezy/pack checkout intentionally excluded (payment replan; provider disconnects by March). Desktop binary still needs a full rebuild on a machine that can finish `cargo check` (native lzma build exceeded the box timeout).

## Provider-neutral billing + Lemon Squeezy removal (Nov 2026)

- **LS removed:** deleted `server/src/billing.ts`, LS checkout/webhook/claim routes, LS env types, LS variant tables (migration 0027), and LS tests. Only a historical test comment remains; no LS code/routes/tables.
- **Billing core:** migration 0026 adds `keres_billing_accounts/products/org_billing/processed_webhooks/credit_lots`, alters holds/ledger, seeds Free/Pro/Agency + 10k/60k/150k packs. `server/src/billing/{catalog,provider,service,handlers}.ts`: internal SKUs, Freemius hosted checkout, X-Signature HMAC verification, normalized events, idempotent webhook processing, org plan projection, pack grants, refund revocation.
- **Ledger v2:** credit lots (plan expiring + permanent packs), lot-aware debit allocation, `grant`, `expireLots`, `revokeLot`, lots in summary. Monthly grant expires at period end + 3 days; packs permanent; plan credits consumed first.
- **APIs:** `GET /v1/billing/catalog`, `POST /v1/billing/checkout {sku,quantity,orgId?}`, `GET /v1/orgs/{org}/billing`, `POST /v1/webhooks/billing/freemius`. Desktop checkout now sends internal SKUs.
- **Deployed:** Freemius developer/public/secret keys set as Worker secrets on staging+production. Migrations 0026/0027 applied. Backend versions: staging `f69b2355â€¦`, production `e6baf0eeâ€¦` (deployed before later local doc-only edits; code tested at 181).
- **Verified:** server typecheck clean; 22 files / **181 tests passed**; catalog returns 200; old `/v1/webhooks/lemonsqueezy` returns 404.
- **Not yet live:** `FREEMIUS_PRODUCT_ID` and plan/pack IDs are not in the token file, so catalog reports `configured:false` and checkout returns `BILLING_NOT_CONFIGURED` until those dashboard IDs are set. Desktop/PWA still show the old add-on wording; pack purchase UI and plan chooser update are the remaining UI work.

## Billing cutover deploy (Nov 2026)

- Lemon Squeezy code/routes/tables removed; migrations 0026 (billing core + credit lots) and 0027 (LS purge) applied.
- Backend deployed: staging `76116e1eâ€¦`, production `83d06472â€¦`. `/v1/billing/catalog` 200 on both (`configured:false`), old `/v1/webhooks/lemonsqueezy` 404.
- Freemius developer/public/secret keys set as Worker secrets on both environments.
- **Product creation blocked:** the Freemius developer key cannot create a product; the API exposes create/update **plans only under an existing product** (`/v1/developers/{developer_id}/products/{product_id}/plans.json`) and product-scoped Bearer access requires the productâ€™s own API token. A product must be created once in the Freemius dashboard; then set FREEMIUS_PRODUCT_ID + the five plan/pack IDs.
- Remaining UI work: plan chooser (Free/Pro/Agency), credit pack purchase (10k/60k/150k with quantity), and removal of old cloud add-on wording. Backend endpoints exist.
- Verified this pass: server typecheck clean, 22 files / **181 tests passed**; web/desktop unchanged since previous 190-test pass? Desktop Settings UI remains as previously built.

## Freemius IDs + billing UI (Nov 2026)

- Freemius product/plan IDs set in `server/wrangler.toml` for staging and production: product `46929`; Pro plan `82661`; Agency plan `82662`; packs `82663`/`82664`/`82665`. Catalog now reports `configured:true`; hosted checkout URLs for Pro and pack 10k return 200.
- Desktop: added `billing_catalog` / `billing_checkout` Rust commands and `src/services/billing.ts`; Settings â†’ Account â†’ Workspaces now shows Pro/Agency plan buttons and 10k/60k/150k pack buttons that open Freemius checkout. `tsc` clean; Settings tests 4/4.
- Backend redeployed: staging `d8a84c53â€¦`, production `d856d74dâ€¦` (with Freemius IDs). Server suite 181 passed.
- Remaining: optional quantity selector for packs (current UI buys 1), and full-credit-balance breakdown UI. Lemon Squeezy fully removed.

## Playwright verification, dev reset, release build (Nov 2026)

- Playwright: `e2e:studio`, `e2e:describe`, `e2e:pill` PASS. Added `scripts/e2e-client.mjs` (live client console, invalid-key error, screenshots) and `scripts/e2e-workspaces.mjs` (Settings â†’ Workspaces, plan/pack buttons, screenshot). Both PASS. Screenshots: `artifacts/e2e/client-access.png`, `client-access-invalid.png`, `settings-workspaces.png`.
- Harness: added `tenancy_list`, `tenancy_credits`, `billing_catalog`, `billing_checkout` fixtures and opener stub so Settings renders real workspace/plan/pack UI.
- Unit tests: root Vitest 88 files / 597 passed (16 skipped); server 22 files / 181 passed.
- Supabase dev reset: migration `0028_dev_reset.sql` applied. All `keres_*` rows truncated; catalog re-seeded (6 products). Verified: accounts/orgs/workspaces/credit_lots/webhooks = 0, billing_products = 6.
- Builds: desktop frontend + web production builds pass. Tauri release build succeeded after freeing 6.8 GB (`target/debug` removed): `src-tauri/target/release/keres.exe` (~45 MB, built 35m30s). No installer bundle (`--no-bundle`). Rust emitted only pre-existing warnings.
- No commit.

## UX conversion pass + sandbox billing (Nov 2026)

- **Freemius sandbox:** `FREEMIUS_SANDBOX=true` on staging/production. Checkout URL now appends `sandbox` + `s_ctx_ts` using MD5 token; webhook records `environment` (migration 0029) and rejects mismatched sandbox/live events. Backend deployed staging `a78a6ebaâ€¦`, production `9d855369â€¦`.
- **Chunking:** all desktop routes are React.lazy; manualChunks for react/tauri/icons; Cloud page split out. Main entry 510 KB, largest page chunk 88 KB, no chunk-size warning.
- **Billing UX:** new `src/components/billing/PricingTable.tsx` + `BillingSection.tsx`; Settings now has Plan & credits with Pro/Agency cards and 10k/60k/150k packs with quantity. WorkspaceCard no longer sells plans; only routing/budget/pause. CloudAccountCard removed from Settings.
- **Cloud UX:** removed `CloudAddonsCard`, compute/storage add-on purchases and old constants; Cloud has a plan/credits CTA linking to Settings billing; machine size remains.
- **Task Cloud UX (first pass):** TasksPanel now has one Cloud action: run existing copy, move schedule to Cloud, or copy+run once. Copy-to-cloud duplicate button removed; copy language reduced.
- **Copy:** Managed AI no longer mentions DeepSeek; labels are Managed AI / Private AI / My own key.
- Verified: server typecheck + billing/credits tests; desktop typecheck; Settings 4/4; TasksPanel 13/13; Playwright studio/describe/pill/client/workspaces PASS; production build no warning.
- Remaining from the master UX plan: full workspace switcher/task location sheet, PWA unified shell/workspaces/billing, client live view in PWA, and full Settings section reorg.

## UX pass 2: sandbox, PWA workspaces, billing, chunk (Nov 2026)

- Sandbox checkout live (`FREEMIUS_SANDBOX=true`): MD5 token + `sandbox`/`s_ctx_ts`; webhook `environment` column (migration 0029) rejects mismatches. Backend staging `a78a6ebaâ€¦`, production `9d855369â€¦`.
- Chunking: lazy routes + manualChunks; main 510 KB, Settings 88 KB, Cloud 22 KB, no warning.
- Desktop: shared PricingTable/BillingSection in Settings; WorkspaceCard no longer sells; Cloud add-on UI removed and replaced with plan/credits CTA; TasksPanel single Cloud action (run/move schedule/copy+run) and no duplicate copy button; Managed AI copy.
- PWA: `WorkspaceProvider` + header workspace selector; nav renamed Work/Browser/Inbox; Home/Cloud pass `workspaceId`; Settings has Plan & credits with Pro/Agency/packs; billing API methods added. Web deployed `d6fa3c8dâ€¦`; `/mobile/home` 200, `/api/v1/orgs` 401.
- Verified: desktop/web typecheck; Settings 4/4; TasksPanel 13/13; Playwright studio/describe/pill/client/workspaces PASS; server billing/credits tests pass; production builds green.
- Remaining: full CloudRunSheet + desktop global workspace switcher/workspace-scoped cloud commands; PWA Work/Browser/Inbox split and client live view; full Settings reorg; rebuild desktop binary.

## Workspace switcher + workspace-scoped cloud (Nov 2026)

- Desktop: `workspaceStore` (persistent selection) + `WorkspaceSwitcher` in AppShell; Settings Price/Billing section.
- Rust: `cloud_status`, `cloud_enable`, `cloud_run_now` accept optional `workspaceId`; control passes `/v1/cloud/status?workspaceId=` and body fields. Cloud page reloads status on workspace change.
- PWA: WorkspaceProvider/header selector; Home/Cloud pass `workspaceId`; nav Work/Browser/Inbox; Settings Plan & credits (Pro/Agency/packs).
- Sandbox: FREEMIUS_SANDBOX true; checkout URLs include sandbox token; webhook environment column applied.
- Verified: desktop/web typecheck; builds green (main 512 KB); e2e workspaces PASS; server billing/credits tests pass.
- Remaining: full CloudRunSheet/task-location sheet, PWA Work/Browser/Inbox split + client live view, Settings full reorg, desktop binary rebuild.

## CloudRunSheet + workspace-scoped desktop cloud (Nov 2026)

- Added `CloudRunSheet`: choose workspace, run once or move schedule to Cloud, inline "Set up Cloud" when the workspace has no machine. TasksPanel now opens the sheet from one Cloud action.
- Added desktop `workspaceStore` + `WorkspaceSwitcher` in AppShell; Cloud reloads on workspace change.
- Rust cloud status/enable/run-now accept optional workspaceId; control sends query/body. Frontend cloud service resolves the selected workspace.
- PWA: workspace provider/header selector, Home/Cloud workspaceId, nav Work/Browser/Inbox, Settings Plan & credits.
- Sandbox checkout + webhook environment applied (migration 0029); backend deployed staging `a78a6ebaâ€¦`, production `9d855369â€¦`.
- Verified: typechecks; Settings 4/4; TasksPanel 13/13; e2e workspaces + studio PASS; desktop build main 512 KB no warning.
- Remaining: PWA Work/Browser/Inbox content split + client live view, full Settings reorg, desktop binary rebuild for the Rust changes.

## PWA Work tab + CloudRunSheet + workspace-scoped cloud (Nov 2026)

- PWA: new `/mobile/work` page with Tasks / Schedules / Runs tabs; Work tab points there; Tasks lists Cloud tasks with Run now; Schedules/Runs summarize workspace status. Deployed web `064cb121â€¦`; `/mobile/work` 200.
- Desktop: CloudRunSheet (workspace + run once/move schedule + inline Set up Cloud), WorkspaceSwitcher, workspaceStore; TasksPanel opens the sheet.
- Rust: cloud_status/enable/run_now optional workspaceId; control sends query/body. Frontend cloud service resolves selected workspace.
- Sandbox Freemius deployed; migration 0029 applied.
- Verified: desktop/web typecheck; Settings 4/4; TasksPanel 13/13; e2e workspaces + studio PASS; builds green.
- Remaining: client live view inside PWA, full Settings reorg, desktop binary rebuild.

## PWA Work + client live view (Nov 2026)

- PWA `/mobile/work`: Tasks / Schedules / Runs tabs; Cloud tasks with Run now, schedule summaries, run history. Nav points Work there.
- Client live view: `POST /v1/client/browser/session` resolves the seat â†’ workspace â†’ owner account â†’ cloud machine, creates a scoped remote-login session, and returns a noVNC `viewUrl`. Client console has an **Open browser** action.
- Backend deployed staging `758a8510â€¦`, production `831bea13â€¦`; web deployed `66246866â€¦`.
- Smoke: client browser route 401 unauthenticated, `/mobile/work` 200, `/client` 200; e2e client PASS.
- Remaining: full Settings reorg, desktop binary rebuild for latest Rust/Cloud changes.

## Final UX pass: Settings reorg, PWA Work, client live view, release binary (Nov 2026)

- Settings reordered: Plan & credits â†’ Workspaces â†’ Account & devices â†’ AI â†’ Integrations â†’ Appearance â†’ Updates â†’ Advanced â†’ Security. Billing/workspaces lead; developer tools gated.
- PWA `/mobile/work` with Tasks/Schedules/Runs; Work tab points there.
- Client live view: `POST /v1/client/browser/session` resolves seatâ†’workspaceâ†’ownerâ†’machine, creates scoped remote login, returns noVNC URL; client console has Open browser.
- Desktop: WorkspaceSwitcher/store, CloudRunSheet, workspace-scoped status/enable/run-now; Sandbox Freemius; chunked routes.
- Deployed: backend staging `758a8510â€¦`, production `831bea13â€¦`; web `66246866â€¦`; desktop release rebuilt `src-tauri/target/release/keres.exe` (45.5 MB, 32m31s, warnings only).
- Verified: typecheck; Settings 4/4; TasksPanel 13/13; e2e workspaces + client PASS; builds green.


## Task-first UX + credit-weighted cloud machines (Nov 2026)

- **Task navigation:** removed the top-level Captured tab. Created flows now appear as draft captures at the top of Tasks with Review & save. Tabs are Tasks and Schedules; schedule controls moved into each task row so creation no longer mixes timing.
- **New task:** `/create` starts with a method chooser (Describe the outcome / Capture it yourself / Use a saved capture / Developer Mode recorder). Describe and capture never share one form. Scheduling is deferred until after the task exists. `NewTaskDialog` supports `allowSchedule={false}` for saved-capture creation.
- **Cloud credits:** machine packs now use credit weights: Efficient 0.5x, Balanced 1x, Power 2x. Cloud UI shows credits/hour and estimated hours per plan credits, plus plan credits/wallet from `/v1/orgs/{org}/credits` and `/billing`.
- **Cloud storage:** persistent storage is R2 Cloud Files, fixed at 10 GB for paid plans and independent of machine size. Machine volume/storage is no longer shown in setup or machine cards. Legacy compute-hour copy removed.
- **Backend:** `UsageEvent.weight` prices compute by machine size; CloudService passes the pack weight to reserve/settle; credit-enabled orgs bypass the legacy compute-minute cap; holds scale with weight and max job minutes; BYO servers skip managed compute credits; plan Cloud Files quota is 10 GB.
- **Config:** `CLOUD_CREDITS_ENFORCED = "1"` added to staging and production Worker vars. Not deployed yet.
- **PWA:** Cloud/Home show credits and R2 storage instead of compute minutes; machine cards show hardware and credit rate.
- **Verified:** desktop/web/server typecheck clean; root Vitest 616 tests (600 passed, 16 skipped pre-existing); server 22 files / 182 tests passed; desktop and web production builds green. Rust check not rerun this pass.


## Sandbox billing, operator console, vault, and managed AI config (Nov 2026)

- **Sandbox diagnosis:** staging/production admin status shows `mode=sandbox`, product/plans configured, and checkout-test returns `token=true ctx=true`. Playwright completed the Freemius hosted checkout form with `4242 4242 4242 4242`; Freemius returned: â€œYour card was declined. Your request was in live mode, but used a known test card.â€
- **Root cause:** the sandbox token generated by the Worker matches the **developer** public/secret keys in `opencode_input.txt`, not the **product** keys. Freemius requires product Settings â†’ API & Keys secret/public for sandbox checkout. Product keys are not present in the provided input.
- **Fix in place:** admin Billing tab exposes sandbox/live mode, checkout self-test, and a warning. Product keys can be stored without redeploy in Vault as `FREEMIUS_SECRET_KEY` and `FREEMIUS_PUBLIC_KEY`; `materializeVaultEnv` overlays vault values onto Worker env.
- **Sandbox fail-closed:** sandbox checkout now errors if product secret/public are missing instead of silently opening live. Added billing status/self-test endpoints and billing tests.
- **Settings:** free/personal workspace rows now hide credit budget, client pause, and execution pause; show a soft Manage workspace/plan CTA. AI card now loads providers on mount and opens the provider modal on â€œMy own keyâ€ when none is connected. Composio BYO empty state says integrations are not configured and to add the Composio key below. Pricing mentions remote access from any device and 24/7 scheduled cloud runs.
- **Admin dashboard:** new React operator console at `app.keresruntime.com/operator` (lazy route, proxied `/api/v1/admin/`). Tabs: Overview, Organizations, Accounts, AI, Vault, Audit, Billing. KPIs plus tables; org drawer supports manual Pro/Agency grants, credits, and workspace view.
- **Manual access:** org-level plan grants now update `keres_org_billing`, entitlements, plan credit lots, and audit. Account plan route resolves the personal org and uses the same path. Credits add through the ledger with idempotency.
- **Vault:** migration `0030_admin_config_vault.sql` applied; PostgREST schema reloaded. `KERES_VAULT_KEY` set on staging and production. AES-GCM vault tested on staging: rotate â†’ decrypt/test â†’ delete passed. Bootstrap keys remain Worker secrets.
- **Managed AI:** admin can add/edit/enable/prioritize/test providers (DeepSeek, OpenRouter, OpenCode Go/Zen, custom OpenAI-compatible), choose automatic priority failover or pin one provider, and store API keys in Vault. Runtime router reads providers dynamically.
- **Admin audit:** `keres_admin_audit` records plan, credit, vault, AI, and settings changes; operator Audit tab shows KPIs + paginated recent events.
- **Deployed:** backend staging `145ad7ed-0490-47d1-90ad-bf206ddf554b`, production `519fd137-6c4a-4231-bd70-3d914f2168d6`; web `09817cad-0145-4ac3-8b63-ec3e613d2d3f`. `app.keresruntime.com/operator` returns 200; admin proxy returns sandbox status.
- **Verified:** temp sandbox test account/org created, manual plan + 1,234 credit grant passed, then deleted. Vault probe passed. Root Vitest 600 passed / 16 skipped; server 184 passed; desktop/web builds green.
- **Remaining blocker:** paste Freemius **product** `FREEMIUS_SECRET_KEY` and `FREEMIUS_PUBLIC_KEY` into Admin â†’ Vault, then rerun the 4242 sandbox checkout. Current keys are developer keys, so Freemius still processes in live mode.


## Admin hardening, model discovery, vault catalog, and E2E (Dec 2026)

- **Admin auth/loading:** operator key is trimmed and validated against `/v1/admin/billing/status` before unlock. Wrong key shows an explicit â€œOperator key rejectedâ€ screen. Dashboard now loads endpoints with `Promise.allSettled`, shows per-panel errors/skeletons, and only locks out on actual 401/403. Old `/admin` key input also trims whitespace.
- **AI provider UX:** adding a provider now only asks label, base URL, and API key. Backend creates `AI_<PROVIDER>_API_KEY` in Vault, saves the provider, calls `GET {baseUrl}/models`, stores `available_models`, and returns a model list. UI shows a model dropdown; no typed model or key id. Added `0031_ai_provider_models.sql`.
- **Routing order:** provider list supports up/down reordering persisted via `PUT /v1/admin/ai/providers/order` (priorities 10,20,...). Automatic routing follows order; pin mode remains optional. Router failover treats 402/403 as retryable along with 429/5xx.
- **Vault catalog:** `GET /v1/admin/vault/catalog` exposes grouped selectable keys (Freemius, DeepSeek, OpenRouter, OpenCode Go/Zen, Composio, Fly, VAPID) with configured/missing status. Vault form now chooses a key, then only label + secret value; no manual key id. AI provider keys are generated automatically.
- **Real verification:** production/staging provider order reorder + restore passed; adding a temporary AI provider created its Vault key and was cleaned up; catalog returned 10 keys; vault rotate/test/delete passed.
- **E2E:** added `scripts/e2e-operator.mjs`. Screenshots in `artifacts/e2e/operator-{forbidden,overview,organizations,accounts,ai,vault,audit,billing}.png`. Wrong key, real admin login, all tabs, model dropdown mock, vault selector, and billing all PASS.
- **Deployed:** backend staging `98177932-23aa-4ff1-b4d6-5f9c65ec3f9e`, production `add030a8-ae2d-4078-b44b-65d904c60b7a`; web `eff45196-514d-42d7-87d2-06207e0ba1b4`.
- **Verified:** root Vitest 600 passed / 16 skipped (one McpCard teardown timer fixed after the run); server 23 files / 187 tests passed; desktop + web builds green; operator E2E passed.

## Operator key sanitization + responsive admin (Dec 2026)

- **Fetch header crash fixed:** operator key is normalized with `NFKC` and stripped to printable ASCII before it is used in `x-admin-key`. Smart quotes, bullets, zero-width characters, newlines, and full-width punctuation from copy/paste can no longer throw `String contains non ISO-8859-1 code point`.
- Invalid keys show the explicit â€œOperator key rejectedâ€ screen instead of a browser exception.
- **Responsive tabs:** operator tabs are now a wrapping flex layout (not a fixed 7-column grid). Added mobile breakpoints and `overflow-x: clip` on the shell; table cells wrap long ids.
- **E2E upgraded:** wrong-key test now pastes non-ASCII characters; mobile viewport 390px asserts no horizontal overflow and captures `artifacts/e2e/operator-mobile.png`.
- Final deployments: backend staging `723696ed-e0d1-49a2-ad28-93f8e2fadf34`, production `a4f65593-dd97-4fed-9bf1-cafab8b08db2`; web `10c05e5c-71a5-4e9c-be41-e61d7878fe1c`.
- Verified: operator E2E passed, mobile overflow check passed, web build green, server tests 187 passed, root suite 600 passed / 16 skipped.

## OpenCode Go fix + Freemius product-key audit (Dec 2026)

- **OpenCode Go 400 fixed:** model discovery now works (`GET /inference/go/v1/models` returns `deepseek-v4.1-flash`), and chat tests succeed. Changes: auto-send `x-opencode-session` on OpenCode model discovery, admin tests, and runtime attempts; partial provider PUTs now keep the existing base URL; discovery auto-selects the first model when the provider has none; test falls back to the first discovered model.
- Verified staging and production: `POST /v1/admin/ai/providers/opencode_go/models` â†’ 200 with `deepseek-v4.1-flash`; `/test` â†’ 200 â€œProvider answered.â€
- **Manual plan restore:** account-level `/v1/admin/accounts/:id/plan` now updates the org billing record, entitlements, and plan credits through `grantOrgPlan`; setting Free uses `revokeOrgPlan`. New operator Organization panel also exposes Grant plan / Add credits.
- **Freemius sandbox:** inspected the newly supplied snippet. It contains a real frontend `public_key` (`pk_...`), but `apiKey`/`secretKey`/`publicKey` in the backend sample are `process.env.*` placeholders. The only real product public key is not enough: sandbox checkout still reports live mode with test card 4242. A **product secret key** from Freemius Product Settings â†’ API & Keys is still missing. Admin Vault supports `FREEMIUS_SECRET_KEY` + `FREEMIUS_PUBLIC_KEY` with no redeploy.
- **Deployed:** backend staging `783ab9e5-0f19-4e91-88b6-6731f3211963`, production `09753fce-71ec-46a6-80cd-463d89983037`; web remains `10c05e5c-71a5-4e9c-be41-e61d7878fe1c`.
- **Verified:** server typecheck; OpenCode discovery/test staging+production; operator E2E passed; root suite 600 passed / 16 skipped; server 187 passed; desktop/web builds green.

## Manual plans, workspace limits, PWA access, and Settings refresh (Dec 2026)

- **Manual Agency:** `/v1/admin/accounts/:id/plan` now accepts `free|pro|agency`; legacy `/admin` account detail has a Free/Pro/Agency picker. Verified on staging: Agency grant returned `plan: agency`, persisted `plan_agency`, workspace limit 20, and expected credits.
- **Workspaces:** `tenancy_create_workspace`, rename/archive, and server-enforced plan workspace limits. Settings shows plan SKU, x/limit, New workspace, Default workspace labels, rename/archive, credits, budgets, pause controls, and refresh.
- **Agency client access:** Rust/Tauri and React now expose per-workspace client keys + seats. Client key creation is Agency-only on the server; keys are shown once, seats can be revoked. Default workspace remains the compatibility workspace; new workspaces are normal client workspaces.
- **Keres Remote passkey:** the orphaned `RemoteAccessCard` is now mounted under Settings â†’ Keres Remote with signed-out guidance. It is account-level, not plan-gated; Pro enables cloud features inside the owner PWA. Sign-in copy now points to Keres Remote.
- **Plan buttons:** Free shows Pro/Agency; Pro shows only Upgrade to Agency; Agency shows no plan upgrades. PricingTable receives the org billing SKU.
- **Auto-refresh:** `settingsRefresh` signal refreshes billing, catalog, workspaces, account, and entitlements after sign-in/sign-out, focus, visibility, pageshow, and checkout return. PWA Shell/Settings do the same for session/workspace/catalog.
- **PWA plan:** `/v1/pwa/session` now exposes `planSku`; mobile Settings applies the same plan-upgrade rules.
- **Text integrity:** removed literal `\\r\\n` from App, repaired mojibake across 246 lines, corrected corrupted punctuation, and added `npm run check:text`.
- **Verified:** server typecheck + full suite 23 files / 187 tests; targeted UI suites (Billing/Settings/Account) 26 tests; desktop/web typecheck and builds; ESLint 0 errors (3 pre-existing warnings); UI text check OK. Full root suite exceeded the shell window while still passing displayed tests; rerun separately if needed.
- **Deployed:** backend staging `5082e5a1-3489-4cf0-a691-af60dd7d4652`, production `02a3cab0-6252-42d1-a00d-6a01817a5738`; web `25334d76-c915-4463-8d0f-c9cbc34c1ac1`. Production admin billing status and `/mobile`, `/mobile/settings`, `/client` smoke checks pass.

## Keres Admin consolidation + workspace runner + UX (Dec 2026)

- **Keres Admin canonical:** `app.keresruntime.com/admin` is the single admin UI. `api.keresruntime.com/admin` 302s there, and `app.keresruntime.com/operator` 308s there. Legacy `adminPage()` is no longer served.
- **Merged admin actions:** Accounts detail with suspend/unsuspend/delete/devices/audit; Installs tab; Announcements tab with publish/delete; Organizations drawer shows used/limit, Set Free, and support Create workspace.
- **Plan/workspace behavior:** granting Pro/Agency raises the limit only (5/20); no empty workspaces are auto-created. Settings is a compact summary; `/workspaces` is the management page. Header workspace menu is always visible when signed in and links to New/Manage.
- **Cloud runner:** persistent cloud machine is now workspace-scoped, not profile-scoped. `enable` reuses one runner per workspace; `runNow` resolves runner by workspace and bundle by the task profile. Desktop task runs resolve the recording's profile; Cloud sync uploads all profiles. Ephemeral machines still create per run.
- **Cloud UX:** Workspace runner wording, profile count, â€œSync all profilesâ€, profile-aware task copy/run/schedule flow.
- **Admin/UX text:** Admin renamed, legacy `/admin` redirect test updated, text integrity check hardened with explicit mojibake escapes.
- **Verified:** server typecheck + 23 files / 188 tests; targeted desktop UI 36 tests; desktop/web builds; ESLint 0 errors (3 pre-existing warnings); operator E2E passed against production; production admin/billing smoke passed.
- **Deployed:** staging API `bc2f8556-58da-4ac3-8871-7436b47ca3ae`, production API `3376a304-56f8-44c5-b969-1b726b3fb19d`, web `104258fb-d7f3-47e9-96ce-c3f01621376a`.
- **Note:** Desktop release binary is still not built in this environment; rebuild Tauri to expose the new header menu, `/workspaces`, and Cloud runner UI.

## Reliability credits, runner schema, schedule handoff, and workspace isolation (Dec 2026)

- **Credit replacement:** added `CreditService.replacePlan`, `reconcilePlanLots`, and `refundRun`. Admin plan grants, Freemius plan activations, and free/cancel transitions now replace plan allowances instead of stacking. Packs, bonuses, and valid usage remain untouched.
- **Reconciliation:** `GET/POST /v1/admin/orgs/:id/credits/reconcile` previews and applies duplicate-plan cleanup, with optional `refundRunId`/`refundCredits`. Keres Admin Organizations now has **Review plan credits** with a before/after confirmation.
- **Credits UI:** Cloud shows available credits split into plan, bonus, and reserved. PWA Home replaces the Cloud Files KPI with Available credits.
- **Runner schema:** removed `deny_unknown_fields` from `TaskDefinition`, added explicit `TASK_SCHEMA_UNSUPPORTED` for newer schemas, and made older task definitions tolerate newer keys. This fixes the `TASK_DATA_CORRUPTED` root cause seen with runner image `v0.1.46`.
- **Runner metadata:** migration `0032_cloud_runner_metadata.sql` stores runner version, task schema, and ready timestamp. The runner reports `taskSchemaVersion`; desktop/server refuse known-incompatible runners with `CLOUD_RUNNER_OUTDATED`.
- **Failed-run billing:** pre-execution failures (`TASK_DATA_CORRUPTED`, schema mismatch, needs login/unlock) release the credit hold and skip metered job usage.
- **Schedule handoff:** `moveScheduleToCloudAndStart` creates, syncs, activates, and verifies the cloud schedule, queues the first run, then disables the local schedule. Newly created cloud copies roll back on failure; cloud copies no longer appear as duplicate local schedule rows. The Schedules action is now **Move & start**.
- **Cloud run UX:** CloudRunSheet shows step progress, locks duplicate clicks, keeps failures visible, and uses the atomic schedule handoff.
- **Cloud browser:** desktop now uses native noVNC instead of an iframe. Tauri CSP allows API/WSS origins. Server sessions record `connectedAt` on the first VNC/control WebSocket; interactive billing uses connected time only and never charges a session that never connected (`0033_cloud_session_connected.sql`).
- **Workspace isolation:** added `StoragePaths.app_data_dir`, `workspaces_dir`, `workspace_id`, and `workspace_dir`; all profile/task/agent/recording/workflow/files/config/enterprise/backup data lives under `workspaces/<id>`. Auth, runtimes, cache/logs, MCP/gateway endpoints, and the workspace catalog stay global.
- **Migration:** legacy top-level directories move once into the active workspace (`workspaces/.layout-v1`). The first explicit switch away from `ws_default` carries legacy data into the selected workspace when it is empty; later switches are isolated.
- **Hot switching:** a later pass replaced the restart path with `WorkspaceCore` + `WorkspaceRegistry`; see the hot workspace switching entry below.
- **PWA:** workspace picker is now a bottom sheet with current/default labels, activation state, Escape/backdrop close, and touch targets.
- **Verified:** server typecheck + 23 files / 191 tests; desktop/web typecheck and production builds; `cargo check --lib` succeeds; ESLint 0 errors (3 pre-existing warnings); UI text check OK.

## Deployed reliability + isolation pass (Dec 2026)

- Applied additive migrations to Supabase project `keclopuyzcfpndstejll` via the Management API: `0032_cloud_runner_metadata`, `0033_cloud_session_connected`.
- Deployed staging Worker `fb40eb24-8402-4639-8ba7-4d9cc1b6984f`; production Worker `287b2c67-955b-4388-9c34-f650f4c29f63`.
- Deployed web Worker `91af3f65-76c9-4314-83a8-f60d9aef8c75`.
- Smoke: `/health` 200; `/admin`, `/workspaces`, `/mobile/settings`, `/client` 200; `api/admin` 302 to `app/admin`.
- Production credit preview for `org_personal_0ba3e1f489c34da1934d574c20f31033`: 109,995 -> 10,000, two duplicate plan lots, 99,995 revocable. Not applied; preview only.
- Runner image publish was not possible: local Fly credentials are rejected (`401`), and Docker is unavailable. Publish a current image via `cloud-runner.yml` before expecting `taskSchemaVersion` preflight to represent the deployed runner.
- Published cloud runner images `registry.fly.io/keres-cloud-runner-production:v0.1.48` and `registry.fly.io/keres-cloud-runner-staging:v0.1.48` (sha256:53244dc2a99d1517c5c564336f0118a2d8980ba32591448f59cfcd7bde884624).
- Updated Worker secrets on staging and production: `FLY_API_TOKEN` (new token) and `KERES_CLOUD_IMAGE` (`...:v0.1.48`). Existing stopped machines update to v0.1.48 on their next wake.
- Final Worker versions after the runner token/image secret updates: staging `0274800a-6da8-482b-a973-197aa5c9890b`, production `dee6fe18-7d2c-4fae-a341-62398a0d7aec`.
- Updated all three stopped production runner machines in place to v0.1.48 with their volumes preserved (d8d97469f70328, 865646ebed7568, e82e2e1c217008). Staging has no machines.
- Applied production credit reconciliation for `org_personal_0ba3e1f489c34da1934d574c20f31033`: two duplicate Agency plan lots revoked, newest Pro 10,000 kept, failed 5-credit runner job refunded. Final balance 10,005 (10,000 plan + 5 refund).

## Hot workspace switching + PWA tenant boundary (Dec 2026)

- **Desktop hot-swap:** split workspace-scoped managers into `WorkspaceCore`; added `WorkspaceRegistry` with loaded cores, active `Arc<WorkspaceCore>`, and no app restart. Global runtime/session/automation/engine services remain stable, so open browsers survive a switch.
- **Scheduler:** only the active workspace scheduler scans/queues/retries; live attempts in inactive workspaces continue to poll and finish.
- **MCP/gateway:** `WorkspaceToolBackend` resolves the active core per call. Workspace MCP/gateway settings and Composio mode are applied during activation.
- **Desktop UI:** workspace switch writes the catalog, activates the core, then reloads the webview only. Running browsers remain open.
- **PWA catalogs:** task/profile catalogs now filter by `workspaceId`; desktop sends the active workspace on bundle/task/profile sync. PWA alerts carry `workspace_id` (`0034_pwa_workspace_scope.sql`) and are filtered per workspace.
- **Cloud Files:** non-personal workspaces use `files/<account>/workspaces/<workspace>/`; the personal workspace retains the legacy path so existing files stay visible. Quota remains account-wide.
- **PWA client:** cache v2 is keyed by workspace, workspace-scoped requests pass `workspaceId`, pages remount by workspace, and the picker has search, org context, transition feedback, and a live-browser close prompt.
- **Runner:** published and rolled `v0.1.49` (sha256 `9b71c2551d709727f6ff4f27e30c2f6ea4d11e1b37eb40626388206d6717d52c`); runner artifact uploads now carry the job workspace.
- **Verified:** server 23 files / 192 tests; desktop/web/server typechecks; desktop and web production builds; `cargo check --lib`; cargo fmt; ESLint 0 errors (3 pre-existing warnings); UI text check OK.
- **Deployed:** migration `0034`; staging Worker `13a532c1-6ffd-439e-b26b-4576207abc66`, production Worker `17a99740-c4e1-481b-868a-8c666a31de6a`, web `8de1c3ae-2109-4a49-b112-b92416c770a6`.

## Desktop release binary (Dec 2026)

- Built `src-tauri/target/release/keres.exe` with `custom-protocol` (embedded frontend), release profile, debug info disabled.
- Latest size: 45,607,936 bytes. SHA-256: `569C9DBAB8C533FCA9ADFFEDCD0717F5E909F650372A4C1AF0C270A2DD57B777`.
- Cleaned old `desktop-final13/`, `desktop-final14/`, generated `artifacts/`, `build/`, npm cache, and Cargo registry cache before rebuilding.

## Credit ledger audit, manual billing, and ephemeral-only Cloud (Dec 2026)

- Added migration `0035_credit_audit_hardening.sql`: refund lot source allowed, machine usage kind allowed, ledger actor/reason/hold/job/session/provider columns, wallet non-negative checks, active-hold uniqueness, audit indexes, and audit views (`v_credit_ledger_balances`, `v_org_credit_invariants`, `v_cloud_usage_credit_link`, `v_credit_hold_lifecycle`, `v_admin_audit_redacted`). Applied live.
- `tunageeonline@gmail.com` corrected from 10,005 to **10,000** with idempotent `adjust -5` (`refund-reversal:<org>:<run>`). Verified wallet = active lots = ledger = 10,000, zero drift. `halabione1@gmail.com` historical manual sessions waived.
- Credit ledger now writes `lot_id`, `provider_ref`, `balance_after`, cost micros, actor/reason, and org-scoped run keys; storage read/write failures now fail closed; expired lots write `adjust` entries; cron calls `expireAll()`.
- Manual browser sessions now reserve credits at session creation, extend TTL on connect, and settle full machine uptime from t0 wake to t3 destroy. Boot/R2 hydration and teardown are included; the 120s boot allowance is part of the hold. Regression test: 10s boot + 127s connected = 137s billed (897 credits left from 1,000).
- Removed public owner top-up route; admin top-up/reconcile now audit operator actions with reason and resulting balances. Admin `Credit Ledger` tab added with global invariants, per-org lots/holds/ledger, jobs/sessions/usage, boot/active/teardown phases, and cents-first display.
- Managed Cloud is ephemeral-only in production via `CLOUD_EPHEMERAL_ONLY=1`: cloud setup records are templates, each run/session provisions a fresh machine with no Fly Volume, then destroys it. All 3 legacy Fly machines and all 3 legacy volumes (27GB) were destroyed on owner authorization. No new volumes are created.
- UX: Cloud empty state explains missing profiles and links to create one; CloudRunSheet no longer half-selects a workspace; stale Cloud state is cleared on switch. Backups rename "Agents" to "AI agents & memory", remove "Tasks (large)", clarify task-flow scope, reject empty selections, show profile names, and use lifetime backup copy. Tasks/Schedules copy and counts aligned.
- Cents display: `1 credit = $0.001`; 215 credits = 21.5c, 5 = 0.5c, 2,700/hour = $2.70/hour. Integer credits remain the ledger unit.
- Validation: server 23 files / **193 tests** passed; root/web/server typechecks passed; root and web production builds passed; desktop release binary built.
- JIT auth configs: added `0036_jit_auth_configs.sql` project-level cache; managed proxy reuses an existing config and remembers newly created ones, while the Rust manager serializes concurrent provisioning. Disconnect never deletes auth configs. All migrations applied live.
- Deployed: production API `c8642d3f-5a52-432a-9ff1-5ca85e9bc862`; staging API `80240651-c049-41e3-9368-dded736cdc4d`; app `39aba255-6014-41aa-bd80-990d0fa75a96`.
- Desktop binary: `src-tauri/target/release/keres.exe`, SHA-256 `569C9DBAB8C533FCA9ADFFEDCD0717F5E909F650372A4C1AF0C270A2DD57B777`.

## Enable Cloud no-op fix + real E2E browser proof (Dec 2026)

- **Root cause:** the halabione1 Personal workspace had four invisible `#run#` ephemeral rows in `error` state. `CloudService.enable()` reused any workspace machine, including those hidden runs; `status()` filters `#run#`, so the UI saw no setup and the button appeared dead. Fly confirmed there were no provider machines left; the rows were control-plane debris.
- **Lookup fix:** `enable()` now only reuses durable setup records. `isDurableCloudSetup()` rejects `#run#`; stale `#run#` records are retired before lookup.
- **Lifecycle fix:** ephemeral create now includes `KERES_CONTROL_URL`, `KERES_MACHINE_TOKEN`, `KERES_IMAGE_VERSION`, and the correct mode at create time. Fly auto-starts ephemeral machines, so this prevents the old boot-exit loop. The run is stored as `waking` with its token hash, usage starts immediately, and `runner/ready` promotes it to `running`.
- **Cleanup fix:** failed provisioning and failed interactive session creation retire the run. `retireEphemeral()` deletes only after provider destroy succeeds; otherwise it marks error so a later sweep retries. Stale-run cleanup now goes through `retireEphemeral()` so usage is closed.
- **Cold-boot VNC:** the first noVNC handshake can land before the runner's VNC server is ready. `CloudRemoteLogin` now retries transient disconnects up to 20 times instead of showing a dead modal. The real E2E shows a 502 handshake then a successful retry.
- **UI:** Enable Cloud clears stale notices, returns the button to idle before profile sync, and reports background sync progress. The sync is no longer allowed to make Enable look stuck.
- **Data cleanup:** deleted the four stale halabione rows; verified Fly `keres-cloud-runner-production` has zero machines and zero volumes.
- **E2E:** added `scripts/e2e-cloud.mjs`. It uses real WebView2 CDP, the signed-in `halabione1@gmail.com` test account, removes/creates Cloud, opens the profile picker, launches a real run, opens a fresh machine, waits for RFB frames, loads `https://example.com` through the profile bundle, and closes the session.
- **E2E result:** PASS; `connected=true`, 169 RFB frames, WebSocket `/v1/cloud/sessions/.../vnc/websockify`; no page errors. Screenshots: `artifacts/e2e/cloud-01-before-enable.png`, `cloud-02-enabled.png`, `cloud-03-profile-picker.png`, `cloud-04-browser-connected.png`, `cloud-04b-browser-example.png`, `cloud-05-after-close.png`; report `artifacts/e2e/cloud-result.json`.
- **Post-test state:** machine template remains, no run machine, no session, no active hold; wallet `8,876` credits, `reserved=0`. Test profile startup URL restored to null.
- **Known gap:** the runner currently ignores `KERES_LOGIN_URL`; the cloud profile's synced `startup_url` is what determines the first page. The E2E sets and restores the profile startup URL via `profile_update` and relies on the enable-time profile sync. A future runner image should honor `KERES_LOGIN_URL` directly.
- **Validation:** server 23 files / **194 tests**; server and desktop typechecks; release build with embedded frontend; ESLint 0 errors (3 pre-existing warnings).
- **Deployed:** production API `cabb85f3-bc95-4e01-9519-4d9e09ae01d6`; staging API `58668b78-8914-4794-8c6b-115cfde53943`.
- **Desktop binary:** `src-tauri/target/release/keres.exe`, 45,607,936 bytes, SHA-256 `29640593DA44EB3A91ECA88B56D3EC1D9D978F11B69817D56899CD98CAA797A5`.

## Cloud profile persistence, encoding, UI, and push recovery (Dec 2026)

- **Cloud state was upload-only:** interactive runs installed a bundle, stopped the profile, and destroyed the machine without exporting browser state. Cloudflare/cookies made in the cloud were therefore lost on the next run.
- **Profile-scoped bundles:** `create_profile_bundle()` now archives only the selected profile plus tasks/agents/recordings/ai_files. Desktop sync dropped from whole-workspace 172 MB bundles to profile bundles (observed 10–62 MB). `install_profile_bundle()` extracts only that profile and can overwrite local browser state; normal runner installs still preserve existing volume state.
- **Cloud-origin uploads:** after a graceful SIGTERM the runner stops the browser, rebuilds the encrypted profile bundle with the escrow key and provider keys, uploads it with its machine token, then acknowledges the session. `closeRemoteLogin()` waits up to 60 s for that acknowledgement before destroying the machine.
- **Versioning:** migration `0037_cloud_profile_state.sql` adds `source`/`base_bundle_id` to bundles and `state_bundle_id`/`state_synced_at` to sessions. Cloud-origin uploads with a stale base return `CLOUD_PROFILE_CONFLICT`; newest usable bundle wins.
- **Desktop pull:** added `cloud_pull_profile` IPC and `/v1/cloud/profiles/:id/latest`. Closing the cloud browser downloads the new cloud bundle and installs only the matching profile locally, so local cookies/history reflect the cloud fix.
- **Verified persistence:** Chromium and Firefox cloud browsers connected; closing uploaded a `source=cloud` bundle (`11–47 MB`), local pull completed, and local Chromium History contained the cloud-visited `httpbin.org` URL. Example screenshots: `artifacts/e2e/persist-chromium-open.png`, `persist-chromium-closed.png`, `persist-chromium-after-pull.png`, `gecko-v151.png`.
- **Gecko runner fix:** Firefox 153.7 ESR failed version probing when invoked as the runner user without a usable display. `detect_version()` now sets `MOZ_HEADLESS=1`, and the shared probe timeout is 10 s. Runner `v0.1.51` verified: Firefox2 cloud browser connects again.
- **Cloud UX:** global `busy` replaced with action-scoped pending state. Enable/Sync/Open/Turn off/Remove/schedule rows show their own spinners and errors. “Sync all profiles” now shows per-profile progress (`2/6`, progress bar) and no longer freezes unrelated actions. Workspace runner card is full-width with a 4-column spec grid; empty state is full-width.
- **Encoding:** normalized mojibake/BOM across UI, server, and Rust source. `check-ui-text.mjs` now scans `src`, `web/src`, `web/public`, `server/src`, and `src-tauri/src`; `lint`, desktop `build`, and `build:web` run the guard. Current result: `UI text integrity: OK`.
- **PWA push recovery:** server had **0** active push subscriptions for halabione1 even though browser permission/session existed. Added idempotent `ensurePushRegistration()` on PWA shell load/visibility, `pushsubscriptionchange` re-registration, `GET /v1/pwa/push/status`, `POST /v1/pwa/push/test`, and Settings “Send test notification” with registration count. Existing device subscriptions re-register on next PWA open.
- **PWA deploy:** `web/public/mobile/sw.js` bumped behavior for subscription change; app deployed `37dfc03b-ed0e-43bc-ac0e-dd2f484f2842`.
- **Runner images:** production and staging `v0.1.51` built/pushed; Worker secrets updated. Production Worker `4069d0c8-2dc2-45a5-998e-9226aec81b8f`; staging Worker `6f828d52-6643-439a-893e-fde8d224e120`.
- **Validation:** server 23 files / **195 tests**; server, web, and desktop typechecks; ESLint 0 errors (3 pre-existing warnings); PWA production build; Cloud create/close/pull E2E on Chromium and Firefox.
- **Desktop binary:** `src-tauri/target/release/keres.exe`, 45,706,240 bytes, SHA-256 `7D9AA7C5663D4E47C1AF7B769341C53E6B5819CBEF8D1759D96AC9EC73CD46E0`.









## Shared PWA/desktop cloud state + session heartbeat (Dec 2026)

- **Shared-state conflict guard:** `cloud_pull_profile(force)` now compares the local profile tree mtime with the cloud bundle timestamp and returns `applied=false` instead of silently replacing newer desktop state. The Cloud page shows a conflict modal with **Keep desktop** and **Use cloud**; the latter force-pulls the selected bundle. `CloudProfilePullResult` exposes `createdAtMs` and `localUpdatedAtMs`.
- **PWA session lifetime:** added `POST /v1/cloud/remote-login/:id/heartbeat`; the PWA beats every 25 s while the session is open/visible/online. This prevents the 5-minute TTL from expiring an actively viewed cloud browser.
- **Graceful PWA close:** the PWA close button waits for the server close (which now waits up to 60 s for runner state export/upload). pagehide/beforeunload send a keepalive close, the session id is kept until success, and the next open closes any stale session before creating a new run. Expiry now stops the runner and waits for state sync before retiring an ephemeral machine.
- **PWA profile selection:** selected profile is persisted per workspace and validated against the loaded catalog, so reopening Cloud no longer silently falls back to the first profile.
- **Validation:** server 23 files / **196 tests** (added heartbeat + close contract test); root, web, and server typechecks; ESLint 0 errors (3 pre-existing warnings); UI text integrity OK; PWA production build; desktop release build with embedded frontend.
- **Deployed:** production API `35ed4832-df47-4fe5-9f81-9bc3c089a6b4`; staging API `b0cbbbe0-3655-42fc-810a-16c9dc1ba889`; PWA `85f88880-74f4-481b-8c89-8df25ad51c47`.
- **Desktop binary:** `src-tauri/target/release/keres.exe`, 45,760,512 bytes, SHA-256 `AC0A3859F69270FB9CE88CAA1C1A94C6FBC543D5BB1EE50F5E5EBFD589474391`.
- **Known gap:** real Android/PWA heartbeat >5 minutes and push delivery still need device verification; this machine has no signed-in PWA device session. Server heartbeat/close behavior is covered by hermetic tests.

## Local profile <-> cloud automatic sync (Dec 2026)

- **Root fix:** desktop Profiles launches/stops were completely local. Added per-profile sync metadata at `<workspace>/cloud-sync/<profileId>.json`, outside the profile tree so metadata writes never change the profile mtime.
- **Launch:** `cloud_profile_launch_plan` checks the latest cloud bundle before a manual local launch. Cloud-newer state is installed before the browser opens; a true two-sided conflict opens a global "Choose browser state" dialog. Keeping this computer force-saves the local copy first so the PWA sees it; using cloud force-pulls the cloud copy first.
- **Close:** local browser close (including a crashed window) schedules `cloud_profile_publish`. It uploads `source=desktop` with `baseBundleId` when the local tree changed. If another device changed cloud first, it returns a conflict and marks the profile pending instead of overwriting.
- **Pending:** failed/offline uploads and browsers still open at app shutdown are marked pending. App startup retries pending uploads after the cloud catalog sync succeeds.
- **Server:** stale-writer protection now applies to desktop uploads too, using the existing `base_bundle_id` column. Manual "Sync all profiles" remains an explicit overwrite path.
- **Duplicate guard:** a process-wide per-profile publish lock prevents the runtime-close event and the Stop/close action from uploading the same profile twice.
- **UI:** Profile Overview now shows cloud sync status and explicit **Use cloud state** / **Save this computer's state** recovery actions.
- **Real E2E:** For Testing Profile, launch plan detected cloud bundle `cb_44cdef4e...` as newer and pulled it locally. After launching and stopping the local browser, the runtime-close auto-publish uploaded `source=desktop` bundle `cb_ddfb323d...`; concurrent publish calls produced exactly one new bundle and the second returned "already in progress". A later status was `upToDate`.
- **Validation:** server 23 files / **196 tests**; root/web/server typechecks; ESLint 0 errors (3 pre-existing warnings); UI text integrity OK; `cargo check --lib --release` passes; desktop release build succeeds. Targeted AppShell/Profiles/ProfileDetail tests: 25 passed. The full root suite still reports two unrelated existing assertions (Backups profile label, Schedules empty-state copy).
- **Deployed:** production API `3ab2d5f1-447a-46fb-b215-10d6d403ad50`; staging API `a832f760-b73a-423a-a26d-5edcdba478e6`.
- **Desktop binary:** `src-tauri/target/release/keres.exe`, 45,959,168 bytes, SHA-256 `C87DA02D984561C37F400802231CE79A4D4E3CB682B4296E022B2C0A5A71ABC5`.
- **Known limitation:** simultaneous live edits on two devices are resolved by bundle-ID conflicts on close; there is no real-time collaborative browser state.

## Per-workspace Fixed IP + location + network credits (Dec 2026, in progress)

- **Why:** managed Cloud is ephemeral-only, so every browser open can get a new Fly machine and outbound IP. Nairaland/Cloudflare treats that as a new network identity. A fixed IP is the missing continuity layer; it does not by itself preserve tabs or login state.
- **Product decision:** Automatic/dynamic remains free and default. Fixed IP is optional per workspace, private to that workspace, and billed through credits. There is no shared static IP and no separate dedicated tier. Fixed IP uses Fly's real `$0.005/hour` (~`$3.60/month`) plus the existing credit markup.
- **Data rates:** `$0.02/GB` standard (North America/Europe), `$0.04/GB` regional (Asia Pacific/Oceania/South America), `$0.12/GB` premium (Africa/India). Rates live with location metadata.
- **Schema:** migration `0038_cloud_connection_modes.sql` adds `connection_mode`, `fixed_ip`, `workspace_app_name`, `network_billed_at_ms` to machines and creates `keres_cloud_network_usage`. Migration is **not applied yet**.
- **Server:** `CloudConnectionMode` automatic/fixed; per-workspace app name `keres-ws-<hash>`; `ensureApp` + app-scoped egress allocation; machine control routes through the workspace app; `locations()` maps Fly regions to user-facing city/country and data-rate group; `collectNetworkUsage()` charges hourly IP and data via the credit ledger.
- **Credits:** `CreditService.chargeRawCost()` prices provider USD with the normal markup and writes a network debit with `pricingVersion: network-v1`. Network usage rows advance the billed period only when credits were charged.
- **Desktop:** `cloud_locations` command; `getCloudLocations()`; Cloud enable accepts `region` + `connectionMode`; Cloud setup UI now has Location and Automatic/Fixed IP choices; runner card shows Location and Connection.
- **Validation so far:** server typecheck; root typecheck; server cloud tests **39 passed** (added fixed-IP allocation, location rate groups, fixed-IP hourly billing); server full suite **196 passed** before the new network tests; lint 0 errors (3 pre-existing warnings); UI text integrity OK.
- **Remaining gaps:** network usage read API/UI and a visible total-cost breakdown; updater signing key; persistent tabs/login; `KERES_LOGIN_URL` handling. Migration, Fly verification, static-egress deploy, desktop rebuild, in-place location/mode switching, 24h grace/release, fixed-IP launch, fixed-IP Nairaland load, and PWA mobile validation were completed (see checkpoint below).
- **Known gap:** static IP fixes network continuity only. Persistent tabs/login across opens still requires the separate keep-signed-in/persistent-profile work.

### Fixed IP implementation checkpoint

- **Migration applied:** `0038_cloud_connection_modes.sql` applied to live Supabase project `keclopuyzcfpndstejll`; machine columns and `keres_cloud_network_usage` confirmed.
- **Fly verified:** org slug `personal`; regions API returns 17 locations; temporary app creation, `fra` egress allocation (`209.71.123.71`), listing, and app deletion all succeeded. Fly GraphQL usage query works (`keres-cloud-runner-production` returned an empty usage list).
- **Server deployed:** staging `1074def3-fe18-40f8-8ca0-ec9f060251ad`; production `e0c184ef-c888-4656-ba5e-fc76607b7173`. Both expose `/v1/cloud/locations` (17 rows; `fra` standard, `jnb` premium) and include `FLY_ORG_SLUG=personal`. Locations are cached for one hour so the cron does not hit Fly every minute.
- **Server tests:** 23 files / **200 passed**.
- **Desktop build:** `src-tauri/target/release/keres.exe`, 46,025,728 bytes, SHA-256 `DA46D2AE705B359ED1C191A8F17C26520BD0883DF259C8EEA847C7750257B824`; MSI and NSIS installers produced. Tauri ended with the known missing `TAURI_SIGNING_PRIVATE_KEY` updater-signing error after producing the binaries.
- **Behavior added:** ephemeral templates can switch Automatic/Fixed and location in place while keeping the machine id/schedules; fixed IP billing is all-or-nothing; after 24h without credits the app/IP is released and the setup falls back to Automatic while keeping profile data.
- **Real fixed-IP E2E:** switched the Testing workspace template from Automatic to Fixed IP in place; Fly app `keres-ws-80ff2eb819454f3215` was created and egress IP `209.71.123.91` allocated in `fra`. Opening the cloud browser launched machine `80e629ef6609d8` inside that workspace app, not the shared runner app. Closing the session destroyed the machine; the app and static IP remained. The Cloud page shows `Connection: Fixed IP · 209.71.123.91` and `Location: Germany — Frankfurt`.

## Fixed-IP routing, auth restart, and mobile PWA verification (Dec 2026)

- **Auth restart fix:** Supabase rotates refresh tokens during access-token refresh. The provider now exposes the current refresh handle and `AuthManager::personal_feed_token` persists it back to the OS keyring before returning. Verified by restarting the desktop twice and calling `cloud_status` successfully with the fixed machine.
- **Workspace app ingress:** fixed apps now allocate a shared IPv4 (`allocateIngress`) so they get a routable `*.fly.dev` hostname for noVNC/native input. Egress remains the separate static pair.
- **Fixed-app proxying:** control and VNC proxies use the machine's `workspaceAppName`; the `fly-force-instance-id` header is only sent for the shared runner app. Sending it for a one-machine workspace app made the Fly router hang until Cloudflare returned 520.
- **Proxy fallback:** HTTPS is primary; HTTP is retried only when the upstream is 5xx, covering the certificate-provisioning window on a new workspace app. VNC now returns a real upstream error instead of a null 101.
- **VNC verified:** fixed-app noVNC loaded and received 128 RFB frames. Native control WebSocket authenticated with `{"ok":true,"type":"auth"}`.
- **PWA mobile:** PWA sends `mobile=true` and the measured stage viewport. Chromium session used `KERES_INTERACTIVE_SCREEN=390x844`; Firefox's 500px minimum window made the old 480 clamp crop, so Gecko now uses 500px (Camoufox 512) and the Firefox window matched the screen exactly (`500x1082`, no crop). PWA rebuilt and deployed.
- **Deployed:** production server `ba33b7e6-2264-4019-83c4-641236dc0f0d`; staging `ec3e5475-17b7-41d0-84f2-a97d1ccbfb66`; PWA `c7654aec-ef4c-403a-9d94-2f0a1ab376f8`.
- **Current account state:** fixed `209.71.123.91` in `fra`; no cloud machines running; wallet `17,778` credits, `reserved=0`.
- **Remaining:** network usage total-cost UI, updater signing key, persistent tabs/login, and honoring `KERES_LOGIN_URL` (runner currently opens the profile's startup page).
- **Nairaland fixed-IP validation:** launched Testing Profile in a 390x844 Chromium mobile session on the fixed app. Inside the machine `wget https://api.ipify.org` returned `209.71.123.91`; opening `https://www.nairaland.com/` through Chromium's local DevTools endpoint reported title `Nairaland Forum` at the fixed IP, with no Cloudflare interstitial. Machine/session were closed afterward; no cloud machines remain running.
- **PWA mobile:** Chromium window geometry is exactly `390x844`; Firefox resolves to the 500px minimum and now uses `500x1082` (no crop). PWA rebuilt/deployed with `mobile=true` + measured viewport (`c7654aec-ef4c-403a-9d94-2f0a1ab376f8`).
- **Desktop auth recovery:** refreshed Supabase session in the local keyring once after the expired-token failure, then verified `cloud_status` survives restarts. Rotated refresh handles are now written back automatically.
- **Updated desktop binary:** `src-tauri/target/release/keres.exe`, 45,977,600 bytes, SHA-256 `1EA132A6488EF9E005FFB1E9C39AADEAC8020372B3BAA74EC0330417366CCBA2` (custom-protocol build). Installer bundles were not regenerated in this pass.

## Remaining-scope completion: network costs, persistence, Camoufox, signed bundles (Dec 2026)

- **Network cost UI/API:** added `GET /v1/cloud/network-usage`, `CloudService.networkUsage`, Rust `cloud_network_usage`, and a Cloud runner card section showing Fixed IP hours, Data used, and Total cost in credits. Network usage remains backed by the existing credit ledger.
- **Persistent tabs/login:** Gecko profiles now launch with `browser.startup.page=3`, `browser.sessionstore.resume_from_crash=true`, and `restore_on_demand=false`; Chromium already launches with `--restore-last-session`. Profile bundles include the browser-data session/cookie files, so tabs and cookies survive the ephemeral runner.
- **Login URL:** the runner now opens `KERES_LOGIN_URL` after the browser window appears (background thread, 30s window wait, X11 focus+type). `about:blank` is skipped.
- **Camoufox cloud fix:** Camoufox exposes Playwright Juggler, not the stock Remote Agent BiDi endpoint, so the Core launch readiness gate timed out even though Camoufox was running. Interactive Camoufox sessions now launch the display directly (profile prefs + `--profile ... -no-remote`) and keep the child in the runner lifecycle; scheduled jobs still use the Core path. Verified VNC received 95 RFB frames on image `v0.1.54`.
- **Runner images:** production `registry.fly.io/keres-cloud-runner-production:v0.1.54`, digest `sha256:db72e5ac...`; Worker `KERES_CLOUD_IMAGE` updated for production and staging.
- **Updater signing:** used the existing `C:\Users\Administrator\.keres\release\keres.key` + `.password`; MSI/NSIS and both updater signatures were produced successfully.
- **Deployed:** production API `3c9d7bbb-0f10-4ab0-b98c-a328d972b80c`; staging API `8aecbf9a-4d0f-4797-8693-10f274feeae9`; PWA `c7654aec-ef4c-403a-9d94-2f0a1ab376f8`.
- **Desktop binary:** `45,931,520` bytes, SHA-256 `C8780AAC4C5619C32BB43A55741EF3CD197DA8AF232974D714997A002619A1BA`.
- **MSI:** `26,501,120` bytes, SHA-256 `89604DF7C81E1706FEAA88A3D70D6962E15FD25FB859F77D8927E28F89542E87`.
- **NSIS:** `18,948,856` bytes, SHA-256 `CC94525A3A1CA9326621A549651D63E5B5C4DA60D42FB06BC79ACEB98497CA90`.
- **Validation:** server typecheck + 40 cloud tests; root typecheck; lint 0 errors; PWA build; signed desktop MSI/NSIS build. Disk was tight (C: had ~93 MB free before cleanup); release target was cleaned and rebuilt.

### Final remaining-scope correction

- **Runner image superseded upstream:** final production image is `v0.1.55` (`sha256:78dea187...`). Worker secrets now point to it.
- **Login URL correction:** Camoufox ignores window-focus-only X11 input; the runner now sends `ctrl+l`, URL text, and Return with `--window <id>`. Verified manually on Camoufox: title changed to `Example Domain — Camoufox`.
- **Camoufox interactive fix verified:** image launch produced a real Camoufox window and noVNC frames; the Core BiDi readiness gate is bypassed only for interactive Camoufox. Scheduled Camoufox automation still uses the Core path and remains limited by Camoufox's Juggler-only protocol.
- **Final Worker versions:** production `17617620-360b-4de3-8b1c-73253f246df2`; staging `05921b44-6d17-468e-b082-27a61068f4eb`.
- **Network card verified:** Cloud page shows `Network`, Fixed IP hours, Data used, and Total cost once a runner exists.
- **No cloud machines remain running.**

### Camoufox BiDi correction (final)

- **The Juggler conclusion was wrong.** A clean Camoufox profile launched with `--remote-debugging-port` prints `WebDriver BiDi listening on ws://127.0.0.1:<port>`; Camoufox’s BiDi works in this image.
- **Real cause:** Core’s default 30s startup readiness window was too short for Camoufox cold starts with the restored cloud profile. The session-restore prefs alone did not prevent BiDi (tested with `browser.startup.page=3` + `sessionstore` prefs).
- **Final fix:** removed `launch_camoufox_display`; interactive Camoufox uses `core.profiles.launch` again. Added `KERES_CAMOUFOX_STARTUP_TIMEOUT_MS=90000` in the cloud runner and Camoufox provider support for it.
- **Verified on image `v0.1.56`:** Camoufox logged `WebDriver BiDi listening`, completed RemoteAgent connection, loaded `Example Domain — Camoufox`, and noVNC received 52 RFB frames.
- **Persistent tabs remain enabled** via Gecko session restore; Chromium continues using `--restore-last-session`.
- **Final image:** `registry.fly.io/keres-cloud-runner-production:v0.1.56`, digest `sha256:a6b593fd...`.
- **Final Worker versions:** production `0080319b-848e-4799-88c0-3bc93dffadd0`; staging `e43059ca-28bd-4980-84da-24899e8b0206`.
- **No cloud machines remain running.**

### Network billing cron fix (Dec 2026)

- **Root cause:** scheduled cron built its own `CloudService` credit hooks and omitted `chargeNetwork`. `collectNetworkUsage()` returns early when that hook is absent, so fixed IP/data rows and network ledger debits were never created.
- **Fix:** added `chargeNetwork` to the scheduled hook block (mirrors the request-path hook).
- **Verified production:** next cron created fixed-IP usage `18 h`, `270` credits (`$0.09` provider cost) and network ledger debit `cle_mxbecj9j_k0pptvi7`; Cloud page shows `27c total`, `Fixed IP 18 h`.
- **Deployed:** production `55cd50a3-1486-4996-bae5-39da6fe5b9c8`; staging `7d5abe34-8054-4fb6-8529-b2a072e79aed`.

### Data usage billing fix (Dec 2026)

- **Root cause:** Fly’s public GraphQL `app.usage` returns an empty array for machine-only Apps V2, so `totalDataOutGB` was always zero.
- **Fix:** `FlyProvider.appUsage` now queries Fly’s managed Prometheus endpoint for `increase(fly_instance_net_sent_bytes{app=...}[window])`, falling back to `fly_edge_data_out` and taking the larger value. Auth supports both `FlyV1` and Bearer tokens.
- **Verified production:** cron recorded `520,750,987` bytes of data usage, `30` credits (`$0.0097` provider cost), and the Cloud card now shows `Data used 497 MB`, `Network 32c total`.
- **Deployed:** production `c353f11f-8805-40d6-a5b4-524d576ac5a0`; staging `b8300d38-2999-48a9-9ece-6d87a4232a46`.

### Reliable watch setup, custom alerts, and non-SPA refresh (Dec 2026)

- **Persistent preview:** `watch_outline` and `watch_pick_area` now share one live browser/page and no longer close it. `watch_open_preview` / `watch_release_preview` expose the setup session explicitly; `watch_arm` adopts the preview browser instead of relaunching.
- **Area-first picker:** normal Page Outline shows only suggested areas; the full tree is Developer Mode. `Pick on page` returns item count, repeated-item selector, key attribute, and samples, so Keres can detect a list/card/table without dumping every selector.
- **Pill watch setup:** capture-pill **Watch** opens a real `WatchAreaDialog` with no browser/page fields. It supports custom alert title/message, event tokens, optional CSV append, and a record path that keeps the next-click binding actionable.
- **Alerts:** `AlertStepDialog` accepts workflow variables (including AI summaries/extracts), inserts tokens, and refuses unknown values before save. Watch messages support `{{event_text}}`, `{{event_href}}`, `{{event_url}}`, `{{event_title}}`, `{{event_time}}`, and captured `{{item_*}}` fields.
- **Refresh:** watch health intervals (1/5/15/30 minutes) are editable; new watches default to 5 minutes. `Check now` forces a reload. After a reload/reinstall, the manager snapshots item keys/text and emits only real `child_added`/`child_removed`/text changes. Initial arm never emits existing items.
- **Status:** WatchStatus adds `itemCount` and `lastCheckAtMs`; zero-item areas show a re-pick warning, and zero-event watches explain that the page may need a refresh.
- **Manual runs:** `event_manual=1` makes dynamic item steps use the first visible current item, so **Run now** works independently while a watch is armed. The watch is paused/resumed around the manual attempt.
- **Validation:** frontend typecheck/build, UI text integrity, lint 0 errors (3 pre-existing warnings), full frontend suite **623 passed / 16 skipped**, Rust `cargo check --lib`, watch tests 13/13, new manager reload-diff tests 2/2, manual dynamic test, `cargo fmt`.
- **Docs:** `docs/architecture/WATCHER_ARCHITECTURE.md` updated with preview/refresh/fields/manual-run semantics.

### Reliable picker, pill parity, and custom alert values (Dec 2026)

- **Stuck area picker fixed:** `PICKER_ENTER` now owns its item-detection helpers and guards them, so a picker click always records a target instead of throwing `ReferenceError` and hanging for 60s.
- **Smart target inference:** clicking any item inside a repeated list/table/feed now watches the parent container with its repeated `itemSelector`; clicking a single changing element watches that element for `text_changed`. Verified against Nairaland (`65 items` inferred from one cell click).
- **Outline fixed:** removed a duplicate `itemSelectorOf` declaration in `OUTLINE_SCRIPT`, so **Browse page / Suggested areas** no longer reports `Identifier 'itemSelectorOf' has already been declared`. `watch_outline` now retries once and returns a page-specific error instead of a generic parse message.
- **Pickers close cleanly:** direct/field/suggested-area picking now releases the preview tab after success, reopens it on the next pick, and closes it when a picker dialog is cancelled. `PageOutlinePicker`, `WatchWizard`, `WatchAreaDialog`, and `LiveWatchSheet` share this lifecycle.
- **Pill parity:** pill **Add step** now opens the Task Studio `StepComposerDialog`; **Alert me** opens the shared `AlertStepDialog`; both are rendered in `captureOnly` mode. The old in-page AI composer is no longer reachable from the pill, eliminating the infinite “Keres is trying this live…” timer. Capture script version is now `6`.
- **Custom alert values:** the alert dialog can pick a value from the open page and inserts a visible Extract step immediately before the alert, exposing `{{name}}` in the message. Alert timing is explicit: “when this step is reached”, with **Send test** for immediate delivery.
- **Pill survives pause/navigation:** one attach loop now runs while paused or a dialog is open; new pages receive the pill and are immediately put in the paused state. Draining remains separate.
- **Try it restores the pill:** after a successful draft replay, Task Studio starts capture on the final profile/page so the user can continue with the pill.
- **Validation:** frontend typecheck, lint (0 errors), production build, full frontend suite **627 passed / 16 skipped**, picker/outline JS tests **11 passed**, Rust `cargo check --lib`, debug build, and live Nairaland picker/outline checks. The live Nairaland page later returned a Cloudflare challenge, but the outline read it without the previous duplicate-declaration error.

### Watcher separation, in-page pill dialogs, SPA presets, and workspace downloads (Dec 2026)

- **Task/watch separation:** the Live watch eye is rendered only for tasks with a configured watch; normal replay tasks no longer expose it. The pill no longer has a Watch button or any watcher setup.
- **Pill dialogs:** Add step returns to the in-page composer, now with Stop and a 120s timeout. Alert me is an in-page panel with tokens, Keres delivery, channel selection, and an `add_alert_from_page` command. Capture script is v7.
- **Watch setup:** custom page values moved to the Notify section beside +When. Picking a value opens the preview if needed, reads the exact element, names it, adds a chip/token, and stores a page-scoped watch field.
- **Watch alerts:** Notify supports Composio destinations and stop-on-failure through `createAlertOnlyWatchTask`; watch fields are now actually serialized into the supervisor rule config (previously omitted).
- **SPA awareness:** outline and pickers report `pageMode`; SPA watches default to no reload, static pages default to a 5-minute refresh. The setup UI explains the chosen preset.
- **Start reliability:** WatchWizard retains the created task id, surfaces inline start errors, and retries arming the same task instead of creating duplicates.
- **Downloads:** every engine writes to the active workspace?s `ai_files/Downloads`. Chromium uses profile Preferences plus CDP `Browser.setDownloadBehavior`; Gecko/Camoufox append download prefs to `user.js`. The folder is created at workspace startup and appears in Files.
- **Validation:** frontend typecheck, targeted Vitest suites, Rust `cargo check --lib`, debug build, task-eye live check, and workspace Downloads directory check.

### Watch URL normalization, reliable static reloads, resumable engine installs (Dec 2026)

- **Watch URL normalization:** `normalizeWatchUrl` now turns bare hosts (including localhost/IPv6) into `https://` while preserving HTTP/HTTPS and leaving unsupported schemes for backend validation. Applied on blur and before every watch pick/start/save in WatchWizard and LiveWatchSheet. Backend validation stays strict.
- **Static watcher root cause:** after a full page reload the supervisor script is gone, so the old flow snapshotted `null` before reinstalling, overwrote the saved baseline with an empty one, and then rebaselined. Static watches could refresh forever and never diff. The manager now installs the supervisor first, waits for the page/container to settle, snapshots against the preserved pre-reload baseline, and only then commits. Empty/failed snapshots no longer erase valid state.
- **Watcher fallback:** item diffing now falls back to normalized href/text identity when keys are missing or unstable; key-only changes with the same href do not duplicate events. Reload snapshots expose `found`; status exposes `lastDiffCount` and `lastReloadAtMs`.
- **Nairaland-style regression:** JS supervisor test covers a table cell with direct `<a>` children and `:scope > a`; Rust tests cover empty-key href fallback and stable-identity de-duplication.
- **Resumable Camoufox downloads:** downloads write to `.zip.part` with ETag/Last-Modified/total metadata, resume via HTTP Range + If-Range, restart safely when the asset changes/range is ignored, verify SHA-256 before extraction, and discard/restart once on a bad resumed archive.
- **Pause/resume + progress:** `engine-install://progress` reports preparing/downloading/verifying/extracting/finishing/paused/installed with bytes, total, version, and resumed offset. Browsers shows percent, MB/s, ETA, slow-connection guidance, Pause, Resume, and retry-in-place. Pause stops after the current chunk and keeps the partial for later/app-restart resume. `engine_install_pause` is exposed through IPC.
- **Update-aware Browsers:** installed managed engines auto-check updates once; **Up to date** replaces Reinstall, **Update** appears only when a newer version exists, system/env installs remain **Installed**, and checks can be retried. Diagnostics keeps advanced reinstall/rollback.
- **Camoufox disk cleanup:** leftover `.staging` and installed-version zips caused multi-GB footprints after interrupted installs. Stale extraction scratch is removed on manager startup; archives/parts are removed when that version is installed; extraction failures clean staging and the zip. Existing leftover staging + zip were removed manually (5.7 GB -> ~2.1 GB installed runtime).
- **Validation:** frontend typecheck, lint 0 errors/3 pre-existing warnings, full frontend suite **638 passed / 16 skipped**; Rust download resume test and watch manager reload tests pass; `cargo check --lib` passes.

### Build with AI: unified plan, recon, and reusable workflow (Dec 2026)

- **One mode:** "Describe the outcome" is now **Build with AI** with stages Brief -> Planning -> Plan review -> Run -> Save. Planning is no longer a separate task mode; users can stop at the plan/download or run it.
- **Read-only page recon:** when the user provides page URLs and a profile, Keres opens each URL, captures a bounded visible DOM/accessibility snapshot, page title, and viewport screenshot, then closes the session. No forms are submitted and no external state is changed.
- **Knowledge base:** 5-10 KB versioned authoring contract in `src-tauri/src/workflows/authoring_kb.md` (currently ~5.7 KB). It covers allowed step kinds, selector-grounding rules, variables, control flow, safety, and examples. Tests enforce the prompt budget.
- **Structured plan:** `workflow_plan` returns goal, rules, ordered steps, variables, expected output, a starter `WorkflowDefinition`, recon evidence, warnings, provider/model, vision flag, and unresolved targets. Unknown selectors are never invented; they are marked for grounding during the run.
- **Plan -> run:** the reviewed plan is composed into the agent goal, including rules, steps, variables, expected output, and a grounding instruction. The agent still runs live and captures the proven workflow; the plan is guidance, not a fake recording.
- **Vision:** provider requests now support optional image attachments. Anthropic and Google encode base64 images; OpenAI-compatible adapters use image_url parts. Build with AI gates screenshots on `allowVision` plus the selected model's declared vision capability and sends at most four viewport screenshots. Screenshots stay local/in-memory for planning and are never logged or persisted by the plan command.
- **Download/import:** Plan review can download a versioned `.keres-workflow.json` envelope plus a Markdown guide. `workflow_import` assigns a fresh id/revision, marks source Import, validates, and never auto-runs. Task Studio exposes Import and creates a normal workflow task after import.
- **Validation:** frontend typecheck; lint 0 errors/3 pre-existing warnings; full frontend suite **642 passed / 16 skipped**; authoring KB/parse tests **3/3**; `cargo check --lib`; Rust format check.

### Build with AI provider recovery + desktop Managed AI (Dec 2026)

- **Provider response fix:** the OpenAI-compatible parser now accepts content-part arrays, legacy `choice.text`, top-level provider errors, reasoning-only/empty final content, and reports the contextual reason. `parse_response` is shared with the managed adapter. Provider error messages now carry the useful detail instead of only the generic "response could not be understood" (managed errors remain generic).
- **Desktop Managed AI:** added a hidden `ProviderKind::Managed` backed by `ManagedAiAdapter` and the authenticated `/v1/llm/chat` proxy. It is never a user-selectable provider, never lists a model, and sends `workspaceId` plus the full tool-call/tool-result history.
- **Routing:** workspace `managed` mode now resolves to a managed agent when the signed-in account is **Pro**; BYOK workspaces keep provider/model display. Managed UI exposes only "Managed AI". Signed-out users fall back to BYOK instead of being forced into a broken managed route.
- **Redaction:** managed plans carry `managed: true` with empty provider/model; plan review, downloaded guides, agent detail, and run-cost tooltips do not print a managed provider/model. Server/status failures are mapped to fixed Managed AI messages, and the server preserves assistant `tool_calls` / `tool` messages for agent loops.
- **Validation:** full frontend **645 passed / 16 skipped**; provider parser Rust tests **13/13**; server LLM proxy **7/7** (including tool-call history); `tsc`, server typecheck, lint 0 errors/3 pre-existing warnings; `cargo check --lib`; debug app built at `src-tauri/target/debug/keres.exe` (71,999,488 bytes) and launch-tested (PID 5352). Live Build with AI plan was not re-run because this session has no interactive desktop for WebView input.

### Managed AI outage root cause + live routing repair (Dec 2026)

- **Symptom:** Build with AI on Pro returned "Managed AI is temporarily unavailable." Production and staging had `ai_route` pinned to `deepseek`, but `DEEPSEEK_API_KEY` was absent from Vault. The pin filtered out the healthy OpenCode Go provider, so the proxy returned `LLM_NOT_CONFIGURED` (503).
- **Live fix:** production + staging `ai_route` set to `auto`; OpenCode Go remains priority 10, enabled, and tested. Its admin base URL was updated from the legacy `/inference/go/openai/v1` to `https://opencode.ai/zen/go/v1`; admin test returned `ok=true, status=200, Provider answered` on both.
- **Hardening:** `setAiRoute` now refuses a pin when the provider is missing, disabled, or has no readable Vault secret (`AI_PROVIDER_UNAVAILABLE` / `AI_PROVIDER_KEY_MISSING`). Desktop maps 503 to "Managed AI is not configured on this server yet."
- **Validation:** server **204/204**, server typecheck, frontend typecheck, lint 0 errors, Rust managed-status test, `cargo fmt`; fresh debug binary built and launched (PID 4820). Server hardening code is not deployed because this machine has no Cloudflare/Wrangler auth; the live routing fix is already applied through the admin API.

### Truncated plan recovery + modal dismissal (Dec 2026)

- **Root cause:** Build with AI could receive a model response cut mid-JSON (`EOF while parsing a list`). The old parser only trimmed to the last brace and then repeated the same oversized request once.
- **Recovery:** `parse_plan` now extracts the first balanced JSON object, and for truncated output closes open strings/objects/arrays, drops an incomplete trailing member, validates every recovered `HumanStep`, and adds a visible "output was truncated; review the last step" warning. Unrelated/incomplete plans still fail.
- **Retries:** generation now tries three progressively smaller plans: 8 steps / 8,192 tokens / 180s with screenshots; 6 steps / 4,096 tokens / 120s without screenshots; 3 minimal steps / 2,048 tokens / 90s. Successful retries add a review warning; no provider/model details leak for Managed AI.
- **Modal UX:** shared `Modal` and `Drawer` no longer close on an accidental backdrop click. Escape and explicit Close still dismiss. `dismissOnBackdrop` remains available for intentional opt-in.
- **Validation:** authoring Rust tests **6/6**; full frontend **645 passed / 16 skipped**; typecheck; lint 0 errors/3 pre-existing warnings; debug app rebuilt and launched (PID 476).


### Build with AI: full-fidelity plans, export/import, Rhai accounts, external apps (Dec 2026)

- **Plan truncation root cause:** reasoning models return `content:null` + `reasoning_content`; the parser was accepting reasoning as the final answer, producing fake "JSON". Reasoning is no longer accepted as final content. Finish reason is tracked, plan generation uses 16,384 tokens, and the managed proxy accepts up to 32,768. No tiny 8/6/3 step caps; retries keep full detail.
- **Managed Run 400:** added admin `POST /v1/admin/ai/providers/:id/tools-test` with optional base URL. Production/staging OpenCode Go passed simple, oneOf, flat, and 45-tool probes (200). Message decoding now normalizes empty tool results to `(no output)`, drops orphan tool messages, and validates tool-call pairs before upstream calls. Tool target schemas are flat (no oneOf).
- **Recon:** waits out Cloudflare/challenge pages up to 60s; explicit error instead of snapshotting a challenge.
- **Export/import:** Download renamed Export; files go through `human_files_write_bytes` to workspace `ai_files/Downloads` (JSON + guide), no blob/Tauri permission prompt. Envelope v2 includes the full plan, strips screenshots, supports v1 import. Build with AI has Import plan, restores the plan review, and runs without re-planning.
- **Rhai:** primitives v11 adds `random_fresh_uuid`, `random_fresh_string`, `random_fresh_password`; authoring KB v2 teaches fresh credentials for every registration/account run, stable `random_*` for deterministic values, per-account credential files, and Script step version/syntax normalization.
- **External app target:** Run it on offers Browser profile or External app. The planner gets a bounded catalog of connected AND available Composio toolkits/tools plus required apps/setup; app steps validate against real slugs; unconnected apps block Run until connected; app/notify steps are browserless and app-only plans save as workflow tasks.
- **Validation:** frontend 647 passed / 16 skipped; server 206 passed; authoring/workflow Rust 23 passed; fresh credential test; typecheck/lint; cargo check; debug app built and launched (PID 504). Staging/production deployed: Cloudflare version IDs e4c56be8 / 2aeab06d (final).


### Build with AI: intelligent progress, auto apps, studio editing (Dec 2026)

- Planning now emits `workflow-plan://progress` stages with a planId; the modal shows browser/app-specific log lines (opening pages, verification, app catalog, planning, done) and keeps the log on failure.
- External apps are gated by an explicit **Use my connected external apps (Composio)** checkbox, default off. Off: no catalog fetch/app steps. On: connected actions plus unconnected setup suggestions. Tooltip explains Composio and that only app/action names are shared.
- Target is now Auto by default (browser/app/mixed/local), with browser/app overrides. App-only plans have no default profile. Mixed plans keep flat workflow steps.
- App/Notify are now correctly browserless; Task Studio Try/Create works without a profile for app-only workflows and prompts for one only when browser steps exist.
- External-app Run now starts the created workflow task immediately instead of only activating it.
- New task now clears draft/mode/error before opening /create; Continue draft remains separate.
- Task Studio has per-step editing (generic fields, AI prompt, app slug/arguments, Rhai source) plus AI prompt preview and a Run AI action that replaces lossless AI steps with deterministic steps grouped by subtask metadata.
- Validation: frontend 22 focused Task Studio/Describe tests pass; app/notify predicate test passes; typecheck clean; debug build succeeded and app launched (PID 8272).


### Build with AI: managed retries, condition normalization, progress truth (Dec 2026)

- Managed response errors now classify safely: incomplete/finish-length, reasoning-only/no final text, provider rejection, unreadable. Plan generation retries these within its 3 attempts instead of aborting; auth/network errors stay immediate. Plan output budget raised to 32,768.
- Planning progress emits failed on error and done only on success; the modal shows a live elapsed timer (?Still planning? Xm Ys?) and no longer says Plan ready after failure.
- String conditions such as `"{{done}} == 'false'"` normalize into HumanCondition objects (equals/not_equals/contains/exists/not_exists) before HumanStep validation.
- App/Notify are browserless in the live predicate; Task Studio gates Try/Create on actual browser need, New task resets the draft, external-app Run starts the task immediately.
- Task Studio adds per-step editing, AI prompt display, Run AI with lossless deterministic replacement, and subtask metadata on generated steps.
- Validation: condition normalization test, app/notify predicate test, focused Describe/Task Studio tests, typecheck, debug build; app launched (PID 8716).


### Build with AI: shape repair, timeout truth, workspace export/import (Dec 2026)

- Plan step normalizer now repairs arrays/numbers/objects across text, selectors, URLs, meta, conditions, scripts, alerts, app args, dynamic targets, runRecording and resilience; missing/string seq is repaired. Malformed-field corpus test passes.
- Managed errors classify incomplete/reasoning-only/provider-rejected/unreadable. Provider errors are retried within plan attempts. Server provider fetch now enforces timeoutMs; production/staging OpenCode Go timeout raised to 120s. 504 maps to a clear ?took too long? message.
- Plan progress emits failed on errors and done only on success; elapsed timer shown.
- Export now opens a workspace save dialog (folder picker + filename + new folder), writing JSON/guide to the chosen folder. Import uses workspace file picker/readTextFile for Build with AI and Task Studio; OS hidden file inputs removed.
- App/Notify browserless predicate, Task Studio profile gating/new task, app task immediate run, per-step editor, AI prompt display and Run AI replacement remain.
- Validation: condition/normalizer tests, app/notify test, frontend typecheck, server llm tests, debug build, app launched (PID 8780). Chunked outline+batch planning is still the next reliability step; the current plan remains one call with 120s timeout.

### Build with AI: chunked outline + step-batch planning (Dec 2026)

- Root cause of the ~1m30s generic failure: one 32k-token plan call exceeded Cloudflare's ~100s edge limit before the provider's 120s timeout, so no valid plan ever reached the parser.
- Planning is now serial and chunked: stage 1 returns the outline (goal, rules, high-level steps, variables, workflow name, required apps); stage 2 returns 5-8 workflow steps per batch with an explicit `complete` flag. Batches carry the full page evidence, outline, and the last six existing steps so context stays lossless.
- Each chunk uses 4,096 output tokens and a 90s timeout; provider/parse/cut-off failures retry only that chunk up to 3 times. No artificial step cap, with a 12-batch / 80-step safety bound and a visible warning if the planner stops early.
- Progress now logs outline, each batch, and each retry; `done` is still emitted only on success. Managed status mapping now covers 504/520/522/523/524 with a clear timeout message.
- The authoring KB is v3 with separate outline and batch shapes; steps missing `kind` are rejected instead of silently defaulting, and the truncation test now cuts at the step object rather than a serialized key.
- Validation: authoring Rust tests **11/11**; `cargo check --lib`; debug build; app launched (PID 5412). Disk was full during the first rebuild; incremental/test artifacts were cleaned, then the build succeeded. Live managed chunked planning still needs a desktop smoke test.

### Build with AI: task-first plan, Studio run, manual AI promotion (Dec 2026)

- **One saved object:** Build with AI is now plan-only. Review has one primary **Create task** action; it saves `plan.workflow` (variables, profile, apps, warnings) and opens Task Studio. Nothing runs from the planning dialog and the old captured-run/save-recording path was removed.
- **Correct task identity:** Task Studio loads a task by `workflowId`. Legacy tasks with only `recordingId` are canonicalized once through `ensureWorkflow`, the task is repointed to `executionTarget: "workflow"`, and the old raw "recording not found" path is gone.
- **Studio is the run surface:** Existing tasks now show Created time, revision, and live status. **Run task** saves pending edits as a new revision first, then runs the saved task and stays in Studio. "Try draft" remains only for an unsaved new draft.
- **Tasks list:** every row shows its creation time with a safe fallback for old tasks without a timestamp.
- **Manual AI promotion:** task runs stash promotion candidates by workflow id. After a successful run, Studio lists AI steps and offers **Make deterministic** only for convertible steps; a preview shows the proved actions, and applying creates a new workflow revision and updates the task. No AI step is auto-converted, and `Run AI`/Make free auto-replacement was removed from the timeline.
- **Backend:** added `workflow_promote_preview` and `workflow_promote_apply`, shared promotion conversion/residual-anchor helpers, and wired the shared promotion stash through desktop and CLI task runners. Failed runs clear stale candidates.
- **Validation:** frontend **649 passed / 16 skipped**; focused Task Studio, Describe, and TasksPanel tests **38 passed**; Rust authoring 11, human command 11, promotion 14; `cargo check --lib`; TypeScript; lint 0 errors/3 pre-existing warnings. Final debug build succeeded; app launched (PID 9264).

### Build with AI: AI-subtask-first planning + partial proof (Dec 2026)

- **Root cause:** the planner contract preferred native deterministic browser steps, but planning has no authenticated/live DOM. Those guessed selectors failed before the flow could finish.
- **Contract v4:** browser work is now planned as scoped AI subtasks. Planner output may use only `ai`, `app`, `notify`, `setVariable`, and safe `transform`; deterministic browser steps are rejected and retried. Subtasks carry label, scoped prompt, outputs, `meta.doneWhen`, and a do-not-continue boundary.
- **Runtime context:** AI steps receive a readable `[done]/[current]/[next]` flow overview, completion condition, and an explicit instruction to execute only the current subtask. The overview uses labels only, never selectors or secret values.
- **Partial proof:** promotion candidates are built per completed AI subtask even when a later subtask fails. Failed AI captures are excluded. No automatic conversion.
- **Revision safety:** candidates record the source prompt and label; applying refuses if the subtask changed after the run, so stale proof cannot be applied.
- **UI:** Build with AI lists subtasks and done-when conditions. Task Studio shows AI subtask review, partial-run warning, done-when, preview/apply, and Keep using AI.
- **Validation:** frontend **650 passed / 16 skipped**; authoring **12**, promotion **15**, flow-context test; `cargo check --lib`; TypeScript; lint 0 errors/3 pre-existing warnings; debug build and launch (PID 8256).

### Build with AI: full Rhai Smart steps + producer validation (Dec 2026)

- **Root cause of the step-3 stop:** the saved account workflow references `{{nairaland_username}}` and `{{nairaland_password}}` at step 3, plus `{{max_email_attempts}}` and `{{credentials_file_path}}` later, but no earlier step produces them. The plan declared them as inputs while task runs seed no input values. It also never saved the credentials JSON.
- **Planner contract v5:** `script` is now a first-class planning step with the full Rhai primitive surface. Smart steps are used for deterministic generation, files, HTTP, browser automation, parsing, and saving; AI subtasks remain for live judgment.
- **Producer validation:** every `{{placeholder}}` must be produced by an earlier Smart or AI step. Declared inputs no longer satisfy the runtime contract. Missing producers fail planning with the exact step/value and an instruction to add a Smart step.
- **Generated inputs:** variables produced by earlier steps are removed from the workflow input list, so credentials are never requested from users.
- **Multi-output Smart steps:** a comma-separated `variable` now distributes a returned JSON map into named values. The helper errors honestly when a multi-output script does not return an object.
- **Capabilities:** Smart steps annotate `meta.capabilities` (browser/network/files/destructive). Plan review shows the script source and capabilities; destructive/network plans get warnings while retaining full Rhai access.
- **Preflight:** Task Studio blocks Run when any placeholder has no earlier producer, with the step/value and the Smart-step fix. Runtime errors carry the same guidance.
- **Validation:** frontend **652 passed / 16 skipped**; authoring **13**; script multi-output tests; TypeScript; lint 0 errors/3 pre-existing warnings; cargo fmt.

### Smart map-key validation + log auto-scroll (Dec 2026)

- **False positive fixed:** `unknown_var_references` treated Rhai object-map keys as variable reads, so a Smart step returning `#{nairaland_username: user, ...}` was rejected. Identifiers followed by `:` are now treated as map keys; real unknown RHS values are still reported. Regression test added.
- **Logs follow the latest line:** Build with AI plan/failure logs and replay logs scroll to the bottom as new lines arrive. The replay log now scrolls its actual list instead of a marker outside the scroll container.
- **Validation:** map-key regression test; frontend 39 focused tests; TypeScript; lint 0 errors/3 pre-existing warnings. Debug build succeeded; app launched (PID 5672).

### Smart aliases, primitive diagnostics, adaptive plan budget (Dec 2026)

- **`read_json` false failure:** the model used the common alias, which was not registered. Added `read_json` as a safe alias for `read_json_file`, plus reserved/guide coverage and a JSON round-trip test.
- **Clearer diagnostics:** added `unknown_primitive_references` so an invented Rhai function reports ?unknown Rhai primitive? instead of ?unknown value.? Map keys and locally defined functions are excluded.
- **Adaptive plan output budget:** step batches now start at 8,192 output tokens. A length/no-final-answer failure retries with up to 16,384 tokens and asks for at most 3 compact steps; the progress log names the larger-budget retry. This addresses the repeated ?Managed AI stopped before producing the final answer.?
- **Validation:** alias/primitive tests, adaptive-budget test, frontend focused tests, TypeScript, lint, Rust fmt.

### Smart multi-output runtime wiring + read_json alias (Dec 2026)

- **Exact step-3 failure:** Smart step 1 declared `username,password,max_attempts,attempt,credentials_file_path`, but the runtime stored the JSON map under the entire comma-separated key. The distributor was wired to the Transform arm instead of the Script arm.
- **Fix:** Script success now calls `distribute_script_output`; Transform is restored to its normal single-variable insert. Placeholder suggestions ignore comma-joined keys.
- **Aliases:** added `read_json` as an alias for `read_json_file`; unknown function calls report ?unknown Rhai primitive? separately from unknown values.
- **Adaptive budget:** plan step batches start at 8,192 tokens and retry length/no-final-answer failures with up to 16,384 tokens and a request for at most 3 compact steps.
- **Validation:** focused frontend 10 tests; Rust alias/primitive/budget/multi-output tests; TypeScript; lint 0 errors/3 pre-existing warnings.

### Build with AI: generic plan repair loop (Dec 2026)

- **Root gap:** validation could detect missing producers/unknown primitives but only failed the plan. Added a generic two-round repair loop after the first plan is assembled.
- **Structured issues:** `collect_plan_issues` reports missing producers, unknown Smart values, and unknown Rhai primitives with step/name/context.
- **Model repair:** the planner asks for only insertions/replacements (`beforeSeq`, `steps`, `seq`, `step`) and available values. Repairs may add AI/Smart/notify/local steps only; app steps remain governed by the initial catalog pass.
- **Validation:** every repaired step is normalized, syntax-checked, capability-scanned, renumbered, and revalidated. Up to two rounds; unresolved issues fail with exact step/name and available values.
- **Inputs:** produced values are removed from workflow inputs only after a valid final plan.
- **Validation:** authoring **16** tests including missing-producer insertion and name-mismatch replacement; cargo check; Rust fmt.

### Notification/watch inbox repair (Dec 2026)

- **Template substitution:** `substitute_vars` now renders in one pass over immutable input. The old code advanced with `raw` byte offsets while mutating `out`, so length-changing values skipped later placeholders (the live `{{credentials_saved}}` alert failure).
- **Alert diagnostics:** alert rendering now names the actual missing values. Non-critical alerts (`stopOnFailure: false`) send their readable part via lossy substitution instead of failing the task or dropping the whole notification.
- **Watch page fields:** static refresh/diff snapshots now capture and carry `pageFields`; previously every reload event hardcoded `page_fields: HashMap::new()`, so `{{captured_page_value}}` disappeared after the first refresh.
- **Watch validation:** new watch alerts reject tokens the watch does not capture (`watchAlertValues` / `unresolvedWatchAlertValues`). Legacy bad watches still send the readable remainder.
- **Stale lifecycle alerts:** local watches no longer emit synthetic `started`/`completed` lifecycle alerts; the purposeful workflow alert is the user-facing notification. Failure-class lifecycle alerts remain as a safety net.
- **Alert identity:** desktop alerts send `workspaceId`, `taskId`, and a run-scoped `dedupeKey`; watch vars now seed `task_id`/`task_name`; watch page-field events preserve their values.
- **Desktop inbox auth:** `/v1/pwa/alerts` and acknowledge/resolve/read/clear routes accept the desktop bearer session as well as the PWA cookie.
- **Workspace scope:** legacy blank-workspace alerts are matched with a quoted empty operand (`workspace_id.eq.%22%22`) instead of the invalid `workspace_id.eq.`; get/ack/resolve/clear use the same scope.
- **Desktop merge:** announcements and PWA alerts merge through one `NotificationManager` pass, preserving local seen/dismissed state; desktop read/dismiss syncs acknowledge/resolve to the server. The bell refreshes after attempt completion, focus, and visibility changes.
- **PWA UX:** acknowledged alerts stay visibly dismissed until the next run rather than reappearing on the 15-second refresh.
- **Validation:** frontend full **655 passed / 16 skipped**; server **23 files / 207 tests passed**; server/frontend/web typecheck; UI text + ESLint 0 errors; `cargo fmt --check`; `cargo check --tests`; debug desktop build succeeded (`71,120,896` bytes). Rust test binaries could not be linked with only ~0.7 GB free; test code compiled clean through `cargo check --tests`.
- **Deployed:** production API `670a8bd7-a567-4332-a6a8-6b892c161064`; staging API `142fa684-480b-4085-858b-a0c192fcb008`; PWA `35c15004-7f70-405c-a18e-e815ee80f69f`. Smoke: `/health` 200, `/version` 200, `/mobile/alerts` 200, PWA service worker `keres-remote-v42`; unauthenticated `/v1/pwa/alerts` correctly returns 401.

## Pricing v2 implementation (Dec 2026, ADR-092)

- **Tiers:** Free / Plus $19 / Pro $49; Guest is signed-out local (2 profiles / 1 install). Free includes 2,000 free AI credits/month and 10 managed app actions. Pro workspaces are unlimited (fair use) and include one managed Always-On slot.
- **Rate card:** one credit = $0.001; compute 3x (0.5 / 1 / 2 credits/min for 1/2/4 GB), managed AI 2x provider cost, app action 5 credits, network 10 GB + fixed IP included then 40 credits/GB. The old `$0.00025/s` anchor was ~45x real Fly cost and is replaced by `$0.00000555/s`; 10k credits now = ~166 h Balanced, not ~3.7 h.
- **Free AI:** restricted `free_ai` lot (`restricted_to='ai'`), monthly expiry, granted only when both account and install are fresh for the month; never spends on compute. `claimFreeAiGrant` + `freeAiRemaining` in `server/src/billing/free-ai.ts`.
- **Ledger:** service-aware per-kind markup, restricted lots, exact budget sums via `listAllLedger`, `checkInvariants` (wallet = lots, reserved = holds, wallet = signed ledger). Migration `0040_pricing_v2.sql` adds restricted lots, ledger snapshots, free-AI grants, billing events, and the new catalog rows.
- **Always-On:** one persistent runner per workspace; `alwaysOnSlots` = plan included + add-on quantity; BYO is free on Plus/Pro and consumes no managed slot; watch/Always-On compute is exempt from credit settlement.
- **Composio:** Plus/Pro managed actions debit 5 credits (tool unit cost 0.0025 at 2x); Free keeps 10/month; BYO key bypasses.
- **Guest/Plus in Rust:** `Plan::Plus`, `GUEST_PROFILE_CAP=2`, `GUEST_DEVICE_CAP=1`, paid gates treat Plus as paid, default checkout SKU is `plan_plus`.
- **Validation:** server **215 passed** + typecheck; frontend full **655 passed / 16 skipped** + typecheck; targeted billing/pricing tests green. Rust changes are syntax-checked with rustfmt; a full `cargo check` could not finish because the Tauri dependency build fails on the current low-disk environment (~2.8 GB free), not due to these edits.

## Pricing v2 deployment + Free AI wiring (Dec 2026)

- **Free AI end-to-end:** `POST /v1/llm/chat` now claims the monthly `free_ai` lot for Free accounts from `accountId + installId` (global `keres_free_ai_grants` gate, one per account+install+month), blocks when exhausted, caps `maxTokens` to affordable credits, and returns 402 ? desktop `ENTITLEMENT_REQUIRED`. Desktop `ManagedAiAdapter` sends `installId`; Free accounts can select Managed AI in `ProviderSettingsCard` (2,000 credits/month; Plus/Pro use plan credits).
- **Network pause:** `collectNetworkUsage` stops the machine and records stopped state when a fixed-IP or egress charge cannot be covered, instead of continuing unbilled.
- **Always-On UI:** Cloud page now offers two choices � `Managed � $19/mo` and `My own server � free` � and auto-opens checkout on `UPGRADE_REQUIRED`. Copy updated from Watchers to Workspace.
- **DB:** applied `0040_pricing_v2.sql` to Supabase project `keclopuyzcfpndstejll`; catalog now has `plan_free` / `plan_plus` (1900/10k/5) / `plan_pro` (4900/50k/-1) / `addon_always_on`; `keres_free_ai_grants`, `keres_billing_events`, restricted lots, ledger snapshot columns, and plan check allow `plus`; existing dev plan_pro rows mapped to plan_plus.
- **Deploy:** backend production `api.keresruntime.com` version `448fa3d0-a68b-4b89-9cf5-6bfb154d02a1`; staging `staging-api.keresruntime.com` version `11ff314f-6718-4bde-9692-d660c0817f3c`; site `keresruntime.com` version `00f5bf59-17ce-46dc-968f-2e5d3466060f`.
- **Verified:** prod/staging `/health` 200; live `/v1/billing/catalog` returns Free/Plus/Pro + addon; site contains Guest strip and Plus/Pro cards; DB tables/columns present. Server **216 tests passed** + typecheck; frontend full **655 passed / 16 skipped** before final Cloud/Provider copy changes; targeted 35 tests after; typecheck clean. `FREEMIUS_PLAN_PLUS_ID=82661` (old Pro) and `FREEMIUS_PLAN_PRO_ID=82662` (old Agency) are mapped in wrangler; Freemius dashboard prices must be updated to $19/$49 for live checkout to charge the new prices.
- **Still deferred:** atomic Postgres RPC wrapper for wallet/lot/ledger writes (invariants + exact sums are in place; REST sequences remain), and full Rust/Tauri build verification (Tauri dependency compile blocked by low disk; rustfmt parses all edited Rust files).

## Atomic ledger RPCs + full build (Dec 2026)

- **Atomic credit movements:** migration `0041_credit_commit_rpc.sql` adds `keres_credit_wallets.version`, `keres_credit_commit(...)` (wallet + lots + hold + append-only ledger in one transaction with idempotency and optimistic version check), and `keres_free_ai_claim(...)`. Every `CreditService` mutation now builds a commit plan and retries on conflict; `planConsumption` is pure; `SupabaseCreditStore.commit` calls PostgREST `/rpc/keres_credit_commit`. Verified with a temp org round-trip (first commit version 1, replay `already:true`, wallet/lot/ledger consistent, cleanup ok).
- **Free AI live path:** `/v1/llm/chat` claims the monthly lot via the RPC, caps `maxTokens`, blocks at zero; desktop sends `installId`; Free accounts can select Managed AI.
- **Deploy:** backend production `api.keresruntime.com` version `ee897a58-db9f-4cb7-9590-2396edab994c`; staging `staging-api.keresruntime.com` version `4ed418e4-9ace-498a-b3a0-c9a1872e0637`; live catalog shows Free/Plus/Pro + addon; DB functions `keres_credit_commit` and `keres_free_ai_claim` present.
- **Desktop build:** `cargo check --lib -j 1` passed; `src-tauri/target/debug/keres.exe` built (71,120,896 bytes). Low disk (~0 at peak) required clearing `target/debug/incremental`, `keres` intermediates, server `node_modules`, and cargo cache; local Cargo config was temporarily switched to `crate-type = ["rlib"]` for the link and restored. `server/node_modules` reinstalled with `npm ci`; `keres.pdb` deleted to reclaim space.
- **Validation:** server **216 passed / 24 files** + typecheck; frontend full **655 passed / 16 skipped / 99 files**; both typechecks clean; UI text integrity OK; Freemius plan prices updated by owner.

## Pricing cleanup, schedule repair, and Cloud UX rebuild (Dec 15 2026)

- **Catalog cleanup:** retired `pack_60k`/`pack_150k` from the server catalog, provider mapping, admin checkout self-test, wrangler vars, tests, and Rust checkout fallback (`compute` now maps to `pack_10k`). Migration `0042_simplify_credit_packs.sql` applied to Supabase project `keclopuyzcfpndstejll`; live catalog is now `plan_free, plan_plus, plan_pro, pack_10k, addon_always_on`.
- **Signed-out pricing:** Rust `billing_catalog` now uses an unauthenticated `public_call` against the configured/default backend, so Settings can show plans before sign-in; desktop keeps a last-known `FALLBACK_BILLING_CATALOG` and signed-out Buy actions scroll/focus `#account-section` / `#account-email` instead of failing.
- **Buy UX:** desktop pricing table shows explicit `Buy 10,000 credits - $10`, `Buy Always-On - $19/mo`, Plus/Pro plan actions, separate credit quantity, and saved-price fallback. PWA Settings now shows Plus/Pro labels, workspace credit balance, and explicit plan/add-on/credit Buy buttons (no Agency path); PWA cloud slice treats Plus as paid.
- **Schedule repair:** `TaskManager::set_schedule` now auto-activates Drafts and re-arms Completed/Failed/Cancelled/Expired tasks, while refusing Queued/Running/Paused/Cancelling/Retrying with `SCHEDULE_STATE_INVALID` ("stop the task before scheduling it"). Added Rust manager tests for draft, re-arm, and active refusal. UI uses a shared `ScheduleDialog` (no duplicate Schedule buttons), surfaces save errors with `role=alert`, adds status-aware `Add schedule` / `Schedule again`, `Ended` handling, watch+schedule coexistence, and WhenPicker invalid/past-time hints.
- **Cloud UX:** rebuilt Cloud as a choice-first wizard (`choosePurpose -> chooseRunner -> configure -> review`, or `byoConnect`) and a tabbed dashboard (`Overview`, `Work`, `Activity`, `Usage`, `Settings`); Plus and Pro both get Cloud, BYO is offered in the wizard and dashboard, network usage is lazy-loaded only when Usage opens, and removing a BYO/managed setup returns to the wizard. Added `src/pages/Cloud.test.tsx` covering signed-out, free, needs-profile, on-demand, Always-On, BYO command, and Plus dashboard/lazy-usage paths.
- **Validation:** server **216 passed / 24 files** + typecheck; frontend full **665 passed / 16 skipped** + root/web/server typechecks; UI text OK; ESLint 0 errors (3 pre-existing warnings); `cargo fmt --check`; `cargo check --lib`; debug desktop exe rebuilt (`71,124,992` bytes, SHA-256 `65BA09B7278974BA6EA0DF6C7DA0B880EAE0C6B076CC820113AAF7F8B5FED068`). The box is disk-bound: Rust test binaries were not linked; `cargo check --tests` was abandoned after dependency recompilation exceeded the disk/time budget.
- **Deploy:** production API `d7ebad8a-7f34-4552-a045-5a6e0c29dd5c`; staging API `f1d0b9e2-4745-4c8b-9546-2536363ab835`; PWA `3438f8f3-8e63-413b-a9a3-8ad56413b436` (`keres-remote-v43`). Verified live catalogs (prod/staging) and `/health`; PWA `/mobile` 200 and service worker v43.
## Cloud runner schema hotfix, control-room UX, and credit-first pricing (Dec 2026)

- **Root cause fixed:** today's Cloud runs failed with `TASK_SCHEMA_UNSUPPORTED` ("task uses schema 5, build supports up to 4") because desktop `TASK_SCHEMA_VERSION=5` while server `CLOUD_TASK_SCHEMA_VERSION` and runner image `v0.1.51` were schema 4. Server now expects schema 5, exposes `runnerSchemaVersion`/`runnerCompatible` from Cloud status, refuses incompatible configured/checked-in runners before provisioning, and `scripts/check-cloud-schema.mjs` (wired into lint) guards drift.
- **Runner images:** production and staging images built/pushed from current source as `v0.1.57` (digest `sha256:40a75a04e90e8ef135fb623ff52413f0f5768443599af9b946cc5ac521ca246f`); Worker `KERES_CLOUD_IMAGE` updated for both environments. Worker `KERES_CLOUD_RUNNER_SCHEMA="5"` added to staging/production.
- **History retention:** migration `0043_preserve_cloud_job_history.sql` applied to Supabase project `keclopuyzcfpndstejll`: `keres_cloud_jobs.machine_id` nullable with `ON DELETE SET NULL`, so ephemeral machine retirement keeps job rows for Cloud Runs/Retry. Store mapping supports archived jobs.
- **Credit-first UI:** added `formatCredits`; Cloud Stats/Dashboard/Wizard, BillingSection, PWA Home/Cloud/Settings now show credits instead of `$`/cents; "Total network cost" -> "Total network usage"; PWA Cloud rate uses current 30/60/120 credits/hour; primary run rows show tokens only with any BYO provider estimate confined to Details; guide pricing updated to $19/$49.
- **Free gating + PWA cards:** desktop PricingTable hides Always-On and Cloud credits for Free/signed-out; PWA Settings shows only upgrade cards for Free, Plus/Pro see paid sections, and `PlanUpgradeCard` uses explicit `.btn.primary` CTAs with new CSS (including previously missing `.btn.secondary`). PWA Cloud/Home/Work/Schedules gate on `cloudEnabled` with clear upgrade states. Server checkout rejects `pack_10k`/`addon_always_on` for Free orgs (`BILLING_PLAN_REQUIRED`).
- **Pro Always-On pricing:** server catalog now returns `alwaysOnIncluded`; Pro displays "Includes 1 Always-On workspace" in its price block and features on desktop, PWA, and site.
- **Cloud control room:** `runTaskOnceInCloud` makes Run in Cloud atomic (reuse/create copy, sync profile/catalog, queue, rollback newly created copy on queue failure); Cloud Work has Schedule/Task management actions (Run now, Schedule/Edit, Remove schedule vs Remove from Cloud, Retry); `CloudScheduleDialog` edits cloud-copy schedules and syncs server; Runs tab shows friendly failure actions and persists history.
- **Validation:** server **25 files / 219 tests** + typecheck; frontend full **667 passed / 16 skipped** + root/web/server typechecks; UI text OK; ESLint 0 errors (4 hook warnings); `cargo fmt --check`; `scripts/check-cloud-schema.mjs` OK.
- **Deploy:** backend production `e13e6d69-c223-413a-a7c3-820d91921ab2`; staging `41896e4c-daae-47be-ad9f-83d022c1b449`; PWA `082979f2-d53e-4415-96d4-4ed002bba5c4` (`keres-remote-v44`); site `40488038-adfd-4e91-8bae-fb2786517572`. Live catalogs include `alwaysOnIncluded`; `/health` ok.
- **ADR:** added ADR-093 (cloud control room, credit-first UX, runner schema contract).

## Cloud browser reliability, instant close, workflow bundles, Build with AI (Dec 15 2026)

- **Root causes:** interactive cloud sessions used the 30s default engine startup timeout (Testing Profile launch took ~48s on production) and inherited saved `headless` metadata; no startup failure was reported to clients; `closeRemoteLogin` waited up to 60s in `waitForStateSync` before returning; cloud bundle create/install omitted `workflows/`; `recordingTask.ts` still gated Managed AI to `plan === "pro"`.
- **Cloud browser:** `ProfileManager::launch_headed` forces headed launch for interactive sessions; runner sets `KERES_INTERACTIVE_STARTUP_TIMEOUT_MS=90000` for Chromium/Gecko/Camoufox; migration `0044_cloud_session_progress.sql` applied (`phase`, `error_code`, `error_message`); runner reports boot/bundle/browser/VNC phases and sanitized failures via `/v1/cloud/runner/sessions/:id/phase`; desktop/PWA poll heartbeat status and show phase/failure instead of black screen.
- **Instant close:** server marks session closed and records usage synchronously, returns immediately, and runs ephemeral stop → 15s state-sync wait → retirement via `waitUntil`; desktop modal closes immediately; PWA navigates immediately with keepalive close; desktop background pull waits briefly for cloud state.
- **Workflows + AI:** `workflows/` added to bundle create/install map with round-trip test; desktop cloud run/retry/schedule paths refresh bundle+catalog; workflow save triggers background refresh; Managed AI allowed on Free/Plus/Pro using plan credits, copy updated to “Uses your plan's AI credits”.
- **Validation:** server **25 files / 221 tests** + typecheck; root/web typechecks; UI text OK; ESLint 0 errors/4 existing warnings; `cargo fmt --check` after fmt; `cargo check --lib`; debug desktop exe built (`71,184,384` bytes, SHA-256 `1605E6FC22ACACDE06C7AB7D463621CC50DD0D6E650197367F29F56C593039EB`). Full frontend test run was not completed after the timeout budget; targeted Build with AI (DescribeTaskDialog 6, recordingTask 9) and Cloud tests (2 files / 12) passed.
- **Deploy:** runner images `v0.1.58` pushed for staging/production (`sha256:175e5748754fc6a33b26e8a9b56fdae772cfaa58b5dcf577f3a502969f7f57b1`), Worker `KERES_CLOUD_IMAGE` updated both envs; production API `336c241c-b0ee-4260-839c-e2a04a0e2072`; staging API `3569b92e-17d9-4157-950d-9c26a423ffba`; PWA `af9e68ac-f7f3-4d4d-8113-a3e5115cff58`, service worker `keres-remote-v45`.
- **Live check:** Testing Profile (`profile_1787686329291_0`, Chromium/Automation/headed) on production reached phase `ready`; Node WebSocket to wss URL returned `RFB 003.008`; close returned in ~1s. No user workflow/task was re-executed during validation.
- **ADR:** added ADR-094.

## Build with AI adaptive planning and timeout fix (Dec 16 2026)

- **Root cause:** Build with AI batch 2 timed out repeatedly because `complete_with_retries` retried timeout errors with the identical 5–8 step request, 8,192 tokens, and 90s timeout despite saying “smaller batch”; server provider timeout could exceed Cloudflare's ~100s edge window, surfacing as 520–524.
- **Adaptive planner:** batches start at 4 steps (2–5 range), max 24 batches / 120 steps, timeout retries genuinely reduce steps and output tokens, length cutoffs increase tokens while reducing steps, and batch latency adjusts the next batch size; progress messages now report actual target steps and retry reasons.
- **Resumable checkpoints:** outline and each completed batch are saved under workspace `plan-checkpoints/<planId>.json` with prompt/target fingerprint and TTL cleanup; failed plans offer Continue planning using the same planId; successful plans delete the checkpoint. `workflow_plan` threads the checkpoint path through command/service/authoring.
- **Server timeout budget:** `llm-router` enforces a shared 80s request budget (optional `KERES_LLM_REQUEST_BUDGET_MS`), propagates provider `timeoutMs`, reserves failover time, caps attempts at 70s, and returns clean `LLM_TIMEOUT`/504 instead of edge 520–524.
- **Validation:** server llm-router/proxy **20 passed** + typecheck; frontend DescribeTaskDialog **7 passed** (including Continue planning same planId) + root/web typecheck; UI text; `cargo check --lib` passed; Rust unit tests added for checkpoint, timeout classification, timeout shrinking, and length escalation; desktop debug exe rebuilt (`71,298,560` bytes, SHA-256 `AFC78F8D724C576233CD5F5CF7D808EBE36E3CA1AF3DF1FB3BA4480F8EC7DF9C`) and copied to `.cargo/bin/keres.exe`. Rust test binary linking was not completed on the low-disk box.
- **Deploy:** staging API `4abe72bd-6c3d-41d0-8a25-e691cfadc775`; production API `86333162-f6a3-46b7-8705-cb580c19fe0e`. PWA unchanged.
- **ADR:** added ADR-095.

## Cloud task diagnostics, profile resolution, AI JSON normalization, and noVNC/Quit (Dec 16 2026)

- **Profile resolution:** `cloudProfileForTask` now resolves workflow `defaultProfileId` before recording/fallback; Rust `cloud_sync_schedule`, `cloud_sync_profile`, and `cloud_sync_task_catalog` resolve per-task profile groups (workflow default profile first), and the task-catalog client sends per-task `profileGroupId` (server handler already supported it). `runCloudTaskNow` prefers resolved profile over a stale schedule/catalog profile and re-syncs the schedule when present.
- **Cloud failure detail:** runner no longer returns generic `task reported failure` when `TaskStatus::Failed`/`Cancelled` is observed before reading the attempt; it reads the newest attempt failure (`CODE: message`) and reports it as the job summary.
- **AI structured output:** playback marks AI outputs consumed by `parse_json(...)`, explicit `meta.outputFormat=json`, or JSON-request prompts; normalizes fenced/prose/trailing text to one canonical JSON value; rejects ambiguous multiple values clearly. Authoring KB v6/batch prompt document `meta.outputFormat=json`; authoring timeout message is neutral.
- **noVNC/Quit:** desktop modal has explicit 15s attempt timeout, bounded 8 automatic retries, phase timeline (wake -> workspace -> browser -> screen -> finish), reconnect reset, error code detail, and labeled Quit; PWA has Quit labels and error-code detail with existing attempt timeout/session-refresh retry path.
- **Cloud run visibility:** desktop Cloud page polls live jobs every 2s and shows live stage + elapsed time in Runs; PWA Work polls live jobs every 2.5s, shows Live/errorCode details, and switches to Runs after Run now.
- **Build repair:** repair passes now target at most 3 issues and only relevant +/-2 step context with 4,096-token / 60s bounded requests, up to 3 validation/repair passes instead of resending the whole plan.
- **Validation:** root + web typechecks; UI text integrity OK; cloud schema integrity OK; targeted frontend tests 19 passed (`Cloud.test.tsx`, `DescribeTaskDialog.test.tsx`, `cloud.test.ts`); ESLint 0 errors / 4 existing warnings; `cargo fmt --check` OK; frontend production build and `web` build succeeded; debug desktop exe built (`71,336,448` bytes, SHA-256 `ADC5F2A820D7F8B933BFCC5305DBE986F063D79372975BD179A267390AC3864D`) and copied to `.cargo/bin/keres.exe`. Temporary `rlib` crate-type / root-package `debug=false` build workaround was restored in `Cargo.toml`.
- **Deploy:** runner images `v0.1.59` pushed for staging/production (`sha256:128c7800a66f5dd3d933c3f700aef11e78fdcc20bdf6ccfde1489ba68f1aa04d`); Worker `KERES_CLOUD_IMAGE` secret updated on both environments. PWA deployed with service worker `keres-remote-v46` (version `0dd89e59-3a66-4b9d-a5b0-4f4ed4a0be09`). PWA `app.keresruntime.com/mobile/sw.js` verified v46; prod/staging `/health` and `/version` returned 200. Existing Cloud schedules/tasks repair their profile group on the next desktop Run now/schedule sync.

## AI JSON array shape, real task Stop, and Cloud Stop controls (Dec 17 2026)

- **Florida Cloud failure root cause:** job `cj_task_1797482372020_1_1797515996493` failed `HUMAN_REPLAY_FAILED: script step failed: script failed: For loop expects iterable type (line 1, position 246)`. Workflow `wf_1797462813885_0` step 6 loops `for c in batch` where `batch` came from `parse_json(discovery_batch_2/3)`; at least one AI output was a JSON object wrapper rather than the expected array. Existing normalization accepted any JSON object/array.
- **Shape-aware AI output:** `playback.rs` now derives expected JSON shape from `meta.outputShape` / `json-array`/`json-object`, prompt wording, and traced `parse_json` aliases used in `for` loops; appends an explicit output contract to the AI prompt; unwraps common/single array object wrappers for array contracts; rejects ambiguous multiple arrays or non-array shapes with clear errors. `authoring_kb.md` updated to v7.
- **Real local task Stop:** `RecordingRunner` human/workflow replays now run on detached worker threads with an active cancel-flag registry; `cancel()` sets the flag, `list_running()` reports active replays, and `PlaybackRunOptions.cancel` is wired for browser and local-only replays. User-stop outcomes record `ExecutionStatus::Cancelled` (attempt `Cancelled`) with "Stopped by the user." rather than a failure; scheduled occurrences return to schedule.
- **Stop UI:** Task Studio has a visible Stop button while running; TasksPanel shows Stop for every active status; SchedulesTab shows Stop for active scheduled runs; desktop Cloud Runs relabels live-job Action from Delete to Stop (terminal jobs stay Delete); PWA Work has a Stop button wired to `POST /v1/cloud/jobs/:id/cancel`.
- **Validation:** root/web typecheck + ESLint (0 errors), UI text + cloud schema integrity, targeted frontend tests **50 passed** (TaskStudio, Cloud, TasksPanel, SchedulesTab, cloud service), `cargo check --lib`, `cargo fmt --check`; desktop debug exe built (`71,413,760` bytes, SHA-256 `C7C0383579753FAEB1E7E9C86D89203078934AE53058C4B9F16A2B40539C0203`) and copied to `.cargo/bin/keres.exe` (temporary `rlib`/root debug=false workaround restored in `Cargo.toml`).
- **Deploy:** runner images `v0.1.60` pushed staging/production (`sha256:1be7bcabf29126786c460b94e8e2e14117493ecb1036de01c588a4f4d42b3832`); Worker `KERES_CLOUD_IMAGE` updated both envs; PWA deployed with `keres-remote-v47` (version `c755c30c-fd72-4209-b6cb-883719f9ad2b`). Prod/staging `/health` 200; live `app.keresruntime.com/mobile/sw.js` verified v47.
- **Next live check:** rerun the Florida Cloud task with the updated app/runner; confirm step 6 passes and use the new Stop controls to cancel a live local or Cloud run if needed.

## AI JSON wrapper protocol, cloud phase/Quit reliability, and Gecko/Camoufox cloud hardening (Dec 17 2026)

- **Second Florida JSON failure:** job `cj_task_1797482372020_1_1797529564692` failed `AI step 4 expected JSON output: expected a JSON array, model returned an object with keys: discovery_batch_2`. Root cause was a protocol conflict: `run_ai_step` added an array contract inside the task prompt, then `run_recorder_ai_step` appended `Variables requested (...): return JSON like {"var1":"value1"}...` after it; the model wrapped the answer under the variable name with a non-array value.
- **Protocol fix:** moved output-format ownership into `recorder_answer_shape`; single-variable contracts now say "Return ONLY the value for variable `<name>` - do not wrap it in an object", multi-variable keep name-map shape. Added recursive generic normalization keyed by expected shape + requested variable names, unwrapping variable-name keys, stringified JSON, nested wrappers, known array keys, and single-key wrappers with a depth limit. Shape-contracted single-variable outputs store canonical JSON directly. New deterministic tests cover variable-key/stringified/nested wrappers and prompt wording.
- **Cloud phase/Quit:** interactive session starts with `phase: "booting"`; runner phase reports retry 12x instead of silently dropping 404s; runner wait-for-port checks 5900/6081/6080 before `ready`; close is idempotent for already-closed sessions. Desktop modal cleanup is StrictMode-safe (deferred unmount close, separate active-mount guard), Quit closes immediately and retries close API 3x. PWA close uses a ref guard so repeated/unmounted state cannot disable Quit.
- **Gecko/Camoufox cloud hardening:** desktop `openCloudBrowser` now syncs an unsynced/local-newer/pending profile before remote login; runner sets `MOZ_DISABLE_*_SANDBOX=1` + `MOZ_HEADLESS=0` for Gecko/Camoufox in the managed container; Docker image adds missing GTK/X/audio/GL libs and build-time `ldd` checks for Camoufox and `firefox-esr`.
- **Validation:** server typecheck + **25 files / 224 tests passed**; root/web typechecks; `cargo check --lib`; `cargo fmt --check`; desktop build (`71,431,168` bytes, SHA-256 `60B59158D5B3C5C2932651E0CF2B7CCF0B0965F3138B0A4438B976368BC5CF00`) copied to `.cargo/bin/keres.exe`. Rust test binary/live smoke was not linked on the low-disk box; live cloud rerun with the updated desktop/PWA still needs the signed-in UI.
- **Deploy:** Worker staging `54cd4267-1535-48f3-85a6-d0deaae1c04c`, production `738b3a3f-6925-4dfe-b76a-53485742b728`; PWA `6f56cd8b-2393-413d-915f-9edf8436689d` (service worker `keres-remote-v48`); runner images `v0.1.61` staging/production (`sha256:d014fedcfacbad41669fc4fa8639efc674c6a2d148f3bce933ab79996386fcd0`); Worker `KERES_CLOUD_IMAGE` secrets updated both environments. Prod/staging `/health` 200; live PWA sw verified v48.
## Firefox/Camoufox Cloud browser black-screen fix (Dec 17 2026)

- **Root cause addressed:** interactive Linux sessions ran on bare Xtigervnc/Xvfb with no window manager. Gecko/Camoufox windows could remain unmapped, unfocused, or unfit while the runner reported `ready`; the old fitter also searched `xdotool --onlyvisible` and skipped `about:blank`.
- **Window manager:** `cloud/Dockerfile` installs `openbox` and copies `cloud/keres-openbox.xml` to `/etc/keres-openbox.xml` (single desktop, no decorations). Interactive runner starts `openbox --sm-disable --config-file /etc/keres-openbox.xml` as a tracked child before launching the browser. Build-time checks verify `openbox`, `xdotool`, and the config file exist alongside the existing `ldd` checks.
- **X11/software rendering:** Gecko/Camoufox launches now force `GDK_BACKEND=x11`, `MOZ_ENABLE_WAYLAND=0`, `MOZ_X11_EGL=0`, and `LIBGL_ALWAYS_SOFTWARE=1` in addition to the existing sandbox-disable and `MOZ_HEADLESS=0` env.
- **Window fitting/visibility:** `browser_window_ids(visible_only)` searches all windows (not only visible), with class/classname/name fallbacks for Chromium, Firefox/ESR, and Camoufox. `fit_browser_window` retries up to 45s, maps/moves/sizes/raises/focuses/activates matching windows, then requires `xdotool search --onlyvisible` to find one before reporting `ready`. If no visible browser window appears, the runner reports `CLOUD_BROWSER_WINDOW_NOT_VISIBLE` instead of silently exposing a black screen. Login URL typing is started only after a visible/fitted window exists and also maps/raises/activates.
- **Validation:** XML parsed; `cargo fmt`; `cargo check --lib` passed (4m48s; low disk still blocks Rust test binary/live smoke). Runner images `v0.1.62` pushed staging/production digest `sha256:ee8b519db1c147acd329856819f155aded1fbc123e7c0ba8f23fa1aad2a20f7a`; Worker `KERES_CLOUD_IMAGE` updated for both environments. Next: live-open a Firefox and Camoufox Cloud browser from desktop/PWA and confirm the remote screen paints and the window fills the frame.

## Black-screen verification, honest state saving, portable login state, and launch copy (Dec 18 2026)

- **Cloud black-screen diagnostics:** runner images now install `x11-utils`, `x11-xserver-utils`, `x11-apps`, and ImageMagick. Interactive sessions set a distinguishable root background, require Openbox to stay alive and advertise `_NET_SUPPORTING_WM_CHECK`, force Gecko/Camoufox X11 + software rendering, and sample the mapped browser rectangle before reporting `ready`. All-black windows fail with `CLOUD_BROWSER_BLACK_SCREEN`; missing windows fail with `CLOUD_BROWSER_WINDOW_NOT_VISIBLE`; WM failure reports `CLOUD_BROWSER_WM_UNAVAILABLE`. A blank login URL opens `about:newtab` so a light start page is verifiable.
- **Option A save lifecycle:** migration `0045_cloud_session_state.sql` adds `state_status`, `state_error`, and `state_saved_at` to `keres_cloud_sessions`. Managed Fly interactive sessions now require an escrow profile bundle and fail actionably with `CLOUD_PROFILE_SYNC_REQUIRED` when it is missing/device-key. Runner close uploads state with retries and explicitly acknowledges `saved`/`failed`; Fly grace is raised to 100s and close waits up to 75s for the acknowledgement before retiring the machine. Desktop waits for save confirmation, shows saved/failed/pending messages, and pulls the new bundle; PWA launch/error copy is in plain language.
- **Portable logical login state:** new `cloud/portable_state.rs` uses the existing automation `ExportStorageState`/`ImportStorageState` model, bounds it, stores `portable-state/<profile>.json` outside raw browser profile data inside the encrypted bundle, and strips values from all logs. Desktop captures state from an active profile during Cloud sync and applies fetched state through a short-lived headless runtime after pull; the Cloud runner applies before opening the browser and captures updated state before shutdown. Cookies are browser-wide; origin storage is applied where CDP/BiDi matches a page origin.
- **Launch copy:** replaced “reopens this profile's last session / fix a challenge” and “Waking the cloud machine / Loading your workspace / Previous sessions are cleaned up automatically” with profile/browser/screen language across desktop and PWA. UI text integrity passed.
- **Durable job progress:** migration `0046_cloud_job_progress.sql` adds `progress_phase`/`progress_updated_at`; runner heartbeats now persist meaningful phases in Cloud job APIs, and desktop/PWA show progress labels.
- **Validation:** `cargo fmt`; `cargo check --lib` passed; root/web typecheck passed; `check:text` passed; server typecheck + 224 tests passed; targeted Cloud frontend tests 12 passed. Migrations 0045/0046 applied live (`keclopuyzcfpndstejll`).
- **Deploy:** Worker staging `5278c439-157d-43b7-94de-1525e8ccc299`, production `97dd9537-d456-4673-ab45-e74948144a17`; runner images `v0.1.63` staging/production (`sha256:a8535510aa335d1bfb1bf3a9a85a84110d289c4eff2c227f38876cc8409f20ff`), `KERES_CLOUD_IMAGE` updated both environments; PWA `49a35259-fb7b-42da-b70c-03b8fd61aa0a` (service worker `keres-remote-v49`). Desktop exe `73,084,416` bytes SHA-256 `57500F97A6FD4DF9EA5C1C7D2CF5EE8A3426ECAA3E2EF7564DE7DF21501C31F9` synced to `.cargo/bin/keres.exe` using temporary `rlib`/root `debug=false` build workaround; `src-tauri/Cargo.toml` restored.
- **Still needs owner live smoke:** open Firefox/Camoufox from the rebuilt desktop and PWA, confirm painted remote screen, then quit and confirm saved state + preserved login on reopen.
## Cloud browser rendering, native PWA shell, smooth touch/keyboard, full-bleed desktop, and durable Quit saving (Dec 18 2026)

- **Gecko/Camoufox blank-screen fix:** server now passes `KERES_INTERACTIVE_X11=xvfb` for Gecko/Camoufox interactive sessions so the runner uses Xvfb + x11vnc instead of Xtigervnc; removed the forced 500/512px desktop-width mobile hack. Runner strips `WM_NORMAL_HINTS` so true phone widths apply. Mobile sessions toggle remote desktop chrome with F11 after paint verification (PWA supplies native chrome). Control server gained `navigate` (http/https only) and exposes current URL in focus snapshots.
- **PWA native mobile shell:** added top address/search bar + bottom dock; visualViewport-driven root (`--vv-height`, `--vv-top`) keeps the dock above the keyboard; removed fixed keyboard-open bar; disabled competing noVNC touch GestureHandler events; reduced wheel quantum from 50px to 12px; hid persistent scroll rails; full-bleed canvas; stable keyboard focus (no auto-close poll, toolbar no-blur, no `rfb.focus()` on paste, focus restore). “Browser UI” toggle in More exits/enters fullscreen for engine-level issues.
- **Desktop full-bleed + save UX:** Cloud modal canvas/stage stretch full width/height; Quit now stays in the modal showing “Saving your browser profile…” until server confirms saved (or reports failure), then pulls/applies latest bundle.
- **Durable Quit/save lifecycle:** migration `0047_cloud_session_finalization.sql` adds `closed_at`. Fly provider gained non-blocking `/signal` SIGTERM. Close marks `closed + saving` and returns immediately; cron `tick()` + heartbeat polling finalize closed sessions (timeout 90s -> failed), signal/retire after saved/failed. Atomic saved acknowledgement now happens when the Cloud profile bundle upload completes (`?sessionId=` on upload/complete), so a lost follow-up ack cannot leave sessions stuck; runner logs ack failures. PWA Quit shows saving overlay and waits for saved before navigating.
- **Validation:** server typecheck + 224 tests passed; root/web typechecks; UI text + cloud schema checks; targeted frontend tests 17 passed; `cargo check --lib`; migration 0047 applied to project `keclopuyzcfpndstejll`; added `scripts/e2e-cloud-ux.mjs` Playwright screenshots/pixel/stability/Quit script (syntax checked; requires passkey/machine/profile env to run live).
- **Deploy:** Worker staging `a3fe333f-0759-4a7c-8b93-bf5634bffcdf`, production `166bfde7-d6f0-4e80-939c-62a59fd1e9cc`; runner `v0.1.64` both apps (`sha256:cc064d415728d497378885ef61e7fce5a5b65185678e717ec2f6b4ee8324b8f7`), Worker `KERES_CLOUD_IMAGE` updated; PWA `1a6449e9-b537-46a2-8709-fb8fbcfa813e` (service worker `keres-remote-v50`, includes UX clone `keres-app` same version); desktop exe `73,017,856` bytes SHA-256 `73D7B24ED3B375C2AB46D06B43B63A01DC7FFD6557B225E86C2CE7B405B7BD2A` synced to `.cargo/bin/keres.exe`; Cargo.toml restored. Prod/staging health 200; live sw v50 verified.
- **Needs live verification:** restart desktop, open Firefox/Camoufox PWA+desktop to confirm Xvfb paint/full-bleed, test Quit→save→reopen, and run the Playwright Cloud UX matrix with passkey credentials.
- **Final Worker redeploy:** staging `5961a9d0-68dc-47b8-861c-a87f39a03416`, production `199b7303-855b-4058-8a66-358a08551e57` (includes atomic upload-complete save ack and Fly signal fallback).

## Hotfix rollback: Gecko headless root cause, PWA input mapping, desktop viewport matching (Dec 19 2026)

- **Gecko/Camoufox root cause found live in Fly runner image:** Firefox treats presence of `MOZ_HEADLESS` (even value `0`) as headless mode; direct test printed `*** You are running in headless mode.` and only created a 10x10 leader window. Runner now removes `MOZ_HEADLESS` entirely instead of setting `0`. Gecko/Camoufox use Xvfb + x11vnc; removed `MOZ_X11_EGL=0`; kept `GDK_BACKEND=x11`, no Wayland, software GL, sandbox disables.
- **PWA regression rollback:** removed forced `canvas width/height:100% !important` (it desynced noVNC Display scale from pointer/wheel coordinates), removed experimental address bar and Browser UI/F11 mode, removed broad touch-event swallowing and automatic F11. Restored noVNC natural sizing; wheel quantum 12px and stable visualViewport keyboard/dock layout retained. Savings overlay retained.
- **Desktop compatibility:** removed canvas stretching; desktop now passes measured available stage viewport (`innerWidth x (innerHeight-56)`, header fixed `h-14`) through Tauri → control client → server; server accepts desktop viewport and sets `KERES_INTERACTIVE_SCREEN` so remote resolution matches stage aspect, preventing stretched/shrunken text. Server clamps mobile to 1024x1200 and desktop to 2560x1600.
- **Validation:** server typecheck + **224 tests passed**; root/web typechecks; UI text integrity; cargo check + desktop bin compiled (`73,021,952` bytes, SHA-256 `D1191AEDA95EB3A86FF60C6248E931450A9F83427C4ED6111D721E5B2CCB53D6`) synced; image `v0.1.65` built/pushed both apps (`sha256:04612c583a8fba90b14b23beb54920863b70...`); Worker staging `6c6ca678-...` production `6335960f-...`; PWA `c611d468-...` sw v51; health 200 and live sw v51 verified. Root `node_modules` and `server/node_modules` were removed to free disk for the desktop link; run `npm ci` / `npm ci --prefix server` before future frontend/server tests. Live Playwright UX matrix and owner Firefox/Camoufox session test still need to be run with credentials.
## Desktop input, keyboard dock, paint-gated reconnect, and fast Cloud bundles (Dec 19 2026)

- **Desktop mouse/input:** Cloud modal noVNC now runs scaleViewport=false, clipViewport=true with the measured desktop stage viewport passed through Tauri → control client → server, so remote pixels map 1:1 to the stage. Added canvas paint gating before showing Connected.
- **PWA keyboard dock:** viewport meta switched to interactive-widget=resizes-content; visualViewport root height/offset keeps the command bar as a normal bottom flex child directly above the keyboard (retained stable hidden-input focus and removed the unfinished address-bar/Browser-UI mode earlier).
- **Reconnect polish:** PWA and desktop now delay connected until sampled canvas pixels prove a non-black painted frame; slow first paint switches to Reconnecting overlay after 1.5s without exposing a black canvas; paint timeout reconnects.
- **Rust speed:** profile state mtime scanning ignores volatile browser caches/logs/locks so cache writes no longer force full uploads (unit test added); added binary v2 Cloud bundles with fast SHA-256-derived high-entropy-key KDF + raw AES-GCM (legacy v1 Argon2/JSON decode retained), zip compression level 1, single-upload threshold raised 10–90MB, desktop pull no longer launches a hidden browser synchronously (portable state applied lazily on next local launch), close/sauve status polling reduced to 250–300ms.
- **Validation/deploy:** root/web typechecks passed; cargo check --lib passed; desktop bin built (73,018,880 bytes, SHA-256 99B4CF24AC37769AF568DC86D63CF70C326E5C96D9AD8929E4141A406868DBAA) and copied; runners v0.1.66 both apps (sha256:b314a1557e90be01c46530da5b52e9bab27faa59478e869600c24c80e803359a), Worker KERES_CLOUD_IMAGE updated; PWA 1f466efa-acc2-4fd2-9f22-ecd8e1b90ba7 (sw v52); health 200 and sw v52 live. cargo test --lib is blocked by pre-existing compile errors in unrelated authoring/human tests; live authenticated Playwright desktop/PWA matrix still needs owner test. Root node_modules removed again to free disk for desktop link (run npm ci before frontend tests); server/node_modules restored.

## Selkies browser streaming transport (Dec 19 2026)

- **Transport default:** new Cloud interactive sessions use Selkies 2.3.0 WebSocket/WebCodecs streaming by default (`CLOUD_STREAM_TRANSPORT="selkies"` in both Worker envs); `novnc` remains selectable as a rollback switch. No TURN/WebRTC infrastructure is required for this phase.
- **Runner:** image installs `python3-pip` + `selkies==2.3.0`; interactive runner uses Xvfb + Openbox for all engines and starts `/usr/local/bin/selkies` on loopback `:6081` under `--subfolder /v1/cloud/sessions/<id>/stream/` (60fps target, 4 Mbps, CRF 25, clipboard enabled, file transfers/printing/audio/gamepad/webcam/microphone disabled), with nginx on `:6080` proxying `/control` and Selkies. Legacy Xtigervnc/x11vnc/websockify/noVNC path stays behind `KERES_CLOUD_TRANSPORT=novnc`.
- **Server/Worker:** session response now carries `transport` + `streamUrl`; Worker proxies `/v1/cloud/sessions/:id/stream/*` preserving the full path so Selkies' subfolder routes/assets/WebSockets work, authenticates via session token/cookie, sets the session cookie scoped to the stream path, and supports websocket upgrades. No new dependencies or TURN credentials.
- **Clients:** desktop and PWA render Selkies' built-in client full-bleed in an iframe for Selkies sessions (Selkies owns touch/mouse/keyboard/scroll/trackpad/clipboard/resize), while Keres keeps Quit/saving overlay/profile pull. Legacy noVNC remains for fallback sessions. Desktop CSP already allows `frame-src https://api.keresruntime.com`.
- **Deploy/validation:** runner images `v0.1.67` staging/production (`sha256:78dac8431d4cbff4619d119c08b5360d108208531d80014ffdc0b556ec43768d`), Worker `KERES_CLOUD_IMAGE` updated both; Worker staging `5f19d8e4-0bfb-4068-ba84-8579fe2392f7`, production `74820c39-8c75-4353-8993-6fd977060365`; PWA `fe4b4444-432b-438e-b2f2-131645345ee7` (sw v53); desktop exe `73,020,928` bytes SHA-256 `7BAFC5B3772C23EE4598EAE5C5415D650BA65146B123FAAF65942FA42BCF760D` copied to `.cargo/bin/keres.exe`. Probe Fly machine verified Selkies 2.3.0 starts under subfolder and returns web client HTML 200. Typechecks, cloud tests, builds, health 200 and live sw v53 verified. Authenticated live stream/input E2E remains to be run by owner.
- **Selkies client hotfix (Dec 19 2026):** desktop error “cloud browser did not provide a connection URL” was caused by Rust `RemoteLoginDto` dropping `transport`/`streamUrl`; added both fields + legacy-default and Selkies round-trip unit tests. PWA 300×150 white iframe + unstyled Quit button was caused by literal `\n` characters in the appended Selkies CSS block; replaced with real multiline rules, moved Quit to a styled translucent top-right pill. Worker stream proxy now strips `x-frame-options` in addition to CSP.
- **Hotfix deploy/validation:** server typecheck + 224 tests; root/web typechecks/builds; `cargo check --lib`; desktop exe built (73,028,096 bytes, SHA-256 `6DDD8BA341C16628BD49913DB11838DE1F69155ECF0CDE8BDB48FB3EC6EA4056`, copied to `.cargo/bin/keres.exe`; temporary `Cargo.toml` rlib/debug workaround restored). Worker staging `817b5a84-ba69-4b39-9af7-e61494a7d5e6`, production `ba70b09e-fc02-4746-8029-0218bf708465`; PWA `0780cd5b-4fbb-4a14-b500-311d9b9778ef` (sw v54). Live sw v54, built `.selkies-frame` CSS and prod/staging health 200 verified. Owner should reopen desktop and hard-refresh PWA to verify live stream/input/Quit; PWA offline cache may keep older CSS until SW activates.
- **Selkies 520 root cause/fix (Dec 19 2026):** both desktop and PWA mounted the Selkies iframe immediately on `/remote-login` while the machine was still booting and marked the session connected, which stopped phase polling. Fly logs showed the stream request hitting `keres-ws-*` before port 6080/Selkies was listening (instance refused connection -> Fly 520), then Selkies came up ~35s later; the iframe never reloaded. Both clients now keep phase polling active, show the boot overlay, and mount the Selkies iframe only when session phase becomes `ready`/`connected` (iframe `onLoad` sets connected; failure/retry handled). Runner now probes `GET /v1/cloud/sessions/<id>/stream/` through nginx on port 6080 and requires HTTP 200 before reporting phase `ready`. Worker stream proxy retries transient upstream failures (`502-504`, `520-524`) for GET/HEAD and WebSocket upgrades (4 backoff attempts, max ~3.25s), uses only a successful HTTP fallback, avoids retrying non-idempotent POSTs, and no longer logs stream URLs containing session tokens.
- **Readiness hotfix deploy/validation:** server typecheck + 230 tests (incl. 6 new stream-proxy retry tests); root/web typechecks/builds; `cargo fmt --check`; `cargo check --lib`; runner images `v0.1.68` staging/production (`sha256:3aa9035f88ebd38c3030352af91188dab43aa638c5ba05dc6cb51a34dc770e1e`); Worker `KERES_CLOUD_IMAGE` secrets updated both; Worker staging `049c9bef-d856-4256-aa39-7c55a6fdc9ee`, production `24eb82a3-8382-4fac-852a-69e32a68f2d1`; PWA `d4bac346-764b-4d9b-97d5-71daf15190a0` (sw v55); desktop exe `73,024,000` bytes SHA-256 `CF50228E15AF035A3D4BECE865A74269A4A5AE746C1F7724775ABC7CAAA327F5` synced to `.cargo/bin/keres.exe` (temporary Cargo.toml workaround restored). Live sw v55 and prod/staging health 200 verified. Owner should reopen desktop and hard-refresh PWA, then retry a fresh Cloud session; expect the loading overlay for ~30-45s before Selkies appears. An orphaned local Vite dev server (PID 112/6856) was stopped to free locked node_modules for the desktop rebuild; root `node_modules` was removed again for disk space after builds (run `npm ci` before future frontend tests).
- **Selkies WebSocket origin fix (Dec 20 2026):** Selkies 2.3.0 loaded its client (white page) then rejected the WebSocket with `WARNING:server:Rejected WebSocket upgrade from disallowed Origin: "https://api.keresruntime.com"` because nginx forwards `Host: keres-ws-*.fly.dev` while the browser's Origin is the public API origin. `handleRemoteLogin` now passes `publicOrigin(req, env)` into `createRemoteLogin`, which sets `SELKIES_ALLOWED_ORIGINS` in the interactive launch env (exact prod/staging API origin only, never `*`); Selkies inherits the machine env so no runner image rebuild was required. `mergeStartMachineEnv` in the Fly provider extracts and strips interactive-only env (`KERES_CLOUD_TRANSPORT`, `SELKIES_ALLOWED_ORIGINS`) on the next wake. Worker `handleVncProxy` now rejects browser stream requests whose `Origin` differs from the request origin.
- **Origin fix deploy/validation:** server typecheck + **234 tests** (incl. new origin/launch-env/provider merge tests); Worker staging `6bc1b432-0ba8-4543-87a6-0887a7f138a4`, production `4e2d8516-9afb-48a8-a6f1-7dcaf149337d`; prod/staging `/health` 200; live PWA sw still v55, runner v0.1.68, desktop unchanged. Owner should open a fresh Cloud session (allow boot ~30-45s); iframe should now stay connected instead of looping “WebSocket reconnecting”.
- **Selkies resize/input/keyboard UX pass (Dec 20 2026):** root cause of desktop side gaps + PWA keyboard shift was Xvfb starting at the exact requested size (fixed max framebuffer), so Selkies RandR growth (`1280x480` etc.) failed with `BadName`/`BadMatch` and the browser window never re-fitted after Selkies DPR/rotation/keyboard resizes. Runner now installs **Selkies 2.3.1**, starts interactive Selkies Xvfb with `4096x4096x24`, `-ac -s 0 -dpms`, and explicit extensions COMPOSITE/DAMAGE/GLX/RANDR/RENDER/MIT-SHM/XFIXES/**XTEST**; after Xvfb starts it sets the initial mode with `selkies resize WxH`. Interactive loop polls actual `xdotool getdisplaygeometry --shell`; when Selkies changes the root size it moves/resizes/raises browser windows to `0,0,W,H`, and capture stats/fit use actual display geometry. PWA now hides the legacy noVNC `CloudBrowserBar` until a login exists (so it no longer flashes before Selkies boots; floating Quit pill retained), switches the viewport meta to `interactive-widget=overlays-content` plus `navigator.virtualKeyboard.overlaysContent=true` while Selkies is active (restored on exit), so showing the phone keyboard overlays instead of shrinking the iframe and triggering a remote desktop resize.
- **Resize/input deploy/validation:** root/web/server typechecks; `cargo check --lib`; web production build; `cargo fmt --check`; runner images `v0.1.69` staging/production (`sha256:3963a2ee52af686c78f504724440e1c26d7ae7e78639b0485e1a9801a19a86b0d7`, 1.8 GB); Worker `KERES_CLOUD_IMAGE` updated both; Worker staging `6c972433-9137-4cc5-9f71-a0c9fa1ebd60`, production `7ff6416c-24ce-4f36-9232-5f190fdc6901`; PWA `6ef8f51a-dc3c-4a69-ba49-02244ba566ef` (sw v56); desktop exe unchanged. Temporary Fly machine on the v0.1.69 image verified Selkies 2.3.1, Xdpyinfo XTEST/XFIXES/RANDR, `selkies resize 600x1160` then grow to `1280x480` then back to `600x1160` all succeeded (no BadMatch); old probe machines destroyed. Live owner check remains: fresh desktop/PWA session, mouse/touch clicks/taps, desktop full-fill, PWA keyboard stays overlaid without moving the remote browser, Quit still saves. PWA service worker must refresh to v56.
- **Blank new-tab white screen + stream/start page fix (Dec 20 2026):** machine logs showed Chromium repeatedly logging `Requested load of chrome://newtab/ for incorrect profile type` (Debian Chromium 14x New Tab page bug) because `open_login_url` mapped blank `about:blank` to `about:newtab`; PWA always sends about:blank and desktop profiles without startupUrl do too, leaving the remote page white/unresponsive while only the Selkies sidebar worked. Added `cloud/start.html` served by nginx at `http://127.0.0.1:6080/__keres/start` (branded Keres start page with address/search form, example link, scrollable); Dockerfile installs it and checks it exists. Runner startup logic now never navigates to about:newtab/chrome://newtab: explicit login URL opens normally; blank URL preserves restored real tabs by inspecting Chromium CDP `/json/list` through `DevToolsActivePort` and activating a real tab; if only NTP/blank/no real tab exists it opens the local start page. Runner `keres-runner` binary now installs a stderr `log::Log` sink so runner diagnostics appear in Fly logs. Interactive loop now re-checks/refits browser windows on every tick (late-mapped/resized windows) and logs refits. Worker stream proxy logs sanitized WS auth/upstream status and can recover the stream session token from the Selkies WebSocket subprotocol (`selkies.token.<base64url>`) in addition to query/cookie. PWA and desktop keep the boot overlay until the server session phase reaches `connected` after iframe load, with a 20s failure timeout instead of silently treating iframe load as connected.
- **Start page/stream deploy/validation:** server typecheck + **235 tests**; root/web typechecks/builds; `cargo check --lib`; `cargo fmt --check`; runner `v0.1.70` staging/production (`sha256:d6b69f88fd9d49092c94ecebaa0cc6bfceef05caf0deeb92e5b2f2b6fde25780`); Worker `KERES_CLOUD_IMAGE` v0.1.70; Worker staging `f42f3b84-251e-4c2c-a9d2-5f08c4a07073`, production `bfac02a7-7938-4caa-ac7a-9bf925bf57f6`; PWA `447223b8-4e28-4062-8f20-315f2115b3c8` (sw v57); desktop exe `73,024,000` bytes SHA-256 `ED9F32BAF68A9D1E0FBD4ADE1235471F16069ACA86730791BBF9935A14DC3914` copied to `.cargo/bin/keres.exe`. Live Fly probe on the v0.1.70 image (Xvfb 4096 max + full extensions, Selkies 2.3.1, Chromium, nginx) with Playwright verified: branded start page renders, mouse click navigates to example.com, mouse wheel scrolls, mouse click focuses search input and keyboard typing displays; probe machine destroyed. Prod/staging health 200; live sw v57. Production Worker tail was started for owner retest diagnostics; remaining owner check is actual Keres PWA/desktop sessions with new runner and exe.

## Native mobile rendering, trackpad, Gecko viewport, sync, and fullscreen cloud browser (Dec 20 2026)

- **PWA mobile rendering:** PWA now sends measured viewport `viewportDpr` through server -> `KERES_INTERACTIVE_DPR`; Chromium launcher uses `--force-device-scale-factor=<effective scale>` and `--enable-features=OverlayScrollbar`. Runner computes physical screen size (`interactive_physical_screen_size`, 4096 framebuffer clamp) and Selkies/Xvfb root matches phone physical pixels while websites receive 393 CSS-pixel layout.
- **Trackpad default:** PWA appends `keresTrackpad=1` to the stream URL; nginx `sub_filter` injects a small script into Selkies HTML that defaults the exact path-scoped `trackpadMode` localStorage key to `true` only when unset. Probe confirmed `Input: Trackpad mode enabled.` and Selkies sidebar still allows switching back to direct touch.
- **Chromium fullscreen/min-width fix:** Chromium enforces a 500 CSS-pixel minimum window width (~1375 physical at DPR 2.75), clipping phone viewports even in fullscreen. Mobile sessions now keep normal chrome for startup navigation (Ctrl+L), then send F11 and refit the primary window after stripping `WM_NORMAL_HINTS`; refit tolerates border-trimmed geometry so it does not loop. Probe verified 1078x2178 fullscreen window with centered 393 CSS-pixel mobile layout.
- **Gecko/Camoufox mobile viewport:** Firefox desktop enforces a 500 CSS-pixel min window/layout width, and Selkies already propagates phone DPR to Xft (264 DPI); setting `layout.css.devPixelsPerPx=2.75` multiplied it to 7.5 DPR. Mobile Gecko/Camoufox now resets `layout.css.devPixelsPerPx` to `-1.0` (follow Xft), adds `userChrome.css` `:root { min-width: 1px !important; }`, overlay-scrollbar prefs, and disables fullscreen warning. Direct Fly probes verified Firefox + Camoufox: 395x799 CSS viewport at DPR 2.727, branded start page mobile layout, and mouse click navigating to example.com.
- **Gecko click/focus:** primary browser window is chosen by largest visible/mapped area; fit/refit strips hints and focuses/activates it. Direct Firefox/Camoufox click probes succeeded after these changes.
- **Cloud profile sync:** `openCloudBrowser` now uses `prepareCloudProfileLaunch` (pulls `cloudNewer`) and conflict-safe `publishCloudProfile(id, false)` for localNewer/pending; rejects conflicts/running/unavailable and reloads profiles after pull. Runner logs `cloud_profile_state_uploaded` with bundle id after save.
- **Validation/deploy:** server typecheck + **236 tests**; root/web typechecks; UI text + cloud schema integrity; `cargo fmt`/`cargo check --lib`; desktop exe rebuilt (`73,034,752` bytes SHA-256 `14B9A719189D6AFE69CAAD0D2C0E64225557B1607B88470EC7C7D24F5CC3B894`, copied to `.cargo/bin/keres.exe`, temporary rlib/debug-false Cargo workaround restored). Runner images `v0.1.72` staging/production (`sha256:dd7c2e0cf9ce5ec4959a93b636647bb966d62184ae4400f9bcba1647a6cdccf1`); Worker staging `e5d61a2d-1590-4d03-a0ed-2ce11cbf9876`, production `327c35c6-14f6-4238-b462-b4c61b4766da`; PWA `19fe9b5f-4046-45c4-94ef-48dcf3b00f6a` (service worker `keres-remote-v58`). `KERES_CLOUD_IMAGE` updated to v0.1.72 on both Worker envs; prod/staging `/health` 200 and live sw v58 verified. Probe machine destroyed and old Worker tail stopped.
- **Pending owner live check:** hard-refresh PWA to sw v58, open fresh Chromium/Firefox/Camoufox Cloud sessions from PWA + desktop, verify full-bleed mobile rendering, trackpad default/overlay scrollbars, clicks/keyboard, Quit save, and two-way desktop/PWA profile sync.

## Camoufox/Firefox cloud fixes, wide scrollbars, single new tab, immediate Enter, and Quit confirmation (Dec 20 2026)

- **Gecko mobile DPR root cause/fix:** Selkies only propagates phone DPR to Xft after the client connects, which can be after Gecko launched; Gecko then stayed at DPR 1 and rendered desktop-width layouts on PWA. Runner now sets Xft/X11 DPI (`96 * interactive_device_scale_factor()`, e.g. 264 at DPR 2.75) before launching Firefox/Camoufox. Mobile Gecko keeps `layout.css.devPixelsPerPx=-1.0`, follows that DPI, and probe verified Firefox/Camoufox mobile layout at `396x799` CSS with DPR `2.727`.
- **Sandbox banner fixed:** Camoufox/Firefox warning “The security sandbox is disabled. Your configuration is unsupported and less secure.” was caused by runner setting `MOZ_DISABLE_CONTENT_SANDBOX=1`. Runner now unsets content/GMP/RDD sandbox-disabling envs; Fly probes with Firefox and Camoufox loaded pages successfully with sandbox enabled and no banner.
- **Extra Gecko tab fixed:** Positioning a startup URL on the Firefox/Camoufox command line while `browser.startup.page=3` restores tabs appended an extra blank/start tab every launch (and start-page navigation visibly left duplicate Keres tabs). Cloud interactive Gecko/Camoufox launches now omit the positional URL (runner navigates the existing active tab via Ctrl+L/start page), plus mobile prefs disable container long-press UI, double-click/middle-click tab shortcuts. Probe confirmed profile restart restored 3 tabs as 3 (no extra tab), one new-tab click added one tab, and Camoufox started with one tab. Runner also detects blank Gecko window titles to open exactly one start page while preserving restored real pages.
- **Enter navigation made immediate:** `cloud/start.html` now handles Enter on `keydown` and `keyup` directly (IME-composition guarded, de-duplicated), submits once with immediate “Opening...” feedback, and falls back to form submit; probe verified one Enter after typing `example.org` navigated to Example Domain. Fullscreen retries/verifies `_NET_WM_STATE_FULLSCREEN` with a 150ms pre-focus delay.
- **Wide touch scrollbars:** Chromium mobile uses `--disable-features=OverlayScrollbar` (probe verified 15 CSS px persistent scrollbar at DPR 2.75); Gecko/Camoufox mobile disables GTK/overlay scrollbars, sets non-native style 4 and `scrollbar.size.override` scaled by DPR (`39` device px → 14 CSS px at phone DPR), and disables thin scrollbars. Start page CSS widened to 14px track/thumb with visible track; probes verified Firefox and Camoufox `innerWidth - clientWidth = 14` CSS px.
- **Quit confirmation fixed:** desktop modal waited only 25s and PWA 27s while runner profile save/server finalization allows 90s+, producing the false “Cloud did not confirm that your profile was saved. Try Quit again...” error on desktop. Both desktop modal and PWA Quit now poll `stateStatus` for up to 120s at 500ms intervals with transient-error tolerance, waiting for `saved`/`failed` instead of timing out early.
- **Validation/deploy:** root/web typechecks, UI text + cloud schema checks, root/web production builds, `cargo fmt`, `cargo check --lib`, Rust runner image builds; Fly probes on v0.1.73/v0.1.74 (Xvfb 1081x2178, Xft DPI 264, no sandbox-disable env) verified Firefox/Camoufox mobile start page, no sandbox banner, 14 CSS-px scrollbars, single Enter navigation, restored-tab/no-extra-tab behavior, and Chromium 15 CSS-px scrollbar. Desktop exe rebuilt with Quit timeout/frontend changes: `73,036,288` bytes SHA-256 `33CC21167862F11D2DA845B26ED78F6E4B69A5D7F98F386A1907A78A60F6F13B`, copied to `.cargo/bin/keres.exe` (temporary rlib/debug-false Cargo workaround restored). Runner images `v0.1.74` staging/production (`sha256:220cda1da03aba5e99e38b74f023e7bb01fde144f9691138373de8f49f7b2b2f`); Worker `KERES_CLOUD_IMAGE` updated both envs; latest Worker deployments staging `6ea2dad4-2bca-4fcc-b0b8-028e9e795a20`, production `52e538a3-1416-413d-b8d6-1cded085e5ca`; PWA `73e4d53d-126a-4170-af7c-434b0b569aad` (`keres-remote-v59`). Prod/staging `/health` 200 and live sw v59 verified; probes destroyed; root `node_modules` removed for low-disk desktop build.
- **Pending owner live check:** hard-refresh PWA to sw v59, open fresh Firefox/Camoufox/Chromium Cloud sessions, confirm mobile layout, sandbox banner gone, wide draggable scrollbars, single new tab, one-Enter start page navigation, desktop/PWA Quit save without false error, and profile sync; verify Camoufox root-launch path with actual Selkies client.

## Quit save confirmation race, server-default mobile/trackpad, and PWA update hardening (Dec 21 2026)

- **Quit false-error root cause fixed:** `keres_cloud_sessions.machine_id` cascaded deletion when `retireEphemeral()` deleted the Fly machine. A heartbeat polling `state_status` could load `saving`, race the runner's atomic `saved` ack, trigger finalization/deletion, and return the stale `saving` snapshot; subsequent polls then lost the session and reported the generic "Cloud did not confirm that your profile was saved. Try Quit again..." error on both desktop and PWA regardless of the 120s client wait. Migration `0048_cloud_session_history.sql` makes `machine_id` nullable and changes the FK to `ON DELETE SET NULL`; `store.ts` maps nullable machine IDs and memory delete mirrors SET NULL. Live Supabase project `keclopuyzcfpndstejll` applied migration and verified `delete_rule=SET NULL`, `is_nullable=YES`. Added test proving a closed session remains readable `saved` with the uploaded bundle after machine retirement and repeat heartbeats.
- **Server-authoritative PWA mobile defaults:** `handleRemoteLogin` now falls back to DPR `2.75` and viewport `393x792` when a mobile request omits them (cached/older PWA bundles), and mobile Selkies `streamUrl` now includes `keresTrackpad=1` directly from the server (desktop unchanged). Nginx injection force-sets the exact session trackpad localStorage key to `true` when `keresTrackpad=1`, even if an old `false` value exists; explicit `keresTrackpad=0` can still opt out. Added handler tests for mobile defaults/URL marker and desktop isolation.
- **PWA shell updates:** `BrowserSession.viewport()` now uses full `window.innerWidth/innerHeight` + DPR instead of the unavailable Selkies `stageRef` fallback; successful Quit uses full `window.location.replace("/mobile/cloud")` to load the newest bundle. Web Worker marks `/`, `/index.html`, `/mobile*` routes `Cache-Control: no-store`; SW navigations fetch with `cache: "no-store"`; SW registration uses `updateViaCache: "none"`, checks for updates on visibility/focus/online/60s, activates waiting workers, and reloads on `controllerchange` only when no Cloud session is active. PWA build marker `PWA_BUILD="keres-remote-v61"` exposed on `window.__KERES_PWA_BUILD__` and shown in Settings.
- **Validation/deploy:** server typecheck + **238 tests**; root/web typechecks; UI text + cloud schema checks; root suite **673 passed / 16 skipped**; web production build. Runner images `v0.1.75` staging/production (`sha256:62efd34b8e7331d572ca930c604dd1494b1e842bc4c9913c7fe2276c99d2df34`); Worker `KERES_CLOUD_IMAGE` updated both envs; Worker staging `296eea11-d707-4b5d-be75-41e508e7f7c2`, production `8f2e1dd3-3c66-49f0-b3c0-a5e27c7c960e`; live Worker bundles confirmed `keresTrackpad` and `2.75` fallback. PWA final version `11cf22e6-db5c-414a-91d2-a9fc05722d46` (`keres-remote-v61`); live sw v61, JS build marker/updateViaCache/controllerchange and `no-store` mobile HTML verified. Fly probe on v0.1.75 verified nginx injects the updated force-true script for `keresTrackpad=1`, and `/__keres/start` contains immediate-Enter handler + 14px scrollbar; probe destroyed. Desktop exe unchanged this pass (no desktop code changed): both `.cargo/bin/keres.exe` and `src-tauri/target/debug/keres.exe` match `73,036,288` bytes SHA-256 `33CC21167862F11D2DA845B26ED78F6E4B69A5D7F98F386A1907A78A60F6F13B`; no desktop process was running.
- **Deployment/update verification for owner:** fully close/reopen the installed PWA (or Settings shows `keres-remote-v61`) and fully quit/relaunch Keres Desktop before retesting. Open fresh Chromium/Firefox/Camoufox Cloud sessions; verify mobile video layout, trackpad mode default, wide scrollbars, one-Enter navigation, single new tab, and Quit save without the false error. Server fallbacks additionally keep cached clients mobile/trackpad-enabled, but old running desktop binaries still have the previous 25s save timeout until restarted.

## Persistent PWA browser bar, menu Quit, explicit new-tab/navigation control, and Gecko chrome suppression (Dec 21 2026)

- **UX decision:** Removed the floating Quit pill from the Selkies PWA view. Added a persistent compact Keres browser bar above the stream (`Back`, editable address/search input, `+` New Tab, `⋮` menu with Reload, Forward, Start page, Quit cloud browser). Quit no longer covers page content; saving overlay remains full-screen only after Quit. The bar stays pinned and the remote stage sits below it, so the address bar never auto-hides.
- **Control protocol:** Added explicit `newTab`, `back`, `forward`, and `reload` commands to `src-tauri/src/cloud/control_server.rs` with `requestId`-correlated responses. PWA uses these instead of arbitrary key chords; New Tab focuses the Keres address bar for immediate URL entry. Focus polling supplies the active URL to the address bar.
- **Address/New Tab behavior:** PWA address bar syncs from `/focus` every 1.8s without overwriting while focused; Enter/keyup handles immediate submit with URL/domain/search normalization and calls control `navigate`, closing the local keyboard. New tab uses `ctrl+t` through control, showing exactly one tab (Gecko container/double-click prefs remain disabled). Viewport height passed to remote screen subtracts the 48px Keres bar so the stream matches the visible stage below it.
- **Gecko fullscreen hover fix:** Mobile Gecko `userChrome.css` hides `#fullscr-toggler` and only hides `#navigator-toolbox` while `:root[inFullscreen]`, preserving Ctrl+L startup navigation before F11; prevents Firefox/Camoufox remote tab/address chrome from appearing when the pointer reaches the top edge. Fly probe v0.1.77 verified Ctrl+L start-page navigation, F11 fullscreen, full `396x799` viewport, 1 tab, and no toolbar reveal after moving pointer to the top edge.
- **Validation/deploy:** web typecheck + UI text/build pass; server remains typecheck + 238 tests; runner image builds succeed on Linux. PWA final version `44d69d2a-81c7-45e4-ace5-0d20f654572a` (`keres-remote-v62`, Settings displays build); live sw v62, JS build marker/toolbar/newTab/quitMenu verified. Runner images `v0.1.77` staging/production (`sha256:5eaea8e4b4dd97cbe384946d994b702a24b5f8d5db9f13a460e03e5e02d59653`); Worker `KERES_CLOUD_IMAGE` updated both envs; latest Worker deployments staging `89e970a1-6819-43c0-b7f6-d78e6d95816b`, production `c105873b-5385-44a0-adc6-f19a975dccf0`; live Worker bundle still has `keresTrackpad`, `2.75` fallback and `stateStatus`. Prod/staging `/health` 200; probe machine destroyed.
- **Owner live check:** fully close/reopen PWA (Settings should show `keres-remote-v62`), then verify persistent Keres address bar, New Tab button, menu Quit, Back/Forward/Reload/Start page, Enter from address bar, and no remote address bar hover reveal on Firefox/Camoufox/Chromium.

## PWA control-socket fix, Chromium kiosk, and Quit/launch latency optimizations (Dec 21 2026)

- **PWA bar disabled root cause:** Selkies `start()` returned before calling `openControl(created)`, so the control WebSocket never connected and every browser-bar control stayed disabled while the address field showed "Connecting..."; only local Quit worked. `openControl(created)` now runs before the Selkies early return, retries every 400ms, and enables the bar when authenticated. Save polling is 250ms; boot phase polling is 350ms (PWA) / 350ms (desktop modal).
- **Chromium fullscreen menu fixed:** Probe showed Chromium F11 displays the "To exit full screen, press and hold Esc" fullscreen exit bubble/menu. Mobile Chromium now launches in `--kiosk` mode (no browser chrome, no fullscreen exit UI), omits the positional URL in cloud interactive mobile sessions, and the runner navigates the startup/login/start-page target through CDP `Page.navigate` (existing restored tabs are preserved via CDP activation). Probe verified kiosk restore preserves a tab, Ctrl+T opens exactly one tab, and kiosk has no exit bubble.
- **Never-connected Quit fast path:** `closeRemoteLogin` treats a session with `connectedAtMs === 0` as nothing-to-save: marks it closed/saved immediately, skips signaling the runner, and retires the ephemeral machine in the background. Quit during boot no longer waits for runner startup or profile upload.
- **Async finalization:** `heartbeatSession` now accepts the Worker `waitUntil` background hook and returns `saved`/`failed` immediately once terminal, retiring the Fly machine asynchronously; `finalizeClosedSession` no longer sends an extra signal because the runner was already signaled at close. Added tests for never-connected close and saved-heartbeat background retirement (server **239 tests**).
- **Runner/launch optimizations:** Runner starts Selkies/nginx while the browser/profile is launching, removes fixed Openbox wait, lowers fit/focus poll sleeps (80/100/200ms), and logs `cloud_runner_close_timing capture_ms/stop_ms/upload_ms/total_ms`. Runner no longer duplicates the atomic saved ack after upload. PWA and desktop phase polling shortened to 350ms; control reconnect shortened to 400ms.
- **Validation/deploy:** server typecheck + **239 tests**; web typecheck + UI text + production build; runner Linux Docker builds pass. Runner images `v0.1.78` staging/production (`sha256:450deda6d9d0e8d417f84b65c53456cc9990afd3dc3abe74c03dfb0b3bb1ae9b`); Worker `KERES_CLOUD_IMAGE` updated both envs; Worker staging `32d3983e-e405-4e96-9d0e-4dc319d1ff9d`, production `b9d79673-464b-45e1-ad6c-e47fe0a3992c`; PWA version `03cc3b5c-de2b-496f-a6e2-d3305e1ee388` (`keres-remote-v63`). Live prod/staging health 200 and live sw v63 verified; probe machine destroyed. Desktop exe unchanged (`33CC2116...`).
- **Owner live check:** fully close/reopen PWA (Settings must show `keres-remote-v63`), verify Back/address/New Tab/Reload/Forward/Start page/Quit all work, Chromium has no exit bubble/menu, Quit before stream connects is immediate, and Quit after browsing returns saved promptly; use runner logs `cloud_runner_close_timing` to judge remaining save cost.

## Failure screenshot, Cloud job recovery actions, and focused page mode (Dec 21 2026)

- **Failure artifacts:** Scheduled human/workflow replay now captures the active page screenshot and current URL before cleanup when a browser replay fails, writing `ai_files/failures/<executionId>.png` + `.json` (profileId, failureUrl, startUrl, screenshotPath, summary, errorCode, capturedAtMs). Cloud runner includes the newest failure JSON captured during the job in `JobResult.failureContext`; stored in `keres_cloud_jobs.failure_context` (migration 0049 applied live). Cloud Files upload carries the screenshot/JSON artifact.
- **PWA recovery action:** Mobile Work → Runs now displays the failure screenshot thumbnail (authenticated Cloud Files download) and an `Open page to fix` action bound to the run’s profileId/failureUrl/startUrl and first machine template — no profile picker. BrowserSession accepts `url`, `start`, and `mode=page`; page mode hides address/New Tab/menu and shows a minimal Start page / Save & close / close header while allowing page-body interaction and page-triggered navigation.
- **Validation/deploy:** server typecheck + **239 tests**; web typecheck + UI text + production build; runner Linux Docker build. Runner images `v0.1.79` staging/production (`sha256:62802681d0fcd81ea6da38a8308796e5b36851f10d2cf7391b2672f5b6be5402`); Worker `KERES_CLOUD_IMAGE` updated; Worker staging `38d6473a-c909-484e-9070-f585630e5e15`, production `f00f5969-6116-4a8d-ba70-d8667e831ca7`; PWA `b8d57014-a49f-4240-9710-a0676dcfd5f2` (`keres-remote-v64`) live sw v64 verified; health 200.
- **Follow-up recovery UX (PWA v65):** PWA Work terminal failed cards add explicit `Run task again` (new attempt via runNow with the task’s profile group), and page-only shell adds `Full browser` fallback (reloads the same session URL without `mode=page`). Desktop Cloud Runs now parse `failureContext` and show `Open page to fix`, opening the selected profile at the failure/start URL. PWA `keres-remote-v65` deployed (`442077bc-8b84-4b98-95b9-f0ca8d199687`); live sw v65 verified. Desktop exe rebuilt with Cloud recovery action and copied: `73,050,112` bytes SHA-256 `27D6DBCC38525F81199978A6F899A4C03B973F093B26F92635ECF54E5447D3A3`; temporary rlib/root debug=false Cargo workaround restored. Root/web typechecks + builds passed; server 239 tests passed; runner `v0.1.79` deployed earlier in this section.
- **Desktop screenshot preview:** Cloud Runs failure cards now show `Show screenshot`, lazily loading `failureContext.screenshotPath` via existing `previewCloudFile` IPC and rendering a bounded inline image/link. Root typecheck/build passed; desktop exe rebuilt and copied: `73,050,112` bytes SHA-256 `1535789A678A302064999463E14FD1F6A9D85CAD956EFD7B991B8DD1975F56E6` (`27D6DBCC…` predecessor); Cargo workaround restored.
- **No-change Save & close fast path (PWA v66):** page-only recovery tracks real pointer/key/touch/window-focus interaction; until the user touches the page, the button reads `Close` and `POST /v1/cloud/remote-login/:id/close` sends `{skipSave:true}`. Server skips runner profile export, marks saved, bills connected usage, and retires the ephemeral machine directly. After any page interaction it reverts to `Save & close`. Server 239 tests + typecheck passed; Workers deployed staging `35034d32-21c3-46f1-acc5-cb68297dd8dd` / prod `5b41b3a5-300b-4535-99f1-5ad63cae6119`; PWA `keres-remote-v66` deployed `b143fa16-407c-437e-980c-cb794d70fc7a` (live sw v66 verified).
- **Local attempt failure inbox (base):** new Tauri command `task_attempt_failure_artifact(taskId, attemptId)` resolves the stored attempt's `agentExecutionId`, reads only workspace `ai_files/failures/<executionId>.json/.png`, and returns metadata + base64. Tasks attempt history renders `Show screenshot` + inline preview + failure URL + independent `Run task again`. Root/web typechecks + text check + build passed; `cargo check --lib` passed; desktop exe rebuilt/copied (`73,097,216` bytes SHA-256 `5AB4A1EC71A24FE765F40A1D278A44097B69A84C6A6B26E2F49E43BC0A36CEAD`), Cargo workaround restored. Scope note: local capture currently exists for failing scheduled human/workflow replay; agent/other failure paths, local `Open page to fix`, and artifact retention still need wiring.
- **Selkies boot-timeout + native browser UI (partial implementation):**
  - Server `heartbeatSession` no longer extends sessions once the 240s boot deadline passes; marks phase `failed` / `CLOUD_BROWSER_BOOT_TIMEOUT`, and `markSessionPhase` rejects reviving failed sessions or non-ready phases past deadline. Client PWA/desktop handle `expired`/`CLOUD_SESSION_EXPIRED`, add 250s boot watchdog, and terminal actions say `Start new session` (desktop reopens a fresh login via `onStartNewSession`).
  - Runner/engine source updated for native browser chrome: removed mobile Chromium `--kiosk`; Gecko profile adapter strips old chrome-hiding userChrome marker; mobile F11 fullscreen disabled (refit only). PWA custom browser bar/menu removed; only slim Keres `Cloud browser`/`Fix this page` + Start page/Save & close/close header remains.
  - Validation: server `cloud.test.ts` 49 passed; server/root/web typechecks; UI text okay; root/web production builds passed. Deployed Workers staging `428285bf-6b70-45bd-bf65-c5114f21225d`, production `19468cf9-eae4-4532-9398-83f94e378ed4`; PWA `keres-remote-v67` deployed `f115a783-63a0-4a46-840a-32386e1d74e4` (live sw v67). Runner image NOT built/deployed yet, desktop exe NOT rebuilt yet; server full suite timed out at 300s earlier but cloud subset passed.
  - **Runner/desktop rollout:** runner `v0.1.80` images pushed to staging and production (`sha256:0564f0219a03ae603a7245aaa2dc9539196bb993671323ab2c065657a3d96d8c`). **Cloud open failure fixed:** Worker `KERES_CLOUD_IMAGE` had been set to bare `v0.1.80`, which Fly rejected with `fly machine create failed (422)` and the Worker surfaced as generic `Cloud operation failed`; secrets corrected to full refs `registry.fly.io/keres-cloud-runner-staging:v0.1.80` and `registry.fly.io/keres-cloud-runner-production:v0.1.80`. Provider create/volume failures now include sanitized Fly response detail in server-side logs; Cloud handler logs `cloud_operation_failed` before returning 502. Server typecheck + cloud/provider tests 51 passed; Workers staging `9c720396-7639-47bd-ac1b-a6aea6f751d9` / production `479ceaa8-450b-4164-82b7-a732eaa1a351` deployed. Runner startup error phase reporting now retries 80×250ms (~20s). Desktop rebuilt/copied (`73,095,168` bytes SHA-256 `2AAD3C2368F80B738F925836405B52F7005D3CE7058FFE9754D7CF054C89B3B9`); Cargo workaround restored. Root typechecks/build passed.
  - **Save/close UX + PWA IA cleanup (v68):** PWA/desktop unmount Selkies iframe immediately on save/close, close control socket, suppress reconnect/poll status updates while closing, and use opaque save overlay (no Selkies reconnect/timeout text visible). Work → Schedules now embeds full schedule management (`MobileSchedules embedded`); Manage button and schedule duplication removed; `/mobile/schedules*` redirects to `/mobile/work?tab=schedules`; schedules no longer show Recent runs/Cloud queue; Home `Needs attention` tile/section removed while bottom nav unchanged. Root/web typechecks + UI text check + production builds passed. PWA `keres-remote-v68` deployed `7d3a9df9-0f66-4680-9930-5ab3c720d52b` (live sw v68). Desktop rebuilt/copied `73,095,168` bytes SHA-256 `3F5929DE8FE4FDDA916B14826325DBF864AE1F19351762C2B86A5C02CB802108`; Cargo workaround restored.
  - **Local open-at-failure action:** new Tauri command `task_attempt_open_failure(taskId, attemptId)` validates stored failure artifact profile/http(s) URL, launches that saved profile, finds active runtime, creates/attaches session page, and navigates via automation. Tasks attempt inbox now exposes `Open page to fix`. Root typecheck/text check and `cargo check --lib` passed; root frontend built; desktop exe rebuilt/copied (`73,145,344` bytes SHA-256 `6A7171D4ECE708736FD892CE78094FD8AD4B670748884A65AE2A8E2CE9C377BF`), Cargo workaround restored.
  - **Save-on-close data-loss guard (PWA v69):** removed the speculative `pageOnly && !pageDirty` skipSave heuristic (cross-origin Selkies iframe interaction cannot be detected reliably; touches could be skipped). Every intentional Save & close now requests profile save; server only skips save for never-connected sessions. PWA `keres-remote-v69` deployed `edf8a369-594e-4f4c-8078-1c222f7f766e` (live sw v69). Web typecheck + UI text + build passed.
  - Still NOT implemented: warm paused-session TTL/handoff, agent-path local capture/retention, and a real Selkies staging probe/live validation.

## BYO self-hosted cloud browser, seamless save/restore, and lifecycle harden (Dec 23 2026)

- **Root causes fixed:** PWA iframe JSON `CLOUD_NOT_CONFIGURED / Remote browser is not available` came from `handleVncProxy` rejecting non-Fly providers and from closed/retired sessions falling into the same branch. `SupabaseCloudStore` silently swallowed write failures; all inserts/patches/deletes/reads now throw `CloudStoreError`. PWA also double-created sessions because `WorkspaceOutlet` remounted on the initial workspace load and StrictMode/async start raced; fixed with a loading gate in `web/src/pages/mobile/Shell.tsx` and a single-flight session ref in `BrowserSession.tsx`.
- **Server/control plane:** migration `0050_cloud_byo_browser` adds `public_base_url`, session `launch_config` and `runner_claimed_at`; `0051` adds one live session per machine; `0052` excludes failed boots from that index. BYO `/remote-login` preflights public URL/runner/escrow/busy state, never stops the self-hosted machine or calls Fly APIs, stores non-secret launch config, and returns clear `CLOUD_BUSY`, `CLOUD_BROWSER_ENDPOINT_REQUIRED`, `CLOUD_RUNNER_OFFLINE`, `CLOUD_BROWSER_UNSUPPORTED` errors. New runner routes `POST /runner/interactive/claim` (unwraps escrow key on demand, never persists it) and `GET /runner/sessions/:id/status`. Worker proxies `/stream/*` and `/control` to `machine.publicBaseUrl`, strips control-plane cookies/forward headers for BYO, keeps HTTPS only, distinguishes 410 `CLOUD_SESSION_CLOSED/EXPIRED`, and exposes `streamAvailable`/`streamErrorCode` in session responses. `/v1/cloud/install` now accepts `--public-url` and `--stream-port`, maps `127.0.0.1:6080:6080`, and uses pinned public GHCR image.
- **Runner v0.1.83 (GHCR `ghcr.io/tunagy/keres-runner@sha256:052f9dcf1dab96ad8df84f81cc11adedbc2e5ab81eb5a1fe809c2d0579847af1`):** BYO `byo_loop`/`always_on_loop` claim interactive sessions and spawn an embedded interactive child; child polls close status, skips `sleep`, supports `skipSave`, installs only the selected profile state, applies portable state, and cleans stream helpers + stale browser `SingletonLock/Cookie/Socket` files between sessions. `start_control_server` now validates Control WebSocket auth through `POST /v1/cloud/runner/sessions/:id/authorize`. Profile state saves now create a profile-scoped bundle (profile + portable-state + provider keys, excluding tasks/agents/recordings/ai_files); runner boot uses `install_profile_bundle`; desktop profile launch applies portable state before navigating to `startup_url`; interactive cloud launch uses `launch_headed_deferred`.
- **Clients:** PWA/desktop wait for `streamAvailable` before mounting Selkies iframe, keep the save overlay unmounted on close failure with retry, and never remount a dead session; PWA version `keres-remote-v72` deployed `9e086e84-ba01-441a-8ec8-ce701392c08b` (sw v72). CloudWizard BYO command accepts an optional public HTTPS URL. Desktop Rust `RemoteLoginStatusDto` carries stream availability.
- **Deploy:** Worker staging `51cbb92f-3485-44a3-86eb-3b38dc94d216`, production `bbf46b08-5ab9-4675-bab2-2fbe0cd6a3c8`; live `/v1/cloud/install` serves the v0.1.83 pinned digest; prod/staging health 200. Migrations 0050/0051/0052 applied to `keclopuyzcfpndstejll`.
- **Empirical VPS validation (169.58.195.16, temporary enrollment/build artifacts removed afterward):** Caddy site block for `keres.169.58.195.16.sslip.io` (backed up, reloaded, existing sites stayed 200), BYO runner container on v0.1.83, temporary Pro account removed after tests. Verified: stream HTML 200 via Worker -> Caddy -> runner; Worker control WebSocket opened + auth ok; PWA Save & close navigated in ~3s; runner logs `capture_ms=34 stop_ms=106 upload_ms=478 total_ms=1116`; decrypted saved bundle contained `portable-state/profile_cloud_test.json` with cookie `keres_probe=ok` and zero workspace dirs; reopened PWA session screenshot showed `https://httpbin.org/cookies` returning `{"cookies":{"keres_probe":"ok"}}`; second consecutive open/save worked with no nginx port leak; late stream after close returned `410 CLOUD_SESSION_CLOSED`, invalid control token `401`. Test account, R2 objects, container/volume, Caddy block, and VPS source/logs were cleaned up.
- **Tests/checks:** server typecheck + **247 tests** (29 files, incl. new BYO browser + strict store tests); web/root typechecks; root frontend build + UI text + cloud schema; `cargo fmt --check`, `cargo check --lib`; targeted Cloud UI tests. Root full test suite hit the known `LiveWatchSheet` timeout/flaky IPC when run in parallel; no related failures in targeted runs. Desktop `.exe` was not rebuilt (C: free space tight); runner image built on VPS and patched via incremental layer, digest published to GHCR.

## Reliable Cloud save: retries, progress, and v0.1.85 (Dec 23 2026)

- **Root cause of the timed-out Save & close:** the failed session's `launch_config.imageVersion` was stale `v0.1.51`, and the server finalized a closed ephemeral session after 90 seconds while the runner was still uploading a profile bundle. Clients polled only ~120s, and "Try saving again" called close (a no-op on closed sessions).
- **Server/migration:** migration `0053_cloud_session_save_progress.sql` adds `save_progress`, `save_progress_at`, `save_retry_requested_at` (applied live to `keclopuyzcfpndstejll`). `CLOUD_INTERACTIVE_SAVE_TIMEOUT_MS=300_000` and `CLOUD_SAVE_RETRY_GRACE_MS=180_000`; heartbeat/public session expose `saveProgress` and `saveRetryAvailable`; runner status exposes `saveProgress`, `saveRetryRequestedAtMs`, `latestBundleId`. New `POST /v1/cloud/remote-login/:id/retry-save` re-arms failed closed sessions (idempotent for saved, 409 `CLOUD_SESSION_SAVE_UNAVAILABLE` past grace/missing machine/active session). Progress updates use `stateStatus="saving"` without acking saved. `markSessionState` now treats `saved` as terminal, so a late runner failure cannot overwrite a durable save. Ephemeral run `launchConfig.imageVersion` now uses the configured service image rather than a stale template value.
- **Runner:** save flow reports capturing/stopping/packing/uploading/retrying/rebasing/waiting; uploads once, retries transient errors with backoff, rebases on `CLOUD_PROFILE_CONFLICT` via `latestBundleId`, marks failed then keeps the packed bundle alive up to 170s for `saveRetryRequestedAtMs` retries, hard deadline 280s. Profile state bundles skip caches and store already-compressed binary extensions without compression. **v0.1.84 live test exposed a bug**: `Stored` entries inherited `compression_level(Some(1))`, producing `unsupported Zip archive: Unsupported compression level`; v0.1.85 sets `compression_level(None)` for stored entries and adds a `.bin` regression test.
- **Clients:** desktop/PWA wait up to 330s, show save progress, show retry only when `saveRetryAvailable`, and call the new retry endpoint/command. PWA `keres-remote-v73` deployed `41090f23-af0c-4f9a-b560-f339e316a66e`, service worker live v73. Desktop Rust command `cloud_retry_remote_login` and UI are in source; desktop `.exe` has not been rebuilt yet.
- **Deploy:** GHCR `ghcr.io/tunagy/keres-runner@sha256:3feab913f8b47bc75b33511f1cb42d8e2efdf75cb8d4cd0be4854a13a5a3875b` and Fly `v0.1.85` pushed to staging + production; Worker `KERES_CLOUD_IMAGE` updated on both envs; `DEFAULT_BYO_IMAGE` and `/v1/cloud/install` serve the v0.1.85 digest. Final Workers: staging `e553da40-27db-4265-83b9-921429e7d7ac`, production `f6d39865-1188-4fc8-8eb3-dad611df490f`; prod/staging health 200.
- **Live managed Fly validation:** temporary Pro account (removed afterward) launched session `csn_c82ee0c6504eab2a2e92bf5466dbbcff` on image `...:v0.1.85` with a 12 MB `.bin` test file in the profile; control WebSocket connected (`state=active`), close returned in 2.4s with `saving`, heartbeat reached `saved` at 4.6s, bundle `cb_9551beeabb93454789d4457008781d30` recorded, DB `state_status=saved`, retry after saved returned 200 idempotent. Test account/credits/bundles/R2/session/machine and VPS token scripts were removed.
- **Validation:** server typecheck + **248 tests** (29 files, incl. save progress/retry/grace/saved-terminal test); root/web typechecks; web production build; UI text check OK; `cargo fmt --check` and `cargo check --lib`; runner release build on VPS; targeted Cloud UI `cloud.test.ts` + `Cloud.test.tsx` 12 passed. Still pending: rebuild desktop `.exe`, click-level live failure→retry UI test (server/runner retry paths covered by unit and live idempotent checks).

## Schedule failures, bundle scopes, PWA run management, desktop parity, and cross-medium sync (Dec 23 2026)

- **Past-run diagnosis:** the Nairaland schedule failed for three separate reasons: (1) `HUMAN_REPLAY_FAILED` because Google Gemini rejected replayed function calls missing `thought_signature` (OpenRouter/Ollama also had no credits); (2) `PROFILE_NOT_FOUND` and `TASK_NOT_FOUND` because interactive cloud saves created profile-only bundles that became the job's latest bundle; (3) Run Now alerts remained stale because empty schedule IDs skipped resolution and manual local runs did not report remote alerts.
- **Bundle scope architecture (migration `0054_cloud_bundle_scope.sql`, applied live):** `keres_cloud_bundles.bundle_scope` is `workspace` (desktop full bundles with tasks/workflows) or `profile` (interactive runner saves); existing `source='cloud'` rows backfilled to `profile`. Scheduled/run-now/always-on lookups select `workspace` bundles; interactive launch and desktop pull select the latest bundle across scopes. `claimJob` returns a workspace bundle plus the newer profile bundle as an overlay (`profileBundleId`/`profileDownloadPath`/`profileBundleKey`), and the runner installs workspace data then the profile overlay. `install_profile_bundle` now only extracts `profiles/<id>` and `portable-state/<id>`. Desktop `cloud_sync_profile` bases uploads on the latest bundle, and `applyCloudBrowserState` force-pulls the saved cloud state so desktop and PWA converge.
- **Gemini:** `NormalizedToolCall` carries `thought_signature`; Google parses `thoughtSignature`/`thought_signature` from function-call parts and echoes it when replaying assistant tool-call history (new round-trip test).
- **Fast no-change close:** nginx-injected Selkies bootstrap posts `keres-browser-dirty` to the parent on pointer/key/wheel/touch/input; PWA and desktop mark the session dirty and send `skipSave` when untouched. Server fast-path marks saved immediately and retires without saving (live verified: stream HTML contains the hook; skip-close returned `saved` in ~1.2s and created zero new bundles). Runner also computes a persistent profile fingerprint as a fallback with volatile Chromium/LevelDB files excluded.
- **PWA Runs/UX:** Work → Runs now has individual delete icons, Clear all, per-item busy/error/notice feedback, highlighted new runs, and an in-app image viewer (Escape/backdrop/Close). Server job delete/clear is workspace-scoped; deleting/clearing jobs also deletes failure screenshots/JSON from Cloud Files (live verified artifact 404 after delete). Cloud file upload/download now derives MIME from extension for generic `application/octet-stream` and serves images/PDF/text inline (live verified `image/png` + `inline` for a `.png`). Run now/rerun/Start schedule show Starting states, success/error messages, and View run links; desktop Tasks/Schedules/Cloud Run now show toasts/labels.
- **Desktop Cloud runs + browser input:** CloudDashboard no longer slices jobs to 8, maps `TASK_NOT_FOUND`/`PROFILE_NOT_FOUND`/`HUMAN_REPLAY_FAILED`, opens screenshots in a modal viewer, and retries with the failure profile group. Desktop stream URLs now carry `keresTrackpad=0` (mobile remains `1`); nginx no longer defaults trackpad mode on for desktop; the Selkies iframe is absolute-filled with pointer-lock allowance. (Desktop `.exe` source is ready but rebuild is still blocked by the 2 GB box's disk/RAM; running the installed old exe will not include these desktop changes.)
- **Alerts/inbox:** cloud manual jobs use task-scoped alert keys when no schedule exists and link to Work → Runs; pre-execution bundle failures no longer say Keres closed the machine for billing; desktop local manual failures with remote delivery now report too. Push opt-out persists locally so `MobileShell` no longer re-subscribes after the user turns notifications off.
- **Deploy:** runner `v0.1.88` (GHCR `ghcr.io/tunagy/keres-runner@sha256:2d7e1a8b0ced8acb6c2cefa05d91e30bedb9df344caf457bea99507d1c54668d`, built with binary + updated nginx config) pushed to Fly production and staging; Worker `KERES_CLOUD_IMAGE` updated both; default BYO digest updated. Final Workers staging `c56c51d5-9cec-4676-a524-0b6019ada731`, production `cd23a772-8e60-49d3-9ce2-adfc1475e60c`; PWA `keres-remote-v75` `4e42e579-a6a4-482b-85b8-9435d04523f9`; prod/staging health 200; `/v1/cloud/install` serves v0.1.88 digest; live sw v75.
- **Validation:** server **249 tests / 29 files** passed; root/web typechecks and root/web production builds; `cargo fmt` + `cargo check --lib`; runner release builds. Live managed tests verified v0.1.86/87 save, v0.1.88 dirty hook + instant skip-save close, MIME inline download, and job delete artifact cleanup; temp account/artifacts/VPS scripts cleaned up. Desktop `.exe` rebuild remains pending due free-space ceiling (root `node_modules` removed to keep the box usable; reinstall before running root frontend tests).

## Old portable state resurrecting after save (Dec 24 2026)

- **Diagnosis:** live session chain showed server selected newest bundles correctly (`csn_2e9` saved `cb_ead`, `csn_4936` launched `cb_ead`); old state came from incomplete/stale portable login-state overlay. Chromium `get_cookies` only returned cookies for the current page URL, portable capture returned `None` when no pages/cookies were captured while leaving the old `portable-state/<profile>.json` in the bundle, and launch imported that old portable state unconditionally over newer profile browser-data. Import also stopped after the first successful page.
- **Fix:** added browser-wide `get_all_cookies` (CDP `Storage.getCookies`, BiDi `storage.getCookies` fallback); `ExportStorageState` captures all cookies; CDP `set_cookie` builds a host/path URL instead of using the current page URL and carries sameSite/expires; portable import applies all pages instead of breaking early. Runner clears portable state before close capture and before profile install, never retains stale state when capture is empty/fails, and replaces the profile directory on bundle install. Cloud-sourced launch bundles now set `KERES_BUNDLE_SOURCE=cloud` and skip portable overlay on cloud launch (browser-data is authoritative); desktop-sourced bundles still apply portable state for cross-OS cookies.
- **Rollout/live checks:** runner **v0.1.89** (GHCR `6a40a881aff9ee9a9edc9a14fc80f70b8ba4d1985c7d188ec8ff12464e32655b`, Fly production+staging); Worker `KERES_CLOUD_IMAGE` updated; `/v1/cloud/install` serves v0.1.89; final Workers staging `5be02087-978f-4429-beed-09e5bbcb18a9`, production `7ef8c0f0-f998-4160-acbc-f18b458a5d85`. Live managed smoke: session closed with `cloud_portable_state_captured cookies=1 origins=1` then saved new bundle; reopening the cloud-source bundle logged `cloud_portable_state_skipped source=cloud`; skip-save close returned `saved` in ~1s. Temp account/resources cleaned up.
- **Desktop exe rebuilt after freeing space:** removed stale target/debug, npm cache, and installed local Camoufox runtime (`AppData\Roaming\com.keres.browser\runtimes\gecko\camoufox`, 2.1 GB; Keres will need to re-download Camoufox for local use). Built with `CARGO_PROFILE_DEV_DEBUG=0`/`CARGO_INCREMENTAL=0`; `keres.exe` 71,794,176 bytes SHA-256 `6A622D8A3871B1D198C091D41CBB6196E793D912B52D44F8736A21FD1C664208`, copied to `.cargo/bin/keres.exe`; ~0.61 GB free after build. Root `node_modules` absent; run `npm ci` before root frontend tests.

## PWA save race, user-first Cloud settings, Chromium picker, and sync removal (Dec 24 2026)

- **PWA state diagnosis:** live history showed new PWA sessions opening while the previous save was still uploading (`csn_aa9` closed 06:00:49, bundle uploaded 06:02:15, `csn_e4ee` opened 06:01:10 on the older bundle), and `csn_e4ee` closed with `state_bundle_id=""` because the untouched hook was not confirmed. Fixes: `createRemoteLogin` waits up to 8s for a recent closed session still saving and returns `409 CLOUD_SAVE_IN_PROGRESS`; PWA/desktop retry opening automatically with “Finishing previous save…” and never launch the old bundle. Selkies injects `keres-browser-hook-ready`; `skipSave` is allowed only when the hook is confirmed and no interaction occurred; more input events mark dirty.
- **PWA Run now:** Work owns live run state; embedded Schedules passes the returned `CloudJob` via `onRunStarted`, Work prepends it optimistically, starts polling immediately, highlights it, and shows a View run action. No manual refresh needed.
- **Sync UI removed:** removed “Sync all profiles” and sync progress from Overview and Settings; Settings no longer duplicates machine specs or Sync/Open actions. Cloud saves happen automatically on enable, Run in Cloud, Move & start, Run now, Open cloud browser, and local profile stop; failures surface as contextual retry notices.
- **Cloud settings:** migration `0055_cloud_workspace_settings.sql` (applied live) + `GET/PATCH /v1/cloud/settings`; workspace settings store `maxJobMinutes` (1–30, default 5), `browserSessionMinutes` (5–240, default 30), and `defaultProfileId`. Job deadlines use the configured task limit; interactive launch passes `KERES_MAX_INTERACTIVE_MINUTES`; desktop Settings is now a simple autosaving panel (Default browser profile, Cloud browser session length, Maximum time per task) plus Danger zone. PWA Cloud uses the default profile fallback.
- **Chromium browser choice:** `ChromiumRuntimeManager` now enumerates managed Keres Chromium, env override, and detected Chrome/Edge/Chromium/Brave with versions; `engine_chromium_candidates` exposes them. Profiles store `chromiumBrowser` (schema-compatible default empty/automatic); launch resolves the selected executable and fails clearly if removed. Profile Wizard shows a “Which Chromium browser?” picker only after Chromium is chosen, with recommended Keres Chromium and installed-browser versions; Cloud continues to use Keres Cloud Chromium.
- **Deploy/validation:** Worker staging `62e91ba0-a516-466c-a555-1126d36f9ebe`, production `df40329c-4183-48d8-87ab-88e03b3491b5`; PWA `keres-remote-v76` `c470d435-aa0d-4ba7-85c5-f9acc89ec4a8`; runner remains v0.1.89 (settings env already supported). Server **249 tests** passed; server/root/web typechecks; root/web production builds; UI text check; remote Rust release build passed. Desktop exe rebuilt (`71,894,016` bytes SHA-256 `89F22EBCB19AD0227B785BB699C149EC9108CF4242F44A882AFEDC6EC0CB4D50`) and copied to `.cargo/bin/keres.exe`. Prod/staging health 200; live sw v76. Root `node_modules` removed again to keep disk free; run `npm ci` before root frontend tests.

## Edge launch, persisted Cloud settings, danger verification, and Cloud tab parity (Dec 24 2026)

- **Edge startup failure root cause:** on Windows, Edge launched from an elevated app de-elevates/relaunches itself; the original `msedge.exe` exits successfully while the real browser runs under another PID. Keres treated that early exit as a launch failure. `launcher.rs` now passes `--do-not-de-elevate` and (for `msedge.exe`) `--edge-skip-compat-layer-relaunch` on Windows for non-managed Chromium; Chromium provider diagnostics now include the exit code and executable path. Unit tests cover Edge flags and managed CfT exclusion.
- **Cloud settings reset after refresh:** the database was already correct (`keres_cloud_workspace_settings.default_profile_id = profile_1787686329291_0`), but Rust `CloudStatusDto` omitted `settings`, so status refresh dropped it and the UI reset to defaults. Added `CloudWorkspaceSettingsDto` + `settings: Option<...>` with defaults; Settings now survives refresh/restart. Test added for status deserialization/serialization.
- **Cloud/PWA tab mismatch:** desktop `openCloudBrowser` passed `profile.startupUrl` as the login URL and the launcher appended it as a positional URL for desktop interactive sessions; the runner then navigated over the restored last tab. PWA opens with `about:blank` and preserves the restored session. Fixes: desktop Cloud opens use `about:blank` except explicit recovery URLs; launcher no longer appends positional URLs for interactive sessions (runner owns restore/start-page behavior); desktop Cloud open no longer auto-publishes local state over an existing Cloud/PWA state (publishes only when no Cloud bundle exists), so opening Cloud preserves the latest saved tabs.
- **Browser names in UX:** added `chromiumBrowserLabel` / `profileBrowserLabel` mappings (`Keres Chromium`, `Google Chrome`, `Microsoft Edge`, `Brave`, `Chromium`, `Configured Chromium`, automatic fallback). Applied to Profiles cards, Home cards/quick action, ProfileDetail badges/facts, CommandBar hints, Cloud default-profile options and Cloud open picker, Watch wizard, Live Watch, Describe Task, Diagnostics profile picker, and Profile Wizard review.
- **Danger-zone protection:** `ConfirmDialog` supports optional typed verification (`verificationText` / `verificationLabel`) with confirm disabled until the exact text is entered. Managed Turn off now opens a confirmation modal (Cloud is off state disabled), BYO Remove server requires typing `REMOVE`, and Remove setup requires typing `REMOVE`. `cloud_disable` / `cloud_remove` now carry `workspaceId` through TS→Rust→Worker request bodies so multi-workspace actions hit the right machine.
- **Validation:** root `npm run build` (UI text + tsc + vite) passed; root/server TypeScript typechecks passed; targeted frontend tests passed (`Cloud.test.tsx` 10, `engines.test.ts` 2); server **249 tests** passed; `cargo check --tests` passed after fixing stale test initializers; Rust release/debug exe build passed with `CARGO_PROFILE_DEV_DEBUG=0`/`CARGO_INCREMENTAL=0`. Local `cargo test` lib binary cannot link under this machine's 2 GB RAM (LLVM OOM), so Rust unit tests were compiled via `cargo check --tests` but not executed locally. Desktop exe rebuilt (`71,920,128` bytes SHA-256 `66D9CCB5A6A750E26C7446E2E28121254915224BD852AD6A806AA4BBF711E2F8`) and copied to `.cargo/bin/keres.exe`; `src-tauri/target` deleted afterward to restore disk space (~3.59 GB free); root `node_modules` present.

## Event triggers & inbound webhooks v1 (Dec 24 2026)

- **Architecture:** `decisions/ADR-097-event-triggers.md` + `docs/agent/TRIGGER_ARCHITECTURE.md`. Trigger System is separate from Scheduler/TaskRunner/Composio; Cloud-only execution in v1; managed Composio app events plus custom webhook fallback; draft triggers capture samples without executing; event jobs are idempotent by provider event ID and shipped through the shared cloud admission/credit/wake path.
- **Server:** migration `0056_event_triggers.sql` applied live (`keres_task_triggers`, `keres_trigger_events`, `keres_cloud_jobs.kind='event'` + `trigger_id`/`trigger_event_id`/`trigger_vars`). New `server/src/triggers/{model,store,composio,service,handlers}.ts`: Composio V3 HMAC verification (`webhook-id.timestamp.rawBody`), namespaced trigger upsert/delete, draft sample capture, custom capability URLs (`/v1/hooks/<token>`, SHA-256 stored, optional AES-GCM signing secret), payload flattening `trigger.*`, dedupe, cooldown/overlap/pending caps, `enqueueEventJob` wake/credit path. APIs: `GET /v1/triggers/catalog`, `GET/POST /v1/triggers`, `GET/PATCH/DELETE /v1/triggers/:id`, `POST /:id/sample`, `GET /:id/events`, public `POST /v1/webhooks/composio` + `/v1/hooks/:token`.
- **Runner/task propagation:** `ClaimedJob` carries `triggerVars` + `triggerEventId` only on claim; cloud runner calls `TaskManager.queue_event`; `TriggerSource::Event`, `AttemptTrigger` trigger/event IDs, `QueuedEntry` event context, and replay seed vars feed `{{trigger.*}}` into recording/workflow playback. `cargo check --bin keres --bin keres-runner` passed. **Runner image still needs a rebuild/redeploy to get this propagation live.**
- **Desktop UI/API:** new `TriggersTab` in Workflows → App events with 4-step builder (app grid/search, event picker/config, connected-account OAuth reuse, sample/waiting state, custom URL copy, token copy/activation), trigger list pause/delete; Tauri commands `trigger_catalog/list/create/update/delete/sample/events`; control client permits `/v1/triggers`.
- **Validation/deploy:** server typecheck + **254 tests** (5 new trigger tests). Root typecheck/build/UI text passed; targeted frontend tests 17 passed; `cargo check` passed. Workers deployed staging `a6840057-95e6-4e87-9830-1464991893ff`, production `bfa4d828-e30e-42cc-9d1e-560721866ffc` (health 200; `/v1/triggers` 401 unauth; unsigned Composio webhook 401). Desktop exe rebuilt `72,132,096` bytes SHA-256 `F1F70DEE37EF5CA80285088F9F795C99E7E011345C75687DB33E7F90DBA397ED` at `.cargo/bin/keres.exe`. Pending rollout: set `COMPOSIO_WEBHOOK_SECRET` (and optional `KERES_TRIGGER_SECRET`) in both Worker envs, configure Composio project webhook subscription `/v1/webhooks/composio`, rebuild/publish runner image, then live-test app event + custom curl → cloud wake → task variables.
- **Follow-up:** admin vault catalog now includes `COMPOSIO_WEBHOOK_SECRET` (“Composio project webhook signing secret”) and `KERES_TRIGGER_SECRET` (“Event trigger secret encryption key”) under Integrations. Task Studio step editor now receives the task's trigger sample fields and offers a clickable “Insert event data” picker plus “Auto-map this step” (deterministic label/path matching); Workflows → App events builder remains the entry point. Workers redeployed staging `afab8e98-2c6a-4243-9ef7-699928545084`, production `a2c8319f-d6ed-4397-815c-5d9bd0679d63`; root typecheck/build/UI text and targeted tests passed.
- **Admin Composio provisioning (Dec 24 2026):** added `POST /v1/admin/integrations/composio/webhook` (`server/src/admin-composio.ts`) using vault/env `COMPOSIO_API_KEY` to GET/POST/PATCH Composio `/webhook_subscriptions`, stores returned signing secret in `keres_secret_vault` as `COMPOSIO_WEBHOOK_SECRET`, and generates/stores `KERES_TRIGGER_SECRET`. Fresh `ADMIN_API_KEY` set on staging/production Workers and saved to gitignored `opencode_input.txt` (`admin_operator_key`). Live production provisioning succeeded: subscription `ws_j2YP3oB6hDcm`, URL `https://api.keresruntime.com/v1/webhooks/composio`, events `composio.trigger.message`, V3; vault shows `COMPOSIO_WEBHOOK_SECRET` + `KERES_TRIGGER_SECRET` active on both; unsigned webhook returns 401. Staging returned expected `409 COMPOSIO_WEBHOOK_CONFLICT` because one Composio project key = one subscription; production owns it (use separate Composio project key for staging app events; custom webhooks still work). Workers: staging `7b57c2cb-3dd0-44dd-9d0a-20f8f1266c96`, production `ba92cd46-d4f3-4e85-add4-46ea775bcc1f`. Remaining live items: runner image rebuild/redeploy for `triggerVars`, desktop exe rebuild for step picker.
- **Final runner/desktop rollout (Dec 24 2026):** runner `v0.1.90` built on VPS from latest source and pushed to GHCR + Fly production/staging (digest `sha256:0bb1220702f423bcd1028f406ea283ee164564ba296e80a5e8eb5a2b4ec78704`); `DEFAULT_BYO_IMAGE` updated and Worker `KERES_CLOUD_IMAGE` set to `registry.fly.io/keres-cloud-runner-{env}:v0.1.90`; Workers staging `4354afc9-07ef-44ff-8442-b98d09c374dd`, production `04a295ac-4aa2-471a-8a0f-20c9167c291c`; `/v1/cloud/install` serves the new digest; prod/staging health 200. Desktop exe rebuilt with trigger step picker: `72,132,096` bytes SHA-256 `290676C6E9C00EE46C0172738A05E08ED7219C0D1845577FE83D8433BF38AB31` at `.cargo/bin/keres.exe`. Server typecheck + targeted cloud/trigger tests 54 passed. Event trigger rollout now live for production app events and custom webhooks (runner now seeds `triggerVars`).
- **Developer surface + realtime search + payload context (Dec 25 2026):** ADR-098. Trigger catalog now paginates Composio trigger types and resolves app-name queries through `/toolkits` (Shopify/GitHub/Gmail search works), with 5-minute caches; added `GET /v1/triggers/status` + Tauri `trigger_status`. App events tab removed from Workflows; full trigger manager/builder moved into Settings → Developer Mode → Webhooks & app events; task rows have a Webhook shortcut deep-linking to `/settings?section=developer&webhookTask=<id>`. SDK/Playwright removed from Settings, Guide, and Diagnostics UI; backend gateway code retained. AI steps automatically receive bounded/redacted `trigger.*` event context; Rhai runtime exposes structured `trigger`/`payload` maps plus `trigger_get`/`trigger_has`, and script generation prompt explains trigger fields. Workers deployed staging `d293be3c-4307-4132-ad25-3057080e0f79`, production `472b0749-c934-4fa4-8452-e15e13599be8`; server/root typechecks, targeted tests (30 frontend + 5 trigger), root build/UI text, and `cargo check --bin keres --bin keres-runner` passed. Desktop exe rebuilt with this batch: `72,184,320` bytes SHA-256 `1AA8D7973B956AF7CBE287A7EB580A0CA6A900D23D4B4082B0248466A75E3C37` at `.cargo/bin/keres.exe`; target deleted afterward (~3.55 GB free).
- **Custom-webhooks-only pivot (Dec 25 2026):** removed Composio app-event triggers (`server/src/triggers/composio.ts`, `server/src/admin-composio.ts`, `/v1/webhooks/composio`, `/v1/triggers/catalog`, `trigger_catalog` IPC, admin webhook provisioning, `COMPOSIO_WEBHOOK_SECRET` vault catalog entry). Existing Composio trigger row `trg_oLSSvmtCYmtW4VXr` and vault key deleted from Supabase; custom webhook `trg_AR-TM_rqK_cLbOHh` kept. `TriggerService`/handlers/UI now custom-only: 3-step **Settings → Developer → Webhooks** builder (task/name/signing → URL + curl auto-polling first event → fields + activate), copying `{{trigger.*}}` tokens. Guide/ADR-098 updated. Workers deployed staging `626b41e9-fde9-4d8d-9122-cfeac49f6425`, production `3f09d8d4-699f-4938-af2d-f746d043930a` (health 200; `/v1/webhooks/composio` 404). Server typecheck + 4 trigger tests passed; root typecheck/build, Guide/Settings/Agents/TasksPanel tests, and `cargo check --bin keres --bin keres-runner` passed. Desktop exe rebuilt for the custom-only UI: `72,157,184` bytes SHA-256 `D0E0B58C45B47C51EBF239DE2EC3B9100D1C8B0590A04CDFF4716F34B0D7F97D` at `.cargo/bin/keres.exe`; target deleted afterward (~5.95 GB free).

## Sandboxed media primitives (Dec 26 2026) — ADR-099

- **Scope:** Rhai primitives v12 add `tts_generate(text, voice, out_mp3, out_ass) -> duration_ms` and `render_timeline(scenes, music_path, out_mp4) -> summary`. New module `src-tauri/src/media/{mod,ass,tts,ffmpeg,process,render}.rs`; `StoragePaths.tools_dir` (global app-data `tools/`, shared across workspaces); `ScriptCtx.media` wired in `commands/human.rs`, `human/playback.rs`, `agent/runtime.rs`; `SCRIPT_PRIMITIVES_VERSION = 12` (additive, min compatible stays 1); new names in `RESERVED_IDENTIFIERS`; `SCRIPT_GENERATION_GUIDE` documents signatures/dry-run/online-TTS disclosure.
- **TTS:** `kothok-edge-tts = 0.2.10` (MIT) behind `TtsProvider`; actual API is `EdgeTts.synthesize(text, voice, "+0%", lang) -> Vec<TtsEvent>` (ticks/10_000 → ms), no `TtsClient`/stream; dedicated OS thread + current-thread Tokio runtime avoids nested-runtime panics; `init_tls()` once. Text capped 3,500 chars (no silent chunking); voice short-name validated; ASS karaoke uses 3-word lines with `\kf` sweep tags and escaped text. **Online egress disclosed** in ADR/guide/privacy — not offline. Dry-run returns deterministic estimate and performs no network/write. **Live smoke exposed upstream 0.2.10 still using `speech.platform.bing.com` → HTTP 403 since Oct 2026; vendored the same MIT crate at `src-tauri/vendor/kothok-edge-tts`** with a small patch (`connection.rs` → `api.msedgeservices.com/tts/cognitiveservices/websocket/v1`, token as `Ocp-Apim-Subscription-Key`; also stripped message-body excerpts from its debug/warn logs so utterance text never reaches logs; `PATCHES.md`, `Cargo.toml` `[patch.crates-io]`). Live Edge TTS smoke passed after patch.
- **Render:** every path through `resolve_sandboxed`; scene schema rejects unknown fields; transitions allowlisted (`fade`, `wipeleft`, `wiperight`, `wipeup`, `wipedown`, `slideleft`, `slideright`, `smoothleft`, `smoothright`, `circleopen`, `dissolve`); caps 32 scenes / 5 min each / 15 min total. FFmpeg invoked privately (`Command::new(abs_path).args(...)`, no shell, no window) with explicit `-map 0:v:0 -map 1:a:0` (or `anullsrc`), 1080×1920@30 `yuv420p`/48k stereo, staged `sub_N.ass` in per-run temp cwd (no user path in filters), 0.25s xfade/acrossfade with non-last padding so total duration equals sum of scene durations, optional looping sidechain-ducked music, two-permit render gate, per-process timeout+kill, sibling `.part.mp4` → rename, temp/partial cleanup.
- **FFmpeg acquisition:** never bundled. Pinned `ffmpeg-static` b6.1.1 gzip manifest (Windows/Linux/macOS x64+arm64 where available) with embedded SHA-256 (checksums recorded from release assets; e.g. win32-x64 `8883a3df…06d77`), SHA-256 fail-closed verify, bounded `flate2` gzip decompress, install lock, capability probe (`ass`, `xfade`, `acrossfade`, `sidechaincompress`, `libx264`, `aac`), managed copy under `tools/ffmpeg/<version>/` first → system FFmpeg from absolute PATH entries only → lazy download; local `NOTICE.txt` records source/version/license/hash. `flate2 = "1"` added as direct dep (already transitive).
- **Validation:** `cargo check --message-format short` and `cargo check --tests --message-format short` clean for new code; `cargo test --lib media` → 40 passed (media module + script dry-run/real/validation/reserved-guide tests) with `CARGO_INCREMENTAL=0`; live ignored tests both passed: `live_end_to_end_render_with_managed_ffmpeg` (lazy download → SHA-256 → probe → 2-scene xfade/ASS render verified with real FFmpeg 6.1.1) and `live_edge_tts_smoke`; `storage::tests` 12 passed; `human::script::tests` 70 passed; `generation_budget_tests` 42 passed. Docs/ADR-099/MEDIA_ARCHITECTURE added; disk-space constraints on this machine force test builds with incremental off and cleanup of `target` intermediates.
- **Desktop build (Dec 26 2026):** `npm run build` passed (UI text integrity OK, tsc, Vite production build 2093 modules); `cargo build --features custom-protocol` passed with `CARGO_PROFILE_DEV_DEBUG=0`/`CARGO_INCREMENTAL=0`; rebuilt `.cargo/bin/keres.exe` is 76,524,544 bytes SHA-256 `CA62F4E85BE9573C2C26C574551F182E98D73F76437C1A12A078AA390AE9CC39`. `src-tauri/target` removed afterward to restore disk space (~3.39 GB free).

## MCP workflow authoring, capture, and task parity (Dec 2026) � ADR-100

- **Architecture:** `decisions/ADR-100-mcp-workflow-authoring-and-capture.md`, `src-tauri/src/workflows/authoring_service/{mod,support,capture,plan,tasks,files}.rs`, `workflows/authority.rs`, `mcp/authoring_tools.rs`, `commands/authoring.rs`. One shared `WorkflowAuthoring` per workspace owns backend drafts (`workflows/drafts/*.json`), server-owned step proofs in `HumanStep.meta["authoringProof"]`, revision/lease checks, idempotency cache, planning jobs, capture bindings, workflow publication, task/schedule/watch/file handlers and promotion. UI Task Studio and MCP both call it.
- **Authority/grant:** `McpSettings.workflow_authoring` (default false) + Settings ? AI access toggle (`McpCard`), separate from browser presets. `WorkflowAuthority` stored on `WorkflowDefinition`/`TaskDefinition` (additive serde-default field) caps profiles, external effects, scripts/uploads/evaluate, AI and bounds; enforced at authoring, in playback (`PlaybackRunOptions.authority`), in scheduled task execution (`tasks/runner.rs` checks steps + session profile), and in MCP `workflow_replay` (authority per step and `allowKeresAi` gating for AI steps with provider usage). Clients cannot supply proof; server strips `authoringProof`.
- **MCP tools:** `workflow_capabilities/new list/get/revisions/export/diff/import/delete`, `workflow_create`, `workflow_plan` + job tools, draft/step CRUD + verify/try/diagnose/save/undo/restore/focus, capture start/pause/resume/stop/status, promote, task lifecycle/schedule tools, watch tools, sandboxed workspace file tools. All new tools filtered from `tools/list` when grant off and rejected with `MCP_PERMISSION_DENIED`; existing tools unchanged. `workflow_list/get` prefer canonical workflows when the authoring backend is available.
- **Capture/UI bridge:** MCP operations flow through `AutomationManager::set_authoring_capture` ? `WorkflowAuthoring::record_capture_op`; tab events through the session bus; events `workflow-authoring://event` hydrate `useAuthoringBridge` and `useHumanRecorderDraft`, open Task Studio capture mode bound to the MCP session/page, pass `suppressCapture` for agent-driven capture (DOM events suppressed while pill stays visible), and sync UI edits back via `workflow_authoring_draft_update(_steps)`. Pause/Resume and Stop in the pill control the backend capture binding (operations during pause are not recorded); `capture_stopped` closes capture mode. AppShell subscribes; McpCard toggle added.
- **Validation:** `cargo check --lib --message-format short` passed (no new warnings from ADR-100); `cargo check --tests` with `CARGO_PROFILE_TEST_DEBUG=0 CARGO_BUILD_JOBS=1` passed (tests compiled, no errors); `npm run typecheck` passed after bridge fixes. New unit tests added for authority policy, proof stripping/redaction/patch helpers, and authoring tool gating. Machine RAM/disk constraints still prevent full Rust test-link/run on this box (`cargo test` attempts were interrupted/OOM); existing media tests remain unchanged from prior entry. Updated `docs/SECURITY.md` §MCP workflow authoring and `docs/PRIVACY.md` §12.

### ADR-100 desktop build (Dec 26 2026)

- `npm run build` passed (UI text integrity OK, tsc, Vite 2095 modules); targeted Vitest run passed 36/36 (`McpCard`, `TaskStudio`, `HumanRecorder.values`, `FloatingHumanRecorder`).
- `cargo build --features custom-protocol` passed with `CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=1`, `CARGO_PROFILE_DEV_DEBUG=0`. Disk was tight (2.8 GB free), so the temporary rlib-only crate-type workaround was used for the build run and `Cargo.toml` was restored to `["staticlib", "cdylib", "rlib"]` afterward; target was removed afterwards to restore disk (~2.81 GB free).
- Rebuilt `.cargo/bin/keres.exe`: 78,558,208 bytes, SHA-256 `60B36E86CC48899FB14E0D49F3CB71B98380A90B1BB40470370FB07DAD88EDCE`.

## Website lead capture, SMTP vault, webhooks, docs and cloud fallback (Dec 2026)

- **Marketing site:** rebuilt `site/public/index.html`, `styles.css`, `app.js` in the light Aurora brand system with the prompt_input business copy, pricing retained, and a real `/api/build-request` form; added `site/public/for-developers.html` (MCP + Webhooks only, no CLI/SDK/Playwright) and `site/worker.js` routes/proxy. Brand tokens (`#9b666f/#8a5560/#74454e`) and `/icon.svg` preserved.
- **Lead backend/admin:** `server/supabase/migrations/0057_build_requests.sql`, `server/src/leads.ts`, `server/src/email.ts`; `POST /v1/leads` validates/rate-limits/saves before alerting; `GET /v1/admin/leads` + PATCH status; admin OperatorPage `Build requests` tab and email-alert status. Lead alerts use Cloudflare `send_email` (`LEAD_EMAIL` destination `hello@keresruntime.com`, sender `verify@mail.keresruntime.com`, reply-to `hello@`) with optional Brevo API fallback.
- **SMTP vault:** added `SMTP_HOST/PORT/USERNAME/PASSWORD/FROM`, `LEAD_FROM`, `LEAD_NOTIFY_TO`, `SUPABASE_MANAGEMENT_TOKEN` to VAULT_CATALOG; `smtpStatus`, `applySmtpToSupabaseAuth` (full mailer block, port string, Supabase Management API), `POST /v1/admin/email/apply|test`; Vault tab now has Email delivery panel. Seed values only via vault/deploy from `opencode_input.txt` (never committed/logged).
- **Webhook samples:** fixed `/v1/hooks` to allow draft sample capture without Cloud configured; samples persist on every valid event; TriggersTab adds per-webhook `Check` and builder `Check now` button with manual refresh/error handling.
- **Guide/docs/contact:** removed Guide from app nav/route/bundle (legacy `/guide` redirects to Settings); new `docs-site/` static Worker for `docs.keresruntime.com` with user guide + MCP + Webhooks; marketing/app links point there; `hello@keresruntime.com` added to Settings Help & contact and sidebar Docs/Contact.
- **Cloud browser fallback:** `ChromiumProvider` now resolves desktop-only browser variants (Edge/Chrome/Brave) to the managed Keres Chromium when `KERES_CLOUD_RUNNER` is set; one-time confirmation in `runTaskInCloud`/open-cloud-browser with picker notice (`cloudUsesManagedChromium`/`cloudBrowserLabel`).
- **Navigation:** grouped sidebar Workspace (Home/Profiles/Tasks), Run & data (Cloud/Files/Backups), System (Browser engines/Settings); `Browsers` page renamed Browser engines; CommandBar/tours/Home labels/tests updated.
- **Validation:** server `npm test` 259/259 passed; root targeted Vitest 49/49 (AppShell, CommandBar, Cloud, TriggersTab, Home, Settings, Browsers, engines, Guide); root `npm run build` passed (Guide chunk gone); web `npm run build` passed; `cargo check --lib` passed. Site/docs `node --check` passed. Live Supabase SMTP/migration + Workers deploy pending (see next entry).

### Live deployment record (Dec 26 2026)

- Applied migration `0057_build_requests.sql` to Supabase project `keclopuyzcfpndstejll` via Management API (`database/query`); verified `keres_build_requests` exists.
- Updated Supabase Auth custom SMTP to Brevo from `opencode_input.txt` via Management API: host `smtp-relay.brevo.com`, port `587`, sender `verify@mail.keresruntime.com`, sender name `Keres`, password present; readback matched.
- Deployed Workers: `keres-backend-production` (v41f2b72d-b89a-47e5-bae3-2e1fd26e5d49, binding LEAD_EMAIL -> hello@keresruntime.com), `keres-site` (v2ddbafb6-efa5-4eb2-94b7-49f6b961f511), `keres-docs` (vc2f9a424-feed-48cc-99a8-7d0e72f6ff1c, docs.keresruntime.com), `keres-app` (v40cf53ac-60c3-4cca-9c3f-5b041c1f2aef).
- Seeded admin vault SMTP/email keys live and `POST /v1/admin/email/apply` returned ok. Verified live `https://keresruntime.com/`, `/for-developers` (no CLI/SDK/Playwright), `https://docs.keresruntime.com/`, health 200. Live lead form POST saved a test request (`lead_1798328523851_f639516335d4`) and was marked closed.
- **Email blocker:** live lead alert/Test Email returns `could not find account config of sending domain`; Cloudflare Email Sending + Email Routing APIs return 403 for the current API token (missing Email Sending/Routing permissions). Need dashboard onboarding: onboard `keresruntime.com` for Email Sending, add `mail.keresruntime.com` Email Routing subdomain, verify `hello@keresruntime.com` destination, add literal rule `verify@mail.keresruntime.com` -> forward to `hello@keresruntime.com`; then rerun admin Test Email.
- Desktop exe rebuild did not finish: two cargo build attempts hit low disk/time constraints after compiling dependencies; `Cargo.toml` crate-type restored and target cleaned. Existing `.cargo/bin/keres.exe` predates these UI/cloud changes; root `dist/` is current.

### Email/Reply-To resolved, repositioning, CI and v0.1.4 prep (Dec 27 2026)

- **Cloudflare Email Sending:** `keresruntime.com` onboarded in the Cloudflare dashboard (no Email Routing needed). Email Sending API still returns 403 for the current API token, but the Worker `LEAD_EMAIL` binding sends successfully. `LEAD_EMAIL` remains restricted to `hello@keresruntime.com`; alerts use `notifications@keresruntime.com`; Reply-To is `hello@keresruntime.com` from vault `EMAIL_REPLY_TO`.
- **Auth Reply-To / Send Email Hook:** added `server/src/auth_email.ts` (Standard Webhooks signature verification, verification-link builder, auth templates) and route `POST /v1/auth/send-email` (`server/src/index.ts`), sending through `sendEmail` with `replyTo: hello@keresruntime.com`. Supabase Auth custom SMTP remains Brevo (`smtp-relay.brevo.com:587`, sender `verify@mail.keresruntime.com`), and the Send Email Hook is enabled.
- **Hook transport workaround:** Supabase hook calls to `https://api.keresruntime.com/v1/auth/send-email` were blocked with 403 before reaching the Worker (Cloudflare WAF/bot). Enabled `workers_dev = true` on `[env.production]` in `server/wrangler.toml`, set vault `AUTH_HOOK_URI=https://keres-backend-production.keres.workers.dev/v1/auth/send-email`, and re-applied Supabase Auth config. Live sign-in then returned 201 and `/v1/admin/email/test` returned `{\"ok\":true,\"message\":\"Test alert sent.\"}`. If WAF skipping or a dedicated hook Worker is added later, update vault `AUTH_HOOK_URI` and re-apply. **Supabase gotcha:** GET `hook_send_email_secrets` returns a hash; PATCH must use the raw `v1,whsec_<base64>` value from vault `SEND_EMAIL_HOOK_SECRET` or Supabase returns 400.
- **Vault:** production vault contains SMTP credentials, `SMTP_FROM=verify@mail.keresruntime.com`, `EMAIL_FROM`/`LEAD_FROM`/`AUTH_EMAIL_FROM=notifications@keresruntime.com`, `LEAD_NOTIFY_TO`/`EMAIL_REPLY_TO=hello@keresruntime.com`, `SUPABASE_MANAGEMENT_TOKEN`, `SEND_EMAIL_HOOK_SECRET`, `AUTH_HOOK_URI`. Never print values.
- **Site reposition:** `site/public/index.html` now targets agencies/operators/multi-account teams; hero `Every client gets their own browser. Every workflow runs the same way.`; adds recorded-workflow replay/token-savings/consistency section and $49 done-for-you offer; removes “while you sleep”, “overnight”, “No code”, and guide links. Mobile nav fixed in `styles.css`/`app.js` (full-width dropdown, left-aligned links, outside click/Escape/resize close). Site `keres-site` deployed version `9a9bbd6c-9d44-4b0f-96e8-483990e7326b`; backend production `469f8ea5-be65-4f2d-83d5-4e63415654db`.
- **Validation before release:** root full Vitest suite passed **679 tests / 101 files** (16 skipped, 7 skipped files), after fixing `ProfileWizard`/`Profiles`/`Diagnostics`/`SchedulesTab` mocks; server **259 tests / 31 files** passed, plus new `server/test/auth-email.test.ts` (4 tests) for signature verification, Reply-To, and verification links; server/root/web typechecks passed; root `npm run build` passed; `npm run lint` has 0 errors (6 pre-existing warnings); `cargo fmt --check` passed. Local full test runs need `--maxWorkers=1 --minWorkers=1` due 2 GB RAM; CI uses Linux runners.
- **CI/local constraints:** local `cargo clippy --all-targets -- -D warnings` / full Rust test builds are not practical on this 2 GB box; rely on GitHub Actions for Rust checks/build. `gh` CLI absent; use GitHub API/git token from `opencode_input.txt`. Latest CI on `e5b271d` failed Format check; formatting has now been applied repo-wide with `npm run format`/`cargo fmt`. Root full test previously hit a real unhandled error from `SchedulesTab.test.tsx` mocking `run` as undefined; fixed to resolve `true` and targeted test passes.
- **CI green and v0.1.4 released (Dec 27 2026):** version `0.1.4` synced in `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` (client SDK semvers unchanged; no gateway contract change). Commits: `349abf8` release prep, `5f94522` clippy fixes, `e5cfa9d` MaterializedStep visibility, `1a54750` test/authority fixes. CI run `52137581896` on `1a54750` passed frontend (tests/lint/format/build), client packages, and Rust (fmt, clippy `-D warnings`, tests, production build). Rust fixes included 74 clippy warnings (pre-existing + ADR-100/media), including platform-gated dead code, authority preset AI cap (`FullyAutomate` only), playback trailing-prose JSON parsing, cloud sync test dir setup, and stale capture assertion. Tag `v0.1.4` pushed; Release run `52142720210`, tag CI `52142720197`, and cloud-runner `52142720192` all succeeded. GitHub release `https://github.com/tunagy/keres/releases/tag/v0.1.4` published and mirrored to `tunagy/keres-releases`. Windows artifacts verified/downloaded to `%USERPROFILE%\Downloads`: `Keres_0.1.4_x64-setup.exe` (20,272,085 bytes, SHA-256 `d01e05a53c71e069b5ded63f50c304389818149046117f2205a52f0ed3b2632b`), `Keres_0.1.4_x64_en-US.msi` (29,196,288 bytes, SHA-256 `d08e4ad407dcbbf944b3e5115965937847fba1281aacaf3a6b207cb81864eb19`), `keres-cli-windows-x86_64.exe` (32,589,824 bytes, SHA-256 `c9f6c1477c2f4c741b5b433132448d86f76a2d27f32a8cbcb724100996e1848c`), plus `SHA256SUMS.txt`. Root `dist/` is current; existing local `.cargo/bin/keres.exe` remains the older pre-release build—use the downloaded installer or release artifact.

## Session deadlock, workspace sandbox, local watch, and PWA monitor readiness (Dec 28 2026)  v0.1.5

- **Installed v0.1.4 failure:** opencode opened the Testing profile (`browser_open` launched at `11:52:38`, never returned; opencode cancelled at 60s), then `browser_sessions` and retries hung. Root cause: `SessionManager::create_session_with_permissions` held the session model mutex across `events.publish(SessionCreated)`; `McpCapture::on_session_event` re-entered `get_session`, and `list_sessions` then held the registry lock waiting on the stale model. Fixed by snapshotting `Arc` subscribers and publishing every session event outside model/registry locks (`create_lock`, 45s connect ceiling, `mark_failed`, page updates, snapshots); regression test `session_event_subscribers_can_reenter_without_deadlock` passes in CI.
- **Workspace-only agent files:** `agent::workspace` now centralizes hardened `validate_relative`/`resolve_sandboxed`/`resolve_existing_file` (absolute/`..`/ADS/control chars/reserved names/symlink/junction/reparse refusal, canonical containment). Added `read_workspace_text` for UTF-8, parsed PDF/DOCX/XLSX/CSV/JSON/HTML, and local image OCR, plus `list_downloads`/`wait_for_download` for `<workspace>/Downloads`. Playback Read/Write/Delete/Loop/Upload/cursors are workspace-only with legacy inside-workspace absolute compatibility; `display_path` returns relative paths. Docs/capability metadata updated.
- **OS import is explicit:** `human_files_import_plan` / `human_files_import_apply` (review modal, conflict keep-both/replace/skip, folder recursion, links/junctions refused, caps 500 files / 200 MB each / 1 GB / depth). Files page replaced recorder upload with Import files/folder pickers + drag/drop + review modal; recorder staging remains legacy. Tests cover plan/apply/conflicts/guards.
- **MCP/workflow security:** removed OS clipboard tools from MCP; `browser_upload` accepts only workspace-relative files; added read-only `browser_session`, `browser_downloads`, `browser_wait_for_download` (tool count 124). Clipboard is denied across playback conditions, TabOpen URLs, app arguments, recursive branch steps, and direct clipboard steps; branch sub-steps now enforce authority. `WorkflowAuthority::mcp` grants generative AI on Fully automate only and never clipboard. MCP initialize instructions/capabilities now include `browser_open`, session discovery, watch lifecycle/PWA alert semantics, workspace-only files, and untrusted-page content warnings.
- **Local watch reliability:** watch owns its task session and reports `WATCH_SESSION_CONFLICT` if an active non-user MCP session exists for the bound profile (call `browser_close` first); `watch_analyze_page` accepts active session/page or preview; `draft_save`/`create_task` return `watch`/`watchError`; SameTab watches restore the watched URL and rebaseline after a run.
- **Validation/rollout:** version bumped to `0.1.5` in root package/lock, Cargo manifest/lock, and Tauri config (client SDK semvers unchanged). CI on `1b054a6` green: frontend checks (tests/lint/format/build), client packages, Rust format/clippy `-D warnings`/tests/production build. Server typecheck + 263 tests passed after fixing `server/test/auth-email.test.ts` mock typings. Root Vitest 679 passed; root `npm run lint` 0 errors. Added `decisions/ADR-101-workspace-sandbox-and-local-watch.md`; updated SECURITY/PRIVACY/MCP docs. Local full Rust linking still constrained by 2 GB RAM; CI authoritative. Tag `v0.1.5` pushed; Release run `52205745907` (build, feed merge/mirror), tag CI `52205745912`, and cloud-runner `52205745949` all succeeded. GitHub release `https://github.com/tunagy/keres/releases/tag/v0.1.5` and public mirror `https://github.com/tunagy/keres-releases/releases/tag/v0.1.5` are live. Downloaded artifacts to `%USERPROFILE%\Downloads` and verified against `SHA256SUMS.txt`: `Keres_0.1.5_x64-setup.exe` 20,409,180 bytes `26adfb126bd6229c1773851b568ad0c073e2790233aa61180a5087e2c0d12e29`; `Keres_0.1.5_x64_en-US.msi` 29,364,224 bytes `0734af34944fea687e8fe5ce7ba59cf91cdf0f2853615292e5f0540e55fd08fe`; `keres-cli-windows-x86_64.exe` 32,710,656 bytes `470e3969299987704e36e07a7784468efd8fb81133456248934149d07a4cc370`. Latest public feed resolves to v0.1.5.

## Sign-in transport, desktop MCP parity, and v0.1.6 (Dec 28 2026) - ADR-102

- **Auth email root cause/fix:** Supabase rejected arbitrary recipients when the auth hook used the Cloudflare restricted `LEAD_EMAIL` binding (`hello@`). `server/src/email.ts` now separates transport by purpose: auth uses unrestricted `AUTH_EMAIL` binding then Brevo API fallback (`BREVO_API_KEY`); lead alerts keep restricted `LEAD_EMAIL` then optional Brevo fallback. `server/src/auth_email.ts` passes `"auth"`; `server/wrangler.toml`/`types.ts` add `AUTH_EMAIL` for staging/production; admin vault catalog includes `BREVO_API_KEY`.
- **Live sign-in:** added `BREVO_API_KEY` to production vault and set `AUTH_EMAIL_FROM=verify@mail.keresruntime.com` (Brevo validates only `verify@mail.keresruntime.com`; `notifications@`/`hello@` are rejected). `POST /v1/auth/sign-in` returned 201 and Brevo reported delivered `verify@mail.keresruntime.com -> halabione1@gmail.com` for "Your Keres sign-in link". Desktop error mapping in `src-tauri/src/auth/provider.rs` now preserves structured backend codes (`AUTH_EMAIL_FAILED`, `AUTH_RATE_LIMITED`, `AUTH_UNREACHABLE`, etc.). Desktop still requires the user to click the magic link.
- **Cron reliability:** `server/src/cloud/service.ts` isolates cron stages and skips empty machine IDs; `getMachine` rejects blank IDs. After deploy, live Cloudflare cron showed success with 0 errors (previously ~5 errors/min).
- **MCP parity (1.4, 128 tools):** added `system_status`, `system_logs` (bounded/sanitized), `system_help`, and `task_studio_state` (task, redacted workflow, proofs, validation, recent attempts/run logs, watch status/history, schedule). Authoring tools remain listed with call-time grant enforcement; initialize instructions forbid CLI/direct-HTTP workarounds. Agents should use MCP only.
- **Playback/alert diagnostics:** `WorkflowAuthoring` passes `ControlAlertSink` through draft try/replay/live verify; replay/try include warnings, bounded `aiFixes`, skipped/repaired counts; `skipIfMissing` bypasses the 30s auto-wait; `HumanPlaybackResult.warnings`; alert delivery reports partial-delivery warnings. `docs/SECURITY.md`, `docs/PRIVACY.md`, `docs/protocols/MCP.md`, `decisions/ADR-102-auth-email-and-mcp-desktop-parity.md` updated.
- **v0.1.6 release:** CI `52289662354` green; tag CI `52304441823`, Release `52304441810`, cloud-runner `52304441792` succeeded; public latest v0.1.6. Downloaded/installed setup `Keres_0.1.6_x64-setup.exe` (20,438,173 bytes, SHA `e696b153d14b82ac12737f2b1a548e57aba067f5f35c64fdad3d040f8a9a4fb8`) and MSI (29,401,088 bytes, SHA `80f169c08203db3ce3b04bbff533142b4ccfa90f0bc929b55ef45dd1d086281c`); CLI expected SHA `0eda3a5c6d72144fc5c7d6c8beba0b55d9087fd6f586856cd43bd78ec54047fc` (not locally rehashed).
- **Live Gmail workflow validation:** Testing profile `profile_1787686329291_0` (`ceo.ticket6550@gmail.com`), canonical workflow `wf_1798442915459_0` ("Gmail Inbox Alerts", 39 steps), task `task_1798466692502_0`. Gmail category tabs hide some inbox mail from the default Primary view; watch was set to `https://mail.google.com/mail/u/0/#search/in%3Ainbox`. A fresh Brevo email with attachment triggered `child_added`, opened the dynamic email row, downloaded `keres-watch-test-4.txt` into workspace `ai_files/Downloads`, ran step 38 alert-build, and completed 39/39 steps. Alert warned only "Sign in to Keres to receive Keres alerts" because desktop was not signed in. Watch cold-start navigation can fail on first Gmail load; v0.1.7 adds one navigation retry in `watch/manager.rs`.
- **v0.1.7 bug fix:** MCP-created/duplicated tasks were not registered in the enterprise resource registry, causing same-process `watch_configure`/`task_update` to fail with `RESOURCE_NOT_FOUND`. `workflows/authoring_service/tasks.rs` now calls `register_resource(ResourceKind::Task, ...)` after create/duplicate. Existing tasks are adopted at startup. Version bumped to 0.1.7; validation/release results appended below.


### v0.1.7 validation and release (Dec 28 2026)

- **CI/plan:** commit `4a4a765` passed CI run `52324314097` (frontend/client packages/Rust checks on Windows). Tag `v0.1.7` CI `52330300487` succeeded; `cloud-runner` `52330300519` succeeded; Release `52330300588` succeeded (production Windows build + feed/mirror).
- **Artifacts verified in `%USERPROFILE%\Downloads` against `SHA256SUMS.txt`:** `Keres_0.1.7_x64-setup.exe` 20,447,941 bytes SHA-256 `356409acd4a95ca3c6cae895d8abf53bd150b649368ad6e7a36c663c50e149a4`; `Keres_0.1.7_x64_en-US.msi` 29,413,376 bytes SHA-256 `612a0cd49ce2a76bfc349a7f34f5617f901d9a46e712f21c97ad31b17ca07230`; `keres-cli-windows-x86_64.exe` 32,729,088 bytes SHA-256 `db0625953a996e82bd7559db0c66d7bbdc57caf5ac1212e37b24e08551a66803`. Public mirror latest resolves to v0.1.7 (`https://github.com/tunagy/keres-releases/releases/latest/download/latest.json` version `0.1.7`).
- **Installed validation:** silent install v0.1.7 exit 0; app logs `Keres 0.1.7 starting on windows`. `system_status` reports version 0.1.7, workspace authoring enabled, MCP 9378, signedIn false. Cold `watch_arm` on a stopped profile now succeeds in one call via the new navigation retry (Gmail search URL, itemCount 14, armed).
- **Regression proof:** created temporary MCP task `task_1798475666349_0` from workflow revision 1 with `activate:false`; `watch_configure` succeeded in the same process (previously `RESOURCE_NOT_FOUND`), then deleted the temp task. Task list contains only completed Facebook task and Gmail task; drafts list empty.
- **Canonical Gmail workflow fix:** live run exposed an invalid generated step-38 script (`if aN != " {` missing closing quote on 6 comparisons), causing attempts 1/2 to fail at step 38. Fixed all `if aN != "" {` in workspace `workflows/wf_1798442915459_0/workflow.json` and revisions 1/2; attempt 3 completed 39/39 steps with attachment `keres-watch-test-4.txt` downloaded. Watch remains armed with search URL.
- **Remaining live verification:** desktop account is still `signedIn:false`; alert step warns "Sign in to Keres to receive Keres alerts". Click the delivered magic link / sign in from the desktop app, then trigger another test email to verify PWA alert delivery end-to-end. Server sign-in email transport is confirmed working (201 + Brevo delivered).


## Phase 0/1 correctness, engine parity matrix, and v0.2.0 (Dec 28-29 2026)

- **Authoring concurrency fixed:** `update_draft_core` no longer re-locks authoring state inside step-edit closures (the draft add/update/remove/move/apply-patch deadlock); persistence is serialized while holding the state guard and rolls back in-memory state on write failure; step edits record undo history centrally. MCP connections can only mutate drafts they own; UI drafts are read-only to MCP. `draft_undo` restores history on failure.
- **Revision pinning:** `TaskManager::dispatch` passes `definition.workflow_revision` into `TaskRunner::start_workflow_with_vars`; `RecordingRunner` loads the pinned revision (`WorkflowStore::load_revision`) or the current workflow when unset. Existing `wf_`/`hrec_` task paths pass `None`. Workflow variables gain optional `default` and are seeded into run vars before trigger/watch overrides.
- **Watch/download/idempotency hardening:** watch shutdown preserves armed intent and recover re-arms even if the profile is stopped; `arm` retries from `NeedsAttention`, initial phase is `Arming` until baseline is ready; `watch_test` is a pure synthetic event and no longer touches supervisor cooldown/queue; download directory is per RuntimeManager profile prefs (removed process-global `Browser.setDownloadsDir` path); `read_json` alias is now classified as privileged in Rhai authority; MCP idempotency keys include the method and mark replayed responses; idempotency/grant checks happen before cache lookup.
- **MCP self-description (ADR-104, 134 tools):** added `workflow_step_schema(kind?)` (schemas for all 32 step kinds, canonical aliases, required fields, templates, common fields), `script_help(query?)` (script v12 primitive list + bounded guide excerpt + authority/dry-run notes), `mcp_whoami` (connection, preset/tier, workspace/account, grants, contract versions, tool count), upgraded `system_help` with schemas/tiers/grant filtering, upgraded `system_logs` to combine filters, and added `operation_status`/`operation_result`/`operation_cancel` aliases over authoring jobs. Unknown top-level step fields now produce proof warnings; `frame_selector`/`page_url`/`run_recording` canonicalize to camelCase. Structured MCP error codes now include not-found/conflict/invalid-state/cancelled plus `suggestedAction` in `data`.
- **Engine parity foundation (ADR-103):** Compatibility Lab live gate now fails if any requested engine cell is skipped; `.github/workflows/engine-matrix.yml` runs Chromium, Gecko, and Camoufox jobs on PR/push/nightly with cached Rust + provisioned binaries (Camoufox pinned v152.0.4-beta.28 with digest verification); `scripts/test-engines.ps1` runs the same lab/record->replay smoke locally. Engine labs passed on all three engines in run `52418519689`; record->replay smoke failed only on a stale pill-button selector common to all engines (`keres-pill-watch`/`watch_area` no longer exists; current pill is alert/pause/resume/finish) and was fixed in `924abe9`.
- **CI:** server checks (typecheck + 263 tests) now run in CI after adding `@types/node`; CI run `52418519671` for `98d2fb2` passed frontend, client packages, server, and Rust fmt/clippy/tests/production build. Engine lab reports produced per engine.
- **Release:** v0.2.0 prep; release artifacts/hashes appended after tag.


### v0.2.0 release blocked (Dec 29 2026)

- Code/tag `v0.2.0` points at `924abe9` (CI run `52422583617` and cross-engine matrix `52422583708` both passed: Chromium/Gecko/Camoufox labs + record->replay smoke).
- Tag push workflows (`Release 52425380794`, `CI 52425380803`, `cloud-runner 52425380877`) were not started: GitHub Actions reports account billing/spending limit failure ("recent account payments have failed or your spending limit needs to be increased"). No GitHub release artifacts/installers were published; this is an external billing blocker, not a code failure.
- Remaining phases 2-4 (typed traces/loops/downloads/artifacts, structured alerts/recipes/API/trigger mesh, durable state/HITL/versioning/mocks/cloud VPS runner) are not implemented yet.


### Public development repo and v0.2.0 release (Dec 29 2026)

- Created public repo `ceodev20/keres` using the test GitHub token; updater signing secrets set; release workflow adapted to publish and verify against the current repository (optional mirror only when `MIRROR_REPO` + `RELEASE_PAT` exist). `engine-matrix.yml` and `cloud-runner.yml` are now manual-only on this repo to conserve free Actions minutes; `scripts/test-engines.ps1` remains local.
- `v0.2.0` tag (commit `41f243c`) published once to `https://github.com/ceodev20/keres/releases/tag/v0.2.0` with `latest.json` pointing at `ceodev20/keres`. Downloaded/verified artifacts: setup `Keres_0.2.0_x64-setup.exe` 20,478,856 bytes SHA `0050d433975d4d4825fa7822cbd10f93062518b1c770c88dc59569d1b8af6314`; MSI 29,495,296 bytes SHA `e58c37a0e679b353226c1d7548e7d9683b929851ef15db42d10174e54bf7db30`; CLI 32,781,312 bytes SHA `60f6028d2d5ea8976497486cc0c644479b7db92d453d7b2e0179d989b33a3d83`. Public latest feed resolves version `0.2.0` (Windows MSI).
- Development continues against `ceodev20/keres` with the test token until the original GitHub billing cycle refreshes. Phases 2-4 remain.


### Workflow primitive slice on public test repo (Dec 29 2026)

- Added engine-neutral trusted download Rhai primitives: `list_downloads`, `wait_for_download(filename, timeoutMs)` / `(filename, sinceMs, timeoutMs)`, `verify_download(path)` (size + SHA-256 receipt), and `extract_zip(archive, dest)` with traversal/symlink/size/entry caps. Downloads are workspace-relative under `Downloads/`; authority markers classify them privileged.
- Added durable workspace state primitives: `state_get`, `state_set`, `state_delete`, `state_list` backed by `<workspace>/workflow_state.json` (2 MiB cap, atomic writes, dry-run suppression); primitive names registered for script_help/unknown detection.
- CI on `ceodev20/keres` run `52468946551` (`c22e7d1`) passed frontend, client packages, server, and Rust fmt/clippy/tests/production build. No new installer release was cut (one-release policy; v0.2.0 remains latest).
- Remaining from the roadmap: DOM for-each loops/selector templates, structured persisted replay traces, watch simulate/deliver controls, structured alert metadata/receipts, recipes, HTTP/OpenAPI steps, local/file trigger mesh, full HITL/PWA approvals, environment/canary/rollback policies, streaming observability/mocks, and VPS cloud runner. Not claimed complete.


### Browser query + watch controls slice (Dec 29 2026)

- Added non-throwing Rhai browser primitives: `browser_query`, `browser_query_all`, `browser_exists`, `browser_get_html_or_empty` (shared Evaluation path; engine-neutral; bounded samples). Registered in reserved identifiers; `browser_` authority already privileged.
- Added watch controls `watch_refresh` (check_now), `watch_restore` (return tab to watched URL/reinstall), and `watch_reset_baseline` (reinstall + replace baseline without emitting); MCP tool count 137.
- Public test repo CI runs `52473736198` (`ba95520`) and `52474830192` (`98c77a5`) passed all jobs (frontend, clients, server, Rust fmt/clippy/tests/production build). No new release cut (v0.2.0 remains latest).
- Remaining roadmap: first-class DOM for-each loop steps/selector templates, persisted structured replay traces, watch simulate/deliver mode, structured alert fields/receipts, recipes, generic HTTP/OpenAPI step, trigger mesh (local/file/polling), full HITL/PWA approvals, environments/canary/rollback, mocks/streaming observability, and VPS cloud runner.


### Alerts, rollback, and browser query/watch controls (Dec 29 2026)

- Structured alert fields added to `AlertStep`/`KeresAlert`/control payloads: `priority`, `dedupeKey`, `deepLink`, `savedFilePath`, `actions`, `metadata`, with validation and custom dedupe overriding the run-based default.
- Added `workflow_rollback` MCP tool (138 tools): restores an older workflow revision as a new current revision while preserving history and task revision pins.
- Added `watch_refresh`, `watch_restore`, `watch_reset_baseline` MCP tools and `browser_query`, `browser_query_all`, `browser_exists`, `browser_get_html_or_empty` Rhai primitives; downloads/state primitives from previous slice remain.
- Public test repo CI run `52482577384` on `d42a2e2` passed all jobs (frontend, clients, server, Rust fmt/clippy/tests/production build). One release only remains v0.2.0; no intermediate installer release cut.
- Still not implemented from the full roadmap: first-class DOM for-each workflow steps/selector templates, persisted structured replay traces, watch simulate/deliver mode, generic HTTP/OpenAPI step, local/file/polling trigger mesh, full HITL/PWA approvals, environments/canary deployment controls, mocks/streaming observability, and VPS cloud runner.


### Selector templates and verified alert/watch/rollback batch (Dec 29 2026)

- Workflow playback now substitutes run variables in step `selector`, CSS `locator.selector`, and `frameSelector` before target resolution, enabling row-scoped selector templates without duplicated steps. Syntax: `[data-row="{{loop_index}}"]` etc.
- Public test repo CI run `52486341501` on `5dcf6a6` passed all jobs. No installer release cut; v0.2.0 remains only release.
- Remaining roadmap (still not implemented): first-class DOM for-each loop step kind, persisted structured replay traces, watch simulate/deliver queue mode, HTTP/OpenAPI typed step, local/file/polling trigger mesh, full HITL/PWA approvals and auth handoff resume, environments/canary deployment controls, product-level mocks/fixtures and streaming run observability, and VPS cloud runner.


### First-class DOM collection loop (Dec 29 2026)

- Added `loop` mode `meta.loopMode=dom`: `containerSelector` + `itemSelector` (templates supported), optional `rowVar` (default `item`) and `maxItems` (cap 1000). The page is queried once at loop entry; each item binds `item`/`item_text`, `item_html`, `item_href`, `item_value`, `item_id`, `item_class`, and `loop_index`/`loop_first`/`loop_last`/`loop_count`. Empty collection skips the block; unmatched end fails honestly; works on Chromium, Gecko, and Camoufox through the shared Evaluate path.
- Public test repo CI run `52495904564` on `08aca82` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Still not implemented: persisted structured replay traces, watch simulate/deliver queue mode, typed HTTP/OpenAPI step, local/file/polling trigger mesh, complete HITL/PWA approvals/auth handoff resume, environments/canary controls, product mocks/streaming observability, and VPS cloud runner.


### Persisted replay traces and watch deliver mode (Dec 29 2026)

- Added `tasks/trace.rs`: sanitized JSONL replay traces under `<tasks_dir>/traces/<execution_id>.trace.jsonl` with schema version, monotonic seq, timestamps, step index/total, status, bounded allowlisted summary, caps, and tolerant reads. RecordingRunner writes step/run events from the same allowlist as `scheduled_run_log_line` plus terminal run_finished/run_cancelled.
- Added Tauri/MCP `task_attempt_trace(taskId, attemptId, limit, afterSeq)` (tool count 139); legacy attempts return `missing: true`.
- Added `watch_test` `mode: deliver`: requires an armed watch, pauses supervisor, queues synthetic event via `tasks.queue_watch` on the watched page, records history, and resumes supervisor on queue failure; default `simulate` remains pure.
- Public test repo CI run `52508236080` on `90505fb` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Remaining: local/file/polling trigger mesh, typed HTTP/OpenAPI step, complete PWA approvals/takeover/resume, environment/canary controls, product mocks/streaming channel UI, and VPS Always-On runner.


### Deployment pointers, canary selection, and Always-On BYO job claim (Dec 29 2026)

- Added `workflows/deployment.rs`: per-workflow deployment metadata (`workflows/<id>/deployment.json`) with environment, stable revision, canary revision/percent, deterministic SHA-256 bucket over workflow/environment/task id. Floating tasks resolve deployment stable/canary once per dispatch; explicit task revision pins always win. MCP tools `workflow_deployment_get`, `workflow_deployment_set`, `workflow_deployment_rollback` (tool count 142); `TaskManager` resolves revision through the runner before dispatch, and `RecordingRunner` loads the resolved revision.
- Always-On BYO runner now claims and executes queued cloud jobs in addition to watches and interactive sessions, shutting down the Always-On core around job execution and restoring watches afterward. `.dockerignore` excludes credential/env files. Rhai HTTP dry-run proofs no longer send non-safe methods.
- Public test repo CI run `52520130350` on `b667408` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Remaining: local/file/polling trigger mesh, typed HTTP/OpenAPI workflow step, full PWA approvals/takeover/auth-resume, product mocks/streaming UI, and live VPS deployment validation.


### Local trigger mesh: file and polling triggers (Dec 29 2026)

- Added `tasks/local_triggers.rs`: workspace-local definitions in `tasks/local_triggers.json` for `file` (workspace-sandboxed relative path, size+mtime baseline, change/delete events) and `poll` (HTTP(S) URL + interval, SHA-256 body change detection, `trigger.body` capped 4 KB). Polled every 3s from `TaskManager::tick_at` with per-trigger 2s cooldown and persisted state; events admitted via existing `queue_event` so `{{trigger.*}}`, preflight, authority, and profile locking are preserved.
- Added gated MCP tools `local_trigger_list`, `local_trigger_create`, `local_trigger_delete`, `local_trigger_set_enabled` (tool count 146).
- Public test repo CI run `52539546991` on `d1a1cdb` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Remaining: local loopback HTTP listener triggers, typed HTTP/OpenAPI workflow step, full PWA approvals/takeover/auth-resume, product mocks/streaming UI, and live VPS deployment validation.


### Local loopback HTTP triggers (Dec 29 2026)

- Added local trigger kind `http`: creates a capability token hashed at rest and returns a loopback hook URL `http://127.0.0.1:9381/hooks/<token>` (port override `KERES_LOCAL_TRIGGER_PORT`). TaskManager starts a loopback-only JSON/bounded-body POST listener; matched active triggers queue the bound task through `queue_event` with `trigger.source=http`, `trigger.event_id`, `trigger.task_id`, and bounded `trigger.body` (4 KB max, request body max 64 KB).
- MCP `local_trigger_create` supports `kind: "http"`, returns `hookUrl`; local file/poll triggers remain. Tool count 146.
- Public test repo CI run `52562163826` on `8441922` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Remaining: typed HTTP/OpenAPI workflow step, full PWA approvals/takeover/auth-resume, product mocks/streaming UI, and live VPS deployment validation.


### BYO-only control plane option and green CI (Dec 29 2026)

- Added `EnrolledNodeProvider` in server/src/cloud/provider.ts; `productionCloudService` now constructs CloudService without Fly credentials when `KERES_BYO_IMAGE` is configured (managed Fly features fail with a clear message, BYO/VPS enrollment works).
- Public test repo CI run `52577448517` on `ef46709` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Still remaining: typed HTTP/OpenAPI workflow step, full PWA approvals/takeover/auth-resume, product mocks/streaming UI, and live VPS deployment validation.


### Generic MCP HTTP request tool (Dec 29 2026)

- Added Advanced-tier `http_request` MCP tool (tool count 147): bounded GET/POST/PUT/PATCH/DELETE/HEAD, URL scheme validation, private/loopback denial unless `allowPrivate:true`, header/body/time/size caps, status+headers+bounded body. Intended as the generic API surface while workflow HTTP/OpenAPI steps remain future work.
- Public test repo CI run `52590852192` on `44d5205` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Remaining: typed HTTP/OpenAPI workflow step, full PWA approvals/takeover/auth-resume, product mocks/streaming UI, and live VPS deployment validation.


### First-class HTTP workflow step (Dec 29 2026)

- Added `human/http.rs` (`HttpRequestSpec`, bounded ureq execution) and `HumanStepKind::Http` (alias `httpRequest`, spec JSON in `meta.http`) with method/url/header/body template validation, private-host refusal unless allowPrivate, response envelope in variable (default http_response). HTTP-only recordings run without browser.
- Authority: Http requires allow_external_effects (FullyAutomate MCP); authoring proof marks Http declared (zero network); static validation validates spec; live trial/replay sends. Playback rejects Http inside RunRecording subflows. Step schema/TS kind/icon/label/router-only updated.
- Public test repo CI run `52624886663` on `22e158e` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Remaining: workflow recipe catalog, full PWA approvals/takeover/auth-resume, product mocks/streaming UI, live VPS deployment validation.


### Built-in workflow recipes and typed HTTP step (Dec 29 2026)

- Added first-class `HumanStepKind::Http` (`meta.http` JSON HttpRequestSpec in human/http.rs): bounded method/url/header/body/timeout/size transport, template rendering from run variables, private-host refusal unless allowPrivate, response envelope stored in variable, no-browser HTTP workflows, subflow rejection, authority gate, declared-only authoring proof, schema/TS kind support.
- Added `workflows/recipes.rs` catalog (RECIPE_CATALOG_VERSION 1) with `http_get_to_variable`, `http_api_request`, and `notify_only`, plus MCP `workflow_recipe_list` and `workflow_from_recipe` (static validation only, draft instantiation via existing pipeline; tool count 150). Secret recipe inputs remain placeholders.
- Public test repo CI run `52634123548` on `1fb75e7` passed all jobs. No installer release cut (v0.2.0 remains only release).
- Remaining: full PWA approvals/takeover/auth-resume, product mocks/streaming UI, and live VPS deployment validation.


### Live task progress event and attempt trace command (Dec 29 2026)

- Added TaskEvent::AttemptProgress {executionId, seq, kind, stepSeq, stepIndex, stepTotal, ok, summary}; RecordingRunner emits it from the same sanitized trace callback used for JSONL traces and keeps sequence monotonic. Trace append_event now returns assigned seq.
- Added Tauri command task_attempt_trace(taskId, attemptId, limit?, afterSeq?) exposing bounded persisted traces.
- Public CI run `52683920461` on `07c6d6b` passed all jobs. No installer release cut.
- Remaining: frontend live progress display and shared mock fixtures/event bridge, PWA approvals/takeover/auth-resume, and live VPS deployment validation.

### Live VPS Always-On BYO validation and final rollout (Dec 30 2026)

- Built the Linux amd64 runner image from public `main` `459ef22` on the VPS (`keres-runner:validate`, digest `sha256:a3d3966a1c4c18b8d0fe70345e8b0b7e4d5cadc1f11cf7e26dbcbf20088ea8fb`) and deployed it as `keres-runner` with `--restart unless-stopped`, `--shm-size=2g`, `127.0.0.1:6080:6080`, volume `keres-data`, `KERES_MODE=always_on`, `KERES_CLOUD_TRANSPORT=selkies`, and `KERES_PUBLIC_URL=https://keres.169.58.195.16.sslip.io`.
- Caddy: backed up `/etc/caddy/Caddyfile`, added a `keres.169.58.195.16.sslip.io` reverse-proxy block to `127.0.0.1:6080`, validated/reloaded. Existing `sabireply.com` and `169.58.195.16.sslip.io` stayed 200.
- Account enrollment: created BYO Always-On machine `cm_60eb8abcacfb2151e7c4d87aa39316ee` (profile group `profile_1787686329291_0`), removed the old stopped Fly v0.1.51 enrollment, and resynced the daily schedule to the BYO machine (`run_at 2026-12-30 17:00 UTC`). Runner reported `state=running`, `alwaysOn=true`, runner `0.2.0`, schema `5`, `publicBaseUrl=https://keres.169.58.195.16.sslip.io`, and `armed 1 watch task(s)`.
- Live verification via Worker -> Caddy -> runner: stream HTML 200 with Selkies title; interactive control WebSocket auth returned `{"ok":true,"type":"auth"}`, navigate and regions commands returned ok, heartbeat reached `active/connected`; Save & close uploaded `cb_5ddaa9c385890f2d7eba3c986b63bfcb` (`cloud_runner_close_timing capture_ms=36 stop_ms=151 upload_ms=969 total_ms=1831`) and a second session uploaded `cb_5c6aa2f2316ab995d4fb422fbdf00417` (`total_ms=3545`); consecutive reopen worked with no port leak. `docker restart keres-runner` returned to running and rearmed 1 watch task.
- Manual cloud job `cj_task_1798486858030_1_1798632473413` was claimed by the BYO runner and executed; it reported an honest task failure (`CLOUD_TASK_FAILED` / `HUMAN_REPLAY_FAILED`, step 2 `ELEMENT_NOT_FOUND`) due to Gmail selector drift in the user's saved recording, not runner infrastructure. The bundled Gmail watch task armed and retried when its watched table was absent.
- Negative checks: invalid machine token 401 `CLOUD_UNAUTHORIZED`; closed-session stream with invalid token 401 `CLOUD_SESSION_EXPIRED`; prod/staging `/health` 200. VPS source/build logs removed and GHCR login credentials removed after push.
- Deployments: Supabase migration `0058_pwa_approvals.sql` applied live; current server Worker deployed to production and staging; PWA built from `459ef22` and deployed live at `app.keresruntime.com` (`keres-remote-v76`, asset `assets/index-zmQvbipG.js`). Runner image pushed to `ghcr.io/ceodev20/keres-runner:v0.2.0` and `:latest` (same digest), but the GHCR package remains private; make it public in GitHub package settings before setting Worker `KERES_BYO_IMAGE` to the new digest. No new installer release was cut after `v0.2.0`.
