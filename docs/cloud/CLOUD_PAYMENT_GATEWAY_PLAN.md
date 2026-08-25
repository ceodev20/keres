Keres — Stage 19: Cloud & Payment Gateway

Version: 1.0
Date: August 2026
Status: Architecture / Implementation Specification

---

1. Purpose

Stage 19 establishes the commercial and cloud-control foundation required to turn Keres into a paid product while preserving a strict architectural boundary between:

1. Keres application services
2. Keres cloud orchestration
3. Cloud infrastructure providers
4. Payment providers

The primary objective is to make cloud deployment feel like a product feature rather than an infrastructure-management task.

The user should experience:

Choose Cloud
      ↓
Choose Provider
      ↓
Choose Hardware
      ↓
Connect Provider
      ↓
Deploy

Not:

Create VM
↓
SSH
↓
Install dependencies
↓
Configure Docker
↓
Create credentials
↓
Configure firewall
↓
Install Keres
↓
Configure runtime

---

2. Core Principle

«Keres orchestrates infrastructure. Cloud providers own infrastructure and infrastructure billing.»

Keres must not become a cloud reseller or infrastructure billing intermediary unless explicitly introduced as a future business model.

The provider remains responsible for:

- VM billing
- Hardware billing
- Infrastructure availability
- Provider account
- Provider payment methods
- Provider invoices
- Provider-side suspension
- Provider-side quotas
- Provider-side verification

Keres is responsible for:

- Provider connection
- Capability discovery
- Server selection
- Deployment orchestration
- Bootstrap
- Keres installation
- Runtime configuration
- Desired-state reconciliation
- Cloud synchronization
- Health monitoring
- Recovery
- Application-level usage/subscription access

---

3. Commercial Boundary

Keres has two separate commercial concerns.

3.1 Keres Subscription

This controls access to Keres itself.

Examples:

- Free
- Pro
- Business
- Enterprise

The payment provider handles Keres subscription payments.

---

3.2 Cloud Infrastructure

This is paid directly to the selected infrastructure provider.

Examples:

User
 ↓
Contabo
 ↓
Provider billing

or:

User
 ↓
Hetzner
 ↓
Provider billing

Keres should not charge the user's provider infrastructure bill.

---

4. Why These Must Remain Separate

Combining Keres subscription billing with infrastructure billing would create unnecessary complexity.

Bad architecture:

User
 ↓
Keres
 ├── SaaS billing
 ├── Cloud billing
 ├── Provider invoices
 ├── Provider payment failures
 └── Infrastructure lifecycle

Preferred architecture:

                    User
                     │
          ┌──────────┴──────────┐
          ▼                     ▼
     Keres Billing        Cloud Provider
          │                     │
      Keres Plan           Infrastructure

Each system owns its own billing relationship.

---

5. Payment Architecture

Keres should use a payment provider capable of supporting the company's operating jurisdiction and international customers.

The payment abstraction must remain provider-neutral.

Keres Billing API
       ↓
Payment Provider Adapter
       ↓
Payment Provider

Keres application code must never depend directly on one payment provider's API.

---

6. Payment Provider Interface

Define a Keres-owned payment abstraction.

PaymentProvider

createCustomer()
getCustomer()
createCheckout()
getCheckout()
getSubscription()
cancelSubscription()
changeSubscription()
getPaymentStatus()
verifyWebhook()

Additional provider-specific capabilities may be exposed through capability discovery.

---

7. Payment Provider Capabilities

Each payment provider should declare capabilities.

PaymentCapabilities

subscriptions
one_time_payments
international_cards
local_payment_methods
webhooks
refunds
customer_portal
tax_support
currency_support

Keres should never assume every payment provider supports every capability.

---

8. Payment Flow

The preferred subscription flow is:

User
 ↓
Select Keres Plan
 ↓
Create Checkout Session
 ↓
Payment Provider
 ↓
Payment
 ↓
Webhook
 ↓
Keres Billing Service
 ↓
Subscription State
 ↓
Entitlement

The frontend must not determine payment success.

Webhook-confirmed state is authoritative.

---

9. Payment States

Keres should maintain explicit billing states.

trialing
active
past_due
payment_failed
cancelled
expired
unknown

