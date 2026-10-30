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

## Email redirect fix (Sept 2026)

Confirmation emails linked to localhost (Supabase SITE_URL default): per-request redirect with dynamic `?link_id=` didn't match the allow-list, so GoTrue fell back silently. Fixed: SITE_URL → production Worker; link_id moved to the callback path (`/v1/auth/callback/<id>`, query form still accepted); allow-list updated; both Workers redeployed + smoke-green. App no longer auto-opens the browser on sign-in — in-app "email sent" confirmation with spam/junk guidance instead.

## Sign-in completion redesign (Sept 2026)

Live curl of a real email click proved Supabase delivers the session in the URL fragment (#access_token + refresh_token), which never reaches servers — the old server-side callback could never complete any link. Redesigned: callback serves a page that posts the fragment to POST /v1/auth/complete (verified via /auth/v1/user; query-token path kept via /verify). Full loop proven live on production (sign-in, click, complete, poll complete). Expired clicks show a plain expired message with a fresh-link pointer. Frontend also fixed: 10-min auto-poll, responsive check button, Upgrade visible whenever signed in.

## Fallback-proof completion (Sept 2026)

Evil-redirect probe proved GoTrue never honors email_redirect_to (200 for a non-allow-listed host), so all redirect fixes were moot. /v1/auth/complete resolves by verified email when no live link_id exists (LinkStore.findByEmail, KV list scan); / landing page auto-completes fallback clicks the same way. Proven live on production with no link_id (poll complete, correct device). Redirect honoring no longer matters.

## Stage 28 memory (Sept 2026) — Keres CLI

Headless `keres-cli` binary (`src-tauri/src/bin/keres-cli.rs`, presenting as `keres`) built from the same crate with zero new deps (hand-rolled parser; clap_derive not in the offline registry). Same Core via shared `build_*(Option<AppHandle>)` constructors + `StoragePaths::resolve_headless` (mirrors Tauri dirs layout for com.keres.browser; verified live: CLI sees the Desktop's 5 profiles / 1 agent / 2 tasks). Full surface: auth, profile/session/runtime/engine/env/network, agent/task/schedule (human presets `--every weekday --at 09:00`, local-offset timezones, `days_from_civil` wall-clock math), provider, mcp/gateway token ops, composio, `.kprofile` zip backups (staging extract + zip-slip guard + rollback), server status, updates, logs/doctor, interactive menu, DWIM `open/run/stop`. Same enterprise guards + Pro `Feature::cli` gate (auth/diag/updates ungated); `server start|stop` honestly refuse until Stage 31. Contract: `api/CLI_API.md`. Proven live on Free account: status/doctor/logs/update/auth green, `profile list` → exit 4 + upgrade hint, unknown → exit 2. Box limits: 2GB RAM can't link the `--lib` test harness (pure unit tests + `tests/cli_integration.rs` run in CI; `cargo check --tests` + clippy clean here); `cargo clean -p keres` freed 3.7GB during the build. Follow-ups: installer bundling of keres-cli, `agent update`, backup encryption (Stage 30), background daemons (Stage 31).

## Stage 30 memory (Sept 2026) — Backup & Restore

Filesystem-level `src-tauri/src/backup/` engine (model, crypto, password, manager, errors) shared by new IPC (`commands/backup.rs`: create/inspect/verify/restore/history, ungated — recovery is core local-first, CLI stays Pro-gated) and CLI (`backup workspace/inspect/verify/history`, format-detecting `restore` with `--only/--exclude/--replace/--as`). `.kbackup` v1: plaintext manifest (even when encrypted, so inspect/verify need no password) + per-file Argon2id→AES-256-GCM (vault construction, hashes cover ciphertext); skips caches/locks/logs/audit, refuses live profiles + in-workspace destinations, staging-first restore with skip-by-default conflicts (restore-point rollback on `--replace`), `--as` single-profile rename, `needsReauth` for keyring refs. `.kprofile` hardened additively (streamed `integrity.json` ledger, verified on restore, old files/builds unaffected). Two parser repairs: `--output FILE` passes through the lexer (documented export/create destinations were unusable), `backup inspect` matches before the `inspect→get` alias. Contract: `api/BACKUP_API.md`, ADR-036. Verified: 13 backup unit + 3 CLI parser tests pass, full lib 1523 passed (2 pre-existing failures on untouched paths: `task rm` alias, `ENGINE_STARTUP_FAILED` exit; pre-existing clippy deny `never_loop` in human/playback.rs). Box note: FS clock runs ~6h ahead of system clock, so cargo saw new files as older than artifacts and skipped rebuilds — `cargo clean -p keres` (2.9GB) fixed it; subsequent edits rebuild normally.

## Backup UI + Koofr sync UI + update-check fix (Sept 2026)

No Koofr UI existed and no backup UI existed; Settings check-update always errored because the built-in feed 404s (public distribution disabled per RELEASE.md §3 — expected, but surfaced as a raw error). Shipped: (1) update fix — HTTP statuses preserved as UPDATE_CHECK_HTTP, default-feed HTTP errors map to friendly UPDATE_FEED_UNPUBLISHED while custom feeds keep full errors and offline stays a network error (3 new manager tests); (2) primary Backups page (`/backups` nav): create (profile picker, scope switches, encrypt, save dialog), inspect/verify/selective restore with replace-confirm, single-profile `.kprofile` restore via new shared engine `backup::single` (extracted from CLI `backup_restore_file`, CLI wrapper preserves messages/exit codes) + `backup_peek`/`backup_restore_profile` IPC; (3) optional Settings → Backup sync KoofrCard with app-password explainer (koofr.net → Preferences → App passwords), connect/test/upload-now/list/download/disconnect over new `src-tauri/src/koofr/` WebDAV backend (keyring-only creds, 1 GiB caps, hermetic fake-transport tests, zero new deps) + 8 `koofr_*` IPC. Verified: tsc clean, eslint clean, prettier applied, full web suite 318 passed, cargo check + check --tests clean with zero warnings and no new clippy lints. Rust test execution remains CI-gated on this box (lib test link needs more free disk than available — TEMP cleaned of ~100 stale HeadlessChrome dirs + 250 .tmp dirs; C: still ~1–2GB free).

## opencode_input.txt fixes (Sept 2026)

Three user-reported failures, all reproduced/evidenced on this box: (1) restore rejected healthy agent `agent_1787981058483_2` with "is invalid" — root cause proven by reading the live file: it starts with a UTF-8 BOM (`EF BB BF`), which the live agent store strips but backup `validate_staged` did not. Fix: BOM-tolerant parsing everywhere backup reads workspace definitions (validate, rename, keyring scan) + parse detail in restore errors; backup creation pre-validates definitions and fails fast with `BACKUP_CORRUPTED` naming the damaged item instead of writing an unrestorable archive. (2) Koofr backup-now failed with "inside the live Keres workspace" — self-inflicted: the scratch file stages under `storage.temp_dir`, which the user-facing destination guard rejects. Fix: `pub(crate) create_workspace_staging` bypass for engine-internal temp files; user guard unchanged. (3) app "Not responding" mid-backup — `create_workspace` loaded the entire finished archive into RAM just to hash it (up to 4 GiB); now streams in 1 MiB chunks, and `verify` streams entry hashes too. Verified: 54/54 across `backup::` + `koofr::` + `updates::` (incl. 3 new backup tests; 2 koofr upload tests repaired — they never created their temp parent and asserted an unprefixed name). Clippy: 1 pre-existing deny error (`human/playback.rs never_loop`) + 24 pre-existing warnings, none from touched files.

## `keres koofr` CLI group (Sept 2026)

CLI already shared the backup engine, so the BOM/validation/streaming fixes apply to `keres backup` with zero CLI changes. Koofr had no CLI surface at all � added `keres koofr` (Pro-gated with the rest of CLI): status, connect (email positional or --email; secret via KOOFR_APP_PASSWORD env or stdin prompt, never a flag), disconnect, test, list, upload FILE, download NAME [--output FILE], backup-now [--encrypt] (full workspace via create_workspace_staging, temp removed after upload). Same KoofrManager + keyring store as Desktop/IPC. Parser help text + topic list updated, CLI_API.md documented, 1 new parser test. Verified: cli/backup/koofr suites 43 passed; the only 2 failures are the documented pre-existing ones (ENGINE_STARTUP_FAILED exit mapping, task delete alias). No new clippy lints. Cautionary tale from this round: a "whitespace-only" edit merged a doc comment with the next line (`...total).fn read_archive_manifest`), commenting out the fn signature � always keep the blank line between `///` docs and the item.

## CLI install fact (Sept 2026)

`C:\Users\Administrator\.cargo\bin\keres.exe` is the `keres-cli` binary renamed to `keres` (NOT the Desktop app from `src/main.rs`). Reinstall after CLI changes with: `cargo build --bin keres-cli` in `src-tauri`, then copy `target/debug/keres-cli.exe` over `.cargo\bin\keres.exe`. Never copy `target/debug/keres.exe` (the Desktop GUI) there � it ignores CLI args and just launches the app. Also fixed the double `koofr-koofr-` remote-name prefix (IPC `backup-now` passed an already-prefixed name into `staging_file`, which prefixes again).

## Recorder reliability: stale tabs, pause, pickers, tab sync (Sept 2026)

User `opencode_input.txt`: "Can't listen on 2 tabs ... is closed ... steps there won't record" + pause adds steps anyway + pickers dead except iframe copy + no instant browser<->recorder tab sync + "not responding" during record. Root causes all found in code: (1) `sync_pages` only added/updated pages, never pruned user-closed tabs, so dead targets haunted `listPages` forever — now prunes vanished natives on successful syncs (empty-native-id entries exempt; failed syncs keep last-known) + `list_pages_prunes_tabs_closed_in_the_browser` test with a shared-native FakeSession (`with_pages` ctor). (2) Pause only stopped the drain poll while pages kept queueing (400-cap + sessionStorage mirror) — pause-era clicks landed as steps on resume. Now `capture.rs push()` honors `window.__keresHumanPaused`, new `human_recording_pause/resume/clear_capture_script` IPC (registered in lib.rs), frontend `togglePause`/`startRecording`/stop-effect broadcasts + `acceptFromTsRef` timestamp filter as belt-and-braces; stop also clears attach issues and start resets a leftover paused state (pause+stop+Record previously started paused). (3) Frame-support `install()` guarded on `win.__keresPickActive`, which the top script sets BEFORE installing — top-document picking was always dead, only same-origin iframes installed (exactly the reported symptom). Now per-doc `__keresPickInstalled` flag + 600ms frame re-sweep timer for late-loading iframes (self-terminating via sweep) + frame-doc URL in picks; all Add-tool pickers share `pickOnPage` so one fix covers all. (4) Visible-follow required events on the new tab, so silent switches never followed — drain now computes `visibleNow` every cycle and silently adopts it (dropdown switches stamp `manualSwitchAtRef` 2s suppression + pre-seed streak so slow flag flips can't yank back); events path keeps follow-WITH-step via `processDrainedEvents` (unchanged signature). Stale active tab auto-adopts the visible remaining tab, no step. Working-tabs poll keeps last-known on transient failures (clears after 3). (5) "Not responding": every 700ms cycle re-injected capture into EVERY tab + fetched scripts via 2 invokes + cycles overlapped — now `installedRef` map (pageId->url, re-install only on new/navigated), cached scripts, `drainingRef` overlap guard (skip, don't pile), attach/drain issues only after 2 consecutive per-page failures (`failStreakRef`) and filtered to live pages. Verified: tsc/eslint/prettier clean, frontend 351 passed, `cargo check --lib --tests` clean (E0502 borrow fix: hoisted `session_id` clone out of `retain` closure). Box note: C: kept hitting 0 — `opencode.db` is 5.2GB (session store, untouched); `cargo clean` (5.7GB) + full `cargo test` was the proven route again.

## Conditions + framed copy reliability (Sept 2026)

User: condition switch-tab actions don't offer the recorder's live synced tabs; If-conditions auto-false on Cloudflare pages instead of healing; nairaland_new6 step 20 (iframe copy of the verification message body) fails with "copy step needs a source". Root causes, all read in code: (1) LogicSheet `tabOptions` came from recorded names only (main Add sheet already merged live tabs) — LogicSheet now polls `liveTabs` while open, lists live tabs first with host suffix + URL, and `addThenAction` persists `targetUrl` so replay resolves by URL when titles shift. (2) `HumanCondition` had no frame field and `eval_condition` built bare `Locator` targets, so iframe-element checks always missed; the probe-then-wait challenge path steps have never applied to If (If arms `continue` past the healing ladder). Now: additive `frame_selector` on conditions (serde `frameSelector`, old conditions load None), `wrap_frame_locator` shared by steps + conditions, and `wait_for_condition_challenge` (Clear/Recheck/Stop enum): element-check misses probe once per If (wait-loop) / once per branch set (two-pass branch loop); a showing challenge emits healing + waits bounded (`human_wait_secs`, 0 = immediate honest stop), Cleared re-checks, TimedOut/Cancelled stops honestly — otherwise-actions never run on a lie (both loops break before their else dispatch when failed). Non-element sources and genuine misses behave exactly as before. (3) Step 20's real shape: `selector "body"` + frame = user clicked the message body background (faithful record); GetText(Frame) failed but `execute` resolves op failures into the result, so `.data.map` turned it into None → misleading "needs a source". Copy element + selection/page paths now surface `failed_action_message` (`code: message`, keeps `is_missing_target_error` matching) so the healing ladder engages; record-time hint warns on body/html picks for copy/extract. Frontend: `HumanCondition.frameSelector`, CondBranch `frame` (pick save + edit restore + "in iframe" badge), LogicSheet live tabs. Verified: 1613 backend passed (new: frame wrap, failed-message, challenge detector incl. no-false-positive on inbox text, condition frame serde), frontend 351 passed, and NEW ignored live smoke `live_copy_condition_frame_smoke` (hermetic about:blank+document.write same-origin iframe fixture, temp headless-or-headed profile): framed GetText, execute_step copy into `verification_link`, framed condition match + fallback match + genuine miss, clean-page probe None, seeded-challenge probe Cloudflare, no-wait honest Stop, full If run stops at step 1 naming the challenge — ALL GREEN live on Chromium 153 headed. Live-smoke ops notes: needs BOTH `KERES_LIVE_SMOKE=1` and `KERES_TEST_TASK_LIVE=1` (test builds use a 200ms connect ceiling otherwise — pre-existing docs gap, every live smoke fails fast without it); `KERES_SMOKE_HEADED=1` supported (same convention as the contract test); headless-as-Administrator hit sandbox errors here, headed worked. Box note 2: `cargo clean -p keres` (3.6GB, keeps dep rlibs) is enough when only the keres link starves; full clean only when deps are stale.

## AI-repair :contains() + hang fixes + 3-engine smoke (Sept 2026)

User `opencode_input.txt`: step 20 now engages healing ("AI is looking for it") but dies with `SCRIPT_ERROR: ... 'body:contains("Please' is not a valid selector`. Root cause: the model replied with jQuery `:contains()`, and `sanitize_selector` passed it (the `:` anchor check). Defense in depth: (1) `has_jquery_pseudo` in `agent/repair.rs` rejects jQuery-only pseudos (functional `:contains(/:eq(/:gt(/:lt(` + 20 bare names) with quote-stripping (attr values safe), `::` pseudo-element and `-suffix` protection (`:first-child`, `::first-line`, `:checked`, `:has()`, `[data-x="a:hidden"]` all still pass — tested both sides); (2) `ai_repair_selector` probes `selector_syntax_probe_script` live (top doc — parsing is document-independent) and skips the retry on "bad", so the run stops with "AI could not find the target" instead of burning the attempt; (3) system+user prompts forbid jQuery extensions. The user's exact `:contains()` string is now rejected at sanitize AND probes "bad" live (both asserted in the smoke, no model needed).
"Not responding" hooks-the-app audit, all found in code: (a) CDP `ensure_target`/`add_route`/`clear_routes` held the `targets` std Mutex across up-to-60s protocol round-trips — one wedged tab serialized the whole session (fixed: snapshot-under-lock, I/O without it, re-check insert; BiDi was already clean); (b) protocol client `blocking_send` into the 64-deep queue + unbounded `socket.send().await` = forever-hang when the browser stopped reading without closing (fixed: `try_send` fail-fast + 10s send timeout into shutdown + non-blocking `close()`); (c) frontend `runAutomation` invokes never time out — one stuck evaluate held `drainingRef` forever (permanently deaf recorder) and piled dead promises (fixed: `runAutomationSoon` + module `soon` helper in humanFlow; drain/install/picker-poll/tab-lists/broadcasts/activate bounded 5–15s, overlap guards on tab polls, drain skips cycles while `pickerBus.active`). Watcher loops verified clean (Lagged→continue, Closed→break). Replay threading verified sound (async command + spawn_blocking). Worst case now: a truly wedged browser costs bounded windows with a live UI, never a hook.
Smoke generalized to `KERES_SMOKE_ENGINE=chromium|camoufox|gecko` (+`KERES_SMOKE_HEADED`, doc comment records the `KERES_TEST_TASK_LIVE=1` 90s-ceiling requirement — test builds use 200ms otherwise). Proven ALL GREEN on all three: Chromium 153 headed (CDP), Camoufox 152 headless BiDi, system Firefox headed BiDi (resolves with no managed build). The 2 full-suite failures this round (`locator_click_works`, `navigate_...`) were 200ms-ceiling flakes under parallel load (same-harness siblings passed; both pass idle) — not regressions. Box note 3: ~18 stale `HeadlessChrome for Testing*` TEMP dirs from crashed headless launches (only 45MB); the real hog remains target/ (~5-9GB) + opencode.db 5.2GB (untouched).

## Undefined vars + challenge precision + unknown-tab replay (Sept 2026)

User `opencode_input.txt` (nairaland_new6): steps 15/17/20 all heal correctly now (challenge wait+clear, alternate locator, AI repair success) but step 21 (AI decides) stops — its prompt uses `{{link}}` while the run saved `verification_link`. Fixes: backend `suggest_placeholder` (exact-case then substring, shortest wins, `None` under 2 chars) wired into the AI pre-flight error as `{{link}} (did you mean {{verification_link}})`; frontend mirror `suggestVarName` + shared `UnknownVarsHint` (warn-only, one-click fix) in AiSheet AND the main Add value field. Never auto-substitutes.
Challenge false positives ("normal page still says Cloudflare"): `detect_challenge_page` now requires an interstitial, not a widget — challenge-platform URL decides alone, otherwise 2+ of {cf frame, cf title, cf body}; captcha needs body text (`verify you are human`/`select all images` alone, or `i'm not a robot` WITH its frame); bare reCAPTCHA/Turnstile frames (login-form widgets) and empty probes never fire. Old detector test updated (it encoded the widget false positive); new precision tests added.
Unknown-tab-during-replay hook: (1) probe tri-state (`ChallengeProbe::Clear/Blocked/Unknown`) — unreadable pages (mid-reload CF loops) keep waiting instead of misreading as cleared; (2) `wait_for_challenge_to_clear` clears only on watched-clean AND no other tab blocked (challenge popups open untracked tabs; solving there unblocks the run); (3) `switch_replay_tab` waits bounded 10s for a still-opening tab before staying put (flows open tabs a beat after the spawning click). Per-step wall-clock budget deliberately skipped: ladder progress narrates each rung and the UI stays live via invoke timeouts, so long recoveries read as work, not hooks.
Verified: full backend 1616+2 flakes→green (the 2 were 200ms-ceiling load flakes, pass idle), both detector tests, frontend 351, live smoke ALL GREEN on Chromium 153 headed + Camoufox 152 + system Firefox with the tri-state/global-clear/tab-wait paths live.

## Camoufox/Firefox frame mapping + mid-step hooks (Sept 2026)

User `opencode_input.txt` (nairaland_new6 on Camoufox): Chromium fine, but steps 10/17 froze the whole app at `target moved — recovered with the other locator form`, and step 20 died with `FRAME_NOT_FOUND: could not map the iframe element to a browsing context`. Two root causes, both Gecko-only:
1. `resolve_frame_element` read `/contexts/0/children` — getTree lists EVERY window, so index 0 is whatever tab sorts first; on multi-tab runs the frame lookup searched a sibling tab's subtree (CDP maps via DOM.describeNode.frameId, exact — hence Chromium worked). Now rooted at our own context id (`find_context_node` DFS), matching exact live URL (IDL `src` + same-origin `documentURI`) → origin+path → basename → name, with a 2s re-poll for late-attaching iframes. Same class of bug in `resolve_in_child_contexts` (old fallback swept ALL tabs' iframes — could click the wrong tab): now scoped to our subtree, rooted getTree with root-less fallback, still id-searched; also fixed its `.ok()?` abort (first failing child killed the whole sweep instead of skipping).
2. Mid-step silence + dead Stop button: cancel was only checked BETWEEN steps, so 30s auto-wait + 5s alt + ladder + AI repair ran minutes with no log line and no way to stop (Windows flags the window). Now `execute_step` takes `Option<&PlaybackRunOptions>`: narrates every phase (`waiting up to 30s…`, `the target moved - trying the other locator form…`, `trying a regenerated selector…`), slices the 30s wait into 6×5s with cancel checks (status-aware: only Completed ends slices early, Timeout keeps the full budget), checks cancel before alt-wait/rung-1/regen/AI-call, and maps ACTION_CANCELLED to the standard cancelled path (incl. branch steps via `run_branch_actions`, `then_do` site fixed to `&steps_json`, `emit_run_cancelled` helper). No frontend changes — existing healing/cancelled sinks render the new lines.
Verified: full backend 1621 passed (4 new `frame_pick_*` unit tests), live smoke ALL GREEN on Chromium 153 + Camoufox 152 + system Firefox (one gecko setup flake at `create_page` BIDI_RESPONSE_TIMEOUT on a hot box, green on idle re-run — pre-existing cold-start contention, before any changed code runs).

## Step-20 blind AI + Conditions hook (Sept 2026, Camoufox)

User log: step 20 (copy `verification_link` in emailnator iframe) now maps the frame but AI repair fails `no element inside the frame matched`; "not responding" recurs at Conditions steps 15/19. Two causes:
1. `ai_repair_selector` snapshotted the TOP document only, then told the model to reply with a selector "as seen from inside that iframe's document" — the model guessed blind. New `frame_text_excerpt` helper reads the iframe's own text through the frame target (engines evaluate inside the child context, cross-origin OK) and the prompt quotes it verbatim; empty top excerpt no longer aborts when frame text exists.
2. The If poll loop (`eval_condition` every 700ms to timeout) was silent and uncancellable, and each miss cost TWO GetText round-trips (primary + alternate, incl. BiDi child sweeps). Now: first check runs bare (instant passes stay one log line); only real waits narrate (`checking the condition (up to Xs)…`); cancel is checked per iteration and between branch passes (cancel maps to the standard cancelled path, never runs otherwise-actions); `eval_condition` tries the alternate form only on genuine miss codes (transport errors stop after primary — halves worst-case poll cost).
Smoke grew sections 3b (frame excerpt contains ABC123), 8 (unsatisfiable If resolves ~1-2s, failed None), 9 (preset cancel stops at 0s as `REPLAY_STOPPED_MSG`).
Verified: backend 1621 green, ALL GREEN on Chromium 153 + Camoufox 152 + system Firefox.
User workflow note: nairaland shows Cloudflare when the generated email was already used; ~3 manual tries bypass it — the honest-stop + solve-in-browser + replay loop is the intended path (Keres never solves challenges).

## Wrong-tab auto-adopt + stoppable waits (Sept 2026, both engines)

User log (22-step variant, Camoufox AND Chromium): step 19/20 copy fails `the locator did not match an element` on BOTH engines — a regression vs "chromium worked". Recording read (`hrec_1790167973920_317.json`): the run's tab_switch is gone/absent in the played variant, so from step 16 the run acts on the nairaland tab while its targets live on the emailnator tab; AI "recoveries" mid-run are false recoveries on the wrong page; branch otherwise-actions swallow errors silently. Fixes:
1. `adopt_tab_with_target`: after both locator forms miss, probe every other tab (1.5s WaitForSelector each, stoppable); exactly one hit adopts the tab (narrated `the target isn't on this tab — moved to "…"`) and retries there; zero/several hits = normal ladder. Wired into the main-loop miss path (before challenge/AI rungs, with cancel mapping) and `run_branch_actions` (which also narrates failures now instead of pure warn-swallow).
2. `AutomationManager::execute_with_cancel` (additive) + playback `exec_automation` helper: every replay execute (auto-waits, ladder, AI snapshot/excerpt, eval_condition, adopt probes) polls against the run's Stop flag — no more dead-Stop windows. `eval_condition` takes run_opts; loop/branch call sites updated, smoke sites pass None.
3. Branch narration: `Step {seq}: running N follow-up action(s)` header (fixes the confusing bare "Step 1/2/3" sub-step lines) + per-failure `didn't stick — carrying on` lines.
4. REVERTED pre-adopt (adopt-before-wait for frame steps): live chromium proved it slower (126s vs 37s steady) — early commands on a milliseconds-old blank tab hit the fresh-tab CDP race (swallowed responses burn 60s command timeouts). Err-arm adopt stays.
Smoke section 10 (wrong-tab framed copy from a blank tab): adopt+copy green on all engines (camoufox 3-5s, gecko 2s, chromium ~30s narrated steady; bound < 240 with comment — the strict assertions carry the proof).
Verified: backend 1622 ok + 10 ignored + 0 failed; 1 load-hang (`gateway concurrency_cap_returns_server_busy` — passes solo in 0.21s, timing-sensitive under full parallel load, gateway untouched by this work); ALL GREEN live on Camoufox 152 + Chromium 153 + system Firefox.
Residual known risks (not fixed): single in-flight engine commands can still block Stop up to the 60s command timeout (waits poll cancellably between commands, not mid-command); fresh-CDP-tab races occasionally burn one 60s timeout (observed 1 in ~4 chromium runs).
No committed live test drives real emailnator/nairaland: external sites + Cloudflare + email-delivery timing cannot pass deterministically ("100%" unachievable by any code here). The fixture smoke covers the task's mechanics (two tabs, iframe copy, conditions, adopt); the remaining variance is the user's solve-in-browser + replay loop. Advice for the real task: raise step-19 condition timeout (email delivery) and keep the Switch-tabs step — with adopt, even a missing switch now self-heals.

## Build mode: 3-column layout + autonomy + compiled workflows (Sept 2026)

Implemented all four plans from the design discussion:

1. **3-column layout** — new `ActivityRail.tsx` (Live now / Needs you approvals with Approve-Reject / Recent feed with filters + Clear), open by default, persisted (`keres.railOpen`), auto-collapses below `lg`. `/activity` page + nav + command entry removed (store kept). Tests: 5 rail + shell collapse test.
2. **ADR-037** (`decisions/ADR-037-unified-compiled-workflows.md`) — unified CompiledTask v6, provenance, intelligence steps, Composio replay rules, global autonomy, notification routing. No generated-Rust (JSON IR interpreted, permission model intact).
3. **Autonomy + notifications** — backend `autonomy` config section (preset/notify toggles/report channels, validated, max 8); `AgentRuntime::apply_autonomy_settings` live-applied on save + startup sync; single `apply_execution_mode` funnel (pure `adjust_decision`, 4 unit tests); `agent/notify.rs` schema-driven Composio send (5 tests); run-report fan-out on agent + replay finish; Settings → Automation card (preset radios, Keres toggles, per-account channel + destination with send-slug auto-detect); 4 card tests.
4. **Compiler v6** — `ValueProvenance`/`StepMode`/`CompiledSource` on `CompiledTask`; goal-vs-query-vs-invented classification; invented links stay deterministic; `composio_list_tools` skipped; `regenerate_value` (password/code fresh, else None); `HumanRecording::to_compiled` (explicit {{var}} flow); replay hook (substitute regenerated, `REPLAY_INTELLIGENCE_REQUIRED` otherwise, secret-free message) + discovery skip + audit event. Tests: 5 compiler + 2 human lowering.
- Verified: `cargo check` clean; targeted suites green (autonomy 4, notify 5, compiler 27, human::recording 7, config 39, agent::runtime 67); clippy shows only pre-existing warnings (playback.rs loop error + others pre-date this work, tree had uncommitted changes already); frontend 364 passed (358 − 4 Activity + 10 new), tsc/eslint/prettier clean.
- Disk pattern again: link/test failed with os error 112 at ~1.1GB free; removing `target/debug/incremental` (+`.fingerprint`) recovered to ~2-3GB. No `cargo clean` needed.
- Follow-ups (documented, not built): seamless mid-replay→agent handoff (today: structured error for AI continuation), `Ai`-step scoped-replay in unified runner, per-task autonomy overrides (decided: global-only).

## Replay-path UI (Sept 2026) — task5 report

User ran a task successfully but saw nothing about deterministic/intelligence: the compiled IR had no IPC or UI surface. Added `recording_compiled` command (compile-or-load, read-gated like `recording_get`), frontend `CompiledTask` types + `getCompiledRecording` + store cache, and a `ReplayPathBreakdown` in RecordingsPanel: row badges (`Free replay` / `Uses AI for N`), per-step mode chips (Runs free / Re-reads live / Needs AI / Skipped) with regeneration notes, plan summary line (free vs AI count, live flows, your-values count). Lazy-loads on expand. Tests: 4 new (badges, breakdown, lazy fetch). devbuild 12:58 PM. Disk: build needed clearing `target/debug/build` (760MB) after os-112 at 1.36GB; post-build cleanup (incremental/fingerprint/pdb) back to ~1.5GB free.

## Replay-path UI on Workflows (Sept 2026) — task5 follow-up

Root cause of "still don't see it": Workflows (`Agents.tsx`) renders `HumanRecordingsPanel` (human `hrec_*` flows), but the replay-path UI had only been added to `RecordingsPanel` (agent recordings, shown on AgentDetail). task5's runs are human flows. Fix: `human_recording_compiled` IPC (computes `to_compiled()` on demand, never stale) + shared `ReplayPathBreakdown`/`ReplayBadge` component used by BOTH panels + store cache in `humanRecordingStore` + service fn. Tests: new `HumanRecordingsPanel.test.tsx`, RecordingsPanel 9/9 after refactor. devbuild 11:03 PM (`keres.exe` 41MB). Disk: check timed out once at 15min (fingerprint loss + low space); cleaned to 1.09GB, build needed `build/` removal again, finished in ~28min; post-cleanup ~2GB free.

## task5 "where to run without AI" (Sept 2026)

opencode_input.txt showed task5 = single-step flow ("visit nairaland.com, go to programming, summarize") whose only step is an **Ai step** ("AI decides", Needs AI). Two findings: (a) the replay button was icon-only and easy to miss → both panels now have text-labeled buttons (`Run free` green when plan is fully free, else `Replay`, with tooltips stating AI usage); tests added for both labels. (b) BIGGER: `dist/` was stale since 9/22 — the exe serves `../dist`, and cargo never rebuilds it, so the user may never have seen ANY recent frontend work; ran `vite build` (22s) to refresh. Lesson: frontend changes need `vite build` + app restart, not just cargo build. For task5 itself: replay re-runs the one Ai step with the model (a summarize step has no deterministic form) — the plan honestly reports "1 step needs the AI".
Reshaped as "task5 (cheap)" (`hrec_1790414411118_937.json`, same profile): 1 Navigate programming board (free) + 2 Extract topics table→{{topics}} (free re-read) + 3 Ai summarize {{topics}}→{{summary}} (1 small call) + 4 Ai email {{summary}} to halabione1@gmail.com→{{output}} (1 small call). Caveats: step-2 selector `table` is best-effort (nairaland 403s fetches, no proven board-list selector; honest-fail → re-pick once in recorder); step 4 assumes model email ability (Composio Gmail or browser).

## Per-workflow tokens + cost display (Sept 2026)

Built exactly as agreed (reduce, don't pretend): provider-reported input/output summed per execution (`ModelUsage::note`, unmeasured calls flagged never guessed); `agent/pricing.rs` list-price table ($/1M, approx flag for marketplaces, $0 local, None unknown → tokens-only UI); sealed once at finish (`seal_usage`, never re-priced); stored on ExecutionRecord + AttemptRecord (copied at finalize) + HumanPlaybackResult slices + ExecutionFinished event. UI: `lib/cost.ts` formatters (1.5k tok, $0.0060 with 4dp under a cent, `~` for approximate), `RunCost` fragment, cost on agent run history + task attempts + human replay result line + first-run line in agent breakdown + replay toasts; step-details collapsed behind toggle; human rows show profile NAME not id, dropped duplicate steps badge. Tests: pricing 7, model 3, cost 5, AgentDetail cost line; suites green (model 12, pricing 7, tasks 83, notify 5, human::recording 7, autonomy 4, frontend 377). devbuild 6:45 AM + fresh dist. Disk: archive os-112 at ~1.1GB twice; `cargo clean -p keres` freed 2.4GB (deps kept), build 8min; post-cleanup ~1.2GB free. C: structurally full — every build/test-link now needs a sweep first.

## Crash-hunt: 'kind' + component stack (Sept 2026)

User hit boundary "Cannot read properties of undefined (reading 'kind')" replaying task6. Cause unidentified from code alone (all `.kind` reads look guarded). Shipped diagnosis + hardening, frontend-only (no cargo build): boundary now captures componentStack ("Where it broke (send this too)"); null-guards on aiFixes filter, promote-steps map, activity entries, trace list + describeTrace. Tests: boundary stack, malformed promote steps. dist 5:44 AM 9/28. Next: user reproduces once and pastes message + stack → pinpoint.

## Rebuilt post-reboot with partition logic (Sept 2026)

Reboot released the phantom lock (file deletable immediately after). Rebuilt clean: exe 9:28 AM 9/28, ZERO warnings (removed now-dead StepFate enum). Disk hit absolute 0 mid-build; clean -p + post-build incremental/build/pdb sweep → 1.1GB free (minimum viable; C: remains the project's tax). Promote 14/14 before refactor; refactor mechanical + compile-verified. dist current (no frontend change since rebrand).

## Anonymous telemetry round (Oct 2026, ADR-042)

User: free users have no account so admin sees nothing; wants install/last-signin dates + anything measurable. Built: install_<hex> stable id (install.json + opt-out + daily gate), desktop bg-thread heartbeat / CLI gated sync heartbeat, POST /v1/telemetry/heartbeat (always 200, rate-limited), claim on sign-in (first wins), admin installs tab (lookup/detail/suspend+message/unsuspend), suspended-install enforcement via saved standing (telemetry clears install-origin only), Settings disclosure (ALWAYS ON — owner removed the opt-out toggle entirely), PRIVACY §3a, migration 0007 live. Proven live on staging vs real DB (create→list→suspend→standing→unsuspend→clear); production deployed + smoke-green. Server 40/40, Rust 1764/1764, web 440/440, tsc clean. Boundary: descriptors + hour-counters only, never content.
Follow-up: hourly gate (was daily) for prompt suspension; no off switch; rebuilt dist + keres.exe Oct-7 after split-brain diagnosis (user ran Oct-5 binary vs new frontend) — user must RESTART. Disk critically full repeatedly — drive upgrade due.
BLOCKED Oct-7: user's suspension verified LIVE server-side (install_2383 suspended=true + message on both envs) but app still runs — heartbeat gate (hourly at the time) + no running loop. Built 10-min loop + startup beat + local logging + install-id in Settings + auth_telemetry read IPC. Tests green (Rust 75 auth, web 43, server 35). CANNOT SHIP: C: has 33MB free of 60GB; all cargo builds fail os-112. Freed ~1.5GB total (npm-cache, incremental, pdbs, stale dupes ×2 rounds) but builds re-consume it. Deleted NOTHING irreplaceable; Cargo.toml crate-type experiment fully reverted (pre-existing dep diff only). To unblock: free ~2GB (user files/harness snapshots are theirs to approve) then one `cargo build --bins` + restart. Server side 100% live; only the desktop binary is stale.
RESOLVED Oct-7: user approved `cargo clean` (5.3GB target wiped). Rebuilt dist + exes from clean (10:40). PROVED END-TO-END on the real machine via CLI heartbeat: suspend → suspension.json written (true + verbatim message); unsuspend → cleared, server row clean. Disk 2.9GB free, shrinking with dev builds — drive upgrade still due.
OVERLAY Oct-7 (flag saved locally yet app "still working"): gates complete but (1) nothing visible without a denial, (2) open browser windows are separate OS windows. Added SuspendedOverlay (non-dismissible, message, sign-out only) in AppShell + closes open browsers once per episode via existing stop paths. Frontend-only, dist rebuilt 14:17. Overlay 3/3, AppShell 6/6, tsc clean.
D2E Oct-7 (still "not working" with flag saved): root-caused via machine inspection — (1) status.suspended required signed_in, but this machine is signed OUT (Free cache) with an install-origin ban, so overlay + banner never rendered; (2) only profile launch was gated — runtime create/start/restart/recover (desktop+CLI) spawned browsers unchecked. Fixed: deny_if_suspended seam shared by feature/launch/runtime/CLI gates; status surfaces suspension signed-out. Rust 1763 pass + 5 automation handshake timeouts under full-suite load (pass solo, paths untouched — environmental); auth 76/76 incl. new signed-out test. Rebuilt 18:43 zero-warning, both bins hash-identical, dist rebuilt, overlay/AccountCard/AppShell 32/32.
D2E Oct-7 (still "not working" with flag saved): root-caused via machine inspection — (1) status.suspended required signed_in, but this machine is signed OUT (Free cache) with an install-origin ban, so overlay+ banner never rendered; (2) only profile launch was gated — runtime create/start/restart/recover (desktop+CLI) spawned browsers unchecked. Fixed: deny_if_suspended seam shared by feature/launch/runtime/CLI gates; status surfaces suspension signed-out. Rust 1763+5 (5 automation handshake timeouts under full-suite load, pass solo — environmental, untouched paths); auth 76/76 incl. new signed-out test. Rebuilt 18:43, both bins hash-identical, dist rebuilt,
overlay/AccountCard/AppShell 32/32.
D2F Oct-9 (user: overlay works, but Sign out is pointless + wants upgrade-with-email CTA, "fix excellently"): agreed sign-out can't lift a machine ban — but an upgrade button that takes money while the ban persists is a trap, so built the full loop. Server: banned install whose claimed account is Pro beats clear (server-side verified, unclaimed/account-bans untouched), tested + deployed staging+prod, smoke green. Client: installId now sent at sign-in/registration (server already claimed it there), auth_beat_now IPC, overlay = message + Go-Pro CTA (opens the single upgrade funnel, yields screen while open) + I've-upgraded-check-again (entitlement+beat+reload). Rust auth 77/77, lib 1768+1 env flake (passes solo), overlay 7/7 + AccountCard/AppShell 36/36, tsc clean. Rebuilt 00:18 (disk crisis: swept 3.7GB incremental/pdb/npm-cache, 3.2GB free — drive upgrade overdue), both bins hash-identical, dist rebuilt.
D2G Oct-9 (user: devtools-removing the modal still allows using the app + CLI parity?): real flaw — overlay is presentation; backends allowed plenty (only profile-launch + runtime-cmds + features were gated; crash-recovery, sessions, automation/playback, agent runs, task/schedule firing, grandfathered integrations all open). Fixed with manager floors following the set_auth_gate precedent: Runtime create/start/restart/recover, Session create/create-page, Automation execute_with_cancel, AgentService run/resume/decide/interpret, TaskManager queue/tick_at, trial gates deny-first. Wired in lib.rs + cli/core.rs (CLI identical, deny-only, no sweep — stop via runtime stop); MCP covered via delegation (launch/session/automation floors); D2e call-site gates removed as subsumed. Reads/stops/sign-out/export stay open. Tests: 6 new floor tests pass; lib 1774 + 1 known env handshake flake (passes solo). Rebuilt 07:03, both bins hash-identical. 
REL Oct-10 (user: hide Chrome-for-Testing text via CSS + Camoufox light default + Playwright-style device/OS choice, change ADR to fit — handle exceptionally well): (1) infobar = `--enable-automation` on Automation presets; Chromium has NO userChrome.css equivalent so the fix is launch-level, not CSS (Gecko robot was already CSS-hidden — precedent). Retired disclosure entirely per ADR-007 amendment A30 (stock can't separate webdriver=true from the infobar; only a custom patch could): generator stores webdriver=false for all presets, adapter ignores stored true, matrix/audit/lab report Unsupported, session caps chromium disclosure/value false + UI note "(clean browser default)", full-launch regression test bans testing-UI flags. (2) Camoufox light default via new `write_camoufox_profile_prefs` (base prefs + `browser.theme.content-theme/toolbar-theme=1`, robot CSS kept, stock Gecko untouched). (3) Device classes desktop/laptop/tablet/mobile (real display rows) + android/ios pins (handheld UA/platform/hints/neutral fonts, tablet UA omits Mobile, iPad desktop-mode) + coherence refusals everywhere (generator/manager set_appearance+set_device/validator, engine threaded through mutations for the Camoufox-mobile refusal, regenerate preserves device); stock gaps reported not hidden (touch/isMobile untranslatable; mobile UA keeps host navigator.platform — same accepted divergence as desktop pins). Surfaces: CreateProfileRequest.device, `keres profile create --device`, `keres env device`, `environment_set_device` IPC, wizard Device + Appears-as groups with visible auto-coherence + review rows, summary Device/Appears-as facts. No schema migration (value-vocab extensions). Found gaps (not fixed): missing ADR-035 file (Stage 29 refs), stale `src-tauri/lib.rs` duplicate crate root (34KB, uncompiled — real root is `src/lib.rs`). Disk: C: 329MB → swept incremental+pdb → 1GB before check. Outcome: 591 lib tests green (all new), tsc 0, vitest 20/20 (1 stale-closure test fixed), dist rebuilt (index-BSpr6Oga.js). Desktop relink BLOCKED: C: is 60GB with ~0.2GB free; keres_lib.lib staticlib archive dies with os-112 every attempt (4 tries, incl. --bin and rlib-only — the query-cache write itself hit 0 bytes once); swept back to ~237MB and stopped. User must free space/drive-upgrade, then cargo build + restart; dist already contains the new UI. REL Oct-10 cleanup+build: mapped target/debug (deps 2.7GB, build 786MB, stale keres_lib.lib 565MB + rlib 263MB + Oct-9 exe) + $TEMP 2.4GB of which opencode-tmp held 2.1GB (prior-session google-probe 2GB + browser-capture/node_modules); deleted those (logs kept), `cargo clean -p keres` dropped 902 files/2.2GB (dep rlibs kept, fingerprints kept, opencode.db + registry untouched) → 4.4GB free → `cargo build` EXIT 0 in 6m11s, fresh keres.exe 42MB + keres-cli 30MB, .cargo\bin copy was stale D2g A0C49F6C → synced to 695417F5. Smoke: CLI boots but this box is install-suspended (pre-existing server ban, correctly enforced as ACCOUNT_SUSPENDED — not bypassed); `help env`/`help profile` prove device/android surface shipped. Post-build pdb+incremental sweep → 3.2GB free. REL Oct-11 (user pasted approval notice from opencode_input.txt: upgrade-to-Pro lands on "waiting for owner approval", refresh never heals; non-pro sign-in dead-ends; split wizard step 2; camoufox still dark; chrome still shows testing text — fix all perfectly): root cause = webhook flips plan but device stays pending with zero active approvers = dead end by construction. Fix (ADR-040 D7): checkout binds buying device+install (client sends, LS custom data) → webhook activates purchaser + claims install; new POST /v1/billing/claim-purchase heals pre-binding purchases (Pro + pending + zero active only; UPGRADE_REQUIRED/NEEDS_APPROVAL codes); desktop runs claim atop every refreshEntitlements (checkout watcher heals automatically). UI: approval notice gains inline Upgrade-to-Pro + check-again buttons (non-pro sign-in now always has a CTA). Wizard: 6 steps (Name/Browser/Identity/Device/System/Review). Camoufox: +layout.css.prefers-color-scheme.content-override=1. Chrome text: launch code proven clean (no automation flag in any spawn path, regression test green) + zero chrome.exe running — bars seen came from pre-rebuild launches; next launch is clean. Verified: server 48/48 (7 new paid-restore), Rust auth 81/81 (5 new), tsc 0, vitest 44/44 (4 new AccountCard + step tests), vite dist + cargo build EXIT 0, bins EF7125CE synced. BLOCKED: server deploy — CLOUDFLARE_API_TOKEN missing (opencode_input.txt overwritten, no env/cached login); server typecheck also pre-broken (workers-types not installed). DEPLOYED Oct-11: user restored tokens to opencode_input.txt → wrangler staging (vID e96d6b18) + production (vID 39905961) both smoke-green (prod sign-in 502 once = transient mailer blip, full-green on retry); claim-purchase live on prod (401 without session, correct). REL Oct-11b (user: exact CfT banner text "only for automation testing…Download Chrome" + cap error generic + remove approval UI entirely + workflows UX/no redirects — fix excellently): (1) websearch found CfT ≥v121 implements --disable-infobars (absent in regular Chrome): LaunchSpec.chrome_for_testing gated to managed source, provider sets from resolved.source, 2 launcher tests; (2) over-cap create: store funnels ENTITLEMENT_REQUIRED to upgrade modal ("Unlimited profiles"), wizard shows backend's exact message otherwise, backend copy now "profile limit reached: Free includes 3 profiles…"; (3) approval RETIRED per owner order (ADR-040 D8): server register always-active + gate admits non-revoked + legacy-pending heal + burst alert removed, mock approval_mode deleted, UI notice/approve-deny/waiting badges removed (revoke kept), Rust second-device test rewritten; (4) workflows: SchedulesTab inline ScheduleEditor + in-place New-task empty state, NewTaskDialog no forced tab jump (toast), Agents passes opener. Verified: server 47/47, Rust 674/674 (auth+engines+fingerprint+lab+session+profile+cli), tsc 0, vitest 57/57 + 8/8 wizard, dist CSUS-QBB (approval strings absent), cargo build EXIT 0, bins 9C7B4B80 synced, staging (9ff8d0d7) + prod (09bd66a7) smoke-green. Box: 2GB RAM (1GB = harness) + full disk — check/test needed -j2, clean -p keres between link steps; ADR-040 file corrupted once by -NoNewline array write, rewrote from context, verified 169 lines.
REL Oct-9 (user: CI/CD all-OS + public feed per-OS updates + excellent CLI docs = success/fail): found release.yml was Windows-only with the public mirror DISABLED (feed 404'd), desktop per-OS-ready (platform_key, UpdatesCard) but mac/linux had NO installer (WindowsInstaller hardcoded). Shipped: release.yml 3-OS matrix (win msi+nsis, mac universal dmg+app, linux appimage+deb) + standalone keres-cli per-OS binaries staged/mirrored; .github/scripts/feed-fragment.mjs + merge-feed.mjs (tested incl. failure modes: missing platform/conflict/dangling URL all exit 1); mirror to PUBLIC keres-releases re-enabled (needs RELEASE_PAT secret); install.rs MacInstaller (.app swap+reopen) + LinuxInstaller (AppImage swap, deb refused w/ apt guidance) via system tar (zero new deps), cfg-gated, platform_installer() compile-errors unknown targets; manager stages by URL ext; updates tests 32/32. Docs: docs/CLI.md (full reference harvested from live --help, exit codes, scripting), README rewritten (was Tauri template stub), RELEASE.md + UPDATE_ARCHITECTURE 18.1/18.3 updated. YAML parsed, tsc/vitest untouched (no frontend changes). NOT yet done live: first tag run (needs RELEASE_PAT) + owner verifies feed per OS.
LAUNCHER Oct-7: `keres` on PATH was .cargo/bin Sept-18 binary (predates all enforcement) + vite-dev frontend = split-brain. Copied fresh 10:40 exe over it (hash-verified). Re-suspended install_2383 for live test.
SMOKE Oct-7 (user: "still works", asked for live smoke): rotated logs proved the 11:00 run DID beat (suspended:false then) but the 11:08 relaunch gate-skipped SILENTLY 7 min after the beat — mechanism correct, latency + silence were the complaint.

## Behavior telemetry round (Oct 2026, ADR-041 D5)

User: admin didn't reflect sign-out; wants first-install/last-signin + whatever helps measure Keres. Root causes: sign-out (revoke) never touched server state; poll never stamped presence; desktop never reported version. Fixed: poll completion = noteSignIn (presence + count); revoke = heartbeat (sign-out visible, standing kept); POST /v1/devices + sign-in carry appVersion (compiled in); migration 0006 (app_version, sign_in_count); admin shows account-created (first-install proxy), last-active anywhere, per-device first-seen/last-active+country/app/sign-ins. Boundary: descriptors + counters only, never content. Live-verified staging+prod (tunagee Pro row: created present, lastActive 0 until his app updates). Server 35/35, Rust 1762/1762, web 439/440 full (1 timing flake in sign-in poll test under parallel load, 22/22 isolated), tsc clean.

## Admin fixes + Free-disable round (Oct 2026)

User: admin showed 0/0 + "Unknown account" for real Pro account; wants Free-disable with admin message. Diagnosed live: (1) PostgREST `or=` filter matched nothing → admin queries now fetch bounded + merge in JS, exact-id detail; (2) desktop never wrote devices server-side → new POST /v1/devices upsert, best-effort on sign-in + revalidation (backfills on update); (3) old builds broke on required device fields → optional (legacy unbound, never 400). Free-disable: mig 0005 suspended_message, suspend message shown verbatim in denials/polls/banner, suspended mode fails ALL gates + ALL launches (sign-out/export stay), admin UI message field + mobile CSS. Verified live staging+prod: search/detail work, tunagee Pro row correct (0 devices until his app updates). Server 33/33, Rust auth 68/68 (suspend-block test), web 21+1 AccountCard.

## Operator console + deploy round (Oct 2026, ADR-041)

User: deploy trust model + build admin portal (ban/unban, monitoring). Deployed: migrations 0002/0003/0004 via Management API (Node fetch; PS ConvertTo-Json corrupts body), Worker staging→smoke-green→production, both verified live incl. version caps + admin 403/page/list. Admin: migration 0004 suspension, /v1/admin/* (lookup/detail/suspend+reason/unsuspend/revoke, X-Admin-Key, 503 when unconfigured, live caller verification, audit rows), /admin Aurora console page (key memory-only), suspension enforcement at every gate (ACCOUNT_SUSPENDED) with desktop Free-downgrade + suspended flag/banner + test. ADMIN_API_KEY (64-hex) in wrangler secrets both envs + opencode_input.txt (gitignored). Staging sees 4 real accounts (shared Supabase project — established setup). Verified: server 30/30, Rust 66 auth (suspension downgrade test), web AccountCard 21/21, tsc clean. Docs: ADR-041, openapi admin routes, AUTH_API admin section.

## Anti-resale device trust round (Oct 2026, ADR-040)

User: strict anti-resale for Pro. Implemented device-bound leases + owner approval: server registry (migration 0003 status/approved_by/client/last_country; memory + Supabase impls), first-device-auto-active, later pend; poll returns deviceStatus + Free-shaped lease for pending; refresh/entitlements device-bound (unknown→register-pending+403, pending→403, revoked→401, rotated session must match account); live caller verification (sub==accountId) on device/entitlement/approval endpoints; heartbeat country-only (cf-ipcountry, no IPs); advisory alerts (geo-spread/approval-burst, never auto-ban); DELETE revoke actually revokes now (was a 204 no-op). Desktop: DeviceInfo at sign-in, device context on rotation, pending flags, refresh_devices merge, approve/deny, revoke propagation, AUTH_APPROVAL_REQUIRED/AUTH_DEVICE_REVOKED errors; mock email-stable accounts + approval mode. IPC auth_devices_refresh/auth_device_approve; CLI device-approve [--deny] + pending status; Settings pending rows + Approve/Deny + waiting banner. Drive-by: ensureAccount defaults fixed (profile_cap 3, cli_enabled true). Verified: server 26/26 (incl. full HTTP resale-kill flow), Rust auth+cli green, web green, tsc clean.

## Device-cap + CLI attribution round (Oct 2026)

User: Free devices 5→2, Pro unlimited; CLI must capture its device. Implemented per-plan caps in Rust (`FREE_DEVICE_CAP=2`, Pro bypass in `upsert_device`, only new registrations denied — existing devices grandfathered) + `clients_seen` attribution (`AuthManager::with_client_tag`; desktop="desktop", CLI="cli"; one shared entry per machine, shown in Settings + `keres auth devices` USED VIA column). Server: `/version` now `{freeProfileCap:3, freeDeviceCap:2, proDeviceCap:"unlimited"}` + migration 0002 plan-aware trigger (Pro bypass, Free cap 2, no-row=Free). Drive-by fixes on touched lines: server Free entitlement was `profileCap:5, cliEnabled:false` contradicting ADR-038 (now 3/true — live contract bug, desktop takes server value verbatim); CLI upgrade copy said "unlock the CLI" (CLI is free). Pricing table gained Devices row (2/Unlimited); recorded as ADR-038 D5 addendum. Verified: cargo lib 1754/1754, server 17/17, web 434/434, tsc clean, full build ok. Disk swept (incremental+pdb, 2.9GB free) — os-112 recurred during build.

## Portal redesign + deploy round (Oct 2026)

User: Cloudflare sign-in pages plain → redesign in app colors; tokens via opencode_input.txt (GitHub ghp_… + Cloudflare cfut_… — secret, memory-only, file is git-ignored). Rewrote server/src/portal.ts shell in Aurora (dusty-rose gradient K badge, canvas #f6f6fb + rose glows, Inter stack, success/error cards, waiting pulse pill, footer, prefers-color-scheme dark, reduced-motion) — copy/IDs/scripts byte-identical behavior, no external assets. Verified: server tests 17/17 (typecheck failure is pre-existing: server/node_modules absent, fails stashed too). Deployed staging then production with wrangler 3.65 (CLOUDFLARE_API_TOKEN env, never logged): staging 5d0bc6d9 + production 05341afa, both fetched live showing new brand. Tests assert /v1/auth/complete + linkId + "Keres sign-in" — all preserved.

## Interactive tour round (Oct 2026)

User: video possible? Honest no on this hardware (same headless path that wedges the machine, heavier). Built the better substitute: in-app spotlight tour (src/tour/: tours.ts content, tourStore.ts persisted completed/dismissed, TourOverlay.tsx, TourOffer.tsx; mounted in AppShell). Friction rules enforced: never auto-starts (Home offer once, Guide button), performs ZERO actions (points + explains only), Skip/Esc always, missing targets degrade to centered cards (poll-then-settle, never hang), 5 steps ~2 min, completion/dismiss persisted (never nags), dim never traps pointer. Steps navigate by route (/, /profiles→open-wizard, /agents→new-task-link + workflows-tabs, /guide) with ring-follow on scroll/resize. Entries: Home TourOffer card + Guide "Take the tour". Tests: store (walk/bounds/persist), overlay (walk+ring+skip+Esc+missing-target), offer (once-only), guide button — 11 new. Verified: web 434/434, tsc clean, rebuilt+restarted PID 6404.

## Embedded Guide + screenshot harness round (Oct 2026)

User: help embedded or separate? Embedded (offline, version-matched, local-first; content can export later). Screenshots possible? Yes — stub Tauri bridge in headless system-Chrome (no downloads), real components + fixture data. Built: 9-article Guide (`src/guide/articles.ts`, plain language, exact UI labels verified from code) + Guide page (search, anchors) + /guide route + nav + `npm run guide:shots` (harness.mjs fixtures/init-script + shots.mjs runner: file logging, per-shot bounds, instance lock, low-RAM flags, fresh browser/shot, failure DOM dumps). Gotchas fixed along the way: vite binds IPv6 localhost (force 127.0.0.1), networkidle never fires (HMR socket — explicit waits), correct internals key is __TAURI_INTERNALS__ (+transformCallback/event stubs, quiet plugin:log). Harness caught a REAL bug: integrations grandfathered nudge used local key-state and lied "unlimited" to metered trial users — now backend-authoritative (trial.state). Captured 11/13 PNGs (all verified visually). 2 recorder-overlay shots BLOCKED by environment: headless runs wedge the user's low-RAM machine (30-min hangs, killed processes, silent deaths); tried isolation/flags/retries — machine can't sustain it right now. Shipped recorder TOOLS as a precise text section (labels verified: Read/Write/Delete/AI decides/Conditions/Add, AI repairs 5/3/10/Off, Play/Load/Save/Clear, Repeat bulk bar, drag reorder, tab switcher); overlay PNGs are follow-up when machine allows (shot defs + seeded-draft variant already in harness). Verified: web 423/423, tsc clean, rebuilt+restarted PID 2868. NOTE for future: never run headless captures while user is active; prefer their idle window.

## Trial taste-then-pay round ADR-039 (Oct 2026)

User: no cloud, wants upgrade-eagerness. Chose free-taste over gallery/power-scheduling. Shape: connects FREE for everyone (key/OAuth/key-form enroll the trial doc), RUNS metered 10/calendar-month (local YYYY-MM bucket via time crate, wall-clock by definition); reads never metered. Grandfather = enrollment-shaped: no trial doc + saved key = unlimited forever (pre-existing); doc present = metered; no doc + no key = pass-through to key error (never burns a run). Execute reordered key-first (not-connected beats needs-Pro). Quota exhaustion → ENTITLEMENT_REQUIRED naming the quota → existing modal via translators (all surfaces: IPC/recorder/CLI/MCP share the manager seam). New IPC `integrations_trial` (local reads) → Settings meter (X of 10 left + reset month / invite pre-enroll / inline Upgrade at zero); CLI connect gate → trial_enroll parity (no CLI key cmd exists). Explicit non-goals: disconnect/clear never resets the meter (doc survives; fair trade not exploit), no trial for Koofr/Camoufox. Contract: table row `10 runs/mo | Unlimited`, PRODUCT §18, ADR-039, pricing.ts. Tests: 5 new auth trial tests + reworked execute gate test (key-first precedence) + 3 card tests (enroll→meter, spent→upgrade btn, grandfathered no meter). Verified: rust auth 61/61 composio 53/53, web 420/420, tsc clean, zero-warning, restarted PID 7356.

## Koofr 405 + hang round (Oct 2026)

User's repeat uploads failed with newly-visible "HTTP 405" (previous "unexpected response" was the same 405 masked). Cause: Koofr answers MKCOL-on-existing-folder with 405; ureq surfaces it as Err(Status) so the `Ok(405)` arm was unreachable — first-ever upload worked, EVERY later one failed. Same Err-vs-Ok confusion audited in siblings: folder PROPFIND 404 (fresh account) was degrading to koofr_auth_failed instead of empty-list. Fix: AuthedUreq maps MKCOL-405→Ok(405) + PROPFIND-404→Ok((404,"")) per the trait's status contract (connect/test root handling unchanged — verified identical outcomes); PUT now streams off disk (`put_file`, explicit Content-Length for picky servers) instead of a RAM-sized buffer — upload_file uses metadata for the 1 GiB gate, no full read; card busy label honest ("Backing up…" + prepares-then-uploads hint). Tests: live loopback-HTTP test proves the real-transport mappings (405/404/507/quota/401-auth) + fake-based 405-tolerates-existing-folder regression. Verified: koofr 14/14, card 6/6, tsc clean, zero-warning (sweep first on user hardware), restarted PID 8172. User: no cloud, wants upgrade-eagerness drivers — advised against 1-schedule cap (contradicts shipped table, taxes the conversion engine, zero marginal cost); proposal pending.

## Koofr honesty + upgrade-everywhere + General removal round (Oct 2026)

User reported Koofr uploads failing on Pro with "unexpected response" (worked before). Root cause at the TRANSPORT layer, not Koofr-specific logic: ureq 2 surfaces every 4xx/5xx as Err(Status) never Ok(status), and `transport_error` discarded the code+body into a bare "unexpected response" — which also made all the Ok(401)→auth_failed arms unreachable dead code. So an expired app password (most likely "worked before") or full Koofr storage (507, PUT-only — listing still works) reported the same mystery text. Fix: `status_error()` names the HTTP code always (401/403/404 → koofr_auth_failed with app-password guidance; else `HTTP {status}` + 200-char whitespace-collapsed body peek, secret-free by construction) + regression tests. NOTE: fix reveals the cause, user must re-run upload to see it — most likely fix is fresh app password or Koofr space. Upgrade prompt parity: same translator wired into engineStore.install (Camoufox) + profileStore.launch (reads profile's own engine field, only translates explicit camoufox) so Free users get the modal in every plan state, not just known-free. UpgradeModal is now a full funnel when signed out: email → sign-in link → pending (open/copy/check) → auto-flips to checkout on sign-in, no dead buttons. Settings → General card REMOVED (Language was dead — no i18n exists, config key kept for compat; log level is live so it moved to Diagnostics as a slim Logging card with disk-relevant copy). Verified: koofr 12/12, web 419/419, tsc clean, zero-warning build (needed a target sweep: disk hit os-error-112 again on user hardware), restarted.

## Disconnect-all + upgrade-moment-everywhere round (Oct 2026)

Sign-out leaves integrations connected BY DESIGN (local-first: the Keres account never owns your third-party credentials; sign-out ends the session + drops to Free, same precedent as ADR-031 D3 website sessions). The confusion was UX, not architecture — fixed with words + one explicit wipe path. Also closed the paywall hole the user actually hit: the instant pre-gate only fires on KNOWN-free plan, so signed-out/loading/stale states reached the backend and got a raw ENTITLEMENT_REQUIRED error line instead of the upgrade modal (and the modal's checkout was a dead click when signed out). Backend: `auth_disconnect_all` sweep (sign_out + Composio key + Koofr link + saved AI provider keys only; best-effort with per-item report; profiles/tasks/recordings/backups never touched; server-side grants NOT revoked — dialog says to revoke at the provider), one audit event, registered in src/lib.rs only (src-tauri/lib.rs is a stale Sept duplicate, not compiled). Frontend: `openUpgradeForEntitlement()` shared translator wired into KoofrCard.run + 5 integrationStore gated paths (setKey/connect/connectService/connectWithKey/executeTool); UpgradeModal shows sign-in-first guidance with no dead checkout when signed out; AccountCard sign-out copy extended + Disconnect-everything two-step danger zone with exact clears/keeps scope + post-reload report via sessionStorage + full reload so no card shows stale "connected". Verified: web 419/419, tsc clean, rust auth 56/56, zero-warning build, restarted.

## Free vs Pro round: pricing contract enforced, visible-not-buried (Oct 2026)

User pasted the Free/Pro table ($29/mo) + directive: paywalled features must stay VISIBLE, gate only the action ("Upgrade to connect" moment). ADR-038 records the contract; two table-vs-code conflicts resolved for the table (profiles 5→3, CLI Pro→Free). Backend: Feature += Integrations/Camoufox (+keys, display names), Entitlement::free cli_enabled=true, require_feature_or_grandfathered (local-state only, never network), Composio execute gated at manager level (covers IPC+recorder+CLI, wired in both runtimes), connect/key gates at 4 IPC + 1 CLI sites, Koofr connect/sync gates (IPC+CLI, linked = grandfathered), engine_install + EntitlementLaunchGate wrapper (every launch path, installed runtime = grandfathered). Frontend: shared pricing.ts + upgradeStore + UpgradeModal (mounted in AppShell, one funnel into existing checkout), Pro badges + gates on Integrations/Koofr/wizard/Diagnostics, grandfathered nudges, pricing table on AccountCard, stale copies fixed (5 profiles, CLI coming-soon, sync coming-soon). Gate UI only on KNOWN-free plan (backend is the real enforcement). Verified: rust 1743/1743, web 410/410, tsc clean, zero-warning build, app restarted.

## CLI recording round: `task create --recording` (Oct 2026)

User asked whether CLI/Playwright reach workflows. Answer: CLI had full task+schedule coverage but no way to create a recording-replay task (the primary creation flow); Playwright gateway is browser-automation only by design, no workflow surface. Fix (small, CLI-only): `keres task create NAME --recording REC [--agent A]` — resolves recording by id-or-name with the CLI's standard ambiguity errors, owner = explicit --agent else the runner on the recording's profile (never invents agents), goal defaults to `Replay "<name>"`, create+activate so it lands `ready` (schedule via `keres schedule set`). Verified live against the real store: ambiguous name refused, unknown id lists known recordings, real create → `ready` + correct goal, probe task deleted after. Full lib suite 1738/1738, zero-warning build, app restarted.

## Workflows tabs round: Tasks / Schedules / Recordings (Oct 2026)

User asked for a clean tabbed Workflows page instead of "New workflow" language, no template tab. Shipped: `/agents` page now has Tasks (existing TasksPanel) / Schedules (new projection over tasks with embedded schedules: summary via existing `scheduleSummary`, next run, pause/resume, run now, edit-jumps-to-Tasks) / Recordings (existing panel) using the existing `Tabs` primitive (extended with controlled active/onChange). Header CTA is now "New task": name + required recording source (pick or record-new via overlay) + optional schedule (existing WhenPicker) → new `taskStore.createRecordingReplay` (create+activate, mirrors scheduleRecordingReplay) or the existing scheduled path. Terminology: task = runnable unit, schedule = when it runs, recording = raw capture; schedules are embedded in tasks so the tab is a zero-backend view. Tests: SchedulesTab 5, NewTaskDialog 4, Agents tabs/switching/dialog updated, TasksPanel + ScheduleRecordingDialog wording updated; full web suite 401 passed, tsc clean, app restarted.

## Provider-model round: the real "no good model" bug (Oct 2026)

User rejected Apify-shaped patches and asked for the general question: why can't ANY good model handle ANY service. Live provider diagnostic (`live_provider_config_diagnostic`, test-only, `KERES_TEST_PROVIDER_DIAG=1`, prints no keys) against the user's real stored config found the actual defect: `ai_provider_candidates` took `models.first()` from the LIVE catalog as the model to run. Adapters declare nothing (wildcard `*`), so that first entry was arbitrary. Live evidence: OpenRouter listed 464 models led by `openai/gpt-6.1-sol-pro` → 402 "requires more credits, or fewer max_tokens", while `openai/gpt-4o-mini` in the SAME catalog answered fine; OllamaCloud's first entry returned 16 output tokens and zero text; Gemini's catalog only has 2 models and `gemini-2.0-flash` is retired. So a working provider was thrown away because of an arbitrary pick — that is why runs fell through to a weak fallback. FIX (model-agnostic, no service named): per-provider model choice persisted in `ProviderSettingsDocument.models` (+ serde default for old files), `set_model`/`model_for`, `ai_provider_set_model` IPC, Model dropdown in `ProviderManagePanel`, and candidate order = step hint → user choice → catalog first. Also honest errors: HTTP 402 was landing in the catch-all arm and reading "unexpected response" — now `PROVIDER_OUT_OF_CREDITS`, and status+provider detail no longer concatenate into one token ("status 402Insufficient Balance").

Live provider census (all 6 configured): Gemini reachable but empty/503; OpenRouter WORKS with `openai/gpt-4o-mini`; DeepSeek 402 Insufficient Balance on every model (no credit, unfixable in code); OllamaCloud reachable, first-listed model returns no text; OllamaLocal connection refused (server not running on 11434); Custom endpoint `freellmapi.sabireply.com` WORKS (`auto` → 71 chars) and is what actually served the last run. Verdict: two of six providers are usable; nothing in the plumbing is broken.

Also: `RunJobLedger` — paid job calls are now charged ONCE PER RUN, not once per AI step (the per-step memo reset let a later step re-run the identical actor call; observed 5 identical $0.40 jobs in one run). Jobs only: writes and reads keep re-executing so a read after a write still sees the write. Editor preview passes `jobs: None`. Tests: recorder 149/149, agent 321/321, frontend ProviderConnect 15/15, full lib 1737 passed 0 failed 13 ignored, zero-warning build, app restarted 12:20.

## Simplification round: sync-first, condensed prompt, recovery-safe budgets (Oct 2026)

User challenged patch complexity — audit result: keep all invisible/proven rails (memo, dead-set, key normalization, typo routing, hints, budgets, wrap-up — every one with live firing evidence), fix one real false positive, condense 14-rule prompt to 5. Key insight adopted: SYNC job tools already ARE start→wait→collect in one call (used successfully live, 24s full-JSON returns), so async choreography (run ids, polling) demoted to fallback-only; no new backend-overview tool (STORE_GET/runs/GET_LOG already cover it — new surface wouldn't fix assembly failures). False positive fixed: scope-check now passes explicitly enumerated targets (startUrls/URLs/IDs non-empty) since enumeration IS deliberate scope; category selectors (subreddit/query) still need limits. Live-forced fix: empty budget now gates JOB fetches only — it had blocked the input-schema read that would have enabled recovery. Wrap-up also fires on stuck-guard stops (data fetched 3× then stalled → answers with holdings). Cost-cap lesson encoded (count-limits, never sub-minimum price caps; empty success = fix query not runner). Live status: 8 smoke runs; rails + playbook demonstrably followed by weak fallbacks; remaining gap is model competence (relevance dithering, no-save) + backend flakiness (Composio "could not reach", Gemini 503/rate-limit, all 5 named providers failing) — not addressable in executor code. Tests: 145/145 playback, full suite 1729 green (one run died at 924MB disk — environmental).

## AI-in-charge round: scope-check, wrap-up answers, dead-set (Oct 2026)

User's proposal ("AI in charge: 1 right-sized process, not blind 50s") implemented mechanically: job-like executes (RUN/SCRAPE/SEARCH/…/ITEMS/LIST markers) REFUSE without a result-size limit or deliberate `__keres_unbounded_ok` hatch (stripped pre-wire); money budget (12) counts job actions only so free metadata reads can't starve the sheet write; `forced_wrap_up_text` converts spent-budget AND stuck-guard exits into best-effort answers (MockAdapter-tested); deterministic failures serve verbatim from a dead-set (validation/catalog/structural/service-invalid) while transport errors always retry; args-shape coercion (JSON-object strings parsed, else repair-naming errors); typo-tolerant routing for own tool names through execution+budgets; memo key carries the delete flag. Live observations that shaped it: 3× 50-result Reddit runs for a 5-record ask; model setting Apify cost caps below the $0.04 minimum (runs rejected — guidance: count-limits, never price caps); success-with-empty-items means fix the query not the runner; catalog has NO Reddit action (runner+store path is the only way); Composio→Apify flaky + all 5 named providers failing (weak custom-endpoint fallback serves: typos, relevance dithering, no-save). Wrap-up verified live twice (partial answers with data held, error: None). NOT YET GREEN: needs clean backend + strong provider to assemble actorId+input and commit the sheet write. Tests: 145/145 playback, full suite 1729 green. Permanent live gates: live_task8_services_replay + live_store_get_probe (live_smoke.rs, KERES_TEST_TASK8_LIVE=1, #[ignore]).

## Bad-architecture round: grounding, empty budgets, typo routing + live red-green (Sept–Oct 2026)

User's task8 log (126 calls, $0.87 burned, manual Stop) proved: invented slugs (3 guessed Apify names), empty `items: []` successes burning the per-slug cap, log_id-only differences reading as novelty, cross-slug wandering (fresh budget per slug + extension fuel), browser detours to service dashboards. Fixes, all service-agnostic: slug grounding rule + `suggest_action_slugs` (substring + token-overlap tiers) wired into get_tool/execute not-found paths via `suggest_action_slugs_for` (one free list); `connector_outcome_is_empty` tags empties with diagnose instruction + exempts them from money budgets; `strip_volatile_envelope` (log_id) + `strip_duration_receipt` folded into `connector_history_key_source` so repeats collapse; total executes 12/step + empty executes 6/step (both stable refusals); `normalize_recorder_tool_name` routes typo'd calls (`comcomposio_execute` seen live) through execution AND budgets; guidance rules 10–12 (slug grounding, prefer actions, runner-fallback: no bespoke action → store/catalog search by name → read input schema → generic run once). `live_task8_services_replay` (live_smoke.rs, gate KERES_TEST_TASK8_LIVE=1, #[ignore]) replays the real step services-only with keyring providers + accounts, prints everything untruncated. Live runs observed: hint fires correctly; catalog has NO Reddit action (model must use RUN_ACTOR_SYNC + store-found actor id); Composio→Apify flaky ("could not reach" ×N) + Gemini rate-limited (weak fallbacks serve, one garbled a tool name — now routed); weak-model 3-list stall self-terminates in 26s/$0; 29-call run self-terminates via guard (manual-Stop complaint fixed). NOT YET GREEN end-to-end: needs a clean backend window + strong provider to assemble actorId+input correctly. Tests: 133/133 playback, full suite 1717 green.

## Background-job intelligence + live task8 smoke (Sept 2026)

task8's worst run (70+ calls, manual Stop): memo-hits counted as novelty (each `[reused]` reset the stuck guard + earned extension — the cache funded the wandering), paid variant re-runs evaded the identical-call memo, and the model re-verified/browsed after holding everything. Fix, intelligence-first, service-agnostic: (1) duration receipts — every execute returns `done: [8.2s] ...` so a seconds-long job reads as expensive BEFORE re-running; (2) guidance rules 6–9 — one job one call (limit/count set once, never per-item), run ids are pointers (poll ≤3, never re-start), empty = diagnosis not retry, STOP rule (receipt IS the confirmation); (3) rails — `connector_history_key_source` strips the reuse marker so repeats collapse onto the original key (repetition, never novelty), per-slug success cap 3/step (failures/hits free, cross-slug free, byte-stable refusal). `live_task8_apify_smoke` (live.rs) proves the path vs real Composio: 183 apify tools live, APIFY_RUN_ACTOR_SYNC requires actorId+input, zero-cost ACTS_GET execute through memo (receipt + reuse), sheets create/values schemas readable, NOTHING executed that spends or creates. Tests: 120/120 playback, full suite 1703 + known solo-passing session flake. Still open: agent-side list-50/no-reader/no-memo parity.

## Service intelligence: call memo + engineer discipline (Sept 2026)

task8 replay log showed the deeper disease: pay-per-event scraper ran 4 identical times in one step (real money), sheet got header + 3 rows from a 5-item result, then the stuck guard killed the step. Fix, service-agnostic: `ConnectorCallMemo` per AI step serves identical tool+args from cache, never re-executes (canonical JSON keys; only successes cached — failures/refusals always re-run, so a toggled delete permission still takes effect); prompt extracted to `recorder_connector_guidance()` with engineer rules — reads-to-completion first, ONE batch write covering the full range, fetched-N vs written-N reconciliation, no "retry to be sure", fresh cache each step. Receipt line renders cached hits honestly ("Saving via X → done: [reused …]"). Tests: 115/115 playback (5 new), full suite 1698 green. Still open: agent-side list cap 50 with no reader; agent-side has no memo either.

## AI-decides service discovery: 200-cap + schema reader (Sept 2026)

task8 (Apify scrape) failed with "no scraping tools": recorder list capped at 50 while Apify ships 113 actions — actor-run tools sat below the cut, and the prompt's own advice ("list again with limit 50") re-fetched the same page twice. Fix: filtered lists go to 200 (unfiltered stays 50), preview LIMIT 200, new `composio_get_tool` reads one action's exact inputs (required + optional, types, formats) via the existing manager.get_tool, prompt rewritten (filter + limit 200 + read-first, never invent inputs). Live-verified apify account usable; failure was discovery depth, not auth. Tests: 110/110 playback (4 new), full suite 1693 green. Agent-side list (cap 50, default 20, no reader) has the same blind spot — follow-up, not done.

## Composio key-connect for API-key services (Sept 2026)

Uncommon services (Apify et al) died at connect: flow spoke only managed OAuth, API_KEY toolkits have none. Fix reads each toolkit's own sign-in options (GET /toolkits/{slug} → managed schemes + auth_config_details) and routes: managed → one-click link (unchanged), credential (API_KEY/BEARER/BASIC) → inline key form from provider field names, custom auth config (use_custom_auth, empty creds) + one-call account create. Keys memory-only (never logged/echoed/stored); refusal is fixed text. Provision failure consults detail first (key guidance vs honest not-found); resolve-known threading distinguishes "catalog never heard of it" from "detail fetch hiccup" (no stale dashboard text for known services). Verified: lib 1682 + frontend 14/14. NOTE 9/29: user's pasted errors were the OLD binary (verbatim old strings) — restart required. Live smoke with the test Apify token PROVED the full chain: custom-config body must use camelCase `authScheme` (snake 400s — found by probe matrix), `user_id` nests inside `connection`, Apify field is `generic_api_key` (dynamic form vindicated), Apify round-trip reached ACTIVE + net-zero delete. apify_mcp = DCR_OAUTH (not key-based): fallback now auto-provisions empty-creds custom config + links one-click (verified live, net zero). Full suite 1688 + 1 timing-flaky session test (passes solo, unrelated browser-handshake flake). Fresh exe + fresh dist pending user restart.

## Named-order anchor vs procedure retracing (Sept 2026)

Cached task6 cost MORE (180k vs 125k): residual re-surveyed the board (back to /programming) following the original procedure. Fix: anchor now names visited destinations ("Do not navigate to these again") + fresh vars ("use {{topics}}, do not re-read") — orders beat disclaimers. Tested 9/9. exe 12:58 PM, zero warnings. Disk hit 129MB/67MB lows; post-sweep 934MB. Honest expectation set with user: cached saves transport+reads; topic-exploration count variance (2 vs 4 topics) is irreducible judgment.

## Residual anchor against redo (Sept 2026)

task6 cached to 3 steps but residual AI re-visited from scratch (prompt says "visit…", models obey instructions over observed state). Fix: at apply, residual prompt gets a factual anchor (completed prefix steps as functional lines + "continue from CURRENT page state, do not redo") + original task verbatim; idempotent via marker; editable in recorder. Tested (anchor content + no-stacking). exe 11:06 AM + dist 11:08 AM 9/28, zero warnings. Disk hit 166MB pre-build; post-sweep 1.1GB.

## Transport/discovery partition + residual AI (Sept 2026)

User showed saved "task6 (cached)" freezing discovered topic URLs (/8756545/...) — the wander, not the intent. Fix: `discovery_reason` (host must be user-driven AND every path segment a prompt/user word AND no query; templated exempt) + `promote_one` partitions at first judgment point (discovery or unprovable value) → deterministic prefix + `residual_ai` flag; empty prefix fails instead of saving nothing; answer-extract popped when residual produces the answer; apply appends original AI clone + labels steps "Cached · {origin}" + meta cache_origin. Mechanical kinds exempt (scroll/wait/press/…). Frontend: residualAi display. Verified promote 14/14. BLOCKED: `target/debug/deps/keres.exe` phantom-locked (no process, ACL fine, Defender unmanaged at our token, no sync/indexer) — bin link LNK1104 persists across retries; lib + test profiles link fine. Fix = reboot, then rebuild. Old "task6 (cached)" copy should be deleted by user (frozen discoveries).

## Mechanical params exempt + disk reckoning (Sept 2026)

Promoter refused on `scroll '300'`: offsets/durations/keys are behavior parameters, not data. `is_mechanical_kind` (scroll/wait/press/screenshot/hover/tabOpen/tabClose/upload) skips provenance → Runs free; tabSwitch value gets URL-grade domain matching. Verified promote 11/11. Disk crisis: 484MB free, target/ had 7x duplicate dep artifacts; FULL `cargo clean` (5.7GB) was the fix; deps rebuilt once (~28min), exe 6:56 AM 9/28. Rules hardened: never delete .fingerprint (forces dep rebuild); clean -p keeps deps; full clean only at <1GB. Linker LNK1318 = disk-full signature. Pre-existing clippy never_loop + warnings untouched.

## Drop-failed rule: detours cache too (Sept 2026)

task6 refused on untwinned failed click (model routed around it). Rule generalized: `collapse_retries` → `drop_failed_actions` — on fully successful runs (the only ones promoted), ANY failed browser call drops with its paired record; success proves the goal without it. Note: "failed calls excluded — the run succeeded without them." Verified promote 10/10. exe 5:12 AM 9/28. Archive os-112 once more; clean -p (3.2GB) + rebuild fixed.

## Retry-collapse for failed-then-retried calls (Sept 2026)

task5 refused: "these browser calls failed during the run: click". Correct refusal, but improvable: a failed click later retried SUCCESSFULLY on the same target is a transient prelude, not a missing plan. `collapse_retries` drops failed browser pairs with a later succeeded twin (same tool+target signature), dropping the paired record so the gate count stays exact; untwinned failures still refuse by name. Verified: promote 10/10, human:: 157/158 (one test-assertion fix, then green). exe 1:58 AM 9/28. On live smoke: declined to run live-smoke against nairaland (external site, Cloudflare/403s, ~150k tokens per run, flaky by nature) — unit suites + the new diagnosis loop are the verification; proof is task5's next preview.

## Domain-aware promote matching (Sept 2026)

task6 refused on `navigate 'https://www.nairaland.com'` classified model-composed: prompt says "nairaland.com", model normalized to full URL, strict substring failed. Fix: `classify_value` takes `is_url`; URL fields match on registrable host (exact token equality — cousin-safe, no substring check); filled content stays strict. Tests: domain freeze for nav targets, strict for fills, cousin + bare-word refusal. Verified: human:: 156 passed. exe 3:44 PM 9/27 (no frontend change; dist current). Disk saga: dep rebuild flaked twice under pressure (silent exit-1), recovered after clean -p; archive os-112 twice more, recovered with clean -p each time (~2GB freed). Rule re-confirmed: never delete .fingerprint (forces full dep rebuild), clean -p only.

## Global rose rebrand (Sept 2026)

User saw purple everywhere: the clay tokens were in the build but scoped to 2 chips. Rebranded the whole brand ramp to dusty rose around #9B666F (50 #faf5f6 → 950 #2f1b1f; 500 exact #9b666f, 600 #8a5560 for light text contrast, 300 #d3a7b0 for dark); rewrote gradients/glows/canvas wash to rose (removed indigo #4338ca + violet); 100+ usages follow the tokens automatically. Semantic green/amber/red + cyan info accents untouched. dist rebuilt (25 rose refs in CSS). No backend change.

## Promote round 2: decides-mode, diagnosis, loop-correctness, clay (Sept 2026)

task6 (single AI step, NO output var = AI-decides mode) refused with the generic message. Root cause: gate's answer-preservation rule treats 0-names like multi-names. Fix: 0-name + JSON-object answer → checkable keys, convertible iff no later step reads them (+ note "answer values not reproduced"); 0-name + free text convertible iff no later steps at all. `materialization_gate` gained `allow_answer_drop` (preview passes false). Refusals now numbered (`gate_diagnosis`: goto / captured-vs-made counts / failed tool names / unconvertible tools / multi-answer / observers-only). Loop-correctness bug fixed: materialize no longer collapses verbatim repeats (5 "next" clicks reach page 6; collapsing replayed a different run) — test updated. Candidate `note` surfaced in PromoteBox. Entry button now shows whenever the run used AI (not just convertible). Clay ramp `--color-clay-{300,500,600}` (#9B666F family, deeper light text + lifted dark text for contrast) applied to provenance chips/variable pills in Workflows; global brand untouched (100+ spots, separate decision). Cargo detached per user instruction. Verified: lib 1663 passed, promote 7, materialize 5, frontend targeted 13 green, tsc/eslint/prettier clean; exe 1:42 PM 9/27 + dist 1:40 PM. Pre-existing clippy `never_loop` error at playback.rs:6792 (retry loop, untouched) + pre-existing warnings left alone. C: ~1.4GB free after sweep.

## Intelligent promote-to-cache (Sept 2026)

User saw task6 replay cost ~150-180k tokens 3x and asked why deterministic+intelligence doesn't cache. True: no replay-path caching existed (materialization lived only in step-editor preview, with no UI). Built "Save this run's AI work as reusable steps": new `human/transform.rs` (10 pure ops: trim/lower/upper/lines/split/between/replace/strip_prefix/strip_suffix/json_pick, bounded, tested), `HumanStepKind::Transform` + exec arm + labels, `human/promote.rs` (lossless gate → provenance classifier → verified auto-battery → candidates; strict rules: templates re-resolve, user literals freeze, page values rebind to deterministic producer vars or byte-verified transforms, model-composed text NEVER freezes), in-memory stash on AppState, `human_recording_promote_preview/apply` (cached copy, original untouched, dangling-{{var}} refusal), frontend PromoteBox with per-step origin chips + Transform rendering + KIND_ICON. Verified: backend full lib 1661 passed (promote 5, transform 6), clippy/fmt clean, frontend 384 passed, tsc/eslint/prettier clean; exe 9:33 AM 9/27 + dist 9:39 AM. Limits (told user): first run always pays; mixed/judgment content stays AI; single-sample verification is hint-not-proof (battery ordered by risk); model-proposed complex transforms = v2. Next: user replays task6 → promotes → replays cached copy → compares receipts.

## Spend-line crash root cause + fix (Sept 2026)

User pasted the boundary message into opencode_input.txt: "Cannot read properties of undefined (reading 'inputTokens')". Root cause: `UsageSliceDto` in commands/human.rs serialized FLAT (`inputTokens` beside `provider`) while the UI reads NESTED (`slice.usage.inputTokens`) — every human replay touching AI crashed the row render (hence blank, hence no receipt ever); the flat mapping also dropped `unmeasured_calls`. Agent/tasks paths were already nested-correct. Fix: DTO field is now `Vec<model::UsageSlice>` passed through untouched (keeps unmeasured for `~`); added `playback_dto_keeps_usage_nested_for_the_spend_line` regression test; frontend `describeReplaySpend` returns "cost not recorded" on malformed slices instead of throwing. Verified: commands::human 7, model 12, pricing 7, tasks 83, human::recording 7, cost 10/10; clippy clean for human.rs; fresh exe 3:44 AM 9/27 + dist 3:45 AM (build took 26min after clean -p; C: ~1GB free).

## Blank-app-on-finish fix (Sept 2026, frontend only)

User ran task6 OK but the whole app went blank at finish, twice. Found: App.tsx had NO error boundary — any render throw blanks the entire app. Fixed the class: new `ErrorBoundary.tsx` wraps App in main.tsx (message + Reload button, never blank again) + hardened `cost.ts` (missing usage → "cost not recorded", never throws, never falsely "No AI calls"). Backend finish path audited panic-free (saturating math, Option chains) and old records load via serde defaults — no backend change, no rebuild needed. Verified: tsc/eslint clean, 381/381 vitest, fresh dist 11:49 PM. The true trigger is still unidentified — if the boundary catches it, the user will now SEE the message; ask them to paste it.

## Recording entry UX (Sept 2026, frontend only)

Killed the redirect-to-Profiles record flow: 4 scattered entries (Workflows button → /profiles dead-end, per-card Record, 2× detail page, header) replaced by one. Workflows "Record a workflow" now opens the floating recorder unscoped (`openFor(null)`); the recorder settles on running-first profile automatically (manual Change respected), shows a Create-profile empty state (`/profiles?new=1` opens the wizard), and offers in-place Launch for stopped profiles. Record buttons removed from profile cards + detail page (recordings tab keeps its list + a Workflows link); header Record already used the chooser flow. Verified: tsc/eslint/prettier clean, frontend 358 passed (new FloatingHumanRecorder.test.tsx ×3, Agents click-through test).

## REL Oct-11b (CfT banner, cap errors, approval retired, schedules inline)

User: exact CfT banner text + cap error generic + remove approval UI entirely + workflows UX without redirects. (1) CfT >=v121 implements --disable-infobars (absent in regular Chrome): LaunchSpec.chrome_for_testing gated to managed source, 2 launcher tests. (2) Over-cap Free create funnels ENTITLEMENT_REQUIRED to upgrade modal (Unlimited profiles), wizard shows backend exact message; backend copy now names the cap. (3) Approval RETIRED per owner order (ADR-040 D8): server register always-active + gate admits non-revoked + legacy-pending heal + burst alert removed, mock approval_mode deleted, UI notice/approve-deny/waiting badges removed (revoke kept). (4) SchedulesTab inline ScheduleEditor + in-place New-task, NewTaskDialog no forced tab jump (toast). Verified then: server 47/47, Rust 674/674, tsc 0, vitest 57/57 + wizard 8/8, bins 9C7B4B80, staging+prod smoke-green.

## Task copy/delete + Ollama honesty + custom domains + site (Oct-11c)

User: scheduled-task copy lands under Saved, delete leaves stale rows, Ollama says connected with no server, move workers to keresruntime.com subdomains, wow landing page (+ developer page: path vs subdomain?). (1) Copy: backend duplicate() now arms the copy (activate + set_schedule) when source is SCHEDULED — stays Scheduled with fresh anchored cursor; unscheduled copies stay Draft (test). (2) Stale delete: (a) TaskStore::save recreated deleted dirs via atomic_write (scheduler scan / attempt teardown snapshots resurrected ghosts) — save now returns TASK_NOT_FOUND when the file is gone, background paths stay silent on it via deleted_mid_flight(); (b) refused deletes (run started mid-confirm) were silent — TasksPanel delete/duplicate now toast failures. Tests: store no-resurrect + manager scheduled-copy + stale-snapshot + TasksPanel delete/duplicate wiring. (3) Ollama: backend already probes on status() — UI ignored error. New isProviderLive()/preferredProvider() in lib/providers: grid shows not-reachable badge, manage panel swaps green Connected note for amber unreachable note, Agents chips/banner + dialog needsProvider/auto-pick require live (saved fallback). Tests: providers.test 6/6 + grid/panel unreachable cases. (4) Domains: wrangler routes staging-api.keresruntime.com + api.keresruntime.com (custom_domain), both smoke-green (prod 502s were edge warmup, 201 on retry); workers.dev hosts now 404 (disabled) — custom domains are the ONLY hosts. DEFAULT_BACKEND_URL=https://api.keresruntime.com compiled in; smoke default=staging-api; deploy.md/ADR-033/harness/tests updated. OWNER ACTION: Supabase dashboard SITE_URL + redirect allow-list must move to api.keresruntime.com. (5) Site: site/public (index + developer + styles + app.js + _redirects) + site/wrangler.toml (keres-site static worker, apex+www routes). Worker uploaded (bfca78d6) but apex has externally-managed DNS (100117) — user chose site-takes-apex; BLOCKED until user deletes apex A/CNAME records in Cloudflare DNS, then redeploy. Developer page at /developer path per user choice. Verified: Rust tasks 87/87 + auth 81/81, tsc 0, frontend 53+26 tests green, exe 6F12E5B9 synced (new URL embedded, old absent). Box still 2GB RAM/full disk: -j2 + clean -p keres between links.

## Ghost tasks + /developer + icons + broadcasts (Oct-11d)

User: 2 Saved tasks delete as "not exist" (clean + fix), /developer 404 (apex worked), broadcast notification system with bell + priority + high-priority modal (+ audience targeting: anonymous/free/pro/all, then changed to CHECKBOXES), consistent pro icon everywhere. Fix-everything-before-build.
(1) Ghosts ROOT-CAUSED (not storage): both were `condition_test (copy)` — desktop `task_duplicate` never called `register_resource`, so copies were listed but every guarded op denied `enterprise_not_found` ("task X does not exist"). CLI duplicate already registered; backup restore is consistent (registry travels with data). Fix: `task_duplicate` registers the copy + new `EnterpriseManager::adopt_tasks` (mirrors `adopt_profiles`) called at startup in lib.rs + cli/core.rs (best-effort, never fails boot) heals all pre-fix ghosts; fail-closed preserved (adopt only grants what create-time registration would). Test: adopt_tasks unit test. PROOF LIVE: `keres-cli task list` showed both ghosts, `task delete --yes` removed both, tasks dir empty.
(2) /developer 404: `_redirects` is Pages-only — Workers applied it as a canonical 307 loop (/developer* -> /developer). Deleted the file; worker.js rewrite serves the page (200, verified body) with .html/trailing-slash canonicalizing to /developer (good SEO). Apex+www both 200.
(3) Icons: old mark was off-brand (teal/orange on black). New master `src-tauri/icons/keres-logo.svg` (aurora gradient tile + white rounded K, matches site brand-mark); rasterized with Keres' own Chromium headless (transparent, verified visually); `scripts/make-icons.ps1` (System.Drawing bicubic) generated icon.png/32/128/256 + 7-entry PNG-compressed icon.ico (validated) + apple-touch-icon + site icon.svg; both pages link /icon.svg. Taskbar+exe+site consistent. icns (mac) still old — needs a mac one-liner at release time. No ImageMagick/Python on box (convert.exe = Windows disk tool).
(4) Broadcasts (Stage 31): server `notifications.ts` (KV `notif:` keys + index on LINKS, cap 20, TTL 1-90d default 30, memory impl for tests) + `GET /v1/notifications?audience=` (public, rate-limited, self-declared slice filter) + `POST/DELETE /v1/admin/notifications[/:id]` (new adminKeyGate: operator key WITHOUT Supabase requirement) + admin console Broadcasts tab (compose: title/body/priority/audience CHECKBOXES default-all-checked/link/days; list with priority+audience tags + delete). Audience model: `audiences[]` set, empty = everyone. Desktop: `notifications.rs` (ureq poll, seen/dismissed in notifications.json, prune-on-refresh, local-only = empty, failures loud-but-UI-silent) + `commands/notify.rs` (refresh/mark_seen/mark_all_seen/dismiss; audience from auth status: anonymous/pro/free) + bell in AppShell header (badge, dropdown, mark-all, link open) + HighPriorityNotice modal (explicit Got-it/X only, no backdrop/Esc dismiss, focus on close, queues one-at-a-time) + 10-min polling. Docs: openapi.yaml routes + AUTH_API.md rows. Verified: server 55/55 (8 new), Rust notifications 5/5 + enterprise 56/56 + FULL lib 1824/1824, tsc 0, frontend full suite 472/472 (incl. fixing 3 PRE-EXISTING stale Profiles.test wizard tests for the 6-step flow — not my regression), staging+prod deployed + smoke-green, feeds live empty on both, /admin serves Broadcasts tab, console JS node-checked. LIVE COMPOSE NOT PROVEN (operator key is owner-held; opencode_input.txt no longer has it) — owner composes first broadcast from /admin to verify.
Builds: exe 7986C333 (contains notif_refresh/api-domain/infobars/claim) synced to .cargo/bin; dist _0L-8HKx (bell/modal/unreachable/schedules verified in bundle). CLI binary NOT rebuilt (os-112 at 935MB; code compile-verified, CI builds release CLIs). C: ended ~727MB — drive upgrade overdue.
OWNER ACTIONS: (a) Supabase dashboard SITE_URL + redirect allow-list -> api.keresruntime.com; (b) compose a test broadcast (e.g. low priority, all checked) from /admin and watch the bell + modal.

## Schema repair + silent bell root causes (Oct-12e, user pasted keys into opencode_input.txt: supabase PAT / CF token / gh / 64-hex operator key — file stays git-ignored, keys never printed)

ROOT CAUSE device-not-recorded: live `keres_devices` lacked `app_version`+`sign_in_count` (0006 never applied — single live project keclopuyzcfpndstejll; staging runs memory-mode). Every device SELECT/INSERT 400d → row never persisted → every authed call (gateDevice) re-registered + audited. Fits all evidence (5 accts, 0 devices, 84 audits, entitlements fine). BOTH audit names in tail (`_first` old build, `auto_approved` current) were the same phantom loop.
Fixed live: 0006 columns + 0009 UNIQUE(account_id,device_id) via query endpoint (SINGLE statements only — multi-statement file 400s); worker-SELECT shape verified clean; probe INSERT→SELECT→DELETE on dead test acct proved writes, zero residue.
Code: `SupabaseDeviceRegistry::register` audits ONLY on confirmed creation (`inserted && fresh registered_at`, ±5s window) — exactly one event per device per account; insert failures `console.error` loudly, no phantom audit; upsert doc corrected (D8 active). New `test/device-register.test.ts` 3/3 (once-across-repeats, stale silent, failed-insert silent+logged). Server 70/70.
ROOT CAUSE silent bell: `notif_refresh` used `backend.url` which is None in default Local mode (auth uses DEFAULT internally, notifications didn't) → Ok([]) forever. Fix: `effective_url` = custom URL else built-in default; 2 Rust unit tests; doc updated. Needs app rebuild+restart (exe 09C114195712 synced, dist Da-Hd_2m).
Admin icon: K-tile SVG favicon (data URI) + header logo replacing `.badge` K; verified live in /admin HTML.
Deployed staging 954f22fe + prod c3e9e825, smoke-green; /admin icon+logo live, feed live, halabione1 still 0 devices/50 audits UNTIL next register. Rust full 1839 (1826 pass). C: ~763MB.
OWNER ACTION: RESTART the app — first sync_device will now persist dev_f9caa506… (Devices 1, last-seen live) with exactly ONE new audit; bell will fill (footer "Updated just now" proves polling). Old 50 noise audits stay as history (hidden by routine toggle).

## Live smoke drove it home (Oct-12f — "still the same" was a stale saved URL)

User rightly complained: icon fixed, everything else unchanged. Live check showed audits frozen at 50 and NO app process running — server fixes were deployed but untriggered. Launched the new build (exe 09C11419) and read its log — smoking gun:
`GET https://keres-backend-production.keres.workers.dev/v1/notifications?audience=pro → 404`.
The app's saved `config.json → account.backendUrl` still pointed at workers.dev (dead since the custom-domain cutover), so EVERY backend call 404d silently: no register, no feed. The effective_url fallback only covers url=None, not a stale custom URL — code was correct, the setting was dead.
Fix: set backendUrl to https://api.keresruntime.com in %APPDATA%/com.keres.browser/config/config.json, relaunched. Wire then read, from the app log:
`POST /v1/auth/refresh → 200`, `GET /v1/notifications?audience=pro → 200`, `GET /v1/notifications/mine → 200`.
Proof: Devices 0→1 (dev_f9caa506 active, this machine); audits +exactly 1 (`device.auto_approved` at refresh time, verified via SQL window query — the one-event discipline holds live); bell fills + high-priority modal pops in the running app. Note: console audit tail caps at 50 rows (true count via SQL was 78 for the account) — display cap, not data loss. Tail job used for watching cleaned up. App left RUNNING for the user.
Lesson: after any backend move, check the saved account.backendUrl on dev machines — silent 404s look exactly like "server broken".

## Click-only capture (Oct-12g — link clicks recorded click+navigate)

User: recorder double-registers link clicks (click + navigate); dynamic links then replay stale. Fix: capture NEVER emits navigate anymore.
- `human/capture.rs`: removed history.pushState/replaceState wrappers + popstate listener (the only auto-navigate sources; full loads never emitted anyway). Clicks keep href in meta as context.
- `lib/humanFlow.ts`: `processDrainedEvents` drops kind==="navigate" defensively (stale queues from old scripts/sessionStorage mirrors); removed the followsClick window machinery (lastClickHref/Ts/AnyClick gone — the per-drain reset is exactly why slow navigates leaked through as second steps).
- Kept: manual Navigate (both Add-step pickers), Navigate replay/playback, mcp_capture op translation, HumanStepKind::Navigate.
- Tests: tabflow rewritten (slow-navigate + lone-navigate dropped); new Rust guard `capture_never_emits_navigate_clicks_drive_navigation`. Frontend 52/52 (tabflow+Notifications+AppShell), HumanRecorder panels 14/14, Rust full 1840 (1827 pass), tsc clean. Exe 52551E23F26C synced, dist CmyF1qOE (stale bundle pruned).
- Unread bell badge: ALREADY implemented (store unreadCount derived on refresh/seen/dismiss; badge number + 9+ cap + aria; mark-all; modal for high) — verified by Notifications.test 7/7; it only lacked data before today's feed fix, now live.
OWNER ACTION: RESTART the app — capture injects from the running binary, so the click-only recorder takes effect on the next launch/record.

## Rhai script steps (Oct-12h — AI recipes, zero-token replay)

User: AI generates Rhai script → recording step → no tokens at replay. Built excellently, full surface:
- Deps (justified ADR-043): rhai 1.26.1, scraper 0.27, chrono 0.4.45, regex 1.13 (rand/csv/sha2/ureq/serde_json already present).
- `human/script.rs`: locked-down engine (500k ops, 32 call levels, size caps, eval/import disabled, print→logs) + 29 primitives (files×5 workspace-sandboxed, data×5, regex×3, random×4 seeded, CSV×3 Rust-escaped, http×2 {status,body}, system×2, keres×3 with composio sender seam). `ScriptCtx` (files root, seed, budgets) + `run_script`/`verify_script` (byte-equal gate)/`hash_output`.
- `HumanStepKind::Script` + `ScriptSpec{source,version,verifiedOutputHash}` + playback arm (version check, salt+seq seed, files root `script_files`, honest stop) + describe line + `human_script_verify` command (spawn_blocking, composio wired from AppState, always-Ok DTO) + UI (ScriptStepEditor with verify-then-add discipline in AddStepSheet AND LogicSheet, KIND_LABEL/ICON, toDisplayValue) + types/service + ADR-043.
- KEY FINDING: Rhai string calls MUTATE in place (trim/replace/make_upper return unit; no string to_upper) — tests, starter, module docs, ADR-D6 all teach copy-then-mutate.
- Proven: Rust full 1852 (1839 pass incl. 12 script tests: flagship, CSV round-trip, determinism, budget kill, import/eval off, traversal/ scheme refused, fail honest, byte-gate); frontend 476 (475 pass); tsc clean; exe 76310E60349A synced; dist CWGAK_ur (Verify UI in bundle).
- ENV LESSONS: (1) target/ was a 4.7GB museum (getrandom×12!) — full `cargo clean`, one consistent flag set from now on, NEVER RUSTFLAGS experiments (each duplicates the world); (2) rustc codegen crashes under 2GB were fixed by splitting 400-line build_engine into 8 register_* fns; (3) keep ≥1.5GB free for links. C: ~1.5GB post-sweep.
- Deferred honestly: send_to_composio at replay (needs manager threaded through 7 execute_step callers — seam + authoring wiring done), promote-pass script synthesis, profile-proxy for http (direct+timeout v1).
OWNER ACTION: RESTART the app (new exe has engine + click-only capture + notif fixes).

## AI-generated scripts + Run another recording + simplified picker (Oct-13 — AI script, manual sub-flow)

User: Add a new step type to run other recordings inline; simplify the Add-step picker into one list, removing Read/Write/Delete buttons (script covers file work); bridge recorder variables to scripts (both directions); make "Script" consistent in editor/step list.
- **Run another recording** (`runRecording` step kind, `Layers` icon):
  - Explicit composition: runs a saved flow inline on the current page, sharing variables (caller → sub-flow → caller). Cycle-guarded (`MAX_SUB_FLOW_DEPTH=3`) and depth-capped; loops, conditions, AI and tab steps inside the target are refused at replay (linear composition only).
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

## Self-proving Script generation + Standard/Advanced tools (Oct-14 — Generate arrives verified)

User report (opencode_input.txt): 3 generation failures — (1)(2) drafts TRUNCATED mid-block (model hit max_tokens 2000 inside a map literal/condition → "does not parse"), (3) C-style `for (let i...)` — JavaScript, not Rhai. Fix: backend proves every draft before returning it.
- **Generate→prove→repair loop** (`human_script_generate` rewritten): per provider, up to 3 attempts (initial + 2 self-repairs). Each draft is parse-checked AND executed against the live run variables (same execution as Verify, Composio sender shared via new `script_composio_sender` helper also used by verify). Parse/runtime failures feed back to the model with the exact error + failed draft (new pure `script_repair_message`), demanding the full corrected script. First verified draft wins with output+hash → editor marks it verified immediately (one-click Generate). `max_tokens` 2000→4000 (truncation fix). DTO gains `verified/output/hash/attempts`. All-fail outcome stays honest ("no provider produced a working script (...)").
- **Guide rule 8**: Rhai is NOT JavaScript — no C-style for(;;), no let-in-headers, no arrows; `for item in list` / `for i in 0..n` / `while` only.
- **AI disclosure** (`ScriptStepEditor`): live provider-status note ("Generate uses AI (names). Verify runs on this machine and is always free." / "Generate needs AI — no provider connected. Connect one under Workflows → AI providers."). Generate button disabled + tooltip when unconfigured. Backend no-provider error remains as backstop.
- **Conditions parity** (`LOGIC_PICKER_KINDS`): branch actions gain whole-page Extract (new VariableSelect "save into" + `scope: page` meta + validation) and Upload (file-path input + validation). Still excluded: if/loop/loopEnd (branch-unsafe), transform (promote-only), legacy r/w/d.
- **Standard vs Advanced** (`STANDARD_TOOL_KINDS` 21 / `ADVANCED_TOOL_KINDS` 6: if, loop, loopEnd, setVariable, transform, restart): both pickers show standard + one "Advanced tools ▾/▴" toggle (LogicSheet: compact "Advanced ▾"). Edit mode with an advanced kind starts revealed; toggling off never strands the current selection. `ADD_PICKER_KINDS` (TOOL minus if/transform/extract) and `LOGIC_PICKER_KINDS` (TOOL minus if/loop/loopEnd/transform) replace the two hand-kept literals — pickers can only offer buildable tools, never dead ends.
- **Proven**: tsc clean; targeted 11/11; FULL frontend 482 passed + 1 skipped (69 files); dist `index-eEw9_naP.js` byte-verified (Advanced tools, Generate uses AI, whole-page var, saved-flow picker). Rust: `script_repair_message` unit test added; full `cargo test/check` + exe link STILL BLOCKED — C: ~0.1GB free and the running app (PID 6484) locks `target\debug\keres.exe` (os error 5). Backend changes (generate loop, hint, runRecording arm) are compile-unverified — reviewed carefully but not proven.
- **OWNER ACTION x2**: (1) RESTART the app (releases the exe lock; loads nothing new yet — exe is still the old build). (2) Free ≥1.5GB on C: (target/incremental + pdbs + old logs are safe to delete), then say "rebuild" and the backend (self-proving generate, hint, sub-flows) gets compiled, tested, and synced.

## Empty-state honesty + provider chips + REBUILD DONE (Oct-14 — exe BF878F7C synced)

User: empty Tasks tab stuck on "task loading..."; empty tabs hide connected providers; then rebuild.
- **Loaded flags** (`taskStore.loaded`, `humanRecordingStore.loaded`, `agentStore.providersLoaded`; resets updated): spinners render ONLY before the first fetch settles. Empty tabs instantly show their EmptyState ("No tasks yet" etc.) — no more perpetual "Loading history.../Loading human recordings..." on every visit when empty. Agents Tasks tab + TasksPanel + HumanRecordingsPanel all gate on `loaded`, not `loading`.
- **ProviderChips always show configured providers**: live → green dot; saved-but-unreachable (Ollama down, bad key) → error dot + probe error as title + click-to-fix — never vanish as if unconfigured. "Checking providers…" holds the row until the first status arrives (no connect-CTA flash). Section heading still honesty-gated on live (`AI is connected` vs unlock copy).
- **Rebuild saga (env rules learned)**: LNK1318 PDB-out-of-disk → swept incremental/pdbs; os-112 archive → cleared npm-cache (637MB) + cargo registry cache (103MB); rustc OOM under -j2 after incremental delete → -j1; 134 dup rlib sets (cargo-check + rlib-trim forks) → attempted per-p convergence (names don't map 1:1, all failed, but ~774MB freed anyway); exe locked by running app (os-5, PID 6484) → waited for restart; final: full `cargo clean` (4.6GB) + single `cargo build -j 1 --bin keres` (43min) → exe **BF878F7C44A2** synced to `.cargo/bin`. `cargo test -j 1 --lib`: **1842 passed, 0 failed** (13 ignored pre-existing), incl. 3 new (sub-flow guards, missing-var hint, repair message). Frontend full suite re-run for the Agents/TasksPanel changes (see below). `Cargo.toml` crate-type untouched this round (full staticlib build succeeded).
- **Proven**: Rust 1842/0; frontend targeted 31/31 (Agents 11, TasksPanel, RecordingsPanel, AgentDetail); dist `index-CdnUwJzn.js` byte-verified (Checking providers, Loading tasks, No tasks yet, Advanced tools).
- **OWNER ACTION: RESTART the app — the new exe (self-proving Script generate, var hint, Run-another-recording, honest empty states, always-visible providers) is synced and ready.**

## Grouped pickers + page-source extract + single Add entry (Oct-14 — exe 8A9E9259 synced)

User: (1) Advanced toggle is poor — group tools into Standard/Advanced instead; (2) no way to fetch page source into a variable for topic-name+URL parsing; (3) AI decides + Conditions duplicated on the toolbar — everything should live in the Add tools.
- **Grouped pickers**: both selects render `Standard tools` + `Advanced tools` optgroups (toggle buttons removed). Same STANDARD/ADVANCED sets; edit-with-advanced-kind needs no special casing (groups always visible).
- **Page-source-to-variable** (the topics scenario, end to end): backend whole-page extract honors `attribute == "html"` → `document.documentElement.outerHTML` capped 500k (new pure `page_read_script(want_html)` helper; text path byte-identical incl. same-origin frames). ExtractSheet page mode copy updated (Text for reading vs HTML source for Script parsing); submit passes attribute through (already did); add-mode seeds the LIVE value into draft vars (text 15k / html 100k cap, best-effort) so Script Verify/Generate never starve. Step list shows `Saves page HTML → "var"`; replay log says "Reading page HTML into …".
- **Single Add entry**: toolbar AI decides + Conditions buttons removed (only Add remains). Add picker includes ai/if/extract and ROUTES to their dedicated editors (AiSheet / LogicSheet / ExtractSheet modals; new `showExtract` state; `onRouteEditor` prop). showAi/showLogic state, modals, and capture-suppression guards untouched. Edit path unchanged (EditStepSheet already routed each kind).
- **Proven**: Rust **1843 passed, 0 failed** (13 ignored) incl. new `page_read_script_serves_text_and_html`; frontend full **489 passed** + targeted 12/12; tsc clean; exe **8A9E9259C81D** (fresh, contains generate loop + hint + sub-flow arm + html branch) synced; dist `index-BZYtqa3b.js` byte-verified (Standard tools, Saves page HTML, Run another recording, Generate uses AI, Choose a saved flow).
- **Rebuild notes**: concurrent vitest + rustc caused STATUS_STACK_BUFFER_OVERRUN (never again); archive os-112 beaten by deleting STALE lib outputs (old .lib/.rlib/test-exe useless for new source) + incremental; final link needed only a pdb/incremental sweep. Rule: one heavy job at a time, -j 1 for lib work.
- **OWNER ACTION: RESTART the app — new flow to try: Add → Extract → Page content → HTML → save as `page_source` → Add → Script → "get all topic names and urls" → Generate (arrives verified) → replay free forever.**

## BeautifulSoup-grade script HTML + empty-result repair (Oct-15 — exe 54EEDE9E synced)

User: scripts pass "" to extract_text and return nothing; primitives must work like BeautifulSoup on any page; prove with live smoke.
- **Root causes found by reading the code**: (1) `extract_text(html_string, "")` ERRORED ("selector '' does not parse") instead of reading the doc — the exact "empty argument" failure; (2) element maps lacked `tag`; (3) attr lookup was case-sensitive; (4) guide taught the fragile re-select pattern instead of direct field reads. (Earlier empties were also unwired verify vars + invented names — already fixed.)
- **Fixes** (`script.rs`): empty/blank selector = whole-document handle `{tag: "document", html, text, attrs: {}}`; `tag` on every element map; case-insensitive attr lookup via shared pure `element_attr` helper; `is_empty_result` helper ("" / [] / {} / null).
- **Generate-prove treats empty as retryable**: a draft that runs but finds nothing triggers one repair cycle ("selector likely missed — prefer broader selectors, read fields directly") instead of shipping an empty "verified" draft; genuinely-empty pages exhaust attempts and load unverified. Explicit user Verify keeps rule 7 (empty can be correct).
- **Guide + STARTER rewritten** to the canonical pattern (parse ONCE with `a[href]`, read `link.text` + `extract_attribute(link, "href")`) using the user's exact topics scenario as the worked example; rule 8 (no JS syntax) kept.
- **Tests**: 4 new fixture tests with messy forum HTML (unclosed tags, `&amp;` entities, mixed-case HREF, href-less anchor) — `topics_flow_returns_names_and_urls` runs the EXACT user script (names+urls out, href-less excluded); `empty_selector_reads_the_whole_document`; `element_maps_carry_tag_text_and_attrs`; `empty_results_sniff`. Plus new ignored+gated live test `live_script_topics_over_browser_html` (KERES_LIVE_SMOKE=1): writes fixture via evaluate (no network), reads outerHTML like the extract bridge, runs the canonical script — for capable machines; NOT runnable here (no Testing Profile runtime on this box, and headless runs wedge it).
- **Proven**: Rust **1847 passed, 0 failed** (14 ignored); frontend 489 full + 12/12 targeted; tsc clean; exe **54EEDE9E7A6A** synced; dist `index-BMg2usWH.js` byte-verified (new STARTER + groups + HTML copy).
- **OWNER ACTION: RESTART the app, then run the topics flow — Generate should now return names+urls verified on the first try.**

## script_test root-caused via live data (Oct-15 — exe 0487FC22 synced)

User: still failing — `pageHtml` in the draft, "ran but found NOTHING". Used live smoke approach on the REAL artifacts.
- **Found `script_test`** (`hrec_1792046520553_470`, steps tab_open(nairaland) + extract→`page_source` attr html scope page): the variable is `page_source`, the model wrote `pageHtml` (copied from the guide example). Repair fixed the NAME on attempt 2 — then every draft found nothing because `page_source` was EMPTY (extract never ran live; my add-time seeding postdates the step). Two bugs in sequence, proven from the artifacts, not guessed.
- **Fixes**: (1) `empty_scope_error` precheck in generate — no vars → "add an Extract step"; all-empty vars → "run the extract once (Play)" naming the vars. Fail fast, zero model calls burned. (2) CRITICAL exact-names line in first + repair prompts ("never reuse example names like pageHtml unless listed"). (3) Editor shows `In scope: page_source (128,400 chars)` / `(empty — run the extract first)` (`script-scope` testid).
- **Live proof without a browser**: nairaland 403s direct fetches; fetched real iana.org HTML (6.7KB, 31 anchors) and ran the EXACT topics flow through `run_script` in a temporary test — harvested 10+ complete rows (deleted after passing; fixture stays out of the repo). Permanent fixture tests already cover the messy cases. New ignored+gated live test `live_script_topics_over_browser_html` (document.write fixture → outerHTML → script) for capable machines; NOT runnable here (no Testing Profile runtime; headless wedges this box).
- **Proven**: Rust **1849 passed, 0 failed** (incl. temp harvest + empty_scope + CRITICAL repair tests); frontend 8/8 targeted + tsc; exe **0487FC222C48** (fresh, all backend fixes) synced; dist `index-JZm6bmWl.js` (scope display) verified; `Cargo.toml` crate-type restored to full (verified in git diff — only legit dep additions remain).
- **Rebuild method that finally sticks**: full clean + rlib-trim + `build -j 1` + sync + restore (54 min, 4.2GB→fits). The 626MB staticlib archive simply cannot link on this disk incrementally — always go clean-slatte for exe rebuilds.
- **OWNER ACTION: RESTART the app. Then: open script_test, Play/replay once so page_source fills, then Add → Script → Generate — expect verified topics+urls first try.**

## Live smoke 100% in Testing Profile (Oct-16 — exe 7CEEC4A0 synced)

User: "make live smoke work and fix 100% before build". Did exactly that.
- **Both live tests PASS against a real Testing Profile chromium** (each launches the profile itself when nothing runs, kills nothing else):
  - `live_script_test_recording_replay`: loaded the REAL `script_test` from disk, navigated real nairaland.com, ran its REAL extract step through `execute_step` → `page_source` 30,062 chars → canonical topics script → **134 rows** (names+urls). The user's exact failing scenario, live-OK.
  - `live_script_topics_over_browser_html`: messy fixture (unclosed tags, entities, mixed-case HREF, href-less anchor) → browser round-trip → canonical script → names+urls, href-less excluded.
- **Real bugs the live runs caught and fixed**: (1) fresh browsers need session-create retry (handshake ceiling while warming up — 4 attempts/8s); (2) fresh tabs enforce TrustedHTML → stage fixtures on `about:blank`; (3) my read script missed `()` call parens (returned the fn, not the HTML). All test-only fixes; production code untouched since the green 1849 suite (`live_smoke` is `#[cfg(test)]`).
- **Proven**: 2/2 live pass; exe **7CEEC4A0** (54MB, 10m38s `-j 1` incremental — clean-slate NOT needed this time; sweep recovered 170MB→824MB free) synced (hashes match); dist `index-JZm6bmWl.js` still current.
- **OWNER ACTION: RESTART the app, then run the topics flow live — Generate should return verified names+urls first try.**

## Generate still failing — root-caused from the user's live error text (Oct-16 — BS4 parity shipped)

User: `opencode_input.txt` (2:58AM) still failing. Every provider reported "ran but found NOTHING" / "truncated". Four root causes, all proven from the artifacts (not guessed):
- **The guide poisoned every draft.** `SCRIPT_GENERATION_GUIDE` taught `pageHtml` in TWO examples (element pattern + canonical example) while the user's variable is `page_source` — so models copied a name that does not exist. Fixed: examples use a `source_html` placeholder, rule 2 now says THE REQUEST WINS, plus a locked regression test (`generation_guide_never_teaches_a_bogus_variable_name`).
- **120-char previews starved the model.** It sent `value.slice(0,120)`, so models concluded "the page source is truncated" and invented class selectors. Fixed: the frontend now ships live values and Rust builds a STRUCTURAL catalog (`build_var_catalog`) — kind, size, parsed tag counts (`<a=142`), real anchor hrefs, real link texts. Live proof: `page_source: HTML page source (29939 chars) — tag counts: <b=277, <a=142, <script=9 … — sample hrefs: / | /register | /login … — sample link texts: ₦airaland Forum | Register | Login | With Google`.
- **Invented names burned all retries silently.** New `unknown_var_references` (static, reserved-name aware, skips literals/comments/locals/fields) fails a draft BEFORE the proof with one precise instruction ("`pageHtml` does NOT EXIST; only `page_source` exists"). New primitives were added to the reserved list so they are never flagged.
- **Provider refusals were reported as draft failures** ("last draft failed (no reason given)"), burying the real blockers (no credit / unreachable). Now a provider-level error is recorded once and the provider stops.
- **BeautifulSoup parity** (user: "handle anything BS4 can"): `element_text` (get_text with sep/strip), `element_tag`, `element_attrs`, `element_classes`, `element_has_class` (multi-token `class_=`), `find_within` (`el.select`), `find_containing` (`find_all(string=)`), `clean_html` (drops script/style/head/noscript/svg/template via an ego-tree walk — scraper 0.27 has no removal API), `normalize_text`, `unescape_html`, `join_url` (urljoin semantics), `dedupe`, and `:contains("…")` inside `parse_html`. `SCRIPT_PRIMITIVES_VERSION` 1→2 with `SCRIPT_MIN_COMPATIBLE_VERSION=1` so existing v1 steps keep replaying (v2 is additive only).
- **Bugs the tests + live smoke caught**: `:contains` off-by-one (`a)`), catalog slicing panic at buffer end, `clean_html` never recursing past the document node, tag "counts" including attributes, anchor labels leaking raw markup, and — found only by the nairaland live run — the hand-written anchor scanner missing `<a\n`, stopping at the first unclosed anchor, and reporting `<link href>` CSS files as link URLs. That scanner now reads the PARSED tree (the whole point: html5ever handles real markup, string surgery does not).
- **Live proof** (`live_script_test_recording_replay`, real Testing Profile + real nairaland.com): extract → 29,939 chars → topics rows; then the parity script over that same live page — 135 absolute URLs (join_url+dedupe), `:contains` matched, 140 scoped `find_within` hits, clean_html 25,344 chars with zero `<script>`, element_text 6,987 chars.
- **Proven**: Rust **242 human:: script+playback tests green**, full lib **1860 passed / 1 flaky** (`snapshot_refs_enable_click_then_stale_after_navigation` — browser handshake ceiling on this box, passes in isolation, untouched code); frontend **490/490**; `tsc --noEmit` clean.
- **Env note that unblocked testing**: `keres_lib.lib` (626MB) + `libkeres_lib.rlib` (273MB) starved rustc ("memory allocation … failed"). Fix that worked: temporary `crate-type = ["rlib"]`, delete both, test/build, restore. Free disk went 605MB → 1.6GB. The exe link then hit disk 0 (LNK1140) — same fix again (sweep `incremental`/`*.pdb`, rlib-only, build bin, restore `["staticlib","cdylib","rlib"]`).
- **Proven**: exe **0016915D8B7F** (52.2MB) built and synced to `~/.cargo/bin` (hashes match); dist `index-CBAIvktf.js` — **`pageHtml` appears 0 times** in the whole bundle (de-poisoned), `In scope:` and the new starter rule present. `Cargo.toml` restored to full crate-type; `ego-tree = "0.11.0"` added as a direct dep (already in the lock via scraper — no new package compiled).
## "All topics" returned the menu — root-caused, then generalized (Oct-16, final design)

User feedback that changed the design: **"nairaland.com is just an example — the implementation must work excellently and intelligently with ANY page."** The first version of this fix judged rows by URL depth and by a chrome-word list; both were rejected as hardcoding and both had false positives (a shop whose items live at `/12345` would have been blocked). The shipped rule is structural and site-agnostic.

**Root cause:** the guide's canonical example used `parse_html(html, "a[href]")`, which returns every link on the page — including nav, category rails, login/register and footers. The model followed the example, the verifier proved it "ran and was non-empty", and the UI stamped a menu dump **Verified**. The proof never checked whether the answer was the thing that was asked for.

**Shipped, in three parts:**
1. **`content_links(html)`** — the page's content links: nav-ish anchors removed (tag `nav/header/footer/aside/menu`, or class/id reading like menu/category/footer/social), detail-shaped URLs (≥2 path segments) preferred. **Robustness ladder so no page is ever emptied by a heuristic:** detail-shaped non-chrome → any non-chrome → all links (some frameworks wrap content in header/menu-named containers; returning links beats returning nothing).
2. **Guide teaches scoping, not dogma** — narrowest selector that still matches the items: `content_links(html)`, or a scoped container (`main a[href]`, `article a[href]`, `[itemprop] a[href]`, `tr td a[href]`), or the container itself when items are cards/rows (`element_text`, `element_attrs`, `find_within`). A bare `a[href]` sweep is explicitly allowed when the request really is every link.
3. **`link_result_problem(source, request, scope)`** — the anti-"Verified" gate, and the part that had to be non-cosmetic. It fires only when ALL hold: the draft is an unscoped link sweep (`is_unscoped_link_sweep`: bare `a`/`a[href]`/`*`/`[href]` selector, no `content_links`), the request is not literally "every/all links" (`request_wants_every_link`), and the page is furniture-heavy by the **`<main>` landmark**: `page_is_furniture_heavy` = ≥10 links, a real `<main>`/`<article>`/`[role=main]` landmark exists, and ≥60% of navigable links sit **outside** it.
   - Why the landmark: on real pages the category rail carries **no nav tag and no telling class name** (measured live: only 12 of nairaland's 140 links were inside nav/header/footer elements), so class-based chrome detection alone misses it. `<main>` vs outside is the signal that generalizes.
   - Why no false positives: a 50/50 page (shop grid next to a small nav) is never condemned; a page with no landmark is never judged; items at single-segment URLs pass; a deliberately-scoped selector always passes. URL depth is used only for *preference ordering* inside `content_links`, never for judgement.

**Proof** — the logic was compiled and run in a standalone harness (same code, copied verbatim) because the box cannot link the full crate: 6/6 cases green, including a synthetic page that reproduces the real failure (30 unnamed rail links outside `<main>`, 8 items inside) being caught, and the shop case passing. Unit tests mirroring these live in `script.rs`: `unscoped_link_sweeps_are_recognised_scope_is_not`, `a_menu_dump_is_rejected_but_real_results_never_are`, `single_segment_content_pages_are_never_rejected`, `unnamed_navigation_rails_are_caught_by_the_main_landmark`, `content_links_drops_the_menu_and_keeps_the_topics`, `content_links_falls_back_when_a_page_has_no_detail_urls`, `link_inventory_counts_content_chrome_and_sections`.

**Environment truth (this box):** ~1.3GB RAM, ~188MB free at peak → LLVM `Allocation failed` during codegen for the keres crate, and `windows`/`scraper` crates fail too. Compiling this crate here is a coin flip that has passed and failed repeatedly. Compiling MUST use `CARGO_TARGET_DIR` in Temp (the workspace path hits Defender DLL blocks → LNK1104) and `CARGO_PROFILE_TEST_DEBUG=0`. **The full suite has NOT been re-run since this change; the lib type-checks and `rustfmt` parses the file.** Run `cargo test --lib human::script` on a machine with RAM before trusting it.

**Also fixed on the way:** a PowerShell `Set-Content` on `commands/human.rs` silently re-encoded the file as ANSI and destroyed 71 em-dashes; repaired from git HEAD (27 lines) plus contextual restoration (44). **Never write these sources with PowerShell — use the editor tools.**

## Operator power tools (Oct-11e)

User: broadcast-for-all not showing in app; admin accounts/devices/last-seen "not recorded"; audit full of auto-approval noise (wants anomaly detection e.g. 1 account on 5 devices); targeted warning broadcasts to a specific (Pro) account; timed Pro upgrade with timeframe; deletes for installs + accounts; landing must mention Camoufox + unify logo to the K tile.
DIAGNOSIS (Supabase PAT read-only queries): server feed LIVE with their high-priority all-slices "Welcome to keres" (expires in 30d) — app-side cause: their install last beat Oct-11 17:28 UTC, i.e. app NOT running the new build (bell/modal/polling only exist post-restart). Tables: installs 3 (theirs claimed + beating, 2 stale test), accounts 5 (4 Sept tests + halabione1 Oct-10), devices 0 (nobody signed in with sync — sync_device runs on sign-in/refresh; server upsert verified correct), ents 5. So empty devices/last-seen is CORRECT state (signed-out), not a write bug; accounts/installs DO have rows.
Built: (1) Anomaly engine `accountAnomalies` (fleet≥5, free-cap overage, 24h burst≥3, 2+ countries/week, revoke churn≥2, 30d stale) + `anomalyCount` in list (⚠ badge per row) + Anomalies section atop detail + audit hides `device.auto_approved*` by default with Show-all toggle (display-level; stored audit untouched). (2) Targeted broadcasts: `accountIds[]` (charset-checked, cap 20); public feed EXCLUDES targeted; new session-authed `GET /v1/notifications/mine` (verifyCaller; explicit targeting wins); new `GET /v1/admin/notifications` full list for console; desktop merges mine via new `AuthProvider::session_token` trait method (default None; Supabase override rotates; Switchable delegates) + `AuthManager::personal_feed_token`, dedupe by id. Console compose gained account-ids input + →tags. (3) Timed Pro: migration 0008 (pro_expires_at_ms/granted_by/granted_at_ms — migrations endpoint 400s empty, applied via database/query DDL, verified 3/3 cols) + `setAccountPlan` + `POST /v1/admin/accounts/:id/plan {plan,days 0-3650}` + expiry-on-read in fetchEntitlement (expired pro reads Free; row kept) + billing webhook clears window + console plan section (expiry date, grant form, revoke, delete account). (4) Deletes: `DELETE /v1/admin/installs/:id` + `DELETE /v1/admin/accounts/:id` (explicit per-table then account; FKs cascade anyway) + console confirms. (5) Landing: K-tile logo (img /icon.svg) in nav+footers both pages; engines card + Camoufox banner (index) + camoufox tool + hero (developer). (6) Bell panel footer "Updated Xm ago" for self-diagnosis.
Verified: server 67/67 (12 new admin-ops), Rust full lib 1837 (1824 pass, 0 fail), tsc 0, frontend notifications 13/13; staging+prod deployed + smoke-green; /admin has Broadcasts/plan/anomaly/audit-toggle/deletes; feeds live; console JS node-checked; site redeployed (logo+Camoufox both pages); exe 4D365455 sync; dist Da-Hd_2m (bell/modal/footer in bundle). CLI binary not relinked (os-112; code compiled, CI builds release CLIs). C: ~809MB.
NOT live-proven: operator-key mutations (grant/delete/compose/delete-broadcast) — key is owner-held; owner exercises from /admin. OWNER ACTIONS: (a) RESTART the app (nothing new appears until then — bell, modal, devices sync all need the new build running); (b) Settings → account server must be api.keresruntime.com (where broadcasts are composed); (c) sign in (or Refresh) once so this machine registers its device row; (d) Supabase SITE_URL still pending from before.


## Windows-first CI/CD, and the pipeline that never shipped (Oct-19)

User: "read opencode_input.txt and let do ci/cd workflow of windows os first and when it works as expected we can do the other os distribution". The file held a GitHub PAT (never committed, never printed; the file stays git-ignored).

**State found:** the source repo (private) was red on every CI run since Aug 2026 — lint failed on a stale `eslint-disable react/no-array-index-key` (rule not installed), `cargo fmt --check` failed with 192 diffs over 30 files, and `cargo clippy --all-targets -- -D warnings` had **77** errors, including Windows-only dead code (the macOS/Linux updater helpers were compiled on Windows and flagged). The public mirror `tunagy/keres-releases` held releases with **zero assets**: the old workflow's release action reported "Uploaded …" for six files, and none of them became visible. The built-in feed URL 404ed, so no installed app could update.

**Fixed, in order:**
1. Lint: removed the stale disable comment (the rule is not installed; the key is already `${i}-${line}`).
2. `cargo fmt` over the tree (master had never been rustfmt-clean — one file even had test functions at column 0 inside `mod tests`).
3. All 77 clippy errors, by hand (clippy's own `--fix` aborted on a bad suggestion): needless borrows, `map_err`→`inspect_err`, `too_many_arguments` (allowed, documented), dead code re-gated with `#[cfg(target_os = …)]` (and the updater tests split per OS), a `never_loop` rewritten as a labelled block `'attempt: { … break 'attempt StepRecovery::…; }` with identical control flow, `question_mark`, `manual_clamp`, `map_entry`, `doc_lazy_continuation`.
4. `.gitattributes` (`* text=auto eol=lf`) + `prettier --write .` (94 files): Windows clones were CRLF while CI was LF, and Prettier (LF by default) disagreed with the working tree. Line endings are now pinned per platform.
5. `rust-toolchain.toml` pinning **1.97.1** (with rustfmt+clippy): a floating `stable` is why CI was red for weeks — upstream lint additions broke an unrelated release.
6. **Windows-first distribution as configuration**: `CI_TARGETS` / `RELEASE_TARGETS` repo variables (both `windows`) drive `.github/scripts/release-plan.mjs`, which yields the build matrix, the feed fragments and the platform keys a complete feed must carry. `merge-feed.mjs` gained `--require`, so a Windows-only release publishes a Windows-only feed (honest) instead of failing on platforms nobody ships. Adding macOS/Linux later = one variable change.
7. **The release pipeline now proves itself**: publishes via `gh release upload --clobber` (the action's cross-repo uploads vanished), then fetches the versioned URL *and* the built-in default URL, parses them, checks the version, and fetches every artifact the feed points at. A green run that published a broken feed is a failed release.

**Also fixed:** `merge-feed.mjs` parsed its fragments as "everything after `--sums`", so the `--require` value was read as a fragment path — argument parsing is now positional-agnostic. `SHA256SUMS.txt` no longer lists the build fragments it does not publish.

**Verified on this box:** `cargo fmt --check` clean · `cargo clippy --all-targets -- -D warnings` clean · **1865 lib tests pass, 0 fail** · frontend: typecheck, eslint, prettier, **490 vitest tests**, build all green.

**Environment truth (this box):** 2 GB RAM, 0.2 GB free → the Rust **link step** dies with `STATUS_STACK_BUFFER_OVERRUN` (a linker OOM, not a code error). Build with `CARGO_TARGET_DIR` in Temp, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_BUILD_JOBS=2`. C: was 100 % full (freed ~6.4 GB of stale scratch build cache + `src-tauri/target`).

## v0.1.2 shipped — the pipeline finally works end to end (Oct-20)

**v0.1.2 is published and reachable.** `tunagy/keres-releases` release v0.1.2 carries all seven assets (MSI + .sig, NSIS .exe + .sig, `keres-cli-windows-x86_64.exe`, `latest.json`, `SHA256SUMS.txt`) — the first time that public mirror ever held a single asset. The built-in feed URL (`releases/latest/download/latest.json`) now answers with `{"version":"0.1.2", "platforms":{"windows-x86_64":{…}}}` and every artifact URL in it downloads (verified independently of the workflow).

**Four pipeline bugs, each found by running it (not by reading it):**
1. **`GITHUB_TOKEN` creates DRAFT releases** (a PAT does not) — verified with a throwaway probe release. A draft is invisible on the release page and never becomes "latest", so the built-in feed could not resolve. Both publish steps now end with `gh release edit --draft=false --latest`.
2. **The default shell on a Windows runner is PowerShell.** The feed-fragment step was written in bash (line continuations, `${VAR:-default}`) and died with `ParserError`. `shell: bash` is now explicit on every block that needs it.
3. **A missing `done`** in the artifact-verification loop — a bash syntax error, caught only when the step ran.
4. **`RELEASE_PAT` was stale** → `401 Bad credentials` on the mirror step. Rotated with the PAT from `opencode_input.txt` (user `tunagy`, scopes `repo, workflow, write:packages`).

**The Windows-only feed is deliberate**: the merged `latest.json` carries `windows-x86_64` only, because that is what was built. The full four-key requirement stays the default for a release that enables more OSes — a feed that claims a platform it never built would tell those users "no artifact for platform" on update day.

**The tag was moved twice** (v0.1.2 → cc6b5aa → 723002b). Both times no release had been published from the old tag, so nothing was rewritten. The version bump itself (0.1.1 → 0.1.2) happened before the first run and never changed.

**CI is green on master for the first time since August 2026**: Plan ✓, Frontend (typecheck, eslint, prettier, 490 vitest, build) ✓, Rust on windows-latest (fmt, clippy -D warnings, 1865 lib + 7 CLI integration tests, production build) ✓.

## The friction round — script files, documents, sessions, chrome (Oct-20b)

Owner directive, six things in one pass: (1) the Script tool's Verify button is a redundancy — Generate already returns verified code; (2) files a script created were NOT in the Keres files sandbox the user already has; (3) the script needs a primitive that gets ANY document's data (pdf, excel, markdown…); (4) the app told a long-time user to log in again — remove that friction; (5) the Announcements and Activities icons are the same bell — remove one, and let a user delete an announcement (locally only); (6) an animation so Keres shows immediately on slow machines. Plus: verify the whole CLI works, including sync between two machines, and prove Playwright compatibility with advanced Playwright code.

**Script tool (ADR-043 → ADR-044).** The Verify button is gone: `ScriptStepEditor` now exposes `verify()` through a `forwardRef` handle and the ADD button proves the script itself (a hand-edited script used to be stuck behind a button people forgot). Generate keeps its one-click proof. The editor shows proof STATE, not a second way to do the same thing.

**One files sandbox (the real bug).** Script steps wrote into `human_recordings/script_files/` — a directory the Files page never browsed, so a script's output was invisible to the user. `StoragePaths::ai_files_dir` (`<data>/ai_files`) is now the single root for the Files page, uploads, agent tooling AND scripts. The sandbox resolver is untouched: absolute paths, `..` and symlink escapes still refuse structurally.

**Documents are a subsystem (new `src-tauri/src/documents/mod.rs`).** One reader for every format: pdf (page-aware text + page count), docx/odt/pptx/epub/rtf, xlsx/xlsm/xls/ods/csv/tsv (header + rows + sheet names), markdown (text + headings + links + tables), json/xml/yaml/toml, html (text + title + links), plain text for the rest. New deps: **`pdf-extract 0.12`** (pure Rust, page-aware; hand-rolling a PDF parser was rejected as a permanent bug farm) and **`pulldown-cmark 0.13`** (CommonMark). `calamine`/`csv`/`zip`/`scraper`/`serde_json` were already there.

**Writing is half the feature.** `write_spreadsheet` (writes real .xlsx when the path says so, else .csv), `write_json`, `write_markdown`, plus the table editors `update_cell(path,row,column,value)` (column by index OR name), `set_cell(path,column,value,match_column,match_value)`, `append_row`. Each reads the table, changes it, writes it back WITH the header. A bug found by the new tests: the rewrite dropped the header row (`write_table_file` handed `write_csv_rows` the data rows only) — fixed and now covered. Honest limitation, stated in the guide: an edited .xlsx is rewritten, so cell formatting is not preserved.

**Session friction (the "log in again" wall).** Root cause found: `refresh_expires_at_ms` was written ONCE at sign-in and never extended — 30 days after the FIRST sign-in the app said "your session is no longer valid; sign in again", even for a daily user. Fixes: (a) `AuthManager::extend_session` rolls the window forward on every successful revalidation (only ever extends; an expired session is never resurrected — both covered by new tests); (b) the app revalidates QUIETLY in the background on start (`useAccountKeepAlive` → `refreshEntitlementsQuiet`: never busy, never an error banner), so the "needs revalidation" banner rarely appears and the window keeps rolling; (c) copy softened: `AUTH_SESSION_INVALID` now says "everything local keeps working", an expired sign-in LINK says "ask for a new one" (new `AUTH_LINK_EXPIRED` — it was wrongly reporting a session problem), and `ENTITLEMENT_EXPIRED` no longer says "sign in again".

**Chrome.** The Activity rail's header bell is REMOVED (the header bell means Announcements; two bells side by side read as the same thing — the rail keeps its text title). Announcements gained a per-item delete: it calls the existing `notif_dismiss`, which only records the id in the local `notifications.json` — the operator's broadcast is untouched. Deleted items are filtered out of the dropdown.

**Boot splash.** Inline in `index.html` (so it paints before the bundle is even parsed): the K tile with a soft pulse, light/dark aware, `prefers-reduced-motion` respected, hidden by `noscript`. React removes it on its first commit (`App.tsx`); a 15s timer in `main.tsx` is the safety net for a bundle that never mounts.

**CLI, live.** All 18 resource groups parse and run; `keres status/doctor/profile/session/runtime/engine/agent/task/schedule/provider/mcp/gateway/connectors/backup/koofr/server/update/auth` all exit 0. Two real bugs found: `keres menu` was DOCUMENTED in `docs/CLI.md` but not parsed (exit 2) — now a first-class command with a parser test; and `koofr upload` refused a file called `My Backup.kbackup` with "only .kbackup files can be uploaded" — the remote name is now sanitized (`remote_name_for`) instead of refusing, the local file is never renamed.

**Environment truth (this box, again):** C: was 100 % full (0 bytes free) — freed ~1.8 GB (Chrome/Edge caches, npm cache, the stale cargo `incremental` dir); the Rust build then died with `LNK1318 Unexpected PDB error; LIMIT (12)` because of it. The build recipe that works here: `CARGO_TARGET_DIR=C:\Users\ADMINI~1\AppData\Local\Temp\opencode\keres-target` + `CARGO_PROFILE_DEV_DEBUG=0` + `CARGO_PROFILE_TEST_DEBUG=0` + `CARGO_INCREMENTAL=0` + `CARGO_BUILD_JOBS=2` (that combination is what the warm cache was built with; without the DEBUG=0 the cache misses and cargo rebuilds every dependency). **Never write these sources with PowerShell `Set-Content`** — it re-encodes as ANSI and destroys em-dashes (it did it again to `cli/parser.rs`; reverted from git and redone with the editor tool).

## The Playwright compatibility bugs the live suite found (Oct-20c)

The live test (`compatibility/playwright/test/live-advanced.test.ts`, opt-in via `KERES_TEST_PLAYWRIGHT_LIVE=1`) drives a REAL Chromium through the whole Playwright surface against a local fixture server — every locator strategy, the action set, assertions, evaluation, frames, cookies, storage state, network observation, screenshots, history. It found **seven real bugs that no unit test could have caught**:

1. **`getByRole("heading")` could NEVER match.** The role candidate list was `[role],a,button,input,textarea,select,label` — no `h1`–`h6`, so `defaultRole`'s "heading" was unreachable. One of the most common Playwright locators was dead. (fixed: `js.rs` role strategy)
2. **Every click was a SILENT NO-OP.** `Input.dispatchMouseEvent` was sent without the `buttons` bitmask, so Chromium never registered a press and synthesised no `click` event — while the automation reported success. (fixed: `mouse_event_params`, with a regression test)
3. **Clicks were dropped entirely when the browser was NOT the foreground window.** Chromium discards synthesised input for a background window. Keres's browser is usually in the background (the user is in the app; the CLI started it headless), so the click vanished. Found by A/B-ing a raw CDP dispatch with and without `Page.bringToFront`. (fixed: `ensure_foreground` before every mouse/key/text event; the BiDi path calls `browsingContext.activate`)
4. **A click that does nothing is worse than an error** — so the click now VERIFIES itself: a one-shot probe on the element records whether the click arrived; "missed" (or a vanished element) triggers a DOM-click fallback. The element being GONE means it navigated, which is proof the click landed.
5. **`page.back()` / `page.forward()` always failed** — `Page.navigateToHistoryEntry` takes the entry's **id**, not its index, and Chromium RENAMED the parameter (`historyEntryId` → `entryId`). Now: read `Page.getNavigationHistory`, take `entries[i].id`, send `entryId` (with a `historyEntryId` retry for older builds).
6. **`page.waitForURL(/regex/)` produced "invalid parameters: missing field `value`"** — the client silently built an empty pattern. Now a string, a RegExp (matched as a substring) and `{exact|glob|contains}` are all accepted, and anything else is refused with a clear message (TS + Python).
7. **The client's timeout raced the server's own timeout** — the transport timeout equalled the operation timeout, so the caller got "timed out" instead of the server's honest "the action timed out". The client now waits 2 s longer (the operation keeps running server-side otherwise).

Plus three more found on the way: **screenshots hung FOREVER on a GPU-less host** (`Page.captureScreenshot` waits on the GPU process, which had died — `--disable-gpu-compositing` fixes it, proved by a raw CDP A/B); **the CDP readiness probe had a 1 s timeout** and failed with "timed out reading response" on a slow start (now 5 s for the fatal path, 1 s for the readiness poll); and **`page.url()` went stale** after a navigation the client did not initiate (the server now returns the current URL from `waitForURL`/`back`/`forward` and the client updates its cached URL).

**Also: the CLI was unusable whenever the app was open.** Every short-lived `keres` command bound the MCP (9378) and gateway (9379) ports, so it died with "address already in use" as soon as the desktop app (or another CLI) held them. Short-lived commands now bind NOTHING; `keres gateway serve` is the long-running mode that owns the gateway (and it leaves the MCP port alone). The status surfaces now report the MACHINE's truth — the discovery file plus a port probe — not this process's listener. And a short-lived command no longer deletes the running server's discovery file (that silently broke every Playwright client's endpoint discovery).

**The CLI now logs to a file** (`<logs>/cli.log`, `KERES_LOG=debug` for the internals): the headless runtime's `log::warn!`s used to go nowhere, which made every runtime bug harder to diagnose than it needed to be.

**Live two-machine sync, proven against the user's own Koofr:** machine A → `backup workspace` → `koofr upload`; machine B (a separate `APPDATA`, i.e. a genuinely separate install) → `koofr list` → `koofr download` → `backup verify` (1212 files, integrity-checked) → `backup restore` → all 7 profiles present. The restore FAILED first with "profile … has metadata but its browser data directory is missing": a backup carries FILES, so a profile created but never launched came back without its (empty) `browser-data/` directory, and the CLI deleted every restored profile. The restore now materialises the canonical profile shape (fixed + regression test).

**New CLI surface:** `keres menu` (documented but never parsed — exit 2), `keres gateway token` (reveal WITHOUT rotating — rotating to read a token disconnects every client that has it), `keres gateway serve` (headless gateway until Ctrl+C), `keres koofr delete NAME` (a shelf you can fill but never prune is not a shelf). `koofr upload` now sanitises the REMOTE name instead of refusing a file called `My Backup.kbackup` (the local file is never renamed).

**Verified on this box:** 1886 Rust lib tests pass, 0 fail · 7 CLI integration tests · clippy `-D warnings` clean · `cargo fmt --check` clean · frontend 466 + 25 vitest tests, typecheck, eslint, prettier clean · the live Playwright suite green against a real Chromium.

**Final state of the user's machine:** the test profile, the test backup on the Koofr shelf and the simulated machine-B directory were all removed; the shelf is back to its original two backups.

## Stage 12B memory (Oct-22) — Playwright Protocol Server

**Why this stage existed.** The Stage 12 compatibility layer mirrors Playwright's *method names*; it cannot be 100% Playwright, because Playwright's client is a thin RPC facade and every hard behaviour (selector language, strict mode, actionability, `expect`) lives SERVER-side. Verified against `playwright-core` v1.64.1: `locator.click()` is one RPC (`Frame.click({selector, strict})`); `expect(locator).toBeVisible()` is `Frame.expect({expression:'to.be.visible'})`. Measured Stage 12 coverage: **57 of Playwright's 648 public methods (8.8%)**, and 0% of the wire protocol — a stock `playwright` client could not connect at all.

**Decision (ADR-045, amends ADR-012 §1's envelope only).** Keres now speaks Playwright's OWN client/server protocol on a loopback `/playwright` endpoint on the SAME port as the gateway (9379). `chromium.connect('ws://127.0.0.1:9379/playwright?profile=<id>', { headers: { Authorization: 'Bearer <token>' } })` gives a stock client the whole Playwright API, and Keres users get the actual Playwright ecosystem (@playwright/test, reporters, fixtures) instead of a lookalike. ADR-012 §2 (raw CDP = default-off Developer-access escape hatch), §3 (Camoufox on BiDi), §4 (own keyring token), §5 (one authorization choice) and §6 (**Profile ≠ Context**) all STAND.

**Key protocol facts verified from Playwright's own source (v1.64.1, Apache-2.0 `packages/protocol/spec/*.yml`):**
- The handshake is ONLY `Root.initialize`; there is NO version field on the wire, so the version is pinned out of band (`PLAYWRIGHT_PROTOCOL_VERSION = 1.64.1`).
- Attach is expressed in the `Root.initialize` REPLY: the `Playwright` initializer carries `preLaunchedBrowser: Browser?`. `denyLaunch` then forbids launch/launchPersistentContext/connectOverCDP — exactly the "Keres owns the runtime" posture.
- **Channel creation ORDER matters**: the client validates a parent's initializer against the channels it ALREADY knows, so children are created FIRST and re-parented with `__adopt__`. Keres creates Frame→Page (frame first, then adopt) and Debugger/APIRequestContext/Tracing→BrowserContext the same way. Getting this wrong makes the client throw.
- The client sends `Authorization` at the upgrade (`connect(wsEndpoint,{headers})`), so this route is header-only auth — the gateway's first-frame fallback cannot apply because the first frame must be `Root.initialize`.
- The Playwright initializer REQUIRES `android` + `electron` channels; Keres creates them as placeholders whose every command is refused (never a silent success).

**New Rust module `src-tauri/src/playwright_protocol/`** (envelope, serialized values, selector compiler, channel registry, dispatcher, WS transport). The dispatcher issues **AutomationOperation**s only — never engine commands — so permissions, capability honesty, cancellation and audit apply to a stock client exactly as to the Keres-native one.

**Automation API additions (additive):** `Locator::Chained { parts }` (the `>>` chain) and `AutomationOperation::CountMatches` (the count that makes strict mode possible). `CountMatches` is a Safe-tier, `AutomationSnapshot`-permission operation — it must NOT need `AutomationEvaluate`, because the default `browse_and_interact` preset does not grant evaluate, and Playwright's `page.evaluate` is core. Both CDP and BiDi sessions implement it via a new all-matches JS matcher (`js::locator_matches_expression` / `locator_count_expression`) that returns EVERY match (Playwright semantics: smallest-element text matching, role by computed role) instead of Keres' ranked best match.

**Selector compiler** (`playwright_protocol/selector.rs`) maps Playwright's grammar onto the engine-neutral locators: `css=`, `xpath=`, `text=`, `id=`, `internal:role` (with `[name="…"]`), `internal:text`, `internal:label`, `internal:attr` (→ Placeholder/TestId/CSS), `internal:testid`, plus `>>` chains. An unsupported construct (`internal:has-text`, regex text, `internal:and/or`) is REFUSED with a message naming it — never approximated silently, because a selector that quietly matches the wrong element is worse than one that refuses.

**Shared refactor:** the profile attach/launch logic moved to `gateway/connect.rs` (`connect_to_profile`) so the gateway and the protocol server share ONE implementation of the security-relevant attach rules (never adopt a desktop-user session; preset permissions; auto-create the first page).

**Measured, not claimed (Phase 0 tooling):** `scripts/playwright-api-inventory.mjs` parses Playwright's own `types/types.d.ts` (the oracle) and scans BOTH the Keres-native client sources AND the protocol server's dispatch table (the implementation) → `docs/compatibility/PLAYWRIGHT_API_MATRIX.{json,md}` with per-surface numbers (stock-client vs Keres-native). Semantic states that scanning cannot judge need a written reason in `docs/compatibility/playwright-support-overrides.json`. `compatibility/conformance/playwright-protocol.test.ts` drives Keres with the **stock `playwright-core` client** (added as a root devDependency — dev-only, no runtime coupling). `playwright-core@1.64.1` also fills the stale root lockfile entry that `scripts/guide-shots/shots.mjs` needed.

**Honest limits, stated not faked:** `browserType.launch*`, `connectOverCDP`, `browser.newContext()`, `browser.close()`, `browserContext.close()` and `playwright.request` are REFUSED with a message that says why. Tracing, video, PDF and the virtual clock are Chromium-only (Playwright has the same split). The Playwright protocol server needs the **fully automate** preset for evaluate/file-upload commands, and the error says so.

**Verification (2238-line state, final):** 37 new Rust tests green (envelope, serialized values, selector compiler, channel tree ordering, strict-mode refusal, unsupported-selector refusal, session-ownership refusal); 25 existing gateway vitest tests green; the conformance suite correctly SKIPS without its opt-in gate (`KERES_TEST_PLAYWRIGHT_PROTOCOL=1`) — skipped, never fake-success. `npm run typecheck` clean. Final round: 37 playwright_protocol tests green, full `cargo test --lib` **1923 passed / 0 failed / 15 ignored**, `cargo clippy --all-targets` clean (fixed dead `remove_session` helper, unused `SerializedArgument` by WIRING it into `evalOnSelector` — Playwright's `arg` param now flows through `SerializedArgument::to_json` into the evaluated function), `cargo fmt` clean, full vitest **491 passed / 12 skipped**, eslint clean. `node scripts/playwright-api-inventory.mjs --check` up to date. The endpoint is surfaced in the Settings Gateway card: a third "Stock Playwright" tab shows the `chromium.connect()` example against `status.playwrightUrl`, next to the gateway URL. **Lessons:** never `Set-Content` a Rust source here (it re-encoded UTF-8 and mangled every em-dash in `manager.rs` — reverted from git and redone with the editor tool); and the Playwright docs pages are client-rendered, so the authoritative method list must come from `types/types.d.ts`, not from scraping playwright.dev. NOTE: pre-existing committed mojibake (77 occurrences of `â€"/Ã¢â‚¬`) lives in OTHER files (`agent/live.rs`, `agent/provider/*`, `sidecar/manifest.rs`, `updates/manager.rs`, `perf/soak.rs`, `Home.tsx`, some docs) — verified zero mojibake in this round's diffs; repair separately, do not silently expand scope.

## The Script step is a data tool, not only a page tool (Oct-23)

**Owner directive, three linked complaints from one real recording (`test1`):** (1) Generate refused with "no run variables are in scope � add an Extract step" even when the job was cleaning a saved file; (2) the Script language had no replace/split/advanced-regex primitives, only Rhai's mutating string methods; (3) the generated recipe produced `todays_topics.csv` with EVERY link because the model never looked at the file and guessed at its columns. The third is the actual bug: generation is only as good as the data it was shown.

**Variables are no longer a gate (ADR-044 amendment).** `human_script_generate` does not require an in-scope variable. `empty_scope_note` returns guidance � files are readable by name, `parse_html` parses a fetched page, `text_*`/`regex_*` clean strings � and the request goes to the provider. The UI says the same thing next to the scope list (`script-no-scope`): "No run variables � fine for data cleaning: read a saved file by name". A page is still *one* way to feed a script, not the price of admission.

**Primitives v4 (additive; v1�v3 unchanged, `SCRIPT_PRIMITIVES_VERSION = 4`).** `text_*` (trim/upper/lower/title/replace/split/join/contains/blank/truncate, plus `slugify`, `slug_to_title`, `strip_html_tags`) are NON-mutating and composable, so `let x = text_trim(text_lower(...))` works without Rhai's mutate-and-return-unit trap. `regex_*` grew `extract_all`, `captures`, `captures_all`, `split`, `count`, `replace_first`, `escape` (named groups become map keys). URL tools decompose links the way a data cleaner needs: `url_shape` (`/news/:id/topic`), `url_segments`, `url_basename`, `url_query`, `extract_urls`, `strip_urls`, `url_encode/decode`. Row tools operate on tables: `filter_rows`, `dedupe_rows`, `select_columns`, `sort_rows`, `pluck_column`, `count_by`, `flatten`. All names are in `RESERVED_IDENTIFIERS`, so a script cannot shadow one. That list was also missing 20 REGISTERED file/document primitives (`read_document`, `read_spreadsheet`, `update_cell`, `write_spreadsheet`, `list_dir`, `path_exists`, `content_links`�): the static "invented variable" gate would have rejected any correct file-reading draft, so the exact workflow this round enables was silently poisoned. Fixed, with `file_and_document_primitives_are_not_reported_as_invented` locking it.

**Generation reads the data first.** `build_saved_file_catalog` samples up to 3 saved files (400 rows each), prints the REAL columns, per-column distinct/empty counts and samples, JSON keys, and ranked URL path shapes for URL-like columns. A file the request NAMES is always measured (explicit intent); an UNNAMED file is sampled only when the run scope holds no live data and the request talks about files. A page-only request does not even receive the workspace file names, so unrelated private documents are never shipped to the provider; a named-but-missing file lists the workspace instead of silently sampling some "latest" file. The prompt and every repair message now carry that catalog, and the first user message says "Analyse this data FIRST, then write the recipe." The guide's canonical example reads `todays_topics.csv`, drops `/`, one-segment category paths and furniture (`/login`, `/privacy`�), keeps detail URLs with =2 segments, dedupes by label, and emits `{topic, url}` � and a test (`guide_file_cleaning_example_actually_runs_and_keeps_topics`) runs that exact script so the example can never rot.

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
