AGENT_PERMISSIONS.md

Project: Keres Browser
Scope: Agent Permission & Capability Architecture
Status: Partially Implemented (Stage 22, ADR-022: centralized Permission Engine inside the single agent tool funnel resolving ALLOW/DENY/ASK before any browser execution; MCP access preset remains the capability ceiling with a layered agent approval policy (Safe/Balanced/Autonomous presets + per-class overrides); tool-level risk classification LOW/MEDIUM/HIGH/CRITICAL across classes observe/navigate/interact/script/file/clipboard/os_input plus navigation domain allow/deny rules; deterministic pure-function evaluation, most-restrictive-wins across app-default ← agent scopes; unknown classes fail closed to ASK. Round 3 (ADR-023 + workspace): host-side workspace tools (per-agent canonical-path sandboxed file/table I/O under <agents>/<id>/workspace/) and clipboard ride the same engine with risk-refined preset bases; OS-level input (os_click/os_type/os_key) is CRITICAL and ASKs under every preset, loosened only by an explicit per-class override. Deferred: task-scope policies → Stage 23; org/user/tenant scopes → multi-user stages; semantic action detection (message.send/payment.submit over generic browser ops) → future probes; time-window permissions and rate quotas; interactive MCP/Gateway approvals (-32003 stays reserved))
Version: 1.1

---

1. Purpose

"AGENT_PERMISSIONS.md" defines what Keres agents are allowed to access and what actions they are allowed to perform.

The central principle is:

«An agent must never receive more authority than the task requires.»

Keres separates:

What the agent wants to do
        ↓
What the agent is allowed to do
        ↓
What the runtime permits
        ↓
What the user has approved
        ↓
What the browser can actually execute

An LLM request is never itself authorization.

---

2. Permission Model

Keres uses a capability-based permission model.

Agent
 ↓
Capabilities
 ↓
Resources
 ↓
Actions
 ↓
Policy Evaluation
 ↓
Execution

A permission grants a narrowly defined capability rather than unrestricted access to the browser.

---

3. Permission Hierarchy

Permissions are evaluated across multiple scopes:

Tenant
  ↓
Workspace
  ↓
User
  ↓
Agent
  ↓
Task
  ↓
Profile
  ↓
Session
  ↓
Action

A lower-level permission cannot bypass a higher-level restriction.

---

4. Permission Categories

Initial categories:

Browser Access
Profile Access
Navigation
Page Reading
Page Interaction
Form Interaction
File Access
Clipboard
Downloads
Uploads
Cookies / Storage
Network
Connectors
Messaging
Scheduling
Memory
Credentials
Agent Management
System Operations

---

5. Browser Access

An agent may have permissions such as:

browser.launch
browser.close
browser.focus
browser.read_state
browser.capture

These permissions do not automatically grant permission to perform external actions.

---

6. Profile Access

Profile permissions determine which browser profiles an agent can use.

Examples:

profile.list
profile.read
profile.start
profile.stop
profile.export
profile.import

A sales agent assigned to:

Client B

must not automatically gain access to:

Client A
Client C
Personal Profile

---

7. Profile Assignment

Profiles should be explicitly associated with agents or tasks.

Agent
 ↓
Allowed Profiles
 ↓
Task
 ↓
Session

A task attempting to launch an unassigned profile should be rejected.

---

8. Navigation Permissions

Navigation can be controlled independently.

Examples:

navigation.open_url
navigation.follow_link
navigation.back
navigation.forward
navigation.reload

Keres may optionally restrict navigation to approved domains.

---

9. Domain Allowlisting

A task may specify:

Allowed Domains:
- linkedin.com
- example.com
- calendly.com

The runtime can reject:

evil-example.com
unknown-site.com

even if the model attempts to navigate there.

---

10. Domain Denylisting

Explicitly blocked domains should override agent permissions.

Tenant Policy
      ↓
Blocked Domain
      ↓
DENY

This applies even when the agent otherwise has navigation permission.

---

11. Page Reading

Reading should be independently permissioned.

Examples:

page.read
page.read_text
page.read_links
page.read_forms
page.read_metadata

