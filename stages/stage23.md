Stage 23 — Task System

**Status:** Implemented (2026-08)
**Decision record:** `decisions/ADR-024-task-system.md`
**API contract:** `api/TASK_API.md`
**As-built summary:**

- `src-tauri/src/tasks/` — `model.rs` (TaskDefinition schema v1 + AttemptRecord;
  camelCase, `deny_unknown_fields`, no machine-specific fields, NO permission
  policy by construction), `state.rs` (exhaustive pinned transition table incl.
  Queued→Failed/Retrying dispatch-refusal edges and Paused→terminal), `store.rs`
  (`<data>/tasks/<id>/task.json` + `attempts/att_*.json`, atomic writes, torn
  tolerance, traversal-proof ids), `validation.rs` (agent existence, required-
  engine vs profile, schedule refusal until Stage 24, dependency existence +
  cycles), `runner.rs` (`TaskRunner` seam over `AgentService` + ProfileManager),
  `manager.rs` (single tick-thread dispatcher: promote due retries → dispatch by
  priority/FIFO within `MAX_RUNNING_TASKS=2` → poll live attempts with grace
  ticks; per-attempt timeout enforcement; deterministic startup recovery that
  records INTERRUPTED honestly and re-applies retry policy; queue rebuilt from
  disk).
- IPC `commands/task.rs`: create/update/get/list/delete/validate/run/rearm/
  cancel/pause/resume/duplicate/attempts/attempt_get — enterprise-guarded via
  pre-declared `ResourceKind::Task` permissions; ownership registry registration.
- Events on `task://event` (ids/statuses only); task and agent event
  vocabularies stay separate.
- Frontend: single "Agents & Tasks" page (tabbed) — Tasks tab has a one-question
  create card ("What should Keres do?" + agent choice + optional instructions/
  retry budget) with Run now, grouped Active/Saved/History lists, per-task
  pause/resume/cancel/run-again/duplicate/delete and expandable attempt history.
- Deliberately NOT built (per §41): scheduler (24), output delivery (25),
  MCP task tools (-32003 stays reserved), workflow engine, cloud execution.

Purpose

Implement the Keres task abstraction that turns an agent goal into a durable, executable unit of work.

Stage 23 does not create another agent runtime, scheduler, permission engine, or execution system.

It integrates the existing:

AGENT_ARCHITECTURE.md

AGENT_RUNTIME.md

AGENT_EXECUTION.md

AGENT_MEMORY.md

AGENT_PERMISSIONS.md

HUMAN_IN_THE_LOOP.md


into a single task model.

The fundamental principle is:

> A task describes what should happen, not where it must execute.




---

1. Primary Goal

Keres must be able to represent work independently from the machine, browser runtime, or execution environment that eventually performs it.

Task
 │
 ├── Agent
 ├── Profile
 ├── Goal
 ├── Instructions
 ├── Permissions
 ├── Schedule
 └── Output Policy

The same task should eventually be executable on:

Desktop
CLI
Server
Cloud

without changing the task definition.


---

2. Task Architecture

The core flow is:

User
 ↓
Task
 ↓
Agent
 ↓
Execution Environment
 ↓
Agent Runtime
 ↓
Permission Engine
 ↓
Keres Automation API
 ↓
Browser Runtime

The Task System describes and manages the work.

It does not directly execute browser operations.


---

3. Task Entity

Implement the core Task entity.

A task should contain concepts such as:

Task

id
name
description

agent_id
profile_id

goal
instructions

permission_policy
output_policy

schedule_id

status

created_at
updated_at
started_at
completed_at

execution_environment
execution_constraints

Exact storage fields must follow the existing architecture contracts.


---

4. Task Identity

Every task must have a stable identity.

Example:

task_01J...

Task identity must remain stable across:

retries

pauses

resumes

execution migrations

restarts

desktop → server movement

server → cloud execution


An execution attempt should have its own identity.

Task
 ↓
Execution

For example:

Task:
task_123

