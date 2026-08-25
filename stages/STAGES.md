 Keres — STAGES

Version: 1.4
Date: August 2026
Purpose: Keres development roadmap and architectural sequence

---

1. Development Philosophy

Keres is a browser runtime and autonomous agent platform.

It is not primarily a browser-engine project.

Keres should:

- Reuse mature browser infrastructure where practical.
- Keep Chromium and Gecko behind replaceable engine adapters.
- Avoid unnecessary engine forks.
- Own profiles, runtime orchestration, sessions, automation, agents, tasks, permissions, outputs, and UX.
- Prefer choices over configurations.
- Hide technical complexity by default.
- Expose advanced controls progressively.
- Keep desktop, CLI, server, and cloud execution on shared runtime contracts.
- Keep agents above the browser runtime.
- Keep task definitions independent of execution environments.
- Keep output generation independent from notification delivery.
- Make profiles portable where technically and securely possible.
- Never promise universal "undetectability".
- Design for enterprise-grade reliability, security, auditability, and visual quality.

---

2. Core Product Principle

«Simple by default. Powerful when requested. Technical only when necessary.»

Keres should expose decisions, not implementation details.

Instead of exposing:

Canvas:
WebGL:
Fonts:
MediaDevices:
HardwareConcurrency:
Client Hints:

Keres should normally present:

Browser Identity

○ Balanced
○ Privacy-focused
○ Custom

The user makes a choice.

Keres determines the underlying configuration.

Advanced users may access the underlying controls, but ordinary users should never need to understand the implementation.

---

3. Architectural Model

Keres consists of four major layers.

┌─────────────────────────────────────────────────────┐
│                  PRODUCTION PLATFORM                │
│ Security · Monitoring · Scale · Enterprise · Release│
├─────────────────────────────────────────────────────┤
│                 DISTRIBUTED PLATFORM                │
│ PWA · CLI · Server · Auth · Multi-user · Cloud      │
├─────────────────────────────────────────────────────┤
│                    AGENT PLATFORM                   │
│ Agents · Memory · Tasks · Scheduler · Connectors    │
├─────────────────────────────────────────────────────┤
│                   BROWSER PLATFORM                  │
│ Profiles · Sessions · Automation · MCP · Engines    │
│ Chromium · Gecko                                    │
└─────────────────────────────────────────────────────┘

Higher layers may consume lower-layer capabilities.

Lower layers must not become unnecessarily dependent on higher layers.

---

4. Central Runtime Architecture

Everything that controls Keres should ultimately use the same runtime contracts.

                    Keres Runtime
                         │
          ┌──────────────┼──────────────┐
          │              │              │
       Desktop          CLI           Server
          │              │              │
          └──────────────┼──────────────┘
                         │
                        PWA
                         │
                   Remote Control

The desktop application, CLI, PWA, agents, and server should not implement separate browser-control systems.

They consume Keres-owned APIs.

---

5. Agent Boundary

The agent system remains above the browser runtime.

Agent
  ↓
Agent Runtime
  ↓
Permission Engine
  ↓
Task Runtime
  ↓
Keres Automation API
  ↓
Session API
  ↓
Runtime API
  ↓
Engine Adapter
  ↓
Chromium / Gecko

An agent must not directly depend on:

- Chromium internals
- Gecko internals
- CDP
- BiDi
- Browser process internals
- Profile database
- Arbitrary filesystem access

The agent requests capabilities through Keres APIs.

---

BROWSER PLATFORM

The Browser Platform has already established the foundation required by the Agent Platform.

---

Stage 1 — Foundation

Build the Keres application foundation.

Deliverables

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

Exit Criteria

Keres launches successfully and the application foundation operates independently of browser-engine implementation.

---

Stage 2 — Core Runtime

Build the engine-independent runtime management layer.

Deliverables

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
- Resource management
- Runtime cleanup
- Runtime API

Exit Criteria

Keres can manage browser runtime lifecycles through a generic interface.

---

Stage 3 — Profile System

Build persistent isolated browser profiles.

Deliverables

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

Exit Criteria

Users can create and manage isolated profiles without depending on engine-specific implementation details.

---

Stage 4 — Chromium Engine

Integrate Chromium as the first production browser engine.

Deliverables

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
- Compatibility tests

Strategy

Reuse suitable Chromium infrastructure where technically and legally appropriate.

Keres should not maintain a Chromium fork unless a concrete requirement justifies the maintenance cost.

Exit Criteria

Keres can reliably launch and manage isolated Chromium profiles through the generic runtime architecture.

---

Stage 5 — Gecko Engine

Integrate Gecko as the second production browser engine.

Deliverables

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
- Compatibility tests

