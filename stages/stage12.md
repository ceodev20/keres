Stage 12 — Playwright Compatibility

Keres Browser

---

1. Purpose

Stage 12 adds Playwright compatibility to Keres without making Playwright the foundation of Keres.

Keres already owns:

- Runtime management
- Profiles
- Sessions
- Engine abstraction
- Automation API
- MCP

Stage 12 provides a compatibility layer so developers who already use Playwright can connect their existing automation workflows to Keres.

The architectural rule is:

«Playwright is a compatibility interface. Keres Automation API remains the source of truth.»

---

2. Architectural Position

                    Developer / Application
                             │
                         Playwright
                             │
                             ▼
                  Keres Playwright Adapter
                             │
                             ▼
                    Keres Automation API
                             │
                          Session
                             │
                          Runtime
                             │
                    ┌────────┴────────┐
                    ▼                 ▼
                Chromium            Gecko

Playwright must not directly become the owner of Keres sessions, profiles, or runtimes.

---

3. Product Goal

A developer should be able to use familiar Playwright APIs while Keres handles:

- Profile selection
- Runtime lifecycle
- Session isolation
- Browser engine selection
- Network configuration
- Permissions
- Diagnostics
- Keres-specific capabilities

The experience should feel familiar to an existing Playwright developer.

---

4. What Stage 12 Owns

Stage 12 owns:

- Playwright compatibility adapter
- Connection model
- Browser mapping
- Context mapping
- Page mapping
- Locator compatibility
- Navigation mapping
- Input mapping
- Screenshot mapping
- Evaluation mapping
- Cookie/storage compatibility
- Event compatibility
- Error translation
- Capability detection
- Compatibility testing
- Documentation

Stage 12 does not own:

- Browser engines
- Runtime lifecycle
- Profile storage
- Core sessions
- Agent reasoning
- MCP
- Task scheduling
- AI providers

---

5. Core Principle

Keres should not become:

Playwright
    ↓
Browser

Instead:

Playwright
    ↓
Keres Adapter
    ↓
Keres Automation API
    ↓
Browser

This keeps Keres independent of Playwright.

---

6. Why Compatibility Matters

Playwright already has a large developer ecosystem.

Many developers understand concepts such as:

Browser
BrowserContext
Page
Locator
BrowserType

Keres should reuse that familiarity instead of forcing developers to learn an entirely new automation API before they can integrate Keres.

---

7. Keres-Native API Remains Primary

The internal architecture remains:

Keres Automation API

The Playwright adapter translates:

Playwright API
        ↓
Keres API

not:

Keres API
        ↓
Playwright internals

This distinction is critical.

---

8. Browser Connection Model

A Playwright application should be able to connect to a Keres-managed runtime.

Conceptually:

Playwright
    ↓
connect
    ↓
Keres Runtime
    ↓
Existing Profile
    ↓
Session

Keres should not require the developer to manually locate browser process IDs or debugging ports.

---

9. Keres Connection

A Keres connection should identify the intended target.

Conceptually:

keres.connect({
    profile: "profile-id"
})

or an equivalent connection mechanism.

The exact public API can be finalized during implementation.

The important requirement is that profile selection remains explicit.

---

10. Profile Isolation

Playwright must never accidentally connect to the wrong Keres profile.

The adapter should validate:

Profile exists
Profile is accessible
Profile is running
Profile belongs to caller
Session is available

before establishing the connection.

---

11. Browser Mapping

The Playwright abstraction:

Browser

maps to an appropriate Keres runtime/session abstraction.

Conceptually:

Playwright Browser
        ↓
Keres Runtime

However, Keres should preserve its own lifecycle internally.

---

12. Browser Context Mapping

Playwright's:

BrowserContext

must be mapped carefully.

Keres already has its own profile/session isolation model.

Therefore Keres should not blindly create a new browser process for every Playwright context.

Instead:

Keres Profile
      ↓
Keres Session
      ↓
Playwright Context

where technically appropriate.

---

13. Profile vs Context

These concepts must remain distinct.

Keres Profile

Persistent identity:

Cookies
Storage
Network configuration
Browser identity
Profile configuration

Playwright Context