Execution:
exec_001
exec_002
exec_003

This distinction is important for history and retry handling.


---

5. Task Lifecycle

Implement a durable task state machine.

DRAFT
  ↓
READY
  ↓
QUEUED
  ↓
RUNNING
  ↓
COMPLETED

Failure paths:

RUNNING
   ↓
FAILED
   ↓
RETRYING
   ↓
QUEUED

Cancellation:

READY
QUEUED
RUNNING
   ↓
CANCELLING
   ↓
CANCELLED

Pause:

RUNNING
   ↓
PAUSED
   ↓
RUNNING

Terminal states should include:

COMPLETED
FAILED
CANCELLED


---

6. Task State Rules

Task transitions must be validated.

For example:

DRAFT → READY
READY → QUEUED
QUEUED → RUNNING
RUNNING → COMPLETED
RUNNING → FAILED
RUNNING → PAUSED
RUNNING → CANCELLING

Invalid transitions must be rejected.

Example:

COMPLETED → RUNNING

must not occur directly.

A new execution should be created instead.


---

7. Task Goal

The task must have a clear goal.

Example:

Goal:

Find 20 relevant software companies
and collect their publicly available
contact information.

The goal becomes the primary objective provided to the Agent Runtime.

The Task System should not decide how the agent accomplishes the goal.


---

8. Task Instructions

Support optional task-specific instructions.

Example:

Instructions:

Only use publicly available information.

Do not submit forms.

Ask for approval before sending
any external communication.

Instructions are part of the task definition.

They should not be confused with:

Agent identity

Agent system instructions

Permission policies



---

9. Agent Association

A task must reference an agent.

Task
 ↓
Agent

The task should not contain a duplicate agent definition.

If the agent changes, the task references the new agent according to the task-management policy.


---

10. Profile Association

A task may specify the browser profile it should use.

Task
 ↓
Profile
 ↓
Session
 ↓
Runtime

The profile association must respect the existing profile permission and ownership model.

An agent cannot use a profile simply because a task references it.

Authorization must still pass through the Permission Engine.


---

11. Execution Environment

The task should not be permanently tied to a machine.

Instead, support an execution target abstraction.

Example:

Execution Target

AUTO
DESKTOP
LOCAL_SERVER
CLOUD

AUTO means Keres may select an eligible execution environment according to future scheduling and deployment policies.

The task definition must remain portable.


---

12. Execution Constraints

A task may specify constraints such as:

Maximum runtime
Maximum agent steps
Maximum retries
Required profile
Required engine
Required capabilities
Allowed execution environments
Resource limits

These are constraints, not infrastructure configuration.

For example:

Required engine:
Chromium

is acceptable.

But:

Docker container ID:
abc123

does not belong in the portable task definition.


---

13. Task Execution

A task execution should be represented separately.

Task
 │
 ├── Execution 001
 ├── Execution 002
 └── Execution 003

An execution contains runtime-specific state such as:

execution_id
task_id

agent_id
profile_id
runtime_id
session_id

started_at
completed_at

status
attempt_number

step_count
error
result

This allows the same task to be retried without mutating its definition.


---

14. Retry Architecture

Implement retry policy.

Example:

Retry Policy

Maximum attempts:
3

Retry on:
- Runtime crash
- Temporary network failure
- Provider timeout

Do not retry:
- Permission denied
- User denied approval
- Invalid task
- Policy violation

The Task System determines whether another execution should be created.

The Agent Runtime determines how the execution itself recovers.


---

15. Retry Flow

Task
 ↓
Execution #1
 ↓
FAILED
 ↓
Retry Policy
 ├── Retry → Execution #2
 └── Stop  → Task FAILED

Every attempt must remain visible in task history.


---

16. Timeout Architecture

Support multiple timeout boundaries.

Task Timeout
Execution Timeout
Agent Step Timeout
Tool Timeout

The Task System owns task-level limits.

The Agent Runtime owns execution/step behavior.

