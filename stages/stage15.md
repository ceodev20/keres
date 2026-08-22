Stage 15 — AI Automation Experience

Keres Browser

---

1. Purpose

Stage 15 turns the agent infrastructure and Stage 14 user experience into a complete AI automation product.

The goal is to make Keres useful to non-technical users who want to delegate browser-based work to an autonomous agent.

The user should be able to:

Describe a goal
      ↓
Choose a profile
      ↓
Choose permissions
      ↓
Choose when to run
      ↓
Start
      ↓
Keres executes
      ↓
Keres reports the result

The user should not need to understand:

- MCP
- Playwright
- CDP
- BiDi
- browser automation APIs
- agent tool calling
- execution graphs
- model context
- browser sessions
- schedulers
- runtime processes

Those are implementation details.

---

2. Core Principle

«The user describes the outcome. Keres handles the execution.»

The primary interaction should be:

"What do you want Keres to do?"

rather than:

"Which automation workflow do you want to configure?"

---

3. Product Model

Keres automation is built around five concepts:

Agent
  │
  ├── Goal
  ├── Profile
  ├── Permissions
  ├── Schedule
  └── AI Provider
          │
          ▼
        Tasks
          │
          ▼
      Executions
          │
          ▼
       Results

These concepts should remain distinct internally even when the UI presents them as one simple workflow.

---

4. Agent vs Task

An Agent represents the persistent worker.

A Task represents a specific job given to that worker.

Example:

Agent:
"Website Monitor"

Tasks:
- Check product page
- Detect price changes
- Notify user

This allows one agent to perform multiple related jobs.

---

5. Agent Creation

The primary creation flow:

Create Agent
      ↓
Describe the job
      ↓
Select profile
      ↓
Select permissions
      ↓
Select AI provider
      ↓
Choose optional schedule
      ↓
Review
      ↓
Create

The user should not be forced through unnecessary configuration screens.

---

6. Natural-Language Goal

The central input should be a natural-language goal.

Example:

┌────────────────────────────────────────────┐
│ What should this agent do?                 │
│                                            │
│ Check our competitor websites every        │
│ morning and tell me if their prices change. │
│                                            │
└────────────────────────────────────────────┘

Keres should interpret the goal and turn it into an executable task plan.

---

7. Goal Understanding

The system should derive:

Goal
 ↓
Required actions
 ↓
Required tools
 ↓
Required permissions
 ↓
Required profile
 ↓
Execution plan

The user should be shown a simplified interpretation.

Example:

I understand this as:

✓ Open competitor websites
✓ Check listed prices
✓ Compare with previous results
✓ Notify you when a change is detected

---

8. Clarification

If the goal is ambiguous, Keres should ask the smallest useful question.

Example:

Which competitor websites should I monitor?

[ Add websites ]

Not:

Configure target list
Configure navigation strategy
Configure browser context
Configure extraction strategy

---

9. Progressive Clarification

Keres should not ask ten questions before starting.

Use:

Goal
 ↓
Start with reasonable defaults
 ↓
Ask only when necessary
 ↓
Continue

This keeps the interaction fast.

---

10. Task Planning

Before execution, Keres may generate an internal plan.

Example:

1. Open website
2. Locate product
3. Read price
4. Compare with previous value
5. Save result
6. Notify user if changed

The plan may be displayed as a concise preview.

---

11. Plan Preview

Example:

Keres plans to:

✓ Visit 3 websites
✓ Check 12 products
✓ Compare prices
✓ Notify you when a change is found

Estimated duration:
~5 minutes

[ Start ]   [ Edit goal ]

The user should not need to edit the underlying execution graph.

---

12. Execution Modes

Keres should support three primary modes:

Run now
Scheduled
Continuous

Run now

Execute immediately.

Scheduled

Run at defined times.

Continuous

Keep monitoring while enabled.

---

13. Run Now

The simplest execution flow:

Agent
 ↓
Run now
 ↓
Profile launches
 ↓
Agent works
 ↓
Result

The user should receive immediate visual feedback.

---

14. Background Execution

Once an agent starts, Keres should allow the user to leave the screen.

Example:

Agent running in background

You can safely close this window.

[ View progress ]