An agent may be allowed to inspect a page without being allowed to modify it.

---

12. Page Interaction

Interaction permissions include:

page.click
page.type
page.select
page.scroll
page.hover
page.drag

These are capabilities, not unrestricted authorization.

---

13. Sensitive Page Actions

Higher-risk actions should have separate permissions.

Examples:

message.send
purchase.submit
payment.confirm
account.delete
data.publish

Do not combine these with generic:

page.click

permissions.

---

14. Principle of Explicit High-Risk Permissions

A generic browser capability must never implicitly grant a high-impact action.

For example:

page.click = allowed

does not mean:

payment.confirm = allowed

The runtime should identify the semantic action and enforce its specific policy.

---

15. Read vs Write

Keres distinguishes:

READ
WRITE
EXECUTE
DELETE
ADMIN

Example:

Inbox:
READ = allowed
SEND = approval required
DELETE = denied

---

16. Messaging Permissions

Messaging capabilities may include:

message.read
message.search
message.compose
message.send
message.reply
message.delete

These should be independently controllable.

---

17. Autonomous Sending

Sending messages is a consequential action.

Possible policy:

message.compose
    ALLOW

message.send
    APPROVAL_REQUIRED

or:

message.send
    ALLOW

for explicitly trusted automations.

---

18. Approval Modes

Keres should support:

AUTO
APPROVAL_REQUIRED
DENY

Potential future modes:

AUTO_WITH_LIMITS
AUTO_WITH_NOTIFICATION
SCHEDULED_APPROVAL

---

19. Approval Boundaries

Approval should be attached to the specific action.

Example:

Agent:
"I want to send this message."

Runtime:
Approval required.

User:
Approve.

Runtime:
Execute exact approved message.

The agent must not silently modify the action after approval.

---

20. Approval Expiration

Approvals should expire.

Example:

Approval
 ↓
Valid for:
one action

or:

Valid for:
10 minutes

This prevents stale approvals from being reused.

---

21. Approval Scope

Approvals may be scoped to:

One Action
One Conversation
One Task
One Execution
One Session

Broad permanent approval should be an explicit configuration choice.

---

22. Money-Related Actions

Financial actions should receive separate capabilities.

Examples:

payment.view
payment.prepare
payment.submit
refund.create
purchase.create

Default:

payment.submit = DENY

unless explicitly configured.

---

23. Account Management

High-risk account actions include:

account.change_password
account.change_email
account.enable_security
account.disable_security
account.delete

These should generally require explicit user authorization.

---

24. Credential Access

Credentials are never ordinary agent memory.

The agent should ideally receive:

credential.use

rather than:

credential.read_secret

The runtime performs the secure injection.

---

25. Credential Vault

Conceptually:

Agent
 ↓
Credential Capability
 ↓
Credential Vault
 ↓
Secure Session

The raw credential should not be exposed to the model unless absolutely necessary.

---

26. Cookie Permissions

Cookie access should be highly restricted.

Capabilities may include:

cookie.use
cookie.read
cookie.write
cookie.delete

Default agent access:

cookie.use = ALLOW
cookie.read = DENY

where possible.

---

27. Browser Storage

Similar controls apply to:

localStorage
sessionStorage
IndexedDB
Cache Storage

An agent generally needs to use the browser session rather than directly inspect raw storage.

---

28. File Permissions

File capabilities:

file.read
file.write
file.create
file.delete
file.list

Filesystem access should be sandboxed.

---

29. File System Scope

Instead of:

file.read = entire computer

use:

Allowed Directory:
~/Keres/agent-data/

The runtime rejects access outside the assigned scope.

---

30. Downloads

Capabilities:

download.start
download.read
download.delete

Downloads should be constrained to an approved directory.

---

31. Uploads

Capabilities:

upload.select
upload.submit

The agent should only access files explicitly available to the task.

---

32. Clipboard

Clipboard permissions:

clipboard.read
clipboard.write

Default:

clipboard.read = DENY
clipboard.write = APPROVAL_REQUIRED

depending on deployment.

---

