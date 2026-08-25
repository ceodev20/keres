Stage 24 — Scheduler

Purpose

Implement autonomous scheduling on top of the completed Task System.

Stage 24 does not create another task system, agent runtime, execution engine, or queue architecture.

It answers one question:

> When should an eligible Keres task become executable?



The Task System defines what should happen.

The Scheduler defines when it should happen.


---

1. Primary Goal

Keres should allow users to schedule tasks using simple human-oriented controls.

Task
 ↓
Schedule
 ↓
Scheduler
 ↓
Task becomes eligible
 ↓
Task Queue
 ↓
Agent Runtime

The Scheduler must remain independent from:

Browser engines

Browser sessions

Agent reasoning

AI providers

Connectors

Cloud infrastructure



---

2. Core Principle

The Scheduler decides WHEN.

The Task System decides WHAT.

The Agent Runtime decides HOW.

Schedule
                    │
                    ▼
               Scheduler
                    │
                    ▼
                  Task
                    │
                    ▼
             Agent Runtime
                    │
                    ▼
            Keres Automation API


---

3. Existing Architecture

Stage 24 consumes the existing contracts from:

TASK_ARCHITECTURE.md
AGENT_RUNTIME.md
AGENT_EXECUTION.md
AGENT_PERMISSIONS.md
HUMAN_IN_THE_LOOP.md
AGENT_MEMORY.md

It must not recreate any of them.


---

4. Schedule Entity

Implement the core Schedule entity.

Conceptually:

Schedule

id
name

task_id

schedule_type
schedule_definition

timezone

enabled

next_run_at
last_run_at

created_at
updated_at

The exact fields must follow the existing architecture contracts.


---

5. Schedule Types

Support the fundamental schedule types:

ONE_TIME
RECURRING

Future extensions may include:

EVENT_TRIGGERED
CONDITION_TRIGGERED
WEBHOOK_TRIGGERED

Those should not be implemented unless required by the architecture.


---

6. One-Time Schedule

A one-time schedule executes a task once.

Example:

Run:
August 30, 2026

At:
09:00 AM

Timezone:
Africa/Lagos

Flow:

Schedule
 ↓
Waiting
 ↓
Trigger time reached
 ↓
Task queued
 ↓
Schedule completed

A one-time schedule must not accidentally trigger twice.


---

7. Recurring Schedule

Recurring schedules define repeated execution.

Examples:

Every day
Every weekday
Every Monday
Every Monday and Friday
Every month
Every 1st day of the month

Example:

Run:
Every weekday

At:
09:00 AM

Timezone:
Africa/Lagos

The scheduler calculates the next valid occurrence.


---

8. Calendar-Oriented Scheduling

The primary UX must use human concepts.

Run:

[ Every weekday ▼ ]

At:

[ 09:00 AM ]

Timezone:

[ Profile timezone ▼ ]

Not:

0 9 * * 1-5

Cron may exist as a developer-level representation, but it must not be the primary user experience.


---

9. Schedule Definition

Internally, a schedule should use a structured representation.

Example:

schedule_type:
  recurring

frequency:
  weekly

days:
  monday
  tuesday
  wednesday
  thursday
  friday

time:
  09:00

timezone:
  Africa/Lagos

Avoid storing only a human-readable sentence.

The scheduler must be able to deterministically calculate future executions.


---

10. Timezone Architecture

Timezone must be explicit.

A schedule should never silently depend on the machine's local timezone.

Support:

Profile timezone
User timezone
Workspace timezone
Explicit timezone
UTC

Example:

Timezone:
[ Profile timezone ▼ ]


---

11. Timezone Rule

The scheduler stores an authoritative timezone with the schedule.

For example:

Schedule:
09:00

Timezone:
America/New_York

If the task later executes on a server in:

Europe/London

the task should still represent:

09:00 America/New_York

not:

09:00 server-local-time


---

12. Daylight Saving Time

The scheduler must explicitly handle DST transitions.

Cases include:

Spring Forward

A scheduled time may not exist.

Example:

02:30

when the timezone jumps from:

01:59 → 03:00

The scheduler must have a deterministic policy.

Fall Back

A scheduled time may occur twice.

Example:

01:30

appearing twice.

The scheduler must avoid accidental duplicate execution.


---

13. Scheduler State

Schedules should have their own lifecycle.

DRAFT
  ↓
ACTIVE
  ↓
PAUSED
  ↓
ACTIVE

Terminal state:

COMPLETED

for one-time schedules.

A schedule may also enter:

ERROR

when its configuration becomes invalid or unrecoverable.


---

14. Schedule Pause

Users must be able to pause a schedule.

