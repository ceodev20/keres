Keres — Deployment Architecture

Version: 1.0
Date: August 2026
Status: Architecture
Scope: Desktop, Local Server, Dedicated Server, Cloud VM, Managed Cloud, and provider-backed deployment

---

1. Purpose

This document defines how Keres is installed, configured, upgraded, and deployed across supported environments.

The primary deployment principle is:

«Keres should remove deployment complexity without becoming an infrastructure provider.»

Keres owns the application runtime and deployment orchestration.

The infrastructure provider owns:

- Infrastructure
- Server billing
- Hardware
- Network
- Provider account
- Provider-side resources
- Provider-specific infrastructure lifecycle

Keres should never become responsible for charging users for third-party infrastructure.

---

2. Core Deployment Principle

Keres should make deployment feel like:

Choose where to run
        ↓
Choose hardware
        ↓
Connect provider
        ↓
Review
        ↓
Deploy
        ↓
Keres handles the technical work

Not:

Create VPS
 ↓
SSH
 ↓
Install Linux
 ↓
Install Docker
 ↓
Configure firewall
 ↓
Install dependencies
 ↓
Configure certificates
 ↓
Configure storage
 ↓
Configure Keres
 ↓
Configure workers
 ↓
Configure browser runtimes
 ↓
Configure updates

The second workflow is a developer deployment workflow.

Keres should abstract it away.

---

3. Deployment Targets

Keres supports multiple execution environments.

Keres Deployment
│
├── Desktop
│
├── Local Server
│
├── Dedicated Server
│
├── Cloud VM
│
├── Managed Cloud
│
└── Enterprise / On-Premise

All targets should ultimately run the same Keres runtime contracts.

---

4. Deployment Architecture

                    Keres
                      │
              Deployment Manager
                      │
          ┌───────────┼───────────┐
          │           │           │
       Desktop      Local      Cloud
                    Server       │
                                 │
                         Provider Adapter
                                 │
                    ┌────────────┼────────────┐
                    │            │            │
                 Provider A   Provider B   Provider C

The Deployment Manager should not contain provider-specific implementation details.

Provider-specific behavior belongs inside provider adapters.

---

5. Provider Abstraction

Keres should define a common provider contract.

ProviderAdapter

Capabilities
 ├── account linking
 ├── region selection
 ├── plan discovery
 ├── hardware discovery
 ├── server creation
 ├── server status
 ├── server deletion
 ├── networking
 ├── credentials
 └── deployment bootstrap

Not every provider must implement every capability.

Keres should inspect provider capabilities before exposing a workflow.

---

6. Provider Capability Model

Providers should advertise capabilities.

Example:

Provider

Account Linking
✓

Hardware Selection
✓

Region Selection
✓

Server Provisioning
✓

Programmatic Credentials
✓

Remote Bootstrap
✓

Server Status
✓

Server Deletion
✓

Provider Billing
✓

Keres Deployment
✓

Keres only displays actions that the provider supports.

This prevents provider-specific configuration from leaking into the main UX.

---

7. Provider Account Ownership

Keres does not own infrastructure accounts.

The user owns their provider account.

User
 │
 ├── Keres Account
 │
 └── Infrastructure Provider Account

The provider remains responsible for:

- Identity verification
- Billing
- Payment methods
- Infrastructure charges
- Account limits
- Abuse policies
- Server lifecycle

Keres is the deployment orchestration layer.

---

8. First Provider Linking

The first provider connection should be intentionally simple.

Example:

Cloud Providers

[ Connect Provider ]

Choose provider

○ Provider A
○ Provider B
○ Provider C
○ Provider D

After selecting a provider:

Connect Provider

Keres will open the provider's secure authorization flow.

[ Continue ]

Where supported, Keres should prefer:

- OAuth
- API tokens
- scoped API credentials
- provider-native authorization

over asking users for:

- SSH passwords
- root passwords
- private keys
- raw server credentials

---

9. Credential Architecture

Keres should not unnecessarily store provider credentials.

Preferred architecture:

User
 ↓
Provider Authorization
 ↓
Scoped Provider Credential
 ↓
Keres Credential Vault
 ↓
Provider Adapter

Credentials must be:

- encrypted at rest
- scoped
- access-controlled
- revocable
- auditable
- excluded from logs

Keres should never display full credentials after initial registration.

---

10. SSH Policy

The normal Keres deployment workflow must not require users to SSH.

The intended experience is:

Select Server
      ↓
Connect
      ↓
Deploy

Not:

Open Terminal
      ↓
ssh user@server
      ↓
Run commands

