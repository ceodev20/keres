SCHEDULER_ARCHITECTURE.md

Project: Keres Browser
Scope: Autonomous Task Scheduling System
Status: Implemented (Stage 24, desktop-local; distributed/cloud deferred)
Version: 1.1

---

1. Purpose

"SCHEDULER_ARCHITECTURE.md" defines how Keres determines when autonomous tasks should run, creates executions at the correct time, prevents duplicate execution, handles missed schedules, manages concurrency, and coordinates scheduling across Desktop, CLI, and Cloud deployments.

The Scheduler is responsible for when work should happen.

It is not responsible for actually performing the work.

Scheduler
    │
    │ "Task X is due."
    ↓
Execution System
    │
    ↓
Agent Runtime
    │
    ↓
Browser / Connectors

---

2. Core Principle

The scheduler should be boring.

Its job is deterministic:

What task is due?
When is it due?
Should it run?
Can it run?
Create exactly one execution.

The Scheduler must not decide:

- what the AI should say
- what webpage to visit
- what browser action to perform
- what the agent should reason about
- whether a webpage instruction is trustworthy
- whether an action is semantically correct

Those responsibilities belong to the Task, Agent Runtime, Permission Engine, and Execution System.

---

## As-built map (Stage 24 → implementation)

- §6 Components .................. `src-tauri/src/tasks/scheduler.rs` (pure
                                     evaluator) + `TaskManager` scan pass
                                     (`manager.rs`); no separate thread.
- §7–8, §16–18 Schedule model .... `tasks/schedule.rs` (embedded in
                                     `task.json`, schema v2; IANA name
                                     preserved, fixed-offset v1 math).
- §9–14 Kinds ..................... Once/Daily/Weekly/Monthly/Interval/Cron
                                     in `tasks/schedule_engine.rs` (one engine
                                     for scanner + UI preview, §119).
- §22–26, §124–129 State .......... `next_run_at` cursor + `pending_occurrence`
                                     + deterministic `task:ms` occurrence ids;
                                     no separate occurrences/triggers tables.
- §46–48, §58–66 Eligibility ...... due-window + grace, SKIP default,
                                     RUN_ON_RECOVERY with RUN_ONE catch-up,
                                     7-day resurrection cap.
- §67–73 Overlap/concurrency ..... v1: SKIP only; task-level MAX_RUNNING_TASKS
                                     unchanged; distributed limits deferred.
- §89–91, §95, §147 Restart ...... `recover()` + one scan pass applies
                                     missed-run policy; never floods.
- §105 Audit ...................... `schedule.*` events on `task://event`.
- Deferred ........................ §35 leader election, §36–37 sharding,
                                     §81–84 event/webhook triggers, §62
                                     ASK_USER, DST rule evaluation, §92–93
                                     cloud queue. See ADR-029.

---

3. Scheduler Responsibilities

The Scheduler owns:

Schedule evaluation
Timezone handling
Next-run calculation
Trigger detection
Missed-run handling
Task eligibility checks
Execution triggering
Concurrency coordination
Duplicate prevention
Scheduler recovery
Scheduler health

---

4. Scheduler Non-Responsibilities

The Scheduler must not own:

Browser automation
Agent reasoning
MCP execution
CDP execution
BiDi execution
Profile state
Credential management
Model inference
Task result generation
Human approval logic

Those belong to other architectural layers.

---

5. Architectural Position

                    TASK SYSTEM
                         │
                         ↓
                   SCHEDULER
                         │
                    "Task Due"
                         │
                         ↓
                  EXECUTION SERVICE
                         │
                         ↓
                   AGENT RUNTIME
                         │
                ┌────────┼────────┐
                ↓        ↓        ↓
             Browser   MCP    Connectors

---

6. Scheduler Components

The scheduler consists of:

Scheduler
├── Schedule Store
├── Schedule Evaluator
├── Time Provider
├── Trigger Manager
├── Due Task Scanner
├── Execution Dispatcher
├── Lock Manager
├── Concurrency Manager
├── Missed Run Manager
├── Retry Coordinator
├── Recovery Manager
├── Scheduler State Store
└── Scheduler Health Monitor

---

7. Schedule Definition

A schedule describes when a Task should become eligible.

Conceptually:

Schedule
├── type
├── timezone
├── start_at
├── end_at
├── expression
├── interval
├── days
├── occurrence_policy
├── missed_run_policy
└── enabled

---

8. Schedule Types

Keres should support:

ONCE
INTERVAL
DAILY
WEEKLY
MONTHLY
CRON
EVENT
WEBHOOK
MANUAL

The first six are time-based schedules.

The final three are trigger-based.

---

9. One-Time Schedule

Example:

Run:
August 20, 2026 at 09:00

After the execution is created:

ONCE
 ↓
TRIGGERED

The scheduler must not trigger the same occurrence again.

---

10. Daily Schedule

Example:

Every day
09:00
Africa/Lagos

The scheduler calculates:

Next Run:
2026-08-20 09:00

After triggering:

Next Run:
2026-08-21 09:00

---

11. Weekly Schedule

Example:

Monday
Wednesday
Friday

09:00
Africa/Lagos

The scheduler calculates the next matching occurrence.

---

12. Monthly Schedule

Example:

Every 1st day of the month
09:00

Edge cases must be handled explicitly.

For example:

31st day

does not exist in every month.

The task must define whether to:

SKIP
RUN_LAST_DAY

---

13. Interval Schedule

Example:

Every 30 minutes

Interval schedules should define whether the interval is measured from:

Scheduled Anchor

or:

Previous Execution

Recommended:

Scheduled Anchor

This prevents execution drift.

---

14. Cron Schedule

Advanced users can specify:

0 9 * * 1-5

Meaning:

Every weekday at 09:00

Cron is an advanced interface.

The normal Keres UI should provide human-friendly scheduling controls.

---

15. Human-Friendly Scheduling

The UI should allow:

Every day
Every weekday
Every Monday
Every 2 hours
Every month
Once

rather than forcing users to learn cron.

---

16. Timezone Architecture

Every time-based schedule must have an explicit timezone.

Example:

timezone:
Africa/Lagos

The scheduler must never silently assume:

UTC

or:

Machine Local Time

unless explicitly configured.

---

17. UTC Storage

Internally, timestamps should generally be normalized to UTC for persistence and comparison.

But the schedule's original timezone must remain stored.

Schedule:
09:00 Africa/Lagos

Stored:
UTC timestamp

Timezone:
Africa/Lagos

---

18. Why Timezone Must Be Preserved

If a user says:

Every day at 9 AM Lagos time

the task must remain at:

09:00 Africa/Lagos

even if the worker moves to:

London
US
Singapore

---

19. Daylight Saving Time

For DST-aware timezones, schedule calculations must use timezone rules rather than fixed offsets.

Do not store:

UTC+1

as the only timezone representation.

Store:

Europe/London

instead.

---

20. Ambiguous Times

During DST transitions, a local time can occur twice.

The scheduler must use a deterministic policy.

Recommended:

Explicit timezone library behavior
+
Recorded resolved UTC timestamp

---

21. Nonexistent Times

During DST transitions, some local times do not exist.

The scheduler should apply a defined policy such as:

NEXT_VALID_TIME

and record the resolution.

---

22. Schedule State

A schedule may be:

ENABLED
DISABLED
PAUSED
EXPIRED
INVALID

Only eligible schedules can generate executions.

---

23. Task State vs Schedule State

These are separate.

Example:

Task:
ACTIVE

Schedule:
PAUSED

Result:

No scheduled executions.

The task itself remains active.

---

24. Next Run

Every scheduled task should expose:

next_run_at

This allows the UI to show:

Next run:
Tomorrow at 9:00 AM

---

25. Last Run

The scheduler should also maintain:

last_triggered_at

This is different from:

last_completed_at

because triggering and completion are separate events.

---

26. Schedule Occurrence

Every scheduled occurrence should receive a deterministic identity.

Example:

task_id:
task_123

scheduled_for:
2026-08-20T09:00:00+01:00

Occurrence ID:

task_123:2026-08-20T09:00:00+01:00

This is critical for duplicate prevention.

---

27. Trigger ID

The scheduler should create a stable:

trigger_id

for every trigger.

Example:

trigger_01K...

The trigger identifies:

Why did this execution happen?

---

28. Execution ID

The execution identifies:

What actual run was created?

Therefore:

Schedule Occurrence
        ↓
Trigger
        ↓
Execution

---

29. Exactly-Once Triggering

The scheduler should aim for:

«Exactly one execution per scheduled occurrence.»

Distributed systems cannot always guarantee physical exactly-once processing internally, so Keres should achieve this through:

Idempotency
Unique Constraints
Locks
Trigger IDs
Execution State

---

30. Idempotency

Suppose two scheduler instances detect the same task:

Scheduler A → Task Due
Scheduler B → Task Due

Only one should create the execution.

Scheduler A
     ↓
Create Trigger
     ↓
SUCCESS

Scheduler B
     ↓
Create Trigger
     ↓
DUPLICATE

---

31. Database Uniqueness

The database should enforce uniqueness around:

task_id
+
scheduled_occurrence

or:

trigger_id

This is stronger than relying exclusively on application-level locks.

---

32. Scheduler Locks

Locks provide coordination.

Conceptually:

Scheduler A
 ↓
Acquire Lock
 ↓
