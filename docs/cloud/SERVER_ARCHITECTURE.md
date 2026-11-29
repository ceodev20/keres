Keres — Server Architecture

Version: 1.0
Date: August 2026
Status: Planning

---

1. Purpose

This document defines the architecture of the Keres Server.

Keres Server is the headless execution layer that allows Keres to operate continuously without the desktop application.

It provides a stable server-side environment for:

- Browser profiles
- Browser sessions
- Agents
- Tasks
- Scheduling
- Automation
- Connectors
- Outputs
- Remote control
- Monitoring
- Persistence

The server must use the same Keres runtime contracts as the desktop application.

«Keres Server is not a separate browser system. It is the headless host for the Keres runtime.»

---

2. Core Principles

2.1 Same Runtime

Desktop and Server must use the same core runtime contracts.

Desktop
   │
   ▼
Keres Runtime
   │
   ▼
Browser Engines


Server
   │
   ▼
Keres Runtime
   │
   ▼
Browser Engines

There must not be separate browser-control implementations for desktop and server.

---

2.2 Headless by Default

The server must operate without:

- Desktop UI
- Tauri window management
- Interactive browser windows
- Manual configuration panels

The server may expose browser sessions through controlled remote interfaces when required.

---

2.3 API First

The server is controlled through Keres APIs.

Remote Client
      ↓
Authentication
      ↓
Authorization
      ↓
Keres API
      ↓
Application Services
      ↓
Keres Runtime

Clients must not directly control browser processes.

---

2.4 Local-First Compatibility

Keres Server should be capable of running on:

- Local machines
- Dedicated servers
- Cloud VMs
- Managed cloud instances
- On-premise infrastructure

The server architecture should not assume a particular infrastructure provider.

---

2.5 Simple Deployment

The normal deployment experience should not require users to understand:

- systemd
- Docker
- Linux services
- Browser installation
- CDP
- BiDi
- process management

Technical deployment options may exist, but Keres should provide a higher-level installation path.

---

3. Server Responsibilities

Keres Server owns:

Server
├── API
├── Authentication boundary
├── Authorization boundary
├── Runtime management
├── Profile management
├── Session management
├── Agent execution
├── Task execution
├── Scheduler
├── Connector execution
├── Persistence
├── Health monitoring
├── Configuration
├── Updates
└── Recovery

It does not own:

- Cloud provider billing
- Infrastructure billing
- Physical hardware
- Provider networking
- Provider account management

---

4. Server Architecture

                         Keres Server
                              │
        ┌─────────────────────┼─────────────────────┐
        │                     │                     │
     API Layer          Application Layer      Background Layer
        │                     │                     │
        │              ┌──────┼──────┐       ┌──────┼──────┐
        │              │      │      │       │      │      │
   Authentication   Profiles Agents Tasks  Scheduler Workers
   Authorization    Sessions Outputs       Connectors
        │
        ▼
                   Keres Runtime Layer
                         │
                  Runtime Manager
                         │
                  Engine Adapters
                   ┌─────┴─────┐
                   ▼           ▼
               Chromium      Gecko

---

5. Process Architecture

The initial server should favor a small number of well-defined processes.

Recommended model:

Keres Server
│
├── API Process
├── Runtime Manager
├── Worker Manager
└── Scheduler

Browser processes remain child processes managed by the runtime layer.

---

6. Single-Node Architecture

The first production server architecture should be optimized for a single machine.

                 Keres Server
                      │
       ┌──────────────┼──────────────┐
       │              │              │
      API          Scheduler      Workers
       │              │              │
       └──────────────┼──────────────┘
                      │
                Runtime Manager
                      │
             ┌────────┴────────┐
             ▼                 ▼
         Chromium            Gecko

This avoids premature distributed-system complexity.

---

7. Server Lifecycle

The server lifecycle is:

STARTING
   ↓
INITIALIZING
   ↓
LOADING
   ↓
READY
   ↓
RUNNING
   ↓
DRAINING
   ↓
STOPPING
   ↓