Strategy

Reuse suitable Gecko/Firefox infrastructure where technically and legally appropriate.

All third-party integrations require licensing and compatibility review.

Exit Criteria

Keres can reliably launch and manage isolated Gecko profiles through the same runtime architecture used by Chromium.

---

Stage 6 — Engine Architecture

Unify Chromium and Gecko behind a stable engine abstraction.

Deliverables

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

Architecture

Keres
  │
Engine Layer
  ├── Chromium
  │    └── CDP
  │
  └── Gecko
       └── BiDi

Exit Criteria

The rest of Keres operates without directly depending on Chromium or Gecko implementation details.

---

Stage 7 — Fingerprint Architecture

Build the browser identity and fingerprint consistency architecture.

Deliverables

- Fingerprint model
- Fingerprint seed
- Identity generation
- Identity persistence
- Browser/OS coherence
- Screen characteristics
- WebGL characteristics
- Canvas characteristics
- Font characteristics
- Locale
- Timezone
- Hardware characteristics
- Engine-specific fingerprint adapters
- Fingerprint validation
- Fingerprint regression testing

Principle

Keres should prioritize coherent, internally consistent browser identities rather than independently randomizing individual properties.

Exit Criteria

A profile has a deterministic identity that remains consistent across launches and is correctly represented by the selected engine.

---

Stage 7A — Engine-Level Fingerprint Hardening & Fork Integration

Establish controlled engine-level hardening and engine-variant support.

Deliverables

- Chromium hardening
- Gecko hardening
- Engine variant abstraction
- Compatible specialized engine integration where appropriate
- Manifest → engine configuration translation
- Hardening matrix
- Media capability consistency
- WebDriver behavior consistency
- Regression testing
- Fork strategy
- Patch management foundation

Principles

- No "undetectable" claims.
- No silent engine swaps.
- No uncontrolled randomization.
- Engine variants must be explicit.
- Changes must be measurable.
- Forks require clear product justification.

Exit Criteria

Engine variants and hardening behavior can be explicitly selected, tested, and regression-checked.

---

Stage 8 — Network Architecture

Build profile-level network management.

Deliverables

- Direct connection
- HTTP proxy
- HTTPS proxy
- SOCKS5 proxy
- Proxy authentication
- Per-profile proxy configuration
- Proxy testing
- DNS configuration
- Network state
- Network capability reporting
- Engine-specific network adapters
- Network isolation tests

Exit Criteria

Profiles can use independent network configurations without unintended cross-profile leakage.

---

Stage 9 — Session System

Build the browser session abstraction.

Deliverables

- Session lifecycle
- Session ownership
- Session permissions
- Page management
- Session events
- Session cleanup
- Task management foundation
- Reconnection handling
- Session health
- Runtime ↔ Session relationship

Architecture

Profile
  ↓
Runtime
  ↓
Session
  ↓
Pages / Contexts

Exit Criteria

Multiple profiles and sessions can operate concurrently with predictable lifecycle and isolation.

---

Stage 10 — Automation API

Build Keres's engine-neutral automation API.

Deliverables

- Navigation
- Locators
- Click
- Fill
- Type
- Keyboard
- Mouse
- Scroll
- Frames
- Wait conditions
- Screenshots
- Snapshots
- JavaScript evaluation
- Cookies
- Storage
- Downloads
- Network inspection
- Event handling
- Batch operations
- Task cancellation

Architecture

Automation API
      ↓
Session API
      ↓
Runtime API
      ↓
Engine Adapter

Exit Criteria

Application-level consumers can automate browsers without directly depending on CDP or BiDi.

---

Stage 11 — Native MCP

Make Keres natively accessible to AI systems.

Deliverables

- Native MCP server
- MCP transport
- Browser tools
- Profile tools
- Runtime tools
- Session tools
- Navigation tools
- Interaction tools
- Snapshot tools
- Screenshot tools
- Automation tools
- Tool discovery
- Permissions
- Authentication
- Session authorization

Exit Criteria

An MCP-compatible system can discover and operate Keres through authorized tools.

---

Stage 12 — Playwright Compatibility

Provide Playwright compatibility without making Playwright the Keres core.

Deliverables

- Playwright adapter
- Browser connection
- Context mapping
- Page mapping
- Locator mapping
- Navigation mapping
- Input mapping
- Screenshot mapping
- Event mapping
- Error translation
- SDK compatibility contracts

Exit Criteria

Common Playwright workflows can operate through Keres while Keres remains independent of Playwright internally.

---

Stage 13 — Compatibility & Detection Lab

Build comprehensive browser and identity regression testing.

Deliverables

