Keres — Cloud Bootstrap Architecture

Version: 1.0
Status: Architecture
Date: August 2026

---

1. Purpose

"CLOUD_BOOTSTRAP.md" defines how Keres converts a user's selected cloud server configuration into a fully initialized Keres execution environment.

The primary objective is:

«A user should be able to select a provider, choose hardware, connect their provider account once, click "Push to Cloud", and let Keres handle the technical deployment automatically.»

The user should not need to:

- SSH into the server
- copy commands
- install Docker
- install Keres manually
- configure system services
- configure browser runtimes manually
- configure agents manually
- manage deployment scripts
- understand Linux administration

Keres performs these operations through the provider's supported API and the Keres bootstrap system.

---

2. Core Principle

Cloud bootstrap is a deployment operation, not infrastructure management.

Keres is responsible for:

- preparing the desired Keres environment
- provisioning supported software
- initializing Keres
- transferring required configuration
- validating the installation
- establishing secure connectivity
- reporting deployment state

The cloud provider remains responsible for:

- infrastructure
- server billing
- server lifecycle
- hardware availability
- provider account
- provider-side payment
- provider-side invoices
- provider-side infrastructure policies

Keres must not become a cloud billing intermediary.

---

3. User Experience

The intended workflow is:

User
  ↓
Cloud
  ↓
Choose Provider
  ↓
Choose Hardware
  ↓
Connect Provider Account
  ↓
Review
  ↓
Push to Cloud
  ↓
Keres Bootstrap
  ↓
Server Ready

The user should see a small number of decisions.

Example:

Deploy Keres

Provider
[ Contabo ▼ ]

Server
[ 8 GB RAM ]
[ 4 vCPU ]
[ 100 GB SSD ]

Region
[ Frankfurt ▼ ]

Keres
[ ✓ Browser Runtime ]
[ ✓ Agent Runtime ]
[ ✓ Scheduler ]

             [ Push to Cloud ]

Advanced infrastructure details remain hidden unless explicitly requested.

---

4. Bootstrap Responsibilities

The bootstrap system is responsible for transforming:

Desired State
      ↓
Provider Infrastructure
      ↓
Keres Bootstrap
      ↓
Running Keres Instance

It must establish:

1. Operating-system compatibility
2. Required system packages
3. Keres runtime
4. Browser runtimes
5. Keres configuration
6. Persistent storage
7. Secure credentials
8. Runtime services
9. Health monitoring
10. Remote connectivity

---

5. Bootstrap Architecture

                    Keres Desktop
                         │
                         │ Push to Cloud
                         ▼
                 Desired State
                         │
                         ▼
                Provider Adapter
                         │
                         ▼
                 Provider API
                         │
                         ▼
                  Cloud Server
                         │
                         ▼
                  Bootstrap Agent
                         │
              ┌──────────┼──────────┐
              ▼          ▼          ▼
           Runtime     Storage    Security
              │          │          │
              └──────────┼──────────┘
                         ▼
                   Keres Server
                         │
                         ▼
                  Health Endpoint
                         │
                         ▼
                 Keres Control Plane

---

6. Bootstrap Phases

Bootstrap must be explicitly phased.

1. Preparing
      ↓
2. Provisioning
      ↓
3. Connecting
      ↓
4. Installing
      ↓
5. Configuring
      ↓
6. Starting
      ↓
7. Verifying
      ↓
8. Ready

Each phase must produce machine-readable state.

---

7. Phase 1 — Preparing

Before creating infrastructure, Keres validates the requested deployment.

Checks

- Provider selected
- Provider connection available
- Provider capability supported
- Region supported
- Hardware configuration valid
- Required Keres version available
- Required engine versions available
- Required storage available
- Deployment policy valid

Example:

Preparing deployment...

✓ Provider connected
✓ Region available
✓ Hardware supported
✓ Keres version available
✓ Browser runtime available

If validation fails, deployment should not begin.

---

8. Phase 2 — Provisioning

