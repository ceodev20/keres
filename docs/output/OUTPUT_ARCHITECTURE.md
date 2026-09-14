OUTPUT_ARCHITECTURE.md

Project: Keres Browser
Scope: Agent Output & Notification Architecture
Status: Partially Implemented (Stage 25: task-result delivery through Composio with decoupled delivery records/retries/events; PWA push, digests, notification profiles deferred)
Version: 1.0

---

1. Purpose

"OUTPUT_ARCHITECTURE.md" defines how Keres delivers information produced by autonomous agents to users and external systems.

Keres agents may produce:

- Task completion summaries
- Notifications
- Approval requests
- Human-intervention requests
- Errors
- Warnings
- Reports
- Generated files
- Browser artifacts
- Structured data
- Execution events

The output architecture separates agent execution from output delivery.

The agent should never need to know whether the user receives a notification through:

- Keres PWA
- Keres Desktop
- Keres CLI
- Email
- Slack
- Microsoft Teams
- Webhook
- Another Keres profile
- Future connectors

The agent produces an event.

Keres decides where and how that event is delivered.

---

2. Core Principle

Agent
  ↓
Output Event
  ↓
Output Router
  ↓
Connector
  ↓
Destination

The agent should not contain connector-specific logic.

Bad:

Agent
 ├── send_slack()
 ├── send_email()
 ├── send_teams()
 └── send_webhook()

Good:

Agent
  ↓
Output Event
  ↓
Output Router
  ├── Keres PWA
  ├── Email
  ├── Slack
  ├── Webhook
  └── Keres Profile

---

3. Design Goals

The output system must provide:

1. Reliable delivery
2. Multiple destinations
3. User-configurable routing
4. Clear notification priority
5. Structured events
6. Human-readable summaries
7. Machine-readable payloads
8. Retry handling
9. Delivery tracking
10. Connector isolation
11. Security
12. Auditability
13. Offline resilience
14. Multi-user support
15. Future connector extensibility

---

4. Output Architecture

                         AGENT
                           │
                           ↓
                    Output Generator
                           │
                           ↓
                    Output Event Bus
                           │
                           ↓
                    Output Router
                           │
              ┌────────────┼────────────┐
              ↓            ↓            ↓
          Notification   Artifact      Event
              │            │            │
              ↓            ↓            ↓
        Connector Layer   Storage     Webhooks
              │
      ┌───────┼────────┬──────────┐
      ↓       ↓        ↓          ↓
    PWA     Desktop   Email    External
                                Connectors

---

5. Output Types

Keres should distinguish several output classes.

5.1 Notification

Short information intended for humans.

Example:

Keres completed your 9:00 AM prospect follow-up.

5.2 Approval Request

Requires a human decision.

The agent wants to send a message to John.

5.3 Human Intervention

The agent cannot safely continue.

Human action required: the website requested verification.

5.4 Execution Event

Machine-readable state change.

execution.completed

5.5 Artifact

A file or generated result.

Examples:

report.csv
contacts.json
screenshot.png
invoice.pdf

5.6 Summary

A human-readable result of a completed task.

5.7 Error

A failure that requires attention.

---

6. Output Event

All outputs should use a common event envelope.

Conceptually:

OutputEvent
├── id
├── type
├── severity
├── workspace_id
├── task_id
├── execution_id
├── agent_id
├── profile_id
├── user_id
├── title
├── summary
├── payload
├── artifacts
├── created_at
└── expires_at

---

7. Event Type

Examples:

task.started
task.completed
task.failed

approval.requested
approval.approved
approval.rejected

human.intervention_required
human.takeover_started
human.takeover_finished

agent.warning
agent.error

artifact.created

schedule.missed
schedule.completed

---

8. Severity

Supported levels:

INFO
SUCCESS
WARNING
ERROR
CRITICAL

Severity determines default notification behavior.

---

9. Priority

Severity and priority are separate.

For example:

Severity:
INFO

Priority:
HIGH

A routine informational event may still be important to the user.

Priority:

LOW
NORMAL
HIGH
URGENT

---

10. Output Routing

Each event enters the Output Router.

Output Event
     ↓
Routing Rules
     ↓
Destination Selection

Example:

task.completed
     ↓
