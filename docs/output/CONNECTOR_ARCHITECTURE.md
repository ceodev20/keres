CONNECTOR_ARCHITECTURE.md

Project: Keres Browser
Scope: External Connector Architecture
Status: Partially Implemented (Stage 25: Composio boundary — manager, capability-gated execution, permission integration, audit, retry, error normalization; marketplace, profile connectors, third-party plugins deferred)
Version: 1.0

---

1. Purpose

"CONNECTOR_ARCHITECTURE.md" defines the architecture for connecting Keres to external services, applications, communication platforms, APIs, webhooks, notification destinations, and browser-based services.

Connectors provide the boundary between Keres and external systems.

The core principle is:

Keres
  ↓
Connector Interface
  ↓
Specific Connector
  ↓
External Service

The Agent Runtime, Scheduler, Task System, and Browser Runtime must not contain provider-specific integration logic.

---

2. Core Principle

Keres should treat external services as capabilities, not dependencies.

For example:

Agent
  ↓
"Send notification"
  ↓
Output Router
  ↓
Connector
  ↓
Slack

The agent should not know:

Slack API
Discord API
Email SMTP
Microsoft Teams API
Webhook URL

It only requests a capability.

---

3. Connector Categories

Keres supports several connector categories.

Connectors
├── Output
├── Communication
├── Storage
├── Data
├── Authentication
├── Notification
├── Automation
├── Browser
└── Custom

The architecture should allow additional categories without redesigning the core.

---

4. Connector Architecture

                         KERES CORE
                             │
                  ┌──────────┴──────────┐
                  ↓                     ↓
             Agent Runtime         Application UI
                  │                     │
                  └──────────┬──────────┘
                             ↓
                    Connector Manager
                             │
                    Connector Registry
                             │
             ┌───────────────┼───────────────┐
             ↓               ↓               ↓
       Native Connector   API Connector   Profile Connector
             │               │               │
             ↓               ↓               ↓
          Service         External API    Web Application

---

5. Connector Manager

The Connector Manager is responsible for:

- Connector registration
- Connector discovery
- Connector lifecycle
- Connector authentication
- Capability discovery
- Health checks
- Credential references
- Connection state
- Connector execution
- Failure isolation

It is the primary control plane for integrations.

---

6. Connector Registry

The registry maintains metadata about available connectors.

Example:

Connector
├── id
├── name
├── version
├── category
├── capabilities
├── authentication_methods
├── configuration_schema
├── status
└── permissions

Example:

id:
slack

name:
Slack

category:
communication

capabilities:
notification
message
interactive_action

---

7. Connector Identity

Every connector instance must have a stable identifier.

Example:

connector_id:
conn_01H...

The connector ID identifies a configured connection, not merely the connector type.

Therefore:

slack

is the connector type.

While:

conn_01ABC

is a user's actual connected Slack instance.

---

8. Connector Type vs Connector Instance

Connector Type
    ↓
Slack

Connector Instance
    ↓
User's connected Slack workspace

This distinction is important for multi-user and multi-tenant deployments.

---

9. Connector Lifecycle

A connector follows:

DISCOVERED
    ↓
CONFIGURED
    ↓
AUTHENTICATING
    ↓
CONNECTED
    ↓
ACTIVE
    ↓
DISCONNECTED

Additional states:

AUTH_REQUIRED
DEGRADED
ERROR
REVOKED

---

10. Connector Capabilities

Connectors expose capabilities instead of requiring Keres to know provider-specific APIs.

Example:

notification
message.send
message.receive
file.upload
file.download
interactive_action
webhook

The Agent Runtime can request:

message.send

without knowing which provider will execute it.

---

11. Capability Discovery

A connector should expose:

capabilities()

Example:

Slack:
├── notification
├── message.send
├── message.receive
└── interactive_action

Email:
├── notification
└── message.send

Webhook:
└── event.send

---

12. Capability-Based Design

Instead of:

if provider == "slack":
    send_slack()

Keres uses:

connector.execute(
    capability="message.send"
)

The Connector Manager resolves the implementation.

---

13. Connector Interface

Conceptually:

Connector
├── metadata()
├── capabilities()
├── configure()
├── connect()
├── disconnect()
├── health_check()
├── execute()
└── status()

Not every connector must implement every optional capability.

---

