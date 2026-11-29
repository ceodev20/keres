PWA_ARCHITECTURE.md

Project: Keres Browser
Scope: Progressive Web Application Architecture
Status: Planning
Version: 1.0

---

1. Purpose

"PWA_ARCHITECTURE.md" defines the architecture of the Keres web application used by users to remotely interact with, monitor, and manage Keres.

The PWA is the primary browser-based control surface for Keres users who do not need to install the full desktop application.

It provides access to:

- Agent tasks
- Task schedules
- Agent activity
- Notifications
- Human-in-the-loop requests
- Connector status
- Profile status
- Cloud-hosted Keres instances
- Workspace administration
- Execution history
- Audit information

The PWA is a control and interaction layer, not the browser runtime itself.

---

2. Core Principle

The PWA must remain independent from the browser engine.

Keres PWA
    ↓
Keres API
    ↓
Keres Server
    ↓
Agent / Task / Connector Services
    ↓
Profile Runtime
    ↓
Chromium / Gecko

The PWA must never directly control browser processes.

---

3. Product Role

Keres has multiple interfaces:

                    KERES
                      │
          ┌───────────┼───────────┐
          │           │           │
       Desktop       PWA         CLI
          │           │           │
          ↓           ↓           ↓
       Local       Remote       Technical
       Users       Users         Users

The PWA provides the simplest remote experience.

---

4. Target Users

The PWA supports:

Business Users

Need to:

- Check agent activity
- Review notifications
- Approve actions
- Pause tasks
- Resume tasks
- Create schedules

Managers

Need to:

- Monitor team activity
- Review execution history
- Manage workspaces
- Inspect connector health

Technical Users

Need to:

- Monitor cloud deployments
- Inspect runtime health
- Manage agents
- Review logs
- Control deployments

---

5. PWA Architecture

┌─────────────────────────────────────────────┐
│                 Keres PWA                   │
│                                             │
│  UI                                        │
│  ├── Dashboard                             │
│  ├── Agents                                │
│  ├── Tasks                                 │
│  ├── Schedules                             │
│  ├── Notifications                         │
│  ├── Approvals                             │
│  ├── Connectors                            │
│  ├── Profiles                              │
│  └── Settings                              │
│                                             │
│  PWA Runtime                               │
│  ├── Service Worker                        │
│  ├── Cache Manager                         │
│  ├── Push Manager                          │
│  ├── Offline Queue                         │
│  └── Sync Manager                          │
└─────────────────────┬───────────────────────┘
                      │
                 HTTPS / WebSocket
                      │
                      ↓
              ┌───────────────┐
              │ Keres API     │
              └───────┬───────┘
                      │
                      ↓
              Keres Server

---

6. PWA Responsibilities

The PWA is responsible for:

UI rendering
Authentication
Workspace navigation
Real-time updates
Notification presentation
Push notifications
Offline caching
User interaction
Human approval
Task management

The PWA is not responsible for:

Browser engine execution
Agent inference
Profile process management
Credential processing
Browser automation
Task scheduling
Connector execution

---

7. Application Shell

The PWA should use an application-shell architecture.

The shell contains:

Navigation
Header
Workspace selector
Notification center
User menu
Loading states
Error boundaries

The shell should load quickly even when backend services are temporarily unavailable.

---

8. Main Navigation

Recommended navigation:

Keres
│
├── Home
├── Agents
├── Tasks
├── Schedules
├── Activity
├── Notifications
├── Approvals
├── Connectors
├── Profiles
└── Settings

Technical deployments may additionally expose:

├── Servers
├── Runtime
├── Logs
└── Diagnostics

---

9. Dashboard

The dashboard should provide a concise operational overview.

Example:

┌─────────────────────────────────────────────┐
│ Keres                                       │
│                                             │
│ Good morning                               │
│                                             │
│ 3 Agents Running                            │
│ 12 Tasks Today                              │
│ 2 Awaiting Approval                         │
│ 1 Connector Needs Attention                 │
│                                             │
│ Recent Activity                             │
│ ─────────────────────────────────────────── │
│ ✓ Daily outreach completed                 │
│ ✓ Report generated                          │
│ ! Connector requires authentication         │
└─────────────────────────────────────────────┘

