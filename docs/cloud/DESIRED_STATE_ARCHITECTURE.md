Keres — Desired State Architecture

Version: 1.0
Date: August 2026
Status: Architecture
Scope: Declarative management of Keres environments, profiles, agents, tasks, schedules, connectors, and cloud execution

---

1. Purpose

This document defines the Desired State architecture for Keres.

Desired State allows Keres to represent:

«What the user wants Keres to look like»

separately from:

«What Keres is currently doing.»

This distinction becomes increasingly important as Keres operates across:

- Desktop
- Local server
- Remote server
- Cloud
- Multiple profiles
- Agents
- Tasks
- Schedulers
- Connectors
- Multiple execution environments

The desired-state system should allow Keres to safely converge an environment toward a declared configuration without requiring users to manually configure every component.

---

2. Core Principle

Keres should be declarative where practical.

Instead of:

Create profile
Configure profile
Launch profile
Create agent
Configure agent
Create task
Configure schedule
Start worker

the system should allow a user to express:

I want:

Profile: Marketing-US
Agent: Lead Researcher
Task: Daily Lead Research
Schedule: Weekdays at 9:00
Execution: Cloud Production

Keres determines how to make the environment reach that state.

---

3. Desired State vs Actual State

The architecture contains two distinct states.

Desired State
     │
     ▼
Reconciliation
     │
     ▼
Actual State

Desired State

What should exist or be configured.

Actual State

What currently exists or is running.

Example:

Desired:

Agent = enabled
Task = scheduled
Profile = available

Actual:

Agent = stopped
Task = missing
Profile = available

Keres detects the difference and reconciles it.

---

4. State Model

Each managed resource should have:

Desired State
Actual State
Status
Revision
Last Reconciled
Last Error

Conceptually:

Resource
 ├── desired
 ├── actual
 ├── status
 ├── revision
 ├── reconciled_at
 └── error

---

5. Reconciliation

The central mechanism is the reconciler.

Desired State
      ↓
State Reader
      ↓
Diff
      ↓
Reconciler
      ↓
Actions
      ↓
Actual State

The reconciler repeatedly attempts to make:

Actual State = Desired State

where equality is meaningful for the specific resource.

---

6. Reconciliation Is Not Agent Execution

The reconciler is infrastructure.

It must not become another AI agent loop.

Reconciler
    ↓
Deterministic State Management

while:

Agent Runtime
    ↓
Goal-oriented Autonomous Execution

These systems must remain separate.

---

7. Managed Resources

The desired-state system may eventually manage:

Profile
Runtime
Agent
Task
Schedule
Connector
Notification Policy
AI Provider
Execution Policy
Cloud Instance
Workspace

Not every resource needs full desired-state management.

---

8. Resource Declaration

A resource should have a declarative representation.

Example:

profile:
  id: marketing-us
  engine: chromium
  identity: balanced
  network: proxy-us

agent:
  id: lead-researcher
  enabled: true

task:
  id: daily-research
  agent: lead-researcher
  profile: marketing-us
  schedule: weekdays-0900

The UI does not need to expose this YAML.

This is an internal representation.

---

9. UI Abstraction

Users should see choices.

For example:

Agent

Lead Researcher

Status
● Active

Runs on
[ Production ▼ ]

Profile
[ Marketing-US ▼ ]

Schedule
[ Weekdays · 9:00 AM ▼ ]

[ Save ]

Keres internally translates those choices into desired state.

---

10. Desired State as the Source of Intent

For managed resources:

Desired State
=
User Intent

The actual runtime state is not the source of truth for what the user wants.

Example:

Desired:
Agent enabled

Actual:
Agent stopped because server restarted

The reconciler should recognize that the actual state no longer matches the desired state.

---

11. Actual State Is Observable

Actual state must be derived from real system conditions.

Examples:

Browser process exists
Runtime healthy
Agent worker running
Task scheduled
Connector authenticated
Profile available

Keres must not assume an action succeeded merely because the command was issued.

---

12. Reconciliation Loop

Conceptually:

Read Desired State
       ↓
Read Actual State
       ↓
Calculate Difference
       ↓
Determine Safe Actions
       ↓
