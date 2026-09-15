Worked for 11s

Absolutely. I’d update it to reflect Stage 23 as the current completed stage and replace the old, overly fragmented post-Stage-23 roadmap with the simpler productization path we just agreed on.

Keres Browser — Development Stages

Version: 2.0
Date: August 2026
Status: Active Development

---

1. Development Philosophy

Keres is a local-first browser runtime and autonomous agent platform.

Keres should not attempt to rebuild infrastructure that already exists.

«Do not rebuild what already exists. Integrate the layers we have already designed, then add the next capability.»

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
├── Balanced
├── Privacy-focused
└── Custom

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
    ↓
Optional Keres Account
    ↓
Optional Sync
    ↓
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

┌───────────────────────────────────────────────┐
│                 Keres Product                 │
│                                               │
│  Profiles · Agents · Tasks · Scheduler        │
│  Memory · Permissions · Results · UX          │
└───────────────────────┬───────────────────────┘
                        │
┌───────────────────────▼───────────────────────┐
│              Keres Browser Platform           │
│                                               │
│ Runtime · Sessions · Automation · MCP         │
│ Chromium · Gecko · Network · Fingerprint      │
└───────────────────────┬───────────────────────┘
                        │
┌───────────────────────▼───────────────────────┐
│              External Infrastructure          │
│                                               │
│ Composio · Koofr · Cloud Providers            │
│ AI Providers · Payment Provider               │
└───────────────────────────────────────────────┘

The principle is:

«Keres owns orchestration. Mature external systems provide specialized capabilities.»

---

3. Runtime Architecture

All Keres execution surfaces ultimately use the same runtime contracts.

Desktop
   │
CLI
   │
Server / Cloud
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
   ├── Chromium
   │
   └── Gecko

There must not be separate browser-control implementations for Desktop, CLI, Server, or Cloud.

---

4. Agent Boundary

Agents operate through Keres contracts.

Agent
  ↓
Agent Runtime
  ↓
Permission Engine
  ↓
Task Runtime
  ↓
Automation API
  ↓
Session API
  ↓
Runtime API
  ↓
Engine Adapter
  ↓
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
  │
  ├── Browser
  ├── Agent
  ├── Task
  ├── Scheduler
  └── Result
          │
          ▼
      Composio
          │
          ├── Email
          ├── Slack
          ├── Discord
          ├── CRM
          ├── SaaS
          └── Other services

Keres owns the task and result.

Composio owns the external integration layer.

---

6. Cloud Boundary

Keres is not a cloud provider.

Users own their cloud-provider accounts and infrastructure billing.

User
  │
  ▼
Keres
  │
  │ authorized provider connection
  ▼
User's Cloud Provider
  │
  ├── Infrastructure
  ├── Compute
  ├── Storage
  └── Billing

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

Stage 1 — Foundation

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

Stage 2 — Core Runtime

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

Stage 3 — Profile System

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

Stage 4 — Chromium Engine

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

Stage 5 — Gecko Engine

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

Stage 6 — Engine Architecture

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

Stage 7 — Fingerprint Architecture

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

Stage 7A — Engine-Level Fingerprint Hardening

Status: COMPLETE

Integrate engine-level fingerprint hardening where justified.

Delivered

- Chromium hardening
- Gecko hardening
- Engine variants
- Camoufox integration
- Manifest → engine configuration
- Media capability consistency
- WebDriver behavior consistency
- Engine capability matrices
- Regression testing
- Fork strategy
- Patch management

Principle

Keres makes no universal undetectability claims.

It does not promise:

«"You cannot be detected."»

It provides controlled, measurable browser-environment behavior.

---

Stage 8 — Network Architecture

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

Stage 9 — Session System

Status: COMPLETE

Build browser sessions above profiles and runtimes.

Profile
   ↓
Runtime
   ↓
Session
   ↓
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

Stage 10 — Automation API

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

Stage 11 — Native MCP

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

Stage 12 — Playwright Compatibility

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

Stage 13 — Compatibility & Detection Lab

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

Stage 14 — Keres Experience System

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

Stage 15 — Reliability & Performance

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

Stage 16 — Security & Privacy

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

Stage 17 — Updates & Distribution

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

Stage 18 — Enterprise Foundation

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

Stage 19 — Agent Platform Integration

Status: COMPLETE

Connect the agent architecture to the completed Browser Platform.

Delivered

User
 ↓
Agent
 ↓
Provider
 ↓
Profile
 ↓
Goal
 ↓
Runtime
 ↓
Permission
 ↓
Automation
 ↓
Browser
 ↓
Observation
 ↓
Decision
 ↓
Action
 ↓
Result

The agent cannot bypass:

- Permission Engine
- Automation API
- Session API
- Runtime API

---

Stage 20 — Agent Execution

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