33. Network Access

Network capabilities should be resource-scoped.

Instead of:

network = unrestricted

use:

network:
  allowed:
    - linkedin.com
    - example.com

---

34. External API Access

Agents may use external APIs through controlled connectors.

Example:

connector.crm.read
connector.crm.write
connector.calendar.read
connector.calendar.create

Each connector defines its own capability set.

---

35. Connector Isolation

A connector should not automatically expose all of its functionality.

For example:

CRM
├── contacts.read       ALLOW
├── contacts.create     APPROVAL
├── contacts.delete     DENY
└── billing.read        DENY

---

36. Notification Permissions

Agents may send notifications through Keres' notification system.

Capabilities:

notification.create
notification.send
notification.broadcast

Broadcast should require elevated permission.

---

37. Keres Output Connector

The agent may be allowed to report:

Execution complete
Execution failed
Approval required
Human intervention required

The notification itself does not grant additional permissions.

---

38. Scheduling Permissions

Capabilities:

schedule.read
schedule.create
schedule.update
schedule.pause
schedule.delete

An agent should not automatically be able to create recurring autonomous tasks.

---

39. Autonomous Task Creation

Default:

schedule.create = DENY

or:

schedule.create = APPROVAL_REQUIRED

This prevents an agent from creating persistent autonomous behavior without authorization.

---

40. Memory Permissions

Memory capabilities:

memory.read
memory.search
memory.propose
memory.write
memory.update
memory.delete

Recommended:

memory.search = ALLOW
memory.propose = ALLOW
memory.write = CONTROLLED
memory.delete = APPROVAL_REQUIRED

---

41. Memory Scope

An agent should only retrieve memory from authorized scopes.

Example:

Allowed:
Agent Memory
Profile Memory
Assigned Workspace Memory

Denied:

Other Workspace Memory
Other Tenant Memory

---

42. Agent-to-Agent Permissions

Agents should not automatically control other agents.

Capabilities:

agent.list
agent.inspect
agent.invoke
agent.pause
agent.modify
agent.delete

Most should be restricted to administrators.

---

43. Agent Invocation

If Agent A wants to invoke Agent B:

Agent A
 ↓
agent.invoke
 ↓
Policy
 ↓
Agent B

Agent B should execute with its own permissions.

Agent A must not inherit Agent B's privileges.

---

44. No Privilege Escalation

Critical invariant:

Agent A
    ↓
Invokes Agent B
    ↓
Does NOT inherit Agent B permissions

Likewise:

Task
    ↓
Profile

does not grant permissions beyond the task's policy.

---

45. Permission Composition

Effective permissions are derived from multiple layers.

Conceptually:

Effective Permission =
Tenant Policy
∩ Workspace Policy
∩ User Policy
∩ Agent Policy
∩ Task Policy
∩ Profile Policy
∩ Runtime Safety Policy

The most restrictive applicable rule wins.

---

46. Deny Overrides Allow

Example:

Workspace:
message.send = ALLOW

Task:
message.send = DENY

Effective:

DENY

---

47. Safety Overrides

Even when a permission exists:

Agent Permission
      ↓
Safety Policy
      ↓
Runtime Enforcement

can still deny the action.

---

48. Permission Evaluation

Every privileged action follows:

Action Request
 ↓
Identify Capability
 ↓
Identify Resource
 ↓
Identify Scope
 ↓
Evaluate Policy
 ↓
Check Approval
 ↓
Check Safety
 ↓
Allow / Deny / Pause

---

49. Permission Request

The agent may request a missing capability.

Example:

Agent:
I need permission to send this message.

Runtime:

Capability:
message.send

Status:
APPROVAL_REQUIRED

User:

Approve

Runtime:

Execute

---

50. Permission Requests Must Be Specific

Bad:

"Give me browser permissions."

Good:

"Allow this task to send replies on Client B's LinkedIn
profile until the task completes?"

Permissions should be understandable to non-technical users.

---

51. User Interface

Keres should avoid exposing raw capability names by default.

Instead of:

message.send

show:

Send messages

Instead of:

profile.start

