Keres — Cloud Architecture

Version: 1.0
Date: August 2026
Status: Planning

---

1. Purpose

This document defines how Keres executes browser profiles, agents, tasks, and workloads on remote cloud infrastructure.

The cloud architecture must preserve the same runtime contracts used by desktop, CLI, and self-hosted Keres deployments.

The cloud is an execution environment, not a separate Keres product.

The primary architectural goal is:

«Move execution, not complexity.»

A user should be able to move a workload from a desktop machine to a remote server without learning SSH, Docker, Linux administration, browser installation, or infrastructure management.

---

2. Core Principles

2.1 Same Runtime, Different Environment

Keres Desktop, Server, and Cloud must consume the same core runtime contracts.

                    Keres APIs
                        │
                  Keres Runtime
                        │
                ┌───────┴───────┐
                │               │
             Desktop          Cloud
                │               │
             Runtime          Runtime
                │               │
             Chromium        Chromium
             Gecko           Gecko

The cloud must not create a second browser-control implementation.

---

2.2 Keres Does Not Become an Infrastructure Provider

Keres should not become responsible for:

- Owning cloud infrastructure
- Operating arbitrary user servers
- Collecting infrastructure payments
- Acting as the user's cloud provider
- Managing provider billing
- Becoming responsible for provider outages
- Handling provider-specific infrastructure contracts

The infrastructure provider remains responsible for infrastructure.

Keres is responsible for making Keres software easy to deploy and operate there.

---

2.3 Provider-Agnostic Architecture

Cloud execution should be designed around a provider abstraction.

Keres Cloud Layer
       │
       ▼
Infrastructure Adapter
       │
 ┌─────┼─────────┬──────────┐
 ▼     ▼         ▼          ▼
AWS   Azure    Contabo    Hetzner
                         ...

Provider-specific implementation details must remain behind adapters.

---

2.4 No SSH as the Primary User Workflow

SSH may exist as a developer/admin fallback.

It must not be required for the normal Keres deployment workflow.

The intended workflow is:

Choose Cloud
      ↓
Choose Provider
      ↓
Choose Hardware
      ↓
Connect Provider
      ↓
Authorize Keres
      ↓
Deploy
      ↓
Keres Installed
      ↓
Keres Connected

The user should not need to manually:

- SSH into the server
- Install Docker
- Install Rust
- Install Node
- Install Chromium
- Install Gecko
- Configure services
- Configure systemd
- Configure firewall rules
- Configure TLS
- Copy configuration files

---

3. Cloud Execution Model

A Keres cloud deployment consists of:

Cloud Server
│
├── Keres Server
│
├── Keres Runtime
│   ├── Chromium
│   └── Gecko
│
├── Agent Runtime
│
├── Scheduler
│
├── Task Runtime
│
├── Connector Runtime
│
└── Persistent Storage

The cloud server is therefore a Keres execution node.

---

4. Execution Node

A cloud execution node is a machine capable of running Keres workloads.

Execution Node
│
├── Node Identity
├── Keres Server
├── Runtime Manager
├── Browser Runtimes
├── Agent Workers
├── Scheduler
├── Storage
├── Secrets
├── Health Monitor
└── Update Manager

The node exposes Keres APIs rather than raw infrastructure APIs to users.

---

5. Cloud Control Plane vs Execution Plane

Keres should distinguish between control operations and workload execution.

Control Plane

Responsible for:

- Node registration
- Authentication
- Configuration
- Deployment
- Version management
- Health
- Metadata
- Policy
- Remote control

Execution Plane

Responsible for:

- Browser runtimes
- Profiles
- Sessions
- Agents
- Tasks
- Schedules
- Connectors
- Outputs

Architecture:

                 Keres Control
                       │
          ┌────────────┴────────────┐
          │                         │
       Desktop                     PWA
          │                         │
          └────────────┬────────────┘
                       │
                Keres Server
                       │
              ┌────────┴────────┐
              │                 │
        Control Plane     Execution Plane
                              │
                    ┌─────────┼─────────┐
                    ▼         ▼         ▼
                 Agents     Tasks    Browsers