Stage 21 — Agent Memory & Context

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

Stage 22 — Agent Permissions & Human-in-the-Loop

Status: COMPLETE

Establish the authorization boundary for agent actions.

Agent
 ↓
Requested Action
 ↓
Permission Engine
 ↓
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

Stage 23 — Task System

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

Stage 24 — Scheduler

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
- Task → Schedule relationship (one embedded schedule per task)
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
- Task → Schedule relationship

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

«When should this task run?»

The Task System owns:

«What should happen?»

The Agent System owns:

«How should it happen?»

---

Stage 25 — Composio Integration

Status: NEXT

Integrate Composio as Keres's external service integration layer.

Architecture

Keres Task
    ↓
Agent
    ↓
Task Result / Event
    ↓
Composio
    ↓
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

Stage 26 — Keres Authentication & Licensing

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
    ↓
Local browser + automation + agents

Premium capabilities may require:

Keres Account
    ↓
Entitlement
    ↓
Premium Feature

---

Stage 27 — Keres Backend API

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

Stage 28 — Keres CLI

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

Stage 29 — Cloud Sync with Koofr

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
      ↓
Sync Engine
      ↓
Koofr
      ↑
Sync Engine
      ↑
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

Stage 30 — Backup & Restore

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
→ Keeps devices aligned.

Backup
→ Preserves recoverable historical state.

---

Stage 31 — Cloud Execution

Status: LATER

Extend Keres execution from local machines to user-owned cloud infrastructure.

Primary Goal

Allow users to run Keres remotely without manually managing servers.

Architecture

Keres Desktop
      ↓
Keres Backend
      ↓
Provider Authorization
      ↓
User's Cloud Provider
      ↓
Keres Cloud Runtime
      ↓
Agent / Task
      ↓
Browser Runtime

Provider Model

Keres should support cloud providers that can provide a sufficiently seamless authorization and provisioning experience.

Preferred model:

User
 ↓
Select Provider
 ↓
Connect Provider Account
 ↓
Select Region
 ↓
Select Hardware
 ↓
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

                         ┌───────────────────┐
                         │   Keres Desktop   │
                         └─────────┬─────────┘
                                   │
                    ┌──────────────▼──────────────┐
                    │       Keres Product        │
                    │                             │
                    │ Profiles                    │
                    │ Agents                      │
                    │ Tasks                       │
                    │ Scheduler                   │
                    │ Memory                      │
                    │ Permissions                 │
                    │ Results                     │
                    └──────────────┬──────────────┘
                                   │
                    ┌──────────────▼──────────────┐
                    │     Browser Platform        │
                    │                             │
                    │ Runtime                     │
                    │ Sessions                    │
                    │ Automation                  │
                    │ MCP                         │
                    │ Chromium / Gecko            │
                    │ Network                     │
                    │ Fingerprint                 │
                    └──────────────┬──────────────┘
                                   │
              ┌────────────────────┼────────────────────┐
              │                    │                    │
              ▼                    ▼                    ▼
         ┌─────────┐         ┌──────────┐       ┌──────────────┐
         │Composio │         │  Koofr   │       │Cloud Provider│
         └─────────┘         └──────────┘       └──────────────┘
              │                    │                    │
              ▼                    ▼                    ▼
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
        → Browser engines

Composio
        → External service integrations

Koofr
        → Cloud file storage / sync backend

Cloud provider
        → Infrastructure and billing

Payment provider
        → Keres subscription payment processing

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

«Integrate it. Do not rebuild it.»

---

13. Current Roadmap

COMPLETED
────────────────────────────────────

Stage 1   Foundation                         ✓
Stage 2   Core Runtime                       ✓
Stage 3   Profile System                     ✓
Stage 4   Chromium Engine                    ✓
Stage 5   Gecko Engine                       ✓
Stage 6   Engine Architecture                ✓
Stage 7   Fingerprint Architecture           ✓
Stage 7A  Engine Fingerprint Hardening       ✓
Stage 8   Network Architecture               ✓
Stage 9   Session System                     ✓
Stage 10  Automation API                     ✓
Stage 11  Native MCP                         ✓
Stage 12  Playwright Compatibility           ✓
Stage 13  Compatibility & Detection Lab      ✓
Stage 14  Experience System                  ✓
Stage 15  Reliability & Performance          ✓
Stage 16  Security & Privacy                 ✓
Stage 17  Updates & Distribution              ✓
Stage 18  Enterprise Foundation              ✓
Stage 19  Agent Platform Integration          ✓
Stage 20  Agent Execution                    ✓
Stage 21  Agent Memory & Context             ✓
Stage 22  Agent Permissions & HITL            ✓
Stage 23  Task System                        ✓


NEXT
────────────────────────────────────

