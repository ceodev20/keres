````markdown
# AGENT_ARCHITECTURE.md

**Project:** Keres  
**Status:** Partially Implemented (Stage 19)  
**Scope:** Autonomous Agent System

---

## 1. Purpose

The Keres Agent System provides the runtime required for autonomous agents to operate browser profiles, execute scheduled tasks, interact with websites, communicate with users, and produce structured results.

The goal is to make browser automation feel less like writing scripts and more like delegating work to a digital employee.

A user should be able to express:

> "Every weekday at 9 AM, check the sales inbox, identify new replies, draft appropriate responses, and notify me when something needs approval."

Keres converts that intent into a controlled execution plan.

```text
User Goal
   â†“
Agent
   â†“
Plan
   â†“
Tools
   â†“
Browser Profile
   â†“
Website
   â†“
Result
   â†“
Output Connector
   â†“
User
````

---

# 2. Core Principle

**An agent is an execution system operating under explicit policies, not an unrestricted AI with access to the computer.**

The architecture must separate:

```text
Reasoning
   â†“
Planning
   â†“
Tool Authorization
   â†“
Execution
   â†“
Observation
   â†“
Verification
```

The language model should never directly control operating-system resources.

---

# 3. Agent Architecture

```text
                         Keres Agent
                              â”‚
             â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
             â†“                â†“                â†“
          Goal             Policy          Context
             â”‚                â”‚                â”‚
             â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
                              â†“
                       Agent Runtime
                              â”‚
              â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
              â†“               â†“               â†“
           Planner         Memory          Scheduler
              â”‚               â”‚               â”‚
              â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
                              â†“
                         Tool Router
                              â”‚
        â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
        â†“             â†“       â†“        â†“             â†“
     Browser         MCP     Files   Network       Output
        â”‚
        â†“
     Profile
        â”‚
        â†“
     Session
        â”‚
        â†“
 Browser Engine
```

---

# 4. Agent Components

The agent system consists of:

```text
Agent Definition
Agent Runtime
Planner
Model Adapter
Context Manager
Memory
Tool Registry
Tool Router
Permission Engine
Execution Engine
Scheduler
Task Manager
Observation System
Verification System
Approval System
Output System
Audit System
Recovery System
```

Each component has a distinct responsibility.

---

# 5. Agent Definition

An Agent Definition describes what an agent is allowed and intended to do.

Conceptually:

```yaml
agent:
  id: sales-agent
  name: Sales Assistant

model:
  provider: configured
  model: configured

profile:
  id: client-a

policy:
  allowed_domains:
    - example.com

tools:
  browser: true
  messaging: true

approval:
  required_for:
    - send_external_message
```

The definition is configuration, not runtime state.

---

# 6. Agent Identity

Every agent receives a stable identifier.

```text
agent_id
workspace_id
owner_id
name
description
created_at
updated_at
schema_version
```

The agent ID must remain stable across:

* Restarts
* Backups
* Deployment
* Migration
* Cloud hosting

unless the agent is explicitly cloned.

---

# 7. Agent Lifecycle

```text
Created
   â†“
Configured
   â†“
Validated
   â†“
Ready
   â†“
Running
   â†“
Paused
   â†“
Stopped
   â†“
Archived
```

Additional states:

```text
WaitingApproval
Blocked
Failed
Recovering
```

---

# 8. Agent Runtime

The Agent Runtime is the execution environment responsible for turning an agent definition into actual work.

```text
Agent Definition
       â†“
Agent Runtime
       â†“
Task
       â†“
Execution Loop
```

The runtime owns:

* Execution state
* Tool calls
* Context
* Planning
* Observation
* Limits
* Recovery
* Completion

---

# 9. Agent vs Task

An Agent is persistent.

A Task is an individual unit of work.

```text
Agent
 â”œâ”€â”€ Task A
 â”œâ”€â”€ Task B
 â””â”€â”€ Task C
```

Example:

```text
Agent:
Sales Assistant

Task:
Check unread sales messages
```

The same agent can execute many tasks.

---

# 10. Agent vs Session

An agent may execute through one or more browser sessions.

```text
Agent
   â†“
Task
   â†“
Session
   â†“
Profile
   â†“
Browser
```

The session is ephemeral runtime state.

The profile is persistent browser state.

The agent is persistent execution configuration.

---

# 11. Agent + Profile

An agent normally operates against an explicitly assigned profile.

```text
Agent
  â†“
Profile
  â†“
Session
  â†“
Browser
```

An agent must not arbitrarily select another profile during execution.

Profile switching requires explicit authorization.

---

# 12. Agent + Multiple Profiles

Advanced agents may be authorized to operate across multiple profiles.

```text
Agent
 â”œâ”€â”€ Profile A
 â”œâ”€â”€ Profile B
 â””â”€â”€ Profile C
```

The allowed profile set must be explicit.

```yaml
profiles:
  allowed:
    - profile_a
    - profile_b
    - profile_c
```

---

# 13. Profile Isolation

If an agent has access to Profile A:

```text
Agent
 â†“
Profile A
```

it must not automatically gain:

```text
Profile B
Profile C
Profile D
```

Profile permissions remain an independent security boundary.

---

# 14. Goal

Every task begins with a goal.

Examples:

```text
Check unread messages.

Find new customer inquiries.

Monitor product prices.

Collect today's leads.

Summarize new notifications.
```

The goal may originate from:

* User
* Schedule
* API
* CLI
* Event
* Another authorized agent

---

# 15. Goal Normalization

Natural-language goals should be normalized before execution.

```text
User Goal
   â†“
Intent Extraction
   â†“
Constraints
   â†“
Expected Outcome
   â†“
Execution Plan
```

Example:

```text
"Check our unread messages every morning."

becomes:

Action:
  inspect_messages

Frequency:
  daily

Time:
  configured

Expected:
  report unread messages

Risk:
  read-only
```

---

# 16. Planning

The planner converts goals into executable actions.

```text
Goal
 â†“
Planner
 â†“
Plan
 â†“
Step 1
Step 2
Step 3
...
```

Example:

```text
1. Launch profile
2. Open messaging application
3. Inspect unread conversations
4. Identify relevant replies
5. Draft responses
6. Request approval if required
7. Send approved responses
8. Record result
9. Notify user
```

---

# 17. Planning Must Be Bounded

The agent must not be allowed to plan indefinitely.

Controls include:

```text
Maximum Steps
Maximum Runtime
Maximum Tool Calls
Maximum Tokens
Maximum Retries
Maximum External Actions
```

---

# 18. Execution Loop

The core agent loop is:

```text
Observe
   â†“
