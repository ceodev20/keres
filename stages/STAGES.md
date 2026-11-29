Absolutely. The key architectural correction is that Keres Backend is not a user-data backend. Keres remains local-first, while Cloud Files backups and local backup/restore provide user-controlled persistence and portability.

Keres Browser — Development Stages

Version: 3.0
Status: Active
Product: Keres Browser
Architecture: Local-first Browser Runtime + AI Agent Platform

---

1. Development Philosophy

Keres follows one fundamental rule:

«Do not rebuild what already exists. Integrate the layers we have already designed, then add the next capability.»

Keres should remain:

- Local-first
- Privacy-oriented
- Simple for non-technical users
- Powerful for technical users
- Modular
- Reliable
- Secure
- Extensible
- Provider-independent where practical

The product should not become a collection of unnecessary infrastructure services.

Keres should own the browser runtime, automation, agents, tasks, scheduling, security boundaries, and product experience.

External systems should be used where they already solve a problem well.

Examples:

- Chromium → browser engine
- Gecko/Camoufox → browser engine
- Playwright → compatibility layer
- Composio → external SaaS integrations
- Cloud Files → user-owned backups and workspace storage
- Cloud providers → infrastructure for cloud execution
- Supabase → authentication/database primitives
- Cloudflare Workers → Keres API/backend boundary

---

2. Core Product Principle

Keres is not a cloud storage platform.

The user's operational data should not be stored on Keres servers.

The Keres backend exists primarily to protect and operate the commercial software.

Keres Backend
    │
    ├── Authentication
    ├── Authorization
    ├── Licensing
    ├── Entitlements
    ├── Device Sessions
    └── Security / Product Control

The user's actual Keres workspace remains under the user's control.

User
 │
 ▼
Keres Desktop
 │
 ├── Profiles
 ├── Browser identities
 ├── Agents
 ├── Tasks
 ├── Schedules
 ├── Workflows
 ├── Recordings
 ├── Agent memory
 ├── Credentials
 └── Local history
 │
 ├──────────────► Local Storage
 │
 ├──────────────► Cloud Files Backups
 │                  (Keres Cloud Files)
 │
 └──────────────► Backup / Restore
                    (local or user-selected destination)

Keres should therefore avoid collecting or storing user workspace data centrally.

---

3. Data Ownership Model

Keres-Owned Data

Keres may store minimal information required to operate and protect the product:

- Keres account identity
- Authentication state
- Device registration
- Subscription state
- License entitlement
- Feature entitlement
- Security-related metadata
- Minimal service configuration
- Minimal audit/security events where necessary

This data exists to answer questions such as:

«Is this a valid Keres account?»

«Is this device authorized?»

«Does this account have access to this feature?»

«Is this software installation licensed?»

---

User-Owned Data

The following should remain outside the Keres backend:

- Browser profiles
- Browser sessions
- Cookies
- Local storage
- Browser history
- Identity configurations
- Agent configurations
- Agent memory
- Tasks
- Schedules
- Workflows
- Recordings
- Playback data
- Automation data
- User-created files
- Credentials
- Secrets
- API keys
- Task results
- Workspace history
- Backups

Keres should not turn these into centrally stored cloud records merely for convenience.

---

4. Storage Architecture

                    Keres Application
                           │
             ┌─────────────┴─────────────┐
             │                           │
       Local Workspace             Cloud Files
              │                       Backups
              │                           │
              ▼                           ▼
       Local Database                Cloud Files
       Local Files                 Optional Backups
       Local Secrets                     │
             │                           │
             └─────────────┬─────────────┘
                           │
                     Backup / Restore
                           │
                           ▼
                  User-selected storage

The Keres backend is intentionally outside this data path.

The backend does not become the destination for workspace synchronization.

---

5. Product Architecture

                         Keres Browser
                              │
        ┌─────────────────────┼─────────────────────┐
        │                     │                     │
        ▼                     ▼                     ▼
   Browser Runtime       Agent Platform       Experience System
        │                     │                     │
        │                     ├── Memory           │
        │                     ├── Permissions      │
        │                     ├── Tasks            │
        │                     └── Scheduler        │
        │                                           │
        ▼                                           ▼
 Chromium / Gecko                           Desktop Experience
 Camoufox
        │
        ▼
 Fingerprint / Network / Session
        │
        ▼
 Automation API
        │
        ├── Native MCP
        ├── Playwright Compatibility
        └── CLI

