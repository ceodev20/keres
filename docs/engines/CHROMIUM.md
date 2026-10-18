````markdown
# Keres Browser — Chromium Engine

**Version:** 1.1  
**Status:** Implemented (Stage 7, 2026-08; Stage 7A hardening)  
**Date:** August 2026

> **Stage 9 status (2026-08):** Chromium sessions are live CDP connections
> behind the engine-neutral `BrowserSession` adapter
> (`src-tauri/src/engines/protocol/cdp_session.rs`): page lifecycle
> (list/create/close) plus `Target.*` event bookkeeping at the browser level.
> `SessionCapabilities`: `pageOps`/`navigationEvents` supported,
> `webdriverDisclosure` unsupported (retired — clean launches only),
> `webdriverValue` `false`. Per-target sessions (needed for page-level DOM/navigation/input automation)
> arrive with the Automation API (Stage 10). See
> `docs/architecture/SESSION_ARCHITECTURE.md`.

> **Stage 8 status (2026-08):** the Chromium provider now applies a profile's
> network configuration at launch. A proxy profile produces `--proxy-server=<url>`
> (credentials embedded when the profile references stored keyring credentials)
> via `NetworkManager::resolve_proxy`; the network capability matrix gains
> `network_control` and `network.proxy_http` / `network.proxy_https` /
> `network.proxy_socks5` / `network.proxy_auth` (all `supported` on Chromium). A
> direct profile launches without any proxy argument. Translation table and
> capability levels are documented in `docs/architecture/NETWORK_ARCHITECTURE.md`.

> **Stage 30 status (2026-10, ADR-007 amendment A30):** automation disclosure is
> retired — Keres never passes `--enable-automation`, so no launch ever shows
> the "Chrome is being controlled by automated test software" infobar and
> stock Chromium always presents `navigator.webdriver = false` (the Camoufox
> posture). A stored `true` declaration is ignored at launch and reported
> `Unsupported` by the matrix and audit. `fingerprint.behavior` is
> `unsupported`; the launch command carries a regression test proving no
> testing-UI flag is ever passed, for any preset.
>
> The managed Chrome-for-Testing runtime shows its own non-removable
> branding banner ("Chrome for Testing … only for automation testing").
> CfT ≥ v121 implements `--disable-infobars` (a flag regular Chrome does
> not have) to suppress it; Keres passes it for managed-CfT launches only,
> never for user-supplied system Chrome.
>
> **Stage 7A status (2026-08):** `behavior.navigator_webdriver` was controlled natively on
> stock Chromium via launch flags — `--enable-automation` when the manifest disclosed
> automation, and **no flag at all** when masked (stock Chromium already reports
> `navigator.webdriver=false` on a plain launch). The former
> `--disable-blink-features=AutomationControlled` switch was never adopted: it
> triggers Chrome's "unsupported command line flag" infobar (verified empirically with
> real chrome.exe).
> Capability matrix gains `fingerprint.media` (`unsupported` on stock; RFP/Chrome has no
> mediaDevices control) and `fingerprint.behavior` (`unsupported` since Stage 30 —
> disclosure retired, see above). Stock Chromium remains
> `unsupported` for canvas/graphics/fonts/audio — those surfaces move to a patched
> Chromium runtime through the patch pipeline (Stage 13+), never faked. See
> `stages/stage7a.md` and `decisions/ADR-007-engine-variant-and-hardening-policy.md`.

> **Stage 7 status (2026-08):** the Chromium provider now translates a profile's
> `EnvironmentManifest` into launch configuration via
> `engines/chromium/environment.rs` (`--lang`, `--accept-lang`,
> `--user-agent` when set, `--window-size`, `TZ` env var) inside
> `build_launch_command`. Fingerprint capability entries were added to the
> Chromium capability matrix: `browser_identity` and `locale` are `supported`,
> `timezone` and `display` are `partial`, and `graphics`, `canvas`, `fonts`, and
> `audio` are `unsupported` (engine-level control requires a patched runtime; see
> `decisions/ADR-006-engine-fork-strategy.md` and `build/CHROMIUM_PATCH_PIPELINE.md`).
> These values were validated against a live headless Chrome for Testing build.