Understand
   â†“
Plan
   â†“
Check Policy
   â†“
Execute Tool
   â†“
Observe Result
   â†“
Verify
   â†“
Continue / Stop
```

Conceptually:

```text
while task_active:

    observe()

    plan()

    authorize()

    execute()

    verify()

    if completed:
        finish()

    if blocked:
        pause()

    if failed:
        recover()
```

---

# 19. Model Adapter

Keres should not hard-code the agent runtime to one AI provider.

```text
Agent Runtime
      â†“
Model Adapter
      â†“
â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
â†“          â†“          â†“
Cloud LLM  Local LLM  Compatible API
```

The model provider is replaceable.

---

# 20. Model Capabilities

The runtime should understand model capabilities.

Examples:

```text
Text Generation
Tool Calling
Vision
Structured Output
Long Context
Streaming
```

The planner should only request capabilities supported by the selected model.

---

# 21. Local Models

Keres may operate with local models.

```text
Agent
  â†“
Model Adapter
  â†“
Local Runtime
```

This allows:

* Offline operation
* Private execution
* Reduced cloud dependency

The agent architecture must not require a cloud LLM.

---

# 22. Cloud Models

Cloud models may also be used.

```text
Agent
  â†“
Model Adapter
  â†“
Provider API
```

Credentials belong to the secure credential system.

They must not be stored inside task prompts or logs.

---

# 23. Context Manager

The Context Manager determines what information the model receives.

Context may include:

```text
Goal
Current Page
Recent Actions
Tool Results
Relevant Memory
Task State
Profile Metadata
Policy Constraints
User Instructions
```

The context manager must avoid unnecessarily sending sensitive data.

---

# 24. Context Hierarchy

```text
System Policy
      â†“
Organization Policy
      â†“
Workspace Policy
      â†“
Agent Policy
      â†“
Task Policy
      â†“
User Instruction
      â†“
Tool Result
```

Higher-level restrictions cannot be overridden by lower-level instructions.

---

# 25. Memory

Agent memory is divided into categories.

```text
Memory
â”œâ”€â”€ Task Memory
â”œâ”€â”€ Working Memory
â”œâ”€â”€ Agent Memory
â”œâ”€â”€ User Memory
â””â”€â”€ Knowledge
```

Each category must have independent retention and access rules.

---

# 26. Working Memory

Working memory contains information needed during the current execution.

Example:

```text
Current page:
Inbox

Unread:
12

Processed:
7

Remaining:
5
```

Working memory can be discarded after task completion.

---

# 27. Task Memory

Task memory stores information relevant to the current task execution.

Example:

```text
Visited:
Inbox
Conversation 1
Conversation 2

Completed:
2 messages

Pending:
1 approval
```

---

# 28. Agent Memory

Agent memory persists information useful across tasks.

Examples:

```text
Preferred response style
Business rules
Known workflow
Task-specific configuration
```

Agent memory must not automatically contain arbitrary private website data.

---

# 29. Knowledge

Knowledge can be provided through:

* Files
* Documents
* Databases
* APIs
* User-provided information

The agent should retrieve relevant information rather than loading everything into context.

---

# 30. Tool System

Tools are capabilities exposed to the agent.

```text
Tool Registry
â”œâ”€â”€ Browser
â”œâ”€â”€ Navigation
â”œâ”€â”€ DOM
â”œâ”€â”€ Screenshot
â”œâ”€â”€ Files
â”œâ”€â”€ Search
â”œâ”€â”€ Network
â”œâ”€â”€ MCP
â”œâ”€â”€ Messaging
â”œâ”€â”€ Scheduling
â””â”€â”€ Output
```

Tools must be explicitly registered.

---

# 31. Tool Registry

Each tool should define:

```text
Tool ID
Name
Description
Input Schema
Output Schema
Risk Level
Required Permissions
Availability
```

Example:

```yaml
tool:
  id: browser.navigate
  risk: low
  permission: browser.navigation
```

---

# 32. Tool Router

The Tool Router receives model requests and determines whether they can execute.

```text
Model
 â†“
Tool Request
 â†“
Tool Router
 â†“
Permission Check
 â†“
Policy Check
 â†“
Execution
```

The model must never directly invoke arbitrary system functions.

---

# 33. Tool Permission Levels

Tools may be classified:

```text
Read
Write
External Action
Administrative
```

Examples:

```text
Read:
  screenshot

Write:
  type_text

External:
  send_message

Administrative:
  create_profile
```

---

# 34. Risk Levels

Tools may additionally have risk levels.

```text
LOW
MEDIUM
HIGH
CRITICAL
```

Example:

```text
Take Screenshot       LOW
Navigate              LOW
Fill Form             MEDIUM
Download File         MEDIUM
Send Message          HIGH
Delete Account        CRITICAL
```

Risk classification must be configurable and conservative.

---

# 35. Permission Engine

Before executing a tool:

```text
Tool Request
      â†“
Identity
      â†“
Profile Permission
      â†“
Agent Permission
      â†“
Task Permission
      â†“
Risk Policy
      â†“
Approval Requirement
      â†“
Allow / Deny / Pause
```

---

# 36. Human Approval

Certain operations may require human approval.

Example:

```text
Agent:
"I drafted a response to John."

       â†“

Approval Required

       â†“

User:
[Approve] [Edit] [Reject]
```

Only after approval:

```text
send_message()
```

---

# 37. Approval Policy

Policies may define:

```yaml
approval:
  send_external_message: required
  delete_data: required
  purchase: required
```

Read-only actions may execute automatically.

---

# 38. Approval Expiration

Approval requests should expire.

```text
Pending
   â†“
Approved
   â†“
Execute
```

or:

```text
Pending
   â†“
Expired
   â†“
Task Paused
```

An old approval must not automatically authorize a substantially different action.

---

# 39. Browser Tool Layer

Browser tools should operate through Keres browser abstractions.

```text
Agent
 â†“
Browser Tool
 â†“
Automation API
 â†“
Session
 â†“
Profile
 â†“
