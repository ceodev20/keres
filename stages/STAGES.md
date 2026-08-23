Keres — STAGES

Version: 1.3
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

Instead of asking:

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
│ Profiles · Sessions · Automation · MCP · Engines     │
│ Chromium · Gecko                                   │
└─────────────────────────────────────────────────────┘

Higher layers may consume lower-layer capabilities.

Lower layers must not become dependent on higher layers unnecessarily.

---

4. Central Runtime Architecture

Everything that controls Keres should ultimately use the same runtime contracts.

                         Keres Runtime
                              │
              ┌───────────────┼────────────────┐
              │               │                │
           Desktop           CLI             Server
              │               │                │
              └───────────────┼────────────────┘
                              │
                             PWA
                              │
                        Remote Control

The desktop application, CLI, PWA, agents, and server should not implement separate browser-control systems.

They consume Keres-owned APIs.

---

5. Agent Boundary

The agent system must remain above the browser runtime.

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

Chromium internals
Gecko internals
CDP
BiDi
Browser process internals
Profile database
Arbitrary filesystem access

The agent requests capabilities through Keres APIs.

---

BROWSER PLATFORM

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
- Forks require a clear product justification.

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

Build the complete, polished Keres desktop experience.

This stage covers both Browser UX and Agent UX.

The goal is not merely to make the application functional.

The goal is to establish the Keres design language and interaction model.

14.1 UX Philosophy

Primary Principle

«Choices first. Configurations second.»

Supporting Principles

- Simple by default.
- Powerful when requested.
- Technical only when necessary.
- Progressive disclosure.
- Few decisions per screen.
- Strong visual hierarchy.
- Clear defaults.
- Clear consequences.
- Safe actions are easy.
- Dangerous actions require deliberate confirmation.
- Advanced controls never overwhelm the primary workflow.
- Enterprise-grade without enterprise complexity.

14.2 Browser UX

Deliverables

- Application shell
- Navigation
- Dashboard
- Profile dashboard
- Profile creation wizard
- Profile editing
- Engine selection
- Network configuration
- Browser identity choices
- Session management
- Browser launch interface
- Runtime status
- Activity indicators
- Error recovery
- Settings
- Diagnostics
- Updates

14.3 Agent UX

Deliverables

- Agent dashboard
- Agent creation
- Agent templates
- Agent purpose selection
- Agent profile selection
- Agent status
- Agent activity
- Agent permissions
- Agent configuration
- Agent pause/resume
- Agent approval requests
- Agent history
- Agent results

The user should not need to understand:

MCP
CDP
BiDi
Model Context
Tool schemas
Agent loops
Workers
Queues

14.4 Task UX

Deliverables

- Task creation
- Natural-language goals
- Profile selection
- Agent selection
- Schedule selection
- Permission selection
- Output selection
- Task status
- Task history
- Task results
- Retry controls
- Cancellation

14.5 Scheduler UX

Users should configure schedules like calendar events.

Run:

[ Every weekday ▼ ]

At:

[ 09:00 AM ]

Timezone:

[ Profile timezone ▼ ]

No cron syntax should be required.

14.6 Notification UX

Deliverables

- Unified activity feed
- Task completion notifications
- Agent alerts
- Approval requests
- Errors
- Connector status
- Push notification foundation
- Notification preferences

14.7 Design System

Deliverables

- Typography
- Spacing system
- Component system
- Color system
- Icons
- Status indicators
- Cards
- Tables
- Forms
- Modals
- Drawers
- Empty states
- Loading states
- Error states
- Confirmation states
- Accessibility standards
- Responsive behavior

Quality Standard

Keres should feel like a polished enterprise product rather than a developer console.

14.8 Progressive Disclosure

Keres should expose complexity progressively.

Simple
  ↓
Advanced
  ↓
Developer

Simple

Profiles
Agents
Tasks
Schedules
Activity

Advanced

Engine
Network
Identity
Permissions
AI Provider
Memory
Execution Limits

Developer

Runtime
CDP
BiDi
MCP
API
CLI
Server
Logs
Deployment

Exit Criteria

A non-technical user can use the primary Keres workflows without encountering unnecessary technical configuration.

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

- Client SDK publishing (added Stage 12A, deferred from 2026-08 scope decision):
  publish `@keres/playwright` to the npm registry (org account + provenance-enabled CI workflow)
  and `keres-playwright` to PyPI (Trusted Publishing/OIDC workflow). Version policy tied to the
  `KERES_GATEWAY_V1` protocol contract. Until this lands, consumers install from the repository
  or vendored copies.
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

Stage 19 — Browser Platform Release Candidate

Establish a stable browser platform before full autonomous-agent deployment.