STOPPED

Failure states:

INITIALIZATION_ERROR
DEGRADED
RECOVERY

---

8. Startup Sequence

Recommended startup sequence:

Process Start
     ↓
Load Configuration
     ↓
Initialize Logging
     ↓
Initialize Storage
     ↓
Initialize Secrets
     ↓
Initialize Authentication
     ↓
Initialize Runtime Manager
     ↓
Discover Browser Engines
     ↓
Load Profiles
     ↓
Initialize Scheduler
     ↓
Initialize Workers
     ↓
Run Health Checks
     ↓
READY

The server must not accept normal workload execution until required subsystems are ready.

---

9. Graceful Shutdown

Shutdown must prevent partial execution wherever possible.

Shutdown Request
      ↓
Stop New Tasks
      ↓
Scheduler Drain
      ↓
Worker Drain
      ↓
Session Cleanup
      ↓
Runtime Cleanup
      ↓
Persist State
      ↓
Close Storage
      ↓
STOPPED

Active tasks should receive a controlled cancellation signal.

---

10. Crash Recovery

A server crash must not automatically result in corrupted task state.

On restart:

Server Start
    ↓
Load Persistent State
    ↓
Find Interrupted Executions
    ↓
Evaluate Recovery Policy
    ↓
Resume / Retry / Fail

The recovery system must distinguish between:

- Not started
- Started but interrupted
- Completed
- Unknown completion state

Unknown completion state must not blindly trigger duplicate external actions.

---

11. API Layer

The API layer is the primary interface to Keres Server.

Major API domains:

/auth
/profiles
/sessions
/runtimes
/agents
/tasks
/schedules
/outputs
/connectors
/nodes
/health
/updates

Exact transport and endpoint naming may evolve.

The underlying contracts must remain versioned.

---

12. API Design Principles

APIs should be:

- Explicit
- Versioned
- Authenticated
- Authorized
- Idempotent where appropriate
- Observable
- Backward-compatible where practical

Long-running operations should return operation identifiers rather than blocking indefinitely.

---

13. Long-Running Operations

Operations such as:

- Starting a browser
- Restoring a profile
- Running an agent
- Deploying an update
- Creating a backup

should use an operation model.

Request
  ↓
Operation ID
  ↓
Background Execution
  ↓
Progress
  ↓
Completion

Example:

operation_id: op_123
status: running
progress: 62%

---

14. Authentication Boundary

Authentication is handled before access to protected server APIs.

Client
  ↓
Authentication
  ↓
Identity
  ↓
Authorization
  ↓
API

Authentication architecture is defined separately in:

"AUTHENTICATION_ARCHITECTURE.md"

The server should consume authentication contracts rather than implement provider-specific identity logic throughout the application.

---

15. Authorization

Authorization determines whether an authenticated identity may perform an action.

Examples:

User
 ↓
Can access Profile A
 ↓
Can start Session
 ↓
Can execute Agent

Permissions must apply to:

- Profiles
- Sessions
- Agents
- Tasks
- Connectors
- Outputs
- Server administration
- Runtime administration

---

16. Runtime Integration

The server must use the existing Runtime Manager.

Server
  ↓
Runtime Service
  ↓
Runtime Manager
  ↓
Runtime Provider
  ↓
Engine Adapter
  ↓
Chromium / Gecko

The server must not launch browser processes directly from API handlers.

---

17. Runtime Ownership

Every runtime must have a clear owner.

Possible owners:

User
Agent
Task
System

Example:

Task
 ↓
Session
 ↓
Runtime

Ownership determines lifecycle and cleanup behavior.

---

18. Profile Integration

Profiles are persistent resources.

Profile
   ↓
Profile Repository
   ↓
Runtime Manager
   ↓
Session
   ↓
Browser

The server should never treat a profile as merely a browser directory.

A profile consists of logical identity and persistent state plus machine-specific runtime state.

---

19. Session Management

The server maintains sessions independently from HTTP connections.

A client disconnecting must not automatically terminate a browser session unless explicitly configured.