---

10. Mobile-First Design

The PWA must be designed for mobile first.

Users may interact with Keres primarily from:

Android phone
iPhone
Tablet
Desktop browser

The UI must not assume a large screen.

---

11. Responsive Architecture

Mobile
  ↓
Single-column experience

Tablet
  ↓
Adaptive two-column experience

Desktop
  ↓
Sidebar + multi-panel experience

---

12. Installability

The PWA should expose standard install metadata.

Required components include:

Web App Manifest
Service Worker
HTTPS
Icons
Application metadata

Users should be able to install Keres to their device home screen.

---

13. PWA Manifest

Conceptually:

{
    name: "Keres",
    short_name: "Keres",
    display: "standalone",
    start_url: "/",
    theme_color: "...",
    background_color: "..."
}

Exact visual values belong to the UI design system.

---

14. Service Worker

The service worker manages:

Static caching
Application shell
Offline support
Push events
Background synchronization
Cache updates

It must not contain sensitive business logic.

---

15. Service Worker Principle

The service worker should be treated as an unreliable background component.

It may be:

Started
Stopped
Suspended
Restarted
Updated

The application must not depend on continuous service-worker execution.

---

16. Cache Architecture

The PWA should use multiple cache categories.

Cache
│
├── Application Shell
├── Static Assets
├── Public Resources
├── User Workspace Data
└── Temporary Data

Sensitive data must have stricter storage rules.

---

17. Cache Strategy

Different resources require different strategies.

Static Assets

Prefer:

Cache First

API Data

Prefer:

Network First

Real-Time State

Prefer:

Network / WebSocket

Non-critical historical data

May use:

Stale While Revalidate

---

18. Sensitive Data

The PWA should minimize persistent storage of:

Credentials
Session tokens
Profile secrets
Browser cookies
Connector authentication state
Agent secrets

Authentication tokens should follow the security architecture defined by Keres.

---

19. Authentication

The PWA should support secure authentication through the Keres authentication system.

Conceptually:

User
 ↓
Login
 ↓
Identity Provider / Keres Auth
 ↓
Session
 ↓
Keres API

---

20. Session Management

The PWA should handle:

Session creation
Session renewal
Session expiration
Logout
Session revocation

If the session expires:

API
 ↓
401
 ↓
PWA
 ↓
Refresh or re-authenticate

---

21. Multi-User Workspaces

The PWA must respect:

"MULTI_USER_ARCHITECTURE.md"

Example:

User
 ↓
Organization
 ↓
Workspace
 ↓
Permissions
 ↓
Resources

Users should never receive resources belonging to another workspace.

---

22. Workspace Selector

If a user belongs to multiple workspaces:

┌──────────────────────────┐
│ Workspace                │
│                          │
│ ● Acme Agency            │
│   Client Operations      │
│   Personal               │
└──────────────────────────┘

Changing workspace should invalidate or refresh workspace-specific state.

---

23. Authorization

The PWA should hide or disable actions the user cannot perform.

However:

UI authorization is not security authorization.

The backend must independently validate every protected operation.

---

24. API Communication

The PWA communicates with the Keres backend through HTTPS.

PWA
 ↓ HTTPS
API Gateway
 ↓
Keres Server

API details belong to the relevant API architecture documents.

---

25. Real-Time Communication

The PWA should support real-time updates.

Preferred mechanism:

WebSocket

Alternative:

Server-Sent Events

Fallback:

Polling

---

26. Real-Time Architecture

Agent Runtime
      │
      ↓
Event Bus
      │
      ↓
Keres Server
      │
      ↓
WebSocket
      │
      ↓
PWA

---

27. Real-Time Events

Examples:

agent.started
agent.completed
agent.failed

task.started
task.completed
task.failed
task.paused

approval.required
approval.completed

connector.connected
connector.failed

notification.created

---

28. WebSocket Reconnection

Mobile networks are unreliable.

The PWA must automatically reconnect after:

Network loss
Phone sleep
Wi-Fi transition
Mobile data transition
Server restart

---

29. Reconnection Strategy

Use controlled exponential backoff.

Conceptually:

Connect
 ↓
Failure
 ↓
Retry
 ↓
Backoff
 ↓
Retry
 ↓