Where a provider offers a secure remote provisioning mechanism, Keres should use it.

Where a provider does not provide sufficient automation capabilities, that provider should not be presented as a zero-friction deployment provider.

---

11. Deployment Adapter

Each supported provider receives an adapter.

Keres Deployment Manager
          │
          ├── ProviderAdapter
          │
          ├── ProviderAdapter
          │
          └── ProviderAdapter

The adapter translates Keres operations into provider-specific API operations.

Example:

Keres:

create_server({
    region,
    hardware,
    image
})

        ↓

Provider Adapter

        ↓

Provider API

Keres does not need to understand provider-specific APIs elsewhere in the application.

---

12. Deployment Workflow

The preferred cloud workflow is:

1. Choose Provider
        ↓
2. Connect Provider Account
        ↓
3. Select Region
        ↓
4. Select Hardware
        ↓
5. Review Provider Price
        ↓
6. Confirm
        ↓
7. Provider Creates Server
        ↓
8. Keres Detects Server
        ↓
9. Keres Bootstraps Server
        ↓
10. Install Keres Runtime
        ↓
11. Install Browser Runtimes
        ↓
12. Configure Storage
        ↓
13. Configure Security
        ↓
14. Register Instance
        ↓
15. Health Check
        ↓
16. Ready

The user should not have to manually execute any of these technical steps.

---

13. Payment Ownership

Keres does not process infrastructure payments.

The provider handles:

Infrastructure Payment
        ↓
Provider

Keres handles:

Keres Subscription
        ↓
Keres Payment System

These are separate financial domains.

---

14. Infrastructure Payment Failure

Payment failure must be treated as a provider lifecycle event.

Example:

User selects server
        ↓
Provider checkout
        ↓
Payment fails
        ↓
Provider reports failure
        ↓
Keres deployment remains incomplete
        ↓
User receives clear explanation

Keres must not attempt to charge the user's infrastructure payment itself.

The UI should state:

«Your provider payment could not be completed.»

Then:

[ Fix Payment ]
[ Cancel Deployment ]

The user should be returned to the provider's payment flow where appropriate.

---

15. Provisioning Failure

Infrastructure provisioning may fail after payment succeeds.

Examples:

- insufficient capacity
- provider API error
- region unavailable
- quota exceeded
- provider account restriction
- network failure
- timeout

Keres should represent this explicitly.

Deployment

Payment
✓

Server Provisioning
✕

Reason:
Provider could not provision the selected server.

[ Retry ]
[ Choose Another Server ]
[ Cancel ]

Keres must never claim deployment succeeded until health checks pass.

---

16. Deployment State Machine

Deployment must be stateful.

DRAFT
  ↓
PROVIDER_CONNECTING
  ↓
PROVIDER_CONNECTED
  ↓
PLAN_SELECTED
  ↓
PROVISIONING
  ↓
PROVISIONED
  ↓
BOOTSTRAPPING
  ↓
INSTALLING
  ↓
CONFIGURING
  ↓
VERIFYING
  ↓
READY

Failure states:

PAYMENT_REQUIRED
PAYMENT_FAILED
PROVISIONING_FAILED
BOOTSTRAP_FAILED
INSTALLATION_FAILED
CONFIGURATION_FAILED
VERIFICATION_FAILED
CANCELLED

The deployment state must survive application restarts.

---

17. Deployment Idempotency

Deployment operations must be idempotent wherever possible.

If a deployment is interrupted:

Desktop closes
      ↓
User reopens Keres
      ↓
Deployment Manager checks state
      ↓
Detect existing infrastructure
      ↓
Resume

Keres should not blindly create a second server.

Before provisioning a new resource, Keres should determine whether an existing deployment resource already belongs to the deployment operation.

---

18. Bootstrap Architecture

After infrastructure is provisioned:

Provider
   ↓
Server
   ↓
Bootstrap
   ↓
Keres Runtime
   ↓
Browser Engines
   ↓
Agent Runtime
   ↓
Health Service

Bootstrap should be:

- versioned
- deterministic
- idempotent
- authenticated
- verifiable
- recoverable

---

19. Keres Installation

The deployment system should install the appropriate Keres server package.

Deployment
      ↓
Keres Server Package
      ↓
Runtime
      ↓
Browser Runtime
      ↓
Agent Runtime
      ↓
Scheduler
      ↓
Connectors

The deployment package must know its required compatibility versions.

Example:

Keres Server
Version: X.Y

Runtime API:
v1

Profile Format:
v3

Agent Runtime:
v2

---

20. Browser Runtime Installation

The server deployment must provision supported browser runtimes.