These states must be independent from cloud deployment state.

---

10. Payment Failure

When a Keres subscription payment fails:

Payment Failed
      ↓
Webhook
      ↓
Billing State
      ↓
Entitlement Policy

The user should receive a clear explanation.

Example:

«Your Keres subscription payment failed. Update your payment method to continue using premium features.»

Keres must not immediately destroy cloud workloads because a payment failed.

Grace periods and suspension policies should be explicit.

---

11. Cloud Provider Account Model

Keres uses a user-owned provider account model.

The user registers with the supported cloud provider.

The user remains the infrastructure account owner.

User
 │
 ├── Keres Account
 │
 └── Cloud Provider Account
        │
        └── Cloud Servers

Keres does not create a hidden infrastructure account on behalf of the user.

---

12. First Provider Linking

The first connection should be designed as a guided flow.

Connect Cloud Provider
        ↓
Choose Provider
        ↓
Authenticate with Provider
        ↓
Grant Keres required access
        ↓
Keres validates connection
        ↓
Provider Connected

The user should not need to manually copy infrastructure configuration.

Where a provider supports OAuth or an equivalent delegated authorization mechanism, that should be preferred.

Where API credentials are required, Keres should provide a guided credential flow.

---

13. Credential Architecture

Provider credentials must be stored securely.

Provider Credential
       ↓
Credential Vault
       ↓
Encrypted Storage
       ↓
Provider Adapter

Credentials must never be stored:

- In plaintext database fields
- In frontend state
- In logs
- In task output
- In browser profiles
- In ordinary configuration files

---

14. Credential Scope

Keres should request the minimum permissions required.

Example:

Required
✓ Read account
✓ Read server types
✓ Read regions
✓ Create server
✓ Read server status
✓ Delete server

Optional
○ Modify server
○ Reinstall server

Provider-specific capabilities determine what can actually be requested.

---

15. Cloud Provider Adapter

Each provider is isolated behind a provider adapter.

Cloud Service
      ↓
Provider Interface
      ↓
┌───────────┬───────────┬───────────┐
│ Hetzner   │ Contabo   │ Provider N│
└───────────┴───────────┴───────────┘

The core cloud architecture must not contain provider-specific branching throughout the application.

---

16. Provider Interface

A provider should expose operations such as:

Provider

authenticate()
validateCredentials()

listRegions()
listServerTypes()
listImages()

createServer()
getServer()
listServers()

startServer()
stopServer()
restartServer()

deleteServer()

getServerStatus()

getCapabilities()

Only supported operations should be exposed through the provider capability model.

---

17. Provider Capability Discovery

Keres must discover provider capabilities before presenting options.

Example:

Provider
   ↓
Capabilities
   ├── OAuth
   ├── API credentials
   ├── Server creation
   ├── Regions
   ├── Images
   ├── Rebuild
   └── Delete

The UI should only expose functionality the provider actually supports.

---

18. Cloud Server Selection

The user should not need to understand provider-specific infrastructure terminology.

Instead of exposing:

CX42
VPS L
CPX41
VPS 800

Keres can present:

Recommended
────────────
Balanced
8 CPU · 16 GB RAM

Performance
16 CPU · 32 GB RAM

Economy
4 CPU · 8 GB RAM

Provider-specific server types may be shown as secondary information.

---

19. Hardware Selection

The cloud deployment wizard should be simple.

How powerful should this server be?

○ Economy
  Good for light automation

○ Balanced
  Recommended for most users

○ Performance
  Good for multiple agents

○ Custom
  Choose CPU / RAM / Disk

The selected choice is translated into the provider's available server type.

---

20. Provider Payment Boundary

When the user selects a server:

Keres
 ↓
Provider API
 ↓
Create Server

The provider determines:

- Whether the account can create the server
- Whether billing is valid
- Whether payment is required
- Whether the account is suspended
- Whether the selected server is available

Keres must not simulate provider payment success.

---

21. Server Creation Failure

If provider creation fails:

Create Server
      ↓
Provider
      ↓
Failure

Keres should classify the failure.

Examples:

Payment required
Account suspended
Quota exceeded
Region unavailable
Server type unavailable
Credential rejected
Provider unavailable
Unknown provider error

