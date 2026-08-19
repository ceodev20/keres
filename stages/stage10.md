Stage 10 — Automation API

Keres Browser

---

1. Purpose

Stage 10 establishes the Keres Automation API.

This is the layer that turns a running Keres Session into a controllable browser.

It provides a stable, engine-independent interface for:

- Navigation
- Page interaction
- Element discovery
- Keyboard and mouse input
- Waiting
- Screenshots
- Browser state inspection
- JavaScript execution
- Cookies and storage
- Downloads
- Frames
- Network observation
- Browser events
- Task cancellation

The API must work above Chromium and Gecko without exposing CDP, BiDi, or engine-specific implementation details to normal consumers.

The most important architectural rule is:

«Automation consumers talk to Keres, not directly to browser engines.»

---

2. Position in the Architecture

Stage 10 sits directly above the Session System.

User / Application / Agent
          │
          ▼
   Keres Automation API
          │
          ▼
       Session
          │
          ▼
       Runtime
          │
          ▼
    Engine Adapter
       ┌──┴──┐
       ▼     ▼
   Chromium Gecko

The Automation API is therefore the bridge between the browser runtime and:

- Desktop UX
- CLI
- Native MCP
- AI agents
- Playwright compatibility
- Future remote clients

---

3. Core Principle

«One Keres automation contract, multiple browser engines.»

Consumers should not need to ask:

"Is this Chromium?"

or:

"Should I use CDP or BiDi?"

They should simply ask Keres:

Navigate
Click
Fill
Screenshot
Read
Wait

Keres determines how the selected engine performs the operation.

---

4. What Stage 10 Owns

Stage 10 owns:

Automation API
Navigation
Page interaction
Element interaction
Input
Waiting
Screenshots
Snapshots
JavaScript evaluation
Cookies
Storage
Downloads
Frames
Browser events
Network observation
Action cancellation
Automation errors
Automation capabilities

Stage 10 does not own:

Profile management
Runtime lifecycle
Network configuration
AI reasoning
Task scheduling
MCP transport
Cloud deployment
PWA
Enterprise management

Those belong to other layers.

---

5. Design Philosophy

The API should follow Keres' broader product principle:

«Choices over configurations.»

The API should be powerful internally but simple for consumers.

For example, a consumer should not need to construct:

CDP connection
Target session
Execution context
Runtime target
Browser context

Instead:

session.navigate(...)
session.click(...)
session.fill(...)

Keres handles the underlying complexity.

---

6. Automation Architecture

                    Automation API
                          │
        ┌─────────────────┼─────────────────┐
        │                 │                 │
        ▼                 ▼                 ▼
   Navigation        Interaction        Observation
        │                 │                 │
        └─────────────────┼─────────────────┘
                          ▼
                       Session
                          │
                          ▼
                   Automation Adapter
                    ┌─────┴─────┐
                    ▼           ▼
                 Chromium      Gecko
                    │           │
                   CDP         BiDi

Engine-specific protocols remain below the Keres abstraction.

---

7. Automation Context

Automation operations should always execute within an explicit session.

Session
   ↓
Automation Context
   ↓
Pages
   ↓
Actions

Conceptually:

AutomationContext
├── session_id
├── permissions
├── capabilities
├── active_page
└── cancellation

This prevents automation requests from accidentally operating on an unrelated profile.

---

8. Page Targeting

Operations must have explicit page targets.

For example:

session.pages()

returns:

Page A
Page B
Page C

The consumer can select:

page_id

before performing actions.

The API should never depend on a global "current page" hidden somewhere in application state.

---

9. Navigation API

The first navigation operations should include:

navigate(url)
reload()
go_back()
go_forward()
stop()

Example:

page.navigate("https://example.com")

The implementation should validate URLs before sending them to the browser.

---

10. Navigation Result

Navigation should return structured information.

Conceptually:

{
  "page_id": "page_123",
  "url": "https://example.com",
  "status": "completed"
}

Where available, Keres may expose:

HTTP status
final URL
navigation duration
document state

The API should not assume that every engine provides identical information.

---

11. Navigation Policies

Navigation should eventually support policies such as:

wait_until:
  - commit
  - dom_content_loaded
  - load
  - network_idle

The default should be sensible and simple.

Advanced callers can select a different policy.

---

12. Element Targeting

Automation requires a stable method of identifying elements.

Keres should support common targeting strategies:

CSS
XPath
Text
Role
Label
Placeholder
Test ID
Accessibility attributes