The underlying runtime continues according to its lifecycle rules.

---

15. Execution State

Internal execution states should map to simple user-facing states.

Preparing
Running
Waiting
Needs approval
Completed
Failed
Cancelled
Paused

Avoid exposing low-level state machine terminology.

---

16. Execution Progress

The UI should show meaningful progress.

Example:

Website Monitor

● Running

✓ Opened Amazon
✓ Checked product page
✓ Recorded price
● Checking competitor site
○ Comparing results

---

17. Agent Observation

The user should optionally be able to see what the agent sees.

Possible views:

Live browser
Screenshot
Activity
Summary

The default should be the simplest view.

---

18. Live Browser

For users who want confidence during execution:

┌───────────────────────────────────────┐
│ Agent is working                      │
│                                       │
│       Browser preview                │
│                                       │
│       [ website content ]            │
│                                       │
│ ● Agent working                      │
│                                       │
│ [ Pause ] [ Stop ]                   │
└───────────────────────────────────────┘

This should be optional.

---

19. Action Timeline

Every execution should generate a readable timeline.

Example:

10:01  Agent started
10:01  Opened website
10:02  Found product
10:02  Read price
10:03  Compared previous value
10:03  Result saved
10:03  Agent completed

---

20. Action Categories

Actions should be grouped into meaningful categories:

Navigation
Reading
Interaction
Data
Communication
System

The user should not see raw tool names by default.

---

21. Tool Abstraction

Internally:

Agent
 ↓
Tool Selection
 ↓
MCP / Automation API
 ↓
Browser

Externally:

Agent
 ↓
Opening website
 ↓
Reading information
 ↓
Completing task

The UI should expose intent rather than protocol mechanics.

---

22. Permission Enforcement

Every meaningful agent action must pass through the permission system.

Agent
 ↓
Requested Action
 ↓
Permission Check
 ↓
Allowed?
 ├── Yes → Execute
 └── No  → Approval / Block

The agent must never bypass the permission architecture.

---

23. Permission Request

When an action requires approval:

Agent needs your approval

Action:
Send a message to John

Reason:
The task requires responding to a new prospect.

[ Review ]
[ Approve ]
[ Reject ]

---

24. Approval Memory

Where appropriate, users may choose:

Allow once
Allow for this task
Allow for this agent
Always ask

The underlying permissions architecture determines which options are legally and technically valid.

---

25. Sensitive Actions

The system should be especially careful around:

- Sending messages
- Publishing content
- Account changes
- Purchases
- Financial transactions
- Deleting data
- Uploading files
- Sharing private information
- Changing security settings

These actions should require explicit permissions and, where configured, human approval.

---

26. Agent Autonomy Levels

Keres can simplify autonomy using levels.

Assist
Balanced
Autonomous

Assist

Agent performs low-risk actions and asks before consequential actions.

Balanced

Agent operates independently within configured permissions.

Autonomous

Agent can execute continuously within a predefined permission boundary.

The exact permission policy remains authoritative.

---

27. Autonomy Explanation

Do not expose technical policy objects.

Show:

How independently should Keres work?

○ Assist
  Ask me before important actions.

○ Balanced
  Work independently and ask when necessary.

○ Autonomous
  Work independently within my permissions.

---

28. Task Scheduling

Stage 15 consumes the scheduling infrastructure built earlier.

The UI should support:

Once
Daily
Weekly
Monthly
Custom
Continuous

Example:

Run:
[ Every weekday ]

At:
[ 9:00 AM ]

---

29. Schedule Safety

Keres should warn users about potentially problematic schedules.

Example:

This task is scheduled to run every 5 minutes.

This may create high activity.

[ Keep schedule ]
[ Change schedule ]

---

30. Execution Concurrency

The system must prevent uncontrolled task multiplication.

For example:

Task A
running
   ↓
Schedule triggers again
   ↓
Should another execution start?

The scheduler should apply configurable policies such as:

Skip if already running
Queue
Allow concurrent execution

The default should favor safety and predictable resource use.

---

31. Profile Concurrency

If a profile is already being used:

Profile: Client A

Currently in use by:
Lead Researcher

Requested by:
Price Monitor

