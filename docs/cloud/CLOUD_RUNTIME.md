Keres — Cloud Runtime Architecture

Version: 1.0
Status: Architecture
Date: August 2026

---

1. Purpose

"CLOUD_RUNTIME.md" defines how the Keres runtime operates when deployed on a remote server.

The Cloud Runtime is the execution environment for:

- Browser sessions
- Agents
- Tasks
- Scheduled tasks
- Automation
- Connectors
- MCP
- Remote control
- Persistent workloads

The Cloud Runtime must use the same Keres runtime contracts as Desktop and CLI environments.

The fundamental rule is:

«Cloud is an execution environment, not a different Keres product.»

---

2. Core Principle

Keres should have one runtime model.

                    Keres Runtime Contracts
                            │
             ┌──────────────┼──────────────┐
             │              │              │
          Desktop          CLI          Cloud
             │              │              │
             └──────────────┼──────────────┘
                            │
                     Runtime Engine
                            │
                   Engine Adapter
                     ┌──────┴──────┐
                     ▼             ▼
                 Chromium       Gecko

Cloud must not implement a second browser-control architecture.

---

3. Cloud Runtime Responsibilities

The Cloud Runtime owns:

- browser runtime lifecycle
- profile execution
- session management
- automation
- agent execution
- task execution
- scheduler execution
- connector execution
- resource management
- health monitoring
- crash recovery
- persistent state
- remote API access
- secure enrollment
- runtime updates

The Cloud Runtime does not own:

- provider billing
- provider infrastructure accounts
- server purchasing
- cloud provider policies
- provider invoices

---

4. Runtime Layers

The Cloud Runtime consists of:

┌───────────────────────────────────────┐
│             Remote Clients            │
│ Desktop · PWA · CLI · API             │
├───────────────────────────────────────┤
│             Keres Server              │
├───────────────────────────────────────┤
│        Agent / Task Runtime           │
├───────────────────────────────────────┤
│          Session Manager              │
├───────────────────────────────────────┤
│          Runtime Manager              │
├───────────────────────────────────────┤
│           Profile System              │
├───────────────────────────────────────┤
│          Engine Adapters              │
├───────────────────────────────────────┤
│        Chromium · Gecko               │
├───────────────────────────────────────┤
│          Operating System             │
└───────────────────────────────────────┘

---

5. Cloud Runtime Instance

Each deployed Keres server represents a runtime instance.

Example:

instance:
  id: keres_cloud_01
  version: 1.x
  platform: linux
  architecture: x86_64
  state: ready

The instance has its own:

- identity
- configuration
- storage
- runtime state
- profiles
- sessions
- tasks
- agents
- credentials

---

6. Instance Identity

Every Cloud Runtime must have a unique Keres identity.

Cloud Server
     │
     ▼
Keres Instance Identity
     │
     ├── Instance ID
     ├── Public Identity
     └── Authentication Credentials

The identity must not depend solely on:

- IP address
- hostname
- provider resource ID

Infrastructure can change while the logical Keres instance remains identifiable.

---

7. Enrollment

Cloud Runtime enrollment occurs during bootstrap.

Desktop
   │
   │ enrollment
   ▼
Cloud Runtime
   │
   ▼
Instance Identity
   │
   ▼
Authenticated

After enrollment, normal communication uses the established Keres authentication mechanism.

Bootstrap credentials must not be reused as permanent credentials.

---

8. Runtime State

The Cloud Runtime should maintain explicit state.

created
   ↓
starting
   ↓
ready
   ↓
degraded
   ↓
recovering
   ↓
ready

Terminal states may include:

failed
decommissioned

---

9. Runtime State vs Provider State

These are different state machines.

Provider

provisioning
active
suspended
terminated

Keres

bootstrapping
starting
ready
degraded
failed

Keres must not assume:

Provider = active

means:

Keres = ready

Keres must perform its own health verification.

---

10. Runtime Health

The Cloud Runtime continuously evaluates:

- Keres server health
- runtime manager health
- browser process health
- storage health
- scheduler health
- agent worker health
- network availability
- resource pressure

A simplified model:

Healthy
   │
   ├── API
   ├── Runtime
   ├── Storage
   ├── Scheduler
   └── Workers

---

11. Health States

The runtime exposes:

healthy
degraded
unhealthy
recovering
offline

Healthy

Core services operate normally.

Degraded

Some non-critical capability is unavailable.

Unhealthy

Core execution is unavailable.

Recovering

Automatic recovery is in progress.

Offline

The instance cannot currently communicate with Keres clients.

---

12. Runtime Heartbeat

The Cloud Runtime should periodically report health.

Cloud Runtime
     │
     │ heartbeat
     ▼
Keres Control Endpoint

A heartbeat should contain only necessary metadata.

Example:

{
  "instance_id": "kr_cloud_01",
  "runtime_version": "1.x",
  "state": "healthy",
  "capacity": {
    "cpu": "available",
    "memory": "available"
  }
}

Secrets must never be included.

---

13. Runtime Manager

The Runtime Manager remains the central authority for browser processes.

Cloud Server
     │
     ▼
Runtime Manager
     │
     ├── Chromium Runtime
     ├── Gecko Runtime
     └── Future Engines