14. Connector Metadata

Metadata should describe:

name
version
provider
category
description
capabilities
authentication methods
required permissions
supported environments

---

15. Configuration Schema

Connectors should declare their configuration requirements.

Example:

Webhook Connector

URL:
[________________________]

Authentication:
[ None ▼ ]

Secret:
[________________________]

The UI can generate configuration forms from the schema.

---

16. Choices Over Configurations

Keres should avoid forcing normal users to understand connector internals.

Instead of:

oauth_client_id
oauth_client_secret
redirect_uri
scope
token_endpoint

the normal UI should present:

Connect Slack

[ Connect ]

You will be redirected to Slack to authorize Keres.

Technical configuration remains available for CLI and server users.

---

17. Authentication

Connector authentication belongs to the Connector Manager and credential system.

Supported mechanisms may include:

OAuth 2.0
API keys
Bearer tokens
Basic authentication
Signed requests
Service accounts
Local credentials
Browser sessions

---

18. Credential Isolation

Agents must not receive raw connector credentials.

Bad:

Agent
 ↓
Slack token

Good:

Agent
 ↓
Connector capability
 ↓
Connector
 ↓
Credential Store
 ↓
Slack

---

19. Credential References

Internally, connectors should use secure references.

Example:

credential_ref:
secret_01ABC

The connector resolves the credential only when required.

---

20. OAuth

For OAuth-based connectors:

Keres
 ↓
OAuth Authorization
 ↓
Provider
 ↓
Authorization Code
 ↓
Keres
 ↓
Encrypted Credential Store

Tokens should never be exposed to the agent.

---

21. Token Refresh

OAuth connectors should handle token refresh internally.

The agent should not need to know whether:

access_token

has expired.

The connector manages:

refresh_token
access_token
expiration
refresh

---

22. Authentication Failure

If authentication expires:

Connector
 ↓
AUTH_REQUIRED
 ↓
Output System
 ↓
User notification

Example:

"Slack connection needs to be reconnected."

---

23. Connector Health

Every connector should expose health information.

Example:

HEALTHY
DEGRADED
AUTH_REQUIRED
UNAVAILABLE
ERROR

Health checks should not unnecessarily invoke expensive external operations.

---

24. Connector Timeout

Every connector operation should have a timeout.

Conceptually:

execute()
    ↓
timeout
    ↓
operation failed

A connector must not block the Agent Runtime indefinitely.

---

25. Retry Policy

Retryable failures may be retried.

Typical retryable failures:

network timeout
temporary server error
rate limit
temporary unavailable

Non-retryable failures:

invalid credentials
invalid request
permission denied
resource deleted

---

26. Exponential Backoff

Retry behavior should use controlled backoff.

Attempt 1
 ↓
short delay
 ↓
Attempt 2
 ↓
longer delay
 ↓
Attempt 3

Connector-specific limits should be respected.

---

27. Rate Limits

Connectors must expose rate-limit information when available.

Example:

requests_remaining
reset_at
retry_after

The Connector Manager should prevent unnecessary requests when a provider limit is reached.

---

28. Rate-Limit Handling

When rate limited:

Connector
 ↓
RATE_LIMITED
 ↓
Queue operation
 ↓
Wait
 ↓
Retry

The agent should not crash.

---

29. Failure Isolation

Connector failures must be isolated from Keres core.

For example:

Slack Connector FAILED

must not cause:

Agent Runtime FAILED
Browser Runtime FAILED
Scheduler FAILED

---

30. Connector Workers

Heavy or unreliable connectors may run in isolated workers.

Connector Manager
      │
      ├── Worker: Slack
      ├── Worker: Email
      ├── Worker: Webhook
      └── Worker: Profile

Desktop deployments may use local processes where appropriate.

Cloud deployments can use worker pools.

---

31. Synchronous Operations

Some connector operations may be synchronous.

Example:

connector.execute()
 ↓
result

Use this for:

- Small API requests
- Capability checks
- Lightweight reads

---

32. Asynchronous Operations

Long-running operations should be asynchronous.

Example:

Agent
 ↓
Connector request
 ↓
Job queued
 ↓
Connector Worker
 ↓
External Service
 ↓
Result Event

---

33. Connector Jobs

A connector job can contain:

job_id
connector_id
capability
input
priority
created_at
deadline
attempt
status

