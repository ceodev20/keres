# Stage 26 — Connector Architecture

## Purpose

Implement the Keres connector framework defined by:

- `CONNECTOR_ARCHITECTURE.md`
- `NOTIFICATION_ARCHITECTURE.md`

Stage 25 established the **Output Architecture**.

Stage 26 turns those output events into a standardized, extensible delivery system.

The connector layer must remain independent from:

- Agent Runtime
- Task Runtime
- Scheduler
- Browser Runtime
- AI Providers
- Individual notification providers

Keres should be able to add a new delivery destination without modifying the agent execution engine.

---

## Primary Goal

Establish this execution boundary:

Output Event
      ↓
Output Router
      ↓
Connector Registry
      ↓
Connector
      ↓
Destination Provider
      ↓
Delivery Result

Example:

Output Event
      ↓
Output Router
      ↓
Email Connector
      ↓
Email Provider
      ↓
Recipient

The agent must never know that the result was delivered through email, PWA, webhook, messaging, or a browser connector.

---

# 26.1 Connector Model

Implement the connector abstraction defined by `CONNECTOR_ARCHITECTURE.md`.

Conceptually:

Connector
├── id
├── type
├── name
├── owner
├── configuration
├── credentials
├── capabilities
├── status
├── health
└── metadata

A connector represents a configured delivery destination.

Examples:

- PWA notification
- Email
- Webhook
- Messaging
- Browser Connector

The exact connector model must follow the existing architecture contract.

Do not create multiple competing connector models.

---

# 26.2 Connector Interface

Implement a stable connector interface.

Conceptually:

```text
Connector
├── validate()
├── configure()
├── authenticate()
├── test()
├── deliver()
├── get_status()
├── get_health()
├── disable()
└── remove()

Only implement operations required by the existing architecture.

The connector interface should not expose provider-specific implementation details.

For example:

Connector
    ↓
Email Connector
    ↓
Email Provider

rather than:

Agent
    ↓
SMTP


---

26.3 Connector Registry

Implement the connector registry.

The registry is responsible for discovering available connector types.

Conceptually:

Connector Registry
├── PWA
├── Email
├── Webhook
├── Messaging
└── Browser Connector

The registry should support:

connector registration

connector discovery

capability discovery

connector lookup

connector lifecycle

connector validation


New connectors should be registerable without modifying unrelated Keres subsystems.


---

26.4 Connector Instances

Separate connector types from connector instances.

Example:

Connector Type
    Email
       ↓
Connector Instance
    "Operations Email"
       ↓
Configuration
       ↓
Credentials

A user may have multiple instances of the same connector type.

Example:

Email
├── Personal
├── Operations
└── Alerts

Each instance must maintain its own configuration and authorization boundary.


---

26.5 Connector Capabilities

Implement capability discovery.

A connector may support:

Capabilities
├── TASK_RESULT
├── EXECUTION_SUMMARY
├── ERROR
├── APPROVAL_REQUEST
└── SYSTEM_EVENT

Not every connector needs to support every output type.

Example:

PWA
├── Task Result       ✓
├── Error             ✓
├── Approval Request  ✓

Email
├── Task Result       ✓
├── Error             ✓
├── Approval Request  ✓

Webhook
├── Task Result       ✓
├── Error             ✓
└── Approval Request  configurable

The Output Router should use connector capabilities when determining valid destinations.


---

26.6 Connector Authentication

Implement connector authentication boundaries.

Authentication may differ by connector.

Examples:

Email
    API credential / SMTP credential

Webhook
    signing secret

Messaging
    provider token

PWA
    Keres-managed authenticated session

The connector architecture must not assume that every connector uses the same authentication mechanism.

Credentials must be handled through the existing Keres secret-management architecture.

Do not create a second secret store.


---

26.7 Credential Security

Connector credentials may include:

API keys

OAuth tokens

access tokens

refresh tokens

SMTP credentials

webhook secrets

signing keys


Credentials must never be stored as ordinary configuration values.

Use the existing secure credential architecture.

Credentials should be:

encrypted at rest where applicable

protected by access controls

excluded from normal logs

excluded from task output

excluded from activity timelines

excluded from diagnostics unless explicitly redacted



---

26.8 Connector Configuration

Connector configuration should contain only information required to operate the connector.

Example:

Email Connector
├── Provider
├── From Identity
└── Credential Reference

Avoid exposing provider-specific infrastructure configuration unless required.

The UX should follow the Keres principle:

> Choices over configurations.



Instead of exposing:

SMTP Host
SMTP Port
TLS Mode
Authentication Method

ordinary users should preferably see:

Email Provider
[ Select Provider ]

Account
[ Connect Account ]

Advanced users may access lower-level configuration where supported.


---

26.9 Connector Lifecycle

Implement a connector lifecycle.

Conceptually:

UNCONFIGURED
     ↓
CONFIGURED
     ↓
AUTHENTICATED
     ↓
READY
     ↓
ACTIVE

Possible failure states:

AUTH_FAILED
DISABLED
UNAVAILABLE
MISCONFIGURED

The exact state machine must follow the architecture contract.

Connector state must be independent from task state.


---

26.10 Connector Health

Implement connector health monitoring.

Health should answer:

Is this connector currently usable?

Examples:

READY
DEGRADED
UNAVAILABLE
AUTHENTICATION_REQUIRED
CONFIGURATION_ERROR

Health checks should not unnecessarily trigger actual user-visible deliveries.

Where possible, use lightweight provider validation.


---

26.11 Delivery Interface

Implement the delivery boundary.

Conceptually:

deliver(
    connector,
    output_event
)

The delivery system should return a structured result.

Example:

DeliveryResult
├── status
├── delivery_id
├── connector_id
├── timestamp
├── provider_reference
├── retryable
└── error

The connector must never return raw provider-specific errors directly to the agent runtime.

Errors must be translated into Keres's common error model.


---

26.12 Delivery Lifecycle

Implement delivery state transitions.

Example:

PENDING
   ↓
QUEUED
   ↓
DELIVERING
   ↓
DELIVERED

Failure:

DELIVERING
   ↓
FAILED
   ↓
RETRYING
   ↓
DELIVERED

Permanent failure:

FAILED
   ↓
EXHAUSTED

Stage 25 already owns output state.

Stage 26 owns connector delivery state.

These must remain separate.


---

26.13 Retry Architecture

Connector-specific retry behavior belongs here.

Implement:

retryable error classification

retry count

retry delay

maximum attempts

backoff

retry scheduling

exhausted state


Example:

Delivery
   ↓
Temporary Failure
   ↓
Retry
   ↓
Temporary Failure
   ↓
Retry
   ↓
Success

Permanent errors should not be retried indefinitely.

Examples:

Invalid credentials
Invalid destination
Unsupported operation
Permission denied
Malformed request

These should normally become non-retryable failures.


---

26.14 Idempotent Delivery

Connector delivery must preserve the idempotency guarantees established in Stage 25.

Example:

OutputEvent
ID = output_123

        ↓

Delivery
ID = delivery_456

A retry must continue using the same logical delivery identity.

The connector must not create duplicate user-visible messages because of network timeouts or worker restarts.

Where the destination provider supports idempotency keys, Keres should use them.

Where it does not, the connector must use the strongest safe deduplication strategy available.


---

26.15 Connector Isolation

A failure in one connector must not affect other connectors.

Example:

Output Event
      │
      ├── Email Connector
      │      └── FAILED
      │
      ├── PWA Connector
      │      └── DELIVERED
      │
      └── Webhook Connector
             └── DELIVERED

The system must not treat the entire output as failed merely because one destination failed.

Each delivery must have independent state.


---

26.16 Connector Routing

The Output Router from Stage 25 should determine which connectors receive an output.

Example:

Task Result
     ↓
Output Policy
     ↓
Output Router
     ↓
┌────┼────────┐
▼    ▼        ▼
PWA Email   Webhook

Stage 26 executes those deliveries.

It does not redefine task policies.


---

26.17 Notification Architecture

Implement the notification boundary defined by:

NOTIFICATION_ARCHITECTURE.md

Notifications are one form of output delivery.

Conceptually:

Task Event
    ↓
Output Event
    ↓
Notification Policy
    ↓
Connector
    ↓
Notification

The notification system should support events such as:

task completed

task failed

approval requested

agent paused

agent stopped

connector failure

deployment failure

cloud runtime failure


Do not hard-code notification behavior into individual agents.


---

26.18 PWA Connector

Implement the first native Keres connector where appropriate.

Architecture:

Output Event
     ↓
PWA Connector
     ↓
Keres Notification System
     ↓
PWA

Support:

task notifications

agent notifications

approval requests

errors

execution summaries

activity updates


The PWA connector must use the existing authentication and remote-control architecture when those layers become available.

Do not create a second authentication system.


---

26.19 Email Connector

Establish the connector interface required for email delivery.

The connector should support:

recipient resolution

subject generation

body rendering

structured result attachment where supported

delivery status

provider errors

retry handling


Architecture:

Output Event
     ↓
Email Connector
     ↓
Email Provider
     ↓
Recipient

The connector must remain provider-neutral.

Do not make the entire Keres output system dependent on one email provider.


---

26.20 Webhook Connector

Implement generic HTTP webhook delivery.

Support:

HTTP method

URL

headers

authentication/signing

JSON payload

timeout

retry

response validation

delivery status


Security requirements:

protect webhook secrets

prevent credential leakage

validate destination configuration

apply network restrictions where required

prevent unintended internal-network access where applicable


Architecture:

Output Event
     ↓
Webhook Connector
     ↓
HTTP Endpoint


---

26.21 Messaging Connector Boundary

Establish the generic messaging connector boundary.

Do not build every messaging provider into the core connector architecture.

Instead:

Messaging Connector
       ↓
Provider Adapter
       ↓
Messaging Service

This allows providers to be added independently.

Examples may eventually include:

Telegram

Slack

Discord

Microsoft Teams

other supported messaging systems


Only implement providers that are explicitly included in the current product scope.


---

26.22 Browser Connector Boundary

Do not implement the browser connector's internal execution architecture in Stage 26.

Stage 26 should only establish the connector interface required by Stage 27.

Boundary:

Stage 26

Output Event
     ↓
Connector Interface
     ↓
Browser Connector

Stage 27 will implement:

Browser Connector
     ↓
Dedicated Receiver Profile
     ↓
Web Application

This prevents Stage 26 from becoming coupled to browser automation.


---

26.23 Connector Permissions

Connectors must have explicit permissions.

Examples:

Connector Permissions
├── Read Output
├── Deliver Output
├── Access Credential
├── Send External Message
└── Manage Configuration

A connector should only access outputs that the user/task/organization permits it to access.

Do not bypass the central permission architecture.


---

26.24 Multi-User Boundaries

Connectors must respect ownership.

Example:

Organization
    │
    ├── User A
    │     └── Email Connector A
    │
    └── User B
          └── Email Connector B

A user must not automatically gain access to another user's connector credentials.

Shared connectors should require explicit organization-level ownership and permissions.


---

26.25 Connector Configuration UX

The UX should remain simple.

Primary flow:

Add Connector
      ↓
Choose Type
      ↓
Connect Account
      ↓
Test
      ↓
Ready

Not:

Configure
  ↓
Create Credential
  ↓
Create Provider
  ↓
Create Transport
  ↓
Create Worker
  ↓
Configure Queue

The infrastructure belongs inside the architecture.

The user should see the decision.


---

26.26 Connector Testing

Every connector must support a test operation.

Example:

Connector
    ↓
Test Connection
    ↓
Provider
    ↓
Test Result

The test must distinguish:

SUCCESS
AUTHENTICATION_ERROR
CONFIGURATION_ERROR
NETWORK_ERROR
PROVIDER_ERROR
UNSUPPORTED

Testing must not expose secrets.


---

26.27 Failure Classification

Normalize provider failures into Keres errors.

Example:

Provider Error
      ↓
Connector Adapter
      ↓
Keres Error

Categories may include:

AUTHENTICATION_FAILED
AUTHORIZATION_FAILED
RATE_LIMITED
DESTINATION_INVALID
NETWORK_ERROR
TIMEOUT
PROVIDER_UNAVAILABLE
CONFIGURATION_ERROR
UNSUPPORTED_OPERATION
UNKNOWN

Only the categories actually required by the architecture should be implemented.


---

26.28 Rate Limiting

Connector delivery must respect destination limits.

Implement the abstraction for:

rate-limit detection

provider retry hints

backoff

delivery throttling


Do not implement a global speculative rate-limiting system if individual connectors already provide the required behavior.

Connector-specific limits belong inside the connector/provider boundary.


---

26.29 Connector Queue

If asynchronous delivery requires a queue, the queue belongs to the delivery infrastructure rather than the agent runtime.

Conceptually:

Output Event
     ↓
Output Router
     ↓
Connector Delivery Queue
     ↓
Connector Worker
     ↓
Provider

The agent should not wait for external delivery unless the task explicitly requires synchronous delivery.

Use the existing task/runtime infrastructure where applicable instead of introducing another queue abstraction.


---

26.30 Connector Observability

Expose structured connector events.

Examples:

Connector Created
Connector Authenticated
Connector Disabled
Delivery Queued
Delivery Started
Delivery Succeeded
Delivery Failed
Delivery Retried
Connector Health Changed

These events should feed the existing activity and monitoring systems.

Do not create a separate logging architecture.


---

26.31 Connector Audit

Important connector operations should be auditable.

Examples:

Connector Created
Connector Credential Updated
Connector Enabled
Connector Disabled
Delivery Attempted
Delivery Failed
Connector Removed

Audit events should integrate with the existing audit architecture.


---

26.32 Security Requirements

Connector implementation must protect against:

credential leakage

unauthorized delivery

cross-user connector access

malicious webhook destinations

provider token exposure

sensitive output exposure

replayed deliveries

duplicate deliveries

unauthorized connector modification


Reuse existing Keres security boundaries.

Do not introduce a parallel security model.


---

26.33 Testing

Unit Tests

Test:

connector registration

connector discovery

capability discovery

configuration validation

authentication state

delivery state

retry classification

error translation

idempotency

routing

health state


Integration Tests

Test:

Output Event
    ↓
Router
    ↓
Connector
    ↓
Provider

Test each supported connector independently.

Failure Tests

Test:

provider unavailable

network timeout

authentication failure

rate limiting

invalid destination

duplicate delivery

worker restart

application restart

malformed provider response

connector disabled during delivery



---

26.34 Exit Criteria

Stage 26 is complete when:

A stable connector interface exists.

Connector types can be registered and discovered.

Connector instances can be created and managed.

Connector capabilities can be discovered.

Connector credentials use the existing secret-management architecture.

Connector authentication states are tracked.

Connector health can be monitored.

Output events from Stage 25 can be routed to connectors.

Delivery has its own lifecycle and state.

Connector-specific retry behavior works.

Delivery is idempotent where technically possible.

One connector failure does not break other destinations.

Provider errors are translated into Keres errors.

PWA delivery is supported where the PWA architecture is available.

Email delivery has a provider-neutral boundary.

Generic webhook delivery is supported.

Messaging has a provider-adapter boundary.

Browser Connector integration points exist for Stage 27.

Connector permissions respect Keres's central authorization system.

Connector ownership respects user and organization boundaries.

Connector activity and delivery events integrate with existing observability.

Important connector operations integrate with the existing audit system.

No connector logic exists inside the Agent Runtime.

No duplicate output architecture has been created.



---

26.35 Architectural Boundary

The most important boundary in this stage is:

STAGE 25
                    OUTPUT ARCHITECTURE
                            │
                            │
                      Output Event
                            │
                            ▼
                      Output Router
                            │
                            ▼
                    ┌───────────────┐
                    │    STAGE 26   │
                    │   CONNECTORS  │
                    └───────┬───────┘
                            │
             ┌──────────────┼──────────────┐
             ▼              ▼              ▼
            PWA           Email         Webhook
             │              │              │
             ▼              ▼              ▼
         Destination    Provider       HTTP API

Stage 26 owns delivery infrastructure.

Stage 25 owns output representation and routing policy.

The Agent Runtime owns execution.

The Permission Engine owns authorization.

The Scheduler owns when tasks execute.

The Browser Runtime owns browser execution.

The connector must never cross those boundaries.


---

26.36 Development Rule

Do not rebuild what already exists.

Stage 26 must consume:

OUTPUT_ARCHITECTURE.md
NOTIFICATION_ARCHITECTURE.md
AGENT_PERMISSIONS.md
AGENT_AUDIT_ARCHITECTURE.md
AUTHENTICATION_ARCHITECTURE.md

and integrate with their existing contracts.

It must not create:

another output model

another permission system

another authentication system

another audit system

another task queue

another agent execution engine

another notification architecture


The connector layer exists for one reason:

> Turn Keres Output Events into reliable, authorized deliveries through replaceable destination providers.




---

Stage 26 Flow

User
  ↓
Agent
  ↓
Task
  ↓
Agent Runtime
  ↓
Permission Engine
  ↓
Automation API
  ↓
Browser
  ↓
Task Result
  ↓
Output Event
  ↓
Output Router
  ↓
Connector Registry
  ↓
Connector
  ↓
Provider
  ↓
External Destination

Stage 27 can now build Browser Connectors on top of this interface without changing the Agent Runtime, Task Runtime, Output Architecture, or core Keres Runtime.