The agent system must never start browser processes directly.

---

14. Profile Execution

Profiles remain isolated in the Cloud Runtime.

Cloud Runtime
     │
     ├── Profile A
     │     └── Chromium
     │
     ├── Profile B
     │     └── Gecko
     │
     └── Profile C
           └── Chromium

Each profile maintains its own:

- storage
- cookies
- browser identity
- network configuration
- session state
- permissions

where supported by the underlying runtime.

---

15. Session Execution

Sessions belong to profiles.

Profile
   ↓
Runtime
   ↓
Session
   ↓
Pages

A Cloud Runtime may host many concurrent sessions subject to resource limits.

---

16. Resource Management

Cloud servers are finite.

The runtime must track:

- CPU
- memory
- disk
- browser processes
- sessions
- concurrent tasks
- agent executions

Example:

Server Capacity

CPU       ███████░░░ 72%
Memory    ████████░░ 81%
Sessions  18 / 24
Workers   6 / 8

---

17. Resource Policies

Keres should use configurable limits.

Example:

limits:
  max_sessions: 24
  max_agents: 8
  max_concurrent_tasks: 12
  max_memory_per_browser: 2048MB

These are logical Keres limits.

They must not assume a particular provider.

---

18. Admission Control

Before starting work, Keres should determine whether sufficient resources exist.

Task
 ↓
Admission Control
 ↓
Enough Capacity?
 ├── Yes → Execute
 └── No  → Queue

This prevents uncontrolled resource exhaustion.

---

19. Task Queue

Cloud tasks should execute through the task architecture.

Task
 ↓
Queue
 ↓
Scheduler / Worker
 ↓
Admission Control
 ↓
Agent Runtime
 ↓
Browser Session

The browser runtime should not implement task scheduling logic.

---

20. Worker Model

Workers execute bounded units of work.

Keres Server
     │
     ├── Worker 1
     ├── Worker 2
     ├── Worker 3
     └── Worker N

Workers should be managed by the Keres runtime.

A worker must not assume it owns the entire server.

---

21. Worker Isolation

Workers must operate within explicit boundaries.

A worker should have access only to:

- assigned task
- assigned agent
- authorized profile
- authorized tools
- required credentials
- permitted outputs

It must not receive unrestricted system access.

---

22. Browser Process Isolation

Each browser runtime should be tracked independently.

Worker
  ↓
Session
  ↓
Browser Runtime

If one browser process crashes:

Browser A ✕
Browser B ✓
Browser C ✓

Keres should recover Browser A without unnecessarily terminating unrelated sessions.

---

23. Crash Recovery

The Cloud Runtime must detect browser crashes.

Process
   ↓
Crash
   ↓
Detection
   ↓
Session State
   ↓
Recovery Policy

Recovery may include:

- restart browser
- reconnect session
- retry task
- mark task failed
- request human intervention

Recovery must respect task retry policies.

---

24. Agent Runtime

Agents execute above the browser runtime.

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

The Cloud Runtime does not create a special cloud-only agent API.

---

25. Scheduler

The scheduler runs inside the Cloud Runtime when enabled.

Scheduler
   ↓
Due Task
   ↓
Task Queue
   ↓
Worker

Scheduled tasks must persist across:

- server restart
- application restart
- temporary network failure

---

26. Scheduler Ownership

The scheduler belongs to Keres.

The cloud provider's scheduler must not become a required part of Keres task execution.

This keeps behavior consistent across:

Desktop
Server
Cloud

---

27. Persistent Storage

Cloud Runtime state must be stored separately from ephemeral process state.

Persistent

Profiles
Tasks
Agents
Schedules
Configuration
Audit metadata
Deployment metadata

Ephemeral

Browser processes
Temporary files
Worker memory
Temporary sessions
Runtime locks

---

28. Storage Architecture

Keres Server
     │
     ├── Persistent Data
     │
     │   ├── Profiles
     │   ├── Agents
     │   ├── Tasks
     │   └── Configuration
     │
     └── Runtime Data
         ├── Browser Processes
         ├── Temporary Files
         └── Worker State

Persistent storage must survive application restarts.

---

29. Profile Storage

Profiles should be stored in dedicated namespaces.

profiles/
  profile_A/
  profile_B/
  profile_C/

The exact filesystem layout is implementation-specific.

The important requirement is logical isolation.

---

30. Browser Runtime Storage

Browser runtime data must remain associated with the appropriate profile.

Avoid:

Shared Browser Storage

Prefer:

Profile
   ↓
Dedicated Browser Storage

This prevents accidental cross-profile contamination.

---

31. Secrets

Cloud Runtime secrets must be isolated from ordinary configuration.

Examples:

- AI provider credentials
- connector credentials
- browser credentials
- session credentials
- deployment credentials

Secrets should be:

- encrypted
- access-controlled
- auditable
- rotatable
- excluded from logs

---

32. AI Provider Boundary

AI providers remain replaceable.

Agent
 ↓
AI Provider Interface
 ├── Provider A
 ├── Provider B
 └── Provider C

The Cloud Runtime should not assume a specific model provider.

---

33. Network Architecture

Cloud Runtime network access should be controlled.

At minimum:

Internet
   │
   ▼