The provider adapter requests infrastructure from the provider.

Keres
  ↓
Provider Adapter
  ↓
Provider API
  ↓
Create Server

The provider returns:

- server ID
- public/private addresses
- region
- operating system
- provisioning state
- provider metadata

Keres stores the provider resource identifier.

Example:

provider:
    id: contabo
    resource_id: srv_12345

region:
    eu-central

status:
    provisioning

Keres does not own the provider resource.

---

9. Provider Billing Boundary

Keres must never assume that infrastructure provisioning succeeded financially.

The provider remains authoritative for billing.

Possible provider states:

requested
provisioning
active
payment_pending
payment_failed
suspended
terminated

If a provider reports payment failure:

Provider
   ↓
Payment Failed
   ↓
Provisioning Stops
   ↓
Keres Reports:
"Your provider could not complete payment."

Keres should not attempt to charge the user for infrastructure.

Keres should direct the user to the provider's account/billing interface where appropriate.

---

10. Phase 3 — Connecting

Once the provider reports that the server is available, Keres establishes the bootstrap connection.

Preferred connection mechanisms:

1. Provider-managed initialization
2. Cloud-init
3. Provider startup scripts
4. Provider-native remote execution API
5. Temporary bootstrap credentials

SSH should not be required from the user.

If SSH is used internally by a provider integration, it must remain an implementation detail of the provider adapter and never become a user workflow.

---

11. No Manual SSH

The following workflow is explicitly prohibited:

Create server
   ↓
"SSH into your server"
   ↓
Copy command
   ↓
Paste command
   ↓
Install Keres

The desired workflow is:

Create server
   ↓
Keres automatically bootstraps
   ↓
Ready

---

12. Phase 4 — Installing

The bootstrap process installs the Keres server runtime.

Components may include:

Keres Server
├── Runtime Manager
├── Agent Runtime
├── Scheduler
├── Automation API
├── MCP
├── Storage
├── Authentication
├── Health Service
└── Update Service

Browser engines are installed according to the deployment's desired state.

Example:

Browser Engines
├── Chromium
└── Gecko

Only required components should be installed.

---

13. Installation Source

Keres should use signed and versioned release artifacts.

Preferred:

Keres Release
     ↓
Verified Artifact
     ↓
Bootstrap
     ↓
Install

The bootstrapper must verify:

- artifact integrity
- expected version
- release signature where available
- compatible platform
- compatible architecture

Never install arbitrary executable content supplied by a user or provider.

---

14. Phase 5 — Configuration

After installation, Keres applies the deployment's desired state.

Example:

runtime:
  version: "1.x"

engines:
  chromium: enabled
  gecko: enabled

agents:
  enabled: true

scheduler:
  enabled: true

storage:
  persistent: true

security:
  remote_control: enabled

The exact configuration format is an implementation detail.

The important architectural rule is:

«Bootstrap consumes desired state; it does not invent configuration.»

---

15. Desired State

The bootstrap process should receive a versioned desired-state document.

Example:

Desired State
│
├── Keres version
├── Server requirements
├── Engine requirements
├── Storage requirements
├── Agent configuration
├── Scheduler configuration
├── Security policy
└── Connectivity configuration

This allows bootstrap to remain deterministic.

---

16. Phase 6 — Starting

After configuration:

Install
  ↓
Configure
  ↓
Start Services
  ↓
Wait for Health

Keres should start services using the operating system's service manager or an equivalent reliable process supervisor.

The bootstrap process must not depend on a terminal remaining open.

---

17. Phase 7 — Verification

Bootstrap is not complete merely because installation commands succeeded.

Keres must perform functional verification.

Minimum checks

✓ Keres process running
✓ API reachable
✓ Authentication working
✓ Runtime manager healthy
✓ Storage available
✓ Browser runtime available
✓ Required engines available
✓ Agent runtime healthy
✓ Scheduler healthy
✓ Persistent storage mounted

Browser verification should include launching a minimal test runtime where appropriate.

---