The UI should translate these into understandable actions.

---

22. Payment Failure During Server Creation

This is a critical flow.

User selects server
        ↓
Keres requests creation
        ↓
Provider
        ↓
Payment / billing check
        ↓
FAILED

Keres should show:

«Your cloud provider could not create this server because of a provider account or billing issue.»

Actions:

[Open Provider]
[Retry]
[Choose Another Provider]

Keres must not mark the server as deployed.

---

23. Unknown Server Creation State

If Keres loses communication after requesting server creation:

Create Request
      ↓
Connection Lost
      ↓
UNKNOWN

Keres must not immediately create another server.

Instead:

Query Provider
      ↓
Server Found?
 ┌────┴────┐
 YES       NO
 ↓          ↓
Continue   Retry

This prevents duplicate servers and duplicate billing.

---

24. Deployment State

Cloud deployments should have explicit states.

draft
connecting
provisioning
bootstrapping
installing
configuring
starting
healthy
degraded
recovering
blocked
action_required
destroying
destroyed

---

25. Push to Cloud

The primary cloud workflow should be:

Keres Desktop
      ↓
Select "Push to Cloud"
      ↓
Choose Provider
      ↓
Choose Hardware
      ↓
Confirm
      ↓
Provider Server
      ↓
Automatic Bootstrap
      ↓
Keres Runtime
      ↓
Sync
      ↓
Ready

The user should not need SSH.

---

26. Cloud Bootstrap

The bootstrap process is defined in:

"CLOUD_BOOTSTRAP.md"

The deployment system should automatically:

1. Validate server.
2. Establish secure deployment channel.
3. Install required Keres components.
4. Configure runtime.
5. Configure storage.
6. Establish identity.
7. Register deployment.
8. Synchronize desired state.
9. Start Keres runtime.
10. Perform health checks.

---

27. Cloud Synchronization

The cloud synchronization architecture is defined in:

"CLOUD_SYNC_ARCHITECTURE.md"

The desktop should be able to push:

- Profiles
- Agents
- Tasks
- Schedules
- Permissions
- Configuration
- Output policies

subject to security and portability constraints.

---

28. Desired State

The desired state is defined in:

"DESIRED_STATE_ARCHITECTURE.md"

The desktop declares:

I want this deployment to look like X.

The cloud reconciler determines how to achieve X.

Desired State
      ↓
Reconciler
      ↓
Observed State
      ↓
Actions

---

29. Cloud Runtime

Cloud runtime behavior is defined in:

"CLOUD_RUNTIME.md"

The cloud deployment must use the same Keres runtime contracts as desktop.

Desktop
   ↓
Keres Runtime Contract
   ↓
Cloud

There must not be a separate cloud-only browser implementation.

---

30. Cloud Updates

Cloud updates are defined in:

"CLOUD_UPDATES.md"

Updates should be:

- Versioned
- Verified
- Rollback-capable
- Observable
- Compatible with desired state

---

31. Cloud Recovery

Cloud recovery is defined in:

"CLOUD_RECOVERY.md"

Recovery should distinguish:

Keres failure
Browser failure
Machine failure
Provider failure
Billing failure
Credential failure

Keres should automatically recover what it controls.

Provider-side problems remain provider-side problems.

---

32. Cloud Deletion

Deleting a Keres deployment and deleting provider infrastructure are separate operations.

The UI should make this explicit.

Example:

Remove Keres from Cloud

does not necessarily mean:

Delete Provider Server

A destructive infrastructure action must require explicit confirmation.

---

33. Provider Server Deletion

If supported:

Delete Cloud Server

must clearly warn:

«This will permanently remove the cloud server from your provider account. Provider billing and data-loss consequences may apply.»

Keres should verify the provider operation before marking infrastructure destroyed.

---

34. Keres Subscription vs Cloud Server Lifecycle

These lifecycles must remain independent.

Keres Subscription
      │
      └── Keres Entitlement

Cloud Provider
      │
      └── Server Lifecycle

A Keres subscription cancellation should not automatically delete a user's provider server unless a future explicit policy requires it.

---

35. Entitlement Architecture

Keres features should be controlled through an entitlement layer.

