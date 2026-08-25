Stage 25 — Output Architecture

Purpose

Separate what Keres produces from how that result is delivered.

The agent, task runtime, and scheduler must never contain hard-coded notification or delivery logic.

Keres should produce structured output events that can later be consumed by PWA, email, webhooks, messaging systems, browser connectors, or other supported destinations.

This stage implements the existing OUTPUT_ARCHITECTURE.md contract. It does not create another output subsystem.


---

Primary Goal

Establish a stable output pipeline:

Agent
  ↓
Task Execution
  ↓
Task Result
  ↓
Output Event
  ↓
Output Router
  ↓
Delivery System

The output layer owns the transformation from execution results into durable, routable output events.

It does not own connector-specific delivery implementation.


---

25.1 Output Model

Implement the Keres output model defined by OUTPUT_ARCHITECTURE.md.

Core entities:

OutputEvent
TaskResult
ExecutionSummary
ErrorOutput
ApprovalRequest
OutputPolicy
DeliveryStatus

Each output must have a stable identity.

Example conceptual model:

OutputEvent
├── id
├── task_id
├── execution_id
├── agent_id
├── profile_id
├── type
├── payload
├── metadata
├── created_at
├── output_policy
└── delivery_state

The exact storage representation should follow the existing architecture contract.


---

25.2 Output Event Types

Implement standardized output categories.

Task Result

Normal successful task output.

TASK_RESULT

Examples:

extracted information

generated content

completed browser operation

structured dataset

execution summary


Execution Summary

Human-readable summary of what happened.

EXECUTION_SUMMARY

Example:

Task completed successfully.

Profile: Marketing Account
Pages visited: 14
Actions performed: 27
Items processed: 12
Duration: 4m 18s

Error Output

Structured execution failure.

ERROR

Must contain enough information for the user and delivery layer to understand:

what failed

where it failed

whether it is retryable

execution identity

relevant error category


Approval Request

Generated when an agent reaches an action requiring human approval.

APPROVAL_REQUEST

This must integrate with the existing permission and HITL architecture.

System Event

Optional operational events where defined by the existing output contract.

SYSTEM_EVENT

Do not create unnecessary event types.


---

25.3 Output Payload

Outputs must contain structured payloads rather than only human-readable text.

Example:

OutputEvent
├── type: TASK_RESULT
├── payload:
│   ├── summary
│   ├── data
│   ├── artifacts
│   └── metrics

This allows different consumers to represent the same result appropriately.

For example:

Same OutputEvent
       │
       ├── PWA → visual result
       ├── Email → formatted message
       ├── Webhook → JSON
       └── Browser Connector → browser action

The producer does not need to know which representation will ultimately be used.


---

25.4 Output Policy

Implement the output policy defined by the architecture contract.

A task may specify:

Output Policy
├── destinations
├── event_types
├── delivery_behavior
├── retention
└── failure_behavior

The output policy determines what should happen to the result.

It does not contain connector implementation details.

Example:

Task
 └── Output Policy
      ├── Task Result → PWA
      ├── Error → PWA + Email
      └── Approval → PWA


---

25.5 Output Router Boundary

Implement the output routing boundary.

Task Result
     ↓
Output Event
     ↓
Output Router
     ↓
Connector System

The Output Router determines which destinations should receive an event according to the output policy.

It must not directly implement:

SMTP

WhatsApp APIs

Telegram APIs

browser automation

webhook HTTP clients

PWA transport


Those belong to the connector layer implemented in Stage 26.


---

25.6 Result Persistence

Output events must be persistable.

Implement:

output event storage

task-result persistence

execution-summary persistence

error persistence

approval-request persistence

output event retrieval

output event status

output event timestamps

output event correlation


Results should survive:

application restart

worker restart

temporary connector failure

network interruption


The exact persistence mechanism must follow the existing Keres storage architecture.


---

25.7 Output Identity & Correlation

Every output should be traceable back through the execution hierarchy.

Output Event
    ↓
Task Execution
    ↓
Task
    ↓
Agent
    ↓
Profile
    ↓
