REMOTE_CONTROL_ARCHITECTURE.md

Project: Keres Browser
Scope: Remote control of Keres desktop, local server, and cloud-hosted instances
Status: Planning
Version: 1.0

---

1. Purpose

"REMOTE_CONTROL_ARCHITECTURE.md" defines how users remotely monitor and control Keres instances from the Keres PWA, desktop application, CLI, and authorized remote clients.

Remote control allows a user to manage Keres without being physically present at the machine running the Keres runtime.

The architecture covers:

- Remote instance discovery
- Remote authentication
- Instance registration
- Remote commands
- Agent control
- Task control
- Scheduler control
- Profile control
- Connector management
- Notifications
- Human-in-the-loop actions
- Real-time state
- Command authorization
- Command execution
- Offline behavior
- Audit logging
- Remote control security

---

2. Core Principle

Remote control is a control-plane capability, not direct access to the Keres runtime.

User
  ↓
Keres PWA
  ↓
Keres API
  ↓
Authorization
  ↓
Remote Command
  ↓
Keres Control Plane
  ↓
Runtime

The remote client never directly manipulates:

Browser processes
Profile directories
Cookies
Browser databases
Runtime memory
Operating-system processes

unless a specifically authorized Keres service performs the operation.

---

3. Remote Control Model

Keres supports three major operating models.

                    Keres
                      │
          ┌───────────┼───────────┐
          │           │           │
        Local        LAN        Cloud
          │           │           │
       Desktop      Server      Server
          │           │           │
          └───────────┼───────────┘
                      │
                   Remote
                   Control

A user may therefore control:

- Keres on their Windows PC
- Keres on a local server
- Keres on a cloud VM
- Keres running in a managed environment

through the same conceptual control interface.

---

4. Control Plane vs Data Plane

Keres must clearly separate remote control from runtime execution.

┌─────────────────────────────────────────────┐
│              CONTROL PLANE                  │
│                                             │
│ PWA                                         │
│ CLI                                         │
│ Desktop UI                                  │
│ API                                         │
│ Authentication                              │
│ Authorization                               │
│ Commands                                    │
│ Audit                                       │
└──────────────────────┬──────────────────────┘
                       │
                       ↓
┌─────────────────────────────────────────────┐
│                DATA PLANE                   │
│                                             │
│ Agent Runtime                               │
│ Scheduler                                   │
│ Browser Profiles                            │
│ Chromium / Gecko                            │
│ Connectors                                  │
│ Browser Sessions                             │
└─────────────────────────────────────────────┘

The control plane tells the runtime what to do.

The runtime performs the actual work.

---

5. Remote Control Architecture

                         USER
                           │
                           ↓
                    ┌────────────┐
                    │  Keres PWA │
                    └─────┬──────┘
                          HTTPS
                           │
                           ↓
                  ┌─────────────────┐
                  │   Keres API     │
                  └────────┬────────┘
                           │
                    Authentication
                           │
                    Authorization
                           │
                    Command Router
                           │
                           ↓
                  ┌─────────────────┐
                  │ Control Service │
                  └────────┬────────┘
                           │
                    Command Queue
                           │
                           ↓
                  ┌─────────────────┐
                  │ Keres Runtime   │
                  └────────┬────────┘
                           │
             ┌─────────────┼─────────────┐
             │             │             │
           Agent         Task         Profile
           Runtime      Runtime       Runtime

---

6. Remote Command Lifecycle

Every remote command follows a controlled lifecycle.

User Action
    ↓
Authentication
    ↓
Authorization
    ↓
Validation
    ↓
Command Creation
    ↓
Command Queue
    ↓
Runtime Delivery
    ↓
Execution
    ↓
Result
    ↓
Audit
    ↓
UI Update

---

7. Command Example

A user presses:

[Pause Agent]

The PWA does not directly stop the agent.

Instead:

PWA
 ↓
POST /agents/{id}/pause
 ↓
Authentication
 ↓
Authorization
 ↓
Command
 ↓
Agent Runtime
 ↓
Pause
 ↓
Result
 ↓
PWA

---

8. Command Types

Remote commands should be categorized.

Read Commands

get_status
get_agent
get_task
get_profile
get_connector
get_activity
get_logs

Control Commands

start
pause
resume
stop
restart

Configuration Commands

update_task
update_schedule
update_agent
configure_connector

Lifecycle Commands

create
delete
enable
disable

