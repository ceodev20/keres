Below is the **initial authoritative `AGENTS.md`** for Keres Browser. It is written specifically for AI coding agents and establishes the rules they must follow throughout the project.

````markdown
# Keres Browser — AGENTS.md

**Project:** Keres Browser  
**Document Version:** 1.0  
**Status:** Authoritative  
**Last Updated:** August 2026

---

# 1. Purpose

This document defines the rules, principles, architecture constraints, development workflow, and behavioral expectations that all AI coding agents must follow when working on Keres Browser.

`AGENTS.md` is an authoritative development instruction document.

Before modifying the codebase, an AI agent MUST:

1. Read this file.
2. Read the relevant project documentation.
3. Identify the current implementation stage.
4. Understand the architectural boundaries relevant to the requested change.
5. Make the smallest correct change required.
6. Run the appropriate tests and validation.
7. Never silently introduce architectural changes.

If another document conflicts with this file, follow the higher-level project documentation and established Architecture Decision Records (ADRs), and flag the conflict rather than silently choosing an interpretation.

---

# 2. What Keres Browser Is

Keres Browser is a local-first browser runtime platform designed to provide users with simple management of isolated browser environments and powerful browser automation.

Keres combines:

- Desktop browser management
- Isolated persistent browser profiles
- Chromium-based runtime
- Gecko-based runtime
- Browser automation
- Developer APIs
- Native MCP integration
- AI-agent browser control
- Local-first storage
- Per-profile network configuration
- Privacy-oriented browser configuration
- Diagnostics and runtime management

The core product principle is:

> **Simple on the surface. Powerful underneath.**

Keres should hide unnecessary technical complexity from users while preserving deep control for advanced users and developers.

---

# 3. Product Philosophy

## 3.1 Choose, Don't Configure

This is one of Keres' primary UX principles.

Whenever possible, users should make a meaningful choice instead of manually configuring low-level parameters.

Prefer:

```text
Environment
[ Private ]
```
````

over exposing dozens of technical fields.

Prefer:

```text
Automation
[ Playwright-compatible ]
```

over requiring users to configure protocol endpoints manually.

Prefer:

```text
Network
[ SOCKS5 Proxy ]
```

over forcing users to understand implementation-specific networking parameters.

Advanced configuration may exist, but it must be progressively disclosed.

---

## 3.2 Simple by Default

The default experience must be understandable to a non-technical professional.

Users should be able to:

1. Create a profile.
2. Choose an environment.
3. Choose an engine if necessary.
4. Launch it.
5. Browse.

AI integration should also require minimal configuration.

---

## 3.3 Power Without Unnecessary Complexity

Advanced users must be able to access deeper functionality.

However:

> Advanced functionality must not make the default interface complicated.

Use progressive disclosure.

Example:

```text
Basic
├── Engine
├── Environment
├── Network
└── Automation

Advanced
├── Browser runtime
├── Developer access
├── Protocols
├── Diagnostics
└── Expert settings
```

Do not expose internal implementation details unless they are useful to the user.

---

# 4. Product Positioning

Keres should primarily be described as:

> **Web browser, profile management, and automation software.**

Do not make claims that Keres provides guaranteed invisibility, guaranteed bypassing of third-party security systems, or guaranteed avoidance of detection.

The implementation may contain sophisticated privacy and browser-environment capabilities, but product claims must remain technically defensible.

Avoid unnecessarily framing legitimate browser functionality around bypassing specific websites' security controls.

---

# 5. Core Architecture

The intended high-level architecture is:

```text
                        KERES
                          │
              ┌───────────┴───────────┐
              │                       │
         Desktop UI              Runtime Core
       Tauri + React                  Rust
              │                       │
              └───────────┬───────────┘
                          │
                   Profile System
                          │
                 Browser Runtime Layer
                          │
             ┌────────────┴────────────┐
             │                         │
        Chromium Runtime          Gecko Runtime
             │                         │
             └────────────┬────────────┘
                          │
                  Automation Layer
                          │
             ┌────────────┴────────────┐
             │                         │
           CDP                       BiDi
             │                         │
             └────────────┬────────────┘
                          │
                   Keres Automation API
                          │
                      MCP Gateway
                          │
                    AI / Applications
```

