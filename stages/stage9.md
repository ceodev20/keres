Stage 9 — Session System

Keres Browser

---

1. Purpose

Stage 9 establishes the Session System that sits between a persistent Keres Profile and the browser pages, contexts, and automation operations running inside its runtime.

The goal is to create a stable, engine-independent abstraction for:

- Starting browser sessions
- Managing active sessions
- Managing pages
- Tracking session state
- Associating sessions with profiles
- Handling session ownership
- Handling session permissions
- Recovering from runtime interruptions
- Cleaning up sessions safely
- Supporting concurrent profiles
- Providing the foundation for the Automation API
- Providing the foundation for AI agents

The Session System should hide Chromium- and Gecko-specific lifecycle details from the rest of Keres.

---

2. Core Principle

«A Profile is persistent identity. A Runtime is the browser process. A Session is an active interaction with that runtime.»

These concepts must remain separate.

Profile
  │
  │ persistent configuration
  ▼
Runtime
  │
  │ running browser
  ▼
Session
  │
  ├── Page
  ├── Page
  └── Page

A profile may exist without a running runtime.

A runtime may exist without an active user interaction.

A session represents an active interaction with a running runtime.

---

3. Ownership Model

Keres should establish clear ownership.

Profile
    owns
      ↓
Runtime Configuration

Runtime
    owns
      ↓
Browser Process

Session
    owns
      ↓
Active Interaction

Page
    belongs to
      ↓
Session

This prevents different parts of the system from modifying browser state without knowing who owns it.

---

4. Session Lifecycle

Every session should have a predictable lifecycle.

Created
   ↓
Starting
   ↓
Ready
   ↓
Active
   ↓
Closing
   ↓
Closed

Failure states should be explicit.

Created
   ↓
Starting
   ↓
Failed

and:

Active
   ↓
Interrupted
   ↓
Recovering
   ↓
Active

or:

Active
   ↓
Interrupted
   ↓
Failed

The system must never rely on implicit state.

---

5. Session States

Initial states:

created
starting
ready
active
closing
closed
failed
interrupted
recovering

The exact internal representation can differ, but transitions must be deterministic.

---

6. Session State Machine

                ┌───────────┐
                │  Created  │
                └─────┬─────┘
                      │
                      ▼
                ┌───────────┐
                │ Starting  │
                └─────┬─────┘
                      │
              ┌───────┴────────┐
              │                │
              ▼                ▼
          ┌───────┐        ┌────────┐
          │ Ready │        │ Failed │
          └───┬───┘        └────────┘
              │
              ▼
          ┌────────┐
          │ Active │
          └───┬────┘
              │
       ┌──────┴──────┐
       │             │
       ▼             ▼
  ┌──────────┐  ┌─────────────┐
  │ Closing  │  │ Interrupted │
  └────┬─────┘  └──────┬──────┘
       │               │
       ▼         ┌─────┴──────┐
  ┌────────┐     │ Recovering │
  │ Closed │     └─────┬──────┘
  └────────┘           │
                       ▼
                    Active

---

7. Session Identity

Every session must have a unique identifier.

Example:

session_id

The ID must be independent of:

- Profile ID
- Runtime process ID
- Browser engine
- Operating-system process ID

Conceptually:

Profile ID
   ↓
Runtime ID
   ↓
Session ID

This allows the system to distinguish multiple sessions over the lifetime of a profile.

---

8. Session Model

A session should conceptually contain:

Session
├── id
├── profile_id
├── runtime_id
├── engine
├── state
├── owner
├── created_at
├── started_at
├── last_activity_at
├── pages
├── permissions
├── capabilities
└── metadata

The model should contain references rather than duplicating profile or runtime configuration.

---

9. Profile → Session Relationship

A profile can potentially have multiple sessions over its lifetime.

Profile A
   │
   ├── Session 001
   │
   ├── Session 002
   │
   └── Session 003

However, Keres should establish explicit concurrency rules.

The system must not accidentally allow two independent runtimes to modify the same persistent profile simultaneously.

---

10. Profile Locking

Before creating a runtime for a profile:

Profile
   ↓
Acquire Lock
   ↓
Start Runtime
   ↓
Create Session

When the session ends:

Session Closed
   ↓
Runtime Closed
   ↓
Release Profile Lock