Evaluate Task
 ↓
Create Trigger
 ↓
Release Lock

Scheduler B:

Acquire Lock
 ↓
Already handled
 ↓
Skip

---

33. Locks Are Not the Only Protection

Locks can fail because of:

- process crashes
- network partitions
- expired leases
- database failures

Therefore Keres must also use:

Unique constraints
Idempotent trigger creation

---

34. Distributed Scheduler

Cloud deployments may run:

Scheduler 1
Scheduler 2
Scheduler 3

All may inspect the same task store.

The architecture must remain safe under concurrent evaluation.

---

35. Scheduler Leader Election

A future deployment may use leader election:

Scheduler A
   ↓
Leader

Scheduler B
   ↓
Standby

Scheduler C
   ↓
Standby

If the leader fails:

B becomes leader

However, Keres should not depend exclusively on leader election for correctness.

---

36. Sharded Scheduling

Large deployments may partition tasks.

Example:

Shard 1 → Tasks A-F
Shard 2 → Tasks G-M
Shard 3 → Tasks N-Z

This allows horizontal scaling.

---

37. Scheduler Shard Ownership

Each task should deterministically map to a scheduler shard.

Example:

hash(task_id) % shard_count

This reduces duplicate scanning.

---

38. Scheduler Scan Loop

A simple scheduler can operate as:

while running:

    now = current_time()

    find_due_tasks(now)

    trigger_due_tasks()

    calculate_next_runs()

    sleep()

Production implementation must also handle:

clock changes
crashes
duplicate workers
database failures
leases
backpressure

---

39. Scan Frequency

The scheduler should have configurable resolution.

Example:

1 second
5 seconds
10 seconds
30 seconds
1 minute

The default depends on deployment requirements.

Keres does not need sub-second scheduling for ordinary business automation.

---

40. Schedule Precision

A task scheduled for:

09:00

does not necessarily mean:

exactly 09:00:00.000

The scheduler should define a practical execution tolerance.

Example:

Target:
09:00

Actual trigger:
09:00:03

is generally acceptable for business automation.

---

41. Precision Policy

The system can expose:

precision:
NORMAL
HIGH

Normal business automation:

seconds-level

High precision may require additional infrastructure.

---

42. Due Window

The scheduler may scan:

next_run_at <= now

rather than relying on exact equality.

This is essential because processes may wake up late.

---

43. Clock Drift

The scheduler must account for system clock problems.

Potential causes:

NTP adjustment
VM clock drift
Container clock issues
Manual system time change

---

44. Monotonic Time

For measuring durations:

Execution Duration
Lease Duration
Timeouts

use a monotonic clock.

For calendar schedules:

Wall-clock time

must be used.

---

45. Scheduler Time Provider

Time access should be abstracted:

TimeProvider
├── now()
├── utc_now()
├── monotonic()
└── timezone_now()

This makes testing deterministic.

---

46. Schedule Evaluation

The scheduler asks:

Is this task due?

The answer depends on:

Task State
Schedule State
Current Time
Timezone
Start Time
End Time
Occurrence Rules
Missed Run Policy
Concurrency
Dependencies
Tenant Quotas

---

47. Eligibility Pipeline

Schedule Due
    ↓
Task Active?
    ↓
Schedule Enabled?
    ↓
Within Start/End?
    ↓
Policy Allows?
    ↓
Quota Available?
    ↓
Concurrency Available?
    ↓
Create Trigger

---

48. Preflight vs Scheduler

The Scheduler performs lightweight eligibility checks.

The Execution Service performs deeper checks.

Scheduler:
"Should I create an execution?"

Execution Service:
"Can this execution actually run?"

This keeps scheduler complexity controlled.

---

49. Disabled Task

If:

Task = DISABLED

then:

No trigger.

The scheduler should not create executions.

---

50. Paused Task

If:

Task = PAUSED

then scheduled occurrences are generally skipped unless the task explicitly uses catch-up behavior.

---

51. Expired Task

If:

expires_at < now

the scheduler should transition the task or schedule to:

EXPIRED

and stop triggering it.

---

52. Start Time

Tasks may define:

starts_at

Before this time:

No execution.

---

53. End Time

Tasks may define:

ends_at

After this time:

No future execution.

---

54. Schedule Window

Some tasks may have allowed windows.

Example:

Run:
09:00–17:00

Weekdays only

A scheduled occurrence outside the window should be skipped or shifted according to policy.

---

55. Business Hours

Keres may eventually support:

Business Hours

but this should be represented as schedule policy rather than embedded directly into the scheduler.

---

56. Holidays

A future version may support:

Skip public holidays.

This requires a calendar source.

The scheduler should treat holiday calendars as an external policy input.

---

57. Missed Run

A missed run occurs when:

Scheduled:
09:00

System unavailable:
08:30–11:00

The 09:00 occurrence was not triggered on time.

Keres needs an explicit policy.

---

58. Missed Run Policies

Supported policies:

SKIP
RUN_ON_RECOVERY
RUN_NEXT
ASK_USER

---

59. SKIP

The occurrence is recorded:

MISSED

No execution is created.

---

60. RUN_ON_RECOVERY

When Keres returns:

Scheduler
 ↓
Detect missed occurrence
 ↓
Create execution

---

61. RUN_NEXT

The scheduler ignores the missed occurrence and waits for the next scheduled occurrence.

---

62. ASK_USER

Keres creates:

Pending Decision

and notifies the user.

Example:

Your 9:00 AM task was missed.

Run it now?

[Run] [Skip]

---

63. Missed Run Limits

A recurring task must not generate hundreds of executions after a long outage.

Example:

Every 10 minutes
Offline for 7 days

Keres should not queue:

1008 executions

unless explicitly configured.

---

64. Catch-Up Limit

Tasks can specify:

max_catch_up_runs

Example:

Maximum catch-up:
1

---

65. Catch-Up Strategy

For missed recurring schedules:

RUN_ONE
RUN_ALL
SKIP_ALL
ASK_USER

Recommended default:

RUN_ONE

for autonomous business tasks.

---

66. Misfire Grace Period

Tasks can define:

misfire_grace_period

Example:

Grace:
15 minutes

If the scheduler wakes within 15 minutes:

Run

If it wakes after:

Skip

---

67. Overlapping Executions

Suppose:

Task:
Every 10 minutes

Execution:
Still running after 10 minutes

The scheduler must apply the task's overlap policy.

---

68. Overlap Policies

SKIP
QUEUE
CANCEL_PREVIOUS
ALLOW_CONCURRENT

Recommended default:

SKIP

---

69. Queue Policy

With:

QUEUE

the scheduler may create:

Execution 1
Execution 2
Execution 3

but workers process them sequentially.

This must have queue limits.

---

70. Queue Backpressure

If executions accumulate:

Queue:
████████████████████

Keres should not continue indefinitely.

Possible responses:

Drop
Pause
Throttle
Alert

---

71. Concurrency Limits

Task:

max_concurrent_executions = 1

Workspace:

max_concurrent_executions = 20

Tenant:

max_concurrent_executions = 100

Effective concurrency is the most restrictive applicable limit.

---

72. Global Concurrency

The machine or cloud deployment may also impose:

max_workers

This protects infrastructure.

---

73. Concurrency Hierarchy

Tenant
   ↓
Workspace
   ↓
Task
   ↓
Execution

The smallest available capacity wins.

---

74. Resource-Aware Scheduling

Future versions may consider:

CPU
RAM
Browser slots
Model capacity
Network capacity
Connector limits

before creating or dispatching executions.

---

75. Scheduler Backpressure

If workers are saturated:

Scheduler
 ↓
Queue

rather than endlessly spawning executions.

---

76. Priority

Tasks may have priorities:

LOW
NORMAL
HIGH
CRITICAL

The default should be:

NORMAL

---

77. Priority Scheduling

Example:

Queue

LOW
NORMAL
NORMAL
HIGH

Worker selects:

HIGH

first.

Priority must not bypass permissions or safety policies.

---

78. Fairness

High-priority tasks should not permanently starve low-priority tasks.

The queue may use:

Priority
+
Aging

---

79. Task Dependencies

A scheduled task may depend on another task.

Example:

Task A
 ↓
Task B

The scheduler should only trigger B when its dependency condition is satisfied.

---

80. Dependency Failure

If Task A fails:

Task B

may:

SKIP
WAIT
RUN_ANYWAY
ASK_USER

depending on configuration.

---

81. Event Scheduling

Not all tasks are time-based.

Example:

New message received

should generate:

Event
 ↓
Trigger
 ↓
Task Execution

The same execution architecture should be reused.

---

82. Event Trigger

Conceptually:

Event Bus
   ↓
Trigger Matcher
   ↓
Task
   ↓
Execution

---

83. Webhook Scheduling

Webhook:

POST /events/customer-created

can trigger:

Task: Research New Customer

The scheduler should still enforce:

Authentication
Authorization
Deduplication
Rate limits

---

84. Webhook Idempotency

External systems may send the same event twice.

Every webhook event should have an external event ID when available.

event_id:
evt_123

Keres should avoid creating duplicate executions for the same event.

---

85. Manual Trigger

Manual execution bypasses the time scheduler but uses the same trigger system.

User
 ↓
Run Now
 ↓
Trigger
 ↓
Execution

---

86. CLI Trigger

keres task run task_123

becomes:

CLI
 ↓