The Automation API owns individual browser-operation limits.

Avoid implementing one giant timeout mechanism.


---

17. Cancellation

Users must be able to cancel tasks.

Task
 ↓
CANCELLING
 ↓
Execution cancellation
 ↓
Agent cancellation
 ↓
Browser operation cancellation
 ↓
CANCELLED

Cancellation should propagate downward through existing contracts.

The Task System must not directly kill browser processes.


---

18. Pause and Resume

A task may be paused.

RUNNING
 ↓
PAUSED

While paused:

No new agent actions should begin.

Pending execution should remain preserved.

Approval requests should follow their existing expiration rules.

Active browser operations should be handled according to runtime cancellation/pause semantics.


Resume:

PAUSED
 ↓
RUNNING

The Agent Runtime remains responsible for restoring execution context.


---

19. Task Queue

Implement the task queue abstraction.

The queue should represent work waiting for execution.

READY
 ↓
QUEUED
 ↓
Execution Dispatcher

The queue must not become a second scheduler.

The Scheduler from Stage 24 will determine when tasks become eligible.

The Task System determines what is queued.


---

20. Queue Priorities

Support task priority.

Example:

LOW
NORMAL
HIGH
CRITICAL

Priority should influence execution ordering where multiple eligible tasks exist.

It must not bypass:

Permissions

Resource limits

Tenant isolation

Profile locking

Security policies



---

21. Concurrency

Tasks must support concurrency controls.

Examples:

Maximum concurrent executions:
5

or:

Profile concurrency:
1

This prevents two executions from incorrectly using the same exclusive profile simultaneously.

The existing Profile Locking system remains authoritative for profile-level exclusivity.


---

22. Task Dependencies

Stage 23 should establish the foundation for dependencies without building a full workflow engine.

A task may eventually express:

Task B
depends on
Task A

For this stage, implement only the data model and validation boundary if required by TASK_ARCHITECTURE.md.

Do not build:

Visual workflow designer

DAG engine

Complex workflow orchestration


unless already required by the existing architecture contract.


---

23. Task Results

A completed execution should produce a structured task result.

Example:

Task Result

status:
  completed

summary:
  Found 20 matching companies.

data:
  ...

artifacts:
  ...

execution_id:
  exec_123

The task does not decide how the result is delivered.

Results flow into the Output Architecture in Stage 25.

Task
 ↓
Result
 ↓
Output Event
 ↓
Output Router


---

24. Error Model

Task failures must use structured errors.

Examples:

TASK_INVALID
TASK_NOT_AUTHORIZED
TASK_NOT_FOUND

EXECUTION_FAILED
EXECUTION_TIMEOUT
EXECUTION_CANCELLED

AGENT_UNAVAILABLE
PROFILE_UNAVAILABLE
RUNTIME_UNAVAILABLE

PERMISSION_DENIED
APPROVAL_REQUIRED
APPROVAL_EXPIRED

RESOURCE_LIMIT
CONCURRENCY_LIMIT

Errors should retain their original source.

Do not convert every failure into:

TASK_FAILED

without preserving the underlying cause.


---

25. Task Recovery

After application or server restart:

Persisted Task
      ↓
Recover State
      ↓
Inspect Execution
      ↓
Determine Safe State
      ↓
Resume / Retry / Fail

Recovery behavior must be deterministic.

For example, a task that was RUNNING when Keres crashed should not automatically be considered COMPLETED.


---

26. Idempotency

Task execution must account for repeated attempts.

Example:

Execution #1
 ↓
External action succeeds
 ↓
Keres crashes before recording result
 ↓
Execution #2

The system must avoid blindly repeating dangerous external actions where possible.

Idempotency should be handled through:

Execution identifiers

Action identifiers

Agent execution state

Permission boundaries

Connector contracts

Application-specific safeguards


Do not assume every browser action is inherently idempotent.


---

27. Task Ownership

Tasks must belong to an appropriate security scope.

Possible ownership:

Organization
 ↓