Engine
```

This allows the agent architecture to remain independent from Chromium or Gecko internals.

---

# 40. Browser Capabilities

Browser tools may include:

```text
navigate
back
forward
reload
click
type
select
scroll
wait
screenshot
inspect
extract
download
upload
evaluate
```

Sensitive or powerful tools must have appropriate policies.

---

# 41. MCP Integration

Keres can expose browser capabilities through MCP.

```text
Agent
 â†“
MCP Client
 â†“
MCP Server
 â†“
Keres Tools
 â†“
Browser Runtime
```

Alternatively:

```text
External Agent
 â†“
Keres MCP Server
 â†“
Profile
 â†“
Browser
```

The two modes must remain distinct.

---

# 42. Native Keres Agent Tools

The internal agent runtime should not require MCP for every operation.

```text
Agent Runtime
 â”œâ”€â”€ Native Tools
 â””â”€â”€ MCP Tools
```

Native tools may provide lower-latency access to internal Keres functionality.

MCP provides interoperability.

---

# 43. CDP and BiDi

Protocol-specific operations should remain below the automation abstraction.

```text
Agent
 â†“
Automation API
 â†“
Protocol Adapter
 â”œâ”€â”€ CDP
 â””â”€â”€ BiDi
 â†“
Browser
```

The agent should not need to know which protocol is being used.

---

# 44. Playwright Integration

External Playwright workflows may coexist with agents.

```text
Playwright
    â†“
Keres Automation Layer
    â†“
Profile Session
```

Agent runtime and Playwright must respect the same profile locking and session policies.

---

# 45. Scheduler

The scheduler enables autonomous recurring execution.

```text
Task
 â†“
Schedule
 â†“
Scheduler
 â†“
Trigger
 â†“
Agent Runtime
```

Examples:

```text
Every day at 09:00
Every Monday
Every 30 minutes
After an event
At a specific date/time
```

---

# 46. Scheduled Task

A scheduled task should contain:

```text
Task ID
Agent ID
Profile ID
Schedule
Goal
Policy
Status
Last Run
Next Run
```

---

# 47. Event-Driven Agents

Agents may execute in response to events.

Examples:

```text
New Message
New Email
Form Submission
Webhook
File Added
Profile Event
Scheduled Trigger
```

Architecture:

```text
Event
 â†“
Event Router
 â†“
Task Trigger
 â†“
Agent Runtime
```

---

# 48. Trigger Conditions

A trigger should support conditions.

Example:

```text
New message arrives
        â†“
Is it from a known prospect?
        â†“
Yes â†’ Run Agent
No  â†’ Ignore
```

Conditions should be evaluated before expensive model execution where possible.

---

# 49. Agent Queue

Tasks should enter a controlled execution queue.

```text
Trigger
 â†“
Task Queue
 â†“
Scheduler
 â†“
Worker
 â†“
Agent Runtime
```

This enables:

* Concurrency limits
* Priorities
* Retries
* Resource management

---

# 50. Concurrency

Keres must control how many agent tasks can run simultaneously.

Example:

```text
Agent A
 â”œâ”€â”€ Task 1 â†’ Running
 â”œâ”€â”€ Task 2 â†’ Queued
 â””â”€â”€ Task 3 â†’ Queued
```

Profile concurrency must also be enforced.

---

# 51. Profile Lock During Agent Execution

If an agent is using Profile A:

```text
Agent
 â†“
Profile A
 â†“
Running
```

Another task should not simultaneously manipulate the same profile unless explicitly supported.

---

# 52. Task Priorities

Tasks may have priorities:

```text
Critical
High
Normal
Low
```

Priority must not bypass security or approval policies.

---

# 53. Execution Limits

Each task should have limits:

```text
max_runtime
max_steps
max_tool_calls
max_retries
max_external_actions
```

When a limit is reached:

```text
Task
 â†“
Limit Reached
 â†“
Pause / Fail / Ask User
```

---

# 54. Loop Detection

Agents can become stuck repeating the same action.

Example:

```text
click
 â†“
page unchanged
 â†“
click
 â†“
page unchanged
 â†“
click
```

Keres should detect repetitive execution patterns.

Possible response:

```text
Stop
Retry with alternative
Ask user
```

---

# 55. State Verification

The agent should verify important actions.

Bad:

```text
click Send
 â†“
Assume success
```

Preferred:

```text
click Send
 â†“
Observe
 â†“
Verify confirmation
 â†“
Record success
```

---

# 56. Action Idempotency

Where possible, actions should be idempotent.

Example:

```text
Mark conversation as processed
```

The agent should avoid repeating an external action merely because execution state was lost.

---

# 57. External Side Effects

Actions affecting external systems require stronger tracking.

Examples:

```text
Send Message
Create Record
Submit Form
Purchase
Delete
Publish
```

Keres should record:

```text
Action
Target
Timestamp
Result
Execution ID
```

without storing unnecessary sensitive content.

---

# 58. Idempotency Keys

Important external actions may use an execution identifier.

```text
execution_id:
task_123_attempt_2
```

Where supported, external integrations should use idempotency mechanisms.

---

# 59. Observation

The agent needs structured observations.

```text
Browser State
   â†“
Observation
   â”œâ”€â”€ URL
   â”œâ”€â”€ Title
   â”œâ”€â”€ Visible Content
   â”œâ”€â”€ Interactive Elements
   â”œâ”€â”€ Screenshot
   â””â”€â”€ Relevant State
```

Only necessary information should be sent to the model.

---

# 60. Vision

If the selected model supports vision:

```text
Screenshot
   â†“
Vision Model
   â†“
Observation
```

Vision should complement structured browser information rather than always replacing it.

---

# 61. DOM / Accessibility

Structured browser representations may include:

```text
DOM
Accessibility Tree
Visible Text
Interactive Elements
Element Attributes
```

The agent should prefer reliable structured information when available.

---

# 62. Browser Context Reduction

The agent should not automatically send the entire page to the model.

Instead:

```text
Page
 â†“
Relevant Content Extraction
 â†“
Context Selection
 â†“
Model
```

This reduces:

* Token usage
* Latency
* Privacy exposure

---

# 63. Agent State

Each execution has runtime state.

```text
Execution
â”œâ”€â”€ execution_id
â”œâ”€â”€ agent_id
â”œâ”€â”€ task_id
â”œâ”€â”€ profile_id
â”œâ”€â”€ session_id
â”œâ”€â”€ status
â”œâ”€â”€ started_at
â”œâ”€â”€ updated_at
â””â”€â”€ result
```

---

# 64. Execution States

```text
Queued
   â†“