Client
  │
  └── disconnects
        ↓
Session continues

This is essential for remote execution.

---

20. Session Ownership

Each session must identify:

session_id
profile_id
owner
runtime_id
created_at
state

Optional metadata may include:

agent_id
task_id
node_id

---

21. Agent Integration

Agents execute through the Agent Runtime.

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
Session
 ↓
Browser

The server must not create a second agent execution architecture.

---

22. Task Integration

Tasks are persistent server resources.

Task
├── Agent
├── Profile
├── Goal
├── Permissions
├── Schedule
├── Output Policy
└── Execution Policy

The task does not contain infrastructure-specific execution logic.

---

23. Scheduler Integration

The scheduler is a server subsystem.

Scheduler
    ↓
Due Task
    ↓
Execution Request
    ↓
Worker
    ↓
Agent Runtime

Scheduler state must be persistent.

A server restart must not lose future schedules.

---

24. Worker Architecture

Workers execute long-running operations.

Initial model:

Worker Manager
     │
 ┌───┼────┬────┐
 ▼   ▼    ▼    ▼
 W1  W2   W3   W4

Workers may execute:

- Agent runs
- Task runs
- Browser operations
- Profile migrations
- Backups
- Connector delivery

---

25. Worker Isolation

Workers should not directly manipulate unrelated resources.

A worker receives an execution context:

Execution Context
├── execution_id
├── task_id
├── agent_id
├── profile_id
├── permissions
└── resource_limits

The worker operates within that boundary.

---

26. Concurrency

The server must enforce concurrency limits.

Examples:

Maximum:
- Browser sessions
- Browser processes
- Agent executions
- Tasks
- Connector jobs

Limits should exist at multiple levels:

Server
Organization
User
Profile
Agent
Task

Where appropriate.

---

27. Resource Management

Resource management should track:

CPU
Memory
Disk
Browser Processes
Sessions
Agents
Tasks

The server should reject or queue work when configured limits are exceeded.

---

28. Queue Architecture

The initial server should avoid introducing a distributed message broker unless required.

A persistent local queue is sufficient for the first single-node architecture.

Task
 ↓
Persistent Queue
 ↓
Worker
 ↓
Execution

A queue abstraction should still be used so a distributed backend can be introduced later.

---

29. Storage Architecture

The server should use a storage abstraction.

Application
     ↓
Repository
     ↓
Storage Interface
     ↓
Database / Filesystem / Object Storage

Core persistent data includes:

- Users
- Organizations
- Profiles
- Agents
- Tasks
- Schedules
- Executions
- Outputs
- Connector configurations
- Audit events

---

30. Database

The initial server database should prioritize reliability and operational simplicity.

The architecture should support:

Development
→ SQLite

Production
→ PostgreSQL or equivalent server database

The application should not scatter database-specific assumptions across business logic.

---

31. Filesystem Storage

The filesystem may be used for:

- Browser profile data
- Downloads
- Screenshots
- Temporary files
- Backups
- Runtime artifacts

Paths must be generated by Keres.

User-controlled paths must be validated before filesystem access.

---

32. Storage Isolation

A profile must not be able to access another profile's storage.

Conceptually:

/data
 ├── profiles
 │    ├── profile_A
 │    ├── profile_B
 │    └── profile_C
 │
 ├── tasks
 ├── outputs
 └── backups

The actual filesystem structure is an implementation detail.

---

33. Secrets

Secrets must be separated from ordinary application data.

Examples:

- Provider credentials
- Connector credentials
- AI provider credentials
- Proxy credentials
- Authentication secrets

Agents must not receive unrestricted access to the secrets store.

---

34. Agent Secret Access

If an agent needs a secret, access should occur through an explicit capability.

Agent
 ↓
Secret Request
 ↓
Permission Engine
 ↓
Policy
 ├── Allow
 ├── Deny
 └── Human Approval

Raw secret-store access must not be exposed as a generic agent tool.

---

35. Browser Networking

The server network layer must preserve profile-level network configuration.