18. Health Verification

The server should expose a protected health mechanism.

Example:

GET /health

Possible states:

starting
healthy
degraded
unhealthy

Detailed health information should remain authenticated.

---

19. Bootstrap Completion

Only after verification succeeds should Keres mark the deployment:

READY

The complete state transition is:

CREATED
   ↓
PROVISIONING
   ↓
BOOTSTRAPPING
   ↓
INSTALLING
   ↓
CONFIGURING
   ↓
STARTING
   ↓
VERIFYING
   ↓
READY

---

20. Bootstrap Failure

Every phase must be recoverable where possible.

Example:

Installing
    ↓
Failure
    ↓
Retry
    ↓
Installing

If recovery is impossible:

Bootstrap Failed
       ↓
Collect Diagnostics
       ↓
Preserve Provider Resource
       ↓
Show Recovery Options

Keres should not automatically destroy infrastructure unless the user explicitly selected an automatic cleanup policy.

---

21. Failure Categories

Bootstrap failures should be classified.

Provider Failure

Provider unavailable
Region unavailable
Quota exceeded
Payment failure
Provisioning failure

Connectivity Failure

Server unreachable
DNS failure
Firewall issue
Provider networking failure

Installation Failure

Unsupported OS
Unsupported architecture
Package installation failure
Artifact verification failure

Configuration Failure

Invalid desired state
Missing secret
Incompatible version
Invalid runtime configuration

Runtime Failure

Keres failed to start
Browser runtime failed
Storage unavailable
Health check failed

---

22. Retry Policy

Bootstrap operations must be idempotent.

Retrying:

Push to Cloud

must not blindly create another server.

Keres should first determine:

Does deployment already exist?
        │
    ┌───┴───┐
   Yes      No
    │        │
 Reconcile  Create

This is one of the primary reasons for the Desired State architecture.

---

23. Idempotency

Every deployment should have a stable Keres deployment ID.

Example:

deployment_id:
dep_01J...

Provider resources are associated with that deployment.

Keres Deployment
       │
       └── Provider Resource

Repeated bootstrap operations reconcile the existing deployment instead of creating duplicate infrastructure.

---

24. Deployment Manifest

Keres should maintain a deployment manifest.

Example:

deployment:
  id: dep_123

provider:
  id: contabo
  resource_id: srv_456

runtime:
  version: 1.x

region:
  id: eu-central

hardware:
  cpu: 4
  memory: 8GB
  storage: 100GB

state:
  desired: ready
  actual: ready

The manifest should not contain plaintext secrets.

---

25. Credential Boundary

Provider credentials must remain separate from Keres runtime credentials.

Provider Credential
        │
        ▼
Provider Adapter
        │
        X
        │
Keres Runtime

The Keres server does not need the user's provider API credentials.

Provider credentials are used by Keres only to perform authorized infrastructure operations.

---

26. Keres Runtime Credentials

After provisioning, the server receives its own Keres credentials.

Examples:

instance identity
server authentication key
control-plane credential
device credential

These credentials are distinct from:

provider API token
provider password
provider billing credentials

---

27. Secret Handling

Secrets must:

- never appear in logs
- never appear in deployment history
- never be stored in plaintext configuration
- never be sent to the browser unnecessarily
- be encrypted at rest where persisted
- be rotated where supported
- have explicit ownership
- have defined expiration where appropriate

---

28. Bootstrap Token

A short-lived bootstrap credential may be generated for initial enrollment.

Flow:

Keres Desktop
      ↓
Generate Enrollment Token
      ↓
Bootstrap Server
      ↓
Authenticate
      ↓
Exchange for Instance Identity
      ↓
Invalidate Bootstrap Token

The bootstrap token should be:

- short-lived
- single-use where practical
- scoped to one deployment
- encrypted in transit
- invalidated after enrollment

---

29. Secure Enrollment

After successful bootstrap:

Server
   ↓
Enrollment
   ↓
Keres Identity
   ↓
Authenticated Connection

