BROWSER_CONNECTOR_ARCHITECTURE.md

Project: Keres Browser
Scope: Browser-Based Connector Architecture
Status: Planning
Version: 1.0

---

1. Purpose

"BROWSER_CONNECTOR_ARCHITECTURE.md" defines how Keres uses a browser profile as an output or integration connector.

A Browser Connector allows an agent to interact with a web application through a dedicated Keres browser profile when a direct API, webhook, or native connector is unavailable or undesirable.

The core idea is:

Keres Agent
    ↓
Output
    ↓
Browser Connector
    ↓
Dedicated Keres Profile
    ↓
Web Application
    ↓
Receiver

Examples include using a dedicated profile to access:

- Web-based messaging systems
- Business dashboards
- Webmail
- Internal company applications
- Collaboration platforms
- Notification inboxes
- SaaS applications
- Customer-support systems

The Browser Connector is an integration mechanism, not a replacement for the normal Keres notification system.

---

2. Core Principle

A Browser Connector should make a web application behave like an integration endpoint.

Instead of requiring:

API
Webhook
SDK

Keres can optionally use:

Browser Session

as the integration layer.

---

3. Position in Keres

The Browser Connector belongs underneath the Connector Architecture.

Agent
  ↓
Output
  ↓
Notification / Connector Router
  ↓
Browser Connector
  ↓
Profile Runtime
  ↓
Browser Engine
  ↓
Web Application

It should not be embedded directly into the Agent Runtime.

---

4. Why Browser Connectors Exist

Many services provide a web interface but have:

- No suitable API
- Restricted APIs
- Expensive APIs
- Limited automation capabilities
- APIs that do not expose the desired functionality

A browser connector provides an alternative integration mechanism.

---

5. Browser Connector vs Browser Automation

These concepts must remain separate.

Browser Automation

The agent operates a website to accomplish a user task.

Agent
 ↓
Browser
 ↓
Website

Browser Connector

The browser itself is being used as an integration channel.

Keres
 ↓
Connector
 ↓
Browser Profile
 ↓
Website

The same underlying Profile Runtime can support both.

---

6. Browser Connector vs Notification Connector

A normal notification connector may use:

Slack API
Email API
Webhook
Push Service

A Browser Connector uses:

Browser Profile
 ↓
Website UI

The router should treat both as delivery mechanisms.

---

7. Architecture

                         KERES
                           │
                         Agent
                           │
                         Output
                           │
                 ┌─────────┴─────────┐
                 │ Connector Router  │
                 └─────────┬─────────┘
                           │
                 ┌─────────┴─────────┐
                 │ Browser Connector  │
                 └─────────┬─────────┘
                           │
                    Profile Runtime
                           │
                  ┌────────┴────────┐
                  │                 │
              Chromium           Gecko
                  │                 │
                  └────────┬────────┘
                           │
                    Web Application

---

8. Dedicated Profile

Browser Connectors should use dedicated profiles.

Example:

Profiles

Client A
Client B
Personal
Operations Notification
Support Inbox

A connector should not silently reuse an unrelated personal or customer profile.

---

9. Why Dedicated Profiles Matter

A dedicated profile provides:

- Session isolation
- Credential isolation
- Cookie isolation
- Storage isolation
- Clear ownership
- Independent authentication
- Easier backup and restoration
- Easier troubleshooting

---

10. Connector Profile Metadata

Conceptually:

BrowserConnectorProfile
├── profile_id
├── connector_id
├── owner_id
├── workspace_id
├── target_application
├── engine
├── authentication_state
├── status
└── created_at

---

11. Profile Ownership

A Browser Connector profile may belong to:

User
Workspace
Organization
System

The ownership model must follow "MULTI_USER_ARCHITECTURE.md".

---

12. Profile Isolation

Browser Connector profiles must remain isolated from normal browsing profiles.

User Profiles
│
├── Personal
├── Work
├── Client A
│
└── Connector Profiles
    ├── Operations
    ├── Support
    └── Notifications

---

13. Authentication