Server Network
      │
      ▼
Keres Network Layer
      │
      ├── Profile A → Proxy A
      ├── Profile B → Proxy B
      └── Profile C → Direct

One profile's network configuration must not leak into another.

---

36. Browser Debugging Interfaces

CDP and BiDi are internal engine interfaces.

They must not be exposed directly to the public network.

External Client
      ↓
Keres API
      ↓
Automation API
      ↓
Engine Adapter
      ↓
CDP / BiDi

---

37. API Rate Limiting

Server APIs should support rate limiting.

Rate limits may apply to:

- Authentication
- API requests
- Task creation
- Agent execution
- Browser launches
- Connector delivery

Limits should be configurable.

---

38. Idempotency

Operations that can produce external side effects should support idempotency where practical.

Examples:

- Task submission
- Agent execution requests
- Connector delivery
- Profile restoration
- Deployment operations

Example:

Request
idempotency_key = abc123

Repeated requests should not unintentionally create duplicate work.

---

39. Execution State

Every execution must have a persistent state.

QUEUED
  ↓
STARTING
  ↓
RUNNING
  ↓
COMPLETED

Alternative paths:

RUNNING
 ├── PAUSED
 ├── CANCELLED
 ├── FAILED
 └── INTERRUPTED

---

40. Execution Checkpoints

Long-running tasks should periodically persist safe checkpoints.

Example:

Task
 ↓
Step 1 ✓
 ↓
Step 2 ✓
 ↓
Step 3
 ↓
Server Crash
 ↓
Restart
 ↓
Recover

Checkpointing must not imply that every browser action is automatically safe to replay.

---

41. Output Handling

Agent and task results are converted into structured output events.

Agent
 ↓
Task Result
 ↓
Output Event
 ↓
Output Router
 ↓
Connector

The server should not embed notification logic inside the agent runtime.

---

42. Connector Execution

Connectors run through a controlled connector subsystem.

Connector Manager
      │
 ┌────┼─────┬──────┐
 ▼    ▼     ▼      ▼
Email Webhook PWA Browser

Failures must be isolated from the primary task execution where possible.

---

43. Notification Reliability

Connector delivery should support:

- Retry
- Backoff
- Failure state
- Delivery history
- Dead-letter handling where necessary

A notification failure should not automatically mean the underlying task failed.

---

44. Health Architecture

The server exposes health endpoints.

Example conceptual states:

Healthy
Degraded
Unhealthy

Health should cover:

API
Database
Storage
Runtime
Browser Engines
Scheduler
Workers
Network

---

45. Liveness vs Readiness

These must be separate.

Liveness

«Is the server process alive?»

Readiness

«Can the server safely execute workloads?»

Example:

Liveness  = healthy
Readiness = false

during startup or recovery.

---

46. Diagnostics

The server should provide structured diagnostics.

Possible information:

Server Version
Runtime Version
Engine Versions
OS
CPU
Memory
Disk
Database Status
Storage Status
Worker Status
Scheduler Status

Sensitive credentials and private task content must not be included.

---

47. Logging

Logs should be structured.

Every significant operation should be traceable through identifiers such as:

request_id
execution_id
task_id
agent_id
session_id
profile_id
runtime_id

Sensitive information must be redacted.

---

48. Audit Events

Security-sensitive operations must generate audit events.

Examples:

- User login
- Profile access
- Profile export
- Agent creation
- Permission change
- Secret access
- Task execution
- Connector authorization
- Server administration
- Remote control
- Update

Audit architecture is separate from ordinary application logs.

---

49. Configuration

Server configuration should be divided into:

System Configuration

- Server address
- Ports
- Storage
- Runtime paths
- Resource limits

Application Configuration

- Authentication
- Scheduler
- Workers
- Connectors
- Updates

User Configuration

- Profiles
- Agents
- Tasks
- Preferences

These must not be mixed.

---

50. Environment Configuration

Environment variables may configure deployment-specific secrets and infrastructure settings.

They must not become the primary configuration mechanism for ordinary users.