Keres should handle this according to profile/session policies.

The user should receive a simple explanation.

---

32. Task Queue

Long-running workloads should use an execution queue.

Task Queue

Running
1. Lead Research

Queued
2. Price Monitor
3. Website Check

Completed
4. Daily Report

The underlying queue implementation remains hidden.

---

33. Resource Awareness

Keres should prevent agents from consuming uncontrolled resources.

Possible controls:

Maximum concurrent tasks
Maximum runtime duration
Maximum browser sessions
Maximum retries
Maximum AI usage

Normal users should see simplified controls.

---

34. Timeout Handling

When an execution takes too long:

This task is taking longer than expected.

[ Continue ]
[ Stop ]

The underlying runtime should enforce hard safety limits.

---

35. Retry Strategy

When an execution fails, Keres should distinguish recoverable failures from permanent failures.

Example:

Temporary connection problem

Keres will retry automatically.

Retry 1 of 3

For permanent failures:

Task couldn't continue.

The requested page could not be accessed.

[ Retry ]
[ Review task ]

---

36. Agent Memory

Agents may require memory between executions.

Examples:

Previous results
User preferences
Task state
Observed values
Conversation context
Execution history

Memory must follow the policies defined in "AGENT_MEMORY.md".

---

37. Memory UX

Users should not need to manage raw memory structures.

Instead:

Agent memory

✓ Remember previous results
✓ Remember task preferences

[ Manage memory ]

Advanced users may inspect or clear detailed memory.

---

38. Persistent Task State

A task may need to remember:

Last successful run
Last processed item
Last known price
Last page visited
Last notification

This allows agents to perform incremental work instead of repeating everything.

---

39. Result Generation

Every meaningful task should produce a structured result.

Example:

Task completed

18 prospects found
3 new prospects
2 duplicates ignored

[ View results ]

The result should be understandable without inspecting execution logs.

---

40. Result Types

Keres should support:

Text
Structured data
Files
Screenshots
Links
Reports
Notifications
Actions performed

The output architecture determines how these results are delivered.

---

41. Result Summary

The agent should generate a concise summary.

Example:

«Task completed

Checked 12 products.

2 prices changed:

• Product A: ₦45,000 → ₦42,000
• Product B: ₦18,000 → ₦16,500»

---

42. Detailed Results

Users can expand:

Summary
 ↓
Details
 ↓
Execution timeline
 ↓
Technical diagnostics

This follows progressive disclosure.

---

43. Output Connectors

Agents should be able to send results through configured connectors.

Conceptually:

Agent
 ↓
Result
 ↓
Output Router
 ↓
Connector
 ↓
User

Possible destinations may include:

Keres
Email
Web notifications
External messaging services
Web-based receiver profiles

Connector availability depends on installed integrations.

---

44. Keres Notification Channel

Keres itself should be the default output destination.

Example:

Agent completed

Your website monitor found 2 price changes.

[ View result ]

This provides a zero-configuration notification experience.

---

45. Connector Profiles

Users may configure separate output identities.

Example:

Notifications

Keres
  ● Connected

Email
  ● Connected

Other
  + Add

The user should not have to understand connector protocols.

---

46. Web Receiver Model

Where appropriate, Keres may support a dedicated receiver profile.

Conceptually:

Agent
 ↓
Output Connector
 ↓
Keres Receiver Profile
 ↓
Web interface
 ↓
User

This should be treated as an optional connector architecture, not a replacement for native notifications.

---

47. Agent Communication

Agents may need to communicate with users.

Examples:

Task completed
Approval required
Task failed
Important discovery
Schedule changed
Resource limit reached

Each event should have an appropriate notification priority.

---

48. Notification Frequency

Users should control notification noise.

Simple choices:

All updates
Important updates
Only failures and approvals
Summary only

Avoid requiring users to create complicated notification rules.

---

49. Agent Reports

For recurring tasks, Keres may aggregate multiple executions.

Example:

Weekly Report

Tasks completed: 42
Successful: 39
Needs attention: 2
Failed: 1

Important findings:
...

---

50. Human-in-the-Loop

Human intervention should be a first-class execution state.

Running
   ↓
Needs approval
   ↓
Waiting
   ↓