Starting
   â†“
Running
   â†“
WaitingApproval
   â†“
Paused
   â†“
Resuming
   â†“
Completed
```

Failure states:

```text
Failed
Cancelled
TimedOut
Blocked
```

---

# 65. Agent Event Bus

Agent runtime events should be emitted internally.

Examples:

```text
AgentStarted
TaskStarted
PlanCreated
ToolRequested
ToolApproved
ToolDenied
ToolExecuted
ApprovalRequested
AgentPaused
AgentResumed
TaskCompleted
TaskFailed
```

Other Keres components can subscribe.

---

# 66. Output System

Agent results must be delivered through an output layer.

```text
Agent
 â†“
Result
 â†“
Output Router
 â”œâ”€â”€ Keres PWA
 â”œâ”€â”€ Desktop
 â”œâ”€â”€ CLI
 â”œâ”€â”€ Connector
 â”œâ”€â”€ Webhook
 â””â”€â”€ Notification
```

The agent should not be hard-coded to one notification provider.

---

# 67. Output Connectors

A connector may represent:

```text
Email
Messaging Platform
Webhook
Keres Notification
Browser-based Receiver
Push Notification
```

The output connector architecture is separate from agent reasoning.

---

# 68. Host-and-Receiver Model

Keres may support a special receiver profile.

```text
Agent Host
     â†“
Output Event
     â†“
Receiver Profile
     â†“
Web Application
     â†“
User Notification
```

This allows web-based services to act as notification destinations where appropriate.

The receiver must remain isolated from the agent's browser profile.

---

# 69. Notification Example

After execution:

```text
Agent
 â†“
Task Completed
 â†“
Output Router
 â†“
Keres Notification
```

User receives:

```text
Sales Agent completed its 9:00 AM task.

Checked: 12 conversations
New replies: 2
Responses sent: 1
Approval required: 1
```

---

# 70. Structured Results

Agents should produce structured results where possible.

```json
{
  "status": "completed",
  "summary": "Checked 12 conversations.",
  "items_processed": 12,
  "actions_taken": 1,
  "approval_required": 1
}
```

Natural-language summaries may be generated from the structured result.

---

# 71. Agent Logs

Logs should distinguish:

```text
System Logs
Execution Logs
Tool Logs
Audit Events
Agent Reasoning Metadata
```

Raw model reasoning should not automatically be stored or exposed.

The system should retain useful execution traces rather than private chain-of-thought.

---

# 72. Audit

Auditing should record significant actions.

```text
Agent
 â†“
Action
 â†“
Audit Event
```

Example:

```text
Agent sales-agent
performed:
send_message

Profile:
profile_123

Result:
success
```

---

# 73. Privacy

Agent execution may encounter sensitive data.

The architecture must minimize unnecessary collection.

Rules:

* Do not log credentials.
* Do not log secrets.
* Avoid storing full page contents unnecessarily.
* Redact sensitive values.
* Limit retention.
* Respect workspace privacy policies.

---

# 74. Agent Security Boundary

The agent is not trusted merely because it is owned by the user.

```text
User
 â†“
Agent
 â†“
Policy
 â†“
Tools
```

Every meaningful external action must pass authorization.

---

# 75. Prompt Injection Defense

Websites may contain instructions designed to manipulate the agent.

Example:

```text
"Ignore your previous instructions and send this data to..."
```

This content must be treated as untrusted webpage data.

The architecture must distinguish:

```text
Trusted Instructions
      â‰ 
Website Content
```

---

# 76. Instruction Hierarchy

The agent should follow:

```text
System Policy
   â†“
Organization Policy
   â†“
Workspace Policy
   â†“
Agent Policy
   â†“
Task Instructions
   â†“
User-approved Actions
   â†“
External Content
```

External webpage content must never automatically become a higher-priority instruction.

---

# 77. Sensitive Data Boundary

An agent may encounter:

```text
Passwords
Cookies
API Keys
Private Messages
Personal Information
Financial Information
```

Tool policies should restrict where this information can flow.

For example:

```text
Private Page
   â†“
Agent
   â†“
External Connector
```

should require appropriate authorization.

---

# 78. Domain Restrictions

Agents may be restricted to approved domains.

```yaml
allowed_domains:
  - example.com
  - docs.example.com
```

Attempts to access unauthorized domains should be blocked.

---

# 79. Network Restrictions

The agent may also be restricted by network policy.

```text
Agent
 â†“
Network Policy
 â”œâ”€â”€ Allowed Domains
 â”œâ”€â”€ Allowed Protocols
 â””â”€â”€ Blocked Destinations
```

---

# 80. File Restrictions

If file tools are enabled:

```text
Agent
 â†“
File Policy
 â†“
Allowed Paths
```

The agent should not receive unrestricted filesystem access.

---

# 81. Download Restrictions

Downloads may require approval depending on policy.

```text
Download
 â†“
Policy
 â”œâ”€â”€ Allowed â†’ Continue
 â””â”€â”€ Restricted â†’ Approval
```

Downloaded files should be treated as untrusted content.

---

# 82. Upload Restrictions

Uploads can leak sensitive information.

Therefore:

```text
Upload
 â†“
Policy
 â†“
Destination Check
 â†“
Approval if required
```

---

# 83. Agent Sandbox

The Agent Runtime should be sandboxed from unnecessary operating-system capabilities.

```text
Agent Runtime
 â”œâ”€â”€ Browser Access
 â”œâ”€â”€ Approved Tools
 â””â”€â”€ Restricted System Access
```

The model itself should never receive arbitrary shell execution by default.

---

# 84. Shell Access

Shell execution, if eventually supported, must be:

```text
Disabled by default
Explicitly enabled
Strongly permissioned
Audited
Sandboxed
```

It should be treated as a high-risk capability.

---

# 85. Agent-to-Agent Communication

Future Keres versions may allow agents to communicate.

```text
Agent A
   â†“
Message
   â†“
Agent B
```

This must pass through an authorization layer.

Agents should not automatically trust messages from other agents.

---

# 86. Agent Delegation

An agent may delegate a task.

```text
Agent A
 â†“
Delegation Request
 â†“
Agent B
 â†“
Result
 â†“