Automation-level browsing context.

Therefore:

Profile ≠ Context

The adapter must never imply that they are identical.

---

14. Page Mapping

Playwright:

Page

maps naturally to a Keres page/session abstraction.

Playwright Page
       ↓
Keres Page
       ↓
Engine Page

The developer should not need to know whether the underlying engine uses Chromium or Gecko.

---

15. Navigation

Common Playwright navigation should map to Keres:

page.goto()
page.goBack()
page.goForward()
page.reload()

becomes:

Keres Automation API

The adapter handles API translation.

---

16. Locators

Playwright locator concepts should be supported where practical.

Examples:

locator()
getByRole()
getByText()
getByLabel()
getByPlaceholder()

The adapter should translate locator operations into Keres' engine-independent element model.

---

17. Locator Architecture

Playwright Locator
        ↓
Keres Locator Adapter
        ↓
Keres Element Model
        ↓
Engine Adapter

Keres should avoid implementing locator logic separately for every engine.

---

18. Element References

Keres' internal element references can support Playwright locator operations.

Conceptually:

Locator
   ↓
Resolve
   ↓
Keres Element Reference
   ↓
Action

References should be revalidated when the page changes.

---

19. Auto-Waiting

Playwright applications commonly rely on automatic waiting.

Keres should provide equivalent behavior where practical.

For example:

locator.click()

should be able to wait for appropriate conditions rather than immediately failing because an element is not ready.

The waiting implementation belongs to the Keres Automation API.

The Playwright adapter should not implement an entirely separate waiting engine.

---

20. Actionability

Before performing an action, Keres may need to evaluate conditions such as:

Exists
Visible
Enabled
Stable
Interactable

These checks should be implemented by the Automation API.

Playwright compatibility should consume those capabilities.

---

21. Input Compatibility

Common operations should be supported:

click()
fill()
type()
press()
check()
uncheck()
selectOption()
hover()
focus()

Where a Playwright capability cannot be faithfully represented, Keres should return a clear compatibility error.

---

22. Keyboard and Mouse

Playwright keyboard/mouse APIs should map to Keres input primitives.

Playwright
   ↓
Keyboard / Mouse Adapter
   ↓
Keres Input API
   ↓
Engine

The engine-specific implementation remains hidden.

---

23. Frames

Keres should provide a frame abstraction that can support common Playwright frame workflows.

Conceptually:

Page
 └── Frame
      └── Element

Frame lifecycle must remain synchronized with the underlying browser.

---

24. Multiple Pages

Playwright applications frequently open multiple pages.

Keres should support:

page1
page2
page3

within the same appropriate session.

The session layer remains responsible for lifecycle and isolation.

---

25. Popups

Popup behavior should map to Keres page events.

Conceptually:

Action
  ↓
New Page
  ↓
Keres Page Event
  ↓
Playwright Page

---

26. Downloads

Playwright download workflows should map to Keres' download subsystem.

Keres should enforce its existing security and filesystem permissions.

The Playwright adapter must not bypass those controls.

---

27. Screenshots

Common Playwright screenshot calls should map to:

Keres Screenshot API

For example:

page.screenshot()

should not directly call engine-specific screenshot APIs.

---

28. PDF Generation

If supported by the selected engine, Playwright PDF functionality may be exposed.

If unsupported:

CAPABILITY_UNSUPPORTED

should be returned.

Keres should not silently emulate browser capabilities in ways that produce misleading behavior.

---

29. JavaScript Evaluation

Playwright:

page.evaluate()

maps to:

Keres Evaluation API

This is a privileged capability.

It should respect Keres permissions.

A developer should not gain unrestricted browser capabilities merely by connecting through Playwright.

---

30. Cookies

Playwright cookie APIs should map to the Keres storage abstraction.

Examples:

context.cookies()
context.addCookies()
context.clearCookies()

Access must respect profile/session permissions.

---

31. Storage

Where supported:

localStorage
sessionStorage
IndexedDB

should be exposed through Keres storage abstractions.

Sensitive storage must remain protected by the Keres security model.

---

32. Network

Playwright provides network interception features.

Keres should support useful network capabilities through its own Network API.

Conceptually:

Playwright Network API
        ↓
Keres Network Adapter
        ↓
Keres Network Architecture

Do not create a second network-control system exclusively for Playwright.

---

33. Browser Events

Common events should map into Keres events.

Examples:

page
request
response
console
dialog
download
websocket

Only capabilities actually supported by Keres should be exposed.

---

34. Event Translation

Engine Event
     ↓
Keres Event
     ↓
Playwright Event

This ensures the engine remains hidden.

---

35. Dialogs

Browser dialogs should be exposed through the Keres page/event model.

Common operations:

accept
dismiss
message
defaultValue

should be supported where technically possible.

---

36. Tracing

Playwright tracing is useful for debugging automation.

Keres should evaluate whether to:

1. Translate tracing into Keres diagnostics.
2. Provide a compatibility subset.
3. Expose native Keres execution traces.

The preferred architecture is to eventually make Keres' own trace system the source of truth.

---

37. Video

Video recording should be treated similarly.

If supported:

Playwright Video
        ↓
Keres Recording Capability

If not supported:

CAPABILITY_UNSUPPORTED

No fake compatibility.

---

38. Authentication State

Playwright applications often save authentication state.

Keres should prefer its native profile portability mechanisms.

Instead of:

Playwright auth state

being the primary persistence mechanism:

Keres Profile

should remain the persistent identity.

Playwright compatibility can provide import/export helpers where useful.

---

39. Profile Portability

The Stage 12 adapter must not circumvent "PROFILE_PORTABILITY.md".

A profile remains a Keres-owned artifact.

Therefore:

Desktop Keres Profile
        ↓
Backup
        ↓
Cloud Keres
        ↓
Playwright

must remain compatible with the profile portability architecture.

---

40. Engine Independence

A developer should be able to write:

page.goto(...)
page.locator(...)
page.click(...)

without knowing whether the profile is running:

Chromium

or:

Gecko

The Keres engine abstraction handles that decision.

---

41. Engine Capability Detection

Not every Playwright capability will necessarily exist across all engines.

Therefore the adapter must support capability discovery.

Conceptually:

Capability
    ↓
Supported?
   / \
 Yes  No
 ↓     ↓
Run   Error

---

42. No Silent Fallback

If Chromium supports an operation but Gecko does not:

Gecko
  ↓
CAPABILITY_UNSUPPORTED

Keres must not silently switch the profile to Chromium.

The user's selected engine remains authoritative.

---

43. Error Translation

Example underlying error:

Keres:
CAPABILITY_UNSUPPORTED

should become a meaningful Playwright-compatible exception.

The developer should receive enough information to understand the problem.

---

44. Error Categories

The adapter should distinguish:

ConnectionError
TimeoutError
NavigationError
TargetClosedError
PermissionError
UnsupportedCapabilityError
InvalidSelectorError
SessionError
ProfileError

The exact mapping should be finalized during implementation.

---

45. Timeouts

Playwright timeout concepts should map to Keres timeout handling.

Examples:

navigation timeout
action timeout
expectation timeout

Keres should maintain one underlying timeout system where practical.

---

46. Cancellation

If a Playwright operation is cancelled:

Playwright
   ↓
Keres Task
   ↓
Automation API

the cancellation should propagate safely.

Browser operations should not continue indefinitely after the caller has abandoned them.

---

47. Connection Lifecycle

The lifecycle should be:

Connect
   ↓
Authenticate
   ↓
Authorize
   ↓
Select Profile
   ↓
Attach Session
   ↓
Run Automation
   ↓
Disconnect

Disconnecting Playwright must not necessarily destroy the Keres profile.

---

48. Disconnect Semantics

This distinction is important.

Playwright disconnect

means:

«The Playwright client is no longer connected.»

It does not automatically mean:

Destroy Profile

or:

Delete Session

Keres remains responsible for lifecycle decisions.

---

49. Existing Sessions

A developer may connect to a Keres session that is already running.

This allows:

Keres Desktop
    ↓
User launches profile
    ↓
Playwright connects
    ↓
Automation

This should be explicitly permission-controlled.

---

50. Developer Experience

A developer should not need to understand:

CDP
BiDi
Rust IPC
Tauri
Engine process IDs