Session

Implement correlation identifiers where defined by the existing contracts.

This allows users and operators to answer:

> "Why did Keres produce this output?"



without inspecting unrelated logs.


---

25.8 Delivery State

Implement output-level delivery state.

Example:

PENDING
  ↓
ROUTED
  ↓
DELIVERING
  ↓
DELIVERED

Failure states:

DELIVERY_FAILED
DELIVERY_RETRYING
DELIVERY_EXHAUSTED

The exact state machine must remain compatible with the existing output and connector contracts.

Important:

Output creation and output delivery are different lifecycle concerns.

A task may successfully produce an output even when delivery temporarily fails.


---

25.9 Failure Isolation

Connector failures must not corrupt task execution results.

Example:

Task
 ↓
Completed
 ↓
Output Created
 ↓
Email Delivery Failed

The task should remain:

COMPLETED

while the delivery state becomes:

DELIVERY_FAILED

This distinction is critical.

The system must never report:

> "Task failed"



merely because:

> "Email delivery failed."




---

25.10 Retry Boundary

Output Architecture should define whether an output requires retry, while the Connector Architecture owns the actual delivery retry mechanism.

Example:

Output Event
     ↓
Output Policy
     ↓
Delivery Required
     ↓
Connector
     ↓
Retry Policy

Stage 25 should not implement connector-specific retry workers.

That belongs to Stage 26.


---

25.11 Idempotency

Output generation and routing must support idempotency.

A retry must not accidentally create multiple logically identical outputs.

Example:

Execution
   ↓
OutputEvent ID: output_123
   ↓
Delivery attempt
   ↓
Network timeout
   ↓
Retry

The retry must continue operating on:

output_123

rather than creating:

output_124

for the same logical result.


---

25.12 Output Ordering

Where ordering matters, preserve the relationship between events.

Example:

Task Started
     ↓
Approval Requested
     ↓
Approval Granted
     ↓
Task Completed

Output consumers should be able to reconstruct the execution timeline.

Ordering guarantees should be explicit rather than assumed.


---

25.13 Artifacts

Outputs may reference generated artifacts.

Examples:

screenshots

exported files

datasets

reports

structured JSON

generated documents


The output architecture should reference artifacts rather than embedding large binary objects directly into output events.

Conceptually:

OutputEvent
   │
   ├── summary
   ├── structured_data
   └── artifacts
          ├── artifact_1
          └── artifact_2

Artifact storage remains governed by the existing storage architecture.


---

25.14 Security Boundary

Outputs may contain sensitive information.

Implement integration with:

permission system

profile ownership

task ownership

organization boundaries

access control

secret redaction

sensitive-data handling


The output system must not accidentally expose:

credentials

authentication tokens

private cookies

session secrets

internal filesystem paths

provider credentials

protected profile information


Sensitive output handling should reuse existing Keres security contracts rather than creating a second security model.


---

25.15 Output Inspection

Provide APIs for inspecting outputs.

Required capabilities:

Create Output
Get Output
List Outputs
Get Output Status
Get Task Outputs
Get Execution Outputs
Get Delivery State

Users should be able to inspect:

Task
 ↓
Execution
 ↓
Outputs

without opening developer logs.


---

25.16 Output Events & Activity Timeline

The output system should integrate with the existing activity/event infrastructure.

Example:

09:00  Task started
09:01  Profile launched
09:03  Task completed
09:03  Result generated
09:03  Result delivered

The output system should contribute events to this timeline without duplicating the activity architecture.


---

25.17 API Boundary

The output system should expose a stable internal API.

Conceptually:

Output API
├── create_output()
├── get_output()
├── list_outputs()
├── route_output()
├── get_delivery_status()
├── acknowledge_output()
└── expire_output()

Only capabilities required by the existing architecture should be implemented.

Do not create speculative APIs.


---

25.18 Integration With Stage 26

The boundary between Stage 25 and Stage 26 must remain explicit.

Stage 25 owns

Task Result
Output Event
Output Policy
Output Routing
Output Persistence
Output State
Output Security