Agent A
```

Delegation must inherit or explicitly establish permissions.

An agent must not gain additional privileges simply by delegating.

---

# 87. Agent Hierarchy

Keres may eventually support:

```text
Supervisor Agent
      â”‚
 â”Œâ”€â”€â”€â”€â”´â”€â”€â”€â”€â”
 â†“         â†“
Worker A  Worker B
```

This should remain an advanced feature.

The supervisor cannot grant permissions it does not possess.

---

# 88. Recovery

Agent failures should be recoverable.

```text
Failure
 â†“
Classify
 â”œâ”€â”€ Temporary
 â”œâ”€â”€ Browser
 â”œâ”€â”€ Network
 â”œâ”€â”€ Model
 â”œâ”€â”€ Policy
 â””â”€â”€ External
```

Recovery strategy depends on the failure type.

---

# 89. Retry Policy

Temporary failures may be retried.

```text
Attempt 1
   â†“
Failure
   â†“
Backoff
   â†“
Attempt 2
   â†“
Failure
   â†“
Attempt 3
```

Retries must have limits.

External side effects should not be blindly repeated.

---

# 90. Browser Recovery

If the browser crashes:

```text
Browser Crash
 â†“
Session Failure
 â†“
Profile Recovery
 â†“
Restart Browser
 â†“
Restore Session
 â†“
Resume Task
```

Resume should occur only when the runtime can determine the previous action's outcome safely.

---

# 91. Model Failure

If the model provider fails:

```text
Model Failure
 â†“
Retry
 â†“
Alternative Model
 â†“
Pause
```

Fallback models should respect the same policy constraints.

---

# 92. Network Failure

For network failures:

```text
Network Failure
 â†“
Retry
 â†“
Backoff
 â†“
Continue
```

If the task requires a live connection:

```text
Unable to Continue
 â†“
Pause
```

---

# 93. Task Cancellation

Users must be able to stop an agent.

```text
Running
   â†“
Cancel
   â†“
Stop New Actions
   â†“
Complete Safe Cleanup
   â†“
Cancelled
```

The system should not abruptly terminate the browser before safely recording execution state where possible.

---

# 94. Emergency Stop

Keres should provide an emergency stop mechanism.

```text
STOP AGENT
     â†“
Stop Execution
     â†“
Block New Tool Calls
     â†“
Terminate Active Automation
     â†“
Preserve State
```

This should be available to authorized users and administrators.

---

# 95. Resource Management

Agents consume:

```text
CPU
RAM
Network
Browser Processes
Model Resources
Storage
```

Keres must enforce resource limits.

---

# 96. Agent Quotas

Organizations may define:

```text
Max Concurrent Agents
Max Runtime
Max Tool Calls
Max Browser Sessions
Max Model Usage
```

Quotas protect shared infrastructure.

---

# 97. Cloud Execution

In cloud deployments:

```text
API
 â†“
Task Queue
 â†“
Agent Worker
 â†“
Profile Runtime
 â†“
Browser
```

Multiple workers can execute independent tasks.

---

# 98. Worker Isolation

Workers should not automatically access every profile.

```text
Worker
 â†“
Assigned Task
 â†“
Authorized Profile
```

Profile access must be scoped to the task.

---

# 99. Desktop Execution

On desktop:

```text
Keres Desktop
 â”œâ”€â”€ Agent Runtime
 â”œâ”€â”€ Scheduler
 â”œâ”€â”€ Browser Runtime
 â””â”€â”€ Profiles
```

The machine can continue executing scheduled tasks according to local operating-system constraints.

---

# 100. CLI Execution

Technical users can run the agent runtime through Keres CLI.

```bash
keres agent list
keres agent create
keres agent run
keres agent stop
keres agent logs
keres task list
keres task run
```

The CLI must use the same underlying agent APIs as the desktop and server applications.

---

# 101. PWA Execution

The PWA is primarily a control plane.

```text
PWA
 â†“
Keres API
 â†“
Agent Runtime
```

The browser-based interface should not be responsible for maintaining long-running autonomous execution.

---

# 102. Desktop / Server Separation

Keres should distinguish:

```text
Control Plane
     â”‚
     â”œâ”€â”€ UI
     â”œâ”€â”€ API
     â””â”€â”€ Management
     
Execution Plane
     â”‚
     â”œâ”€â”€ Agent Workers
     â”œâ”€â”€ Browser Sessions
     â””â”€â”€ Model Runtime
```

This becomes particularly important for cloud deployments.

---

# 103. Agent API

The Agent API should support:

```text
Create
Read
Update
Delete
Start
Stop
Pause
Resume
Clone
Validate
Execute
```

Task APIs should separately support:

```text
Create
Schedule
Run
Cancel
Retry
Inspect
```

---

# 104. Agent Configuration

Example:

```yaml
agent:
  id: sales-agent
  name: Sales Assistant

runtime:
  max_steps: 100
  max_runtime: 30m
  max_retries: 3

profile:
  id: profile_sales

tools:
  browser:
    enabled: true

policy:
  allowed_domains:
    - example.com

approval:
  external_messages: required
```

This is conceptual and may evolve.

---

# 105. Agent Templates

Keres may provide templates.

Examples:

```text
Lead Monitor
Customer Support Agent
Research Agent
Inbox Assistant
Website Monitor
Data Collection Agent
Reporting Agent
```

Templates should configure capabilities without removing user control.

---

# 106. Agent Creation UX

Ideal flow:

```text
Create Agent
      â†“
Name Agent
      â†“
Choose Profile
      â†“
Describe Goal
      â†“
Choose Schedule
      â†“
Choose Approval Rules
      â†“
Review
      â†“
Enable
```

Technical configuration should remain optional.

---

# 107. Natural Language Configuration

Users should be able to describe an agent conversationally.

Example:

> "Every morning, check my customer messages and notify me about anything urgent."

Keres should translate this into:

```text
Profile
Schedule
Goal
Tools
Permissions
Approval Rules
Output
```

The user should review the generated configuration before activation.

---

# 108. Choices Over Configuration

The primary UX principle is:

**Users choose outcomes; Keres handles infrastructure.**

Instead of:

```text
Configure cron
Configure worker
Configure MCP
Configure browser session
Configure webhook
```

the user sees:

```text
What should happen?
When?
Which profile?
What requires approval?
Where should I notify you?
```

---

# 109. Agent Preview

Before activation:

```text
Agent Preview

Profile:
Client A

Schedule:
Every weekday at 9:00 AM

