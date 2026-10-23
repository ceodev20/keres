````markdown
# Keres Browser — Playwright

**Version:** 1.1  
**Status:** Implemented  
**Date:** August 2026

---

> **Stage 12 status (2026-08):** Playwright compatibility is implemented as the
> **Automation Gateway** (`src-tauri/src/gateway/`) plus the dependency-free
> client package **`@keres/playwright`** (`compatibility/playwright/`). The
> gateway is a loopback WebSocket surface over the Stage 10 Automation API,
> authorized by the same user-chosen access preset as MCP and gated by a
> keyring-scoped bearer token (upgrade header or first-frame auth). Raw CDP/BiDi
> endpoints ship only as a default-off Developer-access disclosure with an
> explicit bypass warning — they are an escape hatch, never the compatibility
> layer. Stable contract: `api/PLAYWRIGHT_API.md`; decision record:
> `decisions/ADR-012-playwright-compatibility.md`. Chromium, Gecko, and Camoufox
> are covered by the single engine-neutral adapter; unsupported cells fail with
> typed errors naming the engine. No undetectability claims are made anywhere.

---

## 1. Purpose

PLAYWRIGHT.md defines how Keres can support Playwright without making Playwright a core dependency of Keres.

Keres' native automation stack remains:

```text
MCP
 ↓
Keres Automation API
 ↓
Engine Adapter
 ├── Chromium → CDP
 └── Gecko → BiDi
```
````

Playwright is an optional compatibility layer.

---

## 2. Core Principle

> Playwright compatibility should extend Keres, not define Keres.

Keres must remain usable without installing:

- Node.js
- Playwright
- Playwright browsers
- Puppeteer
- External browser drivers

---

## 3. Why Support Playwright

Playwright provides:

- Large developer ecosystem
- Familiar browser automation API
- Existing automation workflows
- Testing integrations
- Developer tooling
- Third-party automation compatibility

Supporting Playwright gives developers an additional way to use Keres without making it mandatory for normal users.

---

## 4. Architecture

```text
                    Keres
                      │
              Automation API
                      │
             ┌────────┴────────┐
             │                 │
        Native MCP        Compatibility
             │                 │
             │             Playwright
             │                 │
             └────────┬────────┘
                      │
               Keres Session
                      │
             ┌────────┴────────┐
             │                 │
          Chromium           Gecko
             │                 │
            CDP               BiDi
```

### 4.1 Two Playwright surfaces (Stage 12B)

Keres exposes Playwright compatibility two ways, and they are different
things:

```text
                     ┌──────────────────────────────────────┐
stock playwright ───▶│ Playwright protocol server           │
client               │ (src-tauri/src/playwright_protocol/) │
                     └───────────────┬──────────────────────┘
                                     │ AutomationOperation
@keres/playwright ──▶ Keres gateway ─┤
keres-playwright    ──▶ (KERES_GATEWAY_V1) │
                                     ▼
                              Automation API
```

- The **Playwright protocol server** speaks Playwright's own wire protocol
  (Apache-2.0). A stock `playwright`, `playwright-python`, `playwright-java`,
  `playwright-dotnet`, or `@playwright/test` client connects directly. This
  is the *compatibility* surface.
- The **Keres gateway** speaks `KERES_GATEWAY_V1` and serves the Keres-native
  clients (`@keres/playwright`, `keres-playwright`). This is the
  *convenience* surface.

Both sit above the same Automation API, so both inherit the same permissions,
capability honesty, cancellation, and audit. Neither is a dependency of the
other, and neither is a build dependency of Keres itself.

**Why the protocol server exists.** Playwright's client library is a thin RPC
facade: the selector language, strict mode, actionability, and every DOM
assertion live *server-side*. A client that mirrors Playwright's method names
can therefore never be 100% compatible — it would have to re-implement
Playwright's server in every client language. Implementing the protocol gives
Keres users the whole Playwright ecosystem, not a lookalike of it. See
`decisions/ADR-045-playwright-protocol-server.md`.

---

## 5. Native vs Compatibility

### Native