---

6. Cloud Node Registration

Every cloud node must have a unique Keres identity.

Node
│
├── node_id
├── installation_id
├── version
├── capabilities
├── platform
├── architecture
├── resources
└── authentication identity

Node identity must not depend on:

- IP address
- hostname
- provider instance ID alone

Provider identifiers may be stored as metadata.

---

7. First-Linking Workflow

The first connection between a user's Keres account and a cloud node should be intentionally simple.

Recommended workflow:

Keres Desktop
      │
      ▼
Cloud → Add Server
      │
      ▼
Choose Provider
      │
      ▼
Connect Provider
      │
      ▼
Choose Server Size
      │
      ▼
Deploy Keres
      │
      ▼
Provider provisions server
      │
      ▼
Keres bootstrap
      │
      ▼
Node registers
      │
      ▼
Secure trust established
      │
      ▼
Server appears in Keres

The user should see:

«Connected»

rather than a collection of infrastructure identifiers.

---

8. Provider Authorization

Keres should prefer provider-supported authorization mechanisms.

Examples include:

- OAuth
- API tokens
- scoped API credentials
- provider application credentials
- short-lived credentials

Credentials must be scoped to the minimum operations required.

Keres should never request unrestricted infrastructure permissions when a narrower permission set is available.

---

9. Provider Abstraction

The internal provider interface should represent capabilities rather than provider-specific behavior.

Conceptually:

trait CloudProvider {
    fn authenticate();
    fn list_regions();
    fn list_sizes();
    fn create_server();
    fn get_server();
    fn delete_server();
    fn reboot_server();
    fn get_server_status();
}

Provider adapters translate these operations into provider-specific APIs.

---

10. Provider Capability Model

Not every provider supports the same capabilities.

Keres must therefore expose provider capabilities explicitly.

Example:

Provider
│
├── Server Creation
├── Server Deletion
├── Server Restart
├── Region Selection
├── Hardware Selection
├── API Provisioning
├── Image Deployment
├── Firewall Management
├── DNS Management
└── Automated Bootstrap

The UI should only expose supported capabilities.

---

11. Hardware Selection

Users should not need to understand infrastructure terminology.

Instead of:

8 vCPU
16 GB RAM
160 GB NVMe
Ubuntu 24.04

Keres may present:

Workload

○ Light
  Best for a few browser sessions

○ Standard
  Recommended

○ Heavy
  Multiple agents and browser sessions

○ Custom
  Choose hardware

Advanced users may view the underlying specifications.

---

12. Resource Profiles

Keres should eventually define workload-oriented resource presets.

Example:

Light
├── Small CPU
├── Low memory
└── Small storage

Standard
├── Medium CPU
├── Medium memory
└── Medium storage

Heavy
├── High CPU
├── High memory
└── Large storage

The provider adapter maps these requirements to available server sizes.

Keres should not assume every provider has identical hardware tiers.

---

13. Deployment Bootstrap

After a provider provisions a machine, Keres should bootstrap the node automatically.

Provider
   ↓
Server Created
   ↓
Bootstrap Agent
   ↓
Install Keres
   ↓
Install Browser Runtimes
   ↓
Configure Storage
   ↓
Configure Security
   ↓
Start Keres Server
   ↓
Register Node

The bootstrap process must be idempotent.

Running bootstrap twice must not corrupt the installation.

---

14. Bootstrap Security

Bootstrap credentials must be:

- short-lived where possible
- scoped
- encrypted in transit
- invalidated after registration
- never written into application logs

The bootstrap process must not expose permanent infrastructure credentials to the Keres runtime unnecessarily.

---

15. Cloud Node State

Nodes should expose a simple lifecycle.

PROVISIONING
     ↓
BOOTSTRAPPING
     ↓
REGISTERING
     ↓
READY
     ↓
RUNNING
     ↓
UPDATING
     ↓
DRAINING
     ↓
OFFLINE
     ↓
ERROR

The UI should translate these states into understandable messages.

Example:

Setting up your Keres server…

✓ Server created
✓ Keres installed
✓ Browser runtimes installed
● Connecting Keres

---

16. Workload Placement

Tasks should not directly select infrastructure details.

A task should express requirements.

Example:

Task Requirements

Browser: Chromium
Memory: Medium
Network: Profile proxy
Persistence: Required
Availability: Continuous

A scheduler or placement layer determines the appropriate execution node.

Task
 ↓
Requirements
 ↓
Placement
 ↓
Execution Node
 ↓
Agent Runtime

---

17. Node Selection

Placement can consider:

- Node availability
- CPU capacity
- Memory capacity
- Browser engine availability
- Profile location
- Network configuration
- Task priority
- User preferences
- Organization policies
- Geographic requirements
- Resource limits

The first implementation should remain simple.

Do not introduce sophisticated distributed scheduling until real workloads require it.

---

18. Profile Execution

A profile should be executable on a remote node without changing its logical identity.

Profile
│
├── Identity
├── Browser Configuration
├── Network Configuration
├── Storage
└── Permissions

Machine-specific runtime state remains separate.

Portable Profile
       +
Node Runtime State
       =
Remote Execution

---

19. Profile Data Synchronization

Profile synchronization must distinguish between:

Portable Data

- Profile configuration
- Identity configuration
- Cookies where explicitly supported
- Local storage where technically safe
- Preferences
- User metadata
- Agent associations

Machine-Specific Data

- Browser binaries
- Process IDs
- Runtime sockets
- Temporary files
- OS-specific paths
- Machine-specific caches

Machine-specific state must never be blindly synchronized.

---

20. Desktop → Cloud

The intended experience is:

Desktop Keres
      │
      ▼
Select Profile
      │
      ▼
"Move to Cloud"
      │
      ▼
Choose Server
      │
      ▼
Sync Profile
      │
      ▼
Start Remote Runtime

The user should not need to manually export files.

---

21. Cloud → Desktop

The reverse should also be supported where safe.

Cloud Profile
      │
      ▼
"Move to Desktop"
      │
      ▼
Validate Compatibility
      │
      ▼
Transfer Portable Data
      │
      ▼
Restore Profile

---

22. Sync Model

Keres should avoid treating the browser profile directory as a generic synchronized filesystem.

Instead, use structured synchronization.

Profile
│
├── Metadata
├── Identity
├── Preferences
├── Cookies
├── Storage
├── Credentials
└── Runtime State

Each category has its own synchronization policy.

Example:

Preferences      → Sync
Identity         → Sync
Cookies          → Optional
Credentials      → Secure transfer only
Runtime State    → Never
Cache            → Never

---

23. Conflict Handling

Profile synchronization must never silently overwrite meaningful state.

Possible conflict:

Desktop Profile
    Version 14

Cloud Profile
    Version 16

Keres should detect the conflict.

Possible choices:

Cloud is newer

○ Use Cloud version
○ Use Desktop version
○ Review changes

The default should favor data preservation.

---

24. Cloud Storage

Cloud execution requires persistent storage for:

- Profiles
- Agent state
- Task state
- Scheduler state
- Outputs
- Logs
- Audit records
- Configuration

Storage should be abstracted.

Keres Storage API
       │
 ┌─────┼──────────┐
 ▼     ▼          ▼
Local  Block     Object
Disk   Storage   Storage

---

25. Storage Durability

The cloud architecture must distinguish:

Ephemeral

- Browser cache
- Temporary downloads
- Temporary runtime files
- Process state

Persistent

- Profile data
- Tasks
- Agents
- Scheduler state
- Audit records
- Configuration

Backup

- Profile backups
- Critical configuration
- Recovery metadata

---

26. Browser Runtime Management

Cloud browser runtimes use the same runtime architecture as desktop.

Cloud Server
     │
Keres Runtime Manager
     │
 ┌───┴────┐
 ▼        ▼
Chromium Gecko

The cloud layer must not implement its own browser lifecycle manager.

---

27. Agent Execution

Cloud agents use the same execution pipeline.