Keres Server
      │
      ├── Chromium Runtime
      │
      └── Gecko Runtime

Browser runtime versions must be tracked independently from the Keres application.

Keres must validate compatibility before launching a runtime.

---

21. Secure Registration

After installation, the remote Keres instance must securely register with the user's Keres account.

Cloud Instance
      ↓
Registration Handshake
      ↓
Keres Authentication Service
      ↓
Instance Identity
      ↓
Authorized

The registration mechanism must use short-lived enrollment credentials rather than embedding permanent credentials inside deployment scripts.

---

22. Instance Identity

Every deployed Keres instance receives a unique identity.

Keres Instance

Instance ID
Deployment ID
Provider
Region
Runtime Version
Capabilities
Status
Last Seen

Instance identity is distinct from:

- user identity
- provider identity
- profile identity
- agent identity

---

23. Desktop → Cloud Deployment

The primary user experience should be:

Keres Desktop
      │
      │
      ▼
[ Deploy to Cloud ]
      │
      ▼
Choose Provider
      │
      ▼
Choose Hardware
      │
      ▼
Review
      │
      ▼
Deploy
      │
      ▼
Cloud Keres Instance

The user should not need to leave Keres for technical deployment steps.

---

24. Profile Synchronization

Deployment and profile synchronization are separate concerns.

Desktop
   │
   ├── Application
   ├── Profiles
   └── Agents
          │
          ▼
      Sync Layer
          │
          ▼
Cloud Keres
   │
   ├── Application
   ├── Profiles
   └── Agents

A profile should only be transferred when explicitly requested or when the selected synchronization policy allows it.

---

25. Push to Cloud

The UI may expose a simple action:

[ Push to Cloud ]

Internally:

Validate Local State
        ↓
Prepare Portable Package
        ↓
Encrypt
        ↓
Transfer
        ↓
Validate Integrity
        ↓
Restore
        ↓
Verify
        ↓
Activate

The user should not need to know the individual steps.

---

26. Deployment vs Synchronization

These must remain separate.

Deployment

Creates the remote Keres environment.

Provider
 ↓
Infrastructure
 ↓
Keres

Synchronization

Moves supported Keres data.

Desktop
 ↓
Sync
 ↓
Cloud

Combining these systems would make failure handling unnecessarily complex.

---

27. Deployment Failure Recovery

Every deployment step must expose:

- current state
- progress
- recoverability
- next action
- failure reason

Avoid exposing raw logs by default.

Instead:

Deployment failed

Keres could not complete server setup.

Your server is still available.

[ Retry Setup ]
[ View Details ]
[ Disconnect ]

Advanced users may inspect technical diagnostics.

---

28. Rollback

Deployment should support rollback where safe.

Example:

New Version
     ↓
Install
     ↓
Verify
     ↓
Health Check
     ↓
Failure
     ↓
Rollback

Rollback should not automatically destroy infrastructure unless the user explicitly requests resource deletion.

---

29. Infrastructure Destruction

Keres must distinguish:

Disconnect Keres

from:

Delete Server

Disconnecting should normally mean:

Keres account
     X
Remote instance

The provider server may continue running.

Deleting infrastructure is a destructive provider operation and must require explicit confirmation.

---

30. Provider Billing Independence

Keres should display provider billing information only when available through the provider API.

Example:

Cloud Instance

Provider:
Example Provider

Plan:
8 GB RAM

Provider Cost:
$X / month

Billing:
Managed by Example Provider

Keres must not become the billing intermediary for infrastructure.

---

31. Provider Selection Architecture

Keres should maintain a provider capability registry.

Provider Registry

Provider
 ├── Regions
 ├── Hardware
 ├── Provisioning
 ├── Authentication
 ├── Bootstrap
 ├── Networking
 ├── Instance Management
 └── Capabilities

A provider should only be offered for workflows it can actually support.

---

32. Provider Quality Requirements

A provider should qualify for first-class Keres deployment only if it can provide enough automation to satisfy the target experience.

Minimum preferred capabilities:

- Programmatic account access
- Server provisioning API
- Hardware/plan discovery
- Region discovery
- Server status
- Credential/bootstrap mechanism
- Network configuration
- Reliable API
- Instance lifecycle management
- Secure authentication

Providers requiring manual SSH for normal deployment should not be classified as zero-friction providers.

---

33. Deployment Profiles

Keres should provide deployment presets rather than infrastructure jargon.

Example:

Where do you want Keres to run?

○ This computer
  Best for personal use

○ My server
  Best for self-hosting

○ Cloud
  Best for 24/7 automation