Stage 26 owns

Connector Interface
Connector Registry
Connector Authentication
Connector Delivery
Connector Retry
Connector Health
Connector Routing

Architecture:

STAGE 25
                    │
              Output Event
                    │
             Output Router
                    │
                    ▼
                 STAGE 26
             Connector System
              ┌─────┼─────┐
              ▼     ▼     ▼
             PWA  Email  Webhook

This prevents the output system from becoming coupled to individual notification providers.


---

25.19 Integration With Agent Runtime

The agent runtime must only produce results.

It must not directly invoke:

send_email()
send_webhook()
send_message()
send_notification()

Instead:

Agent
 ↓
Task Execution
 ↓
Task Result
 ↓
Output Event
 ↓
Output Router
 ↓
Connector

This preserves the architectural boundary established earlier.


---

25.20 Integration With Human-in-the-Loop

Approval requests are outputs, but they remain governed by the Permission Engine.

Architecture:

Agent
 ↓
Requested Action
 ↓
Permission Engine
 ↓
ASK
 ↓
Approval Request
 ↓
Output Event
 ↓
Output Router
 ↓
User
 ↓
Approval / Denial
 ↓
Permission Engine
 ↓
Agent Execution

The Output System transports the approval request.

It does not decide whether the action should be allowed.


---

25.21 Testing

Implement tests for:

Unit Tests

output creation

output validation

output persistence

output policy evaluation

routing decisions

output state transitions

idempotency

correlation


Integration Tests

task → output

execution → output

output → router

approval → output

output persistence across restart

failed delivery state


Failure Tests

database interruption

application restart

worker restart

duplicate event

malformed output

connector unavailable

delivery timeout



---

25.22 Observability

Output operations must produce structured events suitable for Stage 37 monitoring.

Track:

Outputs Created
Outputs Routed
Outputs Delivered
Outputs Failed
Outputs Retried
Outputs Expired
Delivery Latency
Output Processing Latency

Do not expose raw internal logs as the primary user-facing representation.


---

25.23 Performance Requirements

The output system must not become a bottleneck for agent execution.

Output creation should be lightweight.

Large artifacts should not block task completion unnecessarily.

Prefer:

Task
 ↓
Persist Result
 ↓
Create Output Event
 ↓
Continue / Complete
 ↓
Asynchronous Delivery

rather than:

Task
 ↓
Wait for Email
 ↓
Wait for Webhook
 ↓
Wait for Messaging
 ↓
Complete

The exact asynchronous behavior must follow the existing runtime and task contracts.


---

25.24 Exit Criteria

Stage 25 is complete when:

Task results can be represented as structured output events.

Execution summaries can be persisted.

Errors can be represented independently from task state.

Approval requests can become routable output events.

Output policies determine destinations without containing connector logic.

Output events are persisted reliably.

Output events have stable identities.

Output delivery state is tracked independently from task execution state.

Duplicate delivery can be prevented through idempotency.

Outputs can be traced back to tasks and executions.

Sensitive output is protected by existing authorization and security boundaries.

The Output Router can hand events to the Connector System.

No connector-specific delivery implementation exists inside the output layer.

Existing OUTPUT_ARCHITECTURE.md contracts are implemented rather than duplicated.

Stage 26 can build the Connector Architecture directly on top of this output layer.



---

Architectural Rule

Stage 25 creates the result. Stage 26 delivers the result.

KERES
                      │
                Agent Runtime
                      │
                   Task
                      │
                Task Result
                      │
                ┌─────▼─────┐
                │  OUTPUT   │
                │  STAGE 25 │
                └─────┬─────┘
                      │
                Output Event
                      │
                Output Router
                      │
                ┌─────▼─────┐
                │ CONNECTOR │
                │  STAGE 26 │
                └─────┬─────┘
                      │
          ┌───────────┼───────────┐
          ▼           ▼           ▼
         PWA        Email      Webhook

Do not rebuild the agent runtime, permission system, task system, scheduler, or connector architecture here. Stage 25 implements the existing output contract and establishes the clean boundary required for Stage 26.