Approved
   ↓
Running
   ↓
Completed

The agent must preserve task context while waiting.

---

51. Approval Expiration

Approvals may become invalid after a configurable period.

Example:

This approval expired.

The agent will not continue with the old request.

[ Review ]

This reduces accidental execution of stale actions.

---

52. Cancellation

Users should always have a visible way to stop active work.

[ Stop agent ]

The system should attempt graceful cancellation before terminating underlying resources.

---

53. Resume

Tasks that support resumption should expose:

[ Resume ]

Keres should restore valid execution state rather than blindly restarting from the beginning.

---

54. Execution History

Each task should maintain:

Runs
Results
Failures
Approvals
Duration
Resource usage

Example:

Price Monitor

42 runs
39 successful
2 awaiting approval
1 failed

---

55. Agent Analytics

For users who want more visibility:

Success rate
Average duration
Runs
Failures
Approval requests
Estimated AI usage

Analytics should be optional.

---

56. Cost Awareness

When an external AI provider is used, Keres should make usage understandable.

Example:

This month

Agent runs: 184
Estimated AI usage: $4.82

Never hide provider usage when it materially affects the user's cost.

---

57. Provider Failure

If an AI provider becomes unavailable:

AI provider unavailable

The task could not continue.

[ Retry ]
[ Change provider ]

Keres should not silently switch providers unless the user has explicitly configured a fallback policy.

---

58. Fallback Providers

Advanced users may configure:

Primary
Secondary
Fallback

The UI can simplify this:

If my AI provider is unavailable:

○ Stop the task
○ Try my backup provider

---

59. Local AI

Keres should support local AI providers where available.

Example:

AI Provider

○ Keres
○ Cloud provider
○ Local model
○ Custom provider

The agent runtime should remain provider-independent.

---

60. Browser Independence

Agents should operate through the Keres automation abstraction.

Agent
 ↓
Automation API
 ↓
Engine Adapter
 ├── Chromium
 └── Gecko

The agent should not contain Chromium-specific or Gecko-specific logic.

---

61. MCP Independence

MCP should be an integration mechanism, not the conceptual agent model.

Agent
 ↓
Agent Runtime
 ↓
Tool Abstraction
 ├── Keres Automation API
 ├── MCP
 └── Other tools

This prevents Keres from becoming architecturally coupled to one protocol.

---

62. External Tools

Future agents may use tools outside the browser.

Examples:

Browser
Files
HTTP
Knowledge
Data
Notifications

Each tool must be permission-controlled.

---

63. Tool Discovery

The agent runtime should discover available capabilities dynamically.

The UI should summarize them as:

Available capabilities

✓ Browse websites
✓ Read pages
✓ Save results
✓ Notify you

Not:

mcp.browser.navigate
mcp.browser.click
mcp.browser.snapshot
...

---

64. Agent Context

The runtime should control how much context is provided to the model.

Context may include:

Task goal
Relevant history
Current page
Available tools
Previous actions
User instructions
Profile information allowed by policy

Sensitive information must be filtered according to permissions and privacy rules.

---

65. Context Efficiency

Keres should avoid unnecessarily sending:

Entire browser history
Entire page contents
All previous screenshots
All previous tool results

The runtime should use targeted context.

This improves:

- Performance
- Cost
- Reliability
- Privacy

---

66. Browser State

Agents should be able to observe the browser through controlled representations.

Possible representations:

Page snapshot
Accessibility tree
Screenshot
DOM information
Visible text
Structured extraction

The runtime should select appropriate representations for each task.

---

67. Observation Strategy

Do not force the model to process a full screenshot for every action.

Prefer the least expensive reliable representation.

Conceptually:

Need navigation?
→ page structure

Need visual confirmation?
→ screenshot

Need exact text?
→ extracted text

Need interaction?
→ actionable elements

---

68. Action Validation

Before executing an important action:

Agent intent
 ↓
Action validation
 ↓
Permission validation
 ↓
Target validation
 ↓
Execute

This reduces accidental actions.

---

69. Target Validation

For consequential actions, Keres should verify:

Correct profile
Correct page
Correct target
Correct action
Current state

before execution.

---

70. Idempotency