Requirements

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
- Security baseline
- Updates
- Enterprise foundation

Exit Criteria

Keres Browser is a stable production-ready browser automation platform.

---

AGENT PLATFORM

The following stages build autonomous intelligence on top of the stable browser platform.

The agent platform must consume the Browser Platform rather than bypass it.

---

Stage 20 — Agent Core

Build the fundamental agent model.

Documents

/agent/AGENT_ARCHITECTURE.md
/agent/CORE_ARCHITECTURE.md
/agent/AI_PROVIDER_ARCHITECTURE.md

Deliverables

- Agent definition
- Agent identity
- Agent lifecycle
- Goals
- Instructions
- AI provider abstraction
- Model selection
- Tool registry
- Agent state

Exit Criteria

Keres can create and represent an agent independently of any specific AI provider.

---

Stage 21 — Agent Runtime & Execution

Build autonomous execution.

Documents

/agent/AGENT_RUNTIME.md
/agent/AGENT_EXECUTION.md

Deliverables

- Agent loop
- Observation
- Reasoning
- Tool selection
- Tool execution
- Result processing
- Iteration
- Completion detection
- Failure recovery
- Execution state
- Cancellation
- Timeout handling

Architecture

Goal
 ↓
Observe
 ↓
Reason
 ↓
Select Tool
 ↓
Permission Check
 ↓
Execute
 ↓
Observe Result
 ↓
Repeat

Exit Criteria

An agent can execute a bounded task through authorized Keres tools.

---

Stage 22 — Agent Memory

Build controlled agent memory.

Document

/agent/AGENT_MEMORY.md

Deliverables

- Working memory
- Task memory
- Long-term memory
- Context management
- Retrieval
- Summarization
- Memory boundaries
- Retention policies
- Memory permissions

Exit Criteria

Agents can maintain useful context without uncontrolled memory growth.

---

Stage 23 — Agent Permissions & Human-in-the-Loop

Build user control over autonomous actions.

Documents

/agent/AGENT_PERMISSIONS.md
/agent/HUMAN_IN_THE_LOOP.md
/agent/AGENT_AUDIT_ARCHITECTURE.md

Deliverables

- Permission model
- Tool permissions
- Action approval
- Sensitive-action policies
- User confirmation
- Pause/resume
- Escalation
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

Users control what an agent can do and can intervene during execution.

---

Stage 24 — Task Architecture

Build the task abstraction.

Document

/agent/TASK_ARCHITECTURE.md

Deliverables

- Task model
- Task lifecycle
- Task definition
- Agent association
- Profile association
- Task state
- Task queue
- Retry policy
- Timeout
- Cancellation
- Execution history
- Task result

Principle

A task describes what should happen, not where it must execute.

Exit Criteria

Tasks can be defined independently of their eventual execution environment.

---

Stage 25 — Scheduler

Build autonomous task scheduling.

Document

/agent/SCHEDULER_ARCHITECTURE.md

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

Exit Criteria

A user can schedule an autonomous task without understanding cron, workers, or queues.

---

Stage 26 — Output Architecture

Separate agent results from delivery mechanisms.

Document

/agent/OUTPUT_ARCHITECTURE.md

Deliverables

- Output events
- Task results
- Execution summaries
- Error outputs
- Approval requests
- Output routing
- Output policies
- Delivery status

Architecture

Agent
 ↓
Task Result
 ↓
Output Event
 ↓
Output Router

Exit Criteria

Agents produce structured output without knowing where it will be delivered.

---

Stage 27 — Connector Architecture

Build the connector system.

Documents

/agent/CONNECTOR_ARCHITECTURE.md
/agent/NOTIFICATION_ARCHITECTURE.md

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

New connectors can be added without modifying the agent execution engine.

---

Stage 28 — Browser Connectors

Build browser-based output destinations.

Document

/agent/BROWSER_CONNECTOR_ARCHITECTURE.md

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

Stage 29 — Agent Platform Integration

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

Exit Criteria

Keres can operate as a complete autonomous browser worker on desktop.

---

DISTRIBUTED PLATFORM

The following stages extend the same Keres runtime beyond the desktop application.

---

Stage 30 — PWA & Remote Control

Build remote monitoring and control.

Documents

/agent/PWA_ARCHITECTURE.md
/agent/REMOTE_CONTROL_ARCHITECTURE.md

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

Users can monitor and control Keres remotely through the PWA.

---

Stage 31 — Keres CLI

Build the headless command-line interface.

Document

/agent/CLI_ARCHITECTURE.md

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

Stage 32 — Server Architecture

Build the headless Keres server.

Document