Example:

KERES_SERVER_PORT
KERES_DATA_DIR
KERES_DATABASE_URL

Exact variable names are implementation details.

---

51. Server Installation

Supported installation paths may include:

Keres Installer
      ↓
Local Server

Keres CLI
      ↓
Server Installation

Cloud Deployment
      ↓
Automated Bootstrap

The application itself should provide the same server runtime regardless of installation method.

---

52. Container Support

Containers may be supported.

Container
│
└── Keres Server
     ├── Runtime
     ├── Workers
     └── Scheduler

However, the core architecture must not depend on Docker.

A native installation must remain possible where browser/runtime compatibility requires it.

---

53. System Service

On Linux servers, Keres may integrate with a system service manager.

Conceptually:

Operating System
      ↓
Keres Service
      ↓
Keres Server

Service management is a deployment concern, not part of the agent or browser architecture.

---

54. Server Updates

The update lifecycle:

Check
 ↓
Download
 ↓
Verify
 ↓
Drain
 ↓
Backup Critical State
 ↓
Update
 ↓
Start
 ↓
Health Check
 ↓
Resume

Failed updates should support rollback.

---

55. Browser Runtime Updates

Browser engines must be independently versioned.

Keres Server
│
├── Keres Version
├── Chromium Version
└── Gecko Version

The server must validate compatibility before activating a new engine runtime.

---

56. Server Backup

Backups should include:

- Database
- Profile data
- Agent definitions
- Task definitions
- Scheduler state
- Connector configuration
- Critical application configuration

Secrets require separate secure handling.

Caches and temporary browser state should normally be excluded.

---

57. Restore

Restore must validate:

Backup Version
Application Compatibility
Profile Compatibility
Database Integrity
Storage Integrity

A restore should never silently overwrite an active production installation.

---

58. Multi-User Support

The server architecture must support multiple users without requiring separate server processes.

Server
 │
 ├── Organization A
 │    ├── User A1
 │    └── User A2
 │
 └── Organization B
      ├── User B1
      └── User B2

Resource isolation is enforced by the authorization and ownership model.

Detailed architecture belongs in:

"MULTI_USER_ARCHITECTURE.md"

---

59. Server vs Cloud

Keres Server and Cloud Architecture are related but distinct.

Server

Defines:

«How Keres runs headlessly.»

Cloud

Defines:

«How Keres Server is provisioned and operated on remote infrastructure.»

Cloud Architecture
        ↓
Provision Server
        ↓
Keres Server
        ↓
Keres Runtime

The cloud layer must not duplicate server functionality.

---

60. Server vs Desktop

Desktop adds:

- UI
- Window management
- Interactive controls
- Local user experience

Server adds:

- Headless execution
- API access
- Persistent workers
- Remote control
- Continuous operation

Both consume:

Profiles
Runtime
Sessions
Automation
Agents
Tasks
Outputs

---

61. Remote Control

Remote clients may:

- View server state
- View tasks
- Start tasks
- Stop tasks
- Pause agents
- Resume agents
- View outputs
- Manage profiles
- View activity
- Request approvals

All remote actions pass through authentication and authorization.

---

62. No Direct Browser Control

The server must never expose:

Browser Process
CDP Port
BiDi Port
Filesystem
Shell

directly to untrusted remote clients.

All access passes through Keres capability boundaries.

---

63. Shell Access

Shell access is not a Keres application capability.

A server administrator may have operating-system access outside Keres, but agents and normal Keres users must not receive arbitrary shell execution.

---

64. Agent Sandboxing

Agents must be restricted by:

- Tool permissions
- Filesystem permissions
- Network permissions
- Profile permissions
- Secret permissions
- Resource limits
- Task boundaries

Agent execution should never imply unrestricted server access.

---

65. Server Security Boundary

                     Internet
                        │
                       TLS
                        │
                Authentication
                        │
                Authorization
                        │
                    Keres API
                        │
              Application Services
                        │
        ┌───────────────┼───────────────┐
        ▼               ▼               ▼
     Profiles         Agents          Tasks
        │               │               │
        └───────────────┼───────────────┘
                        ▼
                  Keres Runtime
                        │
                  Browser Engines