Task
 ↓
Agent Runtime
 ↓
Permission Engine
 ↓
Automation API
 ↓
Session
 ↓
Profile
 ↓
Browser Runtime

This means a task should not care whether it runs on:

- Desktop
- CLI
- Local server
- Cloud server

---

28. Scheduler

The scheduler should execute tasks against available nodes.

Scheduler
    ↓
Task
    ↓
Placement
    ↓
Cloud Node
    ↓
Agent Runtime

A scheduled task must survive temporary node failures where possible.

---

29. Node Failure

If a node becomes unavailable:

Task
 ↓
Node Failure
 ↓
Detect
 ↓
Mark Execution Interrupted
 ↓
Evaluate Retry Policy
 ├── Retry
 ├── Pause
 └── Fail

Keres must not automatically duplicate an action that may already have completed.

Task execution must therefore support idempotency and execution checkpoints where appropriate.

---

30. Deployment Failure

Cloud deployment is a multi-step operation.

Create Server
      ↓
Bootstrap
      ↓
Install Keres
      ↓
Install Engines
      ↓
Configure
      ↓
Register

Failures must identify the actual step.

Example:

«Couldn't finish setting up your server.»

«Server created successfully, but Keres installation failed.»

The UI should provide:

[Retry Setup]
[View Details]

rather than exposing raw infrastructure errors by default.

---

31. Provider Failure

Provider failures are external dependencies.

Examples:

- Provider API unavailable
- Server creation rejected
- Region unavailable
- Hardware unavailable
- Authentication expired
- Provider quota reached

Keres should translate these into actionable states.

Provider temporarily unavailable.

Try again later or choose another provider.

---

32. Infrastructure Billing Boundary

Keres must not become responsible for infrastructure billing.

The provider owns:

Server
Billing
Payment
Infrastructure Contract
Provider Account

Keres owns:

Keres Software
Deployment
Runtime
Profiles
Agents
Tasks
Execution

Therefore:

User
 │
 ├──────────────► Cloud Provider
 │                 Billing
 │
 └──────────────► Keres
                   Software

---

33. Provider Account Linking

Users may need to authenticate with their selected provider.

Keres should make this a one-time linking experience.

Add Cloud Server
      ↓
Choose Provider
      ↓
Connect Provider Account
      ↓
Authorize Keres
      ↓
Choose Server
      ↓
Deploy

After successful linking, Keres stores only the credentials or tokens necessary to perform supported operations.

---

34. Credential Storage

Provider credentials must be stored securely.

Possible mechanisms:

- OS credential stores
- encrypted local secrets
- server-side secret stores
- hardware-backed protection where available

Credentials must never be stored in:

- plaintext configuration files
- browser local storage
- logs
- task outputs
- agent memory

---

35. Tenant Isolation

Cloud deployments supporting multiple organizations must isolate:

- Users
- Organizations
- Profiles
- Agents
- Tasks
- Secrets
- Outputs
- Logs
- Runtime sessions

Logical isolation must exist even when multiple workloads share a physical node.

---

36. Execution Isolation

At minimum:

Organization
   ↓
Workspace
   ↓
Profile
   ↓
Session
   ↓
Browser Runtime

Higher-security environments may use:

Organization
   ↓
Dedicated Node
   ↓
Dedicated Runtime

The architecture should support both models.

---

37. Resource Limits

Each node should enforce resource limits.

Examples:

Maximum Browser Processes
Maximum Profiles
Maximum Sessions
Maximum Agents
Maximum Tasks
Maximum Memory
Maximum CPU
Maximum Disk

The limits should be configurable through policies rather than hard-coded throughout the application.

---

38. Health Monitoring

Each node should expose health information.

Node Health
│
├── Keres Server
├── Runtime Manager
├── Chromium
├── Gecko
├── Storage
├── Scheduler
├── Agent Workers
├── Network
└── Resources

Health states:

Healthy
Degraded
Unavailable

---

39. Heartbeats

Cloud nodes should periodically report:

Node ID
Version
Capabilities
CPU
Memory
Disk
Active Sessions
Active Agents
Active Tasks
Health

Heartbeats should not contain unnecessary user data.

---

40. Remote Commands

Remote control should operate through authenticated Keres APIs.

Supported operations may include:

- Start node
- Stop workloads
- Restart Keres
- Update Keres
- Drain node
- View health
- View diagnostics
- Rotate credentials
- Backup
- Restore

Raw shell access is not part of the normal control model.

---

41. Updates

Cloud nodes must support controlled updates.

Current
  ↓
Check Update
  ↓
Download
  ↓
Verify
  ↓
Drain
  ↓
Update
  ↓
Health Check
  ↓
Resume

If health checks fail:

Rollback

---

42. Version Compatibility

A desktop client and cloud node may run different versions.

Keres must therefore expose protocol compatibility.

Desktop
Version 1.x
     │
     ▼
Keres Protocol
     │
     ▼
Cloud Node
Version 1.x

The protocol should be versioned independently from application versions.

---

43. Cloud API

The cloud node should expose APIs for:

Authentication
Nodes
Profiles
Sessions
Agents
Tasks
Scheduler
Outputs
Connectors
Health
Updates

The API must consume the same internal contracts used by the desktop application.

---

44. Remote API Boundary

External clients should not receive direct access to internal runtime primitives.

Use:

Remote Client
     ↓
Authentication
     ↓
Authorization
     ↓
Keres API
     ↓
Application Service
     ↓
Runtime Contract

Not:

Remote Client
     ↓
Browser Process

---

45. Security Boundary

The cloud architecture must enforce:

Internet
   ↓
TLS
   ↓
Authentication
   ↓
Authorization
   ↓
Keres API
   ↓
Application Services
   ↓
Runtime
   ↓
Browser

No external client should directly connect to browser debugging ports.

---

46. Browser Debugging Ports

CDP and BiDi endpoints are internal runtime interfaces.

They must not be exposed publicly.

If remote automation requires them, Keres should proxy the necessary capabilities through authenticated Keres APIs.

---

47. Network Architecture

A cloud node may contain:

Internet
   │
Firewall
   │
Keres Server
   │
Runtime Network
   │
Browser Sessions

Profile-level proxy configuration remains controlled by the Keres Network Architecture.

The cloud infrastructure network must not replace profile network configuration.

---

48. Secrets and Agent Access

Agents must never automatically receive cloud infrastructure credentials.

An agent may request:

Browser credential
Connector credential
Task-specific secret

through the permission system.

Infrastructure credentials remain outside normal agent capability scope.

---

49. Backup

Cloud deployments should support backups for:

- Profiles
- Agent definitions
- Tasks
- Schedules
- Configuration
- Audit data

Browser caches and temporary runtime state should not normally be backed up.

---

50. Disaster Recovery

A node should be recoverable without reconstructing the entire environment manually.

Backup
  ↓
Provision Node
  ↓
Bootstrap Keres
  ↓
Restore Data
  ↓
Validate
  ↓
Start Workloads

Recovery must preserve portable profile and task state.

---

51. Observability

Cloud execution must integrate with the Keres monitoring architecture.

Metrics:

- CPU
- Memory
- Disk
- Browser count
- Session count
- Agent count
- Task throughput
- Task failures
- Runtime crashes
- Connector failures
- Scheduler delays

Logs should be structured and correlated using:

organization_id
node_id
profile_id
session_id
agent_id
task_id
execution_id

Sensitive values must never be logged.

---

52. Execution ID

Every execution should receive a unique execution identifier.

Task
  ↓
Execution ID
  ↓
Agent Runtime
  ↓
Session
  ↓
Browser

This allows the entire lifecycle to be traced without exposing internal infrastructure details to users.

---

53. User Experience

The cloud interface should remain choice-driven.

Primary flow:

Cloud
│
├── Add Server
├── Servers
├── Workloads
└── Activity

Adding a server:

Where do you want to run Keres?

○ Provider A
○ Provider B
○ Provider C

Then:

Choose workload size