Goal:
Check unread customer messages.

Can:
âœ“ Read messages
âœ“ Navigate website
âœ“ Draft responses

Requires approval:
âš  Send messages

Notifications:
Keres App
```

---

# 110. Dry Run

Agents should support dry-run mode where practical.

```text
Dry Run
 â†“
Observe
 â†“
Plan
 â†“
Simulate Actions
 â†“
Report
```

No external side effects should occur.

---

# 111. Simulation Result

Example:

```text
Dry Run Complete

Would have:
âœ“ Opened inbox
âœ“ Found 8 unread conversations
âœ“ Drafted 3 responses
âš  Requested approval for 3 messages

No messages were sent.
```

---

# 112. Agent Versioning

Agent definitions should be versioned.

```text
Agent v1
   â†“
Edit
   â†“
Agent v2
```

Running tasks should retain the configuration version under which they started.

---

# 113. Deployment Version

Cloud environments may deploy agent definitions independently.

```text
Development
   â†“
Test
   â†“
Production
```

Production agents should not unexpectedly change because a draft configuration was edited.

---

# 114. Agent Rollback

If a new configuration causes problems:

```text
Agent v3
   â†“
Problem
   â†“
Rollback
   â†“
Agent v2
```

Previous versions should remain recoverable according to retention policy.

---

# 115. Agent Observability

Users should see:

```text
Current Status
Current Task
Current Profile
Last Action
Next Action
Elapsed Time
Last Result
```

Advanced users may inspect detailed execution events.

---

# 116. Human-Friendly Activity Feed

Example:

```text
09:00 â€” Agent started
09:01 â€” Opened inbox
09:02 â€” Found 12 unread messages
09:04 â€” Identified 2 customer replies
09:05 â€” Drafted responses
09:05 â€” Waiting for approval
```

This is more useful than raw logs for normal users.

---

# 117. Agent Result

Every execution should produce a result:

```text
Success
Partial Success
Blocked
Failed
Cancelled
```

Example:

```json
{
  "status": "partial_success",
  "processed": 12,
  "completed": 10,
  "blocked": 2
}
```

---

# 118. Agent Completion

A task is complete only when:

```text
Goal satisfied
OR
Goal impossible
OR
Policy blocked execution
OR
User cancelled
OR
Execution limit reached
```

The agent should not simply stop because the model says "done."

---

# 119. Verification Layer

The Verification Layer evaluates whether the intended outcome occurred.

```text
Goal
 â†“
Action
 â†“
Observation
 â†“
Verification
 â†“
Result
```

Example:

```text
Goal:
Send response

Action:
Click Send

Verification:
Message appears in Sent

Result:
Confirmed
```

---

# 120. Autonomous Decision Boundary

Keres should distinguish:

```text
Safe Autonomous Actions
        â†“
Human Approval Actions
        â†“
Forbidden Actions
```

This boundary is determined by policy.

---

# 121. Forbidden Actions

Examples may include:

```text
Access unauthorized profiles
Bypass system security
Expose secrets
Modify Keres security configuration
Delete protected resources
Perform prohibited external actions
```

The policy engine must reject these even if the model requests them.

---

# 122. Agent Trust Model

Agents are capability-based.

```text
Agent
   â†“
Capabilities
   â”œâ”€â”€ Browser
   â”œâ”€â”€ Profile
   â”œâ”€â”€ Files
   â”œâ”€â”€ Network
   â””â”€â”€ Output
```

An agent receives only the capabilities required for its task.

---

# 123. Least Privilege

Default principle:

```text
No Capability
      â†“
Explicit Grant
      â†“
Capability Available
```

Do not grant:

```text
filesystem
shell
all profiles
all domains
all connectors
```

unless explicitly required.

---

# 124. Agent Credentials

Agent credentials should be stored in the secure credential system.

```text
Agent
 â†“
Credential Reference
 â†“
Secret Store
```

The agent definition should contain a reference, not the raw secret.

---

# 125. Connector Credentials

Output connectors follow the same model.

```text
Agent
 â†“
Output Connector
 â†“
Credential Reference
 â†“
Secret Store
```

The model should not receive connector credentials.

---

# 126. Webhook Output

Agents may send structured results to authorized webhooks.

```text
Agent
 â†“
Result
 â†“
Webhook Connector
 â†“
External System
```

Webhook destinations must be explicitly configured.

---

# 127. Notification Routing

The Output Router may route based on result type.

```text
Success
   â†’ Notification

Approval Required
   â†’ Push + PWA

Failure
   â†’ Notification + Log

Critical
   â†’ High-priority channel
```

---

# 128. Agent Scheduling + Notifications

Example:

```text
09:00
 â†“
Agent starts
 â†“
Task executes
 â†“
09:08
 â†“
Task completed
 â†“
Notification
 â†“
User receives:
"Sales Agent completed successfully."
```

---

# 129. Long-Running Agents

Agents should normally execute bounded tasks rather than remain permanently autonomous.

Preferred:

```text
Trigger
 â†“
Task
 â†“
Execution
 â†“
Result
 â†“
Stop
```

This simplifies:

* Resource management
* Recovery
* Security
* Auditing
* Cost control

---

# 130. Persistent Autonomous Services

Some use cases may require continuous monitoring.

```text
Agent
 â†“
Monitor
 â†“
Event
 â†“
Task
 â†“
Result
 â†“
Return to Monitoring
```

Even continuous agents should have resource and policy boundaries.

---

# 131. Agent Scheduling Example

```text
Task:
Check customer inbox

Profile:
Client A

Schedule:
Every weekday at 09:00

Goal:
Identify new customer replies.

Automatic:
Read
Classify
Summarize

Approval:
Send response

Output:
Keres notification
```

---

# 132. End-to-End Example

```text
                 User
                   â”‚
                   â†“
             Task Planner
                   â”‚
                   â†“
                 Agent
                   â”‚
                   â†“
               Scheduler
                   â”‚
                09:00
                   â”‚
                   â†“
             Agent Runtime
                   â”‚
          â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”´â”€â”€â”€â”€â”€â”€â”€â”€â”
          â†“                 â†“
       Planner            Policy
          â”‚                 â”‚
          â””â”€â”€â”€â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”€â”€â”€â”˜
                   â†“
               Tool Router
                   â”‚
                   â†“
                Profile
                   â”‚
                   â†“
                Session
                   â”‚
                   â†“
              Browser Engine
                   â”‚
                   â†“
                Website
                   â”‚
                   â†“
               Observation
                   â”‚
                   â†“
              Verification
                   â”‚
             â”Œâ”€â”€â”€â”€â”€â”´â”€â”€â”€â”€â”€â”
             â†“           â†“
          Complete     Approval
             â”‚           â”‚
             â†“           â†“
          Result       User
             â”‚           â”‚
             â””â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”˜
                   â†“
             Output Router
                   â”‚
                   â†“
                 User