Execute Actions
       ↓
Verify Result
       ↓
Update Actual State
       ↓
Repeat if necessary

---

13. Idempotency

Reconciliation actions must be idempotent whenever possible.

Calling:

Ensure Profile Exists

twice should produce the same result as calling it once.

Similarly:

Ensure Agent Enabled

should not create duplicate agents.

This is essential for retries and crash recovery.

---

14. Ensure Semantics

The architecture should prefer operations such as:

ensure_profile()
ensure_agent()
ensure_task()
ensure_schedule()
ensure_connector()

rather than blindly issuing:

create_profile()
create_agent()
create_task()

This reduces duplicate-resource problems.

---

15. Resource Identity

Desired state requires stable resource identities.

Example:

profile: marketing-us
agent: lead-researcher
task: daily-research
schedule: weekday-morning

IDs must remain stable across:

- restarts
- sync
- deployment
- migration
- upgrades

---

16. Desired State Revisions

Every desired-state update should produce a revision.

Revision 1
   ↓
Revision 2
   ↓
Revision 3

Example:

Agent
Desired Revision: 17
Actual Revision: 16

This indicates reconciliation is required.

---

17. Revision Commit

A desired-state update should be committed before reconciliation begins.

Update Desired State
       ↓
Validate
       ↓
Commit Revision
       ↓
Reconcile

If reconciliation fails, the desired state should remain recorded.

The system should report:

Desired state saved
Reconciliation failed

rather than silently reverting the user's intent.

---

18. Failed Reconciliation

Example:

Desired:
Agent = Enabled

Actual:
Agent = Stopped

Reconciliation:
FAILED

Reason:
AI provider unavailable

Keres should show:

Agent needs attention

AI provider is unavailable.

[ Retry ]
[ View Details ]

The desired state remains:

enabled = true

---

19. Retry Policy

Transient failures should be retried automatically.

Examples:

- network timeout
- temporary provider failure
- temporary runtime failure
- rate limiting

Permanent failures should require intervention.

Examples:

- invalid configuration
- missing permission
- incompatible runtime
- revoked credentials

---

20. Backoff

Repeated failures should use exponential backoff.

Conceptually:

Retry 1 → short delay
Retry 2 → longer delay
Retry 3 → longer delay
...

The system must avoid creating an uncontrolled retry storm.

---

21. Reconciliation Ownership

Only one reconciler should actively control a given resource at a time.

Example:

Task #123

Desktop Reconciler
       X

Cloud Reconciler
       ✓

This prevents competing instances from attempting contradictory actions.

---

22. Execution Ownership

Desired state should distinguish:

Resource Ownership

from:

Execution Ownership

A user may own a task while the cloud instance owns its execution.

Example:

User
 ↓
Task
 ↓
Execution Target = Production

---

23. Cloud Relationship

Desired state becomes particularly valuable with cloud environments.

Desktop Desired State
        ↓
Sync
        ↓
Cloud Desired State
        ↓
Cloud Reconciler
        ↓
Actual Cloud Runtime

The desktop does not need to directly control individual cloud processes.

---

24. Desired State and Cloud Sync

Cloud Sync transfers declarations and selected resource data.

Desktop
  ↓
Desired State
  ↓
Sync
  ↓
Cloud
  ↓
Reconcile

This is preferable to sending low-level commands such as:

start process
copy file
modify database
restart worker

---

25. Push to Cloud

The user's:

[ Push to Cloud ]

action should conceptually produce:

Portable Resource Package
        +
Desired State
        ↓
Cloud Sync
        ↓
Remote Desired State
        ↓
Remote Reconciliation

The cloud environment then becomes responsible for reaching the desired state.

---

26. Deployment Relationship

Deployment establishes the Keres environment.

Desired state controls what that environment should contain.

Deployment
    ↓
Keres Environment
    ↓
Desired State
    ↓
Reconciliation
    ↓
Actual Environment

Deployment and desired-state management must remain separate.

---

27. Profile Desired State

A profile may declare:

Profile
 ├── engine = chromium
 ├── identity = balanced
 ├── network = proxy-us
 ├── enabled = true

The reconciler ensures the profile exists and matches the desired configuration.