Approval Commands

approve
reject
request_review

---

9. Command Risk Levels

Commands should have explicit risk classifications.

LOW
MEDIUM
HIGH
CRITICAL

Example:

Mark notification read
        ↓
LOW

Pause agent
        ↓
MEDIUM

Delete profile
        ↓
HIGH

Delete workspace
        ↓
CRITICAL

---

10. Risk-Based Authorization

Higher-risk commands may require stronger controls.

LOW
 ↓
Normal session

MEDIUM
 ↓
Normal authorization

HIGH
 ↓
Explicit confirmation

CRITICAL
 ↓
Re-authentication / additional approval

Exact authentication requirements belong to:

"AUTHENTICATION_ARCHITECTURE.md"

---

11. Command Object

Conceptually:

Command
├── command_id
├── workspace_id
├── actor_id
├── target_type
├── target_id
├── command_type
├── risk_level
├── payload
├── created_at
├── expires_at
├── status
└── idempotency_key

The actual API schema should be defined separately.

---

12. Command States

A command may transition through:

CREATED
   ↓
AUTHORIZED
   ↓
QUEUED
   ↓
DELIVERED
   ↓
RUNNING
   ↓
COMPLETED

Failure states include:

REJECTED
EXPIRED
CANCELLED
FAILED
TIMEOUT
UNAVAILABLE

---

13. Command State Machine

                  ┌──────────┐
                  │ CREATED  │
                  └────┬─────┘
                       ↓
                 ┌────────────┐
                 │ AUTHORIZED │
                 └─────┬──────┘
                       ↓
                   ┌───────┐
                   │ QUEUED│
                   └───┬───┘
                       ↓
                 ┌───────────┐
                 │ DELIVERED │
                 └─────┬─────┘
                       ↓
                  ┌─────────┐
                  │ RUNNING │
                  └────┬────┘
                       ↓
                 ┌───────────┐
                 │ COMPLETED │
                 └───────────┘

Any stage may transition to an appropriate failure state.

---

14. Idempotency

Remote commands must avoid accidental duplicate execution.

Example:

command_id:
cmd_123

If the client retries:

cmd_123

the server should recognize the existing operation.

This is especially important for:

Send message
Create task
Delete resource
Approve action

---

15. Command Timeout

Every remote command should have a bounded execution period unless it is explicitly designed as a long-running operation.

Example:

PWA
 ↓
Start Agent
 ↓
Command accepted
 ↓
202 Accepted
 ↓
Agent starts asynchronously

The PWA should not hold an HTTP request open while waiting for a long-running agent.

---

16. Asynchronous Operations

Long-running actions use:

Command
 +
Execution ID
 +
Real-time events

Example:

Start Agent
 ↓
Command accepted
 ↓
execution_id
 ↓
WebSocket updates
 ↓
Agent running

---

17. Real-Time State

The PWA should receive runtime state through real-time events.

Runtime
 ↓
Event Bus
 ↓
Keres API
 ↓
WebSocket
 ↓
PWA

Example:

agent.started
agent.paused
agent.resumed
agent.failed
agent.completed

---

18. State Reconciliation

Real-time connections can fail.

Therefore:

WebSocket disconnect
       ↓
Reconnect
       ↓
Fetch authoritative state
       ↓
Reconcile local UI

The PWA must never assume that missing events imply missing state.

---

19. Remote Instance Identity

Every remotely controllable Keres installation should have a unique instance identity.

Conceptually:

Instance
├── instance_id
├── installation_id
├── environment
├── version
├── capabilities
├── status
└── last_seen

Example:

instance_id:
keres_prod_01

---

20. Instance Registration

A Keres server must be registered before remote control is permitted.

Keres Instance
       ↓
Registration
       ↓
Identity
       ↓
Workspace Association
       ↓
Authorized

---

21. Instance Trust

Registration establishes trust between:

User / Organization
        ↕
Keres Instance

Trust must be revocable.

---

22. Instance Revocation

If an instance is compromised:

Workspace
 ↓
Instances
 ↓
Keres Server
 ↓
[Revoke]

After revocation:

Remote commands
      ↓
REJECTED

The local runtime may continue operating according to configured policy.

---

23. Instance Heartbeat

A Keres instance should periodically report health.

Instance
 ↓
Heartbeat
 ↓
Control Plane

Heartbeat information may include:

Instance ID
Version
Runtime status
CPU status
Memory status
Agent status
Last successful heartbeat