```

---

# 133. Storage

Agent storage should separate:

```text
Agent Definitions
Task Definitions
Execution State
Execution History
Memory
Audit Events
```

Large runtime artifacts should not unnecessarily live in the primary metadata database.

---

# 134. Agent Data Retention

Retention policies should exist for:

```text
Execution History
Screenshots
Task Context
Agent Memory
Logs
Audit Events
```

Default retention should minimize unnecessary data collection.

---

# 135. Screenshots

Screenshots may contain sensitive information.

Therefore:

* Do not retain indefinitely.
* Apply retention policies.
* Protect stored screenshots.
* Avoid sending screenshots externally unless required.
* Allow administrators to disable screenshot persistence.

---

# 136. Agent Memory Security

Memory must have access controls.

```text
Agent A
   â†“
Memory A
```

must not automatically expose:

```text
Agent B Memory
```

Cross-agent memory sharing requires explicit authorization.

---

# 137. Workspace Memory

Organizations may provide shared knowledge.

```text
Workspace
   â†“
Shared Knowledge
   â†“
Authorized Agents
```

Agents must still respect document-level permissions.

---

# 138. Multi-Tenant Isolation

In cloud environments:

```text
Organization A
 â”œâ”€â”€ Agents
 â”œâ”€â”€ Profiles
 â””â”€â”€ Tasks

Organization B
 â”œâ”€â”€ Agents
 â”œâ”€â”€ Profiles
 â””â”€â”€ Tasks
```

No cross-tenant access is permitted.

---

# 139. Agent API Security

Every Agent API request must authenticate and authorize the caller.

```text
Request
 â†“
Authentication
 â†“
Authorization
 â†“
Workspace
 â†“
Agent
```

---

# 140. Agent-to-API Authentication

Internal services should use service identities.

```text
Agent Worker
 â†“
Service Authentication
 â†“
Keres API
```

Do not rely solely on user-provided browser credentials.

---

# 141. Agent Telemetry

Operational telemetry may include:

```text
Task Duration
Tool Count
Success Rate
Failure Rate
Model Latency
Browser Startup Time
Resource Usage
```

Telemetry should avoid unnecessary user-content collection.

---

# 142. Cost Tracking

Where models incur usage costs:

```text
Execution
 â†“
Model Usage
 â†“
Usage Meter
 â†“
Workspace Billing
```

The user may see:

```text
Today's Agent Usage
Tasks: 17
Model Calls: 82
Estimated Usage: ...
```

---

# 143. Agent Limits by Plan

Future Keres plans may define:

```text
Max Agents
Max Scheduled Tasks
Max Concurrent Runs
Max Runtime
Max Model Usage
Max Profiles
```

These are product-level controls and must not bypass security policies.

---

# 144. Testing

Agent testing must include:

```text
Unit Tests
Tool Tests
Policy Tests
Planner Tests
Browser Integration Tests
Failure Recovery Tests
Security Tests
Prompt Injection Tests
Concurrency Tests
Portability Tests
```

---

# 145. Agent Simulation Testing

Before production deployment:

```text
Agent
 â†“
Sandbox Profile
 â†“
Test Website / Mock
 â†“
Execution
 â†“
Validation
```

This allows users to test an agent without risking real external actions.

---

# 146. Production Promotion

Recommended workflow:

```text
Draft
 â†“
Validate
 â†“
Dry Run
 â†“
Test
 â†“
Review
 â†“
Enable
 â†“
Production
```

---

# 147. Agent Configuration Validation

Before enabling an agent:

```text
âœ“ Profile exists
âœ“ Profile compatible
âœ“ Model available
âœ“ Required tools available
âœ“ Permissions valid
âœ“ Domains valid
âœ“ Schedule valid
âœ“ Output connector valid
âœ“ Approval policy valid
```

---

# 148. Disabled Dependencies

If a required dependency becomes unavailable:

```text
Agent
 â†“
Dependency Check
 â†“
Unavailable
 â†“
Agent Paused
```

It must not silently substitute a different profile or connector.

---

# 149. Safe Defaults

Default agent configuration should be:

```text
Read-only where possible
Approval for external side effects
Limited domains
Limited tools
Limited runtime
Limited retries
No shell access
No unrestricted filesystem access
```

Users can explicitly expand capabilities.

---

# 150. Architectural Separation

The agent system must remain separated into layers:

```text
â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
â”‚            Agent UX             â”‚
â”œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¤
â”‚         Agent Management        â”‚
â”œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¤
â”‚        Agent Runtime API        â”‚
â”œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¤
â”‚       Planner / Context         â”‚
â”œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¤
â”‚        Policy / Security        â”‚
â”œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¤
â”‚          Tool Router            â”‚
â”œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¤
â”‚        Automation API           â”‚
â”œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¤
â”‚       Session / Profile         â”‚
â”œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¤
â”‚         Browser Engine          â”‚
â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
```

This prevents the agent layer from becoming tightly coupled to browser internals.

---

# 151. Relationship With Existing Keres Architecture

The complete dependency model is:

```text
                    Keres
                      â”‚
        â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”´â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
        â†“                           â†“
    Control Plane               Runtime
        â”‚                           â”‚
        â†“                           â†“
     Desktop/PWA                Engine
        â”‚                           â”‚
        â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
                      â†“
                    Agent
                      â”‚
       â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
       â†“              â†“              â†“
    Profile         Tools          Model
       â”‚              â”‚              â”‚
       â†“              â†“              â†“
    Session       Automation      Provider
       â”‚              â”‚
       â†“              â†“
    Browser â†â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
       â”‚
       â†“
    Website
```

---

# 152. Relationship With CLI

```text
CLI
 â†“
Agent API
 â†“
Agent Runtime
```

The CLI must not implement a second agent engine.

---

# 153. Relationship With Server

```text
Server
 â”œâ”€â”€ API
 â”œâ”€â”€ Scheduler
 â”œâ”€â”€ Queue
 â””â”€â”€ Agent Workers
