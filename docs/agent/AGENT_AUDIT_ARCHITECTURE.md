AGENT_AUDIT_ARCHITECTURE.md

Project: Keres Browser
Scope: Agent Audit, Observability & Accountability Architecture
Status: Partially Implemented (Stage 22, ADR-022: every permission/approval event — permission allowed/denied, approval requested/resolved (approved|denied|expired|cancelled), pause/resume/emergency stop — appends to the existing enterprise append-only daily-JSONL audit store via a narrow sink seam; sanitized per-execution traces carry approval lifecycle lines as metadata only; AgentCounters expose approval/pause/stop volumes for Stage 37. Pre-existing: execution records + JSONL traces (Stage 20), enterprise audit with SENSITIVE_KEYS filtering and denial capture (Stage 18). Deferred: dedicated agent-audit event store/timeline UI beyond the existing surfaces → Stage 37; evidence capture (screenshots/DOM) policies; integrity hash chains; export/SIEM streaming)
Version: 1.1

---

1. Purpose

"AGENT_AUDIT_ARCHITECTURE.md" defines how Keres records, protects, searches, and presents evidence of autonomous agent activity.

The audit system answers:

- What did the agent do?
- When did it do it?
- Which profile and session were involved?
- What did the agent observe?
- What action did it propose?
- Which permission allowed or denied it?
- Was human approval required?
- Who approved it?
- What actually happened?
- What data or connector was involved?
- Why did the execution stop?
- Can the event be independently reconstructed later?

The fundamental principle is:

«Every consequential agent action should leave enough evidence to explain what happened without relying on the model's memory.»

---

2. Audit Is Not Ordinary Logging

Keres separates operational logs from audit records.

Operational Logs
    ↓
Debugging
Performance
Errors
Diagnostics

Audit Records
    ↓
Accountability
Security
Authorization
Compliance
Execution History

A log answers:

«"What did the software report?"»

An audit record answers:

«"What security-relevant action occurred, under whose authority, against which resource, and what was the result?"»

---

3. Audit Architecture

                    AGENT RUNTIME
                         │
                         ↓
                  ACTION / EVENT
                         │
                         ↓
                  AUDIT COLLECTOR
                         │
             ┌───────────┼───────────┐
             ↓           ↓           ↓
         Normalize    Classify    Redact
             │           │           │
             └───────────┼───────────┘
                         ↓
                  AUDIT EVENT STORE
                         │
          ┌──────────────┼──────────────┐
          ↓              ↓              ↓
       Search        Timeline        Alerts
          │              │              │
          └──────────────┼──────────────┘
                         ↓
                  ADMIN / USER UI

---

4. Audit Sources

Audit events may originate from:

Agent Runtime
Permission Engine
Approval System
Browser Runtime
Profile Runtime
Session Manager
Connector Runtime
Scheduler
Memory System
Credential Vault
Authentication System
CLI
Cloud Server
Desktop Application
PWA

---

5. Audit Event Lifecycle

Every important event follows:

Event Occurs
    ↓
Capture
    ↓
Normalize
    ↓
Classify
    ↓
Redact
    ↓
Enrich
    ↓
Persist
    ↓
Index
    ↓
Notify / Alert if necessary

---

6. Event Identity

Every audit event receives a globally unique identifier.

Example:

event_id:
evt_01K...

The ID must remain stable across:

- storage
- synchronization
- export
- investigation
- API access

---

7. Execution Identity

Every autonomous run receives an execution ID.

execution_id:
exec_01K...

Multiple audit events belong to one execution.

Example:

Execution
 ├── started
 ├── profile.started
 ├── page.observed
 ├── action.proposed
 ├── permission.checked
 ├── action.executed
 ├── message.sent
 └── execution.completed

---

8. Task Identity

Scheduled or persistent automations should have a task ID.

task_id:
task_sales_followup

Relationship:

Task
 ↓
Execution
 ↓
Events