Workspace
 ↓
User
 ↓
Task

The task owner determines who can:

View

Edit

Run

Pause

Resume

Cancel

Delete

Duplicate


Existing authorization architecture remains authoritative.


---

28. Task Duplication

Users should eventually be able to duplicate tasks.

Example:

Task A
 ↓
Duplicate
 ↓
Task B

The duplicate should receive:

New task ID

New execution history

New lifecycle

Explicit ownership


It must not inherit previous execution state.


---

29. Task Templates

Establish support for reusable task definitions.

Example:

Template:
Daily Lead Research

A template can become:

Task A
Task B
Task C

But templates should not share mutable execution state.

If templates are not already specified by TASK_ARCHITECTURE.md, implement only the extension point rather than building a full template marketplace.


---

30. Task Validation

Before a task becomes READY, validate:

Agent exists

Agent is available

Profile exists if required

User is authorized

Permission policy is valid

Goal is present

Required execution capabilities exist

Constraints are valid

Schedule reference is valid if supplied

Output policy reference is valid if supplied


A task that fails validation remains:

DRAFT

or enters an appropriate invalid state.


---

31. Task Readiness

A task should become executable only when its prerequisites are satisfied.

Task
 ↓
Validation
 ↓
Agent available?
 ↓
Profile available?
 ↓
Permissions valid?
 ↓
Execution target available?
 ↓
READY

The Task System must not start execution merely because a task is valid.

Scheduling and execution dispatch remain separate concerns.


---

32. Task API

Expose Keres-owned task operations.

Example conceptual API:

createTask()
getTask()
updateTask()
deleteTask()

validateTask()

queueTask()
pauseTask()
resumeTask()
cancelTask()

getTaskExecutions()
getTaskResult()

retryTask()
duplicateTask()

The API should be transport-independent.

Desktop, CLI, server, and cloud consume the same contracts.


---

33. Event Model

Emit task lifecycle events.

Examples:

task.created
task.updated
task.validated
task.queued
task.started
task.paused
task.resumed
task.cancelling
task.cancelled
task.completed
task.failed
task.retrying
task.deleted

Execution events should remain separate:

execution.created
execution.started
execution.failed
execution.completed
execution.cancelled

This distinction becomes important for distributed execution.


---

34. UI Integration

Integrate with the existing Keres Experience System.

The primary task creation experience should be simple.

Create Task

What do you want Keres to do?

[ Research 20 software companies and
  collect their public contact information. ]

Agent:
[ Research Assistant ▼ ]

Profile:
[ Research Profile ▼ ]

When:
[ Run now ▼ ]

Permissions:
[ Balanced ▼ ]

Output:
[ Save result ▼ ]

[ Create Task ]

Users should not see:

Queue internals

Worker IDs

Runtime process IDs

Browser engine protocol details

Execution threads

Infrastructure configuration


unless they enter Developer mode.


---

35. Task Dashboard

Provide:

Tasks

Running
Queued
Scheduled
Completed
Failed
Paused

Each task should expose:

Status

Agent

Profile

Last execution

Next scheduled run

Result

Error

Runtime environment



---

36. Task History

Example:

Daily Lead Research

08:00  Started
08:01  Profile launched
08:04  20 companies found
08:05  Result generated
08:05  Completed

Failed execution:

08:00  Started
08:02  Network error
08:02  Retry scheduled
08:03  Restarted
08:06  Completed

This history becomes a major input into Stage 37 Monitoring & Audit.


---

37. Distributed Execution Boundary

Task definitions must remain portable.

TASK
                      │
          ┌───────────┼───────────┐
          │           │           │
       Desktop       Server      Cloud
          │           │           │
          └───────────┼───────────┘
                      │
                Agent Runtime

The task should not contain machine-specific assumptions.

For example, avoid embedding:

C:\Users\...
Docker container ID
VM ID
Server IP
Local process ID

inside the portable task definition.


---

38. Cloud Compatibility