---

66. Scaling Strategy

Keres should scale progressively.

Level 1 — Single Server

One Server
 ├── API
 ├── Workers
 ├── Scheduler
 └── Browsers

Level 2 — Dedicated Workers

API Server
    │
    ▼
Worker Nodes

Level 3 — Distributed Execution

Control Plane
     │
 ┌───┼────┬────┐
 ▼   ▼    ▼    ▼
Node Node Node Node

Distributed infrastructure should only be introduced when workload requirements justify it.

---

67. Server Node Abstraction

Even the first single-node implementation should model execution nodes conceptually.

Node
├── Identity
├── Capabilities
├── Resources
├── Health
└── Runtime

This makes later distributed execution possible without redesigning task contracts.

---

68. Worker Placement

Workers may eventually be placed based on:

- CPU
- Memory
- Engine availability
- Profile availability
- Network requirements
- Organization policy
- Task priority

The initial implementation may simply use the local node.

---

69. Cloud-to-Server Relationship

Cloud deployment should result in an ordinary Keres Server installation.

Cloud Provider
      ↓
Provision VM
      ↓
Install Keres Server
      ↓
Register Node
      ↓
Keres Cloud Node

There should not be a special "cloud browser engine."

---

70. Server API Compatibility

The API protocol must be versioned.

Client
  ↓
KERES_GATEWAY_V1
  ↓
Server

Protocol compatibility should be tested independently from UI versions.

---

71. Backward Compatibility

Server upgrades should preserve existing:

- Profiles
- Agents
- Tasks
- Schedules
- Connector configuration
- Execution history

Migration steps must be explicit and reversible where practical.

---

72. Operational States

The server should expose a simple operational status:

● Healthy
● Degraded
● Updating
● Draining
● Offline

Detailed diagnostics remain available separately.

---

73. User Experience Principle

Server administration should follow the same Keres UX philosophy:

«Choices first. Configurations second.»

A user should see:

Server

● Online

12 Profiles
4 Agents
7 Active Tasks

[ View Activity ]
[ Manage ]
[ Update ]

rather than:

CPU
RAM
systemd
Docker
ports
processes
browser sockets
worker PIDs

Technical details belong in diagnostics.

---

74. Developer Experience

Developers and administrators may access:

- API
- CLI
- Logs
- Diagnostics
- Runtime information
- Engine information
- Deployment configuration
- Health endpoints

These capabilities should not alter the underlying runtime architecture.

---

75. Testing Strategy

Server testing must include:

Unit Tests

- State machines
- Repositories
- Scheduling
- Authorization
- Resource management

Integration Tests

- API → service
- Service → runtime
- Scheduler → worker
- Worker → agent
- Agent → automation

Runtime Tests

- Chromium
- Gecko
- Session lifecycle
- Profile isolation

Recovery Tests

- Crash
- Restart
- Interrupted task
- Storage failure
- Browser crash

Security Tests

- Unauthorized access
- Cross-user access
- Cross-profile access
- Secret leakage
- API abuse

---

76. Deployment Validation

A new server installation should perform:

Configuration Check
      ↓
Storage Check
      ↓
Database Check
      ↓
Engine Check
      ↓
Runtime Check
      ↓
Authentication Check
      ↓
Health Check
      ↓
READY

---

77. Observability

Server metrics should include:

Runtime

- Browser launches
- Browser crashes
- Active sessions
- Runtime failures

Agent

- Active executions
- Completed executions
- Failed executions
- Average execution time

Tasks

- Queued
- Running
- Completed
- Failed
- Cancelled

Infrastructure

- CPU
- Memory
- Disk
- Network

---

78. Correlation

A user-facing operation should be traceable end-to-end.

Request ID
   ↓
Task ID
   ↓
Execution ID
   ↓
Agent ID
   ↓
Session ID
   ↓