Then:

Cloud

Choose a provider
[ Provider A ▼ ]

Choose capacity
○ Starter
○ Balanced
○ Performance
○ Custom

The provider's technical machine names can remain hidden.

---

34. Advanced Deployment Mode

Technical users may access:

Advanced

Provider
Region
Machine Type
OS Image
Storage
Network
Ports
Runtime Version
Resource Limits

This should never be the default workflow.

---

35. Deployment Security

Deployment must enforce:

- TLS
- signed packages
- authenticated bootstrap
- short-lived enrollment credentials
- encrypted secrets
- provider credential isolation
- server identity verification
- integrity checks
- least-privilege access
- audit events

Deployment credentials must never be written to ordinary logs.

---

36. Secrets

Secrets should be classified.

Provider Credential
Keres Authentication Credential
Profile Credential
Connector Credential
AI Provider Credential
Deployment Credential

Each secret should have an owner and scope.

Example:

Provider Credential
    Scope: Provider API
    Owner: User
    Purpose: Infrastructure provisioning

An agent must never automatically receive infrastructure credentials.

---

37. Agent Isolation

Agents operate above deployment infrastructure.

Agent
 ↓
Task
 ↓
Agent Runtime
 ↓
Keres APIs

Agents must not be able to:

- provision arbitrary servers
- access provider credentials
- modify deployment credentials
- delete infrastructure
- access host-level secrets

unless an explicitly authorized administrative capability is introduced later.

---

38. Deployment Audit

Deployment operations should generate structured audit events.

Example:

10:01 Deployment created
10:02 Provider connected
10:03 Hardware selected
10:04 Provisioning started
10:05 Server provisioned
10:06 Bootstrap started
10:07 Keres installed
10:08 Health check passed
10:08 Deployment ready

Destructive actions should be especially visible.

---

39. Deployment Observability

The deployment dashboard should expose:

Deployment
● Ready

Provider
Example Provider

Region
Amsterdam

Capacity
8 GB / 4 CPU

Keres
vX.Y

Browser Engines
Chromium ✓
Gecko ✓

Agent Runtime
✓

Last Health Check
2 minutes ago

Technical logs remain available under:

View Diagnostics

---

40. Updates

Keres updates should be orchestrated centrally but executed by the target instance.

Keres Control Plane
        ↓
Update Available
        ↓
Remote Instance
        ↓
Download
        ↓
Verify
        ↓
Stage
        ↓
Restart
        ↓
Health Check

If health checks fail:

Rollback

---

41. Version Compatibility

Deployment must validate:

Keres Version
Runtime Version
Chromium Version
Gecko Version
Profile Format
Agent Runtime Version
Database Schema

before activation.

Unsupported combinations must be rejected rather than partially deployed.

---

42. Database Deployment

Keres server deployments require persistent storage.

The deployment layer must support:

- database initialization
- migrations
- backups
- restoration
- schema versioning
- migration validation

Database migration must occur before the new application version becomes active.

---

43. Persistent Storage

Persistent state includes:

Profiles
Agents
Tasks
Schedules
Memory
Connector Configuration
Audit Events
Deployment Metadata
Application Configuration

Browser caches and temporary runtime state should remain distinguishable from durable Keres state.

---

44. Backup

Backups should be application-aware.

Keres Backup
 ├── Configuration
 ├── Database
 ├── Profiles
 ├── Agent State
 └── Metadata

Secrets should use appropriate encryption and should not automatically be exported in plaintext.

---

45. Disaster Recovery

A deployment should be recoverable from:

Infrastructure Failure
        ↓
New Server
        ↓
Install Keres
        ↓
Restore Backup
        ↓
Validate
        ↓
Reconnect

The architecture must avoid making a specific machine the only source of truth.

---

46. Self-Hosted Deployment

Technical users may deploy Keres manually.

Supported examples:

Linux Server
Dedicated Server
VM
Container
On-Premise Machine

Manual deployment remains supported for advanced users.

It should not define the normal consumer experience.

---

47. Container Deployment

Where appropriate, Keres may support containerized deployment.

Container
 ├── Keres Server
 ├── Agent Runtime
 ├── Scheduler
 └── API

Browser processes may require additional runtime capabilities and should not be assumed to work identically across all container environments.

The deployment system must validate container/browser compatibility.

---

48. Managed Cloud

Managed cloud deployment may eventually provide:

Keres
 ↓
Managed Infrastructure
 ↓
Keres Instance

However, this must remain architecturally separate from third-party provider deployments.

The user should not be forced into Keres-managed infrastructure.

---