Where possible, tasks should avoid duplicate actions.

For example:

Send message

should not accidentally execute twice because of a retry.

The task runtime should support idempotency keys or equivalent safeguards where appropriate.

---

71. Execution Recovery

If the browser crashes:

Browser crashed

Keres is attempting recovery...

Possible recovery:

Restore runtime
Restore profile
Restore session
Resume task

The task should only resume when safe.

---

72. Browser Restart

The agent runtime should treat browser restart as an infrastructure event.

The user should see:

«"Keres restarted the browser and resumed the task."»

not:

«"Chromium process PID 18472 exited with code 1."»

---

73. Agent Isolation

Each agent execution must operate within the appropriate:

Profile
Session
Permission scope
Task scope
Resource limits

One agent must not accidentally access another agent's context.

---

74. Multi-Agent Execution

Keres may eventually support multiple agents.

Example:

Research Agent
       ↓
Analysis Agent
       ↓
Reporting Agent

This should be introduced carefully.

The initial implementation should prioritize reliable single-agent execution.

---

75. Agent Collaboration

If multi-agent collaboration is introduced, each agent should have:

Identity
Role
Permissions
Context
Communication scope

Agents should not automatically receive unrestricted access to other agents.

---

76. Agent-to-Agent Communication

Communication should pass through controlled channels.

Agent A
  ↓
Message
  ↓
Policy Check
  ↓
Agent B

This should be auditable.

---

77. Autonomous Loop

The core agent execution loop should conceptually be:

Observe
   ↓
Understand
   ↓
Plan
   ↓
Choose action
   ↓
Permission check
   ↓
Execute
   ↓
Observe result
   ↓
Continue

The loop ends when:

Goal achieved
Approval required
Permission denied
Failure
Timeout
User cancellation

---

78. Stop Conditions

Every agent execution must have explicit stop conditions.

Examples:

Goal completed
Maximum steps reached
Maximum time reached
Maximum cost reached
Permission denied
Repeated failure
User stopped execution

This prevents uncontrolled loops.

---

79. Agent Safety Limits

Each execution should support limits for:

Maximum duration
Maximum actions
Maximum retries
Maximum AI usage
Maximum browser sessions
Maximum downloads

Defaults should be conservative.

---

80. Agent Quality

A task should not be considered successful merely because the model stopped.

Keres should evaluate:

Did the intended action occur?
Was the expected result produced?
Were required outputs delivered?
Were there unresolved warnings?

The final result should reflect actual execution state.

---

81. Verification

Where possible:

Action
 ↓
Result
 ↓
Verification
 ↓
Success

Example:

Agent sent message
 ↓
Verify message appears in sent items
 ↓
Task marked successful

---

82. Execution Summary

Every completed execution should generate a concise summary containing:

What happened
What was achieved
What changed
What needs attention

---

83. Failed Execution Summary

Example:

Task incomplete

The agent checked 8 of 10 websites.

8 completed successfully.
2 could not be accessed.

[ View details ]
[ Retry failed items ]

This is better than simply showing "Execution failed."

---

84. Audit Integration

Every meaningful agent action must be recorded by the audit system.

Conceptually:

Agent
 ↓
Action
 ↓
Execution
 ↓
Audit Event

The user-facing activity view consumes these events.

---

85. Security Boundary

The agent runtime must never be allowed to:

- Escape its profile scope
- Access unauthorized profiles
- Access arbitrary local files without permission
- Use unauthorized network capabilities
- Execute unauthorized system actions
- Bypass approval requirements

The agent is powerful because it is controlled, not because it is unrestricted.

---

86. Privacy

Agent context must follow privacy boundaries.

Sensitive information should only be exposed to the AI provider when required and authorized.

Users should have clear controls for:

What data the agent can access
What data can be sent to the AI provider
What history is retained
What memory is stored

---

87. User Trust

Keres should make autonomous behavior observable.

The user should always be able to answer:

What is my agent doing?
Why is it doing it?
What did it access?
What did it change?
What does it need from me?

---

88. Agent Control Center

The final Agent interface should provide:

┌─────────────────────────────────────────────┐
│ Lead Researcher                             │
│                                             │
│ ● Running                                   │
│                                             │
│ Goal                                        │
│ Find new prospects from approved sources    │
│                                             │
│ Profile                                     │
│ Client A                                    │
│                                             │
│ Current task                                │
│ Checking search results                     │
│                                             │
│ [ Pause ] [ Stop ] [ View browser ]         │
│                                             │
│ Recent activity                             │
│ ✓ Opened website                            │
│ ✓ Found 12 results                          │
│ ● Processing page 3                         │
└─────────────────────────────────────────────┘

---

89. Agent Inbox

The Agent Inbox should aggregate:

Approvals
Questions
Failures
Important results
Warnings

Example:

Agent Inbox

3 items need your attention

1. Lead Researcher needs approval
2. Price Monitor failed
3. Website Monitor found an important change

---

90. Conversational Agent Control

Users should be able to interact with an agent naturally.

Example:

«"Pause this task."»

«"Run it again."»

«"Change the schedule to every morning."»

«"Stop monitoring this website."»

These commands should map to authorized Keres operations.

---

91. Conversational Safety

Natural-language commands must still pass through the same permission and authorization system.

The conversational interface must never become a bypass around security controls.

---

92. Agent Editing

Editing an agent should be understandable.

Example:

Agent

Goal
[ Edit ]

Profiles
[ Edit ]

Permissions
[ Edit ]

Schedule
[ Edit ]

AI
[ Edit ]

Notifications
[ Edit ]

Avoid exposing raw configuration documents to normal users.

---

93. Agent Templates

Templates should provide safe starting points.

Each template can define:

Goal
Suggested permissions
Suggested profile type
Suggested schedule
Suggested output

Users can customize before activation.

---

94. Agent Marketplace

A future marketplace may allow users to install agent templates.

This is outside the initial Stage 15 requirement but the architecture should not prevent it.

Installed templates must be treated as untrusted until validated and authorized.

---

95. Versioning

Agent definitions should be versioned.

Changes to:

Goal
Permissions
Schedule
Tools
Provider

should produce a new configuration version.

This improves auditability and rollback.

---

96. Task Versioning

Tasks should similarly retain their execution configuration.

If a task changes:

Version 1
   ↓
Version 2

historical executions should remain associated with the configuration that produced them.

---

97. Agent Import / Export

Future agent portability may support:

Export Agent
Import Agent
Duplicate Agent

Secrets must never be exported by default.

---

98. Agent Backup

Agent backups should include:

Agent definition
Task definitions
Schedules
Permission configuration
Non-sensitive settings

Credentials and secrets require separate secure handling.

---

99. Remote Execution

Stage 15 should remain compatible with remote Keres execution.

Desktop Keres
      ↓
Remote Keres API
      ↓
Cloud Agent Runtime
      ↓
Browser Profile

The same agent definition should conceptually work locally or remotely.

---

100. Desktop / Cloud Consistency

The user should not need a different mental model for:

Local Agent
Cloud Agent

The only major difference should be where execution occurs.

---

101. Execution Location

The UI can expose:

Run on:

○ This computer
○ Keres Cloud
○ Select server

This is another example of choices over configurations.

---

102. Remote Status

For remote agents:

● Cloud server online
● Agent running

If unavailable:

Cloud server unavailable

The task has been paused.

[ Retry connection ]

---

103. Agent Observability

Technical users should have access to:

Execution ID
Task ID
Agent ID
Profile ID
Session ID
Tool calls
Runtime events
Provider information
Latency
Token usage
Errors

These belong behind Advanced / Developer views.

---

104. Logging

Agent logs should remain separate from user-facing activity.

User Activity
     │
     └── Simple summaries

Agent Logs
     │
     └── Detailed execution information

Diagnostics
     │
     └── Technical information

---

105. Metrics

The runtime should collect metrics such as:

Execution duration
Actions per execution
Retries
Failures
Approval latency
Provider latency
Browser latency
Resource usage

These support reliability and optimization.

---

106. Testing

Stage 15 must include tests for:

Agent

- Creation
- Editing
- Deletion
- Permissions
- Scheduling
- Execution
- Cancellation
- Resume
- Failure recovery

Automation