This prevents profile corruption and conflicting browser state.

---

11. Runtime and Session Relationship

The runtime is responsible for the browser process.

The session represents interaction with that runtime.

Runtime
│
├── Session A
│   ├── Page 1
│   └── Page 2
│
└── Session B
    └── Page 1

Whether multiple sessions can share one runtime depends on the selected engine and isolation model.

The Session System must not assume that all engines support identical session semantics.

---

12. Engine-Neutral Session API

The rest of Keres should communicate with sessions through Keres-owned interfaces.

For example:

Session
├── start()
├── close()
├── pause()
├── resume()
├── status()
├── pages()
├── create_page()
├── close_page()
└── capabilities()

The actual API surface should be finalized during implementation.

---

13. Session Manager

The Session Manager owns active sessions.

Conceptually:

Session Manager
│
├── Session 001
├── Session 002
├── Session 003
└── Session 004

Responsibilities include:

- Creating sessions
- Looking up sessions
- Tracking state
- Closing sessions
- Detecting abandoned sessions
- Handling runtime interruptions
- Managing session ownership
- Emitting session events
- Coordinating cleanup

The Session Manager should not implement browser-engine-specific operations.

---

14. Session Creation Flow

The normal flow should be:

User / Agent
     ↓
Request Session
     ↓
Validate Profile
     ↓
Acquire Profile Lock
     ↓
Load Profile
     ↓
Load Network Configuration
     ↓
Create Runtime
     ↓
Start Browser
     ↓
Create Session
     ↓
Session Ready

The user or agent should receive a session identifier only after the session is valid.

---

15. Session Termination

Normal shutdown:

Session
   ↓
Close Pages
   ↓
Flush Session State
   ↓
Close Browser Runtime
   ↓
Release Profile Lock
   ↓
Session Closed

Cleanup must happen even when individual operations fail.

---

16. Graceful Shutdown

Keres should distinguish between:

Graceful Shutdown

and:

Forced Shutdown

Graceful shutdown should:

1. Stop accepting new operations.
2. Cancel or finish active operations according to policy.
3. Close pages.
4. Persist required state.
5. Close runtime.
6. Release profile lock.
7. Emit final session event.

Forced shutdown should prioritize preventing corrupted or orphaned state.

---

17. Page Model

A page is an active browser document within a session.

Session
│
├── Page A
├── Page B
└── Page C

The Page abstraction should remain engine-neutral.

It should eventually support:

- URL
- Title
- Navigation
- Loading state
- Frames
- Screenshots
- DOM interaction
- Events
- Page lifecycle

The full automation surface belongs to Stage 10.

Stage 9 establishes the lifecycle and ownership foundation.

---

18. Page Identity

Every page should have a stable Keres-level identifier.

page_id

A page ID should not simply be a raw CDP target ID or BiDi identifier.

Keres may internally map:

Keres Page ID
       ↓
Chromium Target

or:

Keres Page ID
       ↓
Gecko Browsing Context

This preserves engine independence.

---

19. Page Lifecycle

Pages should have explicit states.

Created
   ↓
Loading
   ↓
Ready
   ↓
Active
   ↓
Closing
   ↓
Closed

Failure states should also be represented.

Loading
   ↓
Failed

---

20. Page Events

The Session System should expose structured page events.

Examples:

page.created
page.loading
page.ready
page.url_changed
page.title_changed
page.closed
page.crashed

The automation layer can later consume these events.

The Session System should not decide what an agent should do with them.

---

21. Session Events

Keres should emit structured session events.

Examples:

session.created
session.starting
session.ready
session.active
session.interrupted
session.recovering
session.failed
session.closing
session.closed

These events can later feed:

- Desktop UX
- PWA
- CLI
- Monitoring
- Audit
- Agent Runtime
- Scheduler

---

22. Ownership

Sessions must have an explicit owner.

Possible owners:

User
Agent
Task
System
API Client

Example:

Session
├── profile_id
├── runtime_id
├── owner_type: agent
└── owner_id: agent_123

This allows Keres to answer:

«Who currently controls this browser session?»

---

23. Session Ownership Rules

Only authorized owners should be able to control a session.

For example:

User
 ↓
Session
 ↓
Allowed

while:

Agent A
 ↓
Session owned by Agent B
 ↓
Denied

Ownership and permissions must be separate concepts.