---

34. Connector Job States

QUEUED
RUNNING
SUCCEEDED
FAILED
RETRYING
CANCELLED
EXPIRED

---

35. Idempotency

Connector operations that can be retried should support idempotency where possible.

Example:

idempotency_key:
execution_123:send_message:456

This prevents duplicate external actions.

---

36. Side-Effect Protection

Operations such as:

send message
create record
charge payment
delete resource

must be treated as side effects.

Keres should distinguish:

READ

from:

WRITE

and:

DESTRUCTIVE

operations.

---

37. Connector Action Classification

Each capability should declare an action class.

READ
WRITE
DESTRUCTIVE
AUTHENTICATION

Example:

message.receive → READ
message.send    → WRITE
message.delete  → DESTRUCTIVE

---

38. Permission Integration

Connector capabilities integrate with:

AGENT_PERMISSIONS.md

Example:

Agent
 ↓
message.send
 ↓
Permission Engine
 ↓
Allowed?
 ↓
Connector

---

39. Human Approval

Sensitive connector actions may require approval.

Agent
 ↓
Connector Action
 ↓
Permission Engine
 ↓
Approval Required
 ↓
HITL
 ↓
Connector

---

40. Connector Policy

Workspace administrators may define policies.

Example:

Allow:
message.receive

Require approval:
message.send

Deny:
message.delete

---

41. Connector Scope

Permissions may be scoped to:

User
Workspace
Agent
Task
Profile
Connector
Capability
Resource

---

42. Resource Scoping

A connector should support resource-level restrictions when possible.

Example:

Slack:
Allowed channel:
#sales

Denied:
#finance

---

43. Output Connectors

Output connectors implement:

notification
message.send
artifact
interactive_action

Examples:

PWA
Email
Slack
Teams
Webhook

They integrate with:

OUTPUT_ARCHITECTURE.md

---

44. Data Connectors

Data connectors provide external data access.

Examples:

Database
Google Sheets
CSV storage
CRM
Cloud storage

Possible capabilities:

data.read
data.write
file.upload
file.download

---

45. Communication Connectors

Communication connectors provide:

message.send
message.receive
thread.read
attachment.send

The provider-specific implementation remains hidden behind the connector interface.

---

46. Storage Connectors

Storage connectors may provide:

file.upload
file.download
file.list
file.delete

Examples:

Object storage
Cloud drives
Network storage

---

47. Browser-Based Connectors

Some services may not have a suitable API.

Keres can provide a browser-based connector.

Connector
 ↓
Profile Runtime
 ↓
Browser
 ↓
Web Application

This is called a:

Profile Connector

---

48. Profile Connector

A Profile Connector uses a dedicated Keres browser profile to interact with a web service.

Example:

Notification Profile
 ↓
Logged-in web application
 ↓
Agent-controlled browser interaction

---

49. Profile Connector Isolation

Profile connectors must not reuse ordinary work profiles by default.

Work Profiles
├── Client A
├── Client B

Connector Profiles
├── Slack Notifications
├── Operations Dashboard
└── Support Inbox

---

50. Why Profile Connectors Exist

They provide a fallback when:

No suitable API
API unavailable
API insufficient
User explicitly prefers browser workflow

They should not automatically replace official APIs.

---

51. API First

Keres should generally prefer:

Native Integration
        ↓
Official API
        ↓
Webhook
        ↓
Browser/Profile Connector

The appropriate order depends on the service and required capability.

---

52. Browser Connector Risks

Profile connectors introduce additional risks:

UI changes
Session expiration
Authentication challenges
Browser failures
Provider policy changes

They therefore require additional health monitoring.

---

53. Connector Discovery

The Keres UI may display available connectors:

┌────────────────────────────────────┐
│ CONNECT A SERVICE                  │
│                                    │
│ Slack              [ Connect ]     │
│ Email              [ Connect ]     │
│ Webhook             [ Add ]        │
│ Google Drive       [ Connect ]     │
│ Browser Profile    [ Create ]      │
└────────────────────────────────────┘

---

54. Connector Marketplace

A future Keres ecosystem may support third-party connectors.

Keres Connector Marketplace
├── Official
├── Community
└── Private

Third-party connectors must be treated as untrusted software.

---

55. Plugin Boundary