○ Light
○ Standard
○ Heavy
○ Custom

Then:

Choose region

○ Recommended
○ Choose manually

Then:

[ Deploy Keres ]

---

54. Server Dashboard

A server should look like a Keres resource, not a Linux machine.

Example:

My Keres Server

● Online

Standard
8 GB RAM
4 vCPU

12 Profiles
3 Agents
8 Active Tasks

CPU    31%
Memory 48%
Disk   22%

[ Manage ]
[ Update ]
[ Backup ]

Advanced details remain available through a secondary view.

---

55. Deployment Progress

Deployment should communicate progress clearly.

Setting up your Keres server

✓ Connecting to provider
✓ Creating server
✓ Installing Keres
✓ Installing browser runtimes
✓ Configuring security
✓ Connecting to Keres
● Final health check

The user should never be forced to interpret shell output.

---

56. Advanced Mode

Technical users may access:

Server IP
Provider instance ID
OS
Runtime versions
Ports
Health endpoints
Logs
Diagnostics
Deployment details

These are secondary controls.

They must not dominate the default experience.

---

57. Provider Adapter Failure Isolation

A provider adapter must not be allowed to destabilize the Keres runtime.

Provider Adapter
     │
     ├── Provider API Failure
     │
     └── Keres Runtime remains operational

Provider operations should be isolated behind service boundaries.

---

58. Cloud Provider Expansion

Adding a provider should require implementing a provider adapter rather than modifying:

- Profile system
- Agent runtime
- Task system
- Scheduler
- Automation API
- Browser engines

Architecture:

CloudProvider
    │
    ├── ProviderAdapterA
    ├── ProviderAdapterB
    ├── ProviderAdapterC
    └── ProviderAdapterD

---

59. Initial Implementation Strategy

Do not build every provider simultaneously.

Implement the cloud abstraction first.

Then integrate a small number of providers that support the required automated provisioning and authentication workflow.

Each provider must pass:

Authentication
Provisioning
Bootstrap
Registration
Health
Restart
Update
Deletion
Recovery

before being exposed as production-supported.

---

60. What Keres Should Not Build

Keres should not initially build:

- A proprietary hypervisor
- A proprietary cloud
- A general-purpose infrastructure orchestrator
- Kubernetes management
- Complex autoscaling
- Multi-region distributed scheduling
- Provider billing
- Provider payment processing
- A general cloud marketplace
- Full infrastructure-as-code tooling
- A custom Linux distribution

These introduce unnecessary infrastructure complexity.

---

61. Architectural Boundary

The final boundary should be:

                    KERES
┌─────────────────────────────────────────┐
│ Profiles                                │
│ Agents                                  │
│ Tasks                                   │
│ Scheduler                               │
│ Automation                              │
│ Runtime                                 │
│ Browser Engines                          │
│ Permissions                             │
│ Outputs                                 │
│ Monitoring                              │
└────────────────────┬────────────────────┘
                     │
              Cloud Provider API
                     │
┌────────────────────▼────────────────────┐
│            CLOUD PROVIDER               │
│                                         │
│ Servers                                 │
│ Networking                              │
│ Storage                                 │
│ Infrastructure                          │
│ Billing                                 │
│ Physical Hardware                       │
└─────────────────────────────────────────┘

---

62. Final Architecture

The complete cloud execution architecture is:

                         Keres
                           │
                  ┌────────┴────────┐
                  │                 │
              Desktop              PWA
                  │                 │
                  └────────┬────────┘
                           │
                     Keres APIs
                           │
                     Cloud Control
                           │
                  ┌────────┴────────┐
                  │                 │
             Provider API      Existing Node
                  │                 │
                  ▼                 ▼
            Cloud Server       Keres Server
                                    │
                             Keres Runtime
                                    │
                     ┌──────────────┼──────────────┐
                     │              │              │
                  Profiles        Agents         Tasks
                     │              │              │
                     └──────────────┼──────────────┘
                                    │
                                  Session
                                    │
                            Automation API
                                    │
                           Engine Adapter
                              ┌─────┴─────┐
                              ▼           ▼
                          Chromium      Gecko