---

28. Runtime Desired State

A runtime may declare:

Runtime
 ├── profile = marketing-us
 ├── desired_status = available

This does not necessarily mean:

browser_process = permanently_running

Runtime policies must distinguish between:

- available
- running
- stopped
- suspended

---

29. Agent Desired State

Example:

Agent
 ├── enabled = true
 ├── provider = openai
 ├── model = selected-model
 ├── profile = marketing-us

The reconciler ensures the agent's configuration is available.

Whether the agent is currently executing work is execution state, not configuration state.

---

30. Task Desired State

A task may declare:

Task
 ├── enabled = true
 ├── agent = lead-researcher
 ├── profile = marketing-us
 ├── schedule = weekday-0900

The reconciler ensures the task is configured correctly.

---

31. Scheduler Desired State

Example:

Schedule
 ├── enabled = true
 ├── task = daily-research
 ├── recurrence = weekday
 ├── time = 09:00
 └── timezone = Africa/Lagos

The scheduler then produces executions according to the declaration.

---

32. Connector Desired State

Example:

Connector
 ├── type = email
 ├── enabled = true
 └── routing = task-completed

The connector manager ensures the configured connector exists and is available.

Credentials remain separate secrets.

---

33. Secret Separation

Desired state must never contain raw secrets where avoidable.

Bad:

api_key: sk-...

Preferred:

provider: openai
credential_ref: credential_123

The secret is resolved through the credential system.

---

34. AI Provider Desired State

Example:

AI Provider
 ├── provider = OpenAI
 ├── model = selected-model
 ├── credential_ref = credential_123
 └── enabled = true

The desired-state system manages configuration, not secret material.

---

35. Memory Desired State

Memory policies can be declarative.

Example:

Memory Policy
 ├── long_term = enabled
 ├── retention = 90_days
 ├── encryption = required
 └── sync = selected

Actual memory contents remain managed by the memory subsystem.

---

36. Notification Desired State

Users may define:

Notification Policy
 ├── task_completed = push
 ├── approval_required = push
 ├── failure = push + email
 └── informational = activity_feed

The notification architecture executes the policy.

---

37. Permissions

Permissions should not be inferred from desired state alone.

A desired declaration such as:

agent.enabled = true

does not grant the agent permission to perform arbitrary actions.

Permission evaluation remains centralized.

Desired State
      ↓
Execution
      ↓
Permission Engine

---

38. Human Approval

Some desired states may require approval.

Example:

Agent:
enabled = true

Task:
send_messages = true

The task can exist in desired state while execution remains blocked until the user grants permission.

---

39. Desired State Status

Users should see simple states.

✓ Ready
↻ Applying
⚠ Needs Attention
✕ Failed
○ Disabled

Technical reconciliation details belong in advanced diagnostics.

---

40. User Experience

The default UX should not expose:

desired state
reconciliation loop
controllers
resource revisions
diff engines
state machines

Instead:

Production

✓ Agent ready
✓ Schedule active
✓ Profile available
⚠ Email connector needs attention

---

41. Advanced View

Technical users may inspect:

Desired Revision: 27
Actual Revision: 26

Difference:
connector.email.credentials = missing

Last Reconciliation:
FAILED

Retry:
3

This information should remain behind progressive disclosure.

---

42. State Diff

Keres should generate human-readable diffs.

Example:

Changes

Agent
  Model
  old → new

Schedule
  09:00 → 10:00

Avoid exposing raw JSON unless the developer view is enabled.

---

43. Reconciliation Plan

Before making significant changes, the system may generate a plan.

Plan

✓ Update agent configuration
✓ Update schedule
⚠ Re-authenticate email connector

[ Apply ]

For routine safe changes, Keres may apply automatically.

---

44. Safe vs Sensitive Actions

Actions should be classified.

Safe

- create configuration
- update labels
- change schedule
- update non-sensitive metadata

Sensitive

- credential changes
- authentication-state changes
- destructive deletion
- profile replacement
- permission escalation
- external side effects

Sensitive changes may require confirmation.

---

45. Deletion

Desired state must explicitly represent deletion.

Possible model:

desired.status = absent

The reconciler then removes the resource.