show:

Open assigned browser profiles

---

52. Permission Presets

Agent creation offers exactly two modes with names deliberately distinct from
profile environments (Standard/Private) to avoid confusion.

Helper (browse_and_interact + autonomous — runs without asking)
Observer (observe_only + autonomous — runs without asking)

Each preset expands into capabilities. Advanced per-class overrides and domain
rules remain available under "Advanced permission rules" only. No goal
templates or extra presets are shown during creation.

---

53. Research Agent

Typical permissions:

Navigation       ALLOW
Page Reading     ALLOW
Page Interaction LIMITED
Messaging        DENY
Purchases        DENY
Account Changes  DENY

---

54. Sales Agent

Typical configuration:

Page Reading       ALLOW
Page Interaction   ALLOW
Message Compose    ALLOW
Message Send       APPROVAL / ALLOW
Purchases          DENY
Account Changes    DENY

---

55. Support Agent

Typical configuration:

Read Conversations     ALLOW
Compose Responses      ALLOW
Send Responses         ALLOW / APPROVAL
Delete Conversations   DENY
Account Changes        DENY

---

56. Monitoring Agent

Typical configuration:

Navigation       ALLOW
Page Reading     ALLOW
Page Interaction DENY
Messaging        DENY
Purchases        DENY

---

57. Custom Permissions

Advanced users can configure individual capabilities.

Example:

Profile:
Client B

Agent:
Sales Assistant

Permissions:

Read pages              ✓
Navigate                 ✓
Compose messages         ✓
Send messages            ✓
Delete messages          ✗
Change account settings  ✗
Payments                 ✗

---

58. Time-Based Permissions

Permissions may be constrained by time.

Example:

message.send
Allowed:
09:00–17:00
Monday–Friday

Outside that window:

DENY

---

59. Execution-Based Limits

Capabilities may also have quotas.

Example:

Maximum messages:
20 / execution

or:

Maximum:
100 / day

This is useful for autonomous tasks.

---

60. Rate Limits

High-impact actions should support rate limits.

Examples:

message.send:
10 per hour

notification.send:
50 per execution

Rate limits are an additional safety layer.

---

61. Resource Limits

Agents may be restricted by:

Maximum execution duration
Maximum pages visited
Maximum actions
Maximum downloads
Maximum API calls
Maximum messages

---

62. Action Budget

An execution can receive a budget:

Task:
Daily Prospect Review

Budget:
50 browser actions
20 messages
10 minutes

Once exhausted:

Execution Paused

---

63. Spending Budget

Financial actions can have monetary limits.

Example:

Maximum purchase:
$20

A purchase above the threshold:

Approval Required

or:

Denied

---

64. Data Access Classification

Resources can be classified:

PUBLIC
INTERNAL
CONFIDENTIAL
RESTRICTED

Agent permissions can be limited accordingly.

---

65. Personal Data

Access to personal data should be explicitly scoped.

Examples:

Customer name
Email
Phone
Address
Private messages

Agents should only receive the minimum data necessary for the task.

---

66. Data Minimization

Instead of exposing:

Entire CRM

provide:

Current customer's relevant record

This reduces accidental disclosure.

---

67. Secrets Are Capabilities

The preferred model is:

Agent
 ↓
Use Stripe
 ↓
Credential Capability
 ↓
Secure Connector

rather than:

Agent
 ↓
Read Stripe Secret Key

---

68. Browser Credentials

For browser profiles, Keres should favor:

Profile Session
 ↓
Authenticated Browser
 ↓
Agent operates inside session

rather than exposing:

cookies
passwords
session tokens

to the model.

---

69. Permission Context

Every execution should have a permission context:

PermissionContext
├── tenant
├── workspace
├── user
├── agent
├── task
├── profile
├── session
├── capabilities
├── limits
└── approvals

---

70. Permission Tokens

The runtime may internally represent capabilities as short-lived authorization tokens.

Example:

CapabilityToken
├── capability
├── resource
├── scope
├── execution_id
├── expires_at
└── constraints

Tokens should not be exposed to the model unnecessarily.

---