The long-term connection should no longer depend on the temporary bootstrap credential.

---

30. Push to Cloud

The primary user-facing action is:

«Push to Cloud»

This action should orchestrate the entire process.

Push to Cloud
      ↓
Validate
      ↓
Provision
      ↓
Bootstrap
      ↓
Install
      ↓
Configure
      ↓
Enroll
      ↓
Verify
      ↓
Ready

The user should not have to manually advance through these steps.

---

31. Progress UI

The UI should communicate progress without exposing implementation details.

Good:

Deploying Keres

✓ Server created
✓ Connecting
✓ Installing Keres
● Configuring
○ Starting
○ Verifying

Estimated remaining: ~2 minutes

Avoid:

Running apt-get...
Installing systemd unit...
Writing /etc/...
Configuring iptables...

Technical logs can exist behind:

View details

---

32. Deployment States

The UI should expose a simple state model.

Draft
Connecting
Provisioning
Bootstrapping
Installing
Configuring
Verifying
Ready
Degraded
Failed
Disconnected

Internal systems may maintain more detailed states.

The UI should not expose unnecessary internal states.

---

33. Reconnect

If the desktop application closes during bootstrap:

Desktop closes
      ↓
Server continues
      ↓
Desktop reopens
      ↓
Deployment status retrieved
      ↓
Continue monitoring

Deployment must not depend on the desktop process remaining alive.

---

34. Network Interruption

If the user's network disappears:

Desktop
   X
   │
Server continues
   │
   ▼
Bootstrap

When connectivity returns, Keres reconciles state.

Desired State
      ↓
Actual State
      ↓
Reconcile

---

35. Partial Bootstrap

Example:

Server created
✓
Keres installed
✓
Engines installed
✓
Configuration
✗

The system must remember progress.

It should continue from the failed phase rather than starting from zero.

---

36. Provider Adapter Boundary

Bootstrap must not contain provider-specific logic.

Bad:

Bootstrap
 ├── Contabo logic
 ├── AWS logic
 ├── DigitalOcean logic
 └── Hetzner logic

Correct:

Bootstrap Engine
       │
Provider Interface
       │
 ├── Contabo Adapter
 ├── AWS Adapter
 ├── DigitalOcean Adapter
 └── Hetzner Adapter

The bootstrap engine consumes standardized provider capabilities.

---

37. Provider Capability Requirements

A provider should only be offered for automatic bootstrap if it supports the capabilities required by Keres.

Minimum desirable capabilities include:

- Programmatic server creation
- Programmatic server deletion
- Region selection
- Hardware selection
- Startup/cloud-init mechanism
- Server status API
- Network information API
- Persistent storage
- Secure API authentication

Additional capabilities improve reliability.

---

38. Provider Payment Failure

Payment failures belong to the provider.

Example:

User selects server
       ↓
Push to Cloud
       ↓
Provider rejects payment
       ↓
Keres receives provider error
       ↓
Deployment = Payment Required

Keres should display:

«Your cloud provider could not complete the server payment.»

Then:

[ Open Provider Billing ]
[ Try Again ]
[ Change Provider ]

Keres should not create a replacement server automatically.

---

39. Provider Suspension

If an existing server becomes suspended:

Provider
   ↓
Suspended
   ↓
Keres
   ↓
Deployment = Provider Action Required

The user should be told that the provider requires action.

Keres should not attempt to bypass provider controls.

---

40. Server Replacement

If a provider server is permanently lost:

Existing Deployment
       ↓
Provider Resource Lost
       ↓
User Chooses
       ├── Recreate
       ├── Restore Backup
       └── Change Provider

Keres should preserve deployment metadata independently from the provider resource.

---

41. Desired State Reconciliation

Bootstrap is one part of a broader reconciliation system.

Desired State
      │
      ▼
Deployment Controller
      │
      ▼
Actual State

If:

Desired = Ready
Actual = Degraded

Keres can determine whether a supported recovery action exists.