Third-party connectors should not receive unrestricted access to Keres internals.

Their access should be limited to declared capabilities.

Connector
 ↓
Capability API
 ↓
Keres

rather than:

Connector
 ↓
Entire Keres Runtime

---

56. Connector Manifest

A connector package may declare:

name
version
author
category
capabilities
permissions
authentication
configuration
runtime_requirements

Example:

Connector:
Acme CRM

Capabilities:
crm.read
crm.contact.create

Permissions:
network
credential_store

---

57. Connector Permissions

A connector may request:

NETWORK
CREDENTIALS
FILES
BROWSER
WEBHOOK
LOCAL_STORAGE

Permissions should be explicit.

---

58. Least Privilege

A connector receives only the permissions required for its declared capabilities.

Example:

Webhook Connector

should not automatically receive:

BROWSER
FILESYSTEM

access.

---

59. Connector Sandboxing

Third-party connectors should ideally run in an isolated process or sandbox.

Keres Core
   │
   ↓
Connector IPC
   │
   ↓
Connector Sandbox

---

60. Connector IPC

For isolated connectors, communication can use:

IPC
Unix socket
Named pipe
Local HTTP
gRPC

The exact mechanism depends on deployment.

---

61. Desktop Connector Runtime

On desktop:

Keres Desktop
     │
     ↓
Connector Manager
     │
     ↓
Local Connector Worker

---

62. Cloud Connector Runtime

On cloud:

Keres Server
     │
     ↓
Connector Queue
     │
     ↓
Connector Worker
     │
     ↓
External Service

---

63. CLI Connector Runtime

The CLI can use the same connector subsystem.

keres
 ↓
Connector Manager
 ↓
Connector

This prevents CLI from becoming a separate integration ecosystem.

---

64. Connector Configuration Portability

Connector configuration should be exportable where safe.

However, credentials should not automatically be exported.

Export:

connector type
configuration
routing
capabilities

Do not export:

access tokens
refresh tokens
passwords
private keys

unless the user explicitly chooses a secure credential migration process.

---

65. Connector Migration

A user may move:

Desktop
 ↓
Cloud CLI

The connector configuration can be restored.

The credentials should require:

secure credential migration

or:

reauthentication

depending on the connector.

---

66. Connector Backup

A connector backup may contain:

connector definitions
configuration
routing rules
metadata

Credentials should be separately encrypted.

---

67. Connector Restore

After restore:

Connector
 ↓
AUTH_REQUIRED

may be preferable to automatically importing credentials.

The user can then reconnect securely.

---

68. Connector Versioning

Connectors should have versions.

Example:

slack@1.4

This allows Keres to manage compatibility.

---

69. API Versioning

Provider APIs can change independently from Keres.

Connector implementations should isolate provider API changes.

Keres Capability
       ↓
Connector Adapter
       ↓
Provider API vX

---

70. Compatibility

A connector should declare compatibility with:

Keres version
Operating system
Deployment mode
Provider API version

---

71. Connector Updates

Connector updates should be independently deployable where architecture permits.

A provider API change should not require a complete Keres release.

---

72. Connector Health Monitoring

Keres should monitor:

authentication status
request success rate
latency
rate limits
recent failures
provider availability

---

73. Connector Logs

Logs should include:

connector_id
operation
capability
duration
status
error_code
request_id

Sensitive credentials must never appear in logs.

---

74. Connector Audit

Security-sensitive connector actions should be recorded.

Example:

User:
user_123

Agent:
agent_456

Connector:
conn_789

Capability:
message.send

Result:
success

This integrates with:

AGENT_AUDIT_ARCHITECTURE.md

---

75. Connector Errors

Errors should use normalized Keres error categories.

Examples:

AUTH_REQUIRED
PERMISSION_DENIED
RATE_LIMITED
NETWORK_ERROR
TIMEOUT
INVALID_REQUEST
NOT_FOUND
PROVIDER_ERROR
CONNECTOR_ERROR

Provider-specific errors can remain inside diagnostic metadata.

---

76. Error Translation

Example:

Provider:
HTTP 429

Keres:
RATE_LIMITED

The agent should receive the normalized error.

---

77. Agent-Facing Error

The agent should see:

RATE_LIMITED
retry_after: 60

rather than:

HTTP 429 from provider XYZ