Subscription
     ↓
Billing State
     ↓
Entitlement Service
     ↓
Feature Access

Example:

Pro
 ├── Cloud execution
 ├── Advanced agents
 ├── Scheduling
 └── Remote control

The entitlement service should not be directly coupled to the payment provider.

---

36. Offline Entitlement Handling

Desktop Keres should not fail immediately when the billing service is temporarily unavailable.

Use cached entitlement state with an explicit validity period.

Online
 ↓
Entitlement Verified
 ↓
Secure Cache
 ↓
Temporary Offline Operation

The cache must be tamper-resistant where practical.

---

37. Webhook Architecture

Payment providers communicate state changes through signed webhooks.

Payment Provider
      ↓
Webhook Endpoint
      ↓
Signature Verification
      ↓
Event Validation
      ↓
Billing State
      ↓
Entitlement Update

Webhooks must be:

- Authenticated
- Idempotent
- Replay-safe
- Logged
- Versioned

---

38. Payment Idempotency

Payment operations must use idempotency keys where supported.

Example:

checkout_request_id
subscription_request_id
refund_request_id

A repeated request must not accidentally create duplicate billing objects.

---

39. Audit Events

Important commercial and deployment actions should produce audit events.

Examples:

subscription.created
subscription.updated
subscription.cancelled

provider.connected
provider.disconnected

deployment.created
deployment.provisioning
deployment.ready
deployment.failed

server.create_requested
server.created
server.delete_requested
server.deleted

recovery.started
recovery.completed

---

40. Secrets

Sensitive information must never appear in audit events.

Do not log:

API tokens
API secrets
Payment tokens
Session cookies
Private keys
Provider credentials

Audit logs should reference secure object IDs instead.

---

41. Architecture

The complete Stage 19 architecture is:

                         KERES
                           │
             ┌─────────────┴─────────────┐
             │                           │
       Keres Billing                Cloud Control
             │                           │
             ▼                           ▼
      Payment Adapter              Provider Adapter
             │                           │
             ▼                    ┌──────┼──────┐
      Payment Provider             │      │      │
                                  ▼      ▼      ▼
                              Provider Provider Provider
                                  │
                                  ▼
                              Cloud VM
                                  │
                                  ▼
                           Keres Cloud Runtime
                                  │
                    ┌─────────────┼─────────────┐
                    ▼             ▼             ▼
                 Profiles       Agents        Tasks
                    │             │             │
                    └─────────────┼─────────────┘
                                  ▼
                              Scheduler
                                  │
                                  ▼
                               Outputs
                                  │
                                  ▼
                              Connectors

---

42. Separation of Responsibilities

Responsibility| Keres| Provider
Keres subscription| ✓| 
Keres feature entitlement| ✓| 
Payment processing for Keres| Adapter| Payment provider
Provider account| | ✓
Provider billing| | ✓
Cloud server billing| | ✓
Server provisioning| Orchestrates| ✓
Server hardware| | ✓
Server networking| | ✓
Keres installation| ✓| 
Keres runtime| ✓| 
Browser runtime| ✓| 
Profile management| ✓| 
Agent execution| ✓| 
Recovery| ✓ / provider boundary| ✓ infrastructure boundary

---

43. User Experience

The intended experience is:

First Cloud Setup

Cloud

Run Keres continuously in the cloud.

[Connect a Provider]

↓

Choose Provider

○ Hetzner
○ Contabo
○ Other supported providers

↓

Choose Power

○ Economy
○ Balanced     Recommended
○ Performance

↓

Ready to Deploy

Provider: Contabo
Region: Germany
Power: Balanced

Keres will automatically install and configure
the cloud runtime.

[Deploy to Cloud]

↓

Deploying...

Creating server
Installing Keres
Syncing configuration
Starting runtime
Checking health

↓

Cloud Ready ✓

Your Keres worker is online.

[Open Cloud]

The user should never need to see SSH, Docker, systemd, shell commands, or deployment scripts.

---

44. Error UX

Errors should always contain:

1. What happened.
2. Whether Keres can fix it.
3. What the user needs to do.
4. The appropriate next action.

Example:

Cloud server could not be created.