Connected

Avoid aggressive reconnect loops.

---

30. Event Synchronization

After reconnecting, the PWA should determine what happened while offline.

Disconnect
 ↓
Events occur
 ↓
Reconnect
 ↓
Request missed events/state
 ↓
Synchronize

The PWA should never assume that a WebSocket connection received every event.

---

31. State Synchronization

The backend remains authoritative.

PWA State
    ↓
Temporary representation

Server State
    ↓
Source of truth

---

32. Optimistic UI

Optimistic updates may be used for low-risk actions.

Example:

Mark notification as read

For high-impact actions such as:

Delete profile
Stop agent
Approve sensitive action

the UI should wait for server confirmation.

---

33. Offline Mode

The PWA should support limited offline functionality.

Offline users may:

View cached dashboard
Read cached activity
Read previous notifications
View task history

---

34. Offline Actions

Only safe actions should be queued offline.

Example:

Mark notification as read

Potentially unsafe actions should require connectivity.

Examples:

Start agent
Approve task
Delete profile
Send message

---

35. Offline Queue

If an action is allowed offline:

User Action
 ↓
Offline Queue
 ↓
Network Restored
 ↓
Sync
 ↓
Server Confirmation

---

36. Queue Safety

Queued operations require:

Operation ID
Timestamp
User ID
Workspace ID
Action Type
Payload
Status

Sensitive payloads should be minimized.

---

37. Duplicate Prevention

Offline synchronization must use idempotency keys where appropriate.

Operation ID:
op_123

Server:
Already processed

Result:
Return previous result

---

38. Push Notifications

Push notifications are a major part of the Keres PWA.

They allow users to receive alerts even when the Keres PWA is not currently open.

Examples:

Agent completed
Agent failed
Approval required
Connector disconnected
Authentication required
Scheduled task failed

---

39. Push Architecture

Keres Server
      ↓
Push Notification Service
      ↓
Device
      ↓
Service Worker
      ↓
Keres Notification

The exact push provider can vary by platform.

---

40. Notification Permission

The PWA should request notification permission contextually.

Do not immediately ask:

Allow notifications?

on first page load.

Instead, explain why notifications are useful.

Example:

Stay informed when your agents finish tasks,
need approval, or encounter a problem.

[Enable Notifications]

---

41. Notification Categories

Users should be able to control notification categories.

Example:

Agent completed       ON
Agent failed          ON
Approval required     ON
Connector warning     ON
Informational         OFF

---

42. Urgency

Notifications should have severity.

INFO
SUCCESS
WARNING
ACTION_REQUIRED
CRITICAL

Only important events should interrupt the user.

---

43. Notification Example

Keres

Approval required

Your agent found a conversation
that requires your decision.

[Review]

The notification should deep-link directly to the relevant screen.

---

44. Deep Linking

Push notifications should support deep links.

Example:

Notification
 ↓
/approvals/approval_123

The user should land directly on the required action.

---

45. Notification Center

The PWA should also maintain an in-app notification center.

Notifications

● Approval required
  2 minutes ago

✓ Agent completed
  15 minutes ago

⚠ Connector needs authentication
  1 hour ago

---

46. Notification Persistence

Push delivery should not be treated as the source of truth.

The notification record belongs to the Keres backend.

Backend Notification
      │
      ├── PWA
      ├── Push
      └── Other Output Connector

---

47. Push Failure

If push delivery fails:

Notification
 ↓
Stored in backend
 ↓
PWA receives it on next sync

No important event should depend exclusively on push delivery.

---

48. Human-in-the-Loop

The PWA is the primary interface for human intervention.

Agent
 ↓
Permission boundary
 ↓
Human approval required
 ↓
PWA notification
 ↓
User decision
 ↓
Agent resumes

---

49. Approval UI

Example:

┌───────────────────────────────────────────┐
│ Agent needs your approval                 │
├───────────────────────────────────────────┤
│                                           │
│ Task: Respond to prospect                 │
│                                           │
│ Proposed response:                       │
│ "Thanks for your interest..."             │
│                                           │
│ [ Approve ]       [ Reject ]              │
│                                           │
└───────────────────────────────────────────┘

---

50. Approval Security

Approval actions must be authenticated and authorized server-side.