ACTIVE
 ↓
PAUSED

While paused:

No new executions are triggered.

Existing task executions are not automatically cancelled.

next_run_at should remain recoverable.

Schedule history remains intact.


Resuming:

PAUSED
 ↓
ACTIVE

The scheduler recalculates the next valid execution.


---

15. Schedule Cancellation

Deleting or cancelling a schedule must not automatically delete its task.

Example:

Schedule
   ↓
Task

Removing the schedule should leave the task available for manual execution unless explicitly deleted.

This preserves the separation between:

Task

and:

Schedule


---

16. Task/Schedule Relationship

The relationship should remain:

Task
 │
 └── Schedule

or, where the architecture permits multiple schedules:

Task
 ├── Schedule A
 ├── Schedule B
 └── Schedule C

A task should not need a schedule to execute.

Therefore:

Manual Task

remains valid.


---

17. Scheduler Trigger Boundary

When a schedule becomes due:

Scheduler
   │
   ▼
Trigger
   │
   ▼
Task System
   │
   ▼
Queue

The Scheduler should not directly call:

Browser
Agent
Profile
Runtime

The scheduler only makes the task eligible.


---

18. Scheduler Must Not Execute Tasks

This is an important architectural boundary.

Incorrect:

Scheduler
 ↓
Agent
 ↓
Browser

Correct:

Scheduler
 ↓
Task
 ↓
Task Queue
 ↓
Execution Dispatcher
 ↓
Agent Runtime

The Scheduler owns timing.

The Task System owns task state.

The Agent Runtime owns execution.


---

19. Missed Runs

The scheduler must handle cases where Keres was unavailable when a task should have executed.

Example:

09:00 scheduled
09:00 Keres offline
09:30 Keres starts

The scheduler must determine what to do.

Supported policy options:

SKIP
RUN_ON_START
RUN_NEXT_OCCURRENCE

Example UX:

Missed run policy:

[ Run when Keres starts ▼ ]


---

20. Default Missed-Run Policy

The default should be conservative.

For ordinary recurring tasks:

RUN_NEXT_OCCURRENCE

should generally be preferred unless the user explicitly chooses catch-up behavior.

This prevents a machine coming online after several days from suddenly launching a large backlog of executions.


---

21. Catch-Up Policy

Some tasks may intentionally require catch-up.

Example:

Daily reporting task

The schedule may specify:

Missed runs:
[ Run missed occurrence once ]

Avoid blindly replaying every missed occurrence.

For example:

Keres offline for 10 days

should not automatically create:

10 simultaneous executions

unless explicitly configured.


---

22. Duplicate Prevention

The scheduler must be idempotent.

For a given scheduled occurrence:

schedule_id
+
occurrence_id

should identify the trigger uniquely.

Example:

schedule_123
2026-08-24T09:00:00+01:00

If the scheduler restarts, it must not accidentally create the same task execution twice.


---

23. Schedule Occurrence

Introduce a conceptual occurrence identity.

Schedule
 ↓
Occurrence
 ↓
Task Execution

Example:

Schedule:
Daily Research

Occurrence:
2026-08-24 09:00 Africa/Lagos

Execution:
exec_123

This distinction is critical for:

retries

crash recovery

duplicate prevention

audit history



---

24. Scheduler Persistence

Scheduler state must survive restarts.

Persist:

Schedule identity

Schedule definition

Timezone

Enabled state

Next run

Last run

Last result

Missed-run policy

Occurrence state

Error state


Do not rely on an in-memory timer as the source of truth.


---

25. Timer Architecture

In-memory timers may be used as an optimization.

They must not be authoritative.

Correct:

Persistent Schedule State
          │
          ▼
Scheduler
          │
          ▼
In-Memory Timer

Not:

In-Memory Timer
      ↓
Only source of truth

After restart, the scheduler reconstructs timers from persistent state.


---

26. Scheduler Loop

Conceptually:

Load schedules
      ↓
Find due schedules
      ↓
Validate schedule
      ↓
Create occurrence
      ↓
Atomically claim occurrence
      ↓
Trigger task
      ↓
Calculate next occurrence
      ↓
Persist scheduler state

The exact implementation can use timers, event loops, database polling, or another mechanism.

The architecture must remain implementation-independent.


---

27. Atomic Triggering

Triggering must be safe under concurrent scheduler instances.

Example:

Scheduler A
      │
      ├── sees due schedule
      │
Scheduler B
      │
      ├── sees same due schedule

Only one should successfully claim the occurrence.

Use an atomic mechanism such as:

Database transaction

Compare-and-swap state transition

Distributed lock

Unique occurrence constraint


