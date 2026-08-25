PROVIDER_ARCHITECTURE.md

# Keres — Provider Architecture

**Version:** 1.0  
**Date:** August 2026  
**Status:** Architecture  
**Scope:** Cloud infrastructure provider integration

---

## 1. Purpose

Keres supports deploying and operating Keres workloads on external infrastructure providers without becoming an infrastructure provider itself.

The Provider Architecture defines how Keres:

- discovers supported providers
- authenticates with providers
- retrieves provider capabilities
- presents infrastructure choices
- creates or selects infrastructure
- tracks provisioning
- handles provider-side failures
- obtains deployment credentials
- connects a Keres instance to infrastructure
- synchronizes desired state
- disconnects from infrastructure
- recovers from interrupted operations

The architecture must preserve the core Keres principle:

> Keres hides infrastructure complexity behind simple choices.

Users should not need to understand:

- SSH
- Linux administration
- Docker
- systemd
- firewall configuration
- reverse proxies
- browser runtime installation
- worker installation
- deployment scripts

---

# 2. Core Principle

Keres is the orchestration layer.

The infrastructure provider remains responsible for:

- infrastructure billing
- server ownership
- hardware availability
- infrastructure provisioning
- provider account
- provider-side payment
- provider-side policies
- infrastructure lifecycle

Keres is responsible for:

- deployment orchestration
- Keres runtime installation
- configuration
- synchronization
- health verification
- desired state
- application updates
- deployment recovery