PWA

while:

approval.requested
     ↓
PWA
     ↓
Desktop
     ↓
Mobile notification

---

11. Routing Rules

A routing rule can consider:

event_type
severity
priority
workspace
task
agent
profile
user
time
connector availability

---

12. Example Routing Policy

task.completed:
    PWA

task.failed:
    PWA + Email

approval.requested:
    PWA + Desktop

critical:
    PWA + Email + Webhook

---

13. User-Friendly Configuration

Normal users should not configure routing using raw JSON.

Instead:

┌──────────────────────────────────────────────┐
│ NOTIFICATIONS                                │
│                                              │
│ Task completed       [ Keres App       ▼ ]   │
│ Needs approval       [ Keres App       ▼ ]   │
│ Task failed          [ Keres + Email   ▼ ]   │
│ Critical alerts      [ All channels     ▼ ]   │
│                                              │
│ [ Save ]                                     │
└──────────────────────────────────────────────┘

---

14. Choices Over Configurations

Keres should prefer simple choices.

Instead of:

retry_count
backoff_factor
priority_threshold
routing_expression
connector_filter

the user sees:

Where should I notify you?

● Keres
○ Email
○ Slack
○ Multiple

Advanced settings remain available for technical users.

---

15. Output Destinations

The architecture supports:

Keres PWA
Keres Desktop
Keres CLI
Email
Slack
Microsoft Teams
Webhook
Keres Notification Profile
Future connectors

---

16. Keres PWA

The PWA should be the primary universal notification destination.

Advantages:

- Works across operating systems
- Works on mobile
- No native app installation required
- Can support push notifications
- Centralized notification history
- Can provide approval UI

---

17. Desktop Application

The desktop application can provide:

Native notifications
In-app notification center
Approval dialogs
Execution monitoring
Browser takeover

---

18. CLI

The CLI is primarily intended for technical users and cloud deployments.

Example:

$ keres tasks status

Prospect Follow-up
Status: Completed
Messages sent: 12

For notifications:

$ keres events follow

The CLI may stream events:

[09:00] task.started
[09:01] agent.browser_opened
[09:03] approval.requested
[09:05] approval.approved
[09:06] task.completed

---

19. Email

Email is useful for:

- Reports
- Errors
- Daily summaries
- Critical alerts
- Long-form results

Email should not necessarily be the fastest channel for interactive approvals.

---

20. External Connectors

Keres can support connectors through a common interface.

Conceptually:

OutputConnector
├── send()
├── validate()
├── health_check()
├── capabilities()
└── disconnect()

---

21. Connector Capabilities

A connector declares what it supports.

Example:

Connector:
Keres PWA

Capabilities:
notification
approval
interactive_action
artifact

Another connector:

Email

Capabilities:
notification
artifact

---

22. Interactive Connectors

Some connectors may support interactive actions.

For example:

Approval Request

[Approve]
[Reject]
[Review]

However, the connector must authenticate the user against Keres before accepting the decision.

---

23. Notification Profile

Keres should support the concept of a dedicated notification profile.

Example:

Profile:
Keres Alerts

Purpose:
Receive agent notifications

Logged-in application:
Slack

The profile acts as a browser-based delivery endpoint.

---

24. Notification Profile Architecture

Agent
 ↓
Output Event
 ↓
Output Router
 ↓
Notification Profile
 ↓
Browser Session
 ↓
Web Application
 ↓
Notification

This allows Keres to support web-based services without requiring a native API integration for every destination.

---

25. Notification Profiles Are Optional

The connector architecture should remain preferred when a proper API exists.

Use:

Official Connector/API

when available.

Use:

Notification Profile

when a web interface is the practical delivery mechanism.

---

26. Notification Profile Isolation

Notification profiles must remain separate from work profiles.

Example:

Work Profiles
├── Client A
├── Client B
└── Client C

Notification Profiles
├── Keres Alerts
└── Operations Alerts

This prevents accidental cross-account behavior.

---

27. Output Does Not Control Browser Profiles

The Output system should not directly manipulate ordinary browser profiles.

Instead:

Output System
 ↓
Profile Runtime Interface

when a notification profile is used.

---

28. Connector Selection

The router can select connectors based on:

Event Type
Severity
User Preference
Task Preference
Workspace Policy
Connector Health

---

29. Connector Priority

A user may configure:

Primary:
Keres PWA

Secondary:
Email

If the primary channel fails:

PWA failed
 ↓
Email fallback

---

30. Fallback Policy

Possible strategies:

NO_FALLBACK
TRY_NEXT
RETRY_PRIMARY
ESCALATE

Default should depend on event severity.

---

31. Critical Notification

For critical events:

Primary:
PWA

Secondary:
Email

Escalation:
Webhook

---

32. Notification Deduplication

Agents can produce duplicate events.

Keres should prevent notification spam.

Example:

task.failed
task.failed
task.failed

may become:

Task failed repeatedly.
3 failures detected.

---

33. Deduplication Key

Events can provide:

deduplication_key

Example:

task:123:failure

The router can use this to collapse duplicate notifications.

---

34. Notification Grouping

Related events can be grouped.

Example:

Agent Activity

12 pages visited
43 records collected
3 warnings
1 approval required

instead of sending dozens of notifications.

---

35. Notification Frequency

Users can choose:

Instant
Hourly summary
Daily summary
Only important

---

36. Approval Exception

Approval requests should normally bypass digest mode.

Example:

Notification mode:
Daily summary

Approval request:
Immediate

because waiting for a daily digest could block an agent indefinitely.

---

37. Quiet Hours

Users can configure:

Quiet Hours:
22:00–07:00

During quiet hours:

INFO:
Digest

WARNING:
Delayed notification

CRITICAL:
Immediate

Approval behavior should follow the task policy.

---

38. Notification Preferences

Preferences can exist at:

User
Workspace
Task
Agent
Event Type

The most restrictive applicable policy should win for security-sensitive events.

---

39. Output Templates

Keres can transform structured events into human-readable messages.

Example event:

task.completed

Rendered:

Your prospect follow-up completed.

12 conversations checked.
3 new replies found.
2 responses sent.
1 conversation needs review.

---

40. Agent Summary

The agent can produce a summary, but Keres should retain structured facts separately.

Bad:

"Everything went well."

Good:

status:
completed

messages_checked:
12

messages_sent:
2

needs_review:
1

Then:

Summary:
"Checked 12 conversations..."

---

41. Structured Output

Tasks may define an expected output schema.

Example:

{
  "contacts_found": 42,
  "qualified": 11,
  "needs_review": 2
}

The Output system can render this differently for:

PWA
CLI
Email
Webhook

---

42. Artifact Handling

Large outputs should not be embedded inside notifications.

Instead:

Notification
 ↓
"Report generated"
 ↓
[Open Report]

The artifact remains in secure storage.

---

43. Artifact Reference

An output event may contain:

artifacts:
[
    {
        id,
        name,
        type,
        size,
        storage_reference
    }
]

---

44. Artifact Security

Artifact access must verify:

User
Workspace
Task
Permission
Expiration

---

45. Artifact Expiration

Temporary artifacts may have:

expires_at

After expiration:

Download unavailable

unless the user explicitly saved the artifact.

---

46. Large Output

A task that produces 100,000 records should not send:

100,000 records

through a notification connector.

Instead:

Task completed.

100,000 records generated.

[Open Dataset]

---

47. Output Storage

The architecture should separate:

Event Store
Artifact Store
Notification Store

---

48. Event Store

Stores:

What happened?

Example:

task.completed

---

49. Notification Store

Stores:

What was delivered?
Where?
When?

Example:

PWA
Delivered
09:05

---

50. Artifact Store

Stores:

What was produced?

Example:

prospects.csv

---

51. Delivery Record

Each delivery should have a record.

Delivery
├── id
├── event_id
├── connector_id
├── destination
├── status
├── attempts
├── created_at
├── delivered_at
└── error

---

52. Delivery States

PENDING
PROCESSING
DELIVERED
FAILED
RETRYING
EXPIRED
CANCELLED

---

53. Delivery Is Separate From Event State

A task can be:

COMPLETED

even if:

Email notification:
FAILED

The task result should not be rewritten because notification delivery failed.

---

54. Notification Retry

Retryable failures should use backoff.

Conceptually:

Attempt 1
 ↓
Failure
 ↓
Wait
 ↓
Attempt 2
 ↓
Failure
 ↓
Wait longer
 ↓
Attempt 3

---

55. Non-Retryable Failure

Examples:

Invalid destination
Unauthorized connector
Deleted account
Malformed configuration

These should fail immediately or require user intervention.

---

56. Connector Health

Keres should track connector health.

HEALTHY
DEGRADED
AUTH_REQUIRED
DISCONNECTED
FAILED

---

57. Connector Authentication

Credentials should be handled by the authentication/secret-management architecture.

The Output system should receive a secure connector reference rather than exposing raw credentials to agents.

---

58. Agent Isolation

An agent should never receive:

Slack token
Email password
Webhook secret

unless explicitly required by a secure connector operation.

The connector owns the credential.

---

59. Webhook Connector

Webhooks provide machine-to-machine delivery.

Example:

Keres
 ↓
POST /events

Payload:

{
  "event": "task.completed",
  "execution_id": "..."
}

---

60. Webhook Security

Supported mechanisms may include:

HTTPS
Authentication
Signed payload
Timestamp
Replay protection

---

61. Webhook Retry

Failed webhook delivery should support:

retry
backoff
dead-letter state

---

62. Webhook Idempotency

Events should include an immutable event ID.

The receiving system can use:

event_id

to prevent duplicate processing.

---

63. Output API

The server may expose:

GET /events
GET /notifications
GET /notifications/{id}
GET /deliveries

and configuration endpoints for authorized users.

---

64. Event Streaming

Technical users may subscribe to:

WebSocket
SSE
CLI stream

for real-time execution events.

---

65. PWA Realtime

The PWA can receive real-time events:

Agent
 ↓
Server
 ↓
Realtime channel
 ↓
PWA

This allows:

"Agent completed task."

to appear immediately.

---

66. Push Notifications

Where supported, Keres PWA can use browser push notifications.

The notification service remains separate from the event store.

---

67. Push Failure

If push fails:

Notification remains unread.

The user sees it when opening Keres.

---

68. Notification Center

Keres should maintain a central notification center.

Example:

┌─────────────────────────────────────┐
│ Notifications                       │
│                                     │
│ ● Approval required                 │
│   Prospect reply needs review       │
│                                     │
│ ✓ Task completed                    │
│   12 prospects processed             │
│                                     │
│ ⚠ Task warning                     │
│   2 records could not be processed  │
└─────────────────────────────────────┘

---

69. Read State

Notifications may have:

UNREAD
READ
ARCHIVED

Read state belongs to the user.

---

70. Multi-User Notifications

A workspace may contain:

Owner
Manager
Employee

An event can be routed to specific users.

Example:

approval.requested
 ↓
Manager

while:

task.completed
 ↓
Task owner

---

71. Notification Audience

An event can target:

user
role
workspace
team

---

72. Sensitive Notifications

Some events should not be broadcast to an entire workspace.

Example:

Credential warning

should be limited to authorized administrators.

---

73. Tenant Isolation

For multi-tenant Keres deployments:

Tenant A
 ├── Events
 ├── Notifications
 └── Connectors

Tenant B
 ├── Events
 ├── Notifications
 └── Connectors

Data must never cross tenant boundaries.

---

74. Cloud Architecture

In cloud deployments:

Agent Worker
      ↓
Event Bus
      ↓
Output Service
      ↓
Connector Workers

This allows output delivery to scale independently from agent execution.

---

75. Desktop Architecture

On desktop:

Agent Runtime
 ↓
Local Event Bus
 ↓
Output Router
 ↓
Local Notifications

Cloud synchronization can optionally forward selected events.

---

76. CLI Architecture

For CLI deployments:

Agent Runtime
 ↓
Output Router
 ↓
Terminal

and optionally:

 ↓
Webhook
 ↓
Email

---

77. Local-First Operation

Keres Desktop should remain functional when offline.

Events should be stored locally:

Agent
 ↓
Local Event Store
 ↓
Local Notification Center

When connectivity returns:

Sync
 ↓
Cloud

where configured.

---

78. Synchronization

Synchronization must avoid duplicates.

Use:

event_id
delivery_id

as stable identifiers.