Ownership answers:

«Who owns this session?»

Permissions answer:

«What is the owner allowed to do?»

---

24. Session Permissions

Session permissions should support capability-level access.

Examples:

navigation
interaction
screenshots
javascript
downloads
storage
cookies
network
session_control

A future agent may have:

navigation      ✓
interaction     ✓
screenshots     ✓
cookies         ✗
network         ✗
session_control ✓

The Session System should enforce the permission boundary supplied by the central authorization layer.

---

25. Session Capabilities

Not every runtime will support identical capabilities.

A session should expose capabilities.

Example:

Session Capabilities

Navigation       ✓
Screenshots      ✓
JavaScript       ✓
Downloads        ✓
Network Events   ✓
BiDi             ✗
CDP              ✓

Capabilities describe what the runtime can do.

Permissions describe what the caller may do.

These must not be confused.

---

26. Capability Model

Engine Capability
        ↓
Runtime Capability
        ↓
Session Capability
        ↓
Caller Permission
        ↓
Allowed Operation

For example:

Chromium supports feature
        ↓
Runtime exposes feature
        ↓
Session exposes feature
        ↓
Agent has permission
        ↓
Operation allowed

If any required layer rejects the operation, it should fail clearly.

---

27. Session Concurrency

Keres should support multiple independent sessions.

Example:

Keres
│
├── Profile A
│   └── Session A1
│
├── Profile B
│   └── Session B1
│
└── Profile C
    └── Session C1

The architecture must avoid global session state.

A failure in one session must not unnecessarily terminate unrelated sessions.

---

28. Runtime Crash Handling

If the browser process crashes:

Runtime
   ↓
Crash
   ↓
Session Interrupted

Keres should determine whether recovery is possible.

Interrupted
   ↓
Recovery Policy
 ┌───────────────┬───────────────┐
 ▼               ▼               ▼
Recover         Stop            Ask

Recovery must not silently create a different profile or network environment.

---

29. Recovery

A recoverable session may follow:

Session Interrupted
        ↓
Verify Profile Lock
        ↓
Verify Profile Integrity
        ↓
Recreate Runtime
        ↓
Reapply Network
        ↓
Restore Session Context
        ↓
Restore Pages Where Possible
        ↓
Session Active

Not all browser state can necessarily be restored.

Keres must report restoration limitations rather than pretending the session was unchanged.

---

30. Recovery Boundaries

The system should distinguish:

Recoverable

- Browser process crash
- Temporary connection interruption
- Automation transport disconnect
- Runtime communication failure

Potentially Recoverable

- Page crash
- Engine restart
- Session transport failure

Non-Recoverable

- Corrupted profile
- Invalid profile data
- Missing required credentials
- Unsupported engine/runtime
- Security policy violation

---

31. Session Reconnection

A client may disconnect while the browser session continues.

Example:

Desktop
   ↓
Session
   ↓
Browser

Desktop disconnects
        ↓
Browser continues
        ↓
Desktop reconnects

The Session Manager should preserve the session when policy permits.

The session must not be destroyed merely because the controlling UI temporarily disconnects.

---

32. Remote Session Control

This architecture should prepare for later PWA and server functionality.

Desktop ─────┐
CLI ─────────┤
PWA ─────────┤
Agent ───────┤
API ─────────┘
      ↓
Session API
      ↓
Session

Remote clients should interact through the same session contracts.

Remote-control security belongs to later authentication and authorization stages.

---

33. Agent Sessions

Agents should receive normal Keres sessions rather than special browser processes.

Agent
  ↓
Task
  ↓
Session Request
  ↓
Profile
  ↓
Runtime
  ↓
Session
  ↓
Automation

This is important.

An agent should not create its own browser architecture.

It uses the same browser infrastructure as a human user.

---

34. Human and Agent Coexistence

Keres should eventually support controlled transitions between human and agent ownership.

Example:

Agent
 ↓
Session
 ↓
Needs Human
 ↓
Pause Agent
 ↓
Human Takes Control
 ↓
Human Finishes
 ↓
Return Control
 ↓
Agent Continues

This is the foundation for the later Human-in-the-Loop system.

---

35. Session Handoff

Session ownership may be transferred only through an explicit operation.

Agent A
   ↓
Request Handoff
   ↓
Permission Check
   ↓