- Browser compatibility tests
- Fingerprint consistency tests
- Web API tests
- Canvas tests
- WebGL tests
- Font tests
- WebRTC tests
- Browser behavior tests
- Automation-signal regression tests
- Cross-engine regression tests
- Version regression tests
- Compatibility snapshots

Principle

Testing measures observable behavior and consistency.

Keres does not promise universal invisibility or guaranteed bypass of third-party detection systems.

Exit Criteria

Engine, fingerprint, and automation changes can be regression-tested before release.

---

Stage 14 — Keres Experience System

Build the complete polished Keres desktop experience.

This stage covers:

- Browser UX
- Agent UX
- Task UX
- Scheduler UX
- Notification UX
- Design system
- Progressive disclosure
- Enterprise-grade interaction patterns

UX Principle

«Choices first. Configurations second.»

Simple Layer

Ordinary users primarily see:

Profiles
Agents
Tasks
Schedules
Activity
Notifications

Advanced Layer

Power users can access:

Engine
Network
Browser Identity
Permissions
AI Provider
Memory
Execution Limits

Developer Layer

Technical users can access:

Runtime
CDP
BiDi
MCP
API
CLI
Server
Logs
Deployment

Agent UX

The user should be able to:

- Create an agent
- Select an agent purpose
- Choose an AI provider
- Select a browser profile
- Set permissions
- Start/pause/resume an agent
- Review activity
- Approve sensitive actions
- Review history
- View results

The user should not need to understand:

- MCP
- CDP
- BiDi
- Tool schemas
- Agent loops
- Workers
- Queues
- Browser process internals

Exit Criteria

A non-technical user can use primary Keres workflows without encountering unnecessary technical configuration.

---

Stage 15 — Reliability & Performance

Optimize the browser platform and UX runtime.

Deliverables

- Startup optimization
- Runtime memory optimization
- IPC optimization
- Browser process optimization
- Snapshot optimization
- Concurrent runtime optimization
- Crash recovery
- Resource limits
- Diagnostics
- Performance benchmarks
- Long-running session tests
- UX performance testing

Exit Criteria

Keres remains responsive and predictable under realistic concurrent workloads.

---

Stage 16 — Security & Privacy Hardening

Harden the browser and application platform.

Deliverables

- Local security model
- MCP authorization
- Session authorization
- Filesystem access controls
- Secret protection
- Credential protection
- IPC validation
- Network security
- Update verification
- Dependency auditing
- Threat-model review
- Privacy review

Exit Criteria

Sensitive operations are authorized and protected.

---

Stage 17 — Updates & Distribution

Build reliable application and runtime distribution.

Deliverables

- Installers
- Code signing
- Application updates
- Chromium updates
- Gecko updates
- Runtime updates
- Rollback
- Release channels
- Version compatibility checks
- Runtime integrity verification

Exit Criteria

Users can safely install, update, rollback, and recover Keres.

---

Stage 18 — Enterprise Foundation

Build organizational capabilities.

Deliverables

- Organizations
- Teams
- Users
- Roles
- Permissions
- Shared profiles
- Profile locking
- Audit logs
- Central configuration
- Deployment controls
- Enterprise policies

Exit Criteria

Organizations can manage Keres across multiple machines.

---

BROWSER PLATFORM COMPLETE

At the completion of Stage 18, Keres has a stable Browser Platform.

The next stages do not rebuild the browser platform.

They build autonomous capabilities on top of it.

┌───────────────────────────────┐
│       BROWSER PLATFORM        │
│                               │
│ Profiles                      │
│ Runtime                       │
│ Chromium / Gecko              │
│ Fingerprints                  │
│ Network                       │
│ Sessions                      │
│ Automation API                │
│ MCP                           │
│ Playwright                    │
│ UX                            │
│ Security                      │
│ Enterprise                    │
└───────────────┬───────────────┘
                │
                ▼
       AGENT PLATFORM

---

AGENT PLATFORM

The architecture documents already define the contracts for the agent system.

The remaining stages implement and integrate those contracts.

There is intentionally no separate "Agent Core" stage that recreates architecture already established elsewhere.

The first agent stage connects the existing Browser Platform to the existing Agent Architecture.

---

Stage 19 — Agent Platform Integration

Connect the agent architecture to the completed Keres Browser Platform.

Primary Goal

Prove the complete agent-to-browser execution path.

AI Provider
     ↓
Agent
     ↓
Agent Runtime
     ↓
Permission Engine
     ↓
Task Runtime
     ↓
Keres Automation API
     ↓
Session
     ↓
Profile
     ↓
Browser Runtime
     ↓
Chromium / Gecko

Architecture Contracts

Implement against:

AGENT_ARCHITECTURE.md
AGENT_RUNTIME.md
AGENT_EXECUTION.md
AI_PROVIDER_ARCHITECTURE.md
AGENT_PERMISSIONS.md
TASK_ARCHITECTURE.md

Deliverables

- Agent entity integration
- Agent-to-provider binding
- Agent-to-profile binding
- Agent tool registry
- Keres automation tool adapter
- Agent execution context
- Browser capability exposure
- Tool authorization boundary
- Agent lifecycle integration
- Agent state persistence
- Agent activity events
- Execution cancellation
- Basic execution recovery
- Agent ↔ browser session management

First End-to-End Flow

User
 ↓
Create Agent
 ↓
Select AI Provider
 ↓
Select Profile
 ↓
Give Goal
 ↓
Agent Runtime
 ↓
Permission Check
 ↓
Automation API
 ↓
Browser
 ↓
Observation
 ↓
Agent Decision
 ↓
Action
 ↓
Result

Important Boundary

The agent must never bypass:

Permission Engine
Automation API
Session API
Runtime API

Exit Criteria

A user can create an agent and successfully execute a bounded browser task through the existing Keres Browser Platform.

---

Stage 20 — Agent Execution

Implement reliable autonomous execution.

Documents

AGENT_RUNTIME.md
AGENT_EXECUTION.md

Deliverables

- Agent loop
- Observation pipeline
- Context construction
- Reasoning cycle
- Tool selection
- Tool invocation
- Result processing
- Iteration control
- Completion detection
- Failure recovery
- Timeout handling
- Cancellation
- Execution state machine
- Maximum-step limits
- Resource limits
- Execution traces

Architecture

Goal
 ↓
Observe
 ↓
Build Context
 ↓
Reason
 ↓
Select Tool
 ↓
Permission Check
 ↓
Execute
 ↓
Process Result
 ↓
Observe Again
 ↓
Repeat

Exit Criteria

An agent can autonomously complete bounded tasks with predictable execution limits and recoverable failures.

---

Stage 21 — Agent Memory & Context

Implement controlled memory.

Document

AGENT_MEMORY.md

Deliverables

- Working memory
- Task memory
- Long-term memory
- Context management
- Retrieval
- Summarization
- Context compression
- Memory boundaries
- Retention policies
- Memory permissions
- Memory deletion
- Memory inspection
- Memory usage limits

Principle

Memory must be:

- Explicit
- Bounded
- Inspectable
- Permission-aware
- Deletable

Exit Criteria

Agents can maintain useful context without uncontrolled memory growth or hidden persistent state.

---

Stage 22 — Agent Permissions & Human-in-the-Loop

Implement user control over autonomous actions.

Documents

AGENT_PERMISSIONS.md
HUMAN_IN_THE_LOOP.md
AGENT_AUDIT_ARCHITECTURE.md

Deliverables

- Permission model
- Tool permissions
- Resource permissions
- Action approval
- Sensitive-action policies
- User confirmation
- Pause
- Resume
- Stop
- Escalation
- Approval requests
- Audit events
- Execution history

Architecture

Agent
 ↓
Requested Action
 ↓
Permission Engine
 ├── Allow → Execute
 ├── Deny  → Stop
 └── Ask   → Human

Exit Criteria

Users have meaningful control over autonomous execution and can intervene at any point.

---

Stage 23 — Task System

Implement the task abstraction.

Document

TASK_ARCHITECTURE.md

Deliverables

- Task model
- Task definition
- Task lifecycle
- Agent association
- Profile association
- Goal
- Instructions
- Schedule association
- Permission policy
- Output policy
- Task state
- Task queue
- Retry policy
- Timeout
- Cancellation
- Execution history
- Task result

Principle

A task describes:

«What should happen.»

It does not describe:

«Which machine must execute it.»

Exit Criteria

Tasks can be created independently from their eventual execution environment.

---

Stage 24 — Scheduler

Implement autonomous scheduling.

Document

SCHEDULER_ARCHITECTURE.md

Deliverables

- One-time schedules
- Recurring schedules
- Calendar-style schedules
- Time zones
- Task triggers
- Scheduler persistence
- Missed-run handling
- Retry handling
- Execution locking
- Scheduler events
- Schedule pause/resume
- Schedule history

UX Principle

Users should configure:

Run:
[ Every weekday ▼ ]

At:
[ 09:00 AM ]

Timezone:
[ Profile timezone ▼ ]

Not:

0 9 * * 1-5

Exit Criteria

Users can schedule autonomous tasks without understanding cron, workers, or queues.

---

Stage 25 — Output Architecture

Separate task results from delivery mechanisms.