```text
AI Agent
 ↓
Keres MCP
 ↓
Keres Automation
 ↓
Browser
```

### Playwright

```text
Developer
 ↓
Playwright
 ↓
Keres Compatibility Layer
 ↓
Keres Session
 ↓
Browser
```

Both paths ultimately use the same browser runtime.

---

## 6. Playwright Must Not Control Engines Directly

Playwright integrations must not bypass:

- Profile isolation
- Keres permissions
- Runtime lifecycle
- Network policies
- Security controls
- Session management

The compatibility layer remains inside Keres' architecture.

---

## 7. Supported Use Cases

Playwright compatibility should target:

### Testing

```text
Playwright
 ↓
Keres Profile
 ↓
Website Testing
```

### Developer Automation

```text
Playwright Script
 ↓
Keres
 ↓
Browser
```

### Existing Workflows

Existing Playwright projects may use Keres without replacing their automation logic.

---

## 8. Connection Model

A developer should be able to connect Playwright to an active Keres session through a supported connection mechanism.

Conceptually:

```text
Keres
 ↓
Launch Profile
 ↓
Expose Compatibility Endpoint
 ↓
Playwright Connects
```

The exact transport depends on the supported Playwright integration strategy.

---

## 9. No Manual Browser Configuration

For normal users:

```text
Create Profile
 ↓
Launch
 ↓
Connect Application
```

Keres handles:

- Browser binary
- Profile directory
- Browser process
- Automation endpoint
- Session lifecycle

Users should not need to manually locate browser executables.

---

## 10. Developer Experience

A future integration should aim for a simple experience such as:

```text
Keres
 ↓
Developer Mode
 ↓
Playwright Connection
 ↓
Copy Connection Details
```

Advanced users may access connection information manually.

---

## 11. Profile Selection

Playwright sessions must explicitly identify the Keres profile they are allowed to control.

Conceptually:

```text
profile_id
     ↓
Keres Session
     ↓
Playwright
```

A Playwright connection must not automatically gain access to all profiles.

---

## 12. Session Isolation

Each Playwright session maps to one Keres browser session.

```text
Playwright A
    ↓
Session A
    ↓
Profile A

Playwright B
    ↓
Session B
    ↓
Profile B
```

Cross-session state sharing is prohibited unless explicitly implemented.

---

## 13. Context Handling

Playwright uses browser contexts extensively.

Keres should map Playwright contexts carefully to its own isolation model.

The default rule is:

> A Playwright browser context must never accidentally merge persistent Keres profile state with another profile.

---

## 14. Persistent Profiles

Keres profiles are persistent browser identities.

Playwright's temporary contexts must not modify persistent profile data unless explicitly authorized.

```text
Keres Persistent Profile
        │
        ├── Cookies
        ├── Storage
        └── Session State
```

---

## 15. Browser Lifecycle

Keres remains responsible for:

```text
Launch
Process Monitoring
Crash Detection
Shutdown
Cleanup
```

Playwright should not independently terminate a shared Keres runtime without authorization.

---

## 16. Navigation

Playwright navigation maps to the Keres Automation API.

```text
Playwright
   ↓
goto()
   ↓
Keres Navigation API
   ↓
Engine Adapter
```

---

## 17. Locators

Playwright locator operations should map to the common Keres element model where possible.

Supported concepts may include:

```text
CSS
XPath
Text
Role
Label
Test ID
```

The compatibility layer should preserve Playwright semantics where practical.

---

## 18. Actions

Common operations should map to Keres:

```text
click
fill
type
press
hover
check
select
scroll
```

Unsupported operations must return clear errors.

---

## 19. Assertions

Assertions such as:

```text
expect(locator).toBeVisible()
expect(page).toHaveURL()
```

remain Playwright responsibilities.

Keres provides browser state and automation capabilities.

---

## 20. Screenshots

Playwright screenshot operations may use the Keres screenshot implementation.

```text
Playwright
 ↓
Screenshot Request
 ↓
Keres
 ↓
CDP / BiDi
```

---

## 21. Network

Playwright network APIs may be supported where they map cleanly to Keres capabilities.

Examples:

```text
Request
Response
Route
Abort
Continue
```

Network capabilities are engine/provider dependent.

---

## 22. Downloads

Playwright download workflows may map to Keres download management.

Keres remains responsible for:

- Download permissions
- File locations
- Security checks
- Profile isolation

---

## 23. Cookies

Playwright cookie APIs may be supported through the Keres profile/session abstraction.

Access remains subject to Keres permissions.

---

## 24. JavaScript

Playwright's:

```text
page.evaluate()
```

maps to Keres' privileged script execution capability.

This operation must remain subject to Keres security controls.

---

## 25. Authentication State

Playwright authentication-state workflows must not bypass Keres profile storage.

For example:

```text
storageState()
```

must respect Keres profile permissions and security policies.

---

## 26. Extensions

Playwright extension support depends on the active Keres engine and provider.

Keres should expose actual capabilities rather than claiming universal compatibility.

---

## 27. Chromium Support

Chromium is expected to provide the strongest Playwright compatibility.

```text
Playwright
 ↓
Keres Chromium Adapter
 ↓
CDP
 ↓
Chromium
```

---

## 28. Gecko Support

Gecko compatibility may be more limited.

```text
Playwright
 ↓
Keres Gecko Compatibility
 ↓
BiDi
 ↓
Gecko
```

Only supported Playwright features should be exposed.

---

## 29. Capability Matrix

Keres should maintain a runtime capability matrix:

```text
Feature              Chromium    Gecko
----------------------------------------
Navigation              ✓          ✓
Click                   ✓          ✓
Fill                    ✓          ✓
Keyboard                ✓          ✓
Screenshot              ✓          ✓
DOM                     ✓          ✓
Cookies                 ✓          ✓
Downloads               ✓          ✓
Network                 ✓          △
Extensions              ✓          △
Advanced Evaluation     ✓          ✓
```

`△` means provider/version dependent.

---

## 30. Playwright Version Compatibility

Keres should explicitly test supported Playwright versions.

```text
Playwright Version
        ↓
Compatibility Layer
        ↓
Supported?
```

Unsupported versions should produce a clear compatibility error.

---

## 31. Version Independence

Keres must avoid coupling its internal architecture to Playwright's internal implementation.

The compatibility layer should communicate through stable interfaces.

---

## 32. Optional Package

Keres may provide an optional developer package:

```text
@keres/playwright
```

The package should contain only compatibility code and types.

It must not contain the Keres browser runtime.

---

## 33. Installation

Possible developer experience:

```text
npm install @keres/playwright
```

The package connects to an installed Keres application/runtime.

Normal Keres users do not need this package.

---

## 34. Configuration

Prefer:

```text
Keres
 ↓
Developer Mode
 ↓
Playwright Integration
```

over manually configuring:

- Ports
- WebSocket URLs
- Browser paths
- Profile directories

Advanced developers may still configure these explicitly.

---

## 35. Example Concept

Conceptually:

```typescript
import { chromium } from "@keres/playwright";

const browser = await chromium.connect({
  profile: "profile-id",
});

const page = await browser.newPage();

await page.goto("https://example.com");

console.log(await page.title());

await browser.close();
```

The exact API is not final and must follow the compatibility implementation.

---

## 36. Existing Playwright Projects

The goal is to allow existing automation projects to migrate with minimal changes.

```text
Existing Playwright
        ↓
Change connection/runtime
        ↓
Keres
```

The core test or automation logic should remain reusable where compatible.

---

## 37. Playwright MCP vs Keres MCP

Keres should not require Playwright MCP.

### Playwright MCP

```text
AI Agent
 ↓
Playwright MCP
 ↓
Playwright
 ↓
Browser
```

### Keres Native MCP

```text
AI Agent
 ↓
Keres MCP
 ↓
Keres Automation
 ↓
Browser
```

Keres-native MCP is the preferred architecture.

---

## 38. Why Both Exist

### Keres MCP

Best for:

- AI agents
- No-code users
- Native integration
- Simple setup

### Playwright

Best for:

- Developers
- Testing
- Existing automation code
- Custom automation systems

---

## 39. Security Boundary

Playwright connections must pass through Keres security controls.

```text
Playwright
     ↓
Authentication
     ↓
Profile Permission
     ↓
Session Permission
     ↓
Keres Automation
```

A developer connection must not automatically access protected profiles.

---

## 40. Remote Connections

Remote Playwright connections should not expose raw browser debugging endpoints publicly.

Preferred:

```text
Remote Developer
       ↓
Authenticated Keres API
       ↓
Keres Session
```

Direct public CDP/BiDi exposure is disabled by default.

---

## 41. Logging

Playwright compatibility logs should include:

```text
Connection
Profile
Session
Operation
Duration
Result
Error
```

Never log:

- Passwords
- Cookies
- Tokens
- Proxy credentials
- Sensitive page content

---

## 42. Errors

Keres should translate internal errors into useful Playwright-compatible errors where possible.

Example:

```text
Profile not found
Session closed
Capability unavailable
Permission denied
Browser crashed
Timeout
```

---

## 43. Timeouts

Keres should respect Playwright timeout configuration where practical.

Keres must still maintain internal safety timeouts.

---

## 44. Cancellation

When Playwright cancels an operation:

```text
Playwright
 ↓
Keres
 ↓
Cancel Operation
 ↓
Cleanup
```

Cancellation must not terminate unrelated sessions.

---

## 45. Performance

The compatibility layer should minimize additional overhead.

Avoid:

- Unnecessary protocol translation
- Duplicate DOM serialization
- Duplicate screenshots
- Repeated session discovery
- Excessive IPC

---

## 46. Testing

The Playwright compatibility layer must include:

### API Tests

- Browser connection
- Page creation
- Navigation
- Locators
- Actions
- Screenshots

### Profile Tests

- Profile selection
- Profile isolation
- Persistent state

### Runtime Tests

- Browser launch
- Browser crash
- Reconnection
- Shutdown

### Compatibility Tests

- Supported Playwright versions
- Chromium provider versions
- Gecko provider versions

---

## 47. Contract Testing

Keres should maintain a Playwright compatibility test suite.

```text
Playwright Contract
        ↓
Keres Compatibility Layer
        ↓
Chromium
        +
Gecko
```

New engine/provider releases must pass the contract before release.

---

## 48. Repository Structure

```text
compatibility/
└── playwright/
    ├── adapter/
    ├── connection/
    ├── browser/
    ├── contexts/
    ├── pages/
    ├── locators/
    ├── input/
    ├── network/
    ├── downloads/
    ├── screenshots/
    ├── errors/
    ├── capabilities/
    └── tests/
```

Exact structure may evolve.

---

## 49. Responsibility Boundaries

### Playwright Compatibility Layer

Owns:

- Playwright-facing API
- Compatibility translation
- Playwright-specific semantics

### Automation Manager

Owns:

- Engine-neutral browser operations
- Sessions
- Permissions

### Engine Adapters

Own:

- CDP
- BiDi
- Engine-specific implementation

### Engine Manager

Owns:

- Browser processes
- Runtime lifecycle

---

## 50. What Playwright Must Not Own

Playwright must not own:

- Profile management
- Fingerprint configuration
- Keres runtime lifecycle
- MCP
- Security policy
- User interface
- Billing
- Cloud synchronization

---

## 51. Architectural Goal

> **Playwright should be an optional compatibility interface that lets developers reuse familiar automation code while Keres remains the owner of the browser runtime, profiles, security, and engine abstraction.**

Priority:

1. Native Keres automation remains primary.
2. Playwright remains optional.
3. No mandatory Node.js dependency for Keres.
4. No manual browser installation.
5. Profile isolation is preserved.
6. Keres security policies always apply.
7. Chromium receives first-class compatibility.
8. Gecko receives capability-based compatibility.
9. Playwright versions are explicitly tested.
10. The compatibility layer remains replaceable.

> **Keres owns the browser. Playwright is simply another way to drive it.**

```

```