A recurring task therefore produces multiple execution histories.

---

9. Agent Identity

Every event should identify the agent responsible.

agent_id
agent_version
agent_type

Example:

agent_id:
sales_assistant

agent_version:
2.4.1

---

10. Profile Identity

Browser activity should identify the profile involved.

profile_id
profile_version
profile_owner

Never rely solely on a human-readable profile name.

---

11. Session Identity

Each browser session receives:

session_id

This allows Keres to distinguish:

Profile
 ├── Session A
 ├── Session B
 └── Session C

---

12. User Identity

Where applicable:

user_id
actor_type

Possible actor types:

USER
AGENT
SYSTEM
ADMIN
CONNECTOR
SCHEDULER

---

13. Tenant Identity

Cloud and multi-user environments must associate events with:

tenant_id
workspace_id

Tenant isolation is mandatory.

---

14. Core Event Structure

Conceptually:

AuditEvent
├── event_id
├── timestamp
├── event_type
├── actor
├── tenant
├── workspace
├── agent
├── task
├── execution
├── profile
├── session
├── resource
├── action
├── decision
├── result
├── metadata
└── integrity

---

15. Timestamp

Audit timestamps should use UTC internally.

Example:

2026-08-19T09:42:13.421Z

The UI may convert timestamps to the user's local timezone.

---

16. Event Types

Initial event categories:

AGENT
EXECUTION
PERMISSION
APPROVAL
PROFILE
SESSION
NAVIGATION
PAGE
ACTION
MESSAGE
CONNECTOR
CREDENTIAL
MEMORY
SCHEDULE
SECURITY
SYSTEM
ERROR

---

17. Agent Events

Examples:

agent.created
agent.updated
agent.enabled
agent.disabled
agent.paused
agent.resumed
agent.deleted

---

18. Execution Events

Examples:

execution.created
execution.started
execution.paused
execution.resumed
execution.completed
execution.failed
execution.cancelled
execution.timeout
execution.killed

---

19. Permission Events

Examples:

permission.requested
permission.allowed
permission.denied
permission.expired
permission.revoked
permission.changed

---

20. Approval Events

Examples:

approval.requested
approval.approved
approval.rejected
approval.expired
approval.cancelled

These are especially important for consequential actions.

---

21. Profile Events

Examples:

profile.created
profile.started
profile.stopped
profile.exported
profile.imported
profile.deleted

Sensitive profile data must never be placed directly into the event payload.

---

22. Session Events

Examples:

session.created
session.started
session.attached
session.detached
session.closed
session.crashed

---

23. Navigation Events

Examples:

navigation.requested
navigation.allowed
navigation.blocked
navigation.completed

The audit system should generally record the destination domain rather than unnecessarily storing sensitive full URLs.

---

24. Page Observation Events

Examples:

page.observed
page.read
page.form_detected
page.interaction_detected

The system should not automatically persist complete page contents.

---

25. Action Events

Examples:

action.proposed
action.approved
action.denied
action.executed
action.failed
action.verified

---

26. Message Events

Examples:

message.read
message.composed
message.approval_requested
message.approved
message.sent
message.failed

Message bodies should generally not be stored in audit records unless explicitly configured.

---

27. Connector Events

Examples:

connector.invoked
connector.allowed
connector.denied
connector.completed
connector.failed

---

28. Credential Events

Credential auditing should record usage without exposing secrets.

Example:

credential.used

Allowed:

credential_id
connector_id
execution_id
timestamp

Forbidden:

password
API key
session token
secret
cookie value

---

29. Memory Events

Examples:

memory.read
memory.searched
memory.proposed
memory.created
memory.updated
memory.deleted

Sensitive memory contents should be redacted or referenced indirectly.

---

30. Schedule Events

Examples:

schedule.created
schedule.updated
schedule.enabled
schedule.disabled
schedule.triggered

---

31. Security Events

Examples:

security.permission_denied
security.privilege_escalation_attempt
security.cross_tenant_attempt
security.credential_violation
security.profile_isolation_violation
security.emergency_stop

Security events should have higher retention and alerting priority.

---

32. Agent Decision Auditing

Keres should record the important boundary between:

Model Proposal

and:

Runtime Decision

Example:

Agent proposed:
message.send

Permission engine:
ALLOW

Runtime:
EXECUTE

The model's internal chain-of-thought must not be stored.

---

33. No Chain-of-Thought Logging

Keres should not attempt to persist private model reasoning.

Instead, record structured explanations such as:

reason_code:
USER_APPROVED

decision:
ALLOW

or:

reason_code:
CAPABILITY_NOT_GRANTED

This provides accountability without storing hidden reasoning.

---

34. Action Intent

Audit records should capture the structured intent where useful.

Example:

intent:
reply_to_customer

rather than:

raw_model_reasoning:
...

---

35. Permission Decision Record

Example:

PermissionDecision
├── requested_capability
├── resource
├── scope
├── policy_version
├── decision
├── approval_required
├── limits
└── reason_code

---

36. Approval Record

Example:

Approval
├── approval_id
├── requested_action
├── requested_at
├── approved_by
├── approved_at
├── scope
├── expires_at
└── result

---

37. Result Record

Every executed action should have a result:

SUCCESS
FAILED
BLOCKED
CANCELLED
TIMEOUT
PARTIAL
UNKNOWN

---

38. Verification

Where possible, Keres should distinguish:

Action executed

from:

Action successfully verified

Example:

message.send
 ↓
Browser click succeeded
 ↓
Message presence verified
 ↓
SUCCESS

---

39. Browser Evidence

For important actions, Keres may optionally capture evidence such as:

Screenshot
DOM snapshot
Accessibility tree
URL/domain
Network result
Browser state

Evidence capture must be governed by privacy policies.

---

40. Evidence Is Optional

Keres should not capture screenshots for every action by default.

Possible modes:

OFF
ERRORS_ONLY
HIGH_RISK
APPROVAL_ACTIONS
FULL

---

41. Evidence Redaction

Before storing evidence, Keres should support redaction of:

Passwords
Payment details
Authentication tokens
Personal identifiers
Private messages
Secrets

---

42. Screenshot Policy

If screenshots are enabled:

Screenshot
 ↓
Redaction
 ↓
Encryption
 ↓
Evidence Store

Never:

Screenshot
 ↓
Raw public storage

---

43. DOM Evidence

DOM or accessibility snapshots may contain sensitive information.

Therefore:

DOM Capture
 ↓
Sensitive Data Filter
 ↓
Policy Check
 ↓
Store

---

44. Evidence References

Large evidence objects should not be embedded inside audit events.

Instead:

Audit Event
    ↓
evidence_id
    ↓
Encrypted Evidence Store

---

45. Audit Timeline

Users should see a human-readable execution timeline.

Example:

09:00  Task started
09:00  Profile opened
09:01  Inbox inspected
09:01  2 unread conversations found
09:02  Reply proposed
09:02  Permission approved
09:02  Reply sent
09:03  Result verified
09:03  Task completed

---

46. Human-Readable Summaries

The UI should summarize events without exposing internal implementation details.

Instead of:

connector.invoke.crm.contacts.search

show:

Searched customer records

---

47. Technical Detail View

Advanced users can expand the event.

Human Summary
 ↓
Technical Details
 ↓
Raw Audit Metadata

This preserves simplicity for normal users while supporting debugging.

---

48. Search

Audit search should support:

agent
task
execution
profile
session
user
event type
result
decision
domain
connector
date range

---

49. Filters

Example:

Agent:
Sales Assistant

Result:
Failed

Date:
Last 7 days

Profile:
Client B

---

50. Execution Replay

Keres should support a conceptual replay view.

This does not mean blindly re-running the actions.

Instead:

Original Execution
 ↓