The PWA must not be able to fabricate:

approved = true

without backend validation.

---

51. Agent Activity

The PWA should provide human-readable activity.

Example:

09:00 Agent started
09:01 Opened task
09:02 Checked inbox
09:03 Found 2 replies
09:04 Approval required

---

52. Activity Detail

Technical users may access additional detail:

Task ID
Agent ID
Execution ID
Duration
Connector
Profile
Result
Error

Sensitive information should remain redacted.

---

53. Task Management

The PWA should allow authorized users to:

Create task
View task
Pause task
Resume task
Cancel task
Retry task
View result

---

54. Scheduler UI

The PWA provides the visual interface for:

One-time tasks
Recurring tasks
Time schedules
Timezone configuration
Task activation
Task pausing

---

55. Schedule Example

Task:
Check customer messages

Profile:
Customer Support

Schedule:
Every day

Time:
09:00

Timezone:
Africa/Lagos

Status:
Enabled

---

56. Agent Management

Users should be able to view:

Running
Idle
Paused
Waiting
Failed
Disabled

---

57. Agent Controls

Depending on permissions:

Start
Pause
Resume
Stop
Configure
View history

---

58. Profile Management

The PWA should expose profile status without exposing sensitive profile internals.

Example:

Client Support

● Ready

Engine:
Chromium

Last used:
Today

[Open]
[Backup]

---

59. Remote Profile Interaction

The PWA should not become a full replacement for the desktop browser UI.

For actions requiring direct browser interaction:

PWA
 ↓
Request browser session
 ↓
Remote browser capability

This should be explicitly enabled.

---

60. Connector Management

Users can view:

Connector
Status
Profile
Last execution
Last error
Authentication state

Example:

Operations Connector

● Connected

Last execution:
10 minutes ago

[ Test ]
[ Open Profile ]

---

61. PWA and Browser Connectors

The PWA should allow users to repair a connector.

Example:

Connector:
Operations

Status:
Authentication Required

[Authenticate]

This may launch a secure browser session for the user.

---

62. PWA and Cloud Keres

The PWA can manage cloud-hosted Keres instances.

PWA
 ↓
Cloud API
 ↓
Keres Server
 ↓
Workers
 ↓
Profiles / Agents

---

63. Server Selection

Technical users may have multiple deployments.

Servers

● Production
  Healthy

● Development
  Healthy

● Client A
  Warning

Business users may never see this layer.

---

64. Deployment Abstraction

The PWA should not care whether Keres is running:

Local server
Cloud VM
Dedicated server
Container
Managed Keres Cloud

It interacts with the API contract.

---

65. CLI Compatibility

The same backend managed through the PWA may also be managed through:

Keres CLI

Example:

PWA ──────┐
          ├── Keres API
CLI ──────┘

---

66. Desktop Compatibility

The desktop application can also use compatible APIs.

Desktop
   │
   ├── Local Runtime
   │
   └── Keres API

PWA
   │
   └── Keres API

---

67. PWA Security Boundary

Browser
 ↓
PWA
 ↓
HTTPS
 ↓
Authentication
 ↓
Authorization
 ↓
API
 ↓
Keres Services

The browser should never directly connect to:

Browser profile directories
Agent process
Database
Runtime sockets
CLI process

---

68. CSRF Protection

If cookie-based authentication is used, the API must implement appropriate CSRF protection.

The exact authentication strategy belongs to:

"AUTHENTICATION_ARCHITECTURE.md"

---

69. XSS Protection

The PWA must treat agent-generated content as untrusted.

Agent output may contain:

HTML
JavaScript
Markdown
Links
User-generated content
Web content

It must be safely rendered.

---

70. Agent Content Security

Never blindly inject agent output using raw HTML APIs.

The UI should sanitize or safely render content.

---

71. External Links

Links generated by agents should be handled carefully.

Potentially dangerous schemes such as:

javascript:
data:

must not be allowed as normal navigation targets.

---

72. Click Safety

For potentially destructive actions, the UI should require explicit user confirmation.

Examples:

Delete profile
Remove connector
Stop all agents
Delete workspace

---

73. API Error Handling

API errors should be converted into useful user messages.

Bad:

500 Internal Server Error

