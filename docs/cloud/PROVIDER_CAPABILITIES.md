Keres — Provider Capabilities

Version: 1.0
Status: Architecture
Date: August 2026

---

1. Purpose

"PROVIDER_CAPABILITIES.md" defines the capability model Keres uses to understand what a cloud or infrastructure provider can do.

Keres must not assume that every provider supports the same workflow.

Instead, providers expose capabilities through a normalized contract.

The user chooses what they want.

Keres determines which providers can satisfy that choice.

The user should not need to understand provider APIs, SSH, operating-system images, networking, or deployment mechanics.

---

2. Core Principle

«Keres asks providers what they can do instead of assuming what they can do.»

A provider is not simply:

Provider = API endpoint

It is:

Provider
 ├── Identity
 ├── Authentication
 ├── Capabilities
 ├── Regions
 ├── Plans
 ├── Images
 ├── Networking
 ├── Storage
 ├── Deployment
 ├── Lifecycle
 └── Sync Support

Capabilities determine which parts of the Keres cloud workflow are available.

---

3. Capability Categories

Keres divides provider capabilities into:

Authentication
Infrastructure Discovery
Server Provisioning
Server Lifecycle
Networking
Storage
Operating Systems
Deployment
Runtime
Synchronization
Monitoring
Billing Visibility
Security
Recovery

A provider may support some categories and not others.

---

4. Capability Discovery

Provider capabilities should be discoverable programmatically.

Conceptually:

Keres
  ↓
Provider Adapter
  ↓
Capability Discovery
  ↓
Normalized Capability Set

Example:

{
  "provider": "example",
  "capabilities": {
    "server.create": true,
    "server.delete": true,
    "server.reboot": true,
    "server.power": true,
    "server.console": true,
    "server.network": true,
    "server.deploy": true,
    "server.ssh": true,
    "server.snapshots": true,
    "server.backups": true
  }
}

The exact provider API must remain hidden behind the provider adapter.

---

5. Capability States

Capabilities should not be represented only as boolean values.

A capability can have several states:

SUPPORTED
UNSUPPORTED
CONDITIONAL
UNKNOWN
DEGRADED

Example:

Snapshots
  SUPPORTED

Managed Firewall
  CONDITIONAL

Private Network
  UNSUPPORTED

Dedicated Console
  UNKNOWN

This prevents Keres from incorrectly promising functionality.

---

6. Authentication Capabilities

Providers may support different authentication mechanisms.

Possible capabilities:

API Key
OAuth
Personal Access Token
Application Token
Scoped Token
Service Account
Provider Account Linking

Example:

authentication.api_key
authentication.oauth
authentication.scoped_token

Keres should prefer the least-privileged authentication mechanism capable of completing the required operation.

---

7. Account Linking

Account linking is distinct from server management.

A user may connect a provider account to Keres:

User
 ↓
Connect Provider
 ↓
Provider Authentication
 ↓
Permission Grant
 ↓
Keres receives provider credential/token
 ↓
Credential validation
 ↓
Provider linked

Keres should store only the credentials required to operate the integration.

---

8. Credential Capabilities

Providers may expose different credential scopes.

Example:

provider.read
server.read
server.create
server.delete
server.network
server.deploy
server.snapshot

Keres should request only the scopes necessary for the selected workflow.

A provider with insufficient permissions must produce a clear capability error.

Example:

This provider connection can view servers,
but cannot create or manage servers.

Reconnect with infrastructure-management permissions
to enable cloud deployment.

---

9. Server Discovery

Providers may expose:

- Regions
- Availability zones
- Server plans
- CPU options
- RAM options
- Storage options
- Bandwidth
- IPv4
- IPv6
- Operating-system images
- GPU options
- Architecture
- Pricing information

Keres normalizes these into its own provider model.

---

10. Server Provisioning

The normalized capability:

server.create

means Keres can request creation of a server.

Provisioning may support:

Immediate creation
Scheduled creation
Custom image
Provider image
Snapshot
Template
Existing server

The provider adapter translates Keres' normalized request into provider-specific API calls.

---