This architecture must remain modular.

---

# 6. Technology Stack

The intended primary stack is:

## Desktop

- Tauri
- Rust

## Frontend

- React
- TypeScript
- Tailwind CSS where appropriate

## Browser Engines

- Chromium-based custom runtime
- Gecko-based custom runtime

## Automation

- CDP
- WebDriver BiDi
- Playwright compatibility
- Keres internal automation abstraction

## AI Integration

- Model Context Protocol (MCP)

## Storage

Use an appropriate local persistence architecture determined by the architecture documentation.

Do not introduce a cloud database simply because it is convenient.

Keres is local-first.

---

# 7. Local-First Principle

Keres must work without requiring a cloud backend for its core functionality.

The following should work locally:

- Creating profiles
- Managing profiles
- Launching browsers
- Browser persistence
- Browser automation
- MCP access
- Local diagnostics
- Local configuration
- Local profile storage

Optional cloud functionality may be introduced later.

Cloud functionality must never become an implicit dependency of the core runtime unless explicitly approved through an architectural decision.

---

# 8. Browser Engine Abstraction

Chromium and Gecko must be treated as implementations of a common browser-engine abstraction.

Do NOT allow Chromium-specific assumptions to spread throughout the application.

Prefer:

```rust
trait BrowserEngine {
    // lifecycle and capability contract
}
```

with implementations conceptually equivalent to:

```text
ChromiumEngine
GeckoEngine
```

The exact implementation may differ.

The important architectural requirement is:

```text
Profile
   ↓
Browser Engine Interface
   ├── Chromium
   └── Gecko
```

rather than:

```text
Profile
   ↓
Chromium-specific code everywhere
```

---

# 9. Browser Runtime Isolation

Each browser profile must have strong logical and filesystem isolation.

A profile may contain:

```text
Profile
├── Browser state
├── Cookies
├── Local storage
├── Session data
├── Extensions
├── Preferences
├── Network configuration
└── Environment configuration
```

Profile data must not accidentally leak between profiles.

Do not reuse a profile's user-data directory for another profile.

Do not use global mutable state for profile-specific configuration.

Do not introduce shared storage unless explicitly required and documented.

---

# 10. Profile Architecture

A profile is a persistent browser environment.

Conceptually:

```text
Profile
├── ID
├── Name
├── Engine
├── Environment
├── Network configuration
├── Browser configuration
├── Storage location
├── Extensions
├── Permissions
└── Runtime state
```

The exact schema belongs in:

```text
architecture/PROFILE_ARCHITECTURE.md
```

Do not invent a second profile model in another subsystem.

There must be one authoritative profile representation.

---

# 11. Runtime Lifecycle

Browser processes must be managed through the Keres runtime.

Conceptually:

```text
Created
   ↓
Ready
   ↓
Starting
   ↓
Running
   ↓
Stopping
   ↓
Stopped
```

Failure states must be explicitly represented.

The runtime must be capable of handling:

- Failed launches
- Crashes
- Unexpected process termination
- Startup timeouts
- Port conflicts
- Invalid profile configuration
- Missing runtime binaries
- Engine incompatibility

Never assume that a spawned process successfully started simply because the OS accepted the spawn request.

---

# 12. Process Management

Browser processes are external runtime processes and must be treated as unreliable resources.

The runtime must:

- Track process ownership.
- Track process lifecycle.
- Avoid orphaned processes.
- Clean up resources.
- Handle abnormal termination.
- Prevent accidental cross-profile attachment.
- Avoid arbitrary process killing.
- Validate that a process belongs to the expected Keres session before controlling it.

Process management must remain in the Rust runtime rather than being implemented ad hoc inside React.

---

# 13. Frontend Responsibilities

React/Tauri frontend code is responsible primarily for:

- Presentation
- User interaction
- State visualization
- Form handling
- User-friendly configuration
- Runtime status
- Profile management UI

The frontend must NOT directly manage browser processes.

Avoid putting runtime/business logic into React components.

Prefer:

```text
React UI
   ↓
Tauri Command / API
   ↓
Rust Runtime
   ↓
Browser Process
```

---

# 14. Rust Runtime Responsibilities

The Rust backend owns:

- Process management
- Browser lifecycle
- Profile lifecycle
- Configuration loading
- Persistent state operations
- Runtime discovery
- Engine management
- Security-sensitive operations
- IPC boundaries
- Automation session management
- MCP integration where appropriate

Do not duplicate core business logic in TypeScript and Rust.

The Rust layer is the authoritative runtime.

---

# 15. IPC Rules

All Tauri IPC commands must:

1. Validate inputs.
2. Validate authorization/context where relevant.
3. Return structured errors.
4. Avoid exposing unnecessary internal implementation details.
5. Avoid trusting frontend-provided paths or identifiers blindly.
6. Avoid executing arbitrary shell commands from user-controlled input.

Never create a generic:

```text
execute_command(command: String)
```

style interface unless there is an explicit, reviewed architectural requirement.

---

# 16. Automation Architecture

Keres must have an internal automation abstraction.

Do not make the entire application depend directly on CDP or BiDi.

Conceptually:

```text
Keres Automation API
       │
       ├── Chromium Adapter → CDP
       │
       └── Gecko Adapter → BiDi
```

This allows Keres to provide a consistent interface across engines.

Example conceptual operations:

```text
navigate
click
type
fill
select
scroll
snapshot
screenshot
wait
evaluate
close
```

The exact API must be defined in:

```text
architecture/AUTOMATION_ARCHITECTURE.md
```

and:

```text
api/AUTOMATION_API.md
```

when those documents exist.

---

# 17. Playwright Compatibility

Keres should work with established browser automation ecosystems where practical.

Do not unnecessarily reinvent functionality already provided by mature protocols or tools.

The goal is:

```text
Playwright
      ↓
Keres Browser Runtime
      ↓
Chromium / Gecko
```

and:

```text
AI Agent
      ↓
Keres MCP
      ↓
Keres Automation API
      ↓
Browser
```

Keres should complement existing tooling rather than force developers into a proprietary automation model.

---

# 18. MCP Architecture

Keres should provide native MCP integration.

MCP must be treated as an interface layer rather than the browser runtime itself.

Correct:

```text
MCP
 ↓
Keres Automation API
 ↓
Browser Runtime
```

Avoid:

```text
MCP
 ↓
random browser-specific implementation
```

MCP tools should use stable Keres abstractions.

Potential tool categories include:

```text
Profile
├── list_profiles
├── create_profile
├── launch_profile
└── stop_profile

Browser
├── navigate
├── click
├── type
├── fill
├── snapshot
├── screenshot
└── scroll

Session
├── list_sessions
├── attach_session
└── close_session
```

Tool names and schemas must be documented and versioned.

---

# 19. AI-Agent Safety

AI agents can control browsers and therefore must not automatically receive unrestricted access to every Keres resource.

The system should support permission boundaries.

Conceptually:

```text
AI Agent
   ↓
Permission Check
   ↓
Allowed Profile(s)
   ↓
Allowed Actions
   ↓
Browser
```

Do not assume that an MCP client is inherently trusted.

Avoid exposing secrets unnecessarily through tool responses.

Do not return cookies, passwords, tokens, or sensitive local data unless explicitly required and authorized.

---

# 20. Security Principles

Security-sensitive functionality must use secure defaults.

Never:

- Log passwords.
- Log authentication cookies.
- Log access tokens.
- Store secrets in plaintext unnecessarily.
- Trust arbitrary filesystem paths.
- Trust arbitrary browser endpoints.
- Allow unrestricted local command execution.
- Expose internal services unnecessarily.
- Disable security checks merely to make development easier.

When security and convenience conflict, security wins unless an explicit product decision states otherwise.