Better:

Keres couldn't start the agent.

The runtime is currently unavailable.

[Try Again]

---

74. Error Categories

The PWA should distinguish:

NETWORK_ERROR
AUTHENTICATION_ERROR
AUTHORIZATION_ERROR
VALIDATION_ERROR
RESOURCE_NOT_FOUND
CONFLICT
SERVER_ERROR
OFFLINE

---

75. Loading States

Every asynchronous screen should have explicit states:

Loading
Ready
Empty
Error
Offline
Refreshing

---

76. Empty States

Example:

No agents yet

Create your first agent to automate
your recurring browser tasks.

[Create Agent]

---

77. Accessibility

The PWA should support:

Keyboard navigation
Screen readers
Accessible labels
Focus management
Reduced motion
Sufficient contrast
Touch-friendly controls

---

78. Mobile Interaction

Controls should be designed for touch.

Avoid extremely small:

buttons
icons
checkboxes
navigation targets

---

79. PWA Performance

The PWA should prioritize:

Fast startup
Small initial payload
Lazy loading
Code splitting
Efficient API requests
Efficient caching
Minimal background work

---

80. Application Updates

The service worker may detect a new application version.

The user should receive a controlled update notification.

Example:

A new version of Keres is available.

[Update]

---

81. Update Safety

The PWA should avoid leaving the application in a partially updated state.

Use versioned assets and atomic cache replacement.

---

82. Backend Compatibility

The PWA should verify API compatibility.

Conceptually:

PWA v2
 ↓
API capability negotiation
 ↓
Supported

If incompatible:

This Keres server requires a newer application version.

---

83. Browser Compatibility

The PWA should target modern browsers supporting:

Service Workers
Web Push
WebSockets
IndexedDB
Web App Manifest
HTTPS

Fallback behavior should exist where practical.

---

84. Local Storage

Use browser storage only for appropriate client-side state.

Potential storage:

UI preferences
Cache metadata
Offline queue
Temporary state

Avoid storing unnecessary secrets.

---

85. IndexedDB

IndexedDB may be used for:

Offline cached data
Task history
Notification cache
Offline operations

The data should be scoped by:

User
Workspace
Server

---

86. Storage Isolation

If a user switches workspace:

Workspace A
 ↓
Switch
 ↓
Workspace B

the PWA must not accidentally display cached data from Workspace A.

---

87. Server Switching

For technical users connecting to multiple Keres servers:

Server A
 ↓
Workspace State A

Server B
 ↓
Workspace State B

Caches must remain isolated.

---

88. Offline Security

Sensitive cached data should have a defined expiration policy.

Example:

Cached activity
 ↓
Expiration
 ↓
Remove

---

89. Background Synchronization

Where browser support allows it, background synchronization may be used for:

Safe queued actions
Notification state
Non-critical synchronization

It must not be relied upon for critical execution.

---

90. Push vs Polling

Preferred:

Real-time:
WebSocket

User alerts:
Push

Fallback:
Polling

These mechanisms solve different problems.

---

91. Notification Delivery Model

Event
 ↓
Backend Notification
 ↓
┌───────────────┬───────────────┐
│               │               │
PWA Feed       Push          Connector
│               │               │
User            Device        Web App

This fits the broader Keres Output Architecture.

---

92. Notification Deduplication

The PWA should deduplicate repeated events.

Each notification should have a stable ID.

notification_id

If the same notification arrives through:

WebSocket
Push
Polling

it should appear only once.

---

93. Notification Read State

Read state should be stored server-side.

PWA
 ↓
mark_read
 ↓
Keres API
 ↓
Notification state

This allows the same read state to appear across devices.

---

94. Multi-Device Support

A user may have:

Phone
Tablet
Desktop

All devices should synchronize notification state.

---

95. Device Registration

Push-capable devices should have a registered device record.

Conceptually:

Device
├── device_id
├── user_id
├── push_capability
├── created_at
└── last_seen

---

96. Device Revocation

Users should be able to remove a device.

Settings
 ↓
Devices
 ↓
Android Phone
 ↓
[Remove]

Push delivery should stop after revocation.

---

97. Notification Preferences

Preferences may exist at:

User level
Workspace level
Notification category level