Runtime ID
   ↓
Browser Process

This enables diagnostics without exposing raw internals to ordinary users.

---

79. Failure Classification

Server errors should be classified.

USER_ERROR
AUTH_ERROR
PERMISSION_ERROR
VALIDATION_ERROR
RESOURCE_ERROR
RUNTIME_ERROR
BROWSER_ERROR
STORAGE_ERROR
NETWORK_ERROR
PROVIDER_ERROR
INTERNAL_ERROR

This prevents unrelated failures from being presented as generic errors.

---

80. Recovery Philosophy

Keres should recover automatically when safe.

Examples:

Browser crash
→ Restart browser

Worker crash
→ Restart worker

Temporary connector failure
→ Retry

Server restart
→ Recover persistent state

But Keres must not automatically repeat potentially irreversible external actions without execution-state guarantees.

---

81. Server Architecture Rules

Rule 1 — Same Runtime

Server uses the same Keres Runtime as Desktop.

Rule 2 — API First

Remote clients use Keres APIs.

Rule 3 — No Direct Browser Exposure

CDP and BiDi remain internal.

Rule 4 — Headless

Server does not depend on desktop UI.

Rule 5 — Persistent State

Tasks, schedules, agents, and profiles survive server restarts.

Rule 6 — Explicit Ownership

Every runtime, session, task, and resource has an owner.

Rule 7 — Controlled Concurrency

Resource limits prevent uncontrolled workloads.

Rule 8 — Safe Recovery

Interrupted work is recovered according to explicit execution policies.

Rule 9 — Provider Agnostic

Server does not depend on a specific cloud provider.

Rule 10 — Cloud Is External

Cloud infrastructure provisions the server; Keres does not become the infrastructure provider.

Rule 11 — Security Boundaries

Agents and users never receive unrestricted server access.

Rule 12 — Progressive Complexity

Ordinary users see simple server controls. Developers can access deeper diagnostics.

---

82. Final Architecture

                         Keres Client
                    ┌─────────┼─────────┐
                    │         │         │
                 Desktop     CLI       PWA
                    │         │         │
                    └─────────┼─────────┘
                              │
                       Authenticated API
                              │
                       ┌──────▼──────┐
                       │ Keres Server│
                       └──────┬──────┘
                              │
             ┌────────────────┼────────────────┐
             │                │                │
            API           Application       Workers
             │             Services           │
             │                │                │
             │        ┌───────┼───────┐       │
             │        │       │       │       │
             │     Profiles  Agents  Tasks   Scheduler
             │        │       │       │       │
             └────────┴───────┼───────┴───────┘
                              │
                       Keres Runtime
                              │
                       Runtime Manager
                              │
                    ┌─────────┴─────────┐
                    ▼                   ▼
                Chromium              Gecko

---

83. Final Product Principle

Keres Server should feel like:

«A remote Keres workspace that is always available.»

Not:

«A Linux server that happens to run browser automation.»

The architecture should therefore keep infrastructure complexity below the Keres API boundary.

The fundamental promise is:

«The same Keres runtime that powers the desktop can run continuously on a server, while users interact with it through simple, secure, high-level Keres controls.»
---

## Stage 31 Addendum - Cloud Control Plane (ADR-060)

The backend Worker owns the managed execution control plane:

- `POST /v1/cloud/*` desktop routes (Keres session bearer).
- `POST /v1/cloud/runner/*`, `/v1/cloud/jobs/*` runner routes (machine token +
  single-use job token).
- One-minute cron trigger (`scheduled` export) for wakes, overlap queueing,
  missed occurrences, and the watchdog.
- R2 bucket `CLOUD_BUNDLES` for encrypted bundles.
- Supabase migration `0010_cloud_control_plane.sql`.

Service data only. The backend never receives plaintext cookies, passwords,
task outputs, or key material.

Provider secrets (`FLY_API_TOKEN`, `FLY_APP_NAME`, `KERES_CLOUD_IMAGE`) live
as Worker secrets. The desktop and runner never see them.