---

# 21. Privacy Principles

Keres is local-first.

Do not introduce telemetry, analytics, tracking, or remote data collection without explicit product approval.

When telemetry eventually exists, it must be:

- Documented
- Minimized
- Transparent
- Optional where appropriate
- Free of profile credentials and sensitive browsing data

Never silently upload profile information.

Never transmit browser session data without explicit user intent and documented behavior.

---

# 22. Sensitive Data

Treat the following as sensitive:

- Cookies
- Authentication tokens
- Session identifiers
- Passwords
- Proxy credentials
- API keys
- Browser storage
- User browsing data
- Local profile databases

Sensitive data must never appear in:

- Debug logs
- Error messages
- Screenshots used for diagnostics
- Analytics
- Crash reports
- Git commits

unless explicitly sanitized.

---

# 23. Browser Environment Consistency

Keres may provide configurable browser environment and privacy controls.

The implementation must prioritize **coherence**.

Do not independently modify browser characteristics without considering interactions with related browser APIs.

Avoid isolated modifications that create contradictory browser states.

Prefer:

```text
Environment
    ↓
Configuration Model
    ↓
Engine Implementation
```

rather than:

```text
Random setting A
Random setting B
Random setting C
```

The goal is a consistent browser environment.

---

# 24. Chromium and Gecko Modifications

Keres may maintain custom Chromium and Gecko builds.

Engine modifications must be:

- Documented
- Reproducible
- Versioned
- Testable
- Isolated from application code
- Trackable against upstream versions

Do not hard-code assumptions about a particular browser version throughout the application.

Engine-specific changes belong in the engine subsystem.

---

# 25. Upstream Browser Updates

Chromium and Gecko change frequently.

Never assume upstream compatibility.

Every engine update must consider:

```text
Upstream version
      ↓
Keres patches/integration
      ↓
Build
      ↓
Runtime tests
      ↓
Automation tests
      ↓
Profile tests
      ↓
Release
```

Do not blindly upgrade a browser engine because a newer version exists.

---

# 26. Dependency Management

Prefer mature, actively maintained dependencies.

Before introducing a dependency:

1. Check whether existing dependencies already solve the problem.
2. Check maintenance status.
3. Consider license compatibility.
4. Consider binary size.
5. Consider security implications.
6. Consider whether the dependency introduces unnecessary runtime overhead.

Do not introduce a large dependency to solve a trivial problem.

---

# 27. Error Handling

Errors must be structured.

Prefer:

```text
ProfileNotFound
ProfileAlreadyRunning
EngineUnavailable
RuntimeStartupFailed
InvalidProfile
NetworkConfigurationInvalid
AutomationSessionFailed
PermissionDenied
```

over generic:

```text
Something went wrong
```

User-facing errors should be understandable.

Internal errors should contain sufficient diagnostic context without leaking secrets.

---

# 28. Logging

Logs must be useful for diagnosing failures without exposing sensitive data.

Every important runtime event should have an appropriate log level.

Conceptual levels:

```text
ERROR
WARN
INFO
DEBUG
TRACE
```

Never log:

- Passwords
- Cookies
- Session tokens
- Proxy credentials
- API keys

Use profile IDs rather than sensitive profile contents where possible.

---

# 29. Testing

Every meaningful feature must have tests appropriate to its risk.

Use multiple levels:

```text
Unit Tests
    ↓
Integration Tests
    ↓
Runtime Tests
    ↓
End-to-End Tests
```

Browser-runtime changes should include runtime validation.

Profile-system changes must test profile isolation.

Automation changes must test browser interaction.

MCP changes must test tool schemas and execution.

Security-sensitive changes require security-focused tests.

---

# 30. No "It Compiles" Completion

A task is NOT complete merely because:

- The code compiles.
- TypeScript has no errors.
- Rust builds successfully.
- The UI renders.

Completion requires satisfying the relevant acceptance criteria.

For example:

```text
Feature
 ↓
Implementation
 ↓
Tests
 ↓
Validation
 ↓
Acceptance criteria
 ↓
Complete
```