- Navigation
- Interaction
- Extraction
- Verification
- Multi-step workflows

Safety

- Permission denial
- Approval requirements
- Profile isolation
- Tool restrictions
- Resource limits
- Timeout handling

UX

- Task creation
- Agent creation
- Approval flow
- Notifications
- Activity
- Error recovery

---

107. Failure Testing

Test:

Browser crash
Network failure
AI provider failure
Tool failure
Invalid page
Permission denial
Expired approval
Timeout
Duplicate execution
Profile lock
Resource exhaustion

The system should fail predictably.

---

108. Stage 15 Deliverables

Agent Experience

- Agent creation
- Agent editing
- Agent dashboard
- Agent status
- Agent templates
- Agent permissions
- Agent autonomy levels
- Agent memory controls
- Agent activity

Task Experience

- Natural-language task creation
- Task planning
- Task preview
- Task execution
- Task scheduling
- Task queue
- Task history
- Retry
- Resume
- Cancellation

Autonomous Execution

- Agent execution loop
- Observation
- Planning
- Tool selection
- Action validation
- Permission enforcement
- Result verification
- Stop conditions
- Resource limits

Human-in-the-Loop

- Approval requests
- Approval inbox
- Approval expiration
- Approval memory
- Pause/resume

Results

- Execution summaries
- Detailed results
- Reports
- Screenshots
- Structured output
- Result history

Notifications

- In-app notifications
- Keres notification channel
- Connector integration
- Notification preferences
- Important-event routing

Remote

- Local execution
- Remote execution
- Execution location
- Remote status
- Cloud compatibility

Developer

- Execution diagnostics
- Agent logs
- Metrics
- Execution IDs
- Tool traces
- Provider diagnostics

---

109. Exit Criteria

Stage 15 is complete when:

- Users can create an agent using natural language.
- Users can configure the agent using simple choices.
- Agents can execute browser tasks autonomously.
- Agents can use Keres browser automation capabilities.
- Agents can operate against authorized profiles.
- Permissions are enforced for every meaningful action.
- Sensitive actions can require human approval.
- Agents can pause and resume.
- Agents can run immediately or on a schedule.
- Tasks can survive normal browser/runtime failures where safe.
- Executions have clear start, progress, and completion states.
- Users can understand what the agent did.
- Users can see useful results without reading logs.
- Failed tasks provide actionable recovery options.
- Agent memory works according to the memory architecture.
- Agent results can reach the Keres notification system.
- Output connectors can consume agent results.
- Local and remote execution use the same conceptual agent model.
- Advanced users can inspect detailed execution information.
- The agent system remains independent of Chromium and Gecko internals.
- The agent system remains independent of a single AI provider.
- MCP remains an integration mechanism rather than the core agent abstraction.
- Resource limits prevent uncontrolled autonomous execution.
- The system provides reliable auditability.
- The experience remains simple enough for a non-technical business user.

---

110. Final Architecture

The completed Stage 15 experience should conceptually be:

                         USER
                           │
                           ▼
                    KERES DESKTOP
                           │
             ┌─────────────┼─────────────┐
             │             │             │
          Profiles       Agents        Tasks
             │             │             │
             └─────────────┼─────────────┘
                           │
                    Agent Runtime
                           │
             ┌─────────────┼─────────────┐
             │             │             │
        AI Provider      Tools        Memory
             │             │             │
             └─────────────┼─────────────┘
                           │
                    Permission Layer
                           │
                    Automation API
                           │
                    Profile / Session
                           │
                   Chromium / Gecko
                           │
                         Web

Results flow back through:

Web
 ↓
Automation API
 ↓
Agent Runtime
 ↓
Result
 ↓
Output Router
 ├── Keres
 ├── Notifications
 ├── Connectors
 └── Reports

---

111. Core Rule

«Keres should make autonomous browser work feel like delegating a job to a capable employee.»

The user provides:

Goal
Profile
Permissions
Schedule

Keres handles:

Planning
Observation
Browser interaction
Tool selection
Execution
Verification
Recovery
Memory
Notifications
Audit

The complexity should remain inside the platform.

The user's experience should remain:

«Tell Keres what you want done. Choose how much freedom to give it. Let Keres handle the work.»