Bootstrap therefore establishes the initial state, while reconciliation maintains it.

---

42. Versioning

Bootstrap manifests must be versioned.

Example:

bootstrap_schema: v1
desired_state_schema: v1
deployment_manifest: v1

This prevents future Keres versions from interpreting old deployment data incorrectly.

---

43. Compatibility

Before bootstrap:

Keres Desktop Version
        ↓
Server Version
        ↓
Runtime Version
        ↓
Engine Version

Keres should verify compatibility.

If incompatible:

«This server requires a newer Keres runtime.»

Do not perform an unsafe deployment.

---

44. Bootstrap vs Update

Bootstrap is for:

New Environment

Update is for:

Existing Environment

They may share infrastructure but should remain conceptually separate.

Bootstrap
   └── Create + Initialize

Update
   └── Upgrade + Migrate + Verify

---

45. Bootstrap vs Deployment

Bootstrap should be considered a specialized deployment phase.

Deployment System
      │
      ├── Provision
      ├── Bootstrap
      ├── Configure
      ├── Verify
      └── Maintain

This separation allows future deployment mechanisms without rewriting the bootstrap engine.

---

46. Local Bootstrap

The same bootstrap architecture should eventually support:

Local Server
Dedicated Server
Cloud VM
Container
Managed Cloud

The environment changes.

The Keres runtime contract does not.

---

47. Desktop → Cloud Model

The intended architecture is:

                  Keres Desktop
                       │
                Desired State
                       │
                       ▼
               Deployment Manager
                       │
                 Provider Adapter
                       │
                       ▼
                 Cloud Provider
                       │
                       ▼
                  Cloud Server
                       │
                 Bootstrap Agent
                       │
                       ▼
                  Keres Server
                       │
                       ▼
                 Keres Runtime

The desktop is the control surface.

The cloud server is the execution environment.

The provider remains the infrastructure owner.

---

48. Cloud-to-Desktop Synchronization

Bootstrap establishes the initial environment.

After that, synchronization should use the broader cloud-sync architecture.

Desktop
   │
   ├── Desired State
   │
   └── User Changes
           │
           ▼
      Sync Protocol
           │
           ▼
        Cloud

Bootstrap should not become the permanent synchronization mechanism.

---

49. What Bootstrap Must Not Do

The bootstrap system must not:

- manage provider billing
- store provider passwords unnecessarily
- become a generic cloud management platform
- expose SSH as a user workflow
- require manual Linux commands
- silently change providers
- silently change server specifications
- silently replace a failed server
- silently change browser engines
- bypass provider policies
- modify user infrastructure outside the requested deployment
- install arbitrary third-party software

---

50. User-Owned Infrastructure

The user remains the infrastructure owner.

User
 │
 ├── Provider Account
 │       └── Server
 │
 └── Keres
         └── Runtime

Keres is the deployment and orchestration layer.

It does not become the infrastructure merchant.

---

51. Enterprise Considerations

Enterprise deployments may add:

- approved provider policies
- approved regions
- approved server sizes
- deployment policies
- security policies
- image policies
- version policies
- audit events
- deployment approval
- restricted credentials
- organization-owned provider accounts

These should be implemented above the bootstrap engine.

---

52. Audit Events

Bootstrap must generate structured audit events.

Examples:

deployment.created
deployment.provisioning_started
deployment.provisioning_completed
deployment.bootstrap_started
deployment.installation_completed
deployment.configuration_completed
deployment.verification_started
deployment.ready
deployment.failed
deployment.payment_required
deployment.disconnected

Audit records must not contain secrets.

---

53. Observability

Bootstrap should expose structured diagnostics.

Example:

Deployment: dep_123
Provider: Contabo
Phase: Installing
Progress: 72%
Started: 10:42
Duration: 01:31

Technical logs remain available to advanced users and support tooling.

---

54. Recovery Model

Recovery should follow:

Detect
  ↓
Classify
  ↓
Retry if safe
  ↓
Reconcile
  ↓