> **Stage 4 status (2026-08):** a real `ChromiumProvider` is implemented behind
> the `RuntimeProvider` abstraction in `src-tauri/src/engines/chromium/`.
> Implemented: runtime discovery (env override → managed → system), managed
> acquisition via Chrome for Testing (`engine_install`; integrity via zip CRC-32
>
> - extracted binary must exist — the CfT manifest no longer publishes SHA-256
>   digests), launch configuration (allowlisted args in `launcher.rs`), spawn with
>   readiness polling, CDP endpoint discovery, capabilities, version detection
>   (Windows registry first to avoid hung `--version` probes on running browsers,
>   with a hard probe-timeout fallback), profile-bound `user-data-dir` isolation,
>   and scratch cleanup for profile-less runtimes. CDP is used for status only
>   (`/json/version` probe + short-lived WebSocket `Browser.getVersion`, the latter
>   connected via the `webSocketDebuggerUrl` the version endpoint returns);
>   automation, BiDi/Gecko, network/proxy handling, fingerprinting, and engine
>   updates/rollback remain later stages.

---

## 1. Purpose

The Chromium Engine provides Chromium-based browsing for Keres.

It is responsible for:

- Browser process lifecycle
- Chromium runtime discovery
- Profile isolation
- Launch configuration
- Browser automation connectivity
- Engine capabilities
- Runtime health
- Engine version management
- Engine-specific configuration

The Chromium Engine must remain behind the Keres Engine abstraction.

---

## 2. Position in the Architecture

```text
Keres Runtime
      │
      ▼
Engine Manager
      │
      ▼
Chromium Engine
      │
 ┌────┼───────────────┐
 │    │               │
Launch Process     Automation
 │                    │
 ▼                    ▼
Chromium            CDP
Process
```
````

The rest of Keres must not need to know how the Chromium executable is obtained, launched, patched, updated, or maintained.

---

## 3. Core Principle

Keres owns the **engine interface and runtime integration**, not necessarily the Chromium implementation.

The Chromium implementation may initially be provided by an external engine provider and may later be replaced by a Keres-maintained build.

```text
Chromium Engine Interface
          │
          ▼
   Engine Provider
          │
    ┌─────┴─────┐
    │           │
External      Keres
Provider      Chromium
```

This prevents Keres from becoming permanently dependent on a specific Chromium distribution.

---

## 4. Engine Provider Model

The Chromium Engine should support interchangeable providers.

Example:

```text
ChromiumEngine
      │
      ▼
ChromiumProvider
      │
 ┌────┴───────────────┐
 │                    │
External Provider   Keres Provider
```

An external provider could initially be used to accelerate development.

The provider must satisfy the same runtime contract regardless of implementation.

---

## 5. Provider Responsibilities

A Chromium provider is responsible for:

- Locating or downloading the Chromium runtime
- Verifying the runtime
- Reporting its version
- Starting Chromium
- Stopping Chromium
- Providing launch capabilities
- Exposing supported automation endpoints
- Reporting compatibility information

The provider must not own Keres profiles or application-level session state.

---

## 6. Chromium Runtime Lifecycle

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
   │     Verify
   │        │
   └────┬───┘
        ↓
Validate Runtime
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

## 7. Runtime Acquisition

Keres should support multiple runtime acquisition strategies.

```text
Bundled
Downloaded
Existing Local Runtime
Managed Runtime
```

The strategy should be hidden from normal users.

Example:

```text
User
 ↓
Launch Profile
 ↓
Keres checks Chromium
 ↓
Runtime available?
 ├── Yes → Launch
 └── No  → Acquire → Verify → Launch
```

---

## 8. Runtime Verification

Before execution, Keres should verify:

- File existence
- Expected executable
- Platform compatibility
- CPU architecture
- Version
- Integrity
- Provider compatibility

A runtime that fails validation must not be executed.

---

## 9. Runtime Directory

Managed Chromium runtimes should be stored separately from user profiles.

Example:

```text
Keres/
├── runtimes/
│   └── chromium/
│       ├── versions/
│       │   ├── <version-a>/
│       │   └── <version-b>/
│       └── active
│
└── profiles/
    ├── <profile-a>/
    └── <profile-b>/
```

This prevents browser updates from modifying profile data.

---

## 10. Profile Isolation

Every Chromium profile launched by Keres must have its own browser-data boundary.

Chromium supports overriding its user-data directory using `--user-data-dir`; Chromium documentation also notes that two running Chrome instances cannot share the same user-data directory. ([Chromium Git Repositories][1])

Keres therefore uses:

```text
Profile A
    ↓
User Data A

Profile B
    ↓
User Data B

Profile C
    ↓
User Data C
```