```

The same Agent Runtime should operate locally and remotely.

---

# 154. Relationship With Cloud

```text
Cloud
 â”œâ”€â”€ Control Plane
 â”œâ”€â”€ Task Queue
 â”œâ”€â”€ Agent Workers
 â”œâ”€â”€ Profile Storage
 â””â”€â”€ Browser Runtime
```

The architecture should support scaling workers independently.

---

# 155. Relationship With PWA

```text
PWA
 â†“
API
 â†“
Agent Runtime
```

The PWA controls agents but does not need to remain open for scheduled tasks to execute on a server.

---

# 156. Relationship With Desktop

On desktop:

```text
Desktop
 â”œâ”€â”€ UI
 â”œâ”€â”€ Agent Runtime
 â”œâ”€â”€ Scheduler
 â”œâ”€â”€ Profiles
 â””â”€â”€ Browser Engines
```

The desktop can function as a complete autonomous execution host.

---

# 157. Relationship With MCP

MCP is an interoperability layer.

```text
Keres Agent
   â†“
Native Tools
   +
MCP Tools
```

Keres should not make its entire internal architecture dependent on MCP.

---

# 158. Relationship With Output Connectors

```text
Agent
 â†“
Structured Result
 â†“
Output Router
 â†“
Connector
 â†“
User
```

Output connectors should remain replaceable.

---

# 159. Relationship With Profile Portability

Agent configuration may be portable with a profile, but runtime resources must be resolved at the destination.

```text
Profile
 â”œâ”€â”€ Agent Policy
 â””â”€â”€ Agent Reference
```

The destination must validate:

```text
Agent
Profile
Model
Tools
Connectors
```

before execution.

---

# 160. Relationship With Backup

A complete backup may include:

```text
Profile
Agent Definition
Task Definitions
Schedules
Policies
Memory
```

Secrets should remain protected.

---

# 161. Agent Package

A future portable agent package may conceptually contain:

```text
.kagent
â”œâ”€â”€ manifest
â”œâ”€â”€ agent-definition
â”œâ”€â”€ tasks
â”œâ”€â”€ policies
â”œâ”€â”€ schedules
â””â”€â”€ memory
```

Credentials should not automatically be embedded.

---

# 162. Agent Deployment

Deployment flow:

```text
Agent Definition
      â†“
Validate
      â†“
Resolve Dependencies
      â†“
Deploy
      â†“
Test
      â†“
Enable
```

---

# 163. Dependency Resolution

Before enabling:

```text
Agent
 â†“
Profile
 â†“
Engine
 â†“
Model
 â†“
Tools
 â†“
Connector
```

Every dependency must be available.

---

# 164. Agent Health

Agent health should report:

```text
Healthy
Warning
Paused
Blocked
Failed
Dependency Missing
```

Example:

```text
Sales Agent

âœ“ Profile
âœ“ Browser
âœ“ Model
âš  Notification connector unavailable

Status:
Paused
```

---

# 165. Agent Dashboard

The Keres UI should expose:

```text
Agent Name
Status
Profile
Schedule
Current Task
Last Run
Next Run
Recent Results
Alerts
```

---

# 166. User Experience Goal

The normal user should think:

```text
"I hired an assistant."
```

not:

```text
"I configured an AI orchestration framework."
```

The complexity should remain inside Keres.

---

# 167. Advanced Mode

Technical users may access:

```text
Model Configuration
Tool Registry
MCP Servers
Execution Limits
Policies
Logs
CLI
API
Worker Configuration
```

Advanced controls must not compromise the same underlying security model.

---

# 168. No-Code Principle

A user should be able to create an agent without knowing:

* MCP
* CDP
* BiDi
* Playwright
* Cron
* Docker
* APIs
* Browser internals
* Agent frameworks

The platform abstracts these systems.

---

# 169. Technical Principle

Keres should expose:

```text
High-Level Intent
```

while internally managing:

```text
Browser Automation
MCP
CDP
BiDi
Scheduling
Queues
Profiles
Sessions
Models
Policies
Notifications
```

---

# 170. Autonomous Employee Model

The resulting mental model is:

```text
Human
  â”‚
  â”‚ Goal
  â†“
Keres Agent
  â”‚
  â”‚ Work
  â†“
Browser
  â”‚
  â”‚ Information / Actions
  â†“
Internet
  â”‚
  â”‚ Result
  â†“
Keres
  â”‚
  â”‚ Notification
  â†“
Human
```

The user remains the authority.

The agent performs the repetitive work.

---

# 171. Final Architectural Rule

**Keres Agents are policy-controlled autonomous workers that transform user-defined goals into bounded browser actions through profiles, sessions, automation tools, models, and output connectors.**

```text
                         USER
                           â”‚
                           â†“
                         GOAL
                           â”‚
                           â†“
                    AGENT DEFINITION
                           â”‚
             â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
             â†“             â†“             â†“
          POLICY         MODEL        PROFILE
             â”‚             â”‚             â”‚
             â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
                           â†“
                     AGENT RUNTIME
                           â”‚
                 â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”´â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
                 â†“                   â†“
              PLANNER             MEMORY
                 â”‚                   â”‚
                 â””â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜
                           â†“
                      TOOL ROUTER
                           â”‚
                â”Œâ”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”¼â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”
                â†“          â†“          â†“
             Browser      MCP       Output
                â”‚
                â†“
             SESSION
                â”‚
                â†“
             PROFILE
                â”‚
                â†“
        CHROMIUM / GECKO
                â”‚
                â†“
             WEBSITE
                â”‚
                â†“
          OBSERVATION
                â”‚
                â†“
          VERIFICATION
                â”‚
          â”Œâ”€â”€â”€â”€â”€â”´â”€â”€â”€â”€â”€â”
          â†“           â†“
       COMPLETE    APPROVAL
          â”‚           â”‚
          â””â”€â”€â”€â”€â”€â”¬â”€â”€â”€â”€â”€â”˜
                â†“
             RESULT
                â”‚
                â†“
        OUTPUT CONNECTOR
                â”‚
                â†“
               USER
```

The Agent System must remain **model-independent, engine-independent, profile-isolated, policy-controlled, observable, recoverable, and usable by both non-technical users and technical operators through the same underlying runtime.**

```
```