---

79. Conflict Handling

If a notification is marked read on one device:

Desktop:
READ

and unread on another:

Phone:
UNREAD

the synchronization system should resolve the conflict deterministically.

Recommended:

latest valid state wins

with server authority where cloud sync is enabled.

---

80. Output Ordering

Events from the same execution should preserve logical order.

Example:

task.started
approval.requested
approval.approved
task.completed

Ordering can use:

sequence_number

in addition to timestamps.

---

81. Event Immutability

Once emitted, an event should not be rewritten.

Corrections should create a new event.

Example:

task.completed
 ↓
task.corrected

---

82. Event Correlation

Events should include:

correlation_id

allowing users to trace:

Task
 ↓
Execution
 ↓
Agent
 ↓
Browser session
 ↓
Output

---

83. Observability

Output delivery should be observable through:

logs
metrics
traces
delivery records

---

84. Output Metrics

Track:

events_created
notifications_sent
notifications_failed
delivery_latency
connector_failures
approval_notifications
push_failures
webhook_failures

---

85. Output Latency

Important metric:

delivery_latency =
delivered_at - created_at

Critical alerts should have low latency.

---

86. Notification Spam Protection

Keres should protect users from:

100 notifications

for one execution.

Possible mechanisms:

Deduplication
Grouping
Digest
Rate limits
Severity filtering

---

87. Rate Limiting

Connectors should have configurable rate limits.

Example:

Email:
100/hour

The Output Router should respect connector limits.

---

88. Connector Backpressure

If a connector is overloaded:

Output Router
 ↓
Queue
 ↓
Connector Worker

rather than blocking the agent.

---

89. Agent Independence

The agent should not wait for a normal notification to be delivered.

Bad:

Agent
 ↓
Send email
 ↓
Wait for email
 ↓
Continue

Good:

Agent
 ↓
Emit event
 ↓
Continue

The Output system handles delivery asynchronously.

---

90. Exceptions

Some events are intentionally synchronous.

Example:

Approval

The agent must wait for the human decision.

But this is because the execution policy requires authorization, not because the notification connector is slow.

---

91. Approval Architecture

Agent
 ↓
Approval Engine
 ↓
Approval Request
 ↓
Output Router
 ↓
Notification
 ↓
Human
 ↓
Approval Engine
 ↓
Execution

The approval engine remains the authoritative state machine.

---

92. Output and HITL

"OUTPUT_ARCHITECTURE.md" integrates with:

HUMAN_IN_THE_LOOP.md

HITL determines:

"What does the human need to decide?"

Output determines:

"How does the human hear about it?"

---

93. Output and Agent Audit

"AGENT_AUDIT_ARCHITECTURE.md" records:

What happened.

Output records:

Where the information was delivered.

These should remain separate.

---

94. Output and Permissions

The Output system must enforce authorization before revealing sensitive events.

Example:

User A:
Can see task result.

User B:
Cannot see task result.

---

95. Output and Profile Architecture

A notification profile is still a Keres-managed browser profile.

It should inherit:

Profile isolation
Credential protection
Storage policy
Session lifecycle

from the profile architecture.

---

96. Connector Abstraction

The connector layer should provide a stable interface.

OutputRouter
      │
      ↓
ConnectorManager
      │
      ├── PWAConnector
      ├── DesktopConnector
      ├── EmailConnector
      ├── WebhookConnector
      ├── SlackConnector
      └── ProfileConnector

---

97. Adding a New Connector

Adding a connector should not require modifying the Agent Runtime.

Process:

Implement connector
 ↓
Register capabilities
 ↓
Configure authentication
 ↓
Add routing option

---

98. Connector Failure Isolation

If Slack fails:

Slack:
FAILED

this should not crash:

Agent Runtime

or:

Keres Server

---

99. Connector Sandboxing

Connector execution should be isolated where practical.

A faulty connector must not compromise:

Agent Runtime
Browser Runtime
Profile Storage
Credential Store

---

100. Security Boundary

                  Keres Core
                     │
              Output Router
                     │
              Connector Layer
             ┌───────┴────────┐
             ↓                ↓
        Trusted Core      External Service

External services should be treated as untrusted destinations.

---

101. User Consent