Document

OUTPUT_ARCHITECTURE.md

Deliverables

- Output events
- Task results
- Execution summaries
- Error outputs
- Approval requests
- Output routing
- Output policies
- Delivery status
- Result persistence

Architecture

Agent
 ↓
Task Result
 ↓
Output Event
 ↓
Output Router

Exit Criteria

Agents produce structured results without knowing where those results will be delivered.

---

Stage 26 — Connector Architecture

Implement the connector framework.

Documents

CONNECTOR_ARCHITECTURE.md
NOTIFICATION_ARCHITECTURE.md

Deliverables

- Connector interface
- Connector registry
- Connector authentication
- Connector configuration
- Delivery
- Retry
- Failure handling
- Connector permissions
- Connector health
- Connector routing
- Delivery status
- Connector isolation

Architecture

Output Event
      ↓
Connector Router
 ├── PWA
 ├── Email
 ├── Webhook
 ├── Messaging
 └── Browser Connector

Exit Criteria

New output channels can be added without modifying the agent execution engine.

---

Stage 27 — Browser Connectors

Implement browser-based output destinations.

Document

BROWSER_CONNECTOR_ARCHITECTURE.md

Architecture

Agent
 ↓
Output Event
 ↓
Browser Connector
 ↓
Dedicated Receiver Profile
 ↓
Web Application

Principle

A browser connector is a connector implementation, not a special capability inside the agent runtime.

Exit Criteria

Keres can use approved browser-based services as output destinations while preserving profile isolation and credential boundaries.

---

Stage 28 — Agent Platform Integration

Integrate the complete autonomous-agent experience.

Complete Flow

User
 ↓
Agent
 ↓
Task
 ↓
Scheduler
 ↓
Agent Runtime
 ↓
Permissions
 ↓
Keres Automation API
 ↓
Profile
 ↓
Browser Runtime
 ↓
Result
 ↓
Output Event
 ↓
Connector
 ↓
Notification

Deliverables

- Complete agent workflow
- Agent dashboard integration
- Task dashboard integration
- Scheduler integration
- Memory integration
- Permission integration
- Output integration
- Connector integration
- Activity timeline
- Failure recovery
- End-to-end testing

Exit Criteria

Keres operates as a complete autonomous browser worker on desktop.

---

DISTRIBUTED PLATFORM

The Distributed Platform extends the same Keres runtime beyond the desktop.

---

Stage 29 — PWA & Remote Control

Build remote monitoring and control.

Documents

PWA_ARCHITECTURE.md
REMOTE_CONTROL_ARCHITECTURE.md

Deliverables

- PWA dashboard
- Agent status
- Task status
- Execution history
- Notifications
- Approval requests
- Pause
- Resume
- Cancel
- Remote task management
- Push notifications
- Secure remote sessions

Exit Criteria

Users can securely monitor and control Keres remotely.

---

Stage 30 — Keres CLI

Build the headless command-line interface.

Deliverables

- Headless operation
- Server startup
- Agent management
- Task management
- Scheduler management
- Profile management
- Backup
- Restore
- Logs
- Diagnostics
- Configuration
- Remote administration

Principle

The CLI consumes the same Keres runtime APIs as the desktop application.

Exit Criteria

Technical users can operate Keres without the desktop UI.

---

Stage 31 — Server Architecture

Build the headless Keres server.

Deliverables

- API server
- Runtime manager
- Agent workers
- Scheduler
- Browser process management
- Persistent storage
- Health endpoints
- Graceful shutdown
- Recovery
- Server configuration

Exit Criteria

Keres can operate continuously as a headless server.

---

Stage 32 — Authentication

Build authentication and secure client access.

Document

AUTHENTICATION_ARCHITECTURE.md

Deliverables

- User authentication
- Sessions
- Tokens
- API authentication
- Device authentication
- Credential storage
- Authorization boundaries
- Session expiration
- Revocation
- Secure device linking

Exit Criteria

Remote Keres instances can securely authenticate users and clients.

---

Stage 33 — Multi-User Architecture

Build organizational and multi-user isolation.

Document

MULTI_USER_ARCHITECTURE.md

Deliverables

- Organizations
- Users
- Workspaces
- Roles
- Permissions
- Resource ownership
- Profile ownership
- Agent ownership
- Task ownership
- Isolation
- Audit boundaries

Exit Criteria

Multiple users can safely share a Keres deployment.

---

Stage 34 — Profile Portability

Build secure profile movement between environments.

Document

PROFILE_PORTABILITY.md

Target Workflow

Windows Desktop
      ↓
Profile Backup
      ↓
Portable Profile Package
      ↓