External services attach at defined boundaries:

                 Keres
                   │
       ┌───────────┼────────────┐
       │           │            │
       ▼           ▼            ▼
   Composio     Cloud Files   Cloud Providers
 Integrations     Backups      Infrastructure
                    │
                    │
               Keres Cloud
                  storage

---

6. Agent Architecture

The agent system remains inside Keres.

AI Agent
   │
   ▼
Native MCP
   │
   ▼
Keres Automation API
   │
   ▼
Keres Runtime
   │
   ├── Browser
   ├── Profile
   ├── Session
   └── Automation

The agent does not directly control the browser engine.

The Keres runtime remains the authority over browser execution.

---

7. Integration Boundary

Keres should not build a large native connector ecosystem.

External application integrations are delegated to Composio.

Keres Task
    │
    ▼
Task Result
    │
    ▼
Composio
    │
    ├── Email
    ├── Slack
    ├── Discord
    ├── CRM
    ├── Google services
    └── Other supported services

Keres owns:

- Task
- Task execution
- Task result
- Permissions
- Agent behavior
- Browser automation
- Local workspace

Composio owns:

- External service integrations
- External service tool access
- Integration-specific authentication where supported
- External service invocation

Keres should not duplicate Composio's connector infrastructure.

---

8. Backend Boundary

The Keres backend is intentionally small.

Keres Desktop
      │
      │ HTTPS
      ▼
Cloudflare Workers
      │
      ├── Authentication verification
      ├── Authorization
      ├── Entitlements
      ├── Licensing
      ├── Device management
      ├── Subscription state
      ├── Security controls
      └── Product API
      │
      ▼
Supabase
      │
      ├── Auth
      └── PostgreSQL

The backend should not become:

- Keres workspace storage
- Agent memory storage
- Task database
- Profile storage
- Browser session storage
- Recording storage
- Cloud backup system
- User file storage

The backend's purpose is to protect and operate the Keres product.

---

9. Completed Development Stages

The following stages are considered implemented.

---

Stage 1 — Foundation

Established the Keres project foundation.

Includes:

- Tauri application
- Rust backend
- React/TypeScript frontend
- Core project structure
- Configuration
- Logging
- Error handling
- Development conventions
- Initial security boundaries

---

Stage 2 — Core Runtime

Implemented the core Keres runtime.

Includes:

- Runtime lifecycle
- Process management
- IPC
- Runtime state
- Browser launch infrastructure
- Runtime health
- Shutdown/recovery behavior

---

Stage 3 — Profile System

Implemented portable browser profiles.

Includes:

- Profile creation
- Profile metadata
- Profile storage
- Profile lifecycle
- Profile configuration
- Profile isolation
- Profile persistence

---

Stage 4 — Chromium Engine

Integrated Chromium runtime support.

Includes:

- Chromium launch
- CDP integration
- Browser lifecycle
- Engine configuration
- Runtime health
- Engine-level controls

---

Stage 5 — Gecko Engine

Integrated Gecko-based runtime support.

Includes:

- Gecko runtime
- Browser lifecycle
- BiDi integration
- Engine configuration
- Runtime management

---

Stage 6 — Engine Architecture

Established the engine abstraction.

Keres Runtime
      │
      ▼
Engine Adapter
      │
 ┌────┴─────┐
 ▼          ▼
Chromium   Gecko

Engine-specific complexity remains behind adapters.

---

Stage 7 — Fingerprint Architecture

Established the fingerprint system.

Includes:

- Fingerprint configuration
- Profile association
- Engine boundaries
- Consistency rules
- Runtime application
- Validation architecture

---

Stage 7A — Engine-Level Fingerprint Hardening & Fork Integration

Established engine-level hardening.

Includes:

- Chromium hardening
- Gecko hardening
- Stock engine validation
- Firefox privacy controls
- Camoufox integration
- "Engine::Camoufox"
- "CAMOU_CONFIG"
- Hardening matrix
- Engine-level validation

Keres does not hide engine substitutions behind misleading abstractions.

---

Stage 8 — Network Architecture