Never:

```text
Profile A ─┐
Profile B ─┼──> Shared User Data
Profile C ─┘
```

---

## 11. Profile Data Boundary

A Chromium profile may contain:

```text
Cookies
Local Storage
Session Storage
Cache
History
Preferences
Extensions
IndexedDB
Service Workers
Downloads
Browser State
```

These must remain associated with the correct Keres profile.

Keres should avoid modifying Chromium-managed data unless required by an explicit feature.

---

## 12. Process Model

Keres should treat the Chromium browser as an externally managed process tree.

```text
Keres Runtime
      │
      ▼
Chromium Browser Process
      │
 ┌────┼───────────────┐
 │    │               │
Renderer GPU       Network/
Processes Process   Utility
```

Chromium itself uses multiple processes for stability and security, including browser, renderer, GPU, network and utility processes. ([Chromium][2])

Keres should therefore manage the **browser process tree**, not attempt to independently manage every Chromium subprocess.

---

## 13. Process Ownership

Every Keres-launched Chromium instance must have:

```text
session_id
profile_id
process_id
engine_version
launch_time
automation_endpoint
```

The Process Manager maintains the relationship.

```text
Profile
   ↓
Session
   ↓
Browser PID
   ↓
Chromium Process Tree
```

---

## 14. Process Discovery

Keres must not blindly attach to arbitrary Chromium processes.

The runtime should only connect to browser instances that it launched or explicitly authorized.

This prevents:

- Accidental profile attachment
- Cross-profile automation
- Unauthorized browser control
- Incorrect session association

---

## 15. Launch Configuration

Chromium launch configuration is generated by the runtime.

Conceptually:

```text
ChromiumLaunchConfig
├── executable
├── user_data_dir
├── startup_url
├── network_config
├── automation_config
├── window_config
├── feature_config
└── provider_config
```

The final command line must be generated centrally rather than assembled independently by UI components.

---

## 16. Command-Line Arguments

Keres may use supported Chromium command-line switches where required.

Chromium officially documents command-line switches as a supported mechanism for launching Chromium with runtime options. ([Chromium][3])

Examples of legitimate runtime configuration include:

```text
--user-data-dir
--remote-debugging-port
```

Keres must maintain an explicit allowlist of arguments it controls.

The UI must not be allowed to inject arbitrary command-line arguments without validation.

---

## 17. Remote Debugging

Automation requires a controlled browser connection.

Conceptually:

```text
Chromium
   │
   ▼
Local Automation Endpoint
   │
   ▼
Automation Manager
```

Chromium supports remote debugging through a command-line switch such as `--remote-debugging-port`. ([Chromium][3])

The endpoint should:

- Bind locally by default.
- Use an allocated port where appropriate.
- Be associated with one Keres session.
- Never expose unnecessary external access.

---

## 18. CDP Architecture

Chromium automation uses the Chrome DevTools Protocol.

```text
Automation Manager
       ↓
CDP Adapter
       ↓
CDP Endpoint
       ↓
Chromium
```

The CDP adapter translates the Keres Automation API into Chromium-specific protocol operations.

---

## 19. CDP Abstraction

Keres should not expose raw CDP implementation details throughout the codebase.

Instead:

```text
Automation API
      ↓
CDP Adapter
      ↓
CDP Client
```

For example:

```text
navigate()
click()
type()
screenshot()
snapshot()
evaluate()
```

are Keres-level operations.

Only the CDP adapter should need to understand the corresponding protocol messages.

---

## 20. CDP Session Ownership

Each CDP connection must belong to exactly one Keres browser session.

```text
Session A → CDP Connection A
Session B → CDP Connection B
Session C → CDP Connection C
```

A CDP connection must never be reused across unrelated profiles.

---

## 21. Browser Readiness

Starting the Chromium process does not mean the browser is ready.

Keres should use a readiness sequence:

```text
Process Started
      ↓
Endpoint Available
      ↓
Browser Responds
      ↓
Target Available
      ↓
Automation Connected
      ↓
Session Ready
```

Timeouts must exist at every stage.

---

## 22. Browser Shutdown

Normal shutdown:

```text
Stop Session
     ↓
Disconnect Automation
     ↓
Request Browser Shutdown
     ↓
Wait
     ↓
Verify Process Exit
     ↓
Cleanup Runtime State
```

If graceful shutdown fails, the Process Manager may perform controlled termination.

---

## 23. Crash Handling