Keres Server
   │
   ├── API
   ├── Browser Runtime
   └── Connector Runtime

Administrative interfaces must not be exposed unnecessarily.

---

34. Remote Access

Remote clients should connect through authenticated Keres APIs.

Desktop
   │
PWA ──────► Keres API
   │
CLI ──────►

Clients must not connect directly to browser processes.

---

35. Browser Control Boundary

The following is prohibited:

PWA
 ↓
CDP
 ↓
Chromium

Instead:

PWA
 ↓
Keres API
 ↓
Automation API
 ↓
Session
 ↓
Engine Adapter
 ↓
CDP / BiDi

This preserves the Keres abstraction boundary.

---

36. API Gateway

The Cloud Runtime should expose a single logical API boundary.

External Clients
      ↓
Keres API
      ↓
Authorization
      ↓
Keres Services

The exact transport may include:

- HTTPS
- WebSocket
- streaming transport

depending on the operation.

---

37. Real-Time Events

Long-running tasks require event streaming.

Example:

Task Started
      ↓
Profile Started
      ↓
Browser Ready
      ↓
Page Navigated
      ↓
Action Executed
      ↓
Task Completed

The Cloud Runtime should expose structured events to authorized clients.

---

38. Remote Control

Remote control must use Keres operations.

PWA
 ↓
Remote Control API
 ↓
Permission / Authorization
 ↓
Task Runtime

Operations may include:

- pause
- resume
- cancel
- approve
- retry
- inspect
- stop

---

39. Human-in-the-Loop

If an agent requires approval:

Agent
 ↓
Permission Engine
 ↓
Approval Required
 ↓
PWA / Desktop
 ↓
Human
 ↓
Approve / Deny

The agent must remain paused until the decision is resolved.

---

40. Offline Client Behavior

The Cloud Runtime must not depend on a connected desktop client.

If the desktop disconnects:

Desktop
   X
   │
Cloud Runtime
   │
   ├── Scheduler continues
   ├── Agents continue
   └── Tasks continue

Client disconnection is not runtime failure.

---

41. Runtime Restart

A server restart should follow:

Shutdown Requested
      ↓
Stop New Tasks
      ↓
Finish / Checkpoint Active Work
      ↓
Stop Workers
      ↓
Stop Browsers
      ↓
Persist State
      ↓
Restart
      ↓
Recover State
      ↓
Resume Eligible Work

The exact behavior depends on task policies.

---

42. Graceful Shutdown

Keres should distinguish:

Graceful Shutdown

from:

Forced Shutdown

Graceful shutdown should prevent new work from starting.

Forced shutdown may terminate active processes.

---

43. Startup Recovery

On startup:

Load Persistent State
        ↓
Validate State
        ↓
Recover Scheduler
        ↓
Recover Tasks
        ↓
Recover Agents
        ↓
Initialize Runtime
        ↓
Health Check
        ↓
Ready

Incomplete work should be reconciled rather than blindly resumed.

---

44. Task Recovery

A task interrupted by a server restart should be classified.

Possible states:

queued
running
interrupted
recoverable
failed
completed
cancelled

Recovery policy determines whether execution resumes.

---

45. Idempotent Execution

Cloud Runtime operations should be designed for retries.

Examples:

start profile
create session
install runtime
submit task
send output

Operations that can be repeated must not produce unintended duplicates.

---

46. Duplicate Task Prevention

A task should have a stable execution identity.

Task
 └── Execution ID

If the client retries a request:

same execution ID
      ↓
existing execution found
      ↓
return current state

This prevents accidental duplicate executions.

---

47. Output Delivery

Cloud Runtime should use the Output Architecture.

Task
 ↓
Result
 ↓
Output Event
 ↓
Connector Router

The agent should not directly send email, notifications, or webhooks.

---

48. Connector Failures

A connector failure should not automatically mean that the browser task failed.

Example:

Browser Task
     ↓
Completed ✓
     ↓
Output
     ↓
Email Connector ✕

The task may remain:

COMPLETED

while the output delivery is:

FAILED

This separation is critical.

---

49. Cloud Sync

Cloud Runtime synchronization should operate through desired-state reconciliation.

Desktop Desired State
          │
          ▼
     Sync Protocol
          │
          ▼
     Cloud Runtime
          │
          ▼
     Actual State

Cloud Runtime should report actual state.

Desktop should not assume its local state is authoritative after deployment.

---

50. Conflict Resolution

If both sides change configuration:

Desktop
   │
   ├── Desired State A
   │
Cloud
   │
   └── Actual State B

Keres must use explicit conflict rules.

Never silently overwrite important configuration.

---

51. Runtime Version Updates

Runtime updates should be managed separately from provider infrastructure.

Provider Server
      │
      ▼
Keres Update System
      │
      ▼
Keres Runtime

A provider update must not be required for normal Keres software updates.

---

52. Update Strategy

A runtime update should follow:

Check Compatibility
       ↓
Backup Required State
       ↓
Download Verified Artifact
       ↓
Install
       ↓
Migrate
       ↓
Start
       ↓
Health Check
       ↓
Complete

If health verification fails:

Rollback

where supported.

---

53. Browser Engine Updates

Browser engines must remain independently versioned.

Keres Runtime
   │
   ├── Chromium Version
   └── Gecko Version