---

# 31. Stage Discipline

Keres development is organized into stages.

The master roadmap is:

```text
stages/STAGES.md
```

Each stage defines its scope and acceptance criteria.

AI agents MUST:

- Work within the current stage.
- Avoid implementing future-stage functionality unnecessarily.
- Avoid modifying completed stages without a concrete reason.
- Preserve existing functionality.
- Complete required tests before declaring the stage complete.

If a current task requires changing a future-stage architectural component, document the dependency and keep the implementation minimal.

---

# 32. Do Not Prematurely Implement Future Features

Do not add:

- Enterprise features during the core runtime stage.
- Cloud synchronization during local runtime development.
- Marketplace infrastructure before the plugin architecture exists.
- Complex AI workflow systems before MCP is stable.
- Unnecessary analytics.
- Speculative abstractions.

Build the architecture to support future functionality without prematurely implementing all of it.

---

# 33. Architectural Changes

An AI agent must NOT casually change:

- Core runtime architecture
- Profile model
- Engine abstraction
- Automation abstraction
- Storage architecture
- MCP architecture
- Security model
- IPC architecture

If a significant architectural change appears necessary:

1. Stop.
2. Explain the problem.
3. Identify affected components.
4. Propose the change.
5. Create/update an ADR if appropriate.
6. Only then implement.

---

# 34. Architecture Decision Records

Important decisions must be recorded as ADRs.

Examples:

```text
ADR-001 — Runtime Architecture
ADR-002 — Chromium + Gecko Strategy
ADR-003 — Profile Isolation
ADR-004 — Automation Abstraction
ADR-005 — Native MCP
ADR-006 — Local-First Architecture
ADR-007 — Storage Strategy
ADR-008 — Update Strategy
```

Never silently reverse an established architectural decision.

---

# 35. Code Quality

Prefer:

- Small modules
- Clear interfaces
- Explicit ownership
- Strong typing
- Testable functions
- Clear error handling
- Dependency injection where useful
- Minimal coupling

Avoid:

- God classes
- God modules
- Global mutable state
- Copy-pasted business logic
- Hidden side effects
- Large React components
- Browser-specific logic scattered throughout the application

---

# 36. Rust Guidelines

Rust code should prioritize:

- Ownership clarity
- Error propagation
- Explicit types
- Small modules
- Safe concurrency
- Structured errors
- Testability

Avoid unnecessary `unsafe`.

Any required `unsafe` code must have a clear justification and documentation.

Do not use `unwrap()` or `expect()` casually in production paths.

Prefer explicit error handling.

---

# 37. TypeScript / React Guidelines

Prefer:

- Strongly typed props
- Explicit interfaces
- Small components
- Reusable UI primitives
- Predictable state management
- Accessible controls

Avoid:

- `any` unless justified
- Business logic inside presentation components
- Duplicated API calls
- Giant components
- Hidden side effects

The frontend should communicate with Rust through defined interfaces.

---

# 38. UI Design Rules

Keres UI must follow:

### Principle 1 — Choose, don't configure

### Principle 2 — Simple defaults

### Principle 3 — Progressive disclosure

### Principle 4 — Consistent terminology

### Principle 5 — Avoid technical jargon

### Principle 6 — Safe defaults

### Principle 7 — Minimize required decisions

### Principle 8 — Advanced controls remain available

### Principle 9 — Never expose internal architecture unnecessarily

### Principle 10 — The interface should feel like a normal professional application

The fact that Keres contains sophisticated infrastructure should not make the UI complicated.

---

# 39. Terminology

Use user-oriented language.

Prefer:

| Internal concept          | User-facing concept |
| ------------------------- | ------------------- |
| Runtime process           | Browser             |
| Profile context           | Profile             |
| Engine adapter            | Browser engine      |
| CDP endpoint              | Developer access    |
| MCP server                | AI access           |
| Environment configuration | Browser environment |
| Process manager           | Runtime             |
| Storage directory         | Profile data        |
| Automation session        | Session             |