Your provider rejected the request because
of an account or billing issue.

Keres has not created a server.

[Open Provider]
[Retry]

Not:

HTTP 402 PROVIDER_QUOTA_PAYMENT_REQUIRED

Technical diagnostics remain available through View Details.

---

45. Stage 19 Deliverables

Stage 19 implementation must establish:

Billing

- Payment provider abstraction
- Customer model
- Checkout
- Subscription model
- Webhook processing
- Entitlements
- Payment failure handling
- Grace-period handling
- Billing audit events

Cloud Providers

- Provider abstraction
- Provider registry
- Provider capabilities
- Credential management
- Provider connection
- Server discovery
- Hardware discovery
- Region discovery
- Server provisioning
- Server status
- Provider error translation

Deployment

- Deployment model
- Deployment state machine
- Push-to-cloud workflow
- Bootstrap integration
- Desired-state integration
- Cloud synchronization
- Health monitoring
- Recovery integration

Security

- Credential encryption
- Secret isolation
- Webhook verification
- Provider permission boundaries
- Audit events
- Idempotency

UX

- Cloud setup wizard
- Provider selection
- Hardware selection
- Deployment progress
- Cloud status
- Billing status
- Provider-action-required states
- Recovery states
- Clear destructive confirmations

---

46. Explicit Non-Goals

Stage 19 must NOT build:

- Keres-owned cloud infrastructure
- Keres-owned VPS fleet
- Keres infrastructure billing
- Keres provider marketplace
- Provider payment collection
- Provider account creation on behalf of users
- Provider support systems
- SSH-based normal deployment
- Provider-specific UI scattered through the application
- Separate cloud browser architecture
- Separate cloud agent architecture

---

47. Architectural Rules

Rule 1 — Providers Own Infrastructure

Keres orchestrates infrastructure but does not own the provider relationship.

Rule 2 — Users Own Provider Accounts

Users connect their own supported provider accounts.

Rule 3 — Billing Is Separate

Keres subscription billing and cloud provider billing remain independent.

Rule 4 — Provider Adapters Are Replaceable

No provider should leak implementation details into core Keres services.

Rule 5 — Desired State Is Durable

The cloud machine is replaceable; the desired Keres deployment state is not.

Rule 6 — No SSH for Normal Users

Cloud deployment and recovery must be API/bootstrap driven.

Rule 7 — Never Assume Success

Provider responses and asynchronous operations must be verified.

Rule 8 — Unknown Is a Real State

When infrastructure state cannot be verified, Keres must represent it as unknown rather than guessing.

Rule 9 — No Duplicate Infrastructure

Unknown provisioning states must be reconciled before another server is created.

Rule 10 — Payment Failures Stay With the Owner

Keres informs users about provider billing failures but does not attempt to manage provider billing.

Rule 11 — Keres Subscription Must Not Destroy Infrastructure

Subscription lifecycle and provider infrastructure lifecycle remain independent.

Rule 12 — Simple by Default

The user chooses provider, region, and power level. Keres handles the implementation.

---

48. Stage 19 Completion Criteria

Stage 19 is complete when a user can:

1. Create a Keres account.
2. Select a Keres subscription.
3. Complete payment.
4. Receive the appropriate entitlement.
5. Open Cloud.
6. Select a supported provider.
7. Connect their provider account.
8. Select a region.
9. Select a simple hardware profile.
10. Click Push to Cloud.
11. Have Keres provision the server through the provider API.
12. Have Keres bootstrap the server automatically.
13. Have Keres install and configure the cloud runtime.
14. Synchronize the required Keres state.
15. Start the cloud worker.
16. Verify health.
17. Operate agents remotely.
18. Recover normal runtime failures without SSH.
19. Clearly understand provider-side billing or account failures.
20. Remove or disconnect the deployment without ambiguity.

The final user experience should be:

Choose
   ↓
Connect
   ↓
Pay Provider
   ↓
Push
   ↓
Keres Deploys
   ↓
Cloud Ready

while the underlying system handles:

Authentication
Provider APIs
Capability Discovery
Provisioning
Bootstrap
Desired State
Synchronization
Runtime
Health
Recovery
Updates
Security
Audit

without exposing that complexity to the user.