/agent/SERVER_ARCHITECTURE.md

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

Stage 33 — Authentication

Build authentication and secure client access.

Document

/agent/AUTHENTICATION_ARCHITECTURE.md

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

Exit Criteria

Remote Keres instances can securely authenticate users and clients.

---

Stage 34 — Multi-User Architecture

Build organizational and multi-user isolation.

Document

/agent/MULTI_USER_ARCHITECTURE.md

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

Exit Criteria

Multiple users can safely share a Keres deployment.

---

Stage 35 — Profile Portability

Build secure profile movement between environments.

Document

/agent/PROFILE_PORTABILITY.md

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

Stage 36 — Cloud Architecture

Build cloud execution.

Document

/agent/CLOUD_ARCHITECTURE.md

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

Exit Criteria

Keres can execute agents remotely using the same runtime contracts as desktop and CLI.

---

Stage 37 — Deployment Architecture

Build production deployment workflows.

Document

/agent/DEPLOYMENT_ARCHITECTURE.md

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

Exit Criteria

A technical user can deploy Keres without modifying application code.

---

PRODUCTION PLATFORM

---

Stage 38 — Monitoring & Audit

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

User-facing History

09:00  Task started
09:01  Profile launched
09:02  12 conversations checked
09:03  2 responses sent
09:03  Task completed

Exit Criteria

Users can understand what Keres did without inspecting raw system logs.

---

Stage 39 — Security Hardening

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
- Supply-chain security
- Update security
- Dependency auditing

Exit Criteria

The complete Keres platform has a documented and tested security model.

---

Stage 40 — Performance & Scale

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

Exit Criteria

Keres operates reliably at intended desktop and server scale.

---

Stage 41 — Production Hardening

Prepare the entire platform for external users.

Deliverables

- Full regression suite
- Upgrade testing
- Recovery testing
- Backup restoration testing
- Profile migration testing
- Cross-platform testing
- Cloud deployment testing
- Security validation
- Documentation
- Support tooling
- Licensing review
- Privacy review
- Operational runbooks

Exit Criteria

Keres can be operated and supported as a production platform.

---

Stage 42 — Public Release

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
- Cloud deployment

Production

- Monitoring
- Audit
- Security
- Performance
- Updates
- Recovery

Exit Criteria

Keres is ready for production users across desktop, self-hosted, and cloud execution environments.

---

7. Complete Development Flow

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
│ Stage 14 Keres Experience System             │
│ Stage 15 Reliability                         │
│ Stage 16 Security                            │
│ Stage 17 Updates                             │
│ Stage 18 Enterprise                          │
│ Stage 19 Browser Release Candidate           │
└──────────────────────┬──────────────────────┘
                       │
                       ▼
┌─────────────────────────────────────────────┐
│              AGENT PLATFORM                │
│                                             │
│ Stage 20 Agent Core                          │
│ Stage 21 Agent Runtime                       │
│ Stage 22 Agent Memory                        │
│ Stage 23 Permissions / HITL                  │
│ Stage 24 Tasks                               │
│ Stage 25 Scheduler                           │
│ Stage 26 Output                              │
│ Stage 27 Connectors                          │
│ Stage 28 Browser Connectors                  │
│ Stage 29 Agent Integration                   │
└──────────────────────┬──────────────────────┘
                       │
                       ▼
┌─────────────────────────────────────────────┐
│            DISTRIBUTED PLATFORM            │
│                                             │
│ Stage 30 PWA / Remote Control                │
│ Stage 31 CLI                                 │
│ Stage 32 Server                              │
│ Stage 33 Authentication                      │
│ Stage 34 Multi-User                          │
│ Stage 35 Profile Portability                 │
│ Stage 36 Cloud                               │
│ Stage 37 Deployment                          │
└──────────────────────┬──────────────────────┘
                       │
                       ▼
┌─────────────────────────────────────────────┐
│             PRODUCTION PLATFORM            │
│                                             │
│ Stage 38 Monitoring / Audit                  │
│ Stage 39 Security Hardening                  │
│ Stage 40 Performance / Scale                 │
│ Stage 41 Production Hardening                │
│ Stage 42 Public Release                      │
└─────────────────────────────────────────────┘

---

8. Core Runtime Rule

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

9. Task Portability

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

10. Profile Portability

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

11. Output Separation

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

12. UX Complexity Model

Keres should have three levels of complexity.

Level 1 — Simple

For ordinary users:

Profiles
Agents
Tasks
Schedules
Activity
Notifications

Level 2 — Advanced

For power users:

Engine
Network
Browser Identity
Permissions
AI Provider
Memory
Execution Limits

Level 3 — Developer

For technical users:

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