Agent A → Human

or:

Human
   ↓
Approve Agent
   ↓
Human → Agent

The system must maintain an ownership history for important handoffs.

---

36. Session Activity

Each session should track activity metadata.

Examples:

created_at
started_at
last_activity_at
last_navigation_at
last_action_at

This allows Keres to identify:

- Active sessions
- Idle sessions
- Stale sessions
- Abandoned sessions

---

37. Idle Sessions

Keres should eventually support configurable idle policies.

Example:

Session idle for:

[ 30 minutes ]

Then:

○ Keep running
○ Pause
○ Close

These should be policies rather than hard-coded behavior.

---

38. Session Limits

Resource management should eventually support limits such as:

Maximum pages
Maximum concurrent sessions
Maximum session lifetime
Maximum idle time
Maximum memory

Limits should be enforced by the appropriate runtime/resource-management layer.

The Session System exposes session state but should not become a general resource scheduler.

---

39. Session Persistence

Session metadata may be persisted.

However, active browser memory should not be treated as persistent storage.

Persist:

Session metadata
Ownership
State history
Relevant recovery information

Do not assume that every live page state can be serialized.

---

40. Session Storage Boundaries

Persistent profile data belongs to the Profile system.

Runtime process state belongs to the Runtime system.

Active interaction state belongs to the Session system.

Profile
  → Persistent identity

Runtime
  → Browser process

Session
  → Active interaction

This separation is critical for profile portability.

---

41. Session API

The Session API should eventually provide operations conceptually equivalent to:

createSession()
getSession()
listSessions()
startSession()
pauseSession()
resumeSession()
closeSession()
getSessionStatus()
getSessionCapabilities()
listPages()
createPage()
getPage()
closePage()
handoffSession()

The final method names should be established by the implementation contracts.

---

42. Session API Example

Conceptually:

{
  "profile_id": "profile_123",
  "owner": {
    "type": "user",
    "id": "user_456"
  }
}

Response:

{
  "session_id": "session_789",
  "profile_id": "profile_123",
  "runtime_id": "runtime_321",
  "state": "ready",
  "engine": "chromium"
}

The response should not expose unnecessary engine-specific details.

---

43. Session Manager Architecture

                 Session Manager
                       │
          ┌────────────┼────────────┐
          │            │            │
          ▼            ▼            ▼
      Session A    Session B    Session C
          │            │            │
       Profile A    Profile B    Profile C
          │            │            │
       Runtime A    Runtime B    Runtime C

Each session should remain independently observable and controllable.

---

44. Error Model

Session errors should use structured categories.

Examples:

PROFILE_LOCK_FAILED
RUNTIME_START_FAILED
SESSION_START_FAILED
SESSION_NOT_FOUND
SESSION_NOT_READY
SESSION_INTERRUPTED
SESSION_RECOVERY_FAILED
PAGE_NOT_FOUND
PAGE_CLOSED
PERMISSION_DENIED
CAPABILITY_UNSUPPORTED
SESSION_ALREADY_CLOSED

Errors should contain useful context without leaking secrets.

---

45. User-Facing Errors

Technical errors should be translated into useful UI messages.

Instead of:

SESSION_START_FAILED: ERR_BROWSER_PROCESS_EXITED_137

The default UI might show:

This profile could not be opened.

Keres could not start the browser runtime.

[Try Again]
[View Details]

Advanced users can inspect the underlying error.

---

46. Logging

Session logs should be structured.

Example:

INFO session created
INFO session starting
INFO runtime attached
INFO session ready
INFO page created
INFO session interrupted
INFO recovery started
INFO session recovered
INFO session closing
INFO session closed

Sensitive information must never be logged.

---

47. Testing Strategy

Unit Tests

Test:

- Session state transitions
- Ownership
- Permissions
- Capability evaluation
- Page lifecycle
- Session lookup
- Lock handling
- Error states

Integration Tests

Test:

- Profile → Runtime → Session
- Chromium sessions
- Gecko sessions
- Page creation
- Page closure
- Runtime shutdown
- Profile locking

Failure Tests

Test:

- Runtime crash
- Transport disconnect
- Profile lock failure
- Session timeout
- Page crash
- Recovery failure
- Permission denial
- Unsupported capability

Concurrency Tests

Test:

Profile A → Session A
Profile B → Session B
Profile C → Session C

and verify that operations remain isolated.

---

48. Security Requirements

The Session System must enforce:

- Profile ownership
- Session ownership
- Permission boundaries
- Capability checks
- Profile locking
- Secure session references
- No unauthorized session takeover
- No cross-profile access
- No credential exposure

A session ID alone must not be sufficient authorization to control a session.

---

49. Desktop UX Preparation

Stage 9 should provide enough information for later UX to display:

Profile
   ● Running

Session
   ● Active

Pages
   3

Engine
   Chromium

Network
   ● Connected

Activity
   Active 12s ago

The Session System provides the state.

The Desktop UX decides how that state is presented.

---

50. CLI Preparation

The CLI can later expose:

keres session list

keres session show <session>

keres session close <session>

keres session pages <session>

The CLI must use the same Session API.

---

51. PWA Preparation

The PWA will eventually consume session state such as:

Active sessions
Session status
Pages
Agent ownership
Task ownership
Network state
Runtime health

The Session System should remain unaware of whether the caller is a browser, desktop application, CLI, or PWA.

---

52. Agent Preparation

The Agent Runtime will eventually request sessions through:

Agent
 ↓
Task
 ↓
Session Manager
 ↓
Profile
 ↓
Runtime

The agent receives a session capability rather than direct access to the browser process.

This keeps the agent isolated from engine implementation.

---

53. Architecture Summary

The complete Stage 9 architecture should look like:

                         Keres
                           │
                    Session Manager
                           │
             ┌─────────────┼─────────────┐
             │             │             │
             ▼             ▼             ▼
         Session A     Session B     Session C
             │             │             │
         Profile A     Profile B     Profile C
             │             │             │
         Runtime A     Runtime B     Runtime C
             │             │             │
        ┌────┴────┐   ┌────┴────┐   ┌────┴────┐
        ▼         ▼   ▼         ▼   ▼         ▼
    Chromium   Gecko Chromium  Gecko Chromium Gecko

At the interaction level:

Session
   │
   ├── Page
   ├── Page
   ├── Page
   │
   ├── Permissions
   ├── Capabilities
   ├── Ownership
   └── State

---

54. Architectural Boundary

Stage 9 owns:

Session Lifecycle
Session Identity
Session Ownership
Session Permissions
Session Capabilities
Page Lifecycle
Session Events
Session Recovery
Session Reconnection
Session Cleanup
Session API

Stage 9 does not own:

Browser Engine Internals
Automation Semantics
AI Agents
Task Scheduling
Notifications
Cloud Deployment
PWA
Enterprise Organizations

Those belong to other layers.

---

55. Stage 9 Exit Criteria

Stage 9 is complete when:

- Keres has a stable Session abstraction.
- Sessions are independent of Chromium/Gecko implementation details.
- Profiles can create and own sessions.
- Profile locking prevents conflicting runtimes.
- Sessions have deterministic lifecycle states.
- Sessions have unique Keres-level IDs.
- Pages have Keres-level IDs.
- Page lifecycle is tracked.
- Session ownership is explicit.
- Session permissions are enforced.
- Runtime capabilities are exposed.
- Session capabilities are exposed.
- Session events are available.
- Browser crashes can be detected.
- Recoverable interruptions can be handled.
- Session reconnection is possible where policy permits.
- Sessions can be cleanly closed.
- Multiple profiles can operate concurrently.
- Session APIs can later be consumed by Desktop, CLI, PWA, and agents.
- Sensitive information is protected.
- Session behavior is covered by automated tests.

---

56. What Stage 9 Enables

Stage 9 creates the bridge between the browser runtime and everything that comes after it.

Stage 8
Network
   ↓
Stage 9
Sessions
   ↓
Stage 10
Automation API
   ↓
Stage 11
Native MCP
   ↓
Stage 14
Keres Experience System
   ↓
Agent Platform

The most important architectural outcome is:

«Keres now has a stable concept of "an active browser interaction."»

That concept becomes the foundation for both sides of Keres:

Human
  ↓
Session
  ↓
Browser

Agent
  ↓
Task
  ↓
Session
  ↓
Browser

The browser does not need to know whether the person controlling it is a human, an AI agent, the desktop application, the CLI, or a remote PWA. That distinction belongs above the Session System.