Deletion should generally require stronger safeguards than creation.

---

46. Tombstones

Distributed synchronization requires deletion records.

Example:

Profile abc
deleted at revision 18

A tombstone prevents another environment from accidentally recreating the resource during synchronization.

---

47. Garbage Collection

Tombstones and obsolete state should eventually be garbage-collected according to retention rules.

Garbage collection must not occur while another known instance could still require the deletion record.

---

48. Drift Detection

Actual state can drift without Keres intentionally changing desired state.

Examples:

- browser process crashes
- task disappears
- schedule becomes disabled
- connector expires
- configuration is manually modified

Keres should detect drift.

Desired
   ≠
Actual

Then:

Needs Attention

or:

Reconcile Automatically

depending on policy.

---

49. Drift Policies

Each resource can specify:

reconcile_policy:
  automatic
  manual
  report_only

Example:

Agent
→ automatic

Credential
→ manual

Production infrastructure
→ controlled

---

50. Manual Changes

Advanced users may directly change configuration.

Keres should detect the resulting drift rather than assuming the manual change is permanent.

Example:

Desired:
Proxy A

Actual:
Proxy B

Status:
Configuration drift detected

User can choose:

[ Restore Desired ]
[ Keep Actual ]
[ Edit Desired ]

---

51. Environment Profiles

Desired state may vary by environment.

Example:

Development
   ↓
Development Desired State

Staging
   ↓
Staging Desired State

Production
   ↓
Production Desired State

This is useful for enterprise deployments.

---

52. Environment Promotion

Eventually Keres may support:

Development
    ↓
Promote
    ↓
Staging
    ↓
Promote
    ↓
Production

Promotion should transfer declarative configuration, not machine-specific runtime state.

---

53. Desired State Templates

Organizations may define templates.

Example:

Sales Agent Template

Profile:
Balanced

Permissions:
Limited

Schedule:
Business Hours

Output:
Team Workspace

Users choose the template rather than configuring every field.

This aligns with the Keres choices-first philosophy.

---

54. Desired State and Profiles

A profile should be treated as a portable resource declaration plus runtime data.

Profile Declaration
       +
Portable Profile Data
       ↓
Destination
       ↓
Profile Runtime

Machine-specific state remains outside the declaration.

---

55. Desired State and Agent Tasks

The architecture should distinguish:

Configuration

from:

Execution

Example:

Desired:
Task enabled

Actual:
Task execution #821 running

The execution itself belongs to the Task Runtime.

---

56. Desired State and Scheduler

The scheduler should consume desired schedules.

It should not permanently own the user's schedule definition.

Desired Schedule
      ↓
Scheduler
      ↓
Execution Trigger

This makes schedules portable.

---

57. Desired State and Remote Control

PWA and remote control should modify desired state rather than directly manipulating low-level resources whenever possible.

Example:

User taps:

Pause Agent

The remote interface updates:

Agent desired_state.enabled = false

The appropriate runtime reconciles that change.

---

58. Desktop and Cloud Control

Both environments should use the same contract.

Desktop UI
   ↓
Desired State API
   ↓
Desktop Reconciler

and:

PWA
   ↓
Desired State API
   ↓
Cloud Reconciler

This prevents separate control logic from emerging.

---

59. API Boundary

The desired-state API should expose high-level operations.

Conceptually:

getDesiredState()
setDesiredState()
getActualState()
getDiff()
reconcile()
getStatus()

Resource-specific APIs may exist underneath.

---

60. Event Model

The system should emit:

desired_state.updated
desired_state.validated
reconciliation.started
reconciliation.progress
reconciliation.completed
reconciliation.failed
drift.detected
resource.created
resource.updated
resource.deleted

These events feed the Activity, Audit, PWA, and Notification systems.

---

61. Audit

Changes to desired state should be auditable.

Example:

Alice
Changed Agent "Lead Researcher"

enabled:
false → true

Environment:
Production

Revision:
27

For enterprise environments, the audit record should identify:

- actor
- resource
- previous state
- new state
- environment
- timestamp
- result

---

62. Security Boundary

Desired state is configuration.

It is not an authorization bypass.

Every resulting action must still pass through:

Permission Engine

and, where applicable:

Human-in-the-Loop

---

63. Multi-User Architecture

When multiple users modify the same resource:

User A
   ↓
Desired State Revision 10

User B
   ↓
Desired State Revision 11

The system must detect concurrent modifications.

Optimistic concurrency should be preferred.

Example:

Update resource
if revision == expected_revision
    apply
else
    conflict

---

64. Sync Interaction

Desired-state revisions should participate in Cloud Sync.

Desktop Desired Revision 20
              ↓
             Sync
              ↓
Cloud Desired Revision 20
              ↓
        Cloud Reconciler

The remote environment should not independently invent a different desired state without recording the change.

---

65. Offline Desired State

A user should be able to modify desired state offline.

Example:

Desktop Offline

Agent:
Enabled → Disabled

The local desired state changes immediately.

When connectivity returns:

Sync
 ↓
Cloud receives revision
 ↓
Cloud reconciles

---

66. Conflict During Offline Sync

Example:

Desktop:
Agent enabled = false
Revision 20

Cloud:
Agent enabled = true
Revision 21

Keres should detect the conflict.

The UI should provide:

Cloud changed this while you were offline.

[ Keep Desktop ]
[ Keep Cloud ]
[ Compare ]

It must not silently overwrite the newer remote state.

---

67. Eventual Consistency

Distributed Keres environments should generally use eventual consistency for configuration.

Desktop
   ↓
Sync
   ↓
Cloud
   ↓
Reconcile

Temporary differences are acceptable.

The system must make convergence observable.

---

68. Strong Consistency Where Required

Certain operations require stronger guarantees.

Examples:

- task execution ownership
- distributed locks
- credential rotation
- destructive deletion
- permission changes

These should use appropriate transactional or locking mechanisms.

---

69. Desired State Storage

Desired state should have durable storage.

Possible implementation:

SQLite
PostgreSQL

depending on deployment mode.

The abstraction must remain storage-provider independent.

---

70. Local Desktop Storage

Desktop Keres can maintain:

Local Desired State
Local Actual State
Sync Journal
Resource Metadata

This allows offline operation.

---

71. Cloud Storage

Cloud Keres can maintain:

Remote Desired State
Remote Actual State
Reconciliation History
Sync Metadata
Audit Events

The cloud instance remains responsible for its own actual runtime state.

---

72. No Direct Database Synchronization

Keres must not synchronize databases by copying database files between active instances.

Bad:

Desktop SQLite
       ↓
Copy DB
       ↓
Cloud SQLite

Preferred:

Resource Model
       ↓
Sync Protocol
       ↓
Remote Resource Store

This avoids corruption and platform-specific assumptions.

---

73. No Filesystem-Based Reconciliation

The reconciler should operate through Keres resource APIs.

It should not depend on:

/path/to/profile
C:\Keres\...
/var/lib/...

Machine-specific paths belong to adapters.

---

74. Provider Independence

Desired state must not depend on:

- AWS
- Azure
- Google Cloud
- Contabo
- Hetzner
- DigitalOcean
- other infrastructure providers

The provider supplies infrastructure.

Keres manages its own application state.

---

75. Desired State and Deployment Friction

This architecture supports the larger Keres goal:

User
 ↓
Select Provider
 ↓
Select Hardware
 ↓
Deploy
 ↓
Keres Instance Ready
 ↓
Push to Cloud
 ↓
Desired State Applied
 ↓
Ready

The user does not need to understand:

- SSH
- Docker
- Linux services
- databases
- worker processes
- reverse proxies

where the deployment architecture can automate those concerns.

---

76. Initial Implementation Scope

Do not build the entire desired-state system at once.

Initial implementation should cover:

Phase 1

Profiles:

Desired Profile
↓
Actual Profile
↓
Reconcile

Phase 2

Agents:

Desired Agent
↓
Actual Agent
↓
Reconcile

Phase 3

Tasks and schedules.

Phase 4

Cloud synchronization.

Phase 5

Drift detection.

Phase 6

Advanced multi-user reconciliation.

---

77. Initial Reconciler

The first reconciler should be intentionally simple.

Desired
   ↓