The runtime must verify compatibility before activating a new engine version.

---

54. Runtime Quotas

Cloud deployments may impose quotas.

Examples:

Maximum Profiles
Maximum Sessions
Maximum Concurrent Agents
Maximum Storage
Maximum Tasks
Maximum Browser Processes

Quota enforcement belongs to Keres.

Provider billing limits remain provider-owned.

---

55. Backpressure

If capacity is exhausted:

New Task
   ↓
Capacity Check
   ↓
No Capacity
   ↓
Queue

Keres should not blindly start additional browser processes.

---

56. Resource Pressure

If the server approaches resource limits:

Normal
 ↓
Pressure
 ↓
Protection
 ↓
Recovery

Possible actions:

- stop accepting new work
- reduce concurrency
- delay queued tasks
- terminate expired sessions
- request human intervention

Destructive actions should not happen automatically unless explicitly authorized.

---

57. Cloud Runtime and Provider Hardware

Keres should not hard-code provider specifications.

Instead:

Provider Capabilities
        ↓
Available Hardware
        ↓
Keres Deployment
        ↓
Runtime Capacity

The runtime determines practical capacity from actual resources.

---

58. Runtime Capability Reporting

The Cloud Runtime should expose capabilities.

Example:

Runtime Capabilities

Chromium       ✓
Gecko          ✓
Agents         ✓
Scheduler      ✓
Remote Control ✓

Capacity

CPU            4 vCPU
Memory         8 GB
Storage        100 GB

This allows clients to make informed decisions.

---

59. Capability vs Configuration

Capabilities answer:

«What can this runtime do?»

Configuration answers:

«What should this runtime do?»

These must remain separate.

---

60. Multi-Tenant Boundary

If a Cloud Runtime supports multiple users:

Organization
   │
   ├── User A
   │    ├── Profiles
   │    └── Agents
   │
   └── User B
        ├── Profiles
        └── Agents

Authorization must be enforced before resource access.

---

61. Resource Ownership

Every persistent resource should have an ownership boundary.

Examples:

Profile → Owner
Agent   → Owner
Task    → Owner
Output  → Owner
Secret  → Owner

Server administrators may have additional privileges depending on deployment policy.

---

62. Cloud Runtime Security

The Cloud Runtime must assume that remote APIs are hostile.

Security controls include:

- authentication
- authorization
- input validation
- rate limiting
- session validation
- secret isolation
- filesystem restrictions
- process restrictions
- network restrictions
- audit logging

---

63. Browser Security Boundary

Browser automation must remain constrained by Keres permissions.

An agent should not gain unrestricted host access simply because it controls a browser.

---

64. Filesystem Boundary

Browser and agent operations must use explicit filesystem capabilities.

Avoid:

Agent
 ↓
Entire Server Filesystem

Prefer:

Agent
 ↓
Authorized File Capability
 ↓
Specific Resource

---

65. Process Boundary

Agents should not receive arbitrary process execution capabilities by default.

If process execution is ever required:

Agent
 ↓
Permission Engine
 ↓
Explicit Capability
 ↓
Restricted Execution

---

66. Cloud Runtime Logs

Logs should be structured.

Categories include:

runtime
browser
agent
task
scheduler
connector
security
deployment
system

Logs must not contain secrets.

---

67. User-Facing Activity

Technical logs should be translated into understandable activity.

Example:

10:03
Agent started

10:04
Profile launched

10:05
Task processing

10:07
Task completed

Users should not need to read raw process logs.

---

68. Diagnostics

Advanced users should be able to access:

- runtime status
- process health
- engine versions
- resource usage
- task diagnostics
- scheduler diagnostics
- connector diagnostics
- deployment information

These belong behind progressive disclosure.

---

69. Cloud Runtime API

The API should expose logical operations such as:

getInstance
getHealth
getCapabilities

listProfiles
startProfile
stopProfile

listSessions
getSession

listTasks
createTask
cancelTask
retryTask

listAgents
pauseAgent
resumeAgent

getDeployment
getDeploymentStatus

The API should not expose raw process internals by default.

---

70. Runtime Events

The runtime should emit structured events.

Examples:

runtime.started
runtime.ready
runtime.degraded
runtime.recovering
runtime.stopped

profile.started
profile.stopped

session.created
session.closed

task.started
task.completed
task.failed

agent.started
agent.paused
agent.completed

---

71. Event Delivery

Events may be delivered through:

HTTPS
WebSocket
Server-Sent Events

depending on client requirements.

The event model remains Keres-owned.

---

72. Cloud Runtime and PWA

The PWA is a control surface.

PWA
 ↓
Keres API
 ↓
Cloud Runtime

The PWA must not contain its own execution engine.

---

73. Cloud Runtime and Desktop

Desktop is another control surface.

Desktop
 ↓
Keres API
 ↓
Cloud Runtime

Both clients should see the same logical state.

---

74. Cloud Runtime and CLI

CLI follows the same model.

CLI
 ↓
Keres API
 ↓
Cloud Runtime

CLI commands should not bypass runtime contracts.

---

75. Control Plane vs Execution Plane

Keres should conceptually separate:

Control Plane
    │
    ├── Authentication
    ├── Configuration
    ├── Desired State
    ├── Remote Control
    └── Deployment
            │
            ▼
Execution Plane
    │
    ├── Browser
    ├── Agents
    ├── Tasks
    ├── Scheduler
    └── Connectors

For a self-hosted deployment, both may run on the same server.

The logical separation should still exist.

---

76. No Mandatory Central Keres Cloud

Keres Cloud Runtime should not require Keres to host the user's browser workload.

The architecture should support:

User
 ↓
Provider
 ↓
User's Server
 ↓
Keres Runtime

This keeps infrastructure ownership with the user.

---

77. Optional Keres Services

Future hosted services may provide:

- authentication
- licensing
- update metadata
- optional synchronization
- telemetry where explicitly enabled
- hosted AI integrations

These services must not become mandatory for basic self-hosted execution unless product requirements explicitly change.

---

78. Failure Independence

Cloud Runtime should continue operating if optional Keres cloud services are temporarily unavailable.

For example:

Keres Cloud Service ✕
        │
        ▼
User's Keres Server ✓
        │
        ├── Browser ✓
        ├── Agents ✓
        └── Scheduler ✓

Core execution should remain local to the user's deployment where possible.

---

79. Internet Dependency

Individual tasks may require internet access.

The Keres Runtime itself should not unnecessarily depend on continuous connectivity to a Keres-owned control plane.

---

80. Backup

Persistent Cloud Runtime state should support backup.

Important data includes:

Profiles
Agents
Tasks
Schedules
Configuration
Deployment Metadata
Required Secrets

Backups must be encrypted.

Browser cache and temporary files should not automatically be treated as backup-critical data.

---

81. Disaster Recovery

Recovery should support:

Server Lost
    ↓
New Server
    ↓
Install Keres
    ↓
Restore Persistent State
    ↓
Restore Profiles
    ↓
Verify
    ↓
Resume Eligible Work

This connects with:

"PROFILE_PORTABILITY.md"

and

"DEPLOYMENT_ARCHITECTURE.md".

---

82. Cloud Runtime and Profile Portability

The runtime must distinguish:

Portable Profile Data

from:

Machine-Specific Runtime State

This allows a profile to move without blindly copying an entire server filesystem.

---

83. Scaling Model

Initial Cloud Runtime deployments should prioritize simplicity.

Preferred model:

One Server
    │
    ├── Keres Server
    ├── Runtime Manager
    ├── Workers
    ├── Scheduler
    └── Browser Processes

Do not introduce distributed orchestration before actual scale requires it.

---

84. Future Horizontal Scaling

If workload eventually requires multiple servers:

                Control Plane
                     │
          ┌──────────┼──────────┐
          ▼          ▼          ▼
       Worker A   Worker B   Worker C
          │          │          │
       Browsers   Browsers   Browsers

This should be an evolution of the runtime contracts, not a replacement.

---

85. Worker Registration

Future workers may register:

Worker
  ↓
Capabilities
  ↓
Capacity
  ↓
Available

The scheduler can then assign tasks based on:

- capacity
- required browser engine
- profile location
- task requirements
- policy

---

86. Cloud Runtime Placement

A task should describe requirements rather than a specific machine.

Example:

requirements:
  engine: chromium
  memory: 2GB
  region: eu

The scheduler determines where it can execute.

---

87. Runtime Affinity

Some resources may require affinity.

Examples:

Profile
 ↓
Specific Runtime

because:

- profile state is local
- browser session is active
- credentials are bound to a runtime
- task is already executing

The scheduler must respect such constraints.

---

88. Cloud Runtime Migration

A running browser session should not be assumed to be migratable.

Therefore:

Running Session
      ↓
Machine-bound

Portable data can move.

Live browser processes generally cannot.

---

89. Safe Migration

Migration should use:

Stop
 ↓
Persist
 ↓
Transfer
 ↓
Restore
 ↓
Verify
 ↓
Resume

rather than pretending live browser processes can always move between machines.

---

90. Runtime Decommissioning

When a deployment is intentionally removed:

Stop New Work
     ↓
Complete / Cancel Tasks
     ↓
Stop Agents
     ↓
Stop Browsers
     ↓
Backup if selected
     ↓
Remove Keres Runtime

Provider resource deletion remains a separate provider action.

---

91. Cloud Runtime and Licensing

If Keres is commercially gated:

Cloud Runtime
      ↓
License Validation

Licensing must not unnecessarily interrupt already-running local workloads.

License policy should distinguish:

- installation
- activation
- continued execution
- renewal
- expired subscription
- offline grace periods

The licensing architecture should be defined separately.

---

92. Cloud Runtime and Payment

Keres software licensing and provider infrastructure billing are separate.

Keres Payment
      │
      └── Keres License

Provider Payment
      │
      └── Server Infrastructure

A Keres subscription failure must not be confused with a provider payment failure.

Likewise, a provider billing failure must not be treated as a Keres license failure.

---

93. Cloud Runtime UX

The user should primarily see:

Cloud

● Online

Server
8 vCPU · 16 GB RAM

Agents
4 running

Tasks
12 scheduled

Profiles
18

[ Manage ]

Advanced information appears only when requested.

---

94. Deployment Details

Advanced users may see:

Provider
Region
Server ID
Runtime Version
Engine Versions
Storage
Network
Health

Ordinary users should not need this information.

---

95. Runtime Actions

Primary actions:

Start
Stop
Restart
Sync
Update
View Activity

Advanced actions:

Diagnostics
Logs
Runtime Configuration
Recovery
Deployment Details

Destructive actions remain deliberately separated.

---

96. Cloud Runtime Observability Model

Three layers should exist:

User Activity
     ↓
Operational Events
     ↓
Technical Logs

Example:

User:
"Task completed."

Operational:
task.completed

Technical:
worker/session/browser execution logs

Each layer serves a different audience.

---

97. Support Diagnostics

When a user reports a problem, Keres should be able to generate a diagnostic bundle containing safe metadata.

It may include:

- Keres version
- OS
- architecture
- runtime version
- engine versions
- provider type
- deployment state
- health state
- recent error identifiers
- resource metrics

It must exclude:

- passwords
- API keys
- cookies
- browser credentials
- session tokens
- private page content
- unrelated user data

---

98. Cloud Runtime Testing

Testing should include:

Runtime

- startup
- shutdown
- restart
- recovery

Browser

- Chromium
- Gecko
- profile isolation
- session isolation

Agent

- execution
- cancellation
- recovery
- permissions

Scheduler

- persistence
- missed runs
- restart recovery

Network

- disconnect
- reconnect
- proxy failure

Storage

- full disk
- unavailable storage
- backup/restore

Deployment

- bootstrap
- update
- rollback
- migration

---

99. Chaos / Failure Testing

Important failure scenarios include:

Browser crashes
Server restarts
Network disappears
Provider API unavailable
Storage temporarily unavailable
AI provider unavailable
Connector unavailable
Desktop disconnects
PWA disconnects
Worker crashes
Scheduler restarts

Keres should recover gracefully wherever possible.

---

100. Final Architecture

                         KERES CLOUD RUNTIME
                                  │
                ┌─────────────────┼─────────────────┐
                │                 │                 │
           Control Plane      Agent Platform    Runtime Plane
                │                 │                 │
          Authentication        Agents          Runtime Manager
          Remote Control        Tasks                 │
          Desired State         Scheduler             │
          Configuration         Outputs               │
                │                 │                   │
                └─────────────────┼───────────────────┘
                                  │
                            Session Manager
                                  │
                            Profile System
                                  │
                         Engine Adapter Layer
                           ┌──────┴──────┐
                           ▼             ▼
                       Chromium       Gecko
                           │             │
                           └──────┬──────┘
                                  │
                              OS / Server
                                  │
                           Cloud Provider

---

101. Final Rules

Rule 1 — One Runtime

Desktop, CLI, and Cloud use the same Keres runtime contracts.

Rule 2 — Cloud Is Not a Separate Product

Cloud is another execution environment.

Rule 3 — Keres Owns Software Execution

Keres manages its runtime, agents, tasks, sessions, and browsers.

Rule 4 — Providers Own Infrastructure

Providers manage hardware, infrastructure, and billing.

Rule 5 — No Manual SSH

Users should never need SSH to deploy or operate normal Keres workflows.

Rule 6 — Runtime State Is Explicit

Provider state and Keres runtime state are separate.

Rule 7 — Desired State Drives Reconciliation

The runtime should converge toward the requested configuration.

Rule 8 — Browser Processes Are Managed

Agents and clients never directly own browser processes.

Rule 9 — Resource Limits Are Mandatory

Cloud workloads must respect available CPU, memory, storage, and concurrency.

Rule 10 — Failures Are Isolated

A browser, worker, connector, or task failure should not unnecessarily bring down the entire runtime.

Rule 11 — Client Disconnection Is Not Runtime Failure

Desktop and PWA clients can disconnect while cloud execution continues.

Rule 12 — Persistent State Survives Restart

Tasks, schedules, agents, profiles, and configuration must have defined recovery behavior.

Rule 13 — Secrets Are Isolated

Provider credentials, Keres credentials, AI credentials, and browser credentials are separate security domains.

Rule 14 — Remote Clients Use Keres APIs

Clients never directly control CDP, BiDi, or browser processes.

Rule 15 — Scale Only When Needed

Start with a simple single-server runtime and evolve toward distributed workers only when real workloads justify it.

---

102. Final Principle

«A Keres Cloud Runtime should behave like a remote Keres computer.»

From the user's perspective:

My Computer
    │
    └── Keres

and:

My Cloud Server
    │
    └── Keres

should feel fundamentally the same.

The difference is only where the runtime executes.

The architecture should therefore preserve one consistent flow:

User
 ↓
Keres Interface
 ↓
Keres APIs
 ↓
Keres Runtime
 ↓
Profile
 ↓
Session
 ↓
Browser

whether the runtime is running on a desktop, dedicated server, cloud VM, or future distributed worker environment.
---

## Stage 31 Addendum - Wake-on-Schedule Runtime (ADR-060)

The implemented runner is `keres-runner` (`src-tauri/src/bin/keres-runner.rs`),
built from the same Rust crate as Desktop and CLI.

Lifecycle:

```text
control-plane cron (every minute)
  -> wake_at = run_at - 60s
  -> provider start
  -> runner ready
  -> claim job
  -> install encrypted bundle
  -> CliCore + TaskManager execute
  -> report result
  -> claim next queued job or sleep
  -> provider stops billing on exit
```

Modes:

- `scheduled` - claim and execute queued task occurrences.
- `sync` - announce readiness only (bundle staging).
- `interactive` - reserved for the remote-login bridge (Stage 31E); the
  current runner reports `CLOUD_MODE_UNSUPPORTED` honestly.

The runner never starts a second browser lifecycle. Browser launch goes through
the existing Runtime Manager and engine adapters. Xvfb is started only on
Linux when `DISPLAY` is absent.

Watchdogs:

- Runner: per-job deadline (`KERES_MAX_JOB_MINUTES`, default 15).
- Control plane: lease expiry for claimed/running jobs and boot deadline for
  waking machines.
- Both stop the machine; the provider's exit-on-complete ends billing.

---

## Stage 31E - Interactive Remote Login (implemented)

The runner now supports `KERES_MODE=interactive`:

- Downloads and installs the latest bundle when `KERES_BUNDLE_DOWNLOAD_PATH`
  and `KERES_BUNDLE_KEY` are present.
- Starts the virtual display on `DISPLAY` (the image's `DISPLAY` variable
  alone is not a server), the selected profile through the normal Core with a
  forced headed launch, and websockify serving `/usr/share/novnc` on port 6080.
  Interactive sessions use TigerVNC's `Xtigervnc` so the RFB clipboard supports
  UTF-8 extended clipboard; Xvfb + x11vnc remains the fallback and the
  scheduled-job display. Interactive engine startup uses a 90-second window
  (`KERES_INTERACTIVE_STARTUP_TIMEOUT_MS`) rather than the 30-second default.
- The runner reports startup phases and safe failures (`booting`,
  `bundle_installed`, `browser_starting`, `browser_ready`, `vnc_starting`,
  `ready`, `failed`) through `/v1/cloud/runner/sessions/:id/phase`; desktop and
  PWA poll the session heartbeat and show the failure instead of a black screen.
- Closing marks the session closed immediately and returns; runner stop, bounded
  state-sync wait, and ephemeral retirement continue in the background. Cloud
  bundles include `workflows/` so workflow-backed tasks resolve on the runner.
- Interactive saves have a 300-second server budget and report granular
  `saveProgress` (`capturing profile state`, `stopping browser`, `packing`,
  `uploading`, `retrying upload`, `rebasing bundle`, `waiting for retry`,
  `saved`/`failed`). The runner uploads once, retries transient failures with
  backoff, rebases on `CLOUD_PROFILE_CONFLICT` using `latestBundleId`, and keeps
  the packed bundle on disk for 170 seconds after a terminal failure so the
  client's "Try saving again" action can trigger `/retry-save` without
  recapturing the stopped browser. The control plane accepts retries for 180
  seconds after failure; a late runner failure can never overwrite a durable
  `saved` state.
- Save archives use deflate level 1 for text and `Stored` (no compression
  level) for already-compressed binary extensions such as `.ldb`, `.bin`,
  `.sqlite`, images, and fonts; browser caches remain excluded.
- `KERES_INTERACTIVE_SCREEN=WIDTHxHEIGHT` selects the exact interactive
  resolution (PWA measures its visible stage; desktop defaults to 1920x1080).
  The runner clamps it to 320..2560 x 360..1600.
- After the browser maps, the runner uses `xdotool` to move and resize every
  visible Chromium/Firefox/Camoufox window to that resolution. Chromium also
  receives the matching `--window-size` at launch. This is what makes Gecko
  sessions fill the frame instead of opening at a default small size.
- The desktop noVNC `viewUrl` includes `resize=scale`; the PWA uses its native
  RFB canvas and exact-fit screen instead.
- The Fly machine exposes port 6080 through HTTPS; the Worker proxies only
  authenticated sessions and targets the exact machine with
  `fly-force-instance-id`.
- The desktop opens the returned `viewUrl` in an embedded noVNC iframe and
  closes the session (flush + sleep) when the modal closes.

Verified live: bundle install, noVNC page 200, noVNC JavaScript asset 200, and
a WebSocket `open` against `/websockify`.

- The control plane selects the newest **uploaded escrow** bundle for cloud
  jobs and interactive sessions, because managed machines can only unlock
  escrow envelopes. A newer device-key bundle is ignored for cloud until an
  escrow sync replaces it.
- The standard desktop `viewUrl` enables `autoconnect` and `reconnect` in
  addition to `resize=scale`; without them Debian noVNC stops at its Connect
  screen.
- Fly machine env is per-wake: interactive, profile, login, viewport, and
  bundle variables from a previous session are stripped before the next
  launch. This prevents a PWA mobile viewport from leaking into a desktop
  session.

- A claimed cloud job is authoritative: the runner no longer refuses a legacy
  task whose bundled execution target was desktop/recording. This removed the
  `CLOUD_TASK_TARGET_MISMATCH` machine-close loop for older schedules.
- Mobile Gecko sessions render at a safe minimum width (480px; Camoufox 512px
  because its window enforces 500px) with the PWA aspect ratio. noVNC scales
  the framebuffer into the 430px stage so the Firefox/Camoufox menu remains
  fully visible.