However, the API should avoid forcing consumers to use only one locator strategy.

---

13. Locator Abstraction

Conceptually:

Locator
├── strategy
├── value
├── page_id
└── timeout

Example:

page.locator("button")

or:

page.get_by_role("button", "Submit")

The exact API can evolve, but locator semantics should remain Keres-owned.

---

14. Locator Resolution

The automation system should resolve locators at operation time.

Locator
   ↓
Resolve
   ↓
Element
   ↓
Action

This is preferable to storing fragile DOM references for long periods.

---

15. Element Actions

Initial actions should include:

click()
double_click()
fill()
type()
press()
check()
uncheck()
select_option()
hover()
focus()
blur()
scroll_into_view()

The API should expose higher-level operations rather than forcing consumers to construct low-level mouse events.

---

16. Click Semantics

A click should handle common browser conditions where practical.

For example:

Locator
 ↓
Resolve
 ↓
Verify interactable
 ↓
Scroll
 ↓
Click
 ↓
Return result

Failure should produce a structured error explaining why the action failed.

---

17. Keyboard

The API should support:

type()
press()
key_down()
key_up()
insert_text()

Example:

page.keyboard.press("Enter")

Keyboard operations should remain scoped to a session/page.

---

18. Mouse

Mouse operations should include:

move()
click()
double_click()
down()
up()
wheel()

Advanced coordinates should be supported where necessary.

The API should not require ordinary automation consumers to manage browser-specific input protocols.

---

19. Waiting

Waiting is one of the most important parts of reliable automation.

Keres should support:

wait_for_selector()
wait_for_element()
wait_for_url()
wait_for_navigation()
wait_for_load_state()
wait_for_function()
wait()

The system should prefer condition-based waiting over arbitrary delays.

Bad:

sleep(5000)

Preferred:

wait_for_element(...)

---

20. Timeout Model

Every potentially blocking operation should have a timeout.

Conceptually:

Operation
├── timeout
└── cancellation

The API should provide sensible defaults while allowing callers to override them.

---

21. Cancellation

Every long-running automation operation should be cancellable.

Automation
   ↓
Running
   ↓
Cancel
   ↓
Cancellation Requested
   ↓
Operation Stops

Cancellation must propagate through:

Automation API
       ↓
Session
       ↓
Engine Adapter
       ↓
Browser

---

22. Action Identity

Each automation operation should receive an action ID.

Example:

action_7f92

This allows:

- Logging
- Cancellation
- Debugging
- Audit
- Agent observation
- Error correlation

Conceptually:

Session
  ↓
Action ID
  ↓
Operation

---

23. Automation Results

Results should be structured.

Example:

{
  "action_id": "action_123",
  "status": "completed",
  "duration_ms": 842
}

When an operation returns data:

{
  "action_id": "action_124",
  "status": "completed",
  "data": {
    "text": "Welcome back"
  }
}

Consumers should not need to parse raw engine responses.

---

24. Screenshots

The API should support:

page.screenshot()

Options may include:

full_page
viewport
format
quality
path

The API should return a Keres-managed result rather than exposing engine-specific screenshot implementations.

---

25. Screenshot Security

Screenshots can contain sensitive information.

Therefore:

- Access requires appropriate permission.
- Temporary files must be protected.
- Screenshots should not be unnecessarily persisted.
- Remote screenshot retrieval must be authorized.
- Logs must never contain screenshot contents.

---

26. Page Snapshots

Keres should support structured page snapshots for automation and AI.

Conceptually:

page.snapshot()

A snapshot may contain:

URL
Title
Visible text
DOM structure
Accessibility information
Interactive elements
Element identifiers

The snapshot system should optimize for machine consumption rather than simply returning raw HTML.

---

27. Snapshot Architecture

Browser Page
     ↓
Snapshot Collector
     ↓
Normalizer
     ↓
Keres Snapshot
     ↓
Automation / Agent

The resulting representation should be as engine-independent as possible.

---

28. DOM Access

The API may expose controlled DOM operations.

Examples:

get_text()
get_attribute()
get_property()
get_html()

However, consumers should not be encouraged to depend on unstable internal DOM implementation details.

---

29. JavaScript Evaluation

Keres should support:

evaluate(script)

and possibly:

evaluate(function, arguments)

This capability must be permission-controlled.

JavaScript execution can bypass higher-level automation boundaries and therefore should not automatically be available to every agent.

---