Secure Transfer
      ↓
Keres CLI / Server
      ↓
Profile Restore

Deliverables

- Export
- Backup
- Restore
- Portable metadata
- Version compatibility
- Encryption
- Integrity verification
- Import validation
- Secret handling
- Migration support

Principle

Portable profile data and machine-specific runtime state must remain separate.

Exit Criteria

Profiles can be safely migrated between supported Keres environments.

---

Stage 35 — Cloud Architecture

Build cloud execution.

Document

CLOUD_ARCHITECTURE.md

Deliverables

- Cloud runtime
- Worker model
- Persistent storage
- Browser execution
- Secure networking
- Tenant isolation
- Cloud backups
- Scaling model
- Resource quotas
- Provider abstraction
- Cloud credential linking
- Provider capability discovery
- Cloud deployment state

Architectural Principle

Keres does not become the user's infrastructure provider.

Users own their relationship with supported infrastructure providers.

Keres provides the deployment and execution orchestration layer.

Target Experience

User
 ↓
Select Cloud Provider
 ↓
Connect Provider Account
 ↓
Select Region
 ↓
Select Hardware
 ↓
Provider handles infrastructure billing
 ↓
Keres receives authorized deployment access
 ↓
Push to Cloud
 ↓
Keres deploys automatically
 ↓
Cloud Keres Runtime

The user should not need to:

- SSH
- manually install dependencies
- manually configure Docker
- manually configure workers
- manually configure browser runtimes
- manually copy profile data
- manually configure environment variables

Payment Boundary

Keres must not become responsible for infrastructure billing.

Keres
  │
  ├── Deployment orchestration
  ├── Runtime installation
  ├── Configuration
  ├── Health
  └── Updates
       
Cloud Provider
  │
  ├── Infrastructure
  ├── Server billing
  ├── Provider account
  └── Provider payment

If infrastructure payment fails, the provider owns that billing state.

Keres should detect the resulting infrastructure state and present a clear actionable message rather than attempting to process infrastructure payments itself.

Exit Criteria

A supported cloud provider can be connected to Keres and a Keres runtime can be deployed without SSH or manual server setup.

---

Stage 36 — Deployment Architecture

Build production deployment workflows.

Document

DEPLOYMENT_ARCHITECTURE.md

Supported Targets

Desktop
Local Server
Dedicated Server
Cloud VM
Container
Managed Cloud
On-Premise

Deliverables

- Installation
- Configuration
- Environment management
- Container deployment
- Persistent volumes
- Secrets
- Health checks
- Upgrade strategy
- Rollback
- Backup
- Recovery
- Provider adapters
- Deployment state machine
- Deployment diagnostics

Exit Criteria

A supported deployment can be provisioned and maintained without modifying application code.

---

PRODUCTION PLATFORM

---

Stage 37 — Monitoring & Audit

Build comprehensive observability.

Deliverables

- Agent execution logs
- Browser logs
- Task history
- Scheduler events
- Connector delivery logs
- Provider usage
- Error tracking
- Performance metrics
- Audit events
- Health monitoring
- Deployment events
- Cloud runtime events

User-Facing History

09:00  Task started
09:01  Profile launched
09:02  12 conversations checked
09:03  2 responses sent
09:03  Task completed

Exit Criteria

Users can understand what Keres did without inspecting raw system logs.

---

Stage 38 — Security Hardening

Perform a complete security review across desktop, agent, CLI, server, and cloud.

Deliverables

- Threat-model review
- Agent isolation
- Profile isolation
- Credential security
- Secret management
- API security
- Authentication review
- Authorization review
- Connector security
- Network restrictions
- Cloud credential security
- Provider integration security
- Supply-chain security
- Update security
- Dependency auditing

Exit Criteria

The complete Keres platform has a documented and tested security model.

---

Stage 39 — Performance & Scale

Optimize Keres based on real measurements.

Deliverables

- Browser startup benchmarks
- Profile loading benchmarks
- Agent execution benchmarks
- Memory optimization
- CPU optimization
- Scheduler efficiency
- Concurrent session testing
- Worker scaling
- Network optimization
- PWA performance
- Cloud resource optimization
- Provider deployment performance

Exit Criteria

Keres operates reliably at intended desktop and server scale.

---

Stage 40 — Production Hardening

Prepare the entire platform for external users.

Deliverables

- Full regression suite
- Upgrade testing
- Recovery testing
- Backup restoration testing
- Profile migration testing
- Cross-platform testing
- Cloud deployment testing
- Provider integration testing
- Security validation
- Documentation
- Support tooling
- Licensing review
- Privacy review
- Operational runbooks

Exit Criteria

Keres can be operated and supported as a production platform.