When Stage 35 Cloud Architecture becomes active, the same task contract should work with:

Desktop → Cloud
Server → Cloud
Cloud → Cloud

The task system should request an eligible execution target.

It should not know how the cloud machine was provisioned.

That responsibility belongs to the deployment/cloud layers.


---

39. Security Requirements

Stage 23 must verify:

Users cannot execute tasks they do not own or control.

Tasks cannot reference unauthorized profiles.

Tasks cannot reference unauthorized agents.

Task policies cannot bypass permissions.

Task execution cannot bypass the Permission Engine.

Cancelled tasks cannot create new executions.

Deleted tasks cannot be silently resurrected.

Execution history cannot be modified by the agent.

Task results cannot be attributed to the wrong execution.

Cross-tenant task access is impossible.

Portable task data contains no unauthorized secrets.



---

40. Testing

Unit Tests

Test:

Task creation

Validation

State transitions

Retry policies

Timeout policies

Cancellation

Pause/resume

Queue behavior

Priority

Concurrency

Ownership

Execution identity


Integration Tests

Task
 ↓
Agent
 ↓
Permission Engine
 ↓
Agent Runtime
 ↓
Automation API
 ↓
Browser

Recovery Tests

Simulate:

Application crash

Runtime crash

Agent crash

Network failure

Profile lock

Server restart

Interrupted execution


Verify that task state remains consistent.

Security Tests

Test:

Unauthorized task access

Profile escalation

Agent escalation

Tenant isolation

Execution replay

Cancelled-task execution

Permission bypass



---

41. What Stage 23 Must NOT Build

Do not create:

A second agent runtime

A second scheduler

A second permission engine

A second memory system

A second output system

A workflow automation engine

A cloud infrastructure manager

Provider-specific deployment logic

Browser-engine-specific task execution

A separate desktop task implementation

A separate cloud task implementation


Stage 23 is the task abstraction and lifecycle layer.


---

42. Relationship With Following Stages

The architecture should remain:

Stage 20
Agent Execution
      ↓
Stage 21
Memory & Context
      ↓
Stage 22
Permissions / HITL
      ↓
Stage 23
Task System
      ↓
Stage 24
Scheduler
      ↓
Stage 25
Output
      ↓
Stage 26
Connectors

Each stage adds one capability.

No stage should rebuild the previous one.


---

43. Final Architecture

USER
                           │
                           ▼
                         TASK
                           │
          ┌────────────────┼────────────────┐
          │                │                │
        Agent            Profile        Policies
          │                │                │
          └────────────────┼────────────────┘
                           │
                           ▼
                    Task Validation
                           │
                           ▼
                         QUEUE
                           │
                           ▼
                    Agent Runtime
                           │
                           ▼
                  Permission Engine
                    │           │
                 ALLOW         ASK
                    │           │
                    │        Human
                    │           │
                    └─────┬─────┘
                          ▼
                  Keres Automation API
                          │
                          ▼
                       Session
                          │
                          ▼
                   Browser Runtime
                    │           │
                    ▼           ▼
                 Chromium     Gecko
                          │
                          ▼
                     Task Result


---

Exit Criteria

Stage 23 is complete when:

Keres has a durable, engine-independent Task model.

Tasks can reference agents and profiles without duplicating their definitions.

Tasks have a validated lifecycle.

Task executions are separated from task definitions.

Retry behavior is defined and tested.

Timeout behavior is defined.

Pause, resume, and cancellation work correctly.

Tasks can be queued without implementing a scheduler.

Task priorities and concurrency constraints work.

Task ownership and authorization are enforced.

Task results are structured and separated from delivery.

Task state survives application/runtime failures.

Tasks contain no machine-specific infrastructure state.

Tasks can eventually execute on desktop, server, or cloud through the same contract.

The Permission Engine remains the mandatory authorization boundary.

No duplicate subsystem has been introduced.


Stage 23 establishes the durable unit of work that the Scheduler, Output system, and Distributed Platform will consume.