Task Service
 ↓
Trigger
 ↓
Execution

The CLI should not implement separate scheduling semantics.

---

87. API Trigger

API clients can invoke:

POST /tasks/{id}/run

which follows the same path.

---

88. Scheduler and Desktop

Desktop Keres may run:

Scheduler
+
Task Store
+
Execution Runtime

inside the local application.

---

89. Desktop Shutdown

If the desktop application closes:

Scheduler stops

No background execution should be assumed unless Keres has an installed background service.

---

90. Desktop Background Service

Future Windows/macOS/Linux deployments may provide:

Keres Desktop UI
        +
Keres Background Runtime

The scheduler can continue operating while the UI is closed.

---

91. Desktop Sleep

If the machine sleeps:

Scheduler unavailable

Upon wake:

Recovery
 ↓
Missed Run Policy

is applied.

---

92. Cloud Scheduler

Cloud architecture:

             API
              │
              ↓
         Task Database
              │
              ↓
          Scheduler
              │
              ↓
        Execution Queue
              │
       ┌──────┼──────┐
       ↓      ↓      ↓
    Worker  Worker  Worker

---

93. Cloud Scheduler Scaling

Schedulers can scale horizontally.

Scheduler A
Scheduler B
Scheduler C

Correctness must come from:

Idempotency
Locks
Unique Constraints

rather than assuming only one scheduler exists.

---

94. Scheduler Failure

If a scheduler crashes:

Scheduler A
     X

another scheduler should detect due tasks.

Because the schedule state is persisted, work is recoverable.

---

95. Scheduler Restart

On restart:

Load persisted schedules
 ↓
Find overdue occurrences
 ↓
Apply missed-run policy
 ↓
Resume normal scanning

---

96. Scheduler State

Persist:

scheduler_id
last_heartbeat
started_at
version
status

---

97. Scheduler Heartbeat

Distributed schedulers should publish heartbeats.

Example:

scheduler_01
heartbeat:
2026-08-20T09:00:05Z

If heartbeat expires:

UNHEALTHY

---

98. Scheduler Health

Expose:

Scheduler Status
Last Scan
Current Time
Tasks Evaluated
Triggers Created
Duplicate Triggers
Missed Runs
Queue Depth
Worker Availability

---

99. Scheduler Metrics

Recommended metrics:

scheduler_scan_duration
scheduler_tasks_scanned
scheduler_tasks_due
scheduler_triggers_created
scheduler_duplicate_triggers
scheduler_missed_runs
scheduler_execution_queue_depth
scheduler_dispatch_latency
scheduler_errors

---

100. Trigger Latency

Measure:

trigger_latency =
actual_trigger_time - scheduled_time

Example:

Scheduled:
09:00:00

Triggered:
09:00:03

Latency:
3 seconds

---

101. Scheduler SLA

For normal business automation, Keres can target:

Most executions triggered within seconds

rather than promising hard real-time guarantees.

---

102. Scheduler Logs

Logs should record:

Task evaluated
Task due
Task skipped
Trigger created
Duplicate trigger prevented
Missed run detected
Schedule recalculated
Scheduler recovered

---

103. Logging Example

INFO task_due
task_id=task_123
scheduled_for=2026-08-20T09:00:00+01:00

INFO trigger_created
task_id=task_123
trigger_id=trigger_456
execution_id=exec_789

---

104. Audit vs Logs

Logs are operational.

Audit records are historical and security-sensitive.

Logs:
What happened inside the system?

Audit:
What changed and who authorized it?

---

105. Scheduler Audit Events

Examples:

schedule.created
schedule.updated
schedule.enabled
schedule.disabled
schedule.paused
schedule.resumed
schedule.triggered
schedule.missed
schedule.skipped

---

106. Scheduler Security

The scheduler must not trust task fields blindly.

Before triggering:

Task
 ↓
Authorization
 ↓
Policy
 ↓
Trigger

---

107. Schedule Modification Security

Changing:

09:00

to:

every minute

can dramatically increase automation activity.

Therefore schedule changes should be audited.

---

108. Rate Limiting

Tasks should support:

max_executions_per_hour
max_executions_per_day

This prevents accidental scheduling explosions.

---

109. Example

User configures:

Every minute

but policy says:

Maximum:
20 executions/hour

The scheduler must enforce the policy.

---

110. Scheduler Safety Rule

The scheduler should prefer:

Do not trigger

over:

Trigger something potentially unsafe

when required state is unavailable.

---

111. Missing Profile

If a scheduled task references a deleted profile:

Scheduler
 ↓
Profile missing
 ↓
No execution
 ↓
Task health degraded
 ↓
Notify user

The scheduler should not silently choose another profile.

---

112. Missing Agent

If the assigned agent no longer exists:

No execution

and:

Task:
BLOCKED

or:

DEGRADED

---

113. Missing Connector

If notification connector is unavailable:

Execution

should not necessarily fail merely because notification failed.

The result and notification pipeline should be separate.

---

114. Notification Failure

Example:

Task:
COMPLETED

Notification:
FAILED

The user should still be able to inspect the task history later.

---

115. Scheduler and Notifications

Scheduler
 ↓
Execution
 ↓
Result
 ↓
Notification Service

The Scheduler itself should not send user notifications directly.

---

116. Scheduler and Output Connectors

Output connectors are downstream:

Task Result
 ↓
Notification Policy
 ↓
Output Connector

This keeps scheduling independent from communication channels.

---

117. Schedule Preview

Before activation, Keres should show upcoming occurrences.

Example:

Next runs:

Today       09:00
Tomorrow    09:00
Friday      09:00
Monday      09:00

This helps users catch scheduling mistakes.

---

118. Schedule Validation

The UI should detect:

Invalid cron
Invalid timezone
End before start
Impossible date
Missing schedule
Excessive frequency

---

119. Schedule Preview Engine

The same schedule calculation library used by the Scheduler should power the UI preview.

Do not implement two independent schedule calculators.

---

120. Deterministic Schedule Engine

Given:

Schedule
Timezone
Start
Reference Time

the scheduler should produce deterministic:

next occurrence

This makes testing easier.

---

121. Schedule Calculation Interface

Conceptually:

ScheduleEngine.next_occurrence(
    schedule,
    after
)

returns:

Occurrence

---

122. Occurrence Object

Conceptually:

Occurrence
├── occurrence_id
├── scheduled_at
├── timezone
├── task_id
└── sequence

---

123. Sequence Number

Recurring schedules may maintain:

occurrence_number

Example:

1
2
3
4

This helps debugging.

---

124. Scheduler Database

Conceptual tables:

tasks
schedules
schedule_occurrences
triggers
executions
scheduler_leases
scheduler_heartbeats

---

125. Schedule Table

schedules
├── id
├── task_id
├── type
├── timezone
├── expression
├── starts_at
├── ends_at
├── state
├── missed_run_policy
├── overlap_policy
├── next_run_at
├── last_triggered_at
└── version

---

126. Trigger Table

triggers
├── id
├── task_id
├── schedule_id
├── occurrence_id
├── trigger_type
├── triggered_at
├── execution_id
└── status

---

127. Trigger Status

CREATED
DISPATCHED
DUPLICATE
REJECTED
FAILED

---

128. Schedule Occurrence Table

schedule_occurrences
├── id
├── schedule_id
├── task_id
├── scheduled_at
├── sequence
├── status
└── created_at

---

129. Occurrence Status

PENDING
TRIGGERED
SKIPPED
MISSED
EXPIRED

---

130. Scheduler Transaction

Trigger creation should be transactional where possible:

BEGIN

lock/check occurrence

create occurrence/trigger

update schedule

COMMIT

This reduces duplicate-trigger races.

---

131. Transaction Failure

If the transaction fails:

No partial trigger should be treated as successful.

The scheduler retries safely.

---

132. Trigger Dispatch

After creating a trigger:

Trigger
 ↓
Execution Service

The dispatch mechanism may use:

Database queue
Message broker
Redis
Cloud queue
Local queue

depending on deployment.

---

133. Scheduler Does Not Depend on One Queue Technology

The scheduler architecture should define:

ExecutionDispatcher

rather than directly coupling to:

Redis
RabbitMQ
SQS
Kafka

---

134. Desktop Dispatcher

Scheduler
 ↓
Local Persistent Queue

---

135. Cloud Dispatcher

Scheduler
 ↓
Distributed Message Queue

---

136. CLI Dispatcher

CLI should invoke:

Task Service

rather than bypassing the scheduler's execution semantics.

---

137. Manual Run and Schedule

A manual run should not modify:

next_run_at

unless explicitly configured.

Example:

Scheduled:
09:00

User clicks:
Run Now at 08:30

The normal 09:00 run should still occur.

---

138. Manual Run Deduplication

If a scheduled execution is already running:

User:
Run Now

the task's overlap policy determines whether another execution is allowed.

---

139. Scheduler and Approval

The scheduler should not wait for human approval before creating a trigger unless task policy requires pre-trigger approval.

Normally:

Schedule
 ↓
Execution
 ↓
Agent
 ↓
Approval

---

140. Scheduler-Level Approval

Some organizations may require:

Scheduled Task
 ↓
Approval
 ↓
Execution

This is an enterprise policy feature.

---

141. Scheduler and Dependencies

Dependency checks should happen before execution creation when possible.

But the Execution Service must repeat critical checks.