---

Stage 41 — Public Release

Release Keres as a production browser-agent platform.

Browser Platform

- Chromium
- Gecko
- Profiles
- Network
- Sessions
- Automation API
- Native MCP
- Playwright compatibility
- Fingerprint architecture
- Compatibility testing
- Desktop UX

Agent Platform

- Agents
- Agent Runtime
- Memory
- Permissions
- Human-in-the-loop
- Tasks
- Scheduler
- Outputs
- Connectors

Distributed Platform

- PWA
- CLI
- Server
- Authentication
- Multi-user
- Profile portability
- Cloud execution
- Automated deployment

Production

- Monitoring
- Audit
- Security
- Performance
- Updates
- Recovery

Exit Criteria

Keres is ready for production users across supported desktop, self-hosted, and cloud execution environments.

---

6. Complete Development Flow

┌─────────────────────────────────────────────┐
│             BROWSER PLATFORM                │
│                                             │
│ Stage 1  Foundation                         │
│ Stage 2  Core Runtime                       │
│ Stage 3  Profiles                           │
│ Stage 4  Chromium                           │
│ Stage 5  Gecko                              │
│ Stage 6  Engine Architecture                │
│ Stage 7  Fingerprint Architecture           │
│ Stage 7A Engine Hardening                   │
│ Stage 8  Network                            │
│ Stage 9  Sessions                            │
│ Stage 10 Automation API                     │
│ Stage 11 Native MCP                         │
│ Stage 12 Playwright                         │
│ Stage 13 Compatibility Lab                  │
│ Stage 14 Keres Experience System            │
│ Stage 15 Reliability                         │
│ Stage 16 Security                            │
│ Stage 17 Updates                             │
│ Stage 18 Enterprise                          │
└──────────────────────┬──────────────────────┘
                       │
                       ▼
┌─────────────────────────────────────────────┐
│              AGENT PLATFORM                │
│                                             │
│ Stage 19 Agent Integration                  │
│ Stage 20 Agent Execution                    │
│ Stage 21 Agent Memory                       │
│ Stage 22 Permissions / HITL                 │
│ Stage 23 Tasks                              │
│ Stage 24 Scheduler                          │
│ Stage 25 Output                             │
│ Stage 26 Connectors                         │
│ Stage 27 Browser Connectors                 │
│ Stage 28 Agent Integration                  │
└──────────────────────┬──────────────────────┘
                       │
                       ▼
┌─────────────────────────────────────────────┐
│            DISTRIBUTED PLATFORM            │
│                                             │
│ Stage 29 PWA / Remote Control               │
│ Stage 30 CLI                                │
│ Stage 31 Server                             │
│ Stage 32 Authentication                     │
│ Stage 33 Multi-User                         │
│ Stage 34 Profile Portability                │
│ Stage 35 Cloud                              │
│ Stage 36 Deployment                         │
└──────────────────────┬──────────────────────┘
                       │
                       ▼
┌─────────────────────────────────────────────┐
│             PRODUCTION PLATFORM            │
│                                             │
│ Stage 37 Monitoring / Audit                 │
│ Stage 38 Security Hardening                 │
│ Stage 39 Performance / Scale                │
│ Stage 40 Production Hardening               │
│ Stage 41 Public Release                     │
└─────────────────────────────────────────────┘

---

7. Core Runtime Rule

Everything eventually executes through the Keres Runtime.

Desktop ──────┐
CLI ──────────┤
PWA ──────────┤
Server ───────┤
Cloud ────────┘
       │
       ▼
Keres APIs
       │
       ▼
Keres Runtime
       │
       ▼
Engine Adapter
       │
 ┌─────┴─────┐
 ▼           ▼
Chromium    Gecko

There should not be separate browser implementations for desktop, CLI, server, and cloud.

---

8. Task Portability

A task describes the work, not the machine.

Task
 ├── Agent
 ├── Profile
 ├── Goal
 ├── Schedule
 ├── Permissions
 └── Output Policy

The same task can eventually execute on:

Desktop
CLI
Server
Cloud

---

9. Profile Portability

Profiles should be portable where technically and securely possible.

Desktop
   ↓
Profile Backup
   ↓
Portable Profile Package
   ↓
CLI / Server / Cloud
   ↓
Profile Restore

Machine-specific state must remain separate from portable profile data.

---

10. Output Separation

Agents should never contain hard-coded notification logic.

Agent
 ↓
Task Result
 ↓
Output Event
 ↓
Connector Router
 ├── PWA
 ├── Email
 ├── Webhook
 ├── Messaging
 └── Browser Connector

This allows new output channels to be introduced without changing the agent runtime.