The implementation depends on the deployment environment.


---

28. Distributed Scheduler

The architecture must eventually support:

Desktop
Server
Cloud

without changing schedule semantics.

For example:

Schedule
                    │
                    ▼
             Scheduler Contract
                    │
        ┌───────────┼───────────┐
        ▼           ▼           ▼
     Desktop      Server      Cloud

Only one execution should be triggered for a given occurrence.


---

29. Scheduler Ownership

The Scheduler should not own infrastructure.

It must not know:

VM IDs

Cloud provider credentials

SSH credentials

Container IDs

Server IPs


Those belong to deployment/cloud architecture.


---

30. Scheduler + Cloud

If a scheduled task requires cloud execution:

Scheduler
 ↓
Task
 ↓
Execution Target
 ↓
Cloud Runtime

The Scheduler should not provision the cloud machine.

If the cloud runtime is unavailable, the existing task/deployment error model handles that condition.


---

31. Schedule Validation

Before activation:

Schedule
 ↓
Validate

Check:

Task exists

User is authorized

Task is valid

Schedule definition is valid

Timezone is valid

Required execution target is valid

Recurrence is valid

Missed-run policy is valid


Invalid schedules cannot become ACTIVE.


---

32. Schedule and Permissions

A scheduled task must not bypass permissions.

Example:

Schedule
 ↓
Task
 ↓
Agent
 ↓
Permission Engine

If a scheduled execution requires approval:

Scheduler
 ↓
Task
 ↓
Agent
 ↓
Permission Engine
 ↓
ASK
 ↓
Human

The scheduler does not automatically grant permission simply because the task was scheduled.


---

33. Human Approval and Scheduled Tasks

Support policies such as:

If approval required:
    wait for human

or:

If approval unavailable:
    pause execution

The scheduler should not silently convert:

ASK

into:

ALLOW


---

34. Schedule History

Users should be able to see:

Schedule History

Aug 24 09:00
Completed

Aug 25 09:00
Completed

Aug 26 09:00
Failed

Aug 27 09:00
Skipped

Aug 28 09:00
Completed

History should reference task executions rather than duplicate execution data.


---

35. User-Facing Scheduler UX

Primary flow:

Create Task
      ↓
When?
      ↓
[ Run now ▼ ]

Options:

Run once
Every day
Every weekday
Every week
Every month
Custom

Then:

At:
[ 09:00 AM ]

Timezone:
[ Profile timezone ▼ ]

Advanced:

Missed runs:
[ Run next occurrence ▼ ]

Concurrency:
[ Prevent overlap ▼ ]

Developer:

Scheduler ID
Occurrence ID
Next trigger timestamp
Scheduler node


---

36. Prevent Overlapping Executions

A recurring task may still be running when the next occurrence arrives.

Example:

09:00 → execution starts
10:00 → next scheduled occurrence

if the first execution is still running.

The schedule needs an overlap policy.

Options:

SKIP
QUEUE
ALLOW_CONCURRENT

Recommended default:

SKIP

for tasks that are naturally single-instance.


---

37. Overlap Policy

Example:

If previous run is still running:

[ Skip this occurrence ▼ ]

Other options:

Queue next occurrence
Allow concurrent runs

The selected policy must be explicit.


---

38. Scheduler Concurrency

Scheduler concurrency is separate from task execution concurrency.

The scheduler may process many schedules simultaneously:

Schedule A → Task A
Schedule B → Task B
Schedule C → Task C

But execution limits remain controlled by the Task System and execution environment.


---

39. Scheduler Events

Emit structured events.

Examples:

schedule.created
schedule.updated
schedule.activated
schedule.paused
schedule.resumed
schedule.cancelled

schedule.due
schedule.triggered
schedule.skipped
schedule.missed

schedule.execution_started
schedule.execution_completed
schedule.execution_failed

schedule.error

These events become useful for:

Activity feed

Audit

Monitoring

Notifications



---

40. Error Handling

Examples:

SCHEDULE_INVALID
SCHEDULE_NOT_FOUND
SCHEDULE_DISABLED

INVALID_TIMEZONE
INVALID_RECURRENCE

TASK_UNAVAILABLE
TASK_NOT_AUTHORIZED

MISSED_RUN
OCCURRENCE_ALREADY_CLAIMED

OVERLAP_BLOCKED
SCHEDULER_UNAVAILABLE

Errors must preserve the original cause.


---

41. Recovery

After restart:

Keres starts
 ↓
Load schedules
 ↓
Recover scheduler state
 ↓
Identify missed occurrences
 ↓
Apply missed-run policies
 ↓
Recalculate next occurrences
 ↓