If Chromium crashes:

```text
Chromium Exit
      ↓
Process Manager Detects
      ↓
Session Marked Crashed
      ↓
CDP Disconnected
      ↓
Resources Cleaned
      ↓
Profile State Preserved
      ↓
User Notified
```

The crash of one profile must not terminate other Keres sessions.

---

## 24. Automatic Restart

Automatic restart must be explicit.

Possible policies:

```text
Never
On Crash
Always
```

The default should favor predictable behavior.

Repeated crashes should trigger a failure state instead of an infinite restart loop.

---

## 25. Browser Version Management

Keres must track Chromium versions independently from Keres versions.

Example:

```text
Keres
  1.0.0

Chromium
  140.x

Provider
  1.2.x
```

A Keres update does not necessarily require a Chromium update.

A Chromium update does not necessarily require a Keres application update.

---

## 26. Version Compatibility

The runtime should maintain compatibility information:

```text
Engine Version
Provider Version
Keres Runtime Version
Automation Compatibility
Profile Schema Compatibility
```

Before activating a new engine version:

```text
Download
   ↓
Verify
   ↓
Launch Test
   ↓
Automation Test
   ↓
Profile Test
   ↓
Activate
```

---

## 27. Multiple Engine Versions

Keres may retain multiple Chromium versions:

```text
runtimes/chromium/
├── 140.x
├── 141.x
└── 142.x
```

Only one may be designated active by default.

Older versions may remain available temporarily for compatibility or rollback.

---

## 28. Fingerprint Architecture

Fingerprint-related behavior belongs to the engine/provider boundary.

```text
Keres Profile
      ↓
Environment Configuration
      ↓
Chromium Provider
      ↓
Engine Behavior
```

Keres should not spread fingerprint-specific implementation throughout:

- Profile Manager
- MCP
- UI
- Automation Manager
- Storage Manager

---

## 29. Fingerprint Configuration

The profile may contain high-level environment characteristics such as:

```text
Operating Environment
Locale
Timezone
Screen Configuration
Browser Characteristics
Graphics Characteristics
```

The engine provider is responsible for translating supported configuration into actual browser behavior.

---

## 30. Coherence

Keres must treat browser environment configuration as a coherent configuration rather than a collection of unrelated switches.

Conceptually:

```text
Environment Seed
      ↓
Environment Profile
      ↓
Browser Characteristics
      ├── Locale
      ├── Timezone
      ├── Display
      ├── Graphics
      └── Other Supported Values
```

The architecture must avoid allowing users to create obviously contradictory configurations through arbitrary manual values.

---

## 31. Choices Over Configuration

The Keres UI should expose high-level choices rather than raw Chromium internals.

Prefer:

```text
Environment
[ Recommended ]
[ Desktop ]
[ Laptop ]
[ Custom ]
```

over exposing dozens of low-level browser parameters.

The runtime remains capable of representing the underlying configuration.

---

## 32. Engine Provider and Fingerprinting

Keres should not assume that every Chromium provider supports every environment capability.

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

Unsupported capabilities must be reported explicitly.

---

## 33. No False Guarantees

The Chromium Engine must not claim:

```text
"Undetectable"
"Impossible to block"
"Guaranteed account survival"
```

Browser fingerprinting is only one part of a website's security and abuse-detection systems.

Keres should describe capabilities accurately.

---

## 34. Network Integration

Network configuration is supplied by the Network Manager.

```text
Profile
   ↓
Network Manager
   ↓
Chromium Launch Configuration
   ↓
Chromium
```

The Chromium Engine must not maintain its own independent proxy configuration system.

---

## 35. Extensions

Extensions belong to the Chromium profile.

```text
Profile
   ↓
Browser Data
   ↓
Extensions
```

Keres should distinguish between:

```text
Profile Extensions
Keres Internal Extensions
Provider Components
```

Internal components must not be exposed as ordinary user extensions.

---

## 36. Downloads

Downloads must remain associated with the correct profile/session.

```text
Session
   ↓
Download Manager
   ↓
Profile Download Directory
```

Keres should expose download events to the Automation Manager where supported.

---

## 37. Screenshots

Screenshots should be handled through the Automation Layer.

```text
MCP / Playwright
      ↓
Automation API
      ↓
CDP
      ↓
Chromium
```

The Chromium Engine should provide the underlying capability without owning the higher-level workflow.

---

## 38. Browser Windows and Tabs