11. Hardware Selection

Keres should expose hardware as choices.

Instead of:

vCPU
RAM
Disk
IOPS
Network Mbps

the default experience should present:

Server Size

○ Small
○ Balanced
○ Performance
○ High Memory
○ Custom

The provider adapter resolves the selected option into an actual provider plan.

Advanced users may inspect exact specifications.

---

12. Region Capabilities

Providers may support:

region.list
region.select
zone.list
zone.select

Keres should normalize regions.

Example:

United States
Europe
Asia
Africa

Provider-specific region identifiers remain inside the adapter.

---

13. Operating System Capabilities

Providers may support:

image.list
image.select
image.create
image.delete

Keres should distinguish between:

Keres-supported image
Provider-supported image
User-custom image

Keres should not assume that every image is compatible with the Keres runtime.

---

14. Keres Runtime Compatibility

A provider may create a server but still be unsuitable for Keres.

Therefore Keres must evaluate:

Provider capability
        +
Server specification
        +
Operating system
        +
Architecture
        +
Runtime requirements

Example:

Provider supports VPS
        ↓
Selected VPS has ARM CPU
        ↓
Current Keres runtime requires x86_64
        ↓
Deployment unavailable

The user should receive a simple explanation rather than a low-level error.

---

15. Deployment Capability

The most important capability for the Keres cloud workflow is:

server.deploy

This means Keres can provision the selected environment and install/configure Keres without requiring the user to manually SSH into the server.

The intended flow is:

User
 ↓
Select Provider
 ↓
Link Provider Account
 ↓
Choose Server
 ↓
Choose Hardware
 ↓
Review
 ↓
Deploy
 ↓
Provider API
 ↓
Server
 ↓
Keres Bootstrap
 ↓
Keres Runtime

---

16. Deployment Methods

A provider may support multiple deployment methods.

Provider API
Cloud-init
User-data
Custom Image
Snapshot
SSH Bootstrap
Agent Bootstrap
Provider Template

These methods have different trust and operational characteristics.

Keres should prefer:

Provider API
      ↓
Cloud-init / User-data
      ↓
Keres Bootstrap

when available.

SSH should not be required from the user's perspective.

---

17. SSH Capability

SSH may exist as an infrastructure capability without being exposed as a user workflow.

server.ssh = SUPPORTED

does not mean:

User must SSH

Instead:

Keres
 ↓
Provider API
 ↓
Bootstrap

should be preferred.

SSH can remain an internal fallback or developer diagnostic capability where appropriate.

---

18. Zero-SSH Principle

«A normal Keres user should never need to SSH into a server to deploy Keres.»

If a provider cannot support a safe automated deployment path, Keres should either:

1. hide the provider from the simplified deployment flow, or
2. clearly classify it as advanced/manual deployment.

It should never silently turn a simple workflow into a technical deployment task.

---

19. Server Lifecycle Capabilities

Possible capabilities:

server.start
server.stop
server.restart
server.reboot
server.delete
server.resize
server.rebuild
server.reinstall

Keres should only expose lifecycle operations supported by the provider.

---

20. Server State Model

Provider states must be normalized.

Example:

PROVISIONING
RUNNING
STOPPING
STOPPED
REBOOTING
REBUILDING
DELETING
DELETED
ERROR
UNKNOWN

Provider-specific states remain inside the adapter.

---

21. Networking Capabilities

Possible capabilities:

network.ip
network.ipv4
network.ipv6
network.firewall
network.private_network
network.load_balancer
network.reverse_dns
network.dns

Keres should expose only capabilities relevant to the user's selected deployment.

---

22. Storage Capabilities

Possible capabilities:

storage.attach
storage.detach
storage.resize
storage.snapshot
storage.backup
storage.restore

Storage should remain independent from profile storage where possible.

---

23. Backup Capabilities

Providers may support:

backup.create
backup.list
backup.restore
backup.delete
snapshot.create
snapshot.restore

Keres should distinguish:

Keres backup
Provider backup
Profile backup
Application backup

These are not interchangeable.

---

24. Monitoring Capabilities