The first connection normally requires the user to authenticate manually.

Example:

Create Connector
      ↓
Launch Profile
      ↓
Open Website
      ↓
User Logs In
      ↓
Authentication Verified
      ↓
Save Session
      ↓
Connector Ready

Keres should not require the user to provide a password to the connector when normal browser authentication is sufficient.

---

14. Authentication Boundary

Keres should not attempt to bypass authentication mechanisms.

If the website requires:

Password
MFA
Passkey
CAPTCHA
Security Challenge

the connector should allow the user to complete legitimate authentication.

---

15. Session Persistence

After authentication, the profile can preserve the normal browser session state.

This may include:

Cookies
Local Storage
Session Storage
IndexedDB
Browser Preferences

subject to the profile storage architecture.

---

16. Session Expiration

Web sessions may expire.

Example:

Connector
 ↓
Authentication expired
 ↓
Browser Connector detects failure
 ↓
Connector status:
AUTH_REQUIRED
 ↓
User notification

Example notification:

⚠ Operations connector needs authentication.

[Open Profile]

---

17. Connector States

A Browser Connector should expose states such as:

CREATED
AUTHENTICATING
READY
RUNNING
PAUSED
AUTH_REQUIRED
FAILED
DISABLED

---

18. Connector Health

Keres should periodically determine whether a connector remains usable.

Health checks may verify:

Profile can start
Browser engine starts
Website is reachable
Session remains authenticated
Expected application state exists

---

19. Health Checks

Health checks should be lightweight.

Keres should not continuously navigate a website unnecessarily.

Prefer:

Known page
 ↓
Simple state check

rather than repeatedly performing full workflows.

---

20. Browser Connector Lifecycle

Create
  ↓
Configure
  ↓
Authenticate
  ↓
Verify
  ↓
Ready
  ↓
Execute
  ↓
Complete
  ↓
Idle

---

21. Connector Execution

When an output is sent:

Notification Router
      ↓
Browser Connector
      ↓
Acquire Profile
      ↓
Start Browser
      ↓
Navigate
      ↓
Perform Connector Workflow
      ↓
Verify Result
      ↓
Release Profile

---

22. Profile Locking

A connector profile should not be used concurrently by incompatible jobs.

Example:

Operations Profile
      │
      ├── Task A
      │
      └── Task B

Keres should serialize access when necessary.

---

23. Connector Session Lock

Conceptually:

PROFILE_AVAILABLE
       ↓
ACQUIRE
       ↓
LOCKED
       ↓
EXECUTE
       ↓
RELEASE
       ↓
PROFILE_AVAILABLE

---

24. Concurrent Execution

If a connector supports safe parallel sessions, Keres may allow multiple isolated profiles.

It should not create concurrency by sharing one browser session.

Prefer:

Profile A → Task A
Profile B → Task B

over:

One Profile → Task A + Task B

---

25. Browser Connector Workflow

A connector workflow should define:

open application
locate destination
compose content
submit
verify

Example:

Open Operations Inbox
 ↓
Open notification channel
 ↓
Create message
 ↓
Enter notification
 ↓
Send
 ↓
Verify message appeared

---

26. Verification

A Browser Connector should verify important actions.

Bad:

click Send
→ assume success

Better:

click Send
 ↓
wait for expected state
 ↓
verify message appears
 ↓
report success

---

27. Result Model

A connector execution should return structured information.

{
    status,
    connector_id,
    profile_id,
    timestamp,
    destination,
    result,
    error
}

---

28. Success

Example:

{
    "status": "success",
    "destination": "Operations Inbox"
}

---

29. Failure

Example:

{
    "status": "failed",
    "reason": "authentication_required"
}

The Notification Engine can then notify the user.

---

30. Browser Connector Errors

Errors should be classified.

AUTH_REQUIRED
PROFILE_UNAVAILABLE
BROWSER_START_FAILED
NETWORK_ERROR
TARGET_UNAVAILABLE
WORKFLOW_FAILED
VERIFICATION_FAILED
TIMEOUT
PERMISSION_DENIED