The backend remains authoritative.

---

98. Critical Alerts

Some events may require immediate attention.

Examples:

Agent stopped unexpectedly
Connector authentication expired
Approval required
Cloud runtime failure

Criticality must be determined by backend policy rather than arbitrary client behavior.

---

99. PWA Telemetry

The PWA may collect operational metrics such as:

Load time
API latency
WebSocket connection state
Crash/error information
PWA version

Telemetry must respect Keres privacy requirements.

---

100. No Agent Secrets in Telemetry

Never send:

Agent prompts containing secrets
Browser cookies
Passwords
API keys
Session tokens
Private connector data

to telemetry systems.

---

101. PWA Logging

Client logs should be minimal.

Example:

INFO websocket connected
INFO workspace loaded
WARN websocket reconnecting
ERROR API request failed

Do not log secrets.

---

102. PWA Diagnostics

Technical users may access:

Connection status
PWA version
API version
WebSocket status
Service worker status
Cache status

---

103. Debug Mode

A developer/debug mode may expose additional diagnostics.

It must:

Require explicit activation
Clearly indicate enabled state
Avoid exposing credentials
Avoid permanent sensitive logging

---

104. PWA Architecture with Agent Runtime

                 KERES PWA
                     │
        ┌────────────┼────────────┐
        │            │            │
      Tasks       Agents      Notifications
        │            │            │
        └────────────┼────────────┘
                     │
                 Keres API
                     │
                 Event Bus
                     │
          ┌──────────┼──────────┐
          │          │          │
       Agent      Scheduler  Connector
       Runtime               Runtime
          │          │          │
          └──────────┼──────────┘
                     │
                Profile Runtime
                     │
              Chromium / Gecko

---

105. PWA and Human-in-the-Loop

This is one of the most important roles of the PWA.

Agent
 ↓
Task encounters decision
 ↓
HITL request
 ↓
Backend
 ↓
Push notification
 ↓
PWA
 ↓
Human decision
 ↓
Backend
 ↓
Agent resumes

---

106. HITL Timeout

Approval requests should have expiration.

Example:

Approval created
 ↓
Expires after configured period
 ↓
No response
 ↓
Agent pauses or follows fallback policy

---

107. Approval Security

High-impact approvals may require:

Recent authentication
Confirmation
Second factor

depending on policy.

---

108. PWA as Notification Receiver

Keres itself becomes a notification endpoint.

This means users do not necessarily need:

Slack
Telegram
Email

just to receive agent alerts.

They can simply install Keres PWA.

---

109. PWA as Dedicated Receiver

The architecture therefore supports:

Agent
 ↓
Keres Notification Engine
 ↓
Keres PWA
 ↓
User

while still allowing:

Agent
 ↓
Output Connector
 ↓
External Service
 ↓
User

---

110. PWA and Browser Connector

The two systems complement each other.

Keres PWA
    │
    │ controls
    ↓
Browser Connector
    │
    ↓
Dedicated Profile
    │
    ↓
Web Application

The PWA is the management surface.

The Browser Connector is the integration mechanism.

---

111. Cloud Architecture

For cloud deployments:

                 User Device
                     │
                     ↓
                  Keres PWA
                     │
                   HTTPS
                     │
                     ↓
               Load Balancer
                     │
                     ↓
                Keres API
                     │
          ┌──────────┼──────────┐
          │          │          │
       Agents     Scheduler   Events
          │          │          │
          └──────────┼──────────┘
                     │
                  Workers
                     │
              Profile Runtime

---

112. Local Architecture

For desktop/local Keres:

Browser
 ↓
Keres PWA
 ↓
Local Keres Server
 ↓
Local Runtime

The same PWA architecture can therefore work with local and cloud Keres deployments.

---

113. Local Network Access

If Keres exposes a local PWA:

PC
 ↓
Local Keres Server
 ↓
LAN
 ↓
Phone / Tablet

the user may access the Keres dashboard from another device on the local network.

Authentication and network security remain mandatory.

---

114. PWA and Keres CLI

CLI users may run Keres without the PWA.

CLI
 ↓
Keres Server

The PWA remains an optional management interface.

---

115. PWA Feature Tiers

Basic User

Dashboard
Tasks
Agents
Notifications
Approvals