Connecting an external destination should require explicit user authorization.

Example:

Connect Slack?
[Cancel] [Connect]

---

102. Connector Revocation

Users can revoke a connector:

Slack
Connected

[Disconnect]

After disconnection:

No new deliveries.

Existing event history remains unless deleted according to retention policy.

---

103. Connector Health UI

Example:

┌──────────────────────────────────┐
│ OUTPUT CONNECTORS                │
│                                  │
│ Keres App       ● Connected      │
│ Email           ● Connected      │
│ Slack           ⚠ Reconnect      │
│ Webhook         ● Connected      │
└──────────────────────────────────┘

---

104. Output Rules UI

Example:

┌──────────────────────────────────────────┐
│ OUTPUT RULES                             │
│                                          │
│ Approvals        Keres + Push            │
│ Errors           Keres + Email            │
│ Completed        Keres                    │
│ Critical        All connected channels    │
│                                          │
└──────────────────────────────────────────┘

---

105. Daily Digest

Keres can generate:

Daily Agent Summary

Example:

3 tasks completed
42 prospects processed
7 replies found
2 approvals requested
1 task failed

---

106. Weekly Reports

For business users:

Weekly Automation Report

can include:

Tasks executed
Success rate
Human interventions
Time saved
Errors
Outputs generated

---

107. Output Ownership

Every output must have an owner or audience.

Examples:

user_id
workspace_id
role
task_owner

This prevents orphaned notifications.

---

108. Orphaned Outputs

If a user is deleted:

User deleted
 ↓
Pending notifications

must follow the workspace retention policy.

Critical outputs may be reassigned to an administrator.

---

109. Output Retention

Different output types may have different retention.

Example:

Notification:
30 days

Execution events:
90 days

Audit:
Longer retention

Temporary artifact:
24 hours

Exact retention should be configurable.

---

110. Data Minimization

Notifications should contain only what is necessary.

Prefer:

"2 new prospect replies require review."

over:

Full private messages in push notification.

---

111. Notification Preview

Push notifications should use short previews.

Detailed information belongs inside authenticated Keres UI.

---

112. Output Formatting

Each destination may have its own presentation format.

Example:

PWA:
Rich UI

CLI:
Plain text

Email:
HTML/text

Webhook:
JSON

The underlying event remains the same.

---

113. Canonical Event

The canonical event should be connector-independent.

Example:

{
  "type": "task.completed",
  "execution_id": "...",
  "summary": "...",
  "data": {
    "processed": 42
  }
}

The connector transforms it.

---

114. Connector Transformation

Canonical Event
      │
      ├── PWA → UI notification
      ├── Email → email body
      ├── CLI → terminal output
      └── Webhook → JSON

---

115. No Connector-Specific Agent Prompts

Do not tell the agent:

"If task fails, send a Slack message."

Instead:

"If task fails, emit task.failed."

Routing determines the destination.

---

116. Why This Matters

This allows the same task to run on:

Windows Desktop
Linux CLI
Cloud Server

without changing the agent.

---

117. Cloud-to-Desktop

A cloud-hosted Keres agent can notify a user's desktop:

Cloud Agent
 ↓
Keres Server
 ↓
Realtime
 ↓
Keres PWA/Desktop

---

118. Desktop-to-Cloud

A local task can optionally synchronize results:

Desktop Agent
 ↓
Event
 ↓
Cloud Sync
 ↓
User PWA

---

119. Cloud-Only Users

A technical user can run:

Keres CLI

on a cloud server and receive:

Webhook
Email
PWA

without running the desktop application.

---

120. Notification Profile in Cloud

A cloud Keres instance may use:

Notification Profile

for web-based delivery.

However, the browser session must be managed by the Keres server runtime and protected as a credential-bearing profile.

---

121. Notification Profile Limitations

Profile-based notification delivery can be more fragile than official APIs because:

UI changes
Session expiration
Login challenges
Browser crashes
Service changes

Therefore it should be treated as an additional connector, not the foundation of the output system.

---

122. Recommended Connector Priority

1. Keres native notification system
2. Official API connectors
3. Webhooks
4. Email
5. Notification browser profiles

The exact order can vary by service.

---

123. Output Architecture Principle