---

31. Authentication Error

Browser Connector
 ↓
Authentication failure
 ↓
AUTH_REQUIRED
 ↓
Notification Engine

---

32. Website Availability Error

If the website cannot be reached:

Network
 ↓
Failure
 ↓
Retry policy
 ↓
If persistent:
Connector FAILED

---

33. Workflow Failure

A workflow may fail because the expected UI state changed.

Example:

Expected:
"Send"

Actual:
"Submit"

Keres should report:

Connector workflow requires attention.

It should not blindly continue.

---

34. Website Changes

Browser Connectors are inherently more fragile than API connectors because websites can change.

Therefore Keres should support:

Connector version
Workflow version
Compatibility status
Last successful execution

---

35. Connector Compatibility

Conceptually:

Connector
├── target_application
├── supported_version
├── workflow_version
└── compatibility_status

---

36. Workflow Versioning

A workflow should be versioned.

Operations Connector
    v1
    v2
    v3

The currently active version should be explicit.

---

37. Connector Templates

Keres may eventually provide templates.

Example:

Create Browser Connector

Choose:
[ Webmail ]
[ Support Inbox ]
[ Internal Dashboard ]
[ Custom Web App ]

Templates should only automate supported workflows.

---

38. Custom Browser Connector

Advanced users may define custom connectors.

Example:

Target:
https://internal.example.com

Workflow:
Open dashboard
→ navigate to notifications
→ create message
→ verify

---

39. Choices Over Configuration

The Keres UX should avoid exposing unnecessary technical configuration.

Instead of:

CSS selector
XPath
CDP endpoint
Browser executable
Cookie store

the normal user sees:

Application
Profile
Purpose

Advanced configuration can remain available for technical users.

---

40. Connector Creation UX

Example:

┌─────────────────────────────────────────┐
│ Create Browser Connector                │
├─────────────────────────────────────────┤
│                                         │
│ Name                                    │
│ [ Operations Notifications           ]  │
│                                         │
│ Website                                 │
│ [ https://example.com                 ]  │
│                                         │
│ Profile                                 │
│ [ Create dedicated profile            ]  │
│                                         │
│ [ Continue ]                            │
└─────────────────────────────────────────┘

---

41. Authentication UX

After creation:

┌─────────────────────────────────────────┐
│ Connect Operations                      │
├─────────────────────────────────────────┤
│                                         │
│ A browser window will open.             │
│                                         │
│ Sign in normally.                       │
│                                         │
│ Keres will detect when you're ready.    │
│                                         │
│ [ Open Login ]                          │
└─────────────────────────────────────────┘

---

42. Connector Ready State

Operations Notifications

● Connected

Profile:
Operations

Last checked:
2 minutes ago

[Open Profile]
[Test Connector]
[Disable]

---

43. Manual Testing

Users should be able to test a connector.

[Test Connector]

The test should use a safe operation where possible.

---

44. Safe Test Mode

For message-sending connectors, the test should not accidentally send a real message.

Possible test:

Open destination
Verify authenticated state
Verify expected UI
Do not submit

---

45. Browser Connector Permissions

A connector should have explicit capabilities.

Example:

Can:
✓ Open website
✓ Read page
✓ Send notifications

Cannot:
✕ Access unrelated profiles
✕ Read unrelated application data
✕ Export credentials

---

46. Capability Model

Conceptually:

BrowserConnector
├── navigate
├── read
├── interact
├── submit
└── upload

Capabilities should be granted explicitly where appropriate.

---

47. Connector and Agent Permissions

An agent may use a connector only when both are authorized.

Agent Permission
        +
Connector Permission
        ↓
      Allowed

---

48. Connector Credentials

Credentials belong to the profile/session security boundary.

The Agent should receive:

"connector available"

rather than:

cookies
passwords
session tokens

---

49. Secret Isolation

Browser session state should never be included in:

Agent prompt
Agent memory
Notification content
Logs
Task output

---

50. Browser Connector and MCP

The Browser Connector can internally use Keres browser automation capabilities.

For example:

Connector
 ↓
Browser Automation Layer
 ↓
Playwright / CDP / BiDi
 ↓
Profile Runtime

The exact protocol depends on the engine and runtime.

---

51. MCP Boundary

MCP should not become the storage layer for connector credentials.

MCP provides tools/capabilities.

Keres owns:

Profile
Authentication
Authorization
Connector State

---

52. Connector and Playwright

Where supported:

Browser Connector
 ↓
Playwright
 ↓
Browser Runtime

Playwright is an automation interface, not the connector itself.

---

53. Connector and CDP

For Chromium-based profiles, CDP may provide browser-level control.

The connector layer should remain protocol-independent.

Browser Connector
 ↓
Automation Abstraction
 ↓
CDP / Playwright / BiDi

---

54. Connector and BiDi

For Gecko and compatible browser runtimes:

Browser Connector
 ↓
Automation Abstraction
 ↓
WebDriver BiDi
 ↓
Gecko Runtime

---

55. Engine Independence

A Browser Connector should not assume Chromium.

The same connector architecture should support:

Chromium Profile
Gecko Profile

where the workflow is compatible.

---

56. Engine Selection

A connector can specify:

engine:
    chromium
    gecko
    automatic

"automatic" allows Keres to select the compatible engine.

---

57. Browser Connector and Keres Fingerprinting

Browser Connectors should use the normal profile runtime.

They should not create an independent fingerprinting system.

Browser Connector
 ↓
Profile Runtime
 ↓
Engine Configuration

This keeps browser identity consistent.

---

58. Profile Consistency

A connector profile should preserve its intended browser environment across executions.

Changes to:

engine
profile state
browser configuration

should be controlled and auditable.

---

59. Connector Backup

Browser Connector profiles should be compatible with Keres profile portability.

Windows Keres
 ↓
Backup Profile
 ↓
Encrypted Profile Package
 ↓
Cloud Keres CLI
 ↓
Restore

---

60. Connector Portability

A restored connector must preserve:

profile identity
connector metadata
workflow configuration

but may require re-authentication if the session is no longer valid.

---

61. Cross-Platform Restore

A profile created on Windows may be restored on Linux where technically compatible.

Keres must account for:

OS-specific paths
browser binaries
native dependencies
credential stores

---

62. Session Portability

Session data may not always be portable.

Therefore:

Profile Backup
    ↓
Session restored
    ↓
Validate authentication
    ↓
If invalid:
AUTH_REQUIRED

---

63. Connector Health After Restore

After restoration:

Restore
 ↓
Start profile
 ↓
Open target
 ↓
Verify authentication
 ↓
Run safe health check
 ↓
READY

---

64. Browser Connector Audit

Audit events should include:

connector.created
connector.authenticated
connector.started
connector.execution_started
connector.execution_completed
connector.execution_failed
connector.disabled
connector.authentication_required

---

65. Audit Example

Connector:
operations_notifications

Event:
execution_completed

Profile:
profile_123

Task:
task_456

Time:
2026-08-15T09:00:04Z

Result:
success

---

66. Privacy

Browser Connectors may access sensitive web applications.

Therefore Keres should minimize collection.

Do not automatically store:

Full page contents
Private messages
Passwords
Authentication tokens
Unrelated browsing history

unless explicitly required by the connector workflow.

---

67. Data Minimization

A connector should collect only what is necessary to complete its operation.

Example:

Need:
Message sent successfully

Do not store:
Entire conversation history

---

68. Browser Isolation

Connector profiles should use isolated storage.

Connector A
    ≠
Connector B
    ≠
Personal Profile

---

69. Crash Recovery

If Keres crashes during connector execution:

Execution
 ↓
Crash
 ↓
Profile state UNKNOWN

Keres should not immediately repeat an action that may have succeeded.

Instead:

Recover
 ↓
Inspect state
 ↓
Determine outcome
 ↓
Resume or report

---

70. Duplicate Action Prevention

For operations such as sending messages:

click Send

may succeed even if the browser disconnects before Keres receives confirmation.

Therefore retries must use verification.

Unknown
 ↓
Check destination
 ↓
Already sent?
 ├── YES → success
 └── NO  → retry

---

71. Idempotency

Where possible, connector workflows should use idempotent operations.

For non-idempotent actions, Keres should perform state verification before retrying.

---

72. Timeouts

Every connector execution should have a timeout.

Example:

Workflow Timeout:
5 minutes

Timeouts should be configurable within safe bounds.

---

73. Browser Startup Timeout

Separate startup timeout:

Profile startup
 ↓
30 seconds
 ↓
Failure

This prevents stuck browser processes from consuming resources indefinitely.

---

74. Connector Resource Limits

Cloud Keres should control:

CPU
Memory
Disk
Concurrent profiles
Execution duration

to prevent connector abuse.

---

75. Profile Pooling

For high-volume systems, Keres may eventually maintain a controlled profile pool.

However, profile pooling must preserve identity isolation.

---

76. Browser Connector Queue

When a profile is busy:

Task A
 ↓
Profile locked

Task B
 ↓
Queue

Task C
 ↓
Queue

---

77. Connector Scheduling

Browser Connector tasks should use the existing Scheduler.

The connector should not implement its own scheduler.

Scheduler
 ↓
Task
 ↓
Agent
 ↓
Connector

---

78. Connector Notifications

Connector failures integrate with "NOTIFICATION_ARCHITECTURE.md".

Example:

Browser Connector
 ↓
AUTH_REQUIRED
 ↓
Notification Engine
 ↓
PWA

---

79. Connector Output

Successful connector execution should generate structured output.

ConnectorResult
├── status
├── destination
├── timestamp
├── operation
└── metadata

---

80. Connector Output Example

{
    "status": "success",
    "operation": "send_notification",
    "destination": "Operations Inbox"
}

---

81. Browser Connector API

Conceptual API:

POST   /connectors/browser
GET    /connectors/browser
GET    /connectors/browser/{id}

POST   /connectors/browser/{id}/authenticate
POST   /connectors/browser/{id}/test
POST   /connectors/browser/{id}/execute

POST   /connectors/browser/{id}/enable
POST   /connectors/browser/{id}/disable

DELETE /connectors/browser/{id}

---

82. Connector Execution API

Conceptually:

POST /connectors/browser/{id}/execute

Request:

{
    "operation": "send_notification",
    "payload": {
        "title": "Task completed",
        "message": "Daily report is ready."
    }
}

The connector should validate that the requested operation is permitted.

---

83. Connector Operation Registry

Supported operations should be explicit.

Example:

send_notification
open_application
check_status

Avoid unrestricted arbitrary browser execution through the connector API.

---

84. Custom Workflow Boundary

Advanced custom workflows may require broader browser automation capabilities.

These should be clearly separated from safe predefined connector operations.

Safe Connector Operations
        ≠
Arbitrary Agent Browser Automation

---

85. Connector Runtime Boundary

Connector API
 ↓
Connector Policy
 ↓
Connector Runtime
 ↓
Profile Runtime
 ↓
Browser Automation
 ↓
Browser Engine

Every layer has a specific responsibility.

---

86. Browser Connector Security Model

User
 ↓
Authentication
 ↓
Authorization
 ↓
Connector Permission
 ↓
Profile Permission
 ↓
Workflow Permission
 ↓
Browser Execution

---

87. No Credential Exposure

The connector system must never expose browser credentials to the agent.

The agent should request:

"send notification through Operations connector"

not:

"give me the Operations profile cookies"

---

88. Agent Interaction

The ideal agent interface is high-level.

send_output(
    connector="operations",
    content="Task completed."
)

The agent should not need to understand:

Chromium
CDP
cookies
selectors
profile directories

---

89. Browser Connector Abstraction

Conceptually:

trait BrowserConnector {

    connect()

    authenticate()

    health_check()

    execute(operation)

    disconnect()

}

The implementation remains internal to Keres.

---

90. Connector Provider Model

Keres may eventually support:

Native API Connector
Webhook Connector
Email Connector
Browser Connector

All implement the same high-level connector contract.

---

91. Connector Selection

The router can select the preferred connector.

Example:

User configured:

Primary:
Native API

Fallback:
Browser Connector

---

92. Browser Connector as Fallback

This can be useful when an API temporarily fails.

Native API
 ↓
Failed
 ↓
Policy permits fallback
 ↓
Browser Connector

Fallback should only happen for operations where duplicate execution is safely handled.

---

93. Browser Connector Limitations

Keres should clearly communicate that browser connectors are more fragile than native APIs.

Potential issues:

Website UI changes
Session expiration
MFA
CAPTCHA
Rate limits
Network failures
Provider restrictions
Browser incompatibility

---

94. User Transparency

The connector UI should show:

Connection type:
Browser

Profile:
Operations

Last successful execution:
Today 09:02

Status:
Connected

Users should know how the integration works.

---

95. Connector Diagnostics

The user should be able to run:

Test Connection

and receive:

✓ Profile starts
✓ Website reachable
✓ Authentication valid
✓ Connector workflow available

or actionable failures.

---

96. Diagnostics Without Secrets

Diagnostics must not expose:

cookies
tokens
passwords
session storage
private messages

---

97. Browser Connector Logging

Logs should record operational metadata.

Example:

connector=operations
profile=profile_123
operation=send_notification
status=success
duration=4.8s

---

98. Sensitive Log Protection

Avoid:

message_body=...
cookie=...
authorization=...

unless explicitly required and protected by an appropriate debugging mechanism.

---

99. Observability

Metrics should include:

connector_execution_count
connector_success_count
connector_failure_count
connector_auth_required_count
connector_execution_latency
profile_startup_latency

---

100. Connector Availability

A connector should expose:

READY

only when it can reasonably execute its configured operation.

---

101. Connector Degradation

If the website changes:

READY
 ↓
DEGRADED

The user should be notified if execution cannot reliably continue.

---

102. Connector Disablement

Administrators may disable a connector.

Enabled
 ↓
Disabled

Pending executions should follow workspace policy.

---

103. Connector Deletion

Deleting a connector should not necessarily delete its underlying profile unless the user explicitly chooses to do so.

This prevents accidental loss of session data.

---

104. Connector Profile Cleanup

When deleting both:

Connector
+
Profile

Keres should clearly warn the user that the profile's stored session data will be removed.

---

105. Browser Connector and Backup

Backup should distinguish:

Connector Configuration

from:

Sensitive Session State

The user should understand what is being backed up.

---

106. Encrypted Connector Backup

Sensitive profile data should be encrypted according to the profile portability architecture.

The backup package should not contain plaintext authentication material.

---

107. Restore Validation

After restore:

Decrypt
 ↓
Restore Profile
 ↓
Validate Browser
 ↓
Validate Connector
 ↓
Validate Authentication

---

108. Cloud Deployment

Browser Connectors can run on cloud-hosted Keres.

Cloud Keres CLI
 ↓
Connector Worker
 ↓
Browser Profile
 ↓
Browser Engine
 ↓
Web Application

The cloud environment must support the required browser runtime.

---

109. Headless vs Headed

Browser Connectors may operate:

Headed
Headless

depending on deployment and target application requirements.

Desktop users may use headed execution during authentication.

Cloud deployments may use headless execution where supported.

---

110. Authentication in Headless Environments

If manual authentication is required, the system should provide a secure way for the user to complete authentication without exposing the profile to unauthorized users.

Possible mechanisms can include:

temporary browser session
remote browser access
one-time authentication session

Implementation belongs to deployment architecture.

---

111. Human Intervention

If a connector encounters:

MFA
CAPTCHA
security challenge
unexpected confirmation

it may pause and request human intervention.

Connector
 ↓
Human Required
 ↓
Notification
 ↓
User
 ↓
Resume

---

112. No Security Bypass

Browser Connectors must not be designed to bypass:

CAPTCHA
MFA
authentication controls
access restrictions
security challenges

The system should pause and ask the legitimate account owner to intervene when necessary.

---

113. Browser Connector and Anti-Detection

A Browser Connector should not exist primarily to evade a website's security controls.

Its purpose is:

Web-based integration

using a controlled Keres profile.

Profile configuration must follow the applicable service's rules and user authorization.

---

114. Connector Reliability Principle

Native APIs should generally be preferred when they provide the required functionality reliably.

Browser Connectors are valuable when:

API unavailable
API insufficient
Web UI is the supported workflow

---

115. Connector Priority

Recommended default:

1. Native Keres integration
2. Official API
3. Webhook
4. Email
5. Browser Connector

The exact order may vary by integration.

---

116. Example: Notification Receiver

A user creates:

Operations Notification Profile

They log into their chosen web application once.

Keres stores the session in the dedicated profile.

Later:

Agent
 ↓
Task completed
 ↓
Notification Engine
 ↓
Browser Connector
 ↓
Operations Profile
 ↓
Web Application

The user sees:

Keres Agent

Daily outreach completed.

12 conversations checked.
2 replies found.

---

117. Why This Is Useful

This architecture gives Keres another important capability:

If a service has a web interface,
Keres can potentially integrate with it
without requiring the service to expose a custom API.

But this should always remain a controlled, permissioned integration.

---

118. Final Architecture

                         KERES
                           │
                    Agent / Scheduler
                           │
                         Output
                           │
                  Notification Router
                           │
                    Connector Manager
                           │
                  Browser Connector
                           │
                  Connector Policy
                           │
                  Profile Acquisition
                           │
                    Profile Runtime
                           │
               ┌───────────┴───────────┐
               │                       │
           Chromium                  Gecko
               │                       │
               └───────────┬───────────┘
                           │
                    Automation Layer
                           │
                      Web Application
                           │
                         User

---

119. Core Invariants

The Browser Connector architecture must maintain:

1. Browser Connectors are integrations, not general-purpose agent runtimes.

2. Connector profiles are isolated from normal user profiles.

3. Credentials remain inside the profile security boundary.

4. Agents never receive raw browser credentials.

5. Connector actions require explicit authorization.

6. Connector execution uses the Profile Runtime.

7. Browser Connectors support Chromium and Gecko where compatible.

8. Browser automation protocols remain behind an abstraction layer.

9. Connector failures must not crash the Agent Runtime.

10. Authentication failures must become actionable notifications.

11. Important actions require verification.

12. Non-idempotent actions must be protected against duplicate execution.

13. Browser Connector state must be auditable.

14. Browser Connector profiles must support the Keres portability model.

15. Browser-based integration is optional; native integrations remain preferable when available.

16. Browser Connectors must not bypass authentication or security controls.

17. Sensitive browser state must never appear in logs, prompts, notifications, or agent memory.

18. Browser Connector workflows must be versioned.

19. Connector profiles must remain tenant- and user-isolated.

20. Browser Connector delivery must integrate with the common Connector Architecture.

21. Browser Connectors should expose high-level operations rather than raw browser internals.

22. Website UI changes must result in controlled failure rather than unsafe guessing.

23. Browser Connectors must support human intervention when authentication or security challenges occur.

24. The architecture must allow new browser-based integrations without modifying Agent Runtime.

25. Browser Connectors are a fallback/integration mechanism, not a mechanism for evading website security.

---

120. Final Principle

The Browser Connector turns Keres profiles into controlled integration endpoints.

The important distinction is:

Normal Browser Profile
        ↓
Human uses website

versus:

Browser Connector Profile
        ↓
Keres uses website as an integration surface

This gives Keres a powerful third option alongside APIs and traditional notification connectors:

             KERES OUTPUT
                  │
       ┌──────────┼──────────┐
       ↓          ↓          ↓
      API       Webhook    Browser
       │          │        Connector
       ↓          ↓          ↓
   Service    Service      Website

The browser becomes the connector, while the profile remains the security and session boundary and the Agent Runtime remains completely unaware of the underlying credentials and browser mechanics.