---

11. Cloud Ownership Boundary

Keres should not become a cloud infrastructure marketplace or payment processor.

The responsibility boundary is:

┌───────────────────────────┐
│          KERES            │
│                           │
│ Deployment                │
│ Runtime installation      │
│ Configuration             │
│ Profile synchronization   │
│ Agent deployment          │
│ Health monitoring         │
│ Updates                   │
└─────────────┬─────────────┘
              │
              │ Provider API
              ▼
┌───────────────────────────┐
│      CLOUD PROVIDER       │
│                           │
│ Account                   │
│ Infrastructure            │
│ Server                    │
│ Hardware                  │
│ Network                   │
│ Billing                   │
│ Infrastructure payment    │
└───────────────────────────┘

Keres may orchestrate infrastructure through supported provider APIs, but the provider remains responsible for the infrastructure account and infrastructure billing.

---

12. UX Complexity Model

Keres should have three levels of complexity.

Level 1 — Simple

Profiles
Agents
Tasks
Schedules
Activity
Notifications

Level 2 — Advanced

Engine
Network
Browser Identity
Permissions
AI Provider
Memory
Execution Limits

Level 3 — Developer

Runtime
CDP
BiDi
MCP
API
CLI
Server
Logs
Deployment

The default user should remain at Level 1.

---

13. Product Experience Goal

Keres should feel like:

«A polished workspace that happens to contain an extremely sophisticated browser and agent runtime underneath.»

Not:

«A collection of browser-engine, AI, networking, and infrastructure configuration panels.»

The complexity belongs in the architecture.

The simplicity belongs in the product.

---

14. Final Architectural Rules

Rule 1 — Choices Over Configurations

Users choose outcomes and sensible presets.

Keres handles implementation details.

Rule 2 — Progressive Disclosure

Advanced functionality appears only when requested.

Rule 3 — Runtime First

Everything ultimately uses the Keres Runtime.

Rule 4 — Agents Stay Above the Browser

Agents use Keres APIs rather than directly controlling engines.

Rule 5 — Engines Stay Replaceable

Chromium and Gecko remain implementation choices behind adapters.

Rule 6 — Shared Contracts

Desktop, CLI, server, PWA, and cloud share the same underlying contracts.

Rule 7 — Tasks Are Portable

Tasks should not be tied to a particular execution environment.

Rule 8 — Profiles Are Portable Where Safe

Machine-specific runtime state must not contaminate portable profile data.

Rule 9 — Outputs Are Decoupled

Agents produce results. Connectors deliver them.

Rule 10 — Permissions Are Centralized

Sensitive actions pass through the permission system.

Rule 11 — Human Intervention Is First-Class

Autonomous execution must be interruptible and capable of requesting human input.

Rule 12 — Enterprise Grade Without Enterprise Complexity

Security, auditability, reliability, and control should exist underneath a simple user experience.

Rule 13 — No Undetectable Claims

Keres measures consistency and compatibility. It does not promise universal detection avoidance.

Rule 14 — Keres Does Not Own User Infrastructure

When users deploy Keres to supported cloud providers, the infrastructure account and infrastructure billing remain with the user and provider.

Rule 15 — Deployment Is a Product Capability

Users should be able to deploy supported Keres environments through choices rather than SSH, manual installation, or infrastructure configuration.

Rule 16 — Architecture Before Abstraction

Do not introduce abstractions merely because they appear architecturally elegant.

Every abstraction must solve a real Keres requirement.

Rule 17 — Existing Architecture Is Not Rebuilt

When an architecture document already defines a contract, implementation stages consume that contract instead of creating a duplicate subsystem.

---

15. Core Vision

Keres ultimately becomes:

                         KERES
                           │
              ┌────────────┴────────────┐
              │                         │
        Browser Platform           Agent Platform
              │                         │
        Profiles / Runtime          Agents / Tasks
        Engines / Sessions          Memory / Scheduler
        Automation / MCP            Permissions / Output
              │                         │
              └────────────┬────────────┘
                           │
                    Distributed Runtime
                           │
              ┌────────────┼────────────┐
              │            │            │
           Desktop        CLI          Cloud
              │            │            │
              └────────────┼────────────┘
                           │
                          PWA
                           │
                    Human Control

The fundamental product promise is:

«Keres hides infrastructure complexity behind simple choices, while retaining the depth and control required by technical and enterprise users.»

The fundamental architectural promise is:

«Keres owns orchestration and execution contracts; browser engines, AI providers, connectors, and deployment environments remain replaceable infrastructure.»

The fundamental development rule is:

«Do not rebuild what already exists. Integrate the layers we have already designed, then add the next capability.