30. JavaScript Isolation

JavaScript evaluation should be scoped to:

Session
 ↓
Page
 ↓
Execution Context

The API must not provide arbitrary access to:

- Operating-system processes
- Local filesystem
- Keres secrets
- Profile storage
- Internal Rust state

unless explicitly exposed through an authorized API.

---

31. Cookies

Keres should provide cookie operations:

get_cookies()
set_cookie()
delete_cookie()
clear_cookies()

These operations belong to the automation layer but must respect profile and session permissions.

---

32. Cookie Security

Cookie access is sensitive.

Permissions should distinguish:

Read cookies
Write cookies
Delete cookies

An agent that can navigate a website does not automatically need access to all cookies.

---

33. Storage

The API may provide:

localStorage
sessionStorage

operations.

For example:

get_storage()
set_storage()
remove_storage()
clear_storage()

Storage operations must be scoped to the appropriate page/origin.

---

34. Downloads

The API should support download observation.

Conceptually:

download.started
download.progress
download.completed
download.failed

Consumers may request:

wait_for_download()

or inspect active downloads.

---

35. Download Security

Downloads must not automatically grant arbitrary filesystem access to automation callers.

The system should separate:

Browser downloaded file

from:

Caller can access file

This distinction becomes especially important for remote agents.

---

36. Frames

The API should support frame discovery and interaction.

Conceptually:

Page
 ├── Main Frame
 ├── Frame A
 └── Frame B

Operations should be able to target:

frame_id

or resolve frames through supported locators.

---

37. Dialogs

Browser dialogs should be observable.

Examples:

alert
confirm
prompt
beforeunload

Events:

dialog.opened
dialog.closed

Consumers should be able to:

accept()
dismiss()
provide_input()

---

38. Browser Events

The Automation API should expose normalized events.

Examples:

page.created
page.closed
page.url_changed
page.title_changed
navigation.started
navigation.completed
dialog.opened
download.started
download.completed
console.message
page.error

Not every engine will expose identical underlying events.

The Keres adapter should normalize where possible.

---

39. Console and Errors

Keres should expose browser-side diagnostic events.

Examples:

console.log
console.warn
console.error
page.error
uncaught.exception

These should be available to debugging and automation consumers.

---

40. Network Observation

Stage 10 should expose network observation where supported.

Examples:

request.started
request.completed
request.failed
response.received

The API should distinguish observation from network configuration.

Network configuration belongs to Stage 8.

---

41. Network Interception

Network interception may be supported where the selected engine provides reliable capabilities.

Possible operations:

block request
modify request
modify response
continue request
abort request

However, interception should be capability-based.

If an engine does not safely support a feature:

CAPABILITY_UNSUPPORTED

should be returned rather than silently doing something different.

---

42. Browser Context

Where engine semantics require a context abstraction, Keres may expose a Keres-level context.

Session
  ↓
Context
  ↓
Pages

However, the architecture should not force Chromium's terminology onto Gecko.

Keres should use its own conceptual model.

---

43. Capability System

Automation features should be capability-aware.

Example:

Automation Capabilities

Navigation          ✓
Screenshots         ✓
JavaScript          ✓
Downloads           ✓
Network Events      ✓
Request Intercept   ✓
BiDi                ✗

Consumers can inspect capabilities before attempting advanced operations.

---

44. Capability Negotiation

The flow should be:

Caller
  ↓
Check Capability
  ↓
Supported?
 ┌───────┴───────┐
 ▼               ▼
Yes              No
 ↓                ↓
Execute          Return
                 structured
                 error

This is preferable to silently falling back to incompatible behavior.

---

45. Engine Adapters

The Automation API should use engine adapters.

Automation API
       │
       ▼
Automation Adapter
   ┌───┴────┐
   ▼        ▼
Chromium   Gecko
 Adapter   Adapter
   │        │
  CDP      BiDi

The adapters translate Keres operations into engine-specific commands.

---

46. Chromium Adapter

The Chromium adapter may internally use:

CDP

and other appropriate Chromium mechanisms.

But the rest of Keres should never need to depend directly on CDP.

For example:

Keres:
page.click(locator)

may internally become:

Chromium
 ↓
CDP
 ↓
DOM / Input

The CDP details remain hidden.

---

47. Gecko Adapter

The Gecko adapter may internally use:

WebDriver BiDi

or another supported Gecko mechanism.

The public operation remains:

page.click(locator)

rather than:

bidi.click(...)

---