Compare
   ↓
If different
   ↓
Apply
   ↓
Verify

Avoid introducing a generalized distributed controller framework prematurely.

---

78. What Keres Should Not Build

Keres should not initially attempt to become:

- Kubernetes
- Terraform
- Ansible
- a general infrastructure orchestrator
- a general-purpose configuration-management platform

Desired State exists to manage Keres resources.

It should remain focused.

---

79. Enterprise Extension

Enterprise environments may eventually add:

Organization Policy
       ↓
Workspace Policy
       ↓
Environment Policy
       ↓
Resource Desired State
       ↓
Reconciler

Policies constrain what desired state is allowed to become.

---

80. Policy vs Desired State

These are different concepts.

Policy
=
What is allowed

Desired State
=
What the user wants

Actual State
=
What currently exists

Example:

Policy:
Agents may not access production credentials.

Desired:
Agent enabled.

Actual:
Agent enabled with restricted credentials.

---

81. Final Architecture

                         USER
                           │
                           ▼
                    Keres Experience
                           │
                           ▼
                    Desired State
                           │
                  ┌────────┴────────┐
                  │                 │
              Validation          Sync
                  │                 │
                  ▼                 ▼
             Local Store       Remote Store
                  │                 │
                  ▼                 ▼
              Reconciler       Reconciler
                  │                 │
                  ▼                 ▼
             Actual State      Actual State
                  │                 │
                  └────────┬────────┘
                           │
                     Keres Runtime
                           │
                  ┌────────┴────────┐
                  ▼                 ▼
              Chromium           Gecko

---

82. Complete Keres Relationship

The major architectural layers become:

                    USER
                     │
                     ▼
               Keres Experience
                     │
                     ▼
                Desired State
                     │
                     ▼
               Task / Agent
                     │
                     ▼
             Permission Engine
                     │
                     ▼
              Agent Runtime
                     │
                     ▼
              Task Runtime
                     │
                     ▼
             Automation API
                     │
                     ▼
               Session API
                     │
                     ▼
               Runtime API
                     │
                     ▼
              Engine Adapter
                ┌────┴────┐
                ▼         ▼
            Chromium    Gecko

Across environments:

                    Keres Data
                       │
                 Cloud Sync
                       │
          ┌────────────┴────────────┐
          ▼                         ▼
       Desktop                    Cloud
          │                         │
     Reconciler                Reconciler
          │                         │
          ▼                         ▼
     Local Runtime             Cloud Runtime

---

83. Final Architectural Rules

Rule 1 — Desired State Represents Intent

It describes what the user wants.

Rule 2 — Actual State Represents Reality

It describes what currently exists.

Rule 3 — Reconciliation Creates Convergence

Keres continuously or explicitly works toward the desired state.

Rule 4 — Reconciliation Is Deterministic

It must not become an autonomous reasoning loop.

Rule 5 — Actions Must Be Idempotent

Retries must not create duplicate resources or unintended side effects.

Rule 6 — Desired State Does Not Grant Permission

Every action still passes through the permission architecture.

Rule 7 — Secrets Stay Separate

Desired-state declarations reference credentials; they do not contain raw secrets.

Rule 8 — Sync Transports State

Cloud Sync moves declarations and portable resources; it does not directly control remote processes.

Rule 9 — Execution Has Ownership

A task must have a clear execution owner to prevent duplicate execution.

Rule 10 — Drift Is Expected

Keres must detect and appropriately handle differences between desired and actual state.

Rule 11 — Conflicts Are Explicit

Concurrent changes must never be silently overwritten.

Rule 12 — Users See Choices

The complexity of reconciliation belongs underneath the Keres experience.

Rule 13 — Keep It Focused

Keres Desired State manages Keres resources. It is not a general infrastructure orchestration platform.

---

84. Core Vision

The long-term Keres model is:

User chooses what they want
            ↓
Keres records Desired State
            ↓
Keres determines what is missing
            ↓
Keres reconciles the environment
            ↓
Keres verifies Actual State
            ↓
Keres continuously maintains the desired result

The fundamental promise is:

«Users describe the outcome they want. Keres handles the complexity required to make the environment reach and maintain that outcome.»