Keres should maintain a distinction between:

```text
Keres Profile
Keres Session
Browser Window
Browser Tab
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

The Automation Manager owns higher-level tab/window operations.

---

## 39. Browser Events

The Chromium adapter should normalize important browser events.

Examples:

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

Events must include the relevant session identifier.

---

## 40. Health Monitoring

The Chromium Engine should expose health information:

```text
Engine State
├── Installed
├── Valid
├── Starting
├── Ready
├── Running
├── Unresponsive
├── Crashed
└── Stopped
```

Health monitoring must not rely solely on the OS process existing.

A running process that no longer responds should be treated as unhealthy.

---

## 41. Resource Monitoring

Keres may track:

```text
CPU
Memory
Process Count
Session Count
Automation Connections
```

Chromium itself uses multiple processes, so resource monitoring should consider the entire session process tree rather than only the browser PID. ([Chromium][2])

---

## 42. Performance

The Chromium Engine should minimize unnecessary overhead.

Important metrics:

```text
Runtime acquisition time
Browser startup time
Automation connection time
First navigation time
Memory per active session
CPU usage
Shutdown time
```

Keres should not introduce polling where event-driven browser notifications are available.

---

## 43. Memory Management

A Chromium session can consume substantially more memory than the Keres application itself.

Therefore:

```text
Keres UI
    +
Keres Runtime
    +
Chromium Process Tree
```

must be considered when calculating total application resource usage.

The runtime should expose session-level resource information where practical.

---

## 44. Concurrency

Multiple Chromium profiles must be independently launchable.

```text
Keres Runtime
│
├── Session A → Chromium A
├── Session B → Chromium B
├── Session C → Chromium C
└── Session D → Chromium D
```

One session's automation or crash must not corrupt another session.

---

## 45. Concurrency Limits

Keres should not impose an arbitrary low profile limit at the architecture level.

Instead, runtime limits should depend on:

```text
Available RAM
CPU
GPU
Operating System
Active Tabs
Website Workload
```

The UI may recommend a safe concurrency level.

---

## 46. Security Boundary

The Chromium browser is an untrusted-content execution environment.

```text
Untrusted Web
      ↓
Chromium Renderer
      ↓
Chromium Security Boundary
      ↓
Keres Runtime
```

Keres must not weaken Chromium's security architecture unnecessarily.

Chromium's multi-process and sandbox architecture is specifically designed to limit the impact of compromised or malfunctioning web content. ([Chromium][2])

---

## 47. Sandbox

Keres should preserve Chromium's normal sandbox/security mechanisms unless there is a documented, tested reason not to.

Disabling security features merely to simplify automation is prohibited.

---

## 48. Renderer Isolation

Keres does not need to implement Chromium's renderer isolation itself.

Chromium owns:

```text
Browser Process
      ↓
Renderer Processes
      ↓
Site Isolation
```

Keres owns the higher-level boundary:

```text
Profile A
    ↓
Chromium Instance A

Profile B
    ↓
Chromium Instance B
```

---

## 49. IPC

Keres should not attempt to replace Chromium's internal IPC.

Chromium internally uses IPC mechanisms between browser and renderer processes. ([Chromium][4])

Keres communicates with Chromium through supported external interfaces such as:

```text
Process
CDP
Command-line configuration
```

---

## 50. External Engine Dependencies

The Chromium Engine may depend on:

- Chromium source
- Chromium binaries
- Provider runtime
- CDP implementation
- Platform-specific libraries

These dependencies must be isolated from the rest of Keres.

---

## 51. Legal and Licensing Boundary

Every Chromium provider must have its licensing requirements documented before distribution.

The Keres codebase must distinguish:

```text
Keres Source
Chromium Source
Chromium Binary
Third-Party Provider
Third-Party Components
```

No third-party engine binary should be redistributed until its distribution rights have been verified.

---

## 52. Provider Replacement

Replacing a Chromium provider should not require rewriting:

```text
Profile Manager
Session Manager
Automation Manager
MCP
UI
Storage
Network Manager
```

Only the provider/engine integration should change.

---

## 53. Testing

The Chromium Engine requires:

### Runtime Tests

- Runtime discovery
- Runtime verification
- Launch
- Shutdown
- Crash detection
- Version detection

### Profile Tests

- Separate user-data directories
- Persistent cookies
- Persistent sessions
- Profile isolation

### Automation Tests

- CDP connection
- Navigation
- Click
- Input
- Screenshot
- Tab management
- Browser events

### Failure Tests

- Missing binary
- Corrupt binary
- Invalid executable
- Port conflict
- Browser crash
- CDP timeout
- Unexpected process exit

---

## 54. Engine Compatibility Tests

Every new Chromium runtime should pass:

```text
Runtime Launch
       ↓