---

24. Offline Instance

If an instance stops responding:

Heartbeat timeout
      ↓
Instance = OFFLINE

The PWA should clearly distinguish:

OFFLINE

from:

STOPPED

and:

ERROR

---

25. Remote Command to Offline Instance

Commands should not silently disappear.

Depending on command type:

Read command
    ↓
Reject immediately

Start / stop command
    ↓
Queue only if explicitly supported

Destructive command
    ↓
Do not execute blindly after long delay

---

26. Command Expiration

Commands may contain an expiration time.

Example:

Pause agent
Created:
10:00

Expires:
10:05

If delivered at:

10:20

the command should be rejected as expired.

This prevents stale commands from executing unexpectedly.

---

27. Remote Agent Control

Authorized users may:

Start
Pause
Resume
Stop
Restart
Inspect

agents remotely.

---

28. Remote Task Control

Authorized users may:

Create
Pause
Resume
Cancel
Retry
Inspect

tasks.

---

29. Remote Scheduler Control

Users may:

Enable schedule
Disable schedule
Change schedule
Run now
Pause schedule

The scheduler remains on the server.

The PWA only controls it.

---

30. Run Now

The PWA may provide:

[Run Now]

for scheduled tasks.

Flow:

PWA
 ↓
Run Now command
 ↓
Authorization
 ↓
Scheduler
 ↓
Task execution

The command should create a normal execution record.

It should not bypass:

Permissions
Agent policies
Connector policies
Profile policies
Audit

---

31. Remote Profile Control

Remote profile actions should be carefully scoped.

Supported operations may include:

Create profile
Archive profile
Restore profile
Backup profile
Delete profile
Inspect status
Launch session
Stop session

---

32. Profile Data Boundary

The PWA must not download raw profile data unless explicitly required by a secure profile portability operation.

Especially:

Cookies
Local storage
Browser databases
Session credentials

must remain protected.

---

33. Remote Browser Session

A remote user may need to interact with a profile.

This should use a dedicated browser-session mechanism.

PWA
 ↓
Request Remote Session
 ↓
Authorization
 ↓
Profile Runtime
 ↓
Browser Session
 ↓
Remote Interaction Layer

The PWA should not directly connect to CDP or browser debugging ports exposed to the internet.

---

34. Browser Session Security

Remote browser interaction must use:

Authenticated session
Encrypted transport
Authorization
Session expiration
Isolation
Audit

---

35. Remote Session Lifecycle

REQUESTED
   ↓
AUTHORIZED
   ↓
STARTING
   ↓
ACTIVE
   ↓
IDLE
   ↓
EXPIRED
   ↓
CLOSED

---

36. Session Timeout

Remote browser sessions should have inactivity limits.

Example:

No activity
 ↓
Warning
 ↓
Timeout
 ↓
Browser session closed

This reduces exposure of active authenticated profiles.

---

37. Remote Connector Control

Authorized users may:

Connect
Disconnect
Reconnect
Test
Configure
Authenticate

connectors remotely.

---

38. Connector Authentication

When authentication requires user interaction:

PWA
 ↓
Authenticate Connector
 ↓
Secure Browser Session
 ↓
User logs in
 ↓
Connector state updated

Credentials should not pass through the PWA application state.

---

39. Human-in-the-Loop Control

Remote control is especially important for agent approval.

Agent
 ↓
Needs approval
 ↓
HITL Request
 ↓
Notification
 ↓
PWA
 ↓
Approve / Reject
 ↓
Agent resumes

---

40. Approval Expiration

Approval requests must have an explicit lifecycle.

PENDING
 ↓
APPROVED

or:

PENDING
 ↓
REJECTED

or:

PENDING
 ↓
EXPIRED

---

41. Approval Context

The user must be shown enough information to make an informed decision.

Example:

Agent:
Sales Assistant

Task:
Reply to prospect

Target:
Customer conversation

Proposed action:
Send response

Risk:
Medium

---

42. Dangerous Actions

The remote control layer must recognize actions that should require confirmation.

Examples:

Delete profile
Delete workspace
Send external message
Publish content
Modify important configuration
Rotate credentials

---

43. Confirmation UX

For high-impact actions:

┌──────────────────────────────────┐
│ Confirm action                   │
│                                  │
│ Delete "Client A" profile?       │
│                                  │
│ This cannot be automatically      │
│ undone.                          │
│                                  │
│ [Cancel]       [Delete]          │
└──────────────────────────────────┘