Internal technical terminology is acceptable in developer documentation.

---

# 40. Avoid Configuration Explosion

Do not create a setting simply because the underlying technology has a configurable value.

Before exposing a setting, ask:

1. Does a normal user need this?
2. Is there a sensible default?
3. Can it be represented as a choice?
4. Can it be represented as a preset?
5. Is it actually useful?
6. Does exposing it create maintenance burden?

If the answer is no, keep it internal.

---

# 41. Presets

Where multiple low-level settings commonly work together, create a higher-level preset.

Example:

```text
Environment

Standard
Private
Automation
Developer
Custom
```

The implementation may contain many underlying parameters, but the user should normally interact with the preset.

Presets must be versioned when their behavior materially changes.

---

# 42. Backward Compatibility

Existing user profiles should not break unnecessarily after upgrades.

When profile schemas change:

```text
Old Profile
    ↓
Migration
    ↓
New Profile
```

Do not silently discard user data.

Migrations must be:

- Versioned
- Testable
- Reversible where practical
- Logged without exposing sensitive information

---

# 43. Performance

Keres is intended to be a desktop runtime platform.

Performance matters.

Avoid:

- Unnecessary background polling
- Excessive memory duplication
- Repeated filesystem scans
- Unnecessary IPC calls
- Blocking the UI thread
- Excessive process spawning

Browser processes are inherently resource-intensive, so runtime management must account for:

- CPU
- RAM
- Disk
- Concurrent sessions

---

# 44. Resource Management

Every resource created by Keres must have a lifecycle.

Examples:

```text
Process
Socket
Temporary file
IPC channel
Automation session
Browser session
Event subscription
```

Resources must be cleaned up when no longer needed.

Avoid leaks.

---

# 45. Cross-Platform Support

Keres is intended to support:

- Windows
- macOS
- Linux

Do not assume:

- Unix-only paths
- Windows-only process behavior
- Platform-specific shell commands
- A single filesystem layout
- A single browser binary structure

Use platform abstractions wherever appropriate.

---

# 46. Documentation Requirements

When implementing a subsystem, update the relevant documentation.

Examples:

Profile architecture change:

```text
architecture/PROFILE_ARCHITECTURE.md
```

MCP API change:

```text
architecture/MCP_ARCHITECTURE.md
api/...
```

Security change:

```text
docs/SECURITY.md
```

Architectural decision:

```text
decisions/ADR-XXX-*.md
```

Do not allow documentation to drift significantly from the implementation.

---

# 47. Git Discipline

Commits should be focused.

Prefer:

```text
feat(profile): add profile lifecycle manager
fix(runtime): recover crashed browser sessions
feat(mcp): add profile listing tool
test(profile): verify storage isolation
```

Avoid giant commits that combine unrelated systems.

Do not commit:

- Build artifacts
- Secrets
- User profile data
- Browser session data
- Generated credentials
- Temporary files

---

# 48. No Fake Implementations

Do not create fake functionality merely to make a stage appear complete.

Avoid:

```text
TODO: implement later
return true;
```

or:

```text
mock response pretending the runtime succeeded
```

unless the current stage explicitly requires a documented stub.

Stubs must be clearly marked and must not be presented as production functionality.

---

# 49. No Silent Scope Expansion

If a requested task is:

> Add profile deletion.

Do not also redesign:

- Authentication
- MCP
- Browser engines
- Storage
- UI navigation

unless required.

Keep changes focused.

If a larger architectural problem is discovered, report it separately.

---

# 50. Handling Ambiguity

When requirements are ambiguous:

1. Check existing documentation.
2. Check ADRs.
3. Check current architecture.
4. Check existing implementation patterns.
5. Prefer the simplest behavior consistent with the product philosophy.
6. If ambiguity materially affects architecture or user behavior, ask for clarification rather than guessing.

Do not invent major product requirements.

---

# 51. Security-Sensitive Ambiguity

If an ambiguous request could weaken security, privacy, profile isolation, credential protection, or AI-agent permissions:

> Choose the safer implementation.

Do not weaken protections merely to make a feature easier to implement.

---

# 52. AI Agent Development Workflow

Every AI coding task should follow:

```text
1. Understand
      ↓
2. Inspect
      ↓
3. Plan
      ↓
4. Implement
      ↓
5. Test
      ↓
6. Review
      ↓
7. Document
```

Before editing:

```text
Read AGENTS.md
      ↓
Identify current stage
      ↓
Read relevant architecture docs
      ↓
Inspect existing implementation
```

Never begin by blindly generating large amounts of code.

---

# 53. Required Pre-Implementation Questions

Before implementing a significant feature, the agent should be able to answer:

1. What stage is this feature part of?
2. Which subsystem owns it?
3. Which interface does it use?
4. Does an existing abstraction already solve part of the problem?
5. What existing code could be affected?
6. What security implications exist?
7. What tests are required?
8. Does documentation need updating?
9. Does this require an ADR?

---

# 54. Required Post-Implementation Checks

Before declaring a task complete:

```text
[ ] Code compiles
[ ] Tests pass
[ ] Relevant integration tests pass
[ ] No existing functionality was unintentionally broken
[ ] Error handling exists
[ ] Security implications reviewed
[ ] Logging is appropriate
[ ] Documentation updated
[ ] No secrets were introduced
[ ] No unnecessary dependencies added
[ ] Acceptance criteria satisfied
```

---

# 55. Definition of Done

A feature is considered complete only when:

1. Implementation exists.
2. Architecture is respected.
3. Tests exist where appropriate.
4. Tests pass.
5. Errors are handled.
6. Security implications are addressed.
7. Documentation is updated.
8. The feature satisfies its acceptance criteria.
9. No unnecessary scope was introduced.

---

# 56. What AI Agents Must Never Do

AI agents must never:

- Delete user profile data without explicit authorization.
- Expose secrets.
- Disable security controls merely to make tests pass.
- Bypass established architecture without explanation.
- Replace a subsystem with a different architecture without approval.
- Introduce cloud dependencies into local-first functionality without approval.
- Rewrite large portions of the repository unnecessarily.
- Modify completed stages without justification.
- Claim a feature works without testing it.
- Claim a stage is complete without satisfying acceptance criteria.
- Add fake implementations and present them as production-ready.
- Introduce arbitrary telemetry.
- Commit secrets or credentials.
- Silently change product behavior.

---

# 57. Source of Truth Hierarchy

When deciding how Keres should behave, use this priority order:

```text
1. Explicit current user requirement
2. Security requirements
3. Architecture Decision Records
4. Product documentation
5. Architecture documentation
6. Current stage requirements
7. Existing implementation patterns
8. Agent assumptions
```

Agent assumptions are always the lowest priority.

Never override an explicit requirement with an assumption.

---

# 58. Core Keres Principles

All implementation decisions should reinforce these principles:

### 1. Simple by default

Keres should be easy to use.

### 2. Choose, don't configure

Presets and structured choices should replace unnecessary technical configuration.

### 3. Powerful underneath

Advanced capabilities should remain available without polluting the default experience.

### 4. Local-first

Core functionality should work locally.

### 5. Profile isolation

Profiles must remain strongly isolated.

### 6. Engine independence

Chromium and Gecko must remain replaceable implementations behind stable abstractions.

### 7. Automation interoperability

Keres should work with established automation ecosystems.

### 8. Native AI integration

AI agents should be able to interact with Keres through a first-class MCP interface.

### 9. Security by default

Convenience must not silently weaken security.

### 10. Document important decisions

Architectural knowledge must not exist only inside source code or an AI agent's context.

### 11. Test before claiming completion

Compilation is not validation.

### 12. Build for maintainability

Keres is intended to become a long-lived platform, not a disposable prototype.

---

# 59. Final Instruction to AI Agents

When working on Keres Browser, do not optimize for producing the largest amount of code.

Optimize for:

```text
Correctness
    +
Architectural consistency
    +
Security
    +
Maintainability
    +
Simple UX
    +
Testability
```

The goal is not merely to make Keres work.

The goal is to build a browser runtime platform that can continue evolving without becoming a collection of disconnected implementations.

> **Keres should be technically sophisticated, architecturally disciplined, and exceptionally simple to use.**

```

```
read necessary files needed from:
docs/

├── PRODUCT.md

├── ARCHITECTURE.md

├── SECURITY.md

├── PRIVACY.md

├── THREAT_MODEL.md

├── UX_PRINCIPLES.md

├── COMPATIBILITY.md

├── PERFORMANCE.md

├── LOGGING.md

├── ERROR_HANDLING.md

|── TESTING.md

├── core/

│ ├── CORE_ARCHITECTURE.md

│ └── CLI_ARCHITECTURE.md

├── architecture/

│ ├── SYSTEM_ARCHITECTURE.md

│ ├── RUNTIME_ARCHITECTURE.md

│ ├── PROFILE_ARCHITECTURE.md

│ ├── ENGINE_ARCHITECTURE.md

│ ├── NETWORK_ARCHITECTURE.md

│ ├── AUTOMATION_ARCHITECTURE.md

│ ├── MCP_ARCHITECTURE.md

│ ├── STORAGE_ARCHITECTURE.md

│ └── UPDATE_ARCHITECTURE.md

├── engine/

│ ├── ENGINE_ARCHITECTURE.md

│ ├── CHROMIUM_ENGINE.md

│ ├── GECKO.md

│ ├── FINGERPRINT_ARCHITECTURE.md

│ ├── ENGINE_COMPATIBILITY.md

│ └── ENGINE_UPDATES.md

│

├── protocols/

│ ├── MCP.md

│ ├── CDP.md

│ ├── BIDI.md

│ └── PLAYWRIGHT.md

│

├── agent/

│ ├── AGENT_ARCHITECTURE.md

│ ├── AGENT_RUNTIME.md

│ ├── AGENT_EXECUTION.md

│ ├── AGENT_MEMORY.md

│ ├── AGENT_PERMISSIONS.md

│ ├── AGENT_AUDIT_ARCHITECTURE.md

│ ├── TASK_ARCHITECTURE.md

│ ├── SCHEDULER_ARCHITECTURE.md

│ └── HUMAN_IN_THE_LOOP.md

│

├── output/

│ ├── OUTPUT_ARCHITECTURE.md

│ ├── CONNECTOR_ARCHITECTURE.md

│ ├── NOTIFICATION_ARCHITECTURE.md

│ └── BROWSER_CONNECTOR_ARCHITECTURE.md

│

├── client/

│ ├── PWA_ARCHITECTURE.md

│ └── REMOTE_CONTROL_ARCHITECTURE.md

│

├── server/

│ ├── SERVER_ARCHITECTURE.md

│ ├── CLOUD_ARCHITECTURE.md

│ ├── DEPLOYMENT_ARCHITECTURE.md

│ ├── AUTHENTICATION_ARCHITECTURE.md

│ └── MULTI_USER_ARCHITECTURE.md

│

├── profile/

│ ├── PROFILE_ARCHITECTURE.md

│ └── PROFILE_PORTABILITY.md

│

└── ai/

└── AI_PROVIDER_ARCHITECTURE.md

read when necessary for:
/docs/cloud

    CLOUD_ARCHITECTURE.md

    SERVER_ARCHITECTURE.md

    DEPLOYMENT_ARCHITECTURE.md

    CLOUD_SYNC_ARCHITECTURE.md

    DESIRED_STATE_ARCHITECTURE.md

    PROVIDER_ARCHITECTURE.md

    PROVIDER_CAPABILITIES.md

    CLOUD_CREDENTIALS.md

    CLOUD_BOOTSTRAP.md

    CLOUD_RUNTIME.md

    CLOUD_UPDATES.md

    CLOUD_RECOVERY.md

use /docs/MEMORY.md as our project memory just like claude-mem