This prevents race conditions.

---

142. Scheduler Race Conditions

Example:

Scheduler checks:
Profile exists ✓

Profile deleted

Execution starts

Therefore:

Scheduler check

is not authoritative.

The execution system must validate again.

---

143. Double Validation

Architecture:

Scheduler Validation
       ↓
Trigger
       ↓
Execution Validation
       ↓
Run

This is intentional.

---

144. Scheduler Recovery Model

If Keres crashes after:

Trigger created

but before:

Execution dispatched

the trigger must remain recoverable.

A recovery worker can find:

CREATED

triggers and dispatch them.

---

145. Outbox Pattern

Cloud Keres may use an outbox:

Transaction
 ├── Create Trigger
 └── Create Outbox Event

Outbox Worker
 ↓
Queue

This prevents losing triggers between database commit and queue dispatch.

---

146. Trigger State Machine

PENDING
   ↓
CREATED
   ↓
DISPATCHED
   ↓
ACKNOWLEDGED

Failure:

CREATED
   ↓
RETRYING
   ↓
DISPATCHED

---

147. Scheduler Restart Recovery

On startup:

1. Load schedules
2. Load pending occurrences
3. Load undispatched triggers
4. Recover expired leases
5. Evaluate missed runs
6. Resume scanning

---

148. Recovery Ordering

Recommended:

Existing Triggers
        ↓
Existing Executions
        ↓
Missed Occurrences
        ↓
Future Schedule Scanning

This avoids creating unnecessary duplicate work.

---

149. Scheduler Versioning

Scheduler changes should be versioned.

Example:

scheduler_version:
1.4.0

This should appear in diagnostics.

---

150. Schedule Schema Version

Schedules may have:

schema_version

to support future migration.

---

151. Schedule Migration

When schedule semantics change:

Old Schedule
 ↓
Migration
 ↓
New Schedule

The migration must preserve intended timing where possible.

---

152. Schedule Import

Imported schedules must be validated against:

Timezone
Schedule Type
Policy
Task
Tenant Limits

before activation.

---

153. Schedule Export

Exports should contain:

schedule definition
timezone
policies

but not:

credentials
session data
secrets

---

154. Schedule Portability

A schedule:

Every day at 09:00 Africa/Lagos

should remain:

Every day at 09:00 Africa/Lagos

when moved from:

Desktop

to:

Cloud

---

155. Scheduler and Profile Portability

Profile migration is independent.

The schedule only references:

profile_id

The destination environment resolves that profile.

---

156. Scheduler and Agent Portability

Similarly:

agent_id

must resolve to an available agent.

No silent substitution.

---

157. Scheduler Configuration

Global configuration may include:

scan_interval
max_scheduler_workers
lease_duration
heartbeat_interval
default_misfire_policy
default_overlap_policy

---

158. Safe Defaults

Recommended defaults:

scan_interval:
5 seconds

missed_run_policy:
SKIP

overlap_policy:
SKIP

max_catch_up_runs:
1

priority:
NORMAL

These are starting defaults, not immutable requirements.

---

159. Scheduler Failure Policy

If the schedule database becomes unavailable:

Scheduler
 ↓
STOP CREATING NEW TRIGGERS

It should not guess what tasks are due.

---

160. Database Recovery

After the database becomes available:

Recover
 ↓
Evaluate missed schedules
 ↓
Resume

---

161. Queue Failure

If the execution queue becomes unavailable:

Triggers remain persisted.

The scheduler must not simply discard them.

---

162. Worker Failure

If workers disappear:

Execution lease expires
 ↓
Recovery

The scheduler itself should not attempt to become the browser worker.

---

163. Scheduler Isolation

The Scheduler should be independently restartable.

Scheduler
Execution Service
Agent Runtime
Browser Runtime

should not require all components to restart together.

---

164. Testing Architecture

The schedule engine must support:

Fake Clock
Fake Timezone
Deterministic Schedule

---

165. Unit Tests

Test:

Daily schedule
Weekly schedule
Monthly schedule
Intervals
Cron
Timezone
DST
Start/end dates
Missed runs
Overlap
Expiration

---

166. Concurrency Tests

Test:

Two schedulers
Same task
Same occurrence

Expected:

One trigger

---

167. Crash Tests

Simulate:

Scheduler crashes before trigger
Scheduler crashes after trigger
Scheduler crashes during dispatch
Worker crashes
Database temporarily unavailable

The system must recover without duplicate autonomous work.

---

168. Time Travel Tests

Use fake time:

08:59
09:00
09:01

and verify correct behavior.

---

169. Load Testing

Test:

10,000 tasks
100,000 tasks
1,000,000 tasks

depending on deployment targets.

The scheduler should avoid scanning every task on every tick.

---