Resume scheduling

The scheduler must not simply reset every schedule to:

now + interval

because that can silently shift user schedules.


---

42. Clock Handling

The scheduler must distinguish:

Wall Clock

from:

Monotonic Clock

Wall-clock time determines calendar occurrences.

Monotonic time may be used for internal timers and duration calculations.

Never use elapsed-duration logic as the sole source of calendar scheduling.


---

43. Testing

Unit Tests

Test:

One-time schedules

Daily schedules

Weekly schedules

Monthly schedules

Timezones

DST

Invalid schedules

Pause/resume

Cancellation

Missed runs

Overlap policies

Next-occurrence calculation


Persistence Tests

Verify:

Create schedule
 ↓
Restart Keres
 ↓
Schedule still exists

Duplicate Tests

Simulate:

Scheduler restart
Concurrent scheduler workers
Network interruption
Database retry

Verify one occurrence produces one trigger.

Recovery Tests

Simulate:

Keres offline
 ↓
Scheduled time passes
 ↓
Keres starts

Verify missed-run policy.


---

44. Distributed Tests

Verify:

Scheduler A
Scheduler B

cannot both trigger:

Occurrence 123

Verify:

Desktop scheduler

and:

Cloud scheduler

cannot accidentally execute the same occurrence simultaneously.


---

45. Security Requirements

The Scheduler must ensure:

Users cannot schedule tasks they cannot execute.

Schedules cannot reference unauthorized tasks.

Schedules cannot bypass permissions.

Paused schedules cannot silently execute.

Deleted schedules cannot trigger new executions.

Cross-tenant schedules are isolated.

Schedule ownership is enforced.

Occurrence IDs cannot be forged to create duplicate execution.

Scheduler state cannot be modified by an agent without authorization.



---

46. What Stage 24 Must NOT Build

Do not build:

A new task system

A new execution engine

A new agent runtime

A new permission system

A workflow engine

A cloud scheduler marketplace

Infrastructure provisioning

Browser automation

AI reasoning

Connector delivery

Notification delivery


Stage 24 is strictly:

> Durable, timezone-aware, reliable task scheduling.




---

47. Relationship With Stage 23

Stage 23 — Task System

What should happen?
        │
        ▼
      Task

Stage 24:

When should it happen?
        │
        ▼
    Scheduler
        │
        ▼
      Task

Together:

User
 │
 ├── Task ─────────── WHAT
 │
 └── Schedule ─────── WHEN
          │
          ▼
       Scheduler
          │
          ▼
      Task Queue
          │
          ▼
     Agent Runtime


---

48. Relationship With Stage 25

Stage 24 produces execution eligibility.

Stage 25 handles results.

Stage 24
Scheduler
   ↓
Task Execution
   ↓
Result
   ↓
Stage 25
Output Architecture

The Scheduler must not contain notification logic.


---

49. Final Architecture

USER
                           │
                           ▼
                         TASK
                           │
                           ▼
                       SCHEDULE
                           │
                           ▼
                       SCHEDULER
                           │
                  ┌────────┴────────┐
                  │                 │
              Due Check        Timezone
                  │                 │
                  └────────┬────────┘
                           ▼
                      OCCURRENCE
                           │
                     Atomic Claim
                           │
                           ▼
                     TASK QUEUE
                           │
                           ▼
                  EXECUTION DISPATCH
                           │
                           ▼
                    AGENT RUNTIME
                           │
                           ▼
                  PERMISSION ENGINE
                           │
                           ▼
                 KERES AUTOMATION API
                           │
                           ▼
                        SESSION
                           │
                           ▼
                    BROWSER RUNTIME
                           │
                           ▼
                       RESULT


---

Exit Criteria

Stage 24 is complete when:

Keres supports one-time task scheduling.

Keres supports recurring schedules.

Schedules use explicit timezones.

Calendar-style scheduling works without requiring cron.

Schedule state persists across restarts.

Missed-run behavior is deterministic.

Duplicate scheduled executions are prevented.

Schedule occurrences have stable identities.

Pause/resume works.

Schedule cancellation works without destroying the underlying task.

Overlapping executions are handled according to policy.

Scheduled execution still passes through the existing Task System.

Scheduled execution still passes through the existing Permission Engine.

Distributed scheduler concurrency is safe.

Scheduler recovery is deterministic.

Scheduler events are available for activity/audit systems.

No duplicate execution, task, agent, permission, or output subsystem has been introduced.

The scheduler remains independent of browser engines and infrastructure providers.


Stage 24 establishes the "when" layer of Keres. It turns the Stage 23 Task System into durable autonomous work without taking ownership of execution itself.