48. Automation Normalization

Different engines may return slightly different information.

Keres should normalize common concepts.

For example:

Chromium response
       ↓
Normalizer
       ↓
Keres NavigationResult
       ↑
Normalizer
       ↑
Gecko response

Normalization should not invent information that the engine does not provide.

---

49. Unsupported Operations

If an operation is unavailable:

CAPABILITY_UNSUPPORTED

should include:

operation
engine
capability
reason

Example:

This operation is not supported by the selected browser engine.

The system must not silently switch engines.

---

50. Automation Permissions

Automation permissions should be explicit.

Example:

Automation Permissions

Navigation       ✓
Interaction      ✓
Screenshots      ✓
JavaScript       ✗
Cookies          ✗
Downloads        ✓
Network          ✗

This will become particularly important when AI agents begin controlling sessions.

---

51. Human vs Agent Permissions

The API should not assume that all callers are equal.

Possible caller types:

Desktop User
CLI User
API Client
Agent
Scheduled Task
System

Each can receive different capabilities.

For example:

Human
→ full browser interaction

Agent
→ navigation + interaction + snapshots

Untrusted automation
→ navigation only

---

52. Automation Context Security

Every automation request should contain enough context to establish:

Who?
Which profile?
Which session?
Which page?
Which operation?
Which permissions?

Conceptually:

AutomationRequest
├── caller
├── profile_id
├── session_id
├── page_id
├── action
└── parameters

---

53. Action Pipeline

Every operation should pass through a consistent pipeline.

Request
  ↓
Authentication
  ↓
Session Validation
  ↓
Ownership Check
  ↓
Permission Check
  ↓
Capability Check
  ↓
Input Validation
  ↓
Execution
  ↓
Result Normalization
  ↓
Event / Audit
  ↓
Response

This pipeline becomes extremely important once AI agents are introduced.

---

54. Action Cancellation Pipeline

Caller
  ↓
Action
  ↓
Running
  ↓
Cancellation Request
  ↓
Permission / Ownership Validation
  ↓
Engine Adapter
  ↓
Browser
  ↓
Cancelled

Cancellation should return a deterministic result.

---

55. Action Timeouts

Timeouts should be enforced by Keres rather than relying entirely on browser-engine behavior.

Action
  ↓
Timer
  ↓
Engine Operation

When timeout occurs:

Action Timeout
   ↓
Cancel
   ↓
Cleanup
   ↓
Return

---

56. Error Architecture

Automation errors should use Keres-owned categories.

Examples:

INVALID_URL
NAVIGATION_TIMEOUT
NAVIGATION_FAILED
ELEMENT_NOT_FOUND
ELEMENT_NOT_INTERACTABLE
ACTION_TIMEOUT
ACTION_CANCELLED
SCRIPT_ERROR
SCRIPT_TIMEOUT
PAGE_CLOSED
SESSION_CLOSED
CAPABILITY_UNSUPPORTED
PERMISSION_DENIED
ENGINE_ERROR

Engine-specific errors may be retained internally for diagnostics.

---

57. Error Response

Conceptually:

{
  "code": "ELEMENT_NOT_FOUND",
  "message": "The requested element could not be found.",
  "action_id": "action_123",
  "session_id": "session_456",
  "page_id": "page_789"
}

Sensitive information should not be included.

---

58. Automation Logging

Each meaningful operation should generate structured telemetry.

Example:

automation.action.started
automation.action.completed
automation.action.failed
automation.action.cancelled

Metadata may include:

action_id
session_id
page_id
operation
duration
result_status

Do not automatically log:

password
cookie values
tokens
secret data

---

59. Audit Boundary

Stage 10 should emit enough structured information for the later Audit Architecture.

The Automation API itself should not become the complete audit system.

It should produce events such as:

automation.action.completed
automation.action.failed
automation.permission.denied

The Audit layer can consume them later.

---

60. Agent Readiness

The Automation API is intentionally designed to become the tool layer underneath Keres agents.

The future architecture becomes:

Agent
   ↓
Agent Runtime
   ↓
Tool
   ↓
Automation API
   ↓
Session
   ↓
Browser

An agent should not directly operate CDP or BiDi.

---

61. Native MCP Readiness

Stage 11 will expose many Automation API operations through MCP.

For example:

MCP Tool
  ↓
browser.navigate
  ↓
Keres Automation API
  ↓
Session

or:

MCP Tool
  ↓
browser.click
  ↓
Keres Automation API
  ↓