Advanced User

Profiles
Connectors
Schedules
Activity

Technical User

Servers
Runtime
Logs
Diagnostics
Deployment

---

116. Feature Visibility

The PWA should use progressive disclosure.

A normal business user should not immediately see:

CDP
BiDi
engine binaries
runtime processes
container configuration

Technical controls can be exposed only when needed.

---

117. Choices Over Configuration

The PWA follows the Keres product principle:

«Choices over configurations.»

Instead of:

Configure scheduler
Configure worker
Configure notification transport
Configure browser runtime
Configure WebSocket

the user sees:

What should Keres do?
When should it run?
Which profile should it use?
Where should I receive the result?

---

118. Example End-to-End Experience

A business owner creates:

Task:
Check customer replies

Profile:
Support

Schedule:
Every day at 9:00 AM

Output:
Keres Notifications

The PWA displays:

✓ Automation enabled

At 9:00:

Scheduler
 ↓
Agent
 ↓
Profile
 ↓
Browser
 ↓
Task
 ↓
Result
 ↓
Notification Engine
 ↓
Push
 ↓
PWA

The phone displays:

Keres

Customer check completed.

12 conversations checked.
2 require your attention.

[Review]

---

119. PWA Architecture Invariants

The following rules are mandatory:

1. The PWA is a control plane, not the browser runtime.

2. The backend is the authoritative source of application state.

3. The PWA must never directly access browser profile storage.

4. The PWA must never receive raw browser credentials.

5. All protected operations require server-side authorization.

6. Push notifications are delivery mechanisms, not the source of truth.

7. WebSocket events are not guaranteed delivery mechanisms.

8. Reconnection must always reconcile state with the backend.

9. Offline functionality must be intentionally limited.

10. High-impact operations should not execute silently while offline.

11. Workspace data must remain isolated.

12. Multi-device notification state must synchronize through the backend.

13. Service-worker execution must never be assumed to be continuous.

14. Agent-generated content must be treated as untrusted.

15. Client-side security controls must never replace backend authorization.

16. PWA updates must be atomic and recoverable.

17. Browser Connector credentials remain inside the profile security boundary.

18. Human-in-the-loop actions must be authenticated and authorized.

19. PWA architecture must work with both local and cloud Keres deployments.

20. Desktop, PWA, and CLI interfaces should converge on common backend contracts.

21. The PWA should remain useful without exposing technical browser internals.

22. Notification delivery should support both Keres-native notifications and external connectors.

23. The PWA must prioritize mobile reliability because mobile devices may be the primary notification receiver.

24. Network failures must degrade gracefully rather than corrupt task state.

25. The PWA must never become responsible for executing scheduled agents.

---

120. Final Architecture

                         KERES
                           │
              ┌────────────┼────────────┐
              │            │            │
           Desktop        PWA          CLI
              │            │            │
              └────────────┼────────────┘
                           │
                       Keres API
                           │
                     Authentication
                           │
                     Authorization
                           │
                     Event / API Layer
                           │
          ┌────────────────┼────────────────┐
          │                │                │
       Agent Runtime    Scheduler       Connectors
          │                │                │
          └────────────────┼────────────────┘
                           │
                    Profile Runtime
                           │
                 ┌─────────┴─────────┐
                 │                   │
              Chromium             Gecko
                 │                   │
                 └─────────┬─────────┘
                           │
                      Web Services

The PWA therefore becomes Keres's universal remote control and notification surface: simple enough for a non-technical business owner, but capable of exposing deeper operational controls to technical users when needed.
---

## Implementation note (Nov 2026)

The first shipped PWA is **Keres Remote** at `app.keresruntime.com/mobile`.
It uses email magic-link identity plus a user-set Remote Passkey, an opaque
HttpOnly session cookie, run-scoped schedule alerts, Web Push, native noVNC,
and a full Cloud Files manager. The developer portal and `/desktop` download
page share the same app Worker. See ADR-066, ADR-067, ADR-068, and
`api/PWA_API.md`.

---

## Cloud Browser Session Surface

The PWA cloud-browser session is a single-screen surface:

- One persistent bottom bar contains connection status, the keyboard toggle,
  key controls, sticky modifiers, clipboard actions, browser macros,
  fullscreen, and close. There is no Scroll/Pointer mode switch.