Possible capabilities:

metrics.cpu
metrics.memory
metrics.disk
metrics.network
server.health
server.console
server.logs

Keres may consume these capabilities to provide a unified dashboard.

---

25. Provider Billing Visibility

Keres should not become the infrastructure billing system.

Provider billing remains with the provider.

Keres may expose:

billing.status
billing.plan
billing.account_status

only when the provider makes this information available.

Keres must not:

- charge for infrastructure
- hold infrastructure funds
- act as infrastructure merchant
- create provider invoices
- assume responsibility for provider billing

---

26. Payment Failure

Infrastructure payment belongs to the provider.

Therefore:

Keres
 ↓
Request server
 ↓
Provider
 ↓
Provider payment validation
 ↓
Success / Failure

If the provider rejects payment:

Provider
 ↓
PAYMENT_REQUIRED / PAYMENT_FAILED
 ↓
Keres
 ↓
Clear user-facing state

Example:

Your provider could not create this server.

Payment was not completed with the provider.

Open your provider account to resolve the payment issue.

Keres should not attempt to process the infrastructure payment itself.

---

27. Server Provisioning Failure

Provisioning failure must be represented independently from payment failure.

Example states:

PAYMENT_FAILED
PROVISIONING_FAILED
CAPACITY_UNAVAILABLE
INVALID_CONFIGURATION
AUTHORIZATION_FAILED
PROVIDER_UNAVAILABLE
NETWORK_ERROR
TIMEOUT

This allows the UI to tell the user what actually happened.

---

28. Capacity Capability

Providers may report capacity limitations.

Possible states:

AVAILABLE
LIMITED
UNAVAILABLE
UNKNOWN

A provider may technically support:

4 CPU / 16 GB RAM

while the selected region currently has no capacity.

Keres must distinguish capability from availability.

---

29. Availability vs Capability

This distinction is critical.

Capability:

Provider CAN create a 16 GB server.

Availability:

Provider CAN create it NOW in this region.

They are different concepts.

Capability
     ↓
Can this provider support it?

Availability
     ↓
Can this provider provide it now?

---

30. Pricing Capability

Providers may expose:

pricing.list
pricing.estimate
pricing.currency
pricing.billing_period

Keres should display provider pricing when available.

However:

«Keres does not become the merchant of record for infrastructure.»

The provider remains responsible for infrastructure billing.

---

31. Server Ownership

A server created through a linked provider account belongs to the user's provider account.

Conceptually:

User
 ↓
Provider Account
 ↓
Server
 ↓
Keres Runtime

Keres is an execution/control layer.

It does not own the infrastructure.

---

32. Provider Account Isolation

Different users may connect different provider accounts.

Example:

User A
 └── Provider A Account

User B
 └── Provider B Account

Keres must never mix credentials or server resources between accounts.

---

33. Provider Resource Ownership

Every provider resource must maintain an ownership relationship.

Keres User
   ↓
Provider Connection
   ↓
Provider Account
   ↓
Provider Resource

Provider resource identifiers must never be treated as globally unique without provider/account context.

---

34. Deployment Capability Matrix

Keres should internally maintain a matrix similar to:

Capability| Provider A| Provider B| Provider C
Account Linking| ✓| ✓| ✓
Server Creation| ✓| ✓| ✓
Regions| ✓| ✓| ✓
Custom Images| ✓| —| ✓
Cloud-init| ✓| ✓| —
API Bootstrap| ✓| ✓| ✓
Automated Deployment| ✓| ✓| —
Snapshots| ✓| ✓| ✓
Backups| ✓| —| ✓
Resize| ✓| ✓| ✓
Monitoring| ✓| ✓| —

The actual matrix belongs to provider adapters and should not be hard-coded into product UX.

---

35. Capability Requirements

A workflow can declare required capabilities.

Example:

Workflow: Keres Cloud Deployment

Required:
  provider.account
  server.create
  server.read
  server.network
  server.deploy

Optional:

server.snapshot
server.backup
metrics.cpu
metrics.memory

Keres can then determine provider compatibility.

---

36. Provider Selection