Implemented network configuration and isolation.

Includes:

- Proxy configuration
- Network routing
- Profile association
- Network state
- Validation
- Failure handling

---

Stage 9 — Session System

Implemented browser session management.

Includes:

- Session lifecycle
- Session state
- Launch/close behavior
- Session recovery
- Profile/session association

---

Stage 10 — Automation API

Implemented the Keres automation layer.

Includes:

- Browser automation primitives
- Navigation
- Interaction
- Page control
- Session control
- Runtime integration

---

Stage 11 — Native MCP

Implemented native Model Context Protocol support.

Architecture:

AI Agent
   │
   ▼
Keres Native MCP
   │
   ▼
Automation API
   │
   ▼
Runtime

Users do not need to install a separate Playwright MCP server.

---

Stage 12 — Playwright Compatibility

Implemented Playwright compatibility.

Includes:

- Playwright adapter
- Compatibility layer
- Python client
- Automation interoperability

Keres remains independent from Playwright internally.

---

Stage 12B — Playwright Protocol Server

Make **stock** Playwright clients work against Keres, with no Keres SDK and no
Keres-shaped API.

Includes:

- Playwright's own client/server wire protocol (Apache-2.0) on a loopback
  `/playwright` endpoint
- `Root.initialize` handshake exposing the session's browser as
  `preLaunchedBrowser`; launching stays refused
- Playwright selector language compiled onto the engine-neutral Automation API
  locators
- Strict mode (an ambiguous selector is an error, not a silent first match)
- A generated API coverage matrix and a conformance suite driven by the stock
  `playwright-core` client
- ADR-045, which amends ADR-012 §1's envelope and keeps §2 (the Developer
  access escape hatch), §3 (Camoufox on BiDi), and §6 (Profile ≠ Context)

Keres remains independent from Playwright internally: the protocol server
issues Automation Operations and never talks to an engine directly.

---

Stage 13 — Compatibility & Detection Lab

Implemented browser compatibility and validation tooling.

Includes:

- WebGL testing
- Canvas testing
- Font testing
- Media testing
- Browser capability testing
- Detection-oriented validation
- Compatibility matrix

---

Stage 14 — Keres Experience System

Implemented the simplified product experience.

Primary principle:

«Choices over configurations.»

A non-technical user should be able to:

Create Profile
      ↓
Choose what they need
      ↓
Launch

without understanding:

- Chromium
- Gecko
- CDP
- BiDi
- fingerprint internals
- runtime internals

Advanced controls remain available through progressive disclosure.

---

Stage 15 — Reliability & Performance

Implemented reliability and performance foundations.

Includes:

- Runtime recovery
- Performance gates
- Resource management
- Failure handling
- Stability validation
- Performance testing

---

Stage 16 — Security & Privacy

Implemented the security baseline.

Includes:

- Secret handling
- Local credential protection
- Permission boundaries
- IPC security
- Runtime isolation
- Secure defaults
- Privacy controls

---

Stage 17 — Updates & Distribution

Implemented update and distribution foundations.

Includes:

- Application packaging
- Update infrastructure
- Version handling
- Distribution workflows
- Release integrity

---

Stage 18 — Enterprise Foundation

Implemented local enterprise primitives.

Includes:

- Organization concepts
- Policy foundations
- Local management primitives
- Audit foundations
- Permission architecture

This does not mean Keres has become a remote enterprise management platform.

Remote enterprise management remains future work only if justified by actual demand.

---

Stage 19 — Agent Platform Integration

Integrated the agent architecture with Keres.

Includes:

- Agent lifecycle
- Agent configuration
- Agent/runtime boundary
- Agent tools
- Agent workspace integration

---

Stage 20 — Agent Execution

Implemented actual agent execution.

Includes:

- Live agent execution
- Browser control
- Agent runtime
- Execution lifecycle
- Real-browser validation
- DeepSeek agent validation

Real agent execution has been verified against Chromium.

---

Stage 21 — Agent Memory & Context

Implemented agent memory and contextual state.

Includes:

- Memory model
- Context management
- Memory retrieval
- Agent context
- Local persistence

Agent memory remains user-owned data.

---

Stage 22 — Agent Permissions & Human-in-the-Loop