- The bar is excluded from the remote viewport. The remote browser fills the
  remaining frame without hiding its tab strip, address bar, or menu.
- `window.visualViewport` drives `--keyboard-inset`. The session frame reserves
  that inset, so the remote framebuffer scales above the soft keyboard instead
  of being covered by it. The bar docks directly above the keyboard.
- One-finger swipes on the stage are translated into fixed RFB wheel masks
  (with momentum) at the touched remote coordinates. Taps are sent as direct
  RFB pointer down/up events, so noVNC's mouse-capture overlay cannot block the
  PWA controls. Scrollbar dragging remains native RFB pointer input.
- `Ctrl`, `Shift`, and `Alt` are sticky. They release after the next key, after
  a short idle period, on toggle-off, or on disconnect.
- Keyboard text uses a hidden textarea with a stable 16px font. Text is queued,
  written with `clipboardPasteFrom`, and pasted with `Ctrl+V`; Backspace and
  Enter flush the queue first. This path works with Chromium, Firefox, and
  Camoufox without native X11 text injection.
- The keyboard opens automatically only for editable fields. The runner exposes
  read-only focus telemetry over the authenticated `/control` WebSocket; the
  PWA caches visible editable rectangles and hit-tests the tap before opening
  the keyboard. This keeps non-editable taps from opening the keyboard and lets
  iOS focus synchronously inside the touch gesture.
- Focus telemetry contains only booleans, element geometry, viewport, and frame
  offsets. It never returns field values, page text, URLs, cookies, or tokens.
- Paste reads the phone clipboard, sends it through `clipboardPasteFrom`, and
  then presses `Ctrl+V`. Copy sends `Ctrl+C` and writes the resulting remote
  clipboard event back to the phone. A manual clipboard sheet is the fallback
  when browser clipboard permission is denied.
- Interactive machines use TigerVNC so the extended clipboard carries UTF-8.
  Clipboard contents are never logged and are cleared when the session ends.
- A lost connection shows a blocking reconnect overlay. Controls are disabled
  while reconnecting; the PWA retries the same VNC session with backoff, waits
  for `online` when the device reports offline, and enables controls again only
  after the RFB connection is ready. Close remains available.
### Mobile selection and scroll refinement (Nov 2026)

- Long-press starts a remote selection; the PWA renders draggable start/end
  handles and a Copy / Select all menu. Taps and swipes never start selection.
- The cloud toolbar now contains only Keyboard, Back, Forward, Reload, Select
  All, Copy, Paste, More, and Close. Advanced keys live behind More; the Help
  button was removed.
- Tapping a non-editable area closes the keyboard. Automatic keyboard sessions
  also close after remote focus leaves an editable field.
- Visible 26px scroll rails use focus telemetry for vertical and horizontal
  scroll positions.
- Reconnect refreshes the remote-login session after repeated failures or an
  outage longer than the login TTL.
- Offline reloads use the cached session and last read-only API responses; the
  dashboard stays accessible with an offline banner instead of redirecting to
  Sign in.
### Native mobile keyboard and selection pass (Nov 2026)

- The session screen is fixed at `100dvh` and the remote canvas keeps its size
  when the phone keyboard appears. The viewport uses
  `interactive-widget=overlays-content`, the keyboard overlays the bottom, and
  the focused field is scrolled above the toolbar instead of the page being
  rescaled.
- Tapping the URL/browser field opens the keyboard and focuses the address bar.
  Bare public domains typed there are rewritten to HTTPS before Enter; local
  development hosts remain HTTP.
- Scrolling releases the remote button and clears a stale page selection. The
  Android long-press context menu is suppressed on the remote canvas.
- `All` and `Select all` use page-level control commands. `Copy` uses the same
  focus/selection path. Toolbar keys route through the authenticated control
  WebSocket with VNC fallback.
- Mobile E2E covers Chromium, Firefox, and Camoufox for connection, keyboard,
  URL navigation, select-all copy, long-press selection, scroll-clear,
  context-menu prevention, More/Tab/Enter/back/forward/reload, and bare-domain
  navigation. Screenshots are saved under `artifacts/e2e/`.