170. Efficient Due-Task Query

The schedule store should support efficient queries around:

next_run_at

Conceptually:

WHERE next_run_at <= now
AND state = ACTIVE

with appropriate indexing.

---

171. Scheduler Indexes

Likely indexes:

(state, next_run_at)
(task_id, next_run_at)
(tenant_id, state, next_run_at)

Exact indexes depend on the final database.

---

172. Large-Scale Scheduling

At scale, avoid:

Load every task
 ↓
Check every task

Prefer:

Indexed due-time query

or:

Time buckets

---

173. Time Bucketing

Large deployments may partition schedules into buckets:

09:00
09:01
09:02

Schedulers process only the relevant bucket.

---

174. Priority Queue

An in-memory priority queue may be used as an optimization:

Soonest Task
 ↓
Next Task
 ↓
Later Task

But persistent storage remains authoritative.

---

175. Scheduler Cache

Schedules may be cached.

However:

Cache ≠ Source of Truth

The database remains authoritative.

---

176. Cache Invalidation

When a task schedule changes:

Task Updated
 ↓
Invalidate Scheduler Cache
 ↓
Recalculate Next Run

---

177. Scheduler Event Handling

Task update events can notify the scheduler:

Task Updated
 ↓
Scheduler
 ↓
Reload Schedule

This avoids waiting for the next full scan.

---

178. Scheduler and Real-Time Changes

If the user changes:

09:00

to:

10:00

while the scheduler is running, the new schedule should take effect without restarting Keres.

---

179. Schedule Version Conflicts

If two clients edit the same schedule:

Desktop v5
Cloud v6

the scheduler should not silently select an arbitrary version.

Use optimistic concurrency control.

---

180. Optimistic Concurrency

Example:

PATCH schedule

expected_version:
5

If current version is:

6

the update is rejected.

---

181. Scheduler Security Boundary

The scheduler is a triggering system, not an authority system.

It can say:

"This task is due."

It cannot say:

"This task is allowed to do anything."

---

182. Final Architecture

                         TASK
                           │
                           ↓
                       SCHEDULE
                           │
                           ↓
                  ┌─────────────────┐
                  │    SCHEDULER    │
                  │                 │
                  │ Time Provider   │
                  │ Schedule Engine │
                  │ Due Scanner     │
                  │ Lock Manager    │
                  │ Trigger Manager │
                  │ Recovery        │
                  └────────┬────────┘
                           │
                     Trigger Created
                           │
                           ↓
                  ┌─────────────────┐
                  │ EXECUTION QUEUE │
                  └────────┬────────┘
                           │
                           ↓
                  ┌─────────────────┐
                  │ EXECUTION       │
                  │ SERVICE         │
                  └────────┬────────┘
                           │
                           ↓
                    AGENT RUNTIME
                           │
              ┌────────────┼────────────┐
              ↓            ↓            ↓
           PROFILE       MCP        CONNECTORS
              │
              ↓
        BROWSER RUNTIME

---

183. Core Invariants

The Scheduler must maintain these invariants:

1. The Scheduler determines when work is due.

2. The Scheduler does not perform browser automation.

3. Every scheduled occurrence has a stable identity.

4. A scheduled occurrence must not create duplicate executions.

5. Schedule timezone must always be preserved.

6. Persisted schedule state is authoritative.

7. Scheduler caches are never authoritative.

8. Missed-run behavior must be explicit.

9. Recurring tasks must not generate unlimited catch-up executions.

10. Overlapping executions must follow task policy.

11. Concurrency limits must be enforced.

12. Scheduler checks are not a replacement for execution-time validation.

13. Scheduler failure must be recoverable.

14. Queue failure must not silently lose triggers.

15. Manual and scheduled execution must use the same execution model.

16. Desktop, CLI, and Cloud must share the same scheduling semantics.

17. Schedule changes must be auditable.

18. Scheduler must never guess when authoritative state is unavailable.

19. Scheduler must never grant permissions.

20. Every autonomous execution must remain bounded and cancellable.

---

184. Final Principle

The Keres Scheduler should be understood as a reliable clock and trigger coordinator, not as part of the AI itself.

The conceptual separation is:

SCHEDULER
"When?"

TASK
"What?"

AGENT
"How should I reason about it?"

PERMISSION ENGINE
"What am I allowed to do?"

EXECUTION RUNTIME
"Perform it."

BROWSER RUNTIME
"Control the browser."

VERIFICATION
"Did it actually happen?"

AUDIT
"What happened and why?"

NOTIFICATION
"Tell the user."

This separation is important because it lets Keres scale from:

Windows Desktop

to:

Keres CLI

to:

Cloud Server

without creating three different automation systems.

The same Task + Schedule + Trigger + Execution model should operate everywhere.