49. Deployment API

The Deployment Manager should expose a provider-neutral API.

Example conceptual operations:

providers.list()

providers.connect()

providers.capabilities()

plans.list()

deployment.create()

deployment.status()

deployment.cancel()

deployment.retry()

deployment.disconnect()

deployment.delete()

Provider-specific APIs remain behind adapters.

---

50. Deployment Events

Deployment operations should emit events.

deployment.created
deployment.provider_connected
deployment.plan_selected
deployment.payment_required
deployment.payment_failed
deployment.provisioning_started
deployment.provisioning_completed
deployment.provisioning_failed
deployment.bootstrap_started
deployment.bootstrap_completed
deployment.installation_started
deployment.installation_completed
deployment.verification_started
deployment.ready
deployment.failed
deployment.cancelled
deployment.disconnected

These events can feed:

- Activity
- Notifications
- Audit
- PWA
- Remote Control
- Diagnostics

---

51. Failure UX Principle

Never expose infrastructure complexity when a simple explanation is sufficient.

Instead of:

HTTP 422
API_VALIDATION_ERROR
INSTANCE_TYPE_UNAVAILABLE

show:

«This server type is currently unavailable in the selected region.»

Then:

[ Choose Another Region ]
[ Choose Another Server ]

Technical details belong behind:

View Details

---

52. Deployment Ownership

The architecture must clearly distinguish ownership.

Keres owns:

Application
Runtime
Profiles
Agents
Tasks
Deployment orchestration
Updates
Health
Security

Provider owns:

Infrastructure
Server
Hardware
Network
Provider account
Billing
Provider policies

User owns:

Keres account
Provider account
Deployment authorization
Profiles
Agents
Tasks
Data

---

53. What Keres Must Not Become

Keres should not become:

- A VPS reseller
- A cloud billing intermediary
- A general infrastructure management platform
- An SSH management console
- A Terraform replacement
- A provider-specific dashboard
- A server hosting company

Keres is a runtime and deployment orchestration platform for Keres itself.

---

54. Recommended User Experience

The final experience should feel like:

Deploy Keres

Where?

○ This Computer
○ My Server
● Cloud

Provider

[ Select Provider ▼ ]

Capacity

○ Starter
○ Balanced
● Performance

Estimated provider cost

$XX / month

Billing is handled directly by your provider.

[ Deploy Keres ]

Then:

Deploying Keres...

✓ Provider connected
✓ Server created
✓ Keres installed
✓ Browser runtimes installed
✓ Security configured
✓ Instance registered
✓ Health check passed

Your Keres instance is ready.

[ Open Keres ]

The user never needs to see SSH, shell commands, Docker commands, package managers, firewall commands, or browser-runtime installation commands.

---

55. Architectural Relationship

Deployment sits above the runtime but below the product experience.

Keres UX
   ↓
Deployment Manager
   ↓
Provider Adapter
   ↓
Infrastructure Provider
   ↓
Server
   ↓
Keres Server
   ↓
Keres Runtime
   ↓
Browser Engine

This keeps deployment concerns isolated from browser and agent architecture.

---

56. Final Rules

Rule 1 — Providers Own Infrastructure

Keres does not own third-party infrastructure.

Rule 2 — Providers Handle Infrastructure Billing

Keres does not process provider server payments.

Rule 3 — No SSH for the Normal Workflow

Deployment must be API-driven wherever supported.

Rule 4 — Provider Adapters Are Isolated

Provider-specific APIs never leak into core Keres architecture.

Rule 5 — Deployment Is Stateful

Every deployment has a persistent lifecycle state.

Rule 6 — Deployment Is Resumable

Interrupted deployments should resume rather than blindly recreate infrastructure.

Rule 7 — Payment Failure Is Explicit

A failed provider payment must never appear as a generic deployment failure.

Rule 8 — Infrastructure and Keres Billing Are Separate

The two payment domains must remain independent.

Rule 9 — Destructive Operations Require Intent

Disconnecting Keres must not automatically delete the provider server.

Rule 10 — Credentials Are Scoped

Provider credentials must never become general-purpose agent credentials.

Rule 11 — Simple UX, Complex Backend

The user sees choices.

The architecture handles complexity.

Rule 12 — Deployment Is Replaceable

A new provider should be addable through a provider adapter without redesigning Keres.

---

57. Core Deployment Promise

«Keres should make deploying a Keres instance feel like installing an application, not administering a server.»

The infrastructure provider remains responsible for the infrastructure and its billing.

Keres remains responsible for turning that infrastructure into a secure, healthy, continuously manageable Keres runtime.