to use Keres with Playwright.

The integration should communicate:

Profile
Session
Browser
Page
Locator

in familiar terms.

---

51. Example Workflow

Conceptually:

Developer
   ↓
Connect to Keres
   ↓
Select profile
   ↓
Launch/attach session
   ↓
Create page
   ↓
Navigate
   ↓
Locate
   ↓
Interact
   ↓
Collect result
   ↓
Disconnect

---

52. Example

A conceptual developer workflow:

const browser = await keres.connect({
    profile: "sales-profile"
});

const page = await browser.newPage();

await page.goto("https://example.com");

await page.getByRole("button", {
    name: "Sign in"
}).click();

The exact public API is intentionally left open until compatibility implementation begins.

The architecture matters more than prematurely locking the syntax.

---

53. Playwright MCP Relationship

Keres now has native MCP.

Therefore:

AI Agent
   ↓
Native Keres MCP
   ↓
Keres Automation API

is the preferred AI architecture.

Playwright MCP should not become a required dependency for Keres AI automation.

Playwright compatibility exists primarily for developers and existing automation ecosystems.

---

54. Relationship Between Stage 11 and Stage 12

Stage 11
Native MCP
     │
     └── AI-facing interface

Stage 12
Playwright Compatibility
     │
     └── Developer-facing interface

Both consume:

Keres Automation API

This is intentional.

---

55. Shared Architecture

                ┌───────────────┐
                │ Agent Runtime │
                └───────┬───────┘
                        │
                     Native MCP
                        │
                        ▼
               ┌─────────────────┐
               │ Automation API  │
               └────────┬────────┘
                        │
                 ┌──────┴───────┐
                 │              │
              Session        Session
                 │
                ...
                
Developer
   │
Playwright
   │
Keres Adapter
   │
   └──────────────→ Automation API

There should be exactly one core browser-control implementation.

---

56. Testing Strategy

Unit Tests

Test:

- API translation
- Locator translation
- Input translation
- Navigation translation
- Timeout translation
- Error translation
- Permission enforcement
- Capability detection

Integration Tests

Test:

- Connection
- Profile selection
- Session attachment
- Navigation
- Locators
- Click
- Fill
- Keyboard
- Screenshots
- Downloads
- Cookies
- Storage
- Frames
- Popups
- Events

---

57. Cross-Engine Testing

Every supported compatibility feature should be tested against:

Chromium
Gecko

where the capability exists.

The test suite should distinguish:

Supported
Unsupported
Partially Supported

rather than assuming identical engine behavior.

---

58. Compatibility Matrix

Keres should maintain a machine-readable compatibility matrix.

Conceptually:

| Feature       | Chromium | Gecko |
|---------------|----------|-------|
| Navigation    | Yes      | Yes   |
| Locator       | Yes      | Yes   |
| Screenshot    | Yes      | Yes   |
| PDF           | ?        | ?     |
| Network       | Yes      | ?     |
| Video         | ?        | ?     |

The actual matrix should be generated and maintained by tests wherever practical.

---

59. Version Compatibility

Keres must track compatibility between:

Keres version
Playwright version
Chromium version
Gecko version

Unsupported combinations should fail clearly.

---

60. Playwright Updates

Playwright evolves independently of Keres.

Therefore Keres should avoid tightly coupling its core architecture to Playwright internals.

The adapter should isolate compatibility changes.

Playwright update
      ↓
Adapter update
      ↓
Keres Core unchanged

where possible.

---

61. Security

Playwright connections are privileged.

A connected Playwright client may potentially:

Read websites
Interact with accounts
Access profile state
Download files
Execute JavaScript

Therefore the same Keres security model applies.

Playwright compatibility must never become a permission bypass.

---

62. Remote Playwright

Remote automation may eventually look like:

Playwright Client
       ↓
Authenticated Keres Server
       ↓
Profile
       ↓
Session
       ↓
Browser

This is particularly useful for technical users hosting Keres on cloud infrastructure.

---

63. Cloud Architecture Relationship

The Stage 12 adapter must work with the architecture defined in:

/agent/CORE_ARCHITECTURE.md
/agent/CLI_ARCHITECTURE.md
/agent/SERVER_ARCHITECTURE.md
/agent/CLOUD_ARCHITECTURE.md

The Playwright adapter should not require the desktop application.

---

64. CLI Usage

Technical users may eventually run:

keres server

and connect:

Playwright
    ↓
Keres Server

This allows Keres to function as browser infrastructure rather than only as a desktop application.

---

65. Multi-User Support

For server deployments:

Organization
   ↓
User
   ↓
Playwright Client
   ↓
Keres Session
   ↓
User Profile

A Playwright client must only access resources authorized for that user.

---

66. Audit Integration

Playwright actions should eventually produce the same audit events as native Keres automation.

For example:

Playwright
   ↓
Keres Automation API
   ↓
Audit Event

The audit system should not need to know whether the action originated from:

MCP
Playwright
Keres UI
Agent Runtime

It should record the normalized action.

---

67. Observability

Keres diagnostics should be able to identify:

source = playwright

alongside:

source = mcp
source = ui
source = agent

This helps developers troubleshoot automation.

---

68. Logging

Useful events include:

playwright.connection.created
playwright.connection.closed
playwright.operation.started
playwright.operation.completed
playwright.operation.failed
playwright.capability.unsupported
playwright.permission.denied

Sensitive data must not be logged.

---

69. What We Should Avoid

Do not:

- Fork Playwright unnecessarily.
- Make Playwright the internal automation engine.
- Expose CDP as the primary API.
- Expose BiDi as the primary API.
- Create a second session system.
- Create a second profile system.
- Bypass Keres permissions.
- Silently switch engines.
- Promise 100% Playwright compatibility.
- Pretend unsupported capabilities work.

---

70. Compatibility Philosophy

Keres should target:

«High-value compatibility, not compatibility theater.»

A smaller set of reliable Playwright features is better than claiming full compatibility while producing inconsistent behavior.

---

71. Recommended Compatibility Tiers

Tier 1 — Core

connect
browser
context
page
goto
locator
click
fill
type
press
screenshot
text
attribute
wait

Tier 2 — Browser Features

cookies
storage
downloads
frames
popups
dialogs
network
events

Tier 3 — Advanced

tracing
video
PDF
advanced routing
specialized browser APIs

Tier 1 should be the primary compatibility target.

---

72. Exit Criteria

Stage 12 is complete when:

- Playwright can connect to Keres.
- Profile selection is explicit.
- Authentication and authorization are enforced.
- Existing Keres sessions can be attached where permitted.
- New sessions can be created where supported.
- Pages map correctly.
- Navigation works.
- Core locators work.
- Core interactions work.
- Keyboard and mouse operations work.
- Screenshots work.
- Basic frame support works.
- Basic popup support works.
- Cookies are supported where permitted.
- Storage is supported where permitted.
- Downloads respect Keres permissions.
- JavaScript evaluation respects permissions.
- Events are translated correctly.
- Errors are translated correctly.
- Timeouts work.
- Cancellation works.
- Chromium compatibility is tested.
- Gecko compatibility is tested.
- Unsupported capabilities are clearly reported.
- Playwright does not bypass Keres security.
- Playwright does not own Keres sessions or profiles.
- Playwright does not become a dependency of the core Automation API.
- The same compatibility architecture can work with Desktop, CLI, and Server deployments.

---

73. Final Architecture After Stage 12

                         KERES
                           │
          ┌────────────────┼────────────────┐
          │                │                │
       Agent            Developer         UI
          │                │
        MCP           Playwright
          │                │
          ▼                ▼
       MCP Layer     Playwright Adapter
          │                │
          └────────┬───────┘
                   ▼
           Automation API
                   │
                Session
                   │
                Runtime
                   │
          ┌────────┴────────┐
          ▼                 ▼
      Chromium            Gecko

The architectural rule remains:

«Keres owns browser automation. MCP and Playwright are interfaces into that automation layer, not competing implementations of it.»

This keeps the platform clean enough for the next stages—particularly Compatibility & Detection Lab, Desktop/Agent UX, and eventually the autonomous Agent Runtime—without forcing AI logic or third-party automation frameworks into the browser core.