Recover if possible
  ↓
Ask user if necessary

Keres should prefer automatic recovery for transient failures and human intervention for ownership, billing, or destructive decisions.

---

55. Destructive Actions

Actions such as:

Delete server
Destroy deployment
Replace server
Delete persistent storage

must require explicit confirmation unless the user has configured an explicit automation policy.

Never infer consent from a bootstrap failure.

---

56. Final Architecture

                 USER
                  │
                  ▼
            Keres Desktop
                  │
           "Push to Cloud"
                  │
                  ▼
          Deployment Manager
                  │
          ┌───────┴────────┐
          │                │
   Desired State      Credentials
          │                │
          └───────┬────────┘
                  ▼
           Provider Adapter
                  │
                  ▼
           Provider API
                  │
                  ▼
             Cloud VM
                  │
            Bootstrap Agent
                  │
        ┌─────────┼─────────┐
        ▼         ▼         ▼
     Install   Configure  Security
        │         │         │
        └─────────┼─────────┘
                  ▼
             Keres Server
                  │
             Enrollment
                  │
                  ▼
             Keres Runtime
                  │
        ┌─────────┼──────────┐
        ▼         ▼          ▼
     Agents     Tasks     Scheduler
                  │
                  ▼
             Browser Engine

---

57. Core Rules

Rule 1 — No Manual SSH

Cloud deployment must not require users to SSH into servers.

Rule 2 — Provider Owns Billing

Keres does not process or manage infrastructure payments.

Rule 3 — User Owns the Provider Account

Users connect their own supported provider account.

Rule 4 — Bootstrap Is Automated

The user should only select options and initiate deployment.

Rule 5 — Desired State Drives Deployment

Bootstrap installs what the desired state requires.

Rule 6 — Bootstrap Is Idempotent

Retrying a deployment must not create unintended duplicate infrastructure.

Rule 7 — Provider Logic Is Isolated

Provider-specific behavior belongs inside provider adapters.

Rule 8 — Credentials Are Separated

Provider credentials and Keres runtime credentials must never be conflated.

Rule 9 — Verification Is Mandatory

A server is not considered ready until Keres verifies the runtime.

Rule 10 — Failure Must Be Understandable

Users should see actionable explanations rather than infrastructure logs.

Rule 11 — Destructive Actions Require Consent

Bootstrap must never silently destroy user infrastructure.

Rule 12 — Bootstrap Is Not Synchronization

Bootstrap initializes an environment. Cloud synchronization maintains it afterward.

Rule 13 — Infrastructure Complexity Belongs Under the UI

Users should experience:

Choose Provider
Choose Server
Connect
Push
Ready

while Keres handles:

Provisioning
Bootstrap
Installation
Configuration
Enrollment
Verification
Recovery

---

58. Final Principle

«Cloud deployment should feel like installing Keres on another computer, not managing a server.»

The user chooses where Keres should run and how much hardware it should have.

Keres handles the technical path from:

"I want Keres in the cloud"

to:

"Keres is running."

The cloud provider remains responsible for the infrastructure and its billing.

Keres remains responsible for the software environment, runtime orchestration, secure enrollment, and deployment experience.
---

## Stage 31 Addendum - Pre-Baked Image Bootstrap (ADR-060)

Managed machines do not install Keres at boot. CI builds one image containing
`keres-runner`, Xvfb, Chromium, Camoufox, and the remote-login tools. A machine
is created with:

- the shared read-only image
- a dedicated volume mounted at `/data`
- `restart.policy = "no"` so process exit stops the machine
- a short-lived machine token and a job token

Bootstrap phases become:

1. Provider creates machine + volume.
2. Runner starts as PID 1.
3. Environment provides control URL, machine id, machine token, mode.
4. Runner reports ready and claims a job.
5. Runner installs the encrypted bundle on `/data`.
6. Runner executes through the shared Core.

No SSH, no Docker-in-VM, no runtime downloads. Image updates are lazy and
happen before the next wake, never during a job.