---

44. Remote Control Permissions

Permissions should follow:

"MULTI_USER_ARCHITECTURE.md"

Example:

Viewer
Operator
Manager
Administrator
Owner

---

45. Example Permission Matrix

Action| Viewer| Operator| Manager| Admin
View status| ✓| ✓| ✓| ✓
View activity| ✓| ✓| ✓| ✓
Pause agent| —| ✓| ✓| ✓
Start task| —| ✓| ✓| ✓
Modify schedule| —| —| ✓| ✓
Manage connectors| —| —| ✓| ✓
Delete profile| —| —| —| ✓
Manage users| —| —| —| ✓

The actual authorization model is defined elsewhere.

---

46. Device Authorization

Remote control should also consider the device.

Example:

User
 ↓
Authorized Account
 ↓
Authorized Device
 ↓
Workspace
 ↓
Resource

A stolen logged-in device should be revocable.

---

47. Device Sessions

The user may view active sessions:

Android Phone
Chrome Desktop
MacBook

and revoke them individually.

---

48. Remote Control Audit

Every meaningful remote command should produce an audit event.

Example:

User:
user_123

Action:
pause_agent

Target:
agent_456

Instance:
keres_01

Time:
2026-08-19 09:30

Result:
success

---

49. Audit Requirements

Audit events should capture:

Actor
Workspace
Instance
Action
Target
Timestamp
Result
Risk
Correlation ID

Sensitive payloads should be redacted.

---

50. Correlation IDs

A remote operation should be traceable across services.

request_id
     ↓
command_id
     ↓
execution_id
     ↓
audit_event

This makes debugging and auditing easier.

---

51. Remote Command Logging

Logs should describe execution without leaking secrets.

Good:

Agent pause command accepted

Bad:

Authorization token:
eyJhbGciOi...

---

52. Transport Security

All remote control traffic should use encrypted transport.

Production remote control should require:

HTTPS
WSS
TLS

Plain HTTP should not be accepted for internet-facing control.

---

53. Network Architecture

Internet
   │
 HTTPS / WSS
   │
   ↓
┌───────────────┐
│ API Gateway   │
└───────┬───────┘
        │
        ↓
┌───────────────┐
│ Control Plane │
└───────┬───────┘
        │
        ↓
┌───────────────┐
│ Runtime       │
└───────────────┘

Browser debugging ports must not be directly exposed.

---

54. Reverse Connection Model

For cloud or NAT-restricted machines, Keres may use an outbound control connection.

Keres Instance
      │
      │ outbound TLS
      ↓
Keres Control Plane
      ↑
      │
      │ authenticated commands
      │
      PWA

This avoids requiring users to expose their local Keres machine directly to the public internet.

---

55. Local NAT Scenario

Example:

Home PC
  │
  ├── Keres
  │
  └── Router
       │
       └── Internet

Rather than:

Internet
 ↓
Router port forwarding
 ↓
Keres

prefer:

Keres
 ↓
Outbound secure connection
 ↓
Keres Control Plane

where architecture permits.

---

56. LAN Remote Control

Within a trusted local network:

Phone
 ↓ Wi-Fi
Keres Desktop

The same API contract should be used.

The network being local must not automatically mean that every client is trusted.

Authentication remains required.

---

57. Discovery

Optional local discovery may use:

mDNS
Local discovery protocol
QR pairing
Manual instance code

Discovery only identifies an instance.

It does not grant control.

---

58. Pairing

A simple pairing experience may be:

Desktop

Connect a device

Pairing Code:
742-381

Expires in:
04:52

Phone:

Add Keres Instance

Enter pairing code
[742381]

[Connect]

After successful authentication, the device becomes authorized.

---

59. QR Pairing

A QR code may encode a short-lived pairing token.

Desktop
 ↓
Generate pairing token
 ↓
QR
 ↓
Phone scans
 ↓
Authentication
 ↓
Device paired

Never encode permanent secrets into a QR code.

---

60. Pairing Expiration

Pairing tokens should:

Expire quickly
Be single-use
Be revocable
Be scoped to an instance

---

61. Remote Command Delivery

Commands may be delivered through:

HTTPS API
WebSocket
Persistent control channel
Message queue

The implementation may vary by deployment.

---

62. Command Ordering

Commands targeting the same resource may require ordering.

Example:

Pause Agent
Resume Agent

must not be reordered into:

Resume
Pause

unless explicitly intended.

---

63. Command Concurrency

The runtime should reject invalid concurrent operations.

Example:

Delete Profile
+
Launch Profile

must not execute simultaneously.

Resource-level locks or state validation should prevent inconsistent state.

---

64. Resource Locks

Conceptually:

Profile A
 ↓
LOCKED
 ↓
Operation
 ↓
UNLOCKED

Locks must have expiration/recovery behavior.

---

65. Remote Restart

Restart commands require special treatment.

PWA
 ↓
Restart Keres
 ↓
Runtime stops
 ↓
Control connection closes
 ↓
Runtime restarts
 ↓
Control connection reconnects
 ↓
PWA receives healthy state

The UI should not interpret temporary connection loss as permanent failure.

---

66. Remote Shutdown

Shutdown should require explicit authorization.

For critical environments:

Confirm
 ↓
Re-authenticate
 ↓
Shutdown

---

67. Remote Update

Keres may eventually support remote updates.

PWA
 ↓
Update requested
 ↓
Update service
 ↓
Download package
 ↓
Verify signature
 ↓
Install
 ↓
Restart
 ↓
Health check

Remote updates belong to:

"UPDATE_ARCHITECTURE.md"

and must not be implemented as arbitrary remote shell execution.

---

68. No Arbitrary Remote Shell

The remote control API must not expose:

execute_command
run_shell
exec
powershell
bash
cmd

as general-purpose remote control endpoints.

Keres should expose narrowly defined operations instead.

Bad:

POST /exec
{
    "command": "rm -rf ..."
}

Good:

POST /profiles/{id}/archive

---

69. Capability-Based Control

Each Keres instance should advertise capabilities.

Example:

Capabilities

agents
scheduler
profiles
remote_sessions
connectors
backup
restore
diagnostics

The PWA can adapt its interface based on available capabilities.

---

70. Capability Negotiation

PWA
 ↓
Get Instance Capabilities
 ↓
Instance
 ↓
Capabilities
 ↓
PWA adapts controls

This allows older and newer Keres versions to coexist more safely.

---

71. Version Compatibility

The control plane should define compatibility rules.

PWA
 ↓
API Version
 ↓
Instance API Version
 ↓
Compatible?

Unsupported operations should be clearly reported.

---

72. Safe Failure

If a remote command cannot execute:

Command
 ↓
Failure
 ↓
No partial state
 ↓
Error recorded
 ↓
User informed

---

73. Partial Failure

Some operations may partially complete.

Example:

Restart instance
 ↓
Shutdown successful
 ↓
Startup failed

The system should report:

Restart incomplete.
The instance stopped but did not return online.

rather than:

Restart failed.

---

74. Remote Control Notifications

Important remote events should generate notifications.

Examples:

Agent stopped
Instance offline
Connector failed
Profile backup completed
Remote session started
Remote update completed

These feed into:

"NOTIFICATION_ARCHITECTURE.md"

---

75. Remote Control and Output Connectors

Remote-control events may optionally be sent to external connectors.

Remote Event
 ↓
Notification Engine
 ↓
Output Connector
 ↓
External Service

This keeps remote control independent from specific notification providers.

---

76. Remote Control and PWA

The PWA provides:

Status
Commands
Notifications
Approvals
Activity
Diagnostics

but the runtime remains authoritative.

---

77. Example: Remote Agent Pause

User
 ↓
PWA
 ↓
Pause Agent
 ↓
API
 ↓
Authorization
 ↓
Command ID
 ↓
Control Service
 ↓
Agent Runtime
 ↓
Agent paused
 ↓
Event
 ↓
WebSocket
 ↓
PWA

UI:

Agent: Sales Assistant

Status:
● Paused

Last action:
Paused remotely by you

---

78. Example: Remote Agent Failure

Agent
 ↓
Failure
 ↓
Runtime Event
 ↓
Notification Engine
 ├── PWA
 └── External Connector

PWA:

⚠ Sales Assistant failed

The browser session could not be completed.

[View Details]
[Retry]

---

79. Example: Remote Approval

Agent
 ↓
Needs approval
 ↓
HITL Service
 ↓
Notification
 ↓
Push
 ↓
User phone
 ↓
Approve
 ↓
API
 ↓
Authorization
 ↓
Agent resumes

---

80. Example: Remote Cloud Keres