Profile Creation
       ↓
Browser Startup
       ↓
CDP Connection
       ↓
Navigation
       ↓
Automation
       ↓
Profile Persistence
       ↓
Clean Shutdown
```

Only after these tests pass should the runtime become active.

---

## 55. Update Strategy

Chromium updates should follow:

```text
New Runtime
      ↓
Integrity Verification
      ↓
Compatibility Tests
      ↓
Automation Tests
      ↓
Profile Tests
      ↓
Performance Tests
      ↓
Activation
```

Failed versions remain inactive.

---

## 56. Rollback

The runtime must retain a previously known-good version where practical.

```text
Active
  ↓
New Version
  ↓
Validation
  │
  ├── Success → New Active
  │
  └── Failure → Previous Active
```

Profile data must remain untouched during engine rollback.

---

## 57. Architecture Directory

Conceptually:

```text
runtime/
└── engines/
    ├── mod.rs
    ├── manager.rs
    ├── chromium/
    │   ├── mod.rs
    │   ├── provider.rs
    │   ├── launcher.rs
    │   ├── process.rs
    │   ├── capabilities.rs
    │   ├── health.rs
    │   ├── version.rs
    │   └── cdp/
    │       ├── client.rs
    │       ├── connection.rs
    │       └── events.rs
    │
    └── gecko/
        └── ...
```

Exact structure may change during implementation.

---

## 58. Runtime Interfaces

The engine should expose concepts similar to:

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

The exact API should be defined during implementation rather than prematurely locking the entire runtime.

---

## 59. Responsibility Boundaries

### Chromium Engine Owns

```text
Chromium Runtime
Process Launch
Process Health
Engine Capabilities
CDP Connectivity
Engine Version
Engine-Specific Configuration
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
Network Configuration
Proxy Configuration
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

## 60. What Chromium Engine Must Not Own

The Chromium Engine must not own:

- User accounts
- Profile CRUD
- MCP permissions
- AI-agent state
- Application UI
- Billing
- Cloud synchronization
- User-facing workflow definitions

This keeps the engine replaceable.

---

## 61. Final Architecture

```text
                         Keres Runtime
                              │
                       ┌──────▼──────┐
                       │EngineManager│
                       └──────┬──────┘
                              │
                    Chromium Engine API
                              │
                    ┌─────────▼─────────┐
                    │ Chromium Provider │
                    └─────────┬─────────┘
                              │
                    ┌─────────┴─────────┐
                    │                   │
             Runtime Provider      Keres Provider
                    │              (Future)
                    ▼
                Chromium
                    │
        ┌───────────┼────────────┐
        │           │            │
     Browser     Renderer       GPU/
     Process     Processes      Utility
        │
        ▼
       CDP
        │
        ▼
   Automation Manager
        │
   ┌────┴─────┐
   │          │
Playwright   MCP
```

---

## 62. Architectural Goal

> **Keres should be able to use a Chromium implementation without becoming dependent on that implementation.**

The Chromium Engine is therefore a replaceable runtime layer, not the identity of Keres itself.

This allows Keres to:

- Start with an existing Chromium provider.
- Move to a Keres-maintained Chromium build later.
- Change providers without redesigning the application.
- Keep profiles stable across engine upgrades where compatible.
- Expose one automation interface to Playwright and MCP.
- Keep engine complexity invisible to normal users.

> **Keres owns the browser experience and runtime architecture; Chromium is an implementation behind that architecture.**

```

```

[1]: https://chromium.googlesource.com/chromium/src/%2Bshow/HEAD/docs/user_data_dir.md?utm_source=chatgpt.com "docs/user_data_dir.md - chromium/src - Git at Google"
[2]: https://www.chromium.org/developers/design-documents/multi-process-architecture/?utm_source=chatgpt.com "Multi-process Architecture"
[3]: https://www.chromium.org/developers/how-tos/run-chromium-with-flags/?utm_source=chatgpt.com "Run Chromium with command-line switches"
[4]: https://www.chromium.org/developers/design-documents/inter-process-communication/?utm_source=chatgpt.com "Inter-process Communication (IPC)"