Keres should never become dependent on one notification provider.

The abstraction should always be:

EVENT
 ↓
ROUTER
 ↓
DESTINATION

not:

AGENT
 ↓
SLACK

---

124. Example End-to-End Flow

A scheduled task runs:

09:00
 ↓
Scheduler
 ↓
Task
 ↓
Agent
 ↓
Profile
 ↓
Browser

The agent completes:

12 messages checked
2 replies found
2 responses sent

It emits:

task.completed

Then:

Output Router
 ├── Keres PWA
 ├── Desktop
 └── Daily Digest

The user receives:

✓ Prospect follow-up completed.

12 conversations checked.
2 replies found.
2 responses sent.

---

125. Example HITL Flow

Agent
 ↓
Proposes external message
 ↓
Policy Engine
 ↓
APPROVAL REQUIRED
 ↓
Approval Engine
 ↓
Output Event
 ↓
PWA + Desktop notification
 ↓
Human
 ↓
Approve
 ↓
Approval Engine
 ↓
Agent resumes
 ↓
Message sent
 ↓
task.completed

---

126. Example Failure Flow

Agent
 ↓
Task fails
 ↓
task.failed
 ↓
Output Router
 ↓
PWA
 ↓
Email
 ↓
User sees:
"Prospect task failed.
Browser session disconnected."

---

127. Example Critical Flow

Critical event
 ↓
Output Router
 ↓
PWA
 ├── Push
 ├── Desktop
 ├── Email
 └── Webhook

Delivery is tracked independently for each destination.

---

128. Final Architecture

                         ┌────────────────────┐
                         │       AGENT        │
                         └─────────┬──────────┘
                                   │
                                   ↓
                         ┌────────────────────┐
                         │   OUTPUT EVENT     │
                         └─────────┬──────────┘
                                   │
                                   ↓
                         ┌────────────────────┐
                         │   OUTPUT ROUTER    │
                         └─────────┬──────────┘
                                   │
                  ┌────────────────┼────────────────┐
                  ↓                ↓                ↓
           Notification         Artifact          Event
                  │                │                │
                  ↓                ↓                ↓
          Connector Manager    Artifact Store    Event Store
                  │
       ┌──────────┼──────────┬──────────┐
       ↓          ↓          ↓          ↓
      PWA       Desktop     Email     External
                                      Connectors
                                         │
                              ┌──────────┴─────────┐
                              ↓                    ↓
                          Webhook             Profile
                                             Connector

---

129. Core Invariants

The output architecture must maintain:

1. Agents emit events; they do not own delivery.

2. Output routing is independent from agent logic.

3. Connectors are replaceable.

4. Connector failure must not crash agent execution.

5. Event state is separate from delivery state.

6. Critical events can use multiple destinations.

7. Approval requests are delivered immediately when required.

8. Notification delivery is not authorization.

9. External connectors never become the source of truth.

10. Sensitive data is minimized in notifications.

11. Artifacts are referenced rather than unnecessarily embedded.

12. Events are immutable.

13. Events have stable IDs.

14. Deliveries are independently tracked.

15. Duplicate notifications are controlled.

16. Offline events are persisted.

17. Multi-user routing respects authorization.

18. Tenant boundaries are enforced.

19. Connector credentials are isolated from agents.

20. New connectors must not require changes to Agent Runtime.

---

130. Final Design Principle

The Output Architecture turns Keres from an agent that merely does things into a system that can reliably communicate what it did, what it needs, and what went wrong.

The essential abstraction is:

                  KERES AGENT
                       │
                       ↓
                "Something happened"
                       │
                       ↓
                 OUTPUT EVENT
                       │
                       ↓
                OUTPUT ROUTER
                       │
          ┌────────────┼────────────┐
          ↓            ↓            ↓
        KERES        EXTERNAL      MACHINE
         APP         SERVICES      SYSTEMS
          │            │            │
          ↓            ↓            ↓
        HUMAN        HUMAN        SOFTWARE

The agent remains focused on doing the work.

The Output Architecture focuses on making the result observable, actionable, and deliverable.

That separation is what allows Keres to support the same autonomous agent across Desktop, PWA, CLI, and Cloud without redesigning the agent every time a new notification channel is added.