---

63. Core Cloud Rules

Rule 1 — Cloud Is an Execution Environment

Cloud infrastructure should execute Keres workloads, not redefine Keres architecture.

Rule 2 — Providers Own Infrastructure

Keres does not manage provider billing or become the infrastructure provider.

Rule 3 — No SSH by Default

Normal users should deploy and manage Keres without SSH.

Rule 4 — Provider Adapters

Provider-specific APIs remain behind adapters.

Rule 5 — Same Runtime

Desktop, CLI, server, and cloud use the same runtime contracts.

Rule 6 — Profiles Remain Portable

Portable profile data is separated from machine-specific runtime state.

Rule 7 — Tasks Remain Portable

Tasks describe work rather than infrastructure.

Rule 8 — Credentials Are Isolated

Provider credentials never become ordinary agent capabilities.

Rule 9 — Failures Are Explicit

Deployment, provider, runtime, and workload failures must have distinct states.

Rule 10 — Infrastructure Complexity Is Hidden

The normal user experience exposes choices, not infrastructure internals.

Rule 11 — Advanced Controls Remain Available

Technical users can inspect infrastructure details without forcing those details onto ordinary users.

Rule 12 — No Premature Distributed Complexity

Keres should start with reliable single-node cloud execution and introduce advanced distributed scheduling only when real workloads justify it.

---

64. Final Product Principle

The user should experience:

«Choose where Keres should run.»

Not:

«Configure a Linux server and deploy a browser automation stack.»

The architecture underneath may be complex.

The Keres experience should not be.

The fundamental cloud promise is:

«Keres turns remote infrastructure into a simple execution choice while leaving infrastructure ownership, billing, and provider responsibility with the infrastructure provider.»
---

## 65. Addendum - Managed Wake-on-Schedule Execution (ADR-060)

This section narrows §2.2 for the managed execution product. It does not
authorize general infrastructure resale.

### 65.1 Two models, one runtime

```text
Keres Desktop / CLI
        |
Keres Cloud Control Plane
        |
  +-----+------------------+
  |                        |
ManagedProvider       EnrolledNodeProvider
(Keres-operated)      (user-operated)
  |                        |
FlyProvider (first)   Bring-your-own server
  |                        |
  +-----------+------------+
              |
       keres-runner
       (same binary, same job contract)
```

Managed execution is a Keres product feature. The user does not create or see a
provider account. Bring-your-own-server preserves the original ownership model
for users who prefer it.

### 65.2 Sleeping execution

```text
Schedule due at T
      |
wake_at = T - 60s
      |
Central cron starts the machine
      |
Runner boots (pre-baked image), decrypts bundle
      |
Xvfb + Chromium/Camoufox + task
      |
Runner exits(0)
      |
Provider stops billing
```

A stopped machine never wakes itself. The central scheduler is the only wake
authority.

### 65.3 Cost and abuse boundary

- Exit-on-complete is mandatory; idle machines are a defect.
- Per-task watchdog (default 15 minutes) and per-day wake cap are mandatory.
- Monthly cloud minutes are tracked in the control plane, not inferred from
  provider invoices.
- A global kill switch can stop all managed machines.
- Keres may include a fair-use allowance in Pro or sell a Cloud Add-On; it must
  not sell arbitrary VM hosting.

### 65.4 Data boundary

The control plane stores identifiers, job metadata, usage, and encrypted
bundle references only. Profile bundles are encrypted client-side and stored in
object storage. Key handling is defined in ADR-061.

### 65.5 Interaction with the original rules

| Rule | Managed mode | BYO mode |
|---|---|---|
| Provider billing | Keres to provider | User to provider |
| Provider account | Keres-operated | User-owned |
| Runtime contracts | Unchanged | Unchanged |
| Profiles | Encrypted, isolated | Encrypted, isolated |
| No SSH workflow | Yes | Yes (container + token) |
| No general infrastructure resale | Enforced | N/A |

All other cloud rules in this document remain in force.