- PWA keyboard text uses a hidden textarea and the RFB clipboard
  (`clipboardPasteFrom` + `Ctrl+V`); it does not depend on native X11 text
  injection.
- The interactive image runs nginx on port 6080: `/control` proxies the
  authenticated focus WebSocket on 6090, while `/` proxies websockify on 6081.
  The Worker validates the cloud session token before forwarding to the exact
  machine.
- After launching the profile, the runner creates a system-owned automation
  session and exposes a read-only `FocusProbe` to the control server. The probe
  evaluates only active-element state and visible editable rectangles. It never
  returns field values, page text, URLs, cookies, or credentials.
- The probe also reports the browser-content offset inside the framebuffer and
  the current scroll position. The PWA uses the offsets to map taps correctly
  and uses `scrollY`/`scrollHeight` only as diagnostics.
- If the automation session or control server is unavailable, the interactive
  browser still launches; the PWA keeps the manual keyboard button and does not
  guess that a tap is editable.
- The PWA keeps one bar, converts swipes into RFB wheel masks with momentum, and
  sends taps as direct RFB pointer events. This avoids noVNC mouse capture
  blocking the bar and makes the remote scrollbar and page scrolling share the
  same pointer semantics.
- A lost VNC connection shows a blocking reconnect overlay and disables remote
  controls. Initial machine startup can return 502 until websockify/nginx are
  ready; the PWA retries the same session and enables controls only after RFB
  reports connected.

## Usage Accounting Invariants

- Billable compute is the wall-clock union of machine uptime intervals. The
  same interval must never be charged twice because multiple PWA sessions or
  job records overlap.
- The runner/control plane records one `cu_machine_*` interval per machine
  wake. Job and interactive-session rows are detail records; they do not
  multiply the billable total.
- `kind` is persisted on every usage row. Legacy rows are classified by
  `cu_cj_*` (job) and `cu_interactive_*` (interactive).
- Previous-run alerts are archived only when the next run reaches a terminal
  state. This preserves recovery detection and avoids silently clearing a
  failure before its replacement outcome is known.
- A remote-login close must not stop a machine while another active session
  still owns it. PWA pagehide sends a keepalive close request.
## Stage 33 Addendum - Always-On Watchers

- `cloud_enable` accepts `execution: "always_on"`. Managed runners require the
  monthly `addon_always_on` entitlement; BYO runners are included with Pro.
- Always-On machines are persistent, restart-always, and start with
  `KERES_MODE=always_on`. They install the latest escrow bundle, start
  `WatchManager`, and never sleep after a watch-triggered run.
- Always-On disables only the due-schedule scan. Queue dispatch and retries
  stay enabled so watch-triggered work still runs locally, while the control
  plane remains the sole owner of scheduled cloud jobs.
- BYO setup is one paste: the generated command downloads/serves the install
  script, installs Docker when needed, pulls the runner image, and starts it
  with `--restart unless-stopped`.
- `GET /v1/cloud/runner/bundle` lets a BYO runner fetch the latest bundle and
  escrow key. `POST /v1/cloud/notifications` delivers Keres alerts with the
  machine token.

## Self-hosted (BYO) interactive browser

BYO runners can serve the same Selkies cloud browser as managed machines:

- The install script accepts `--public-url https://<host>` and
  `--stream-port <port>` (default 6080). It maps the container stream port to
  `127.0.0.1` only and passes `KERES_PUBLIC_URL`. The runner registers the
  validated HTTPS origin through `POST /v1/cloud/runner/ready`; the Worker never
  downgrades BYO streaming to plain HTTP.
- `POST /v1/cloud/remote-login` stores a non-secret `launch_config` on the
  session. A BYO runner claims it with
  `POST /v1/cloud/runner/interactive/claim`; the escrow bundle key is unwrapped
  on claim and never persisted. One live interactive session per machine is
  enforced (`0051_cloud_one_active_session.sql`), and an active cloud job blocks
  opening a browser with `CLOUD_BUSY`.
- The runner spawns an embedded interactive child which installs only the
  selected profile state, reports phases through the existing runner routes,
  and polls `GET /v1/cloud/runner/sessions/:id/status` for close/expiry. Closing
  never calls Fly APIs or stops the self-hosted machine; the child captures
  portable login state, stops the browser, uploads a profile-scoped bundle, and
  returns to the polling loop.
- `/stream/*` and `/control` are proxied to `machine.publicBaseUrl`. Control
  WebSocket authentication validates the session token through the control
  plane before accepting input. Stream/control errors distinguish
  `CLOUD_SESSION_CLOSED` (410), `CLOUD_BROWSER_MACHINE_GONE`,
  `CLOUD_BROWSER_UNSUPPORTED`, and `CLOUD_BROWSER_ENDPOINT_REQUIRED`.
- Heartbeat responses include `streamAvailable` and `streamErrorCode`; desktop
  and PWA only mount the iframe after the Worker confirms the stream can be
  proxied, and keep the save overlay mounted on save failure instead of
  remounting a dead session.
- Self-hosted stream helpers are cleaned up across sessions (`nginx -s quit` +
  helper cleanup) so repeated opens on the same container keep port 6080 free.