unless detailed diagnostics are required.

---

78. Connector Events

Connectors can emit events:

connector.connected
connector.disconnected
connector.auth_required
connector.rate_limited
connector.failed
connector.recovered

These events enter the normal Keres event architecture.

---

79. Connector Recovery

After a failure:

FAILED
 ↓
Health Check
 ↓
Recovered
 ↓
ACTIVE

Keres can notify the user if the outage was significant.

---

80. Dead-Letter Queue

Operations that cannot be delivered after retries should enter a dead-letter state.

Job
 ↓
Retry
 ↓
Retry
 ↓
Retry
 ↓
DEAD_LETTER

The user or administrator can inspect and retry it manually.

---

81. Connector Replay

Safe operations may be replayed.

Example:

Webhook delivery

Unsafe operations should require explicit confirmation.

Example:

message.send

because replaying it could create duplicate side effects.

---

82. Connector Testing

Each connector should have:

Unit tests
Authentication tests
Capability tests
Failure tests
Rate-limit tests
Timeout tests
Security tests

---

83. Connector Contract Tests

All connectors must satisfy a common contract.

Example:

connect()
status()
health_check()
capabilities()
execute()
disconnect()

Contract tests ensure consistency.

---

84. Mock Connectors

Keres should provide mock connectors for testing.

Example:

Mock Notification Connector
Mock Storage Connector
Mock Webhook Connector

This allows Agent Runtime tests without external services.

---

85. Development Connector

A development environment may provide:

Console Connector

which simply prints events.

Example:

[CONNECTOR]
task.completed

---

86. Connector Observability

The UI should provide:

Connector
Status
Last successful operation
Last failure
Latency
Rate limit
Authentication

---

87. Connector Detail View

Example:

┌─────────────────────────────────────┐
│ Slack                               │
│                                     │
│ Status: ● Connected                 │
│ Last used: 2 minutes ago            │
│ Requests: 124                       │
│ Failures: 1                         │
│                                     │
│ Capabilities                        │
│ ✓ notification                      │
│ ✓ message.send                      │
│ ✓ message.receive                   │
│                                     │
│ [ Test ] [ Reconnect ] [ Disconnect ]│
└─────────────────────────────────────┘

---

88. Connector Test

The user should be able to test a connection without invoking an agent.

Example:

[ Test Connection ]

Result:

✓ Connection successful

---

89. Connector Ownership

Every connector instance must belong to:

User
Workspace
Tenant

depending on deployment.

---

90. Shared Connectors

Enterprise workspaces may allow shared connectors.

Example:

Workspace:
Sales

Connector:
Company Slack

Accessible by:
Sales agents
Sales managers

Access remains permission-controlled.

---

91. Personal Connectors

Users can also have private connectors.

Example:

Halabi's Email

An organization-wide agent cannot access it unless explicitly authorized.

---

92. Tenant Isolation

Connector credentials and data must remain isolated:

Tenant A
 ├── Connectors
 └── Credentials

Tenant B
 ├── Connectors
 └── Credentials

No cross-tenant connector lookup should be possible.

---

93. Connector Routing

The Output Router can select connectors based on:

event
workspace
user
agent
task
priority
connector health

Example:

Critical Event
 ↓
Workspace Policy
 ↓
Keres PWA + Email

---

94. Connector Selection for Agents

An agent should request a capability:

notification.send

The permission and routing systems decide:

Which connector?
Which destination?
Which credentials?

---

95. Agent Does Not Choose Credentials

Avoid:

Agent:
"Use Slack token A."

Instead:

Agent:
"Send notification."

Policy:
Use connector conn_123.

---

96. Connector Selection Priority

Possible selection order:

Task-specific connector
        ↓
Agent connector
        ↓
Workspace connector
        ↓
User connector
        ↓
Default connector

The exact precedence must be deterministic.

---

97. Connector Defaults

A workspace may define:

Default Notification:
Keres PWA

Default Storage:
Company Drive

Agents inherit these defaults unless policy overrides them.

---

98. Connector Context

A connector operation should receive only the context required.

Example:

connector.execute(
    capability="message.send",
    destination="channel_123",
    payload={...}
)

Do not pass the entire agent context.

---

99. Context Minimization

The connector should not automatically receive:

browser cookies
profile data
full conversation history
agent memory

unless its declared capability explicitly requires them.

---

100. Connector Security Boundary

             KERES CORE
                 │
          Capability API
                 │
        ┌────────┴────────┐
        ↓                 ↓
 Trusted Connector    External Connector
        │                 │
        ↓                 ↓
 Provider API       Provider/Web App

Every external interaction crosses an explicit boundary.

---

101. Connector Architecture With Agent

The complete architecture becomes:

                      SCHEDULER
                          │
                          ↓
                       TASK
                          │
                          ↓
                        AGENT
                          │
             ┌────────────┼────────────┐
             ↓            ↓            ↓
          Browser      Memory       Connector
             │                         │
             ↓                         ↓
          Profile                Connector Manager
                                       │
                                ┌──────┼──────┐
                                ↓      ↓      ↓
                               API    PWA   Profile
                                │      │      │
                                ↓      ↓      ↓
                            External Services

---

102. Connector and Output Architecture

Agent
 ↓
Output Event
 ↓
Output Router
 ↓
Connector Manager
 ↓
Connector
 ↓
Destination

"OUTPUT_ARCHITECTURE.md" defines what should be delivered.

"CONNECTOR_ARCHITECTURE.md" defines how Keres connects to the destination.

---

103. Connector and Browser Architecture

Agent
 ↓
Capability
 ↓
Connector
 ↓
Profile Connector
 ↓
Profile Runtime
 ↓
Chromium / Gecko
 ↓
Web Application

The Browser Runtime remains responsible for browser execution.

The Connector remains responsible for integration semantics.

---

104. Connector and Profile Portability

Profile-based connectors may be portable between:

Desktop
CLI
Cloud

provided that:

profile
browser engine
credentials
connector configuration

are compatible with the target environment.

---

105. Connector and Cloud

Cloud Keres should use connector workers:

API Server
 ↓
Connector Queue
 ↓
Worker
 ↓
External Service

This prevents external service latency from blocking API requests.

---

106. Connector and CLI

The CLI exposes connector management:

keres connectors list
keres connectors status
keres connectors connect
keres connectors disconnect
keres connectors test

---

107. Connector and Desktop

The desktop UI provides:

Connect
Disconnect
Reconnect
Test
Configure
View permissions
View health

---

108. Connector and PWA

The PWA can provide remote connector management when authorized.

For example:

Cloud Keres
 ↓
PWA
 ↓
Connect Email

The actual credential exchange remains server-side.

---

109. Connector API

Conceptual API:

GET    /connectors
POST   /connectors
GET    /connectors/{id}
DELETE /connectors/{id}

POST   /connectors/{id}/connect
POST   /connectors/{id}/disconnect
POST   /connectors/{id}/test

GET    /connectors/{id}/capabilities
GET    /connectors/{id}/health

---

110. Connector Security

Every connector API operation must verify:

authentication
authorization
tenant
workspace
connector ownership
capability permissions

---

111. Secret Handling

Secrets must:

Never appear in UI logs
Never appear in agent prompts
Never appear in standard logs
Never be serialized into task outputs
Never be included in backups by default

---

112. Connector Deletion

When deleting a connector:

Connector
 ↓
Disable
 ↓
Revoke/clear credentials
 ↓
Cancel pending operations
 ↓
Remove configuration

Historical events should remain according to retention policy.

---

113. Connector Deactivation

Temporary deactivation should preserve configuration:

ACTIVE
 ↓
DISABLED

Re-enabling should not necessarily require reconfiguration.

---

114. Connector Migration

Connector implementations can migrate configuration schemas.

Example:

Connector v1
 ↓
Migration
 ↓
Connector v2

Migration should be explicit and testable.

---

115. Connector Compatibility

The Connector Manager should reject incompatible connectors before activation.

Example:

Connector requires:
Keres >= 2.0

Installed:
Keres 1.8

Result:
INCOMPATIBLE

---

116. Connector Updates

Connector updates should preserve:

connector_id
configuration
routing rules
permissions

while updating the implementation.

---

117. Connector Rollback

If an update fails:

New Version
 ↓
Health Check Failed
 ↓
Rollback
 ↓
Previous Version

---

118. Connector Security Updates

Security-critical connector updates may require immediate installation.

Keres should clearly communicate:

Security update required

rather than silently breaking integrations.

---

119. Connector Marketplace Security

Third-party connectors should display:

Publisher
Version
Permissions
Capabilities
Source
Verification status

before installation.

---

120. Trusted Connectors

Keres may distinguish:

Official
Verified
Community
Private
Unknown

Third-party trust status must never imply that Keres guarantees the connector's behavior.

---

121. Connector Approval

Enterprise administrators may require approval before installing third-party connectors.

User requests connector
 ↓
Admin approval
 ↓
Installation

---

122. Private Connectors

Organizations can deploy internal connectors without publishing them publicly.

Example:

Company CRM Connector

available only to:

Company Tenant

---

123. Connector SDK

A future Connector SDK should provide:

Connector interface
Authentication helpers
Capability registration
Configuration schema
Logging
Health checks
Error normalization
Testing utilities

---

124. SDK Goal

Developers should be able to build:

CustomConnector

without modifying:

Agent Runtime
Scheduler
Browser Runtime
Output Router

---

125. Example Custom Connector

Conceptually:

class CRMConnector:

    capabilities():
        return [
            "crm.contact.read",
            "crm.contact.create"
        ]

    execute(capability, input):
        ...

The implementation details remain isolated.

---

126. Connector Contract

Every connector must satisfy:

1. Stable identity
2. Explicit capabilities
3. Explicit permissions
4. Secure authentication
5. Health reporting
6. Timeout handling
7. Error normalization
8. Audit integration
9. Credential isolation
10. Failure isolation

---

127. Core Invariants

The connector architecture must maintain:

1. Agents never depend directly on providers.

2. Provider-specific code lives inside connectors.

3. Credentials never belong to agents.

4. Connector failures cannot crash Keres core.

5. Every connector declares its capabilities.

6. Sensitive capabilities require explicit permissions.

7. Side effects must be distinguishable from reads.

8. Retryable operations must be safely retryable.

9. External APIs are treated as untrusted boundaries.

10. Browser-based connectors are isolated from normal work profiles.

11. Official APIs are preferred where appropriate.

12. Connector configuration is separate from credentials.

13. Connector instances have stable IDs.

14. Connector operations are auditable.

15. Multi-tenant connector data is isolated.

16. Third-party connectors are sandboxed where practical.

17. New connectors must not require Agent Runtime changes.

18. Desktop, CLI, and Cloud use the same connector abstraction.

19. Connector health is independently observable.

20. Output delivery remains independent from agent execution.

---

128. Final Architecture

                         ┌──────────────────────┐
                         │      KERES CORE      │
                         └──────────┬───────────┘
                                    │
                          Capability Interface
                                    │
                                    ↓
                         ┌──────────────────────┐
                         │  CONNECTOR MANAGER   │
                         └──────────┬───────────┘
                                    │
                          ┌─────────┴─────────┐
                          ↓                   ↓
                  Connector Registry     Credential Store
                          │
          ┌───────────────┼────────────────┐
          ↓               ↓                ↓
     API Connector   Output Connector   Profile Connector
          │               │                │
          ↓               ↓                ↓
     Provider API      PWA/Email/etc.   Profile Runtime
                                             │
                                      ┌──────┴──────┐
                                      ↓             ↓
                                  Chromium       Gecko
                                      │             │
                                      └──────┬──────┘
                                             ↓
                                      Web Application

---

129. Final Design Principle

The connector layer should make Keres provider-independent.

Keres should know:

"I need to send a notification."

"I need to read contacts."

"I need to upload a file."

"I need to request an approval."

"I need to send a message."

Keres should not need to know:

"How does Slack do it?"

"How does this CRM authenticate?"

"Which API version does the provider use?"

"Where is the user's token?"

"How does the website's UI work?"

Those concerns belong inside the connector.

The resulting architecture is:

                 KERES
                   │
                   ↓
             CAPABILITY
                   │
                   ↓
             CONNECTOR
                   │
        ┌──────────┼──────────┐
        ↓          ↓          ↓
       API       WEBHOOK    PROFILE
        │          │          │
        └──────────┼──────────┘
                   ↓
            EXTERNAL SERVICE

This gives Keres one stable integration architecture across Desktop, PWA, CLI, Cloud, autonomous agents, notifications, data access, and browser-based services, while keeping external-service complexity outside the core platform.