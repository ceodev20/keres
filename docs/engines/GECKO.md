````markdown
# Keres Browser — Gecko Engine

**Version:** 1.1  
**Status:** Implemented (Stage 7, 2026-08; Stage 7A hardening + Camoufox variant)  
**Date:** August 2026

> **Stage 9 status (2026-08):** Gecko and Camoufox sessions are live WebDriver BiDi
> connections behind the shared `BidiSession` adapter
> (`src-tauri/src/engines/protocol/bidi_session.rs`): `session.new` +
> `session.subscribe` + `browsingContext.getTree/create/close` + lifecycle events.
> The Camoufox variant rides the **same** BiDi path (ADR-007: variants never
> substitute protocols silently); its stock-BiDi contract is validated by the
> `KERES_TEST_CAMOUFOX=1` live gate. `SessionCapabilities`: `pageOps`/
> `navigationEvents` supported on both; `webdriverDisclosure` unsupported (BiDi
> forces `navigator.webdriver=true` on stock; always `false` on Camoufox —
> `webdriverValue` `true` / `false` respectively). See
> `docs/architecture/SESSION_ARCHITECTURE.md`.

> **Stage 8 status (2026-08):** the Gecko provider (and the Camoufox variant)
> now applies a profile's network configuration via `user.js` preferences. A
> proxy profile writes `network.proxy.type=1`, `no_proxies_on=""`, and the
> protocol-specific prefs (`network.proxy.http`/`http_port`, `ssl`/`ssl_port`,
> or `socks`/`socks_port` + `socks_version=5` + `socks_remote_dns=true`) through
> `engines/gecko/network.rs::network_prefs` in
> `profile_adapter.rs::write_profile_prefs`. **Credentialed SOCKS5 is supported
> on stock Gecko and Camoufox** through the shared local bridge (`SocksBridgeMap`):
> the provider rewrites the credentialed URL into a credential-free local endpoint
> (`socks5://127.0.0.1:<port>`) and writes plain prefs, so the browser never sees the
> credentials. **Authenticated HTTP/HTTPS proxies are still refused at launch**
> (`NETWORK_PROXY_UNSUPPORTED`): they need Firefox's interactive dialog, and the Gecko
> translation rejects any proxy URL carrying userinfo as defense-in-depth; the
> capability matrix reports `network.proxy_auth` as `supported` (SOCKS5 via bridge).
> The translation tables and capability levels are documented in
> `docs/architecture/NETWORK_ARCHITECTURE.md`.