Session

This means the MCP layer becomes a transport/tool interface rather than another browser automation implementation.

---

62. Playwright Readiness

Stage 12 can later map Playwright concepts onto Keres.

Playwright
     ↓
Compatibility Adapter
     ↓
Keres Automation API
     ↓
Session

Therefore Playwright compatibility does not need to become part of the core architecture.

---

63. Desktop UX Readiness

The desktop application can consume the same API.

Keres Desktop
      ↓
Automation API
      ↓
Session
      ↓
Browser

This allows the UI to perform operations using the same infrastructure as agents.

That prevents the desktop application and AI system from developing separate browser-control implementations.

---

64. CLI Readiness

The CLI can expose automation later.

Example:

keres page navigate <page> <url>

keres page screenshot <page>

keres page snapshot <page>

These should call the same Automation API.

---

65. Remote Client Readiness

Future remote clients can use:

PWA
CLI
API
Agent
Desktop

while the underlying architecture remains:

Remote Client
      ↓
Authenticated API
      ↓
Automation API
      ↓
Session
      ↓
Runtime

The browser itself remains local to the runtime host.

---

66. Data Model

The core objects should conceptually be:

AutomationContext
Action
Locator
NavigationResult
Snapshot
Screenshot
Download
Dialog
Capability
AutomationError

These should be Keres-owned domain objects.

---

67. Example Automation Flow

A basic automation task:

Open page
   ↓
Navigate
   ↓
Wait for page
   ↓
Find element
   ↓
Fill form
   ↓
Click button
   ↓
Wait for navigation
   ↓
Take snapshot
   ↓
Return result

Internally:

Agent / User
      ↓
Automation API
      ↓
Session
      ↓
Page
      ↓
Automation Adapter
      ↓
Chromium / Gecko

---

68. Example Agent Flow

Later, an agent may receive a task:

"Open the pricing page and tell me the current enterprise price."

The agent should use:

browser.navigate
browser.snapshot
browser.locator
browser.get_text

through Keres.

It should not need to know:

CDP
BiDi
Chromium target IDs
Gecko browsing contexts

---

69. Example Human Flow

A human user may interact through the desktop UI:

User clicks link
      ↓
Desktop UX
      ↓
Automation API
      ↓
Session
      ↓
Browser

The exact same browser infrastructure is used.

This is an important architectural property.

---

70. Browser Control as a Shared Primitive

Keres should treat browser control as a platform primitive.

                 Browser Control
                       │
        ┌──────────────┼──────────────┐
        ▼              ▼              ▼
      Human          Agent           CLI
        │              │              │
        └──────────────┼──────────────┘
                       ▼
                Automation API
                       │
                     Session
                       │
                     Browser

This avoids building separate automation systems for every interface.

---

71. Testing Strategy

Unit Tests

Test:

- Locator parsing
- URL validation
- Timeout handling
- Action state
- Error normalization
- Permission checks
- Capability checks
- Cancellation

Chromium Integration Tests

Test:

- Navigation
- Click
- Fill
- Keyboard
- Screenshots
- Snapshots
- JavaScript
- Cookies
- Storage
- Downloads
- Frames
- Dialogs
- Network events

Gecko Integration Tests

Run the equivalent compatibility suite.

Cross-Engine Tests

The same high-level operation should produce equivalent expected behavior across supported engines.

Example:

Keres Test
    │
    ├── Chromium
    │
    └── Gecko

---

72. Compatibility Matrix

Keres should maintain a capability matrix.

Capability| Chromium| Gecko
Navigation| ✓| ✓
Click| ✓| ✓
Fill| ✓| ✓
Keyboard| ✓| ✓
Screenshot| ✓| ✓
Snapshot| ✓| ✓
JavaScript| ✓| ✓
Cookies| ✓| ✓
Storage| ✓| ✓
Downloads| ✓| ✓
Frames| ✓| ✓
Dialogs| ✓| ✓
Network Events| ✓| ✓
Network Interception| Capability-dependent| Capability-dependent

The matrix should be generated from actual tests where practical rather than manually claiming support.

---

73. Performance

The Automation API should minimize unnecessary communication.

Bad:

Agent
 ↓
API
 ↓
Engine
 ↓
API
 ↓
Agent

for every tiny browser property.

Where appropriate, Keres should support batched operations.

Example:

snapshot()

can return multiple useful properties in one operation.

---

74. Batch Operations

The API may support:

batch([
  navigate(...),
  wait_for(...),
  click(...)
])

However, batching must preserve:

- Ordering
- Cancellation
- Permissions
- Errors
- Action IDs
- Observability

Batching should not become an alternative execution engine.

---

75. Idempotency

Where practical, operations should define whether they are idempotent.

Examples:

reload()

is not necessarily idempotent.

get_text()

is read-only.

set_storage()

may be deterministic.

This matters for retries and agent recovery.

---

76. Retry Policy

Keres should not blindly retry browser actions.

For example:

Click failed

does not automatically mean:

Click again

Retries should be operation-aware.

Potential retryable conditions:

transport interruption
temporary engine communication failure

Potentially non-retryable:

element not found
permission denied
invalid URL
unsupported capability

---

77. Security Requirements

The Automation API must enforce:

- Session authorization
- Profile isolation
- Permission checks
- Capability checks
- Input validation
- URL validation
- JavaScript restrictions
- Cookie access controls
- Download access controls
- Screenshot access controls
- Secret redaction
- Cancellation authorization

No automation request should bypass the Session and authorization boundaries.

---

78. URL Security

Navigation should validate URLs before execution.

The system should be aware of dangerous schemes and local-resource access.

For example:

javascript:
file:
data:

should not automatically receive the same trust level as:

https:
http:

Policies can determine what is allowed.

---

79. File Access

Browser automation should not automatically imply filesystem access.

The separation should remain:

Browser
   ↓
Download
   ↓
Keres-controlled file
   ↓
Permission
   ↓
Caller

This becomes especially important for remote and AI-controlled sessions.

---

80. Secret Protection

Automation APIs must never expose:

- Proxy passwords
- Authentication tokens
- Stored credentials
- Private encryption keys
- Internal secrets

unless an explicitly authorized security operation requires access.

Even JavaScript evaluation must not provide an unintended path to Keres secrets.

---

81. Observability

Automation operations should be measurable.

Useful metrics include:

automation_actions_total
automation_action_duration
automation_action_failures
automation_timeouts
automation_cancellations
navigation_duration
snapshot_duration
screenshot_duration

Metrics should be scoped by:

engine
operation
session

without recording sensitive content.

---

82. Stage 10 Exit Criteria

Stage 10 is complete when:

- Keres exposes an engine-independent Automation API.
- Navigation works through the API.
- Page targeting works.
- Locators work.
- Click and interaction operations work.
- Keyboard operations work.
- Mouse operations work.
- Waiting works.
- Timeouts work.
- Cancellation works.
- Screenshots work.
- Page snapshots work.
- JavaScript evaluation works with permission controls.
- Cookie operations work with permission controls.
- Storage operations work.
- Downloads can be observed safely.
- Frames are supported.
- Browser dialogs are supported.
- Browser events are normalized.
- Network observation is available where supported.
- Capabilities are exposed.
- Unsupported capabilities fail explicitly.
- Chromium and Gecko use separate internal adapters.
- Consumers do not need to know CDP or BiDi.
- Automation errors are normalized.
- Automation actions are observable.
- Desktop can consume the API.
- CLI can consume the API.
- Native MCP can consume the API in Stage 11.
- AI agents can eventually consume the API without direct engine access.
- Automated cross-engine tests exist.

---

83. Final Architecture

After Stage 10, the core Keres architecture becomes:

                         Keres
                           │
                 ┌─────────┴─────────┐
                 │                   │
              Profiles            Runtime
                 │                   │
                 └─────────┬─────────┘
                           │
                        Session
                           │
                    Automation API
                           │
                 ┌─────────┴─────────┐
                 │                   │
          Chromium Adapter      Gecko Adapter
                 │                   │
                CDP                 BiDi
                 │                   │
                 ▼                   ▼
             Chromium             Gecko

And the future consumer architecture becomes:

                   Keres Automation
                          │
        ┌─────────────────┼─────────────────┐
        │                 │                 │
      Desktop            MCP              CLI
        │                 │                 │
        │                 ▼                 │
        │              Agent               │
        │                 │                 │
        └─────────────────┼─────────────────┘
                          ▼
                   Automation API
                          │
                       Session
                          │
                       Browser

The critical rule is:

«There should be exactly one core browser-control system in Keres.»

Humans, agents, MCP, CLI, PWA, and future integrations should consume that system rather than each creating their own way of controlling Chromium or Gecko.

This keeps Keres simple internally while allowing the product to become much more powerful externally.