The user should not need to understand capabilities.

Instead:

Deploy Keres

Choose where to run it:

○ Provider A
○ Provider B
○ Provider C

✓ Automatic deployment supported
✓ Your account can be linked
✓ Selected hardware available

Keres handles capability evaluation internally.

---

37. Provider Filtering

When a provider does not meet the requirements:

Provider B

Not available for this setup.

Reason:
Automated deployment is not supported.

Do not show a technical capability matrix to ordinary users.

Advanced users may inspect it.

---

38. Capability Negotiation

Before provisioning:

User Selection
      ↓
Desired State
      ↓
Provider Capabilities
      ↓
Capability Negotiation
      ↓
Compatible?
   ├── Yes → Provision
   └── No  → Explain

This prevents deployment from beginning when the provider cannot satisfy the requested state.

---

39. Desired State Interaction

"PROVIDER_CAPABILITIES.md" works together with:

PROVIDER_ARCHITECTURE.md
DESIRED_STATE_ARCHITECTURE.md
CLOUD_SYNC_ARCHITECTURE.md
CLOUD_ARCHITECTURE.md
DEPLOYMENT_ARCHITECTURE.md

The separation is:

Provider Architecture
    ↓
How providers are integrated

Provider Capabilities
    ↓
What a provider can do

Desired State
    ↓
What the user wants

Cloud Sync
    ↓
How desired state is synchronized

Deployment
    ↓
How desired state becomes reality

---

40. Capability Versioning

Provider APIs change.

Capabilities therefore require versioning.

Example:

capability_schema_version: 1
provider_api_version: 2026-08
adapter_version: 1.2.0

Keres should never assume that an old capability response remains valid forever.

---

41. Capability Cache

Capability information may be cached.

However:

Cached Capability
        ≠
Current Availability

Capabilities can have a TTL.

Availability should be checked closer to provisioning when required.

---

42. Capability Failure

If capability discovery fails:

UNKNOWN

must be used instead of:

UNSUPPORTED

This prevents temporary provider/API failures from being interpreted as permanent limitations.

---

43. Capability Safety Rule

Unknown capabilities must not automatically be treated as supported for destructive operations.

For example:

server.delete = UNKNOWN

must not result in:

Assume delete is available.

Sensitive operations require explicit support.

---

44. Provider Adapter Boundary

Provider-specific logic belongs inside provider adapters.

Keres
  ↓
Provider Interface
  ↓
Provider Adapter
  ↓
Provider API

The rest of Keres must not contain:

if provider == "..."

throughout the application.

Provider-specific differences belong in the adapter.

---

45. Capability Contract

Conceptually:

struct ProviderCapabilities {
    authentication: AuthenticationCapabilities,
    infrastructure: InfrastructureCapabilities,
    networking: NetworkCapabilities,
    storage: StorageCapabilities,
    deployment: DeploymentCapabilities,
    monitoring: MonitoringCapabilities,
    billing: BillingCapabilities,
}

The exact implementation may evolve.

The architectural contract should remain stable.

---

46. UI Mapping

Capabilities should influence UI availability.

Example:

Capability Supported
        ↓
Show option

Capability Unsupported
        ↓
Hide or disable option

Capability Conditional
        ↓
Show option with requirement

Capability Unknown
        ↓
Do not promise capability

The UI must never expose controls that cannot work.

---

47. Advanced Mode

Technical users may inspect provider capabilities.

Example:

Provider

Capabilities

Deployment       Supported
Cloud-init       Supported
Snapshots        Supported
Private Network  Supported
GPU              Unsupported
Console          Supported

This belongs behind advanced/professional UI.

---

48. Provider Health

Capability support does not guarantee provider health.

Keres should separately track:

Provider Capability
Provider Availability
Provider Health
Account Status
Resource Availability

Example:

Provider:
  Healthy

Capability:
  Automated deployment supported

Region:
  Available

Account:
  Payment issue

The deployment should still be blocked.

---

49. Security Requirements

Provider capabilities must not bypass Keres security controls.

Every provider operation must pass through:

User / Agent
      ↓