```text
User
  │
  ▼
Keres
  │
  ▼
Provider Adapter
  │
  ▼
Infrastructure Provider
  │
  ├── Server
  ├── Network
  └── Provider Billing

Keres must never become responsible for infrastructure billing unless a future product decision explicitly introduces a managed-infrastructure business model.


---

3. Provider Model

A provider is an external infrastructure platform capable of hosting Keres.

Examples may include:

Contabo

Hetzner

DigitalOcean

Vultr

Linode / Akamai Cloud

AWS

Google Cloud

Microsoft Azure

other compatible providers


Provider support is not automatic.

A provider must satisfy the Keres Provider Contract before being exposed in the product.


---

4. Provider Contract

Every supported provider implements the same logical interface.

Provider
├── Identity
├── Authentication
├── Capabilities
├── Regions
├── Plans
├── Infrastructure
├── Credentials
├── Network
├── Lifecycle
└── Health

The provider-specific implementation remains behind an adapter.

Keres
   │
Provider Interface
   │
   ├── Hetzner Adapter
   ├── Contabo Adapter
   ├── DigitalOcean Adapter
   ├── Vultr Adapter
   └── AWS Adapter

The rest of Keres must not depend directly on provider APIs.


---

5. Provider Adapter

Each provider has a dedicated adapter.

ProviderAdapter
│
├── authenticate()
├── validateCredentials()
├── getAccount()
├── listRegions()
├── listPlans()
├── getCapabilities()
├── createServer()
├── getServer()
├── listServers()
├── deleteServer()
├── restartServer()
├── getServerStatus()
├── getCredentials()
└── getNetworkInfo()

Provider adapters translate between:

Keres Provider Contract
        ↓
Provider API

Provider-specific API models must not leak into the core architecture.


---

6. Provider Capability Model

Providers have different capabilities.

Keres must represent capabilities explicitly.

Example:

ProviderCapabilities

compute
storage
networking
firewall
ssh_keys
api_tokens
server_creation
server_deletion
server_rebuild
server_reboot
regions
plans
ipv4
ipv6
private_network
snapshots
volumes

Capabilities should be machine-readable.

Example:

{
  "server_creation": true,
  "server_deletion": true,
  "server_rebuild": true,
  "ssh_keys": true,
  "snapshots": true,
  "private_network": false
}

The UI should only expose operations supported by the selected provider.


---

7. Provider Account Model

A Keres user may connect one or more provider accounts.

User
 │
 ├── Provider Account A
 │      └── Hetzner
 │
 ├── Provider Account B
 │      └── Contabo
 │
 └── Provider Account C
        └── DigitalOcean

Provider accounts are independent from Keres accounts.

Keres does not replace provider accounts.


---

8. Provider Authentication

Provider authentication should prefer official provider APIs.

Preferred mechanisms:

1. OAuth


2. Provider API token


3. Provider access key


4. Provider-specific secure credential mechanism



SSH credentials should not be the primary provider authentication mechanism.

They may be required later for server bootstrap depending on the provider and deployment model.


---

9. Credential Boundary

Provider credentials are sensitive.

They must never be stored in:

frontend state

logs

task history

agent memory

normal application configuration

browser profile data

analytics events


Credentials should be stored through the Keres secret-management boundary.

UI
 ↓
Credential Service
 ↓
Encrypted Secret Store
 ↓
Provider Adapter

Credentials should only be available to the component that requires them.


---

10. Provider Account Linking

The preferred user flow is:

Cloud
 ↓
Add Provider
 ↓
Select Provider
 ↓
Connect Account
 ↓
Authenticate
 ↓
Keres verifies access
 ↓
Provider connected

The user should receive a clear result:

✓ Hetzner connected

3 servers available
2 regions available
4 compatible plans

The user should not be presented with raw API terminology unless they choose advanced mode.


---

11. Provider Selection UX

Users should not begin with infrastructure terminology.

Instead of:

Provider
Region
vCPU
RAM
Disk
Image
SSH Key
Network
Firewall

The default flow should be:

Where should Keres run?

○ Recommended
○ Choose provider

Then:

Choose capacity

○ Small
○ Standard
○ Performance
○ Custom

Advanced users can expand:

Provider
Region
CPU
RAM
Storage
Network


---

12. Hardware Selection

Keres should translate infrastructure specifications into understandable choices.

Example:

Workload

○ Light
  Suitable for a few agents

○ Standard
  Recommended for most users

○ Heavy
  Suitable for many concurrent agents

○ Custom

The system then maps the selected workload to compatible provider plans.


---

13. Provider Plan Mapping

Provider plans must be normalized.

Example:

Keres Plan Requirements
        │
        ▼
Provider Capability Matcher
        │
        ├── Hetzner Plan
        ├── Contabo Plan
        ├── Vultr Plan
        └── DigitalOcean Plan

The normalized model may include:

cpu
memory
storage
bandwidth
region
architecture
gpu
ipv4
ipv6

Provider-specific names remain internal.


---

14. Server Provisioning

Provisioning is asynchronous.

Requested
   ↓
Validating
   ↓
Creating
   ↓
Waiting for Provider
   ↓
Server Available
   ↓
Bootstrapping
   ↓
Installing Keres
   ↓
Configuring
   ↓
Health Check
   ↓
Ready

The UI should expose a simple progress state.

Example:

Setting up your Keres server

✓ Server selected
✓ Infrastructure created
✓ Keres installed
✓ Security configured
● Starting Keres
○ Final health check


---

15. Desired State

Provider provisioning must not be treated as the final state.

The provider creates infrastructure.

Keres then reconciles the infrastructure toward the desired Keres state.

Provider Infrastructure
          ↓
Current State
          ↓
State Reconciler
          ↓
Desired Keres State

The desired state is defined by:

Keres Deployment
├── Version
├── Runtime
├── Agents
├── Tasks
├── Profiles
├── Configuration
├── Connectors
└── Security Policy

See:

DESIRED_STATE_ARCHITECTURE.md


---

16. Deployment Credentials

Once infrastructure exists, Keres needs a secure deployment channel.

Possible mechanisms include:

Provider API
      ↓
Server bootstrap
      ↓
Keres deployment agent

or:

Provider API
      ↓
Cloud-init / bootstrap
      ↓
Keres deployment agent

SSH may be used internally where required.

However:

> SSH must never become a user-facing deployment requirement.



The user should never be instructed:

ssh root@1.2.3.4


---

17. Keres Deployment Agent

A lightweight Keres deployment agent may be installed on supported infrastructure.

Its responsibility is limited to deployment and synchronization.

Keres Control Plane
       ↓
Deployment Protocol
       ↓
Keres Deployment Agent
       ↓
Keres Runtime

The deployment agent should not become a general-purpose remote shell.


---

18. Deployment Agent Responsibilities

The deployment agent may:

install Keres

update Keres

validate configuration

report health

synchronize artifacts

apply desired state

restart Keres components

report deployment failures

report runtime versions


It should not:

provide arbitrary shell execution to users

expose provider credentials

expose unrestricted filesystem access

bypass Keres authorization

modify unrelated infrastructure



---

19. Provider vs Keres Responsibilities

Responsibility	Provider	Keres

Server billing	✓	
Provider account	✓	
Infrastructure creation	✓	orchestration
Hardware	✓	
Network infrastructure	✓	configuration
Server lifecycle	✓	orchestration
Keres installation		✓
Keres configuration		✓
Agent deployment		✓
Profile synchronization		✓
Application updates		✓
Runtime health		✓
Keres backups	optional	✓
Keres desired state		✓



---

20. Payment Boundary

Keres must not assume that infrastructure payment succeeded merely because a user selected a server.

The provider remains the billing authority.

User
 ↓
Select Infrastructure
 ↓
Provider
 ↓
Provider Payment
 ↓
Provider Result

Keres should only proceed with deployment after the provider confirms that infrastructure exists and is usable.


---

21. Failed Provider Payment

This is a critical state.

Example:

User selects:

Standard Server
Amsterdam
8 GB RAM

↓

Provider payment fails

Keres must not:

mark the server as ready

begin deployment

attempt SSH

create a fake deployment state

repeatedly retry payment


Instead:

Payment Required

Your provider could not complete the infrastructure purchase.

[Try Again]

[Choose Another Server]

[Choose Another Provider]

Keres remains out of the provider's payment flow.


---

22. Provisioning Failure

If the provider accepts payment but infrastructure creation fails:

Payment
  ↓
Accepted
  ↓
Provisioning
  ↓
Failed

Keres should show:

Server setup could not be completed.

Your provider reported that the server could not be created.

No Keres deployment was started.

[Retry]

[Choose Another Plan]

[Choose Another Provider]

Provider-side billing/refund handling remains with the provider.


---

23. Partial Provisioning

Infrastructure operations can fail after partial completion.

Example:

Server created
      ↓
Bootstrap failed
      ↓
Keres installation incomplete

Keres must distinguish:

Infrastructure State

from:

Keres Deployment State

These must never be represented as one state.


---

24. State Model

Provider state:

UNKNOWN
AVAILABLE
CREATING
RUNNING
STOPPING
STOPPED
REBUILDING
DELETING
DELETED
ERROR

Keres deployment state:

NOT_DEPLOYED
BOOTSTRAPPING
INSTALLING
CONFIGURING
HEALTH_CHECKING
READY
UPDATING
DEGRADED
FAILED
UNREACHABLE

Example:

Provider:
RUNNING

Keres:
FAILED

This means the server exists but Keres deployment is unhealthy.


---

25. Reconciliation

Keres should continuously reconcile:

Provider State
      +
Keres Current State
      +
Desired State
      ↓
Reconciler
      ↓
Required Actions

Example:

Desired:
Keres v1.8

Current:
Keres v1.7

Action:
Upgrade


---

26. Provider Failure

Provider APIs may become unavailable.

Keres should distinguish:

Provider API unavailable

from:

Server unavailable

and:

Keres unavailable

These represent different failures.

Example:

Provider API
   X

Existing Keres Server
   ✓

Keres Runtime
   ✓

Keres should not unnecessarily modify the server merely because the provider API is temporarily unavailable.


---

27. Provider Rate Limits

Provider adapters must handle:

rate limits

throttling

temporary errors

network failures

API timeouts

authentication expiration


Retry policy should use:

exponential backoff

bounded retries

idempotency

operation-specific retry rules


Destructive operations must not be blindly retried.


---

28. Idempotency

Provider operations should be idempotent where possible.

Example:

Create Server

must not accidentally create:

Server A
Server B
Server C

because Keres retried after a timeout.

Keres should use provider-supported idempotency mechanisms where available.

Where unavailable, Keres must maintain operation identity and reconciliation state.


---

29. Provider Webhooks

Where providers support webhooks, Keres may use them for:

server state changes

provisioning completion

billing events

account events

infrastructure events


Webhook processing must be:

authenticated

signed where supported

idempotent

auditable



---

30. Provider Polling

When webhooks are unavailable, Keres may poll provider APIs.

Polling must:

respect provider limits

use exponential backoff

stop when state is terminal

avoid unnecessary polling

distinguish transient and permanent failures



---

31. Provider Health

Keres should maintain provider capability health.

Provider
   ↓
API Health
   ↓
Capability Health
   ↓
Provisioning Health

The UI may show:

Hetzner
✓ Available

Contabo
✓ Available

Provider X
⚠ Temporary provisioning issues

This information should influence recommendations without hiding user choice.


---

32. Provider Registry

Supported providers should be registered through a provider registry.

Provider Registry
├── Provider Metadata
├── Adapter
├── Capabilities
├── Regions
├── Plans
├── Authentication Methods
└── Compatibility

The registry must support versioning.


---

33. Provider Compatibility

Each provider should declare supported Keres deployment requirements.

Example:

Keres Runtime
✓ x86_64
✓ Ubuntu
✓ Docker
✓ Public IPv4
✓ HTTPS

Provider:

Compatible

Another provider:

Missing:
Public IPv4

Keres should prevent incompatible infrastructure from being selected.


---

34. Region Selection

Users should normally choose:

Location

○ Closest to me
○ Recommended
○ Choose location

Keres can rank regions using:

user location

provider availability

latency

workload requirements

capacity

compliance requirements


Advanced users may explicitly select regions.


---

35. Provider Recommendations

Keres may recommend providers based on:

Workload
+
Price
+
Capacity
+
Location
+
Compatibility
+
Reliability

Example:

Recommended

Hetzner
Excellent price/performance

Contabo
High-memory workloads

DigitalOcean
Simple deployment

Recommendations must never prevent manual provider selection.


---

36. No Provider Lock-In

Provider-specific infrastructure state should remain isolated from Keres application state.

Keres State
   │
   ├── Provider-neutral
   │
   └── Provider Adapter
          └── Provider-specific

This allows:

Provider A
    ↓
Keres Deployment
    ↓
Provider B

without redesigning the application.


---

37. Provider Migration

A future migration workflow may support:

Existing Deployment
        ↓
Create Target Infrastructure
        ↓
Deploy Keres
        ↓
Synchronize Desired State
        ↓
Verify
        ↓
Migrate Profiles / Data
        ↓
Switch Traffic
        ↓
Retire Old Deployment

Migration must not occur automatically without explicit authorization.


---

38. Security Model

Provider integrations are high-trust boundaries.

Required controls:

encrypted credentials

scoped credentials where supported

least privilege

credential rotation

authentication expiry

secure transport

provider API validation

deployment authorization

audit logging

operation authorization

destructive-operation confirmation



---

39. Agent Restrictions

Agents must not independently create infrastructure unless explicitly granted permission.

Infrastructure operations are high-impact actions.

Example:

Agent requests:

Create server

Permission Engine:

HIGH IMPACT ACTION

Create infrastructure?

[Allow Once]
[Allow for Task]
[Deny]

The agent must never receive unrestricted provider credentials.


---

40. Audit Events

Provider operations should generate audit events.

Examples:

provider.connected
provider.disconnected
provider.authenticated
server.create_requested
server.create_started
server.created
server.create_failed
deployment.started
deployment.completed
deployment.failed
server.deleted
provider.credential_rotated

Audit events should contain:

actor

provider

operation

resource

timestamp

result

correlation ID


Secrets must never be included.


---

41. Observability

Every provider operation should have a correlation ID.

User Action
    ↓
Provider Operation
    ↓
Deployment Operation
    ↓
Health Check

Example:

operation_id:
prov_01J...

deployment_id:
dep_01J...

server_id:
srv_01J...

This allows support and debugging without exposing infrastructure internals to ordinary users.


---

42. Provider Error Translation

Provider errors must be translated into user-friendly Keres errors.

Provider:

HTTP 422
InvalidServerType

Keres:

This server configuration is no longer available.

Choose another server size.

Provider:

Unauthorized

Keres:

Your provider connection has expired.

Reconnect to continue.

Raw provider errors remain available in developer diagnostics.


---

43. User-Facing Error Levels

Keres should use three levels.

Level 1 — Simple

We couldn't create your server.

[Try Again]

Level 2 — Helpful

Your provider rejected this server configuration.

Try another size or region.

Level 3 — Developer

ProviderError:
code=invalid_server_type
provider=...
request_id=...

The default user should only see Level 1.


---

44. Provider Disconnect

Disconnecting a provider account must not automatically delete existing Keres deployments.

Disconnect Provider
        ↓
Provider credentials removed
        ↓
Existing server remains
        ↓
Keres deployment continues if already connected

However, management operations requiring provider API access may become unavailable.

The user should be warned:

You can disconnect this provider.

Your existing Keres server will continue running,
but Keres will no longer be able to manage provider-level
operations until you reconnect.


---

45. Server Ownership

Keres must never imply that a server is owned by Keres.

The server belongs to the user's provider account.

Keres stores a reference:

Provider Account
      ↓
Provider Resource ID
      ↓
Keres Deployment


---

46. Provider Resource Identity

Keres should maintain stable references.

Provider Resource Reference

provider_id
provider_account_id
resource_id
region
created_at

Provider-specific IDs should remain opaque to the rest of Keres.


---

47. Provider Events vs Keres Events

Provider events:

server.created
server.deleted
server.rebooted

Keres events:

deployment.ready
deployment.failed
runtime.updated
agent.started
task.completed

These must remain separate event domains.


---

48. Provider Billing Boundary

Keres may display provider information when available:

Estimated provider cost:

$X/month

But Keres must not represent this as a Keres subscription charge.

The provider remains responsible for:

invoice

payment

tax

refunds

billing disputes

payment failures

account suspension



---

49. No Hidden Infrastructure Charges

Keres should never create infrastructure unexpectedly.

Infrastructure creation must be an explicit user-authorized action.

For example:

Create Keres Server

Standard
8 GB RAM
4 CPU
$X/month via Provider

[Create Server]

The action must clearly indicate that the provider may charge the user's provider account.


---

50. Provider Selection Flow

The preferred flow is:

Cloud
 ↓
Add Server
 ↓
Choose Provider
 ↓
Connect Provider Account
 ↓
Verify Connection
 ↓
Choose Workload
 ↓
Choose Location
 ↓
Review
 ↓
Create Infrastructure
 ↓
Provider Provisions Server
 ↓
Keres Bootstraps
 ↓
Keres Deploys
 ↓
Health Check
 ↓
Ready

The user should never need to manually perform deployment steps.


---

51. Failed Flow

Choose Provider
      ↓
Connect Account
      ↓
Choose Server
      ↓
Provider Operation
      ↓
      ├── Payment Failure
      │       ↓
      │   Provider handles payment
      │       ↓
      │   Keres shows recovery options
      │
      ├── Provisioning Failure
      │       ↓
      │   Keres reports failure
      │
      └── Success
              ↓
          Bootstrap
              ↓
          Deploy
              ↓
          Health Check


---

52. Recovery Actions

Depending on the failure, Keres may offer:

[Retry]
[Choose Another Plan]
[Choose Another Region]
[Choose Another Provider]
[Reconnect Provider]
[View Details]

Keres should not present irrelevant actions.


---

53. Provider Architecture and Cloud Sync

Provider infrastructure is separate from cloud synchronization.

Provider Architecture
        ↓
Infrastructure
        ↓
Keres Server
        ↓
Cloud Sync
        ↓
Desired State

Provider architecture answers:

> Where does Keres run?



Cloud Sync answers:

> What should Keres run?



This separation is fundamental.


---

54. Provider Architecture and Deployment

Deployment architecture answers:

> How is Keres installed and updated?



Provider architecture answers:

> How do we communicate with the infrastructure provider?



Desired State answers:

> What configuration should exist on the target?



These systems must remain separate.


---

55. Three-Layer Cloud Model

┌───────────────────────────────┐
│ Provider Layer                │
│                               │
│ Hetzner / Contabo / AWS / ... │
└───────────────┬───────────────┘
                │
                ▼
┌───────────────────────────────┐
│ Deployment Layer              │
│                               │
│ Bootstrap / Agent / Updates   │
└───────────────┬───────────────┘
                │
                ▼
┌───────────────────────────────┐
│ Keres Runtime Layer           │
│                               │
│ Agents / Tasks / Profiles     │
└───────────────────────────────┘

No layer should absorb the responsibility of another.


---

56. Provider SDK Policy

Keres should use official provider SDKs or APIs where practical.

Provider SDKs should remain inside adapters.

Example:

core/
  provider/
    interface.rs
    models.rs
    registry.rs

providers/
  hetzner/
    adapter.rs
    client.rs
    models.rs

  contabo/
    adapter.rs
    client.rs
    models.rs

The core should not import provider SDK types.


---

57. Testing

Each provider adapter requires:

Unit Tests

authentication

capability mapping

plan mapping

region mapping

state mapping

error translation


Integration Tests

account validation

server discovery

server creation

server lifecycle

network information


Failure Tests

authentication failure

payment failure

provisioning failure

timeout

rate limiting

provider outage

partial provisioning

deleted resource



---

58. Provider Certification

A provider should not become "supported" merely because its API works.

Keres should maintain a provider certification checklist.

✓ Authentication
✓ Server creation
✓ Server discovery
✓ Server lifecycle
✓ Network access
✓ Bootstrap
✓ Deployment
✓ Health check
✓ Update
✓ Recovery
✓ Failure handling
✓ Documentation
✓ Security review

Only certified providers should appear as fully supported providers.


---

59. Provider Tiers

Keres may classify providers.

Tier 1 — Certified

Fully tested and recommended.

Tier 2 — Compatible

Works with Keres but receives less validation.

Tier 3 — Experimental

Available for advanced users.

This allows Keres to expand provider coverage without lowering reliability standards.


---

60. Future Provider Marketplace

The provider architecture should eventually support provider discovery.

Provider Marketplace

Recommended
────────────
Hetzner

Popular
────────────
DigitalOcean
Vultr

High Memory
────────────
Contabo

Enterprise
────────────
AWS
Azure
Google Cloud

This is a presentation layer over the Provider Registry.

It must not introduce provider-specific dependencies into the core runtime.


---

61. Architectural Invariants

The following rules must remain true.

Rule 1

Keres does not become the infrastructure provider.

Rule 2

Provider billing remains with the provider.

Rule 3

Provider APIs remain behind adapters.

Rule 4

Provider credentials never enter agents.

Rule 5

Users never need SSH for normal deployment.

Rule 6

Infrastructure state and Keres deployment state remain separate.

Rule 7

Desired state remains provider-neutral.

Rule 8

Provider failures must not corrupt Keres state.

Rule 9

Infrastructure creation must be explicitly authorized.

Rule 10

Provider integrations must be replaceable.

Rule 11

Existing deployments must survive provider-account disconnects where technically possible.

Rule 12

Provider-specific complexity belongs behind the architecture, not in the primary UX.


---

62. Final Architecture

KERES
                           │
                  Provider Registry
                           │
              ┌────────────┼────────────┐
              │            │            │
           Contabo      Hetzner       Other
              │            │            │
              └────────────┼────────────┘
                           │
                    Provider Adapter
                           │
                    Infrastructure
                           │
                    Deployment Agent
                           │
                    Keres Runtime
                           │
              ┌────────────┼────────────┐
              │            │            │
            Agents        Tasks       Profiles
              │            │            │
              └────────────┼────────────┘
                           │
                     Desired State
                           │
                     Cloud Sync

The central architectural boundary is:

> Providers provide infrastructure. Keres deploys and operates Keres on that infrastructure.



Keres should make the entire process feel like:

Choose Provider
       ↓
Choose Hardware
       ↓
Connect
       ↓
Deploy
       ↓
Ready

while internally maintaining the provider abstraction, deployment protocol, desired-state reconciliation, security boundaries, failure recovery, and infrastructure portability required for an enterprise-grade platform.