Stage 24  Scheduler
Stage 25  Composio Integration
Stage 26  Keres Authentication & Licensing
Stage 27  Keres Backend API
Stage 28  Keres CLI
Stage 29  Cloud Sync with Koofr
Stage 30  Backup & Restore
Stage 31  Cloud Execution


THEN
────────────────────────────────────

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
      ↓
Create Agent
      ↓
Create Task
      ↓
Choose Schedule
      ↓
Run
      ↓
Keres operates the browser
      ↓
Result
      ↓
Optional Composio integration

Everything underneath this experience exists to make that flow reliable.


---

## Stage 26 memory (Sept 2026) � Authentication & Licensing

Implemented the desktop half of authentication against a MockAuthProvider (ADR-031): optional Keres account, browser-link sign-in + poll, 5-device registry, sealed entitlement cache with 30-day grace (stale after 7d), Free=5 profiles / Pro=unlimited, sync+CLI as Pro flags for Stages 28/29/31. Refresh tokens + seal key keyring-only; logout never touches profile website sessions. Profile-creation cap enforced in profile_create. Real backend (Workers + Supabase) is Stage 27 — SupabaseAuthProvider stub returns BACKEND_NOT_CONFIGURED. See api/AUTH_API.md for the handoff contract.

## Stage 27 memory (Sept 2026) — Backend Platform

Built the minimal backend (ADR-032) as an ISOLATED `server/` project (own package.json/tsconfig/vitest/wrangler; root tsc/eslint/vite/tauri all ignore it — backend never compiles with the app): TypeScript Cloudflare Worker (`/v1/auth/*`, `/v1/entitlements`, `/v1/devices/*`, `/v1/auth/refresh`, `/v1/webhooks/entitlements`, `/health`, `/version`) + Supabase service-data schema with RLS and a DB-level 5-device trigger (`server/supabase/migrations/0001_service_schema.sql`). Desktop `SupabaseAuthProvider` is now a real ureq HTTPS client behind the `KERES_BACKEND_URL` opt-in ( additive `note_sign_in` token cache; mock path untouched; keyring-only refresh preserved). Contract: `server/openapi.yaml` mirrors `api/AUTH_API.md`. Verified: cargo 1459 passed, server vitest 11 passed, both tsc clean, zero warnings. Deploy is a staging-first runbook (`server/scripts/deploy.md`, tokens via env from gitignored `opencode_input.txt`, project fxjblbllhnhetqjepnli) — not yet executed. Note: C: drive nearly full (~1.5GB free); `cargo build` codegen fails with "no space on device" — use `cargo check` until space is freed.

## Stage 27 deploy record (Sept 2026) — fully live

Deployed with the dev keys: workers.dev subdomain `keres` registered, KV `LINKS` namespaces created (staging + production — fixes cross-isolate poll 404), Worker live at https://keres-backend-staging.keres.workers.dev and https://keres-backend-production.keres.workers.dev, both smoke-green (`node server/scripts/smoke.mjs`). Supabase: old ref was dead, so new project `keclopuyzcfpndstejll` (eu-central-1 free) was created, migration 0001 applied via the Management API migrations endpoint, all 5 tables verified, anon+service_role secrets set on both Workers. End-to-end proof per env (throwaway pro account, then deleted): Worker returns the entitlement from Supabase. Secrets handed to owner once (DB password, webhook secrets); nothing sensitive in git. Full record in `server/scripts/deploy.md`.

## ADR-033 note (Sept 2026) — in-app account server setting

Env-var setup was too technical, so the account server became a Settings value (`AppConfig.account.backend_url`, default = production): Settings → Keres account → Advanced shows status, accepts a new https address, resets to default, or goes local-only — effective immediately via `SwitchableAuthProvider`, no restart. `KERES_BACKEND_URL` still overrides when valid. New IPC `auth_backend`/`auth_set_backend`. Verified: cargo 1467 passed, vitest 305 passed, both tsc clean, zero warnings.

## ADR-034 launch record (Sept 2026) — magic-link + Lemon Squeezy live

Sign-in: email magic links via Supabase Auth, Worker-hosted portal/callback pages, first verified sign-in provisions the service identity (check-first, never clobbers Pro). Email deliverability: built-in mailer hard-capped at 2/hour, so Supabase Auth now sends through Zoho SMTP (validated sender account) with rate limit 30; OTP send proven live. Billing: Lemon Squeezy store Keres (475284), per-env webhooks HMAC-verified flipping Pro/Free, variant 2129567 monthly, TEST_MODE=true, checkout creation verified live. Desktop: email sign-in form, Upgrade to Pro button, Refresh picks up webhook entitlements. Remaining for launch: confirm variant price/publish in dashboard, TEST_MODE=false + live variant, Resend for mail volume. Full record in `server/scripts/deploy.md`.