Permission Engine
      ↓
Provider Authorization
      ↓
Provider Adapter
      ↓
Provider API

Agent-driven infrastructure actions should require explicit permissions.

---

50. Agent Restrictions

Agents must not automatically receive infrastructure capabilities.

For example:

Agent permissions

Browser:
  ✓ Navigate
  ✓ Click
  ✓ Read

Infrastructure:
  ✗ Create server
  ✗ Delete server
  ✗ Resize server

Infrastructure capabilities are high-impact capabilities and must be separately authorized.

---

51. Audit Requirements

Provider operations must generate audit events.

Example:

provider.account.linked
server.create.requested
server.create.started
server.create.completed
server.create.failed
server.delete.requested
server.delete.completed
deployment.started
deployment.completed
deployment.failed

The audit record should include:

user
provider
provider_account
resource
operation
timestamp
result
correlation_id

Secrets must never be included.

---

52. Correlation

Every provider operation should have a correlation ID.

User Action
   ↓
Task
   ↓
Desired State
   ↓
Provider Operation
   ↓
Deployment

Example:

correlation_id:
keres_01J...

This allows support and audit systems to reconstruct what happened.

---

53. Idempotency

Provisioning operations should be idempotent where the provider supports it.

A retry must not unintentionally create duplicate servers.

Conceptually:

Desired State
     ↓
Operation ID
     ↓
Provider

If the request is retried:

Same Operation ID
        ↓
Existing operation detected
        ↓
Return existing result

---

54. Reconciliation

Capabilities describe what is possible.

Reconciliation determines what actually exists.

Desired State
      ↓
Provider
      ↓
Actual State
      ↓
Reconciliation

Example:

Desired:
  Server = RUNNING

Actual:
  Server = STOPPED

Reconciler:
  Detect drift

The reconciler must use provider capabilities before attempting correction.

---

55. Provider Removal

A provider adapter may be removed or deprecated.

Existing provider resources must remain understandable.

Keres should preserve:

provider_id
provider_account_id
resource_id
resource metadata

even if the adapter is later unavailable.

---

56. Unsupported Provider

A provider should not be integrated merely because it has an API.

Minimum requirements for the simplified Keres cloud workflow should normally include:

Account linking
Server discovery
Server provisioning
Server lifecycle
Automated deployment
Resource status
Secure authentication

Providers lacking the required deployment capabilities should not appear in the default cloud deployment experience.

---

57. Provider Qualification

Before adding a provider to the supported-provider list, Keres should verify:

✓ Account linking
✓ Authentication
✓ Server provisioning
✓ Hardware selection
✓ Region selection
✓ Automated bootstrap
✓ Server lifecycle
✓ Deployment verification
✓ Error reporting
✓ Idempotency or safe retry behavior
✓ Resource discovery
✓ Credential security
✓ API stability
✓ Terms/licensing compatibility

---

58. Provider Certification Levels

Keres may classify providers internally.

Level 1 — Compatible

Basic provider integration works.

Level 2 — Deployment Ready

Automated Keres deployment works.

Level 3 — Production Ready

Deployment, lifecycle, recovery, monitoring, and reconciliation are tested.

Level 4 — Recommended

The provider provides an especially smooth Keres experience.

The user-facing product may simply show:

Recommended

rather than exposing certification internals.

---

59. Failure Philosophy

Provider failures must be translated into user-understandable states.

Bad:

HTTP 422: invalid_parameter server_type_id

Good:

The selected server size is no longer available.

Choose another server size to continue.

The technical error remains available in diagnostics.

---

60. Final Principle

The provider capability system exists to make cloud infrastructure boring for the user.

The user should experience:

Choose provider
      ↓
Choose server size
      ↓
Choose region
      ↓
Connect account
      ↓
Deploy

Keres handles:

Capability discovery
Authentication
API translation
Provisioning
Bootstrap
Deployment
Verification
Lifecycle
Reconciliation
Error translation
Audit

The fundamental rule is:

«Providers expose capabilities. Keres exposes choices.»

Keres should never force users to understand the infrastructure underneath those choices.