Implemented permission and HITL architecture.

Includes:

- Permission policies
- Agent permission boundaries
- Human approval
- Sensitive action handling
- Auditability

The agent must operate within the Keres permission model.

---

Stage 23 — Task System

Implemented the task system.

Task lifecycle:

DRAFT
  ↓
READY
  ↓
QUEUED
  ↓
RUNNING
  ↓
COMPLETED

Failure paths:

RUNNING
   │
   ├── FAILED
   ├── CANCELLED
   ├── PAUSED
   └── RETRYING

Important architectural rules:

- Tasks do not contain their own permission policy.
- Tasks use the Stage 22 agent permission policy.
- The task queue is not a scheduler.
- "schedule_id" is reserved for Stage 24.
- Terminal tasks require explicit re-arming to run again.
- Recovery records interrupted attempts honestly.
- Retry behavior is deterministic.
- Dispatch goes through the existing AgentService.
- No second execution runtime is created.

---

10. Productization Roadmap

The next stages focus on turning the completed architecture into a complete product.

---

Stage 24 — Scheduler

Goal

Allow users to run tasks automatically according to time-based schedules.

The scheduler builds on the existing Task System.

It does not create another execution system.

Schedule
   │
   ▼
Task
   │
   ▼
AgentService
   │
   ▼
Keres Runtime

Scope

Implement:

- Schedule model
- One-time schedules
- Recurring schedules
- Calendar-based schedules
- Time zones
- Profile timezone support
- Persistent schedules
- Missed-run handling
- Schedule locking
- Pause/resume
- Schedule history
- Scheduler events
- Task dispatch integration

UX

Prefer human-readable scheduling:

Every weekday
09:00
Profile timezone

instead of exposing cron syntax by default.

Advanced scheduling can be available later if necessary.

Boundary

The scheduler decides:

«When should this task run?»

The task system decides:

«What should run?»

The agent system decides:

«How should it execute?»

---

Stage 25 — Composio Integration

Goal

Connect Keres tasks to external applications without building a native connector ecosystem.

Keres
  │
  ▼
Task Result
  │
  ▼
Composio
  │
  ▼
External Service

Scope

Implement:

- Composio integration boundary
- Authentication handoff
- Tool discovery
- Tool registration
- Tool invocation
- Result mapping
- Error mapping
- Permission enforcement
- Secret isolation
- Integration status
- Retry handling
- Activity/audit information

Ownership

Keres owns:

- Task
- Task execution
- Task result
- Permissions

Composio owns:

- External application integrations
- External service authentication where supported
- External service tool invocation

---

Stage 26 — Keres Authentication & Licensing

Goal

Protect the commercial product without moving user workspace data to Keres servers.

Scope

Implement:

- Keres account
- Sign in
- Sign out
- Session management
- Device registration
- Device/session management
- Subscription state
- License entitlement
- Feature entitlement
- Offline entitlement cache
- Grace periods
- Entitlement recovery
- Secure local token storage

Important Boundary

Authentication/licensing data is Keres service data.

User workspace data is not.

---

Stage 27 — Keres Backend Platform

Goal

Provide the minimal backend required for authentication, authorization, licensing, and product control.

Recommended infrastructure:

                    Cloudflare
                  Workers / API
                       │
          ┌────────────┼────────────┐
          │            │            │
          ▼            ▼            ▼
       Auth        Entitlement   Security
       checks       checks        controls
          │            │            │
          └────────────┼────────────┘
                       ▼
                    Supabase
                       │
              ┌────────┴────────┐
              ▼                 ▼
         Supabase Auth      PostgreSQL

Cloudflare Workers

Responsible for:

- Keres API
- Authentication verification
- Authorization
- Entitlement checks
- Licensing logic
- Device registration
- Subscription state
- API versioning
- Rate limiting
- Security controls
- Webhooks
- Health endpoints
- Observability

Supabase Auth

Responsible for:

- User authentication
- Sessions
- JWT issuance
- Account identity

Supabase PostgreSQL

Stores only Keres service data such as:

- Accounts
- Entitlements
- Subscription state
- Device registrations
- Minimal security metadata
- Product configuration where required

Explicitly NOT Stored

The backend must not become a repository for:

- Profiles
- Cookies
- Browser sessions
- Agent memory
- Tasks
- Schedules
- Workflows
- Recordings
- Credentials
- API keys
- User files
- Backups
- Workspace history

Architectural Rule

«Cloudflare Workers is the Keres backend boundary. Supabase provides managed primitives. Neither becomes the user's workspace.»

---

Stage 28 — Keres CLI

Goal

Provide technical users with a command-line interface using the same Keres architecture.

Example:

keres auth login
keres auth logout
keres auth status

keres profile list
keres profile create

keres agent list
keres agent run

keres task list
keres task run

keres schedule list
keres schedule create

Rules

The CLI must:

- Use the same Keres APIs
- Reuse the same authentication model
- Reuse the same task model
- Reuse the same scheduler
- Reuse the same runtime
- Avoid creating a second execution engine

The CLI is another interface to Keres, not another Keres.

---

Stage 29 — Cloud Files Backups

Goal

Let users keep a copy of their Keres workspace in Keres Cloud Files without
depending on a third-party storage account.

Keres Desktop
      │
      ▼
Backup Engine
      │
      ▼
Cloud Files
      │
      ▼
Keres-managed storage (user's cloud quota)

Uploads and downloads are explicit user actions. Keres never uploads or
syncs workspace data on its own; backups are ordinary `.kbackup` files the
user can list, download, and restore.

Scope

Support backup and restore of appropriate user-owned data such as:

- Profiles
- Identity configurations
- Agents
- Tasks
- Schedules
- Workflows
- Recordings
- User configuration

Sensitive credentials and secrets require separate protection and should not automatically be treated like ordinary workspace files.

Implemented in the Backups page:

- Upload an existing `.kbackup` file to the `backups` folder in Cloud Files
- List remote backups with size and timestamp
- Download a remote backup
- Restore a downloaded backup through the existing backup engine
- Quota-aware errors that name Cloud Files
- Pro-gated access using the user's Cloud Files quota

Principle

«Keres provides the backup path. The user's Cloud Files quota holds the copy.»

---

Stage 30 — Backup & Restore

Goal

Give users reliable ownership and recovery of their Keres workspace.

Backups should be possible without Keres storing the backup centrally.

Keres Workspace
      │
      ▼
Backup Engine
      │
      ├── Local disk
      ├── External drive
      ├── User-selected cloud storage
      └── Other supported destination

Scope

Implement:

- Backup creation
- Backup format
- Manifest
- Versioning
- Integrity verification
- Encryption
- Backup destinations
- Backup history
- Full restore
- Selective restore
- Corruption detection
- Restore validation

Principle

«Backup is controlled by the user, not Keres.»

---

Stage 31 — Cloud Execution

Goal

Allow Keres users to run Keres workloads on cloud infrastructure they control.

Keres is an orchestrator, not a cloud provider.

User
  │
  ▼
Keres
  │
  ▼
Select Cloud Provider
  │
  ▼
Connect Provider Account
  │
  ▼
Select Region
  │
  ▼
Select Hardware
  │
  ▼
Provider provisions infrastructure
  │
  ▼
Keres deploys runtime
  │
  ▼
Cloud Keres Runtime

Ownership Model

The user owns:

- Cloud provider account
- Cloud provider relationship
- Infrastructure billing
- Cloud resources

The provider owns:

- Infrastructure
- Compute
- Networking
- Infrastructure billing

Keres owns:

- Deployment orchestration
- Keres runtime deployment
- Configuration
- Application lifecycle
- Cloud Keres management

Keres Must Not

Keres should not:

- Become a cloud provider
- Process infrastructure payments
- Resell cloud compute
- Build a cloud marketplace
- Require SSH
- Require manual Docker installation
- Require manual worker installation
- Require manual environment configuration
- Require users to manually copy profiles to servers

Provider Integration

Keres should use provider APIs wherever possible.

The target experience is:

Connect Provider
      ↓
Select Region
      ↓
Select Hardware
      ↓
Deploy
      ↓
Keres manages the application

Provider-specific infrastructure complexity remains behind provider adapters.

---

11. Final Architecture

After Stage 31, the product architecture should look like:

                         KERES
                           │
       ┌───────────────────┼────────────────────┐
       │                   │                    │
       ▼                   ▼                    ▼
 Browser Runtime      Agent Platform      Experience
       │                   │                    │
       │                   ├── Memory           │
       │                   ├── Permissions      │
       │                   ├── Tasks            │
       │                   └── Scheduler        │
       │
       ▼
 Automation API
       │
       ├── Native MCP
       ├── Playwright
       └── CLI
       │
       ├───────────────────────┐
       ▼                       ▼
   Composio                 User Storage
   Integrations             │
                             ├── Local
                             ├── Cloud Files
                             └── Backup
                                 
       │
       ▼
 Cloud Execution
       │
       ▼
 User's Cloud Provider

Separately:

Keres Desktop
      │
      │ Authentication / Authorization
      ▼
Keres Backend
      │
      ├── Cloudflare Workers
      └── Supabase

The backend is not connected to the user's workspace data path.

---

12. Data Boundary Rule

This rule applies to all future development:

«If a feature can work without sending user workspace data to Keres servers, it should.»

Before adding any backend functionality, ask:

1. Does Keres genuinely need this data?
2. Is the data required for authentication or authorization?
3. Is the data required for licensing or product security?
4. Can the operation remain local?
5. Can the user-controlled storage layer handle it instead?

If the answer is that Keres does not need the data, do not put it on the Keres backend.

---

13. Product Data Flow

Normal desktop usage:

User
  ↓
Keres Desktop
  ↓
Local Workspace
  ↓
Browser Runtime
  ↓
Agent / Task / Scheduler
  ↓
Result

Authentication:

Keres Desktop
  ↓
Keres Backend
  ↓
Authenticate / Authorize
  ↓
Entitlement
  ↓
Keres Desktop

Cloud backups:

Keres Desktop
  ↓
Backup Engine
  ↓
Cloud Files
  ↓
Keres-managed storage

Backup:

Keres Desktop
  ↓
Backup Engine
  ↓
User-selected destination

External integrations:

Keres Task
  ↓
Composio
  ↓
External Application

Cloud execution:

Keres
  ↓
User's Cloud Provider
  ↓
Cloud Keres Runtime

---

14. Product Monetization Boundary

Keres monetizes the Keres product itself.

Potential structure:

Free
 │
 ├── Desktop Browser
 ├── Profiles
 ├── Automation
 ├── Agents
 └── Local Workspace

Paid
 │
 ├── Expanded Profile Limits
 ├── Cloud Backups
 ├── CLI
 ├── Advanced Automation
 └── Cloud Execution Features

Cloud infrastructure remains separate:

Keres Subscription
        +
User's Cloud Provider Bill

Keres does not need to become the infrastructure billing intermediary.

---

15. Future Development Rule

After Stage 31, do not automatically create more stages.

New work should be driven by:

- Real user demand
- Production failures
- Security requirements
- Performance problems
- Compatibility issues
- Enterprise requirements
- Revenue opportunities
- Operational evidence

Avoid creating speculative infrastructure simply because it could be useful someday.

---

16. Definition of Done

A stage is complete when:

- Implementation exists
- Tests exist
- Existing architecture is reused
- No unnecessary duplicate subsystem was introduced
- Security boundaries are enforced
- Failure paths are handled
- Documentation is updated
- UX is coherent
- Existing functionality remains intact
- Relevant automated tests pass
- Relevant integration tests pass
- Performance remains within established gates

For user-data features, an additional requirement applies:

«User workspace data must not be moved to Keres servers unless a future product decision explicitly changes the data-ownership model.»

---

17. Current Roadmap

Completed

Stage 1   Foundation
Stage 2   Core Runtime
Stage 3   Profile System
Stage 4   Chromium Engine
Stage 5   Gecko Engine
Stage 6   Engine Architecture
Stage 7   Fingerprint Architecture
Stage 7A  Engine-Level Fingerprint Hardening
Stage 8   Network Architecture
Stage 9   Session System
Stage 10  Automation API
Stage 11  Native MCP
Stage 12  Playwright Compatibility
Stage 12B Playwright Protocol Server
Stage 13  Compatibility & Detection Lab
Stage 14  Keres Experience System
Stage 15  Reliability & Performance
Stage 16  Security & Privacy
Stage 17  Updates & Distribution
Stage 18  Enterprise Foundation
Stage 19  Agent Platform Integration
Stage 20  Agent Execution
Stage 21  Agent Memory & Context
Stage 22  Agent Permissions & HITL
Stage 23  Task System

Next

Stage 24  Scheduler
Stage 25  Composio Integration
Stage 26  Keres Authentication & Licensing
Stage 27  Keres Backend Platform
Stage 28  Keres CLI
Stage 29  Cloud Files Backups
Stage 30  Backup & Restore
Stage 31  Cloud Execution

---

18. Final Product Direction

Keres should ultimately feel simple:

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

Behind that simple experience is:

Browser Engines
Fingerprint Architecture
Network Layer
Session System
Automation API
Native MCP
Playwright Compatibility
Agent Runtime
Memory
Permissions
Tasks
Scheduler
Security
Cloud Files Storage
Cloud Execution

But the user should not need to understand those layers.

The central product principles remain:

«Choices over configurations.»

«Local-first by default.»

«The user's data belongs to the user.»

«Keres authenticates and authorizes; it does not become the user's data warehouse.»

«Use existing infrastructure instead of rebuilding it.»

«One runtime, one task system, one permission system.»

«Do not make Keres bigger for the sake of making it bigger.»

«Build the smallest architecture that can support the actual product.»This version makes the data-ownership boundary explicit throughout the roadmap, especially in Stages 27, 29, 30, and 31.
---

## Stage 31 Implementation Breakdown (ADR-060 / ADR-061)

The original Stage 31 remains the product goal. The work is split into six
reviewable sub-stages.

### Stage 31A - Managed Control Plane

Deliverables:

- `cloud_machines`, `cloud_jobs`, `cloud_usage`, `cloud_sessions`,
  `cloud_key_envelopes` schema
- Desktop endpoints in `api/CLOUD_API.md`
- Cron trigger with wake buffer, overlap queueing, watchdog
- Provider adapter interface and `FlyProvider`
- Usage ledger and fair-use caps

Acceptance:

- Duplicate cron invocations never duplicate a run
- A running machine queues overlapping jobs instead of starting a second machine
- A watchdog stops a machine whose job exceeded its deadline

### Stage 31B - Pre-Baked Runner

Deliverables:

- `keres-runner` binary from the same Rust crate
- Linux image with Xvfb, Chromium, Camoufox dependencies, noVNC
- `SCHEDULED`, `INTERACTIVE`, `SYNC` modes
- Exit-on-complete and graceful SIGTERM
- Per-task and global watchdog

Acceptance:

- Runner completes a task and exits
- Forced termination leaves no orphan browser
- No secrets in logs or diagnostics

### Stage 31C - Encrypted Profile Sync

Deliverables:

- Encrypted bundle format and manifest
- R2 signed upload/download
- Device-key and escrow key modes (ADR-061)
- Conflict detection and revision checks

Acceptance:

- Bundle tampering produces `CLOUD_DECRYPT_FAILED`
- Device-key mode fails closed when the desktop cannot release the key
- Escrow mode requires explicit consent

### Stage 31D - Desktop Cloud UX

Deliverables:

- `Run in cloud` switch in the schedule editor
- Cloud status page, usage meter, job history
- `cloud_*` IPC commands
- Local scheduler skips cloud-target tasks
- Upgrade/add-on gate

Acceptance:

- A signed-in Pro user can enable cloud, sync a profile, and schedule a task in
  three decisions
- Cloud-target tasks never run twice locally and remotely

### Stage 31E - Interactive Remote Login

Deliverables:

- `NEEDS_LOGIN` job state and notification
- Outbound WebSocket relay
- noVNC modal inside Keres
- One-time session tokens and graceful cookie flush

Acceptance:

- Login happens entirely from the cloud IP
- No public VNC or debugging port exists
- Closing the modal flushes state and returns the machine to sleep

### Stage 31F - BYO Node and Hardening

Deliverables:

- Published `keres/runner` image
- Enrollment token flow
- Image update on wake and rollback
- Operator metrics, budget alerts, kill switch
- CLI `keres cloud status/run/sync/login/usage`

Acceptance:

- A user-owned VPS completes the same job contract
- Image updates preserve volume data
- Kill switch stops all managed machines