71. Short-Lived Authorization

Permissions for autonomous executions should ideally be scoped to the execution.

Execution starts
 ↓
Permission context created
 ↓
Actions execute
 ↓
Execution ends
 ↓
Context expires

---

72. Session Isolation

Each browser session receives only its assigned capabilities.

Session A
    ↓
Profile A
    ↓
Agent A permissions

Session B
    ↓
Profile B
    ↓
Agent B permissions

---

73. Permission Leakage Prevention

Keres must prevent:

Session A
 ↓
Access Session B

unless explicitly authorized.

This applies to:

cookies
storage
files
memory
connectors
profiles
credentials

---

74. Audit Logging

Permission decisions should be logged.

Example:

timestamp:
2026-08-19T09:00:00Z

agent:
sales-agent

action:
message.send

resource:
profile/client-b

decision:
ALLOW

policy:
sales-agent-policy

---

75. Denied Actions

Denied actions should provide useful reasons.

Instead of:

Permission denied.

use:

Keres blocked this action because this agent
is not allowed to send messages from Client B.

---

76. Approval Events

Approval history should include:

Requested
Approved
Rejected
Expired
Cancelled

This enables auditability.

---

77. Permission Changes

Changing permissions should create an audit event.

Before:
message.send = DENY

After:
message.send = APPROVAL_REQUIRED

Changed by:
Workspace Administrator

---

78. Emergency Stop

Every autonomous agent must have a kill mechanism.

STOP AGENT

should immediately prevent new actions.

Existing browser processes may then be terminated according to runtime policy.

---

79. Global Kill Switch

Administrators should be able to stop all autonomous executions.

Tenant
 ↓
Emergency Stop
 ↓
All Agent Executions

This is especially important in cloud deployments.

---

80. Permission Revocation

Revoking a permission should invalidate active authorization where practical.

Example:

message.send
 ↓
Revoked
 ↓
Existing task
 ↓
Send attempt
 ↓
DENIED

---

81. Offline Mode

Desktop Keres must be able to enforce local permissions without cloud connectivity.

Local Policy
 ↓
Local Runtime
 ↓
Permission Evaluation

Cloud synchronization may occur later.

---

82. Cloud Mode

Cloud Keres should evaluate permissions server-side.

Agent
 ↓
Server
 ↓
Policy Engine
 ↓
Browser Runtime

The browser worker must not rely solely on client-side permission checks.

---

83. CLI Mode

CLI uses the same authorization model.

Example:

keres agent run sales-agent

must result in the same effective permissions as the PWA.

The CLI must not create a separate privileged execution path.

---

84. Desktop vs Cloud Consistency

The same logical permission model should apply to:

Keres Desktop
Keres PWA
Keres CLI
Keres Cloud

Only enforcement location changes.

---

85. Permission Architecture

Reference model:

                    AGENT
                      │
                      ↓
              PERMISSION CONTEXT
                      │
          ┌───────────┼───────────┐
          ↓           ↓           ↓
      Capability    Resource    Limits
          │           │           │
          └───────────┼───────────┘
                      ↓
                POLICY ENGINE
                      │
          ┌───────────┼───────────┐
          ↓           ↓           ↓
        Allow       Deny       Approval
          │           │           │
          └───────────┼───────────┘
                      ↓
                 SAFETY LAYER
                      ↓
                  EXECUTION

---

86. Integration With Agent Runtime

The execution architecture becomes:

Goal
 ↓
Agent Runtime
 ↓
Memory Retrieval
 ↓
Observation
 ↓
Model Reasoning
 ↓
Action Proposal
 ↓
Permission Engine
 ↓
Approval if required
 ↓
Safety Checks
 ↓
Browser / Connector
 ↓
Verification

The model never directly controls the final execution path.

---

87. Permission + Memory

Memory may tell the agent:

"The user normally allows automatic replies."

This does not grant:

message.send

Only the permission engine can grant that capability.

---

88. Permission + Scheduling

A scheduled task may run every day.

That does not mean it permanently owns the permissions.

At every execution:

Schedule
 ↓