> **Stage 7A status (2026-08):** the Gecko provider's `private` preset now applies the
> coherent Resist Fingerprinting set (`privacy.resistFingerprinting` +
> `privacy.fingerprintingProtection` with an explicitly empty `overrides` value = the
> default protection set, mirroring Mozilla's guidance against custom targets). The
> Camoufox variant lives at `engines/gecko/camoufox/`: a real `Engine::Camoufox`
> registered engine (provider, manager, launcher with `CAMOU_CONFIG` env-delivered
> masking JSON, GitHub-release acquisition with SHA-256 digest verification, honest
> capability matrix, `KERES_TEST_CAMOUFOX=1` live gate). Explicit Camoufox requests that
> cannot be resolved fail with `ENGINE_VARIANT_UNAVAILABLE` — never a silent stock
> downgrade. See `stages/stage7a.md`, `decisions/ADR-007-engine-variant-and-hardening-policy.md`.

> **Stage 7 status (2026-08):** the Gecko provider now translates a profile's
> `EnvironmentManifest` into Firefox prefs via `engines/gecko/environment.rs`
> (intl.locale.requested, general.useragent.override when set, and
> `privacy.resistFingerprinting` for the `seededNoise` canvas policy) written
> through `profile_adapter.rs::write_profile_prefs`. Fingerprint capability
> entries were added to the Gecko matrix: `browser_identity` and `locale` are
> `supported`, `timezone`/`display` are `partial`, `canvas` and `fonts` are
> `partial` (via resist-fingerprinting, private preset only), and `graphics` and
> `audio` are `unsupported` (engine-level control requires a patched runtime; see
> `decisions/ADR-006-engine-fork-strategy.md` and
> `engines/gecko/camoufox/README.md`). Values were validated against a live
> headless Firefox 153.0.4.

> **Stage 5 status (2026-08):** the Gecko engine is implemented in
> `src-tauri/src/engines/gecko/` behind the same `RuntimeProvider` abstraction as
> Chromium: runtime resolution (`KERES_GECKO_PATH` → managed → system Firefox),
> launch configuration (proven flags `--profile -no-remote
--remote-debugging-port [-headless]`, `MOZ_CRASHREPORTER_DISABLE=1`), profile
> preparation (allowlisted `user.js` via `profile_adapter.rs`), version detection
> (parses `Mozilla Firefox 153.0.4`), BiDi endpoint discovery, and lifecycle.
> Managed acquisition is Windows-only MSI administrative extraction
> (`msiexec /a /qn TARGETDIR=...`; see
> `decisions/ADR-004-gecko-runtime-acquisition.md`); non-Windows returns a
> structured error. BiDi is status-only: readiness is a TCP connect to the debug
> port and `runtime_bidi_status` opens a short-lived WebSocket session
> (`session.new` + `browsingContext.getTree`) that ends when the connection
> closes. The launch flags, `user.js` prefs, profile wiring, and capability
> values below are the implemented behavior and were validated against a live
> headless Firefox 153.0.4. Sections describing future-stage functionality
> (fingerprinting, extension management, automation operations) remain
> contracts for later stages.

---

## 1. Purpose

The Gecko Engine provides Firefox-based browsing within Keres.

It is responsible for:

- Gecko runtime lifecycle
- Firefox profile isolation
- Runtime discovery and validation
- Browser launching
- Automation connectivity
- Engine capabilities
- Version management
- Health monitoring
- Engine-specific configuration

Gecko must remain behind the Keres Engine abstraction.

---

## 2. Position in Architecture

```text
Keres Runtime
      │
      ▼
Engine Manager
      │
      ▼
Gecko Engine
      │
 ┌────┼───────────────┐
 │    │               │
Launch Profile     Automation
 │                    │
 ▼                    ▼
Firefox              BiDi
Process
```
````

---

## 3. Core Principle

Keres must not depend permanently on one Gecko implementation.

```text
Gecko Engine Interface
        │
        ▼
   Gecko Provider
        │
 ┌──────┴───────────┐
 │                  │
External Provider  Keres Gecko
                   Provider
```

This allows Keres to start with an existing implementation and replace it later.

---

## 4. Provider Responsibilities

A Gecko provider is responsible for:

- Locating or acquiring the Firefox runtime
- Verifying the runtime
- Reporting its version
- Launching Firefox
- Stopping Firefox
- Providing automation capabilities
- Reporting supported features
- Managing engine-specific configuration

It must not own Keres profile metadata or application state.

---

## 5. Runtime Lifecycle

```text
Provider Discovery
       ↓
Runtime Available?
       │
   ┌───┴────┐
   │        │
  Yes       No
   │        │
   │    Acquire Runtime
   │        │
   │      Verify
   │        │
   └────┬───┘
        ↓
Validate
        ↓
Launch
        ↓
Wait for Readiness
        ↓
Connect Automation
        ↓
Session Ready
```

---

## 6. Runtime Storage

Managed Gecko runtimes must be separated from user profiles.

```text
Keres/
├── runtimes/
│   └── gecko/
│       ├── versions/
│       │   ├── <version-a>/
│       │   └── <version-b>/
│       └── active
│
└── profiles/
    ├── <profile-a>/
    └── <profile-b>/
```

Engine updates must never directly overwrite profile data.

---

## 7. Runtime Verification

Before execution Keres must verify:

- Executable existence
- Platform compatibility
- CPU architecture
- Runtime version
- Integrity
- Provider compatibility

Invalid runtimes must not execute.

---

## 8. Firefox Profile Isolation

Every Keres Gecko session must use an isolated Firefox profile directory.

Conceptually:

```text
Profile A
    ↓
Firefox Profile A

Profile B
    ↓
Firefox Profile B

Profile C
    ↓
Firefox Profile C
```

No unrelated Keres profiles may share the same writable browser profile.

---

## 9. Profile Data

A Firefox profile may contain:

```text
Cookies
Storage
Preferences
Session Data
Cache
Extensions
History
IndexedDB
Service Workers
Downloads
```

Keres must preserve this data between launches when persistence is enabled.

---

## 10. Process Model

Firefox uses multiple processes for browser functionality.

Keres should therefore manage the Firefox **session/process tree** rather than assuming the main executable represents every browser process.

```text
Keres Session
      │
      ▼
Firefox
 ├── Browser Process
 ├── Content Processes
 ├── GPU Process
 └── Utility Processes
```

---

## 11. Process Ownership

Each launched Gecko session must track:

```text
session_id
profile_id
process_id
engine_version
launch_time
automation_endpoint
```

The Process Manager owns process lifecycle.

---

## 12. Launch Configuration

The runtime generates the final launch configuration.

```text
GeckoLaunchConfig
├── executable
├── profile_directory
├── startup_url
├── network_config
├── automation_config
├── window_config
└── provider_config
```

The UI must not construct raw Firefox launch commands.

---

## 13. Automation Protocol

Gecko automation should use **WebDriver BiDi** where supported.

```text
Automation Manager
        ↓
BiDi Adapter
        ↓
WebDriver BiDi
        ↓
Firefox
```

The W3C WebDriver BiDi specification defines bidirectional communication between automation clients and browsers and is designed to support modern browser automation. ([w3.org](https://www.w3.org/TR/webdriver-bidi/))

---

## 14. BiDi Abstraction

Keres must not spread BiDi-specific implementation throughout the application.

```text
Keres Automation API
        ↓
BiDi Adapter
        ↓
BiDi Client
        ↓
Firefox
```

Keres-level operations should remain engine-neutral:

```text
navigate()
click()
type()
fill()
screenshot()
snapshot()
evaluate()
```

---

## 15. Engine-Neutral Automation

The same automation interface should work with both engines.

```text
                    Automation API
                         │
                ┌────────┴────────┐
                │                 │
          Chromium Adapter    Gecko Adapter
                │                 │
               CDP               BiDi
                │                 │
            Chromium           Firefox
```

This is one of the most important architectural boundaries in Keres.

---

## 16. Protocol Capability Differences

Chromium and Gecko will not always expose identical capabilities.

Keres should represent this explicitly.

```text
EngineCapabilities
├── navigation
├── tabs
├── windows
├── screenshots
├── input
├── evaluation
├── network
├── downloads
└── advanced_features
```

Unsupported capabilities must return structured errors rather than silently failing.

---

## 17. Browser Readiness

Firefox startup must follow a readiness sequence.

```text
Process Started
      ↓
Automation Endpoint Available
      ↓
Firefox Responds
      ↓
Target Available
      ↓
Automation Connected
      ↓
Session Ready
```

Every stage must have a timeout.

---

## 18. Shutdown

Normal shutdown:

```text
Stop Session
     ↓
Disconnect BiDi
     ↓
Request Firefox Shutdown
     ↓
Wait
     ↓
Verify Process Exit
     ↓
Cleanup Session
```

Forced termination may be used when graceful shutdown fails.

---

## 19. Crash Handling

```text
Firefox Exit
      ↓
Process Manager Detects
      ↓
Session Marked Crashed
      ↓
BiDi Disconnected
      ↓
Resources Cleaned
      ↓
Profile Preserved
```

A Gecko crash must not terminate other Keres sessions.

---

## 20. Restart Policy

Keres may support:

```text
Never
On Crash
Always
```

Repeated crashes must trigger a failure state rather than an infinite restart loop.

---

## 21. Version Management

Gecko versions are independent from Keres versions.

Example:

```text
Keres
  1.0.0

Firefox
  142.x

Gecko Provider
  1.x
```

A Keres application update does not automatically imply a Gecko update.

---

## 22. Multiple Runtime Versions

Keres may retain several Gecko versions:

```text
runtimes/gecko/
├── 142.x
├── 143.x
└── 144.x
```

One version is active by default.

Previous versions may remain temporarily available for rollback.

---

## 23. Fingerprint Architecture

Fingerprint-related functionality belongs to the Gecko provider.

```text
Keres Profile
      ↓
Environment Configuration
      ↓
Gecko Provider
      ↓
Firefox Engine
```

The rest of Keres must not depend on implementation-specific fingerprint mechanisms.

---

## 24. Environment Configuration

A profile may define high-level environment characteristics:

```text
Operating Environment
Locale
Timezone
Screen Configuration
Browser Characteristics
Graphics Characteristics
```

The Gecko provider determines how supported configuration is applied.

---

## 25. Coherent Configuration

Environment values should be treated as a coherent profile.

```text
Environment Seed
      ↓
Environment Profile
      ├── Locale
      ├── Timezone
      ├── Display
      ├── Graphics
      └── Browser Characteristics
```

Keres should avoid allowing contradictory combinations through unrestricted manual configuration.

---

## 26. Choices Over Configuration

Normal users should not configure raw Gecko preferences.

Prefer:

```text
Environment
[ Recommended ]
[ Desktop ]
[ Laptop ]
[ Custom ]
```

Advanced controls can exist behind an advanced section.

---

## 27. Fingerprint Capability Reporting

Not every Gecko provider will support every environment capability.

Example:

```text
Provider Capabilities
├── Browser Identity
├── Display Configuration
├── Graphics Configuration
├── Locale
├── Timezone
└── Network Configuration
```

Unsupported features must be reported explicitly.

---

## 28. Privacy Features

Firefox provides privacy-related capabilities that may be useful to Keres.

Keres should expose them as controlled profile options rather than requiring users to understand raw Firefox preferences.

Example:

```text
Privacy
[ Standard ]
[ Enhanced ]
[ Strict ]
```

The exact behavior must be documented and tested per engine version.

---

## 29. Firefox Preferences

Keres may manage selected Firefox preferences required for supported functionality.

Preferences should be:

- Explicitly allowlisted
- Version-tested
- Scoped to the profile
- Reversible where possible

Keres must not blindly write arbitrary preferences supplied by external automation.

---

## 30. Extensions

Extensions belong to the Gecko profile.

```text
Profile
   ↓
Firefox Profile
   ↓
Extensions
```

Keres should distinguish:

```text
Profile Extensions
Keres Internal Components
Provider Components
```

Internal components must not be exposed as ordinary extensions.

---

## 31. Network Integration

Network configuration belongs to the Network Manager.

```text
Profile
   ↓
Network Manager
   ↓
Gecko Launch Configuration
   ↓
Firefox
```

The Gecko Engine must not implement a second independent proxy-management system.

---

## 32. Downloads

Downloads must remain associated with the correct profile.

```text
Session
   ↓
Download Manager
   ↓
Profile Download Directory
```

Download events should be exposed to the Automation Manager where supported.

---

## 33. Browser Windows and Tabs

Keres must distinguish:

```text
Profile
Session
Window
Tab
Frame
```

Example:

```text
Profile
   ↓
Session
   ├── Window A
   │     ├── Tab A
   │     └── Tab B
   │
   └── Window B
         └── Tab C
```

The Automation Manager owns higher-level operations.

---

## 34. Browser Events

The Gecko adapter should normalize important events:

```text
BrowserStarted
BrowserReady
BrowserCrashed
BrowserClosed
TargetCreated
TargetClosed
NavigationStarted
NavigationCompleted
DownloadStarted
DownloadCompleted
```

Every event must contain the relevant session identifier.

---

## 35. Health Monitoring

The Gecko Engine should expose:

```text
Installed
Valid
Starting
Ready
Running
Unresponsive
Crashed
Stopped
```

A running process that stops responding should be considered unhealthy.

---

## 36. Resource Monitoring

Keres may track:

```text
CPU
Memory
Process Count
Session Count
Automation Connections
```

Measurements should be associated with the session where possible.

---

## 37. Concurrency

Multiple Gecko profiles must operate independently.

```text
Keres Runtime
│
├── Session A → Firefox A
├── Session B → Firefox B
├── Session C → Firefox C
└── Session D → Firefox D
```

One session must not interfere with another.

---

## 38. Concurrency Recommendations

Keres should not impose an arbitrary hard-coded session limit.

Recommended concurrency should consider:

```text
Available RAM
CPU
GPU
Operating System
Open Tabs
Page Complexity
Extensions
```

The UI may provide a recommendation such as:

```text
Recommended active sessions: 6
```

rather than blocking the user at an arbitrary number.

---

## 39. Security Boundary

Firefox is responsible for executing untrusted web content.

Keres must preserve the browser's security architecture wherever possible.

```text
Untrusted Web
      ↓
Firefox Content Process
      ↓
Firefox Security Boundary
      ↓
Keres Runtime
```

Keres must not disable security mechanisms merely to simplify automation.

---

## 40. Sandbox and Security

Keres should preserve Firefox's normal security mechanisms.

Any required security modification must:

- Have a documented reason
- Be isolated to the provider
- Be tested against supported Firefox versions
- Be reviewed for security implications

---

## 41. External Runtime Dependencies

The Gecko Engine may depend on:

```text
Firefox/Gecko Source
Firefox Binary
Gecko Provider
WebDriver BiDi
Platform Libraries
```

These dependencies must remain isolated behind the Gecko provider.

---

## 42. Licensing

Every Gecko runtime and provider must have its licensing and redistribution requirements documented before distribution.

The architecture must distinguish:

```text
Keres Source
Gecko Source
Firefox Binary
Third-Party Provider
Third-Party Components
```

No external runtime may be distributed commercially until its licensing rights are verified.

---

## 43. Provider Replacement

Replacing the Gecko implementation must not require rewriting:

```text
Profile Manager
Session Manager
Automation Manager
MCP
UI
Storage
Network Manager
```

Only the Gecko provider should require significant changes.

---

## 44. Testing

### Runtime

- Runtime discovery
- Runtime verification
- Launch
- Shutdown
- Version detection
- Crash detection

### Profile

- Profile isolation
- Persistence
- Cookies
- Storage
- Extensions
- Session restoration

### Automation

- BiDi connection
- Navigation
- Click
- Input
- Screenshot
- Tab management
- Events

### Failure

- Missing binary
- Corrupt runtime
- Invalid executable
- Endpoint timeout
- Port conflict
- Firefox crash
- Unexpected process exit

---

## 45. Compatibility Testing

Every Gecko runtime should pass:

```text
Runtime Launch
      ↓
Profile Creation
      ↓
Firefox Startup
      ↓
BiDi Connection
      ↓
Navigation
      ↓
Automation
      ↓
Profile Persistence
      ↓
Clean Shutdown
```

Only validated versions become active.

---

## 46. Update Strategy

```text
New Gecko Runtime
       ↓
Integrity Verification
       ↓
Compatibility Tests
       ↓
BiDi Tests
       ↓
Profile Tests
       ↓
Performance Tests
       ↓
Activation
```

Failed versions remain inactive.

---

## 47. Rollback

```text
Current Runtime
      ↓
New Runtime
      ↓
Validation
      │
 ┌────┴────┐
 │         │
Success   Failure
 │         │
 ▼         ▼
Activate  Rollback
```

Profile data must remain untouched during rollback.

---

## 48. Architecture Directory

Conceptually:

```text
runtime/
└── engines/
    ├── mod.rs
    ├── manager.rs
    │
    ├── chromium/
    │   └── ...
    │
    └── gecko/
        ├── mod.rs
        ├── provider.rs
        ├── launcher.rs
        ├── process.rs
        ├── capabilities.rs
        ├── health.rs
        ├── version.rs
        └── bidi/
            ├── client.rs
            ├── connection.rs
            └── events.rs
```

The exact implementation structure may evolve.

---

## 49. Runtime Interface

The Gecko provider should implement the same engine contract used by Chromium.

Conceptually:

```rust
trait BrowserEngine {
    fn id(&self) -> EngineId;
    fn version(&self) -> EngineVersion;
    fn capabilities(&self) -> EngineCapabilities;

    async fn validate(&self) -> Result<EngineHealth>;

    async fn launch(
        &self,
        config: LaunchConfig,
    ) -> Result<BrowserSession>;

    async fn stop(
        &self,
        session_id: SessionId,
    ) -> Result<()>;

    async fn health(
        &self,
        session_id: SessionId,
    ) -> Result<SessionHealth>;
}
```

The exact API will be finalized during implementation.

---

## 50. Responsibility Boundaries

### Gecko Engine Owns

```text
Firefox Runtime
Process Lifecycle
Engine Version
Engine Capabilities
BiDi Connectivity
Engine-Specific Configuration
Engine Health
```

### Profile Manager Owns

```text
Profile Identity
Profile Metadata
Profile Lifecycle
Profile Storage
```

### Network Manager Owns

```text
Proxy Configuration
Network Configuration
Network Validation
```

### Automation Manager Owns

```text
Browser Actions
Automation Sessions
Protocol Abstraction
Automation Results
```

### MCP Server Owns

```text
MCP Transport
Tool Exposure
Agent Authorization
MCP Requests
```

---

## 51. What Gecko Must Not Own

The Gecko Engine must not own:

- User accounts
- Profile CRUD
- MCP permissions
- AI-agent state
- Application UI
- Billing
- Cloud synchronization
- User workflow definitions

---

## 52. Chromium and Gecko Parity

Keres should provide a consistent user experience across both engines.

The user should be able to select:

```text
Browser Engine

[ Recommended ]
[ Chromium ]
[ Firefox ]
```

without needing to understand:

```text
CDP
BiDi
Gecko
Chromium
Runtime Providers
```

Internally, Keres selects the appropriate implementation.

---

## 53. Capability Differences

Keres should not pretend Chromium and Gecko are identical.

If a capability is unavailable:

```text
Feature
   ↓
Engine Capability Check
   ↓
Supported?
 ┌──────┴──────┐
Yes            No
 ↓              ↓
Execute       Structured
              Unsupported
              Error
```

The UI should communicate meaningful differences without exposing unnecessary technical complexity.

---

## 54. Engine Selection

The profile stores an engine preference:

```text
engine:
  chromium
```

or:

```text
engine:
  gecko
```

It may also support:

```text
engine:
  recommended
```

The Runtime determines the actual provider.

---

## 55. Recommended Engine

When the user selects:

```text
[ Recommended ]
```

Keres may select an engine based on:

- Website compatibility
- Automation capability
- Profile requirements
- Runtime availability
- Platform compatibility
- Engine stability

The decision must be deterministic and explainable.

---

## 56. No False Guarantees

Keres must not claim that Gecko is:

```text
"Undetectable"
"Impossible to block"
"Guaranteed to bypass detection"
```

A browser engine's behavior does not guarantee acceptance by any particular website.

---

## 57. Final Architecture

```text
                         Keres Runtime
                              │
                       ┌──────▼──────┐
                       │EngineManager│
                       └──────┬──────┘
                              │
                        Gecko Engine
                              │
                      Gecko Provider
                              │
                    ┌─────────┴─────────┐
                    │                   │
             External Provider     Keres Provider
                    │               (Future)
                    │
                    ▼
                 Firefox
                    │
          ┌─────────┼──────────┐
          │         │          │
       Browser    Content     GPU/
       Process    Processes   Utility
          │
          ▼
      WebDriver BiDi
          │
          ▼
   Automation Manager
          │
     ┌────┴─────┐
     │          │
 Playwright    MCP
```

---

## 58. Architectural Goal

> **Gecko must be a first-class browser engine in Keres, not a secondary implementation.**

Keres should provide one simple browser experience while allowing Chromium and Gecko to differ internally.

The user chooses an engine only when necessary.

The application handles:

- Runtime management
- Profile isolation
- Automation protocol selection
- Engine compatibility
- Updates
- Health monitoring
- Failure recovery

The user should not need to understand the underlying engine architecture.

> **One Keres experience. Multiple browser engines. One unified automation layer.**

```

```