Timeline
 ↓
Observations
 ↓
Actions
 ↓
Decisions
 ↓
Results

The user can understand what occurred.

---

51. Safe Re-Execution

If Keres later supports replaying an automation:

Replay
 ≠
Blind Repeat

Every replay is a new execution with a new permission evaluation.

---

52. Audit Export

Users should be able to export audit history.

Formats may include:

JSON
CSV
PDF

Sensitive data should follow the export policy.

---

53. Audit API

The API may provide:

GET /audit/events
GET /audit/events/{event_id}
GET /audit/executions/{execution_id}
GET /audit/agents/{agent_id}
GET /audit/profiles/{profile_id}

Authorization must be enforced on every request.

---

54. Audit Streaming

Enterprise deployments may stream events to external systems.

Possible destinations:

SIEM
Webhook
Object Storage
Database
Enterprise Log Platform

---

55. Output Connectors

Audit events and user notifications should remain separate.

Audit System
      │
      ├── Internal Audit Store
      │
      └── Notification Service
               ↓
          PWA / Email / Connector

A notification is not the authoritative audit record.

---

56. Notification Example

User might receive:

Keres completed your scheduled task.

Checked: 12 conversations
New replies: 2
Responses sent: 2
Execution time: 3m 14s

The full audit trail remains available inside Keres.

---

57. Audit Immutability

Audit events should be append-oriented.

Prefer:

Create Event

over:

Modify Event

If information changes, append a correction event.

---

58. Event Integrity

For higher-security deployments, events may include integrity metadata:

event_hash
previous_event_hash
sequence_number

This creates a tamper-evident chain.

It does not require a blockchain or cryptocurrency ledger.

---

59. Tamper Detection

Conceptually:

Event A
  ↓ hash
Event B
  ↓ hash
Event C

If Event B is altered:

Event C validation
       ↓
      FAIL

---

60. Cryptographic Signing

Enterprise installations may optionally sign audit batches.

Audit Batch
 ↓
Hash
 ↓
Signing Key
 ↓
Signature

Verification can occur independently.

---

61. No Blockchain Requirement

Keres should not introduce blockchain merely for auditability.

The architecture should remain:

Append-only
Tamper-evident
Encrypted
Access-controlled

without requiring a distributed ledger.

---

62. Local Desktop Audit Store

Desktop Keres can maintain:

Local Audit Database

with optional encrypted backups.

---

63. Cloud Audit Store

Cloud deployments may use:

Application
 ↓
Audit Service
 ↓
Database
 ↓
Immutable / archival storage

---

64. CLI Audit

CLI executions must produce the same audit model.

Example:

keres agent run sales-agent

should generate:

execution_id
agent events
permission events
action events
result events

The CLI must not bypass audit enforcement.

---

65. Multi-User Audit Isolation

Users should only see events they are authorized to access.

Example:

User A
 ↓
Workspace A
 ↓
Workspace A audit

User B
 ↓
Workspace B
 ↓
Workspace B audit

---

66. Administrator Access

Administrators may receive broader access but should themselves be audited.

Admin
 ↓
Views Audit Logs
 ↓
Audit Event

Audit access is itself auditable.

---

67. Sensitive Audit Access

Viewing sensitive evidence may require elevated permission.

Example:

View Timeline:
ALLOW

View Screenshot:
APPROVAL / ELEVATED

View Sensitive Payload:
RESTRICTED

---

68. Retention

Retention should be configurable.

Example:

Operational events:
30 days

Agent execution history:
90 days

Security events:
1 year

Enterprise audit:
custom

Actual defaults should be configurable based on deployment requirements.

---

69. Retention Deletion

When retention expires:

Audit Record
 ↓
Retention Policy
 ↓
Deletion / Archival

Deletion events themselves may need to be recorded.

---

70. Legal Hold

Enterprise deployments may support:

LEGAL_HOLD

which prevents eligible audit records from normal retention deletion.