Phone
 ↓
Keres PWA
 ↓
Keres Cloud API
 ↓
Cloud Keres Instance
 ↓
Agent
 ↓
Profile
 ↓
Browser

The user does not need SSH access.

---

81. Example: Desktop-to-Cloud

A user creates a profile on Windows:

Windows Keres
 ↓
Profile
 ↓
Backup
 ↓
Cloud Keres
 ↓
Restore

The remote control layer can then manage the restored profile.

Profile portability itself belongs to:

"PROFILE_PORTABILITY.md"

---

82. Remote Control and Profile Portability

Remote control must not blur the distinction between:

Control

and:

Data transfer

Profile transfer is a separate security-sensitive workflow.

Remote Control
    ≠
Profile Backup
    ≠
Profile Restore

---

83. Remote Control and CLI

The CLI should use the same control concepts.

Example:

keres agent pause sales-agent

Conceptually:

CLI
 ↓
Keres API
 ↓
Command
 ↓
Runtime

The CLI should not need privileged direct access to runtime internals when operating remotely.

---

84. Remote Control and Desktop

The desktop application may operate locally without a network hop.

Desktop UI
 ↓
Local Control Service
 ↓
Runtime

When controlling another instance:

Desktop UI
 ↓
Keres API
 ↓
Remote Instance

---

85. Remote Control and PWA Architecture

The PWA remains the primary universal remote interface.

                      PWA
                       │
                 Remote Control
                       │
        ┌──────────────┼──────────────┐
        │              │              │
      Local           LAN           Cloud
        │              │              │
      Keres          Keres          Keres
     Desktop         Server         Server

---

86. Security Invariants

The following rules are mandatory:

1. Remote control must require authentication.

2. Every command must be authorized server-side.

3. The PWA must never directly control browser processes.

4. Browser debugging ports must not be exposed publicly.

5. Remote commands must have explicit types.

6. Arbitrary remote shell execution must not be exposed.

7. High-risk operations require stronger confirmation.

8. Critical commands should support expiration.

9. Commands should be idempotent where practical.

10. Remote operations must be auditable.

11. Sensitive command payloads must be redacted from logs.

12. Remote sessions must expire.

13. Pairing tokens must be short-lived and single-use.

14. Instance trust must be revocable.

15. Offline instances must not blindly execute stale destructive commands.

16. The backend remains the source of truth.

17. Real-time connections must reconcile after reconnect.

18. Remote profile data must remain inside the profile security boundary.

19. Remote authentication credentials must not be exposed to the PWA.

20. Remote control must use encrypted transport.

21. Local-network access must still require authentication.

22. Capability negotiation must prevent unsupported commands.

23. Resource concurrency must prevent conflicting operations.

24. Remote updates must use verified update mechanisms.

25. The remote control layer must expose capabilities rather than arbitrary operating-system commands.

---

87. Final Architecture

                         USER
                           │
                 ┌─────────┴─────────┐
                 │                   │
              Keres PWA           Keres CLI
                 │                   │
                 └─────────┬─────────┘
                           │
                      Keres API
                           │
                 ┌─────────┴─────────┐
                 │                   │
          Authentication       Authorization
                 │                   │
                 └─────────┬─────────┘
                           │
                    Remote Command
                           │
                    Command Router
                           │
                  ┌────────┴────────┐
                  │                 │
             Local Instance    Cloud Instance
                  │                 │
                  └────────┬────────┘
                           │
                    Control Service
                           │
          ┌────────────────┼────────────────┐
          │                │                │
        Agents          Scheduler       Profiles
          │                │                │
          └────────────────┼────────────────┘
                           │
                    Browser Runtime
                           │
                  ┌────────┴────────┐
                  │                 │
              Chromium           Gecko

The key architectural decision is that Keres remote control behaves like a secure control plane, not like remote desktop software. Users can control agents, tasks, schedules, profiles, connectors, and runtime operations from anywhere they are authorized to do so, while the actual browser and profile execution remains isolated on the Keres instance.
---

## Implementation note (Nov 2026)

The mobile remote surface is Keres Remote (`app.keresruntime.com/mobile`).
Remote Passkeys and opaque device sessions are implemented in
`server/src/pwa/`. PWA devices are separate from the desktop/CLI device trust
registry. Operational alerts are run-scoped: a new schedule occurrence archives
the previous run's alerts into Past runs, while security alerts remain until
resolved. See ADR-066.