Create Execution
 ↓
Load Current Policy
 ↓
Evaluate Permissions
 ↓
Run

This ensures revoked permissions take effect.

---

89. Permission + Profile Portability

Exporting a profile must not automatically export all agent permissions.

Instead:

Profile Export
 ≠
Permission Export

The destination environment must explicitly assign permissions.

---

90. Permission + Multi-Tenant Architecture

Every permission evaluation must include tenant identity.

Tenant A
 ↓
Agent A
 ↓
Profile A

must never accidentally resolve:

Tenant B
 ↓
Profile B

---

91. Permission + Connectors

Connector permissions must be independently evaluated.

Example:

Agent:
Sales Assistant

Browser:
ALLOW

CRM:
READ

CRM WRITE:
APPROVAL_REQUIRED

Billing:
DENY

---

92. Permission + Notifications

Notification permission should distinguish:

execution status
approval requests
security alerts
user communications
broadcast notifications

An agent allowed to report execution status should not automatically be allowed to send arbitrary notifications.

---

93. Permission + Human-in-the-Loop

Human intervention becomes a first-class state:

RUNNING
 ↓
PERMISSION_REQUIRED
 ↓
WAITING_FOR_APPROVAL
 ↓
APPROVED
 ↓
RUNNING

or:

REJECTED

---

94. Safe Default

The default for new agents should be:

Browser Read:
ALLOW

Browser Write:
LIMITED

Messaging:
DENY / APPROVAL

Payments:
DENY

Account Changes:
DENY

Credential Read:
DENY

Filesystem:
SANDBOXED

Cross-Agent Control:
DENY

Users can explicitly expand capabilities.

---

95. "Choices Over Configurations"

Keres should present permissions as understandable choices.

Instead of:

capability.page.click = true
capability.dom.read = true
capability.network.fetch = false

show:

What should this agent be able to do?

○ Helper — browses, clicks and fills forms; powerful actions ask first
○ Observer — reads pages only; never clicks, types, or runs scripts

Advanced users can access the granular capability model.

---

96. Permission Preset Architecture

Presets are merely policy templates.

Sales Agent
     ↓
Permission Template
     ↓
Individual Capabilities
     ↓
Policy Engine

They are not hard-coded exceptions.

---

97. Permission Versioning

Policies should be versioned.

Policy v1
 ↓
Policy v2
 ↓
Policy v3

This allows auditing and rollback.

---

98. Policy Evaluation Must Be Deterministic

The same request under the same policy state should produce the same decision.

Request
+
Policy
+
Context
=
Decision

The LLM should not determine whether it is authorized.

---

99. Success Criteria

The permission architecture is successful when:

✓ Agents receive least-privilege access
✓ High-risk actions are separately controlled
✓ Permissions are tenant-isolated
✓ Policies work across Desktop, PWA, CLI and Cloud
✓ User approvals are explicit and scoped
✓ Permissions can expire
✓ Permissions can be revoked
✓ Agents cannot escalate privileges
✓ Credentials remain protected
✓ Profiles remain isolated
✓ Memory cannot grant authority
✓ Connectors are independently controlled
✓ All important decisions are auditable
✓ Emergency stop is available
✓ Default permissions are restrictive

---

100. Final Principle

Keres should never ask:

«"Does the AI want to perform this action?"»

It should ask:

«"Does this execution have the capability, within the current scope, policy, limits, and approval state, to perform this action?"»

The final security boundary is:

                 AI MODEL
                    │
                    │ proposes
                    ↓
              ACTION REQUEST
                    │
                    ↓
             PERMISSION ENGINE
                    │
        ┌───────────┼───────────┐
        ↓           ↓           ↓
     CAPABILITY   POLICY      APPROVAL
        │           │           │
        └───────────┼───────────┘
                    ↓
              SAFETY ENGINE
                    │
                    ↓
               EXECUTION
                    │
                    ↓
          BROWSER / CONNECTOR

The model proposes.
The permission system decides.
The runtime enforces.

That separation is fundamental to making Keres a genuinely autonomous platform rather than simply an LLM controlling a browser.