---

71. Encryption

Audit data should be encrypted:

In Transit
At Rest

Sensitive evidence should receive additional protection.

---

72. Access Control

Audit APIs must use:

Authentication
+
Authorization
+
Tenant Isolation
+
Resource Scope

---

73. Audit Service Failure

Keres must define what happens if the audit subsystem is unavailable.

For critical actions:

Audit unavailable
 ↓
Action may be blocked

For low-risk actions:

Audit unavailable
 ↓
Buffer locally
 ↓
Continue

The exact policy should be configurable by deployment mode.

---

74. Offline Buffer

Desktop and edge deployments may buffer events:

Agent
 ↓
Local Audit Queue
 ↓
Persistent Storage
 ↓
Cloud Sync

---

75. Event Synchronization

When connectivity returns:

Local Events
 ↓
Deduplication
 ↓
Integrity Validation
 ↓
Upload
 ↓
Server Audit Store

---

76. Duplicate Protection

Every event has a globally unique "event_id".

Server ingestion should be idempotent.

Upload event X
 ↓
Server stores X

Upload event X again
 ↓
Server recognizes X
 ↓
No duplicate

---

77. Clock Synchronization

Local machines may have incorrect clocks.

Therefore audit systems should distinguish:

event_time
ingestion_time

Example:

event_time:
09:00:03

ingestion_time:
09:00:08

---

78. Event Ordering

Ordering should primarily use:

execution_id
sequence_number
event_time

rather than timestamps alone.

---

79. Correlation IDs

Distributed operations should carry:

correlation_id

Example:

Agent
 ↓
Permission Service
 ↓
Browser Worker
 ↓
Connector

All events can be connected using the same correlation ID.

---

80. Distributed Architecture

Cloud execution may look like:

Keres API
    │
    ↓
Agent Scheduler
    │
    ↓
Agent Runtime
    │
    ├── Permission Service
    ├── Browser Worker
    └── Connector
             │
             ↓
        Audit Collector
             │
             ↓
        Audit Storage

---

81. Failure Investigation

A failed execution should be traceable:

Execution Failed
 ↓
Last Successful Event
 ↓
Last Action
 ↓
Permission Decision
 ↓
Browser Result
 ↓
Error

---

82. Error Correlation

Errors should link to:

event_id
execution_id
session_id
profile_id
agent_id

This avoids disconnected debugging information.

---

83. Agent Hallucination vs Runtime Reality

The audit trail should distinguish what the model claimed from what the runtime verified.

Example:

Agent:
"Message sent."

Runtime:
Send action not verified.

Final result:
UNKNOWN

The model's statement must never automatically become the audit truth.

---

84. Runtime as Source of Truth

For execution results:

Browser Runtime
Connector Runtime
Permission Engine

are authoritative.

The LLM is not.

---

85. Audit Confidence

Future versions may classify evidence confidence:

VERIFIED
OBSERVED
REPORTED
INFERRED
UNKNOWN

Example:

Message sent:
VERIFIED

is stronger than:

Agent reported message sent:
REPORTED

---

86. Security Alerts

Certain audit events should generate alerts immediately.

Examples:

Repeated permission denial
Cross-tenant access attempt
Credential access violation
Unexpected profile access
Agent privilege escalation attempt
Abnormal action volume
Emergency stop

---

87. Anomaly Detection

Future Keres versions may analyze audit streams for abnormal behavior.

Example:

Normal:
10 messages/hour

Observed:
500 messages in 2 minutes

The system could:

Pause Agent
 ↓
Alert User
 ↓
Require Review

---

88. Audit-Based Agent Health

The audit stream can support:

Success rate
Failure rate
Approval rate
Average execution time
Blocked action rate
Human intervention rate

These metrics should be derived from audit events rather than separately maintained when possible.

---

89. Agent Activity Dashboard

Possible dashboard:

SALES ASSISTANT

Executions today:       14
Successful:             12
Failed:                  1
Awaiting approval:       1
Actions executed:      183
Messages sent:           27
Blocked actions:          3

---

90. User Trust Model

The audit system should make autonomy understandable.

The user should be able to answer:

What did Keres do?
Why did it do it?
Was it allowed?
Did I approve it?
What happened?

without reading technical logs.

---

91. Audit Event Privacy

Auditability must not become surveillance by default.

Therefore Keres should minimize:

Raw page contents
Private messages
Passwords
Cookies
Tokens
Sensitive screenshots

---

92. Data Minimization Rule

Prefer:

"Sent message to customer X"

over storing:

Entire conversation history

unless the user explicitly requires detailed archival.

---

93. Audit Configuration

Keres should support policy choices:

Basic
Standard
Detailed
Enterprise

Each mode controls event detail, evidence, retention and export.

---

94. Basic Mode

Suitable for ordinary users:

Execution history
Success/failure
Important actions
Approval events
Security alerts

---

95. Detailed Mode

Adds:

Action timeline
Permission decisions
Navigation domains
Connector activity
Verification results

---

96. Enterprise Mode

May additionally support:

Long-term retention
Immutable storage
External SIEM
Audit export
Cryptographic verification
Advanced access control
Legal hold

---

97. Audit Schema Evolution

Audit events must be versioned.

schema_version:
1

Future versions can evolve without breaking old records.

---

98. Backward Compatibility

Audit readers should support older event versions.

Event v1
 ↓
Parser
 ↓
Normalized Representation

---

99. Testing Requirements

The audit system must test:

✓ Every critical action generates an event
✓ Denied actions are recorded
✓ Approval decisions are recorded
✓ Revoked permissions are reflected
✓ Tenant isolation works
✓ Sensitive values are redacted
✓ Duplicate events are rejected
✓ Offline events synchronize
✓ Event ordering remains reconstructable
✓ Audit access is itself audited
✓ Emergency stops are recorded
✓ CLI and desktop produce equivalent events

---

100. Core Invariants

The following must always hold:

1. Every autonomous execution has an execution ID.

2. Every consequential action has an audit trail.

3. Permission decisions are auditable.

4. Approval decisions are auditable.

5. Secrets are never written to audit logs.

6. Model chain-of-thought is never required for auditing.

7. Runtime results outrank model claims.

8. Audit records respect tenant boundaries.

9. Audit access is itself auditable.

10. Audit events are append-oriented.

11. Retention is policy-controlled.

12. Critical events remain traceable even after failures.

13. CLI, Desktop and Cloud share the same audit semantics.

14. Audit failure behavior is explicitly defined.

15. Evidence capture is privacy-controlled.

---

101. Final Architecture

The complete Keres agent accountability pipeline is:

                    USER GOAL
                       │
                       ↓
                  AGENT RUNTIME
                       │
                       ↓
                 ACTION PROPOSAL
                       │
                       ↓
                PERMISSION ENGINE
                       │
             ┌─────────┴─────────┐
             ↓                   ↓
          APPROVE              DENY
             │                   │
             ↓                   ↓
       SAFETY CHECK          AUDIT EVENT
             │
             ↓
        EXECUTION
             │
      ┌──────┴──────┐
      ↓             ↓
   SUCCESS        FAILURE
      │             │
      └──────┬──────┘
             ↓
        VERIFICATION
             │
             ↓
        AUDIT COLLECTOR
             │
      ┌──────┼───────┐
      ↓      ↓       ↓
    STORE  ALERT   METRICS
      │
      ↓
   TIMELINE
      │
      ↓
 USER / ADMIN / API

---

102. Final Principle

Keres should never depend on:

«"The AI says it did it."»

Instead, Keres should be able to say:

«"Here is what the agent requested, here is what the policy allowed, here is what the runtime executed, here is what was verified, and here is the evidence."»

That is what turns autonomous browser automation from a black box into an accountable system.