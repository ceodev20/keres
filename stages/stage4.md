````markdown
# Stage 4 — Chromium Engine

**Status:** Implemented (2026-08)

## Stage 4 status

This stage is implemented and verified:

- Chromium engine provider behind the `RuntimeProvider` abstraction (`src-tauri/src/engines/chromium/`): runtime resolution, launch configuration, spawn with readiness polling, CDP endpoint discovery, lifecycle, capabilities, and version detection.
- Managed runtime acquisition (`engine_install`): Chrome for Testing manifest, download, SHA-256 verification, zip extraction (zip-slip guarded), and versioned layout under `<runtime_dir>/chromium/`.
- Runtime resolution order: `KERES_CHROMIUM_PATH` env override → managed installation → discovered system browser (Chrome/Edge/Chromium/Brave on Windows; macOS/Linux candidates).
- Profile integration: profile-bound runtimes use the profile's `browser_data_dir`; profile-less runtimes use a throwaway scratch directory cleaned up on stop. Proxy-mode profiles are refused at launch (`NETWORK_PROXY_NOT_SUPPORTED`) until Stage 8.
- CDP integration (status only): HTTP `/json/version` readiness/health probe and a minimal WebSocket `Browser.getVersion` client (`runtime_cdp_status`). Full automation belongs to later stages.
- New commands: `engine_status`, `engine_install`, `runtime_cdp_status`; `runtime_start`/`runtime_restart`/`profile_launch` are async off the UI thread.
- New `Engine` error category with codes `ENGINE_RUNTIME_UNAVAILABLE`, `ENGINE_RUNTIME_INVALID`, `ENGINE_RUNTIME_DOWNLOAD_FAILED`, `ENGINE_RUNTIME_VERIFY_FAILED`, `ENGINE_NOT_SUPPORTED`, `ENGINE_STARTUP_FAILED`, `ENGINE_STARTUP_TIMEOUT`, `ENGINE_CDP_CONNECT_FAILED`, `ENGINE_CDP_RESPONSE_TIMEOUT`, `NETWORK_PROXY_NOT_SUPPORTED`.
- Frontend: `ErrorCategory.Engine`, engine status store/service, Chromium status banner with install action, and per-runtime CDP probe on the Runtimes page.
- Tests: 181 Rust tests (38 new) including a `KERES_TEST_CHROMIUM=1`-gated live test that launches a real headless Chromium, discovers the CDP endpoint, queries `Browser.getVersion`, stops it, and verifies scratch cleanup. 34 TS tests.
- Verified: `cargo fmt`, `cargo clippy -D warnings`, `cargo test`, `cargo check --release`, `npm lint/typecheck/format:check/test/build` all green.

> **Note:** a full `chrome.exe --version` can hang indefinitely on some machines; version detection uses a hard 3 s probe timeout (`VERSION_PROBE_TIMEOUT`) and skips unresponsive binaries.

## Objective

Integrate Chromium into Keres as the first production browser engine while keeping the engine isolated behind the Runtime and Engine Provider abstractions.

Keres should reuse suitable open-source Chromium infrastructure wherever possible rather than maintaining an unnecessary Chromium fork.

---

## 1. Chromium Engine Provider

Implement the Chromium-specific runtime provider.

```text
Runtime Manager
      ↓
Engine Provider
      ↓
Chromium Provider
      ↓
Chromium Runtime
````

Responsibilities:

* Locate Chromium runtime
* Validate installation
* Build launch configuration
* Start Chromium
* Detect readiness
* Discover CDP endpoint
* Monitor process
* Stop Chromium
* Report capabilities
* Report version

---

## 2. Chromium Runtime Distribution

Define how Keres obtains the Chromium runtime.

Support the architecture for:

```text
Keres Application
       │
       ↓
Chromium Runtime Manager
       │
       ├── Bundled Runtime
       ├── Managed Runtime
       └── Development Runtime
```

The production strategy should allow Keres to use a maintained compatible Chromium-based runtime instead of requiring Keres to maintain Chromium itself.

Runtime source, version, checksum, license, and update channel must be recorded.

---

## 3. Runtime Validation

Before launching Chromium, verify:

* Binary exists
* Binary is executable
* Supported platform
* Supported architecture
* Expected version
* Runtime integrity
* Required dependencies

Invalid runtimes must produce actionable errors.

---

## 4. Profile Integration

Connect Stage 3 profiles to Chromium.

```text
Profile
   ↓
Runtime Manager
   ↓
Chromium Provider
   ↓
Chromium
   ↓
Profile Storage
```

Each Chromium instance must use the profile's isolated persistent data directory.

Keres must never accidentally launch two profiles against the same browser data directory.

---

## 5. Chromium Launch Configuration

Create a dedicated Chromium launch configuration.

Conceptually:

```text
ChromiumLaunchConfig
├── executable
├── user_data_dir
├── headless
├── debugging
├── proxy
├── environment
├── window
└── additional_capabilities
```

Engine-specific launch arguments must remain inside the Chromium provider.

The Runtime Manager must not contain Chromium flags.

---

## 6. CDP Integration

Establish the first browser control protocol.

```text
Chromium
    ↓
CDP
    ↓
Chromium Adapter
    ↓
Keres Runtime
```

Support:

* CDP endpoint discovery
* Connection establishment
* Connection health
* Disconnect handling
* Protocol version detection
* Basic target discovery

Full automation belongs to later stages.

---

## 7. Chromium Lifecycle

Implement:

```text
Create Runtime
      ↓
Start Chromium
      ↓
Wait for Readiness
      ↓
Discover CDP
      ↓
Running
      ↓
Monitor
      ↓
Stop
      ↓
Cleanup
```

Startup failures must clean up partially created processes and temporary resources.

---

## 8. Chromium Capability Detection

Expose capabilities through the generic runtime capability system.

Example:

```text
ChromiumCapabilities
├── cdp
├── screenshots
├── javascript
├── downloads
├── network
├── tabs
└── extensions
```

Capabilities must be discovered from the actual runtime/version where practical.

Do not assume every Chromium build has identical capabilities.

---

## 9. Browser Window Management

Support the foundation for:

* Visible browser window
* Headless mode
* Window creation
* Window state
* Window close
* Basic window dimensions

The desktop UI should not directly manipulate Chromium processes.

---

## 10. Chromium Storage Isolation

Verify that separate profiles produce separate Chromium environments.

Test isolation of:

* Cookies
* Local storage
* IndexedDB
* Cache
* Service workers
* Sessions
* Extensions
* Browser preferences

Example:

```text
Profile A
   ↓
Chromium Data A

Profile B
   ↓
Chromium Data B
```

No shared `user-data-dir`.

---

## 11. Network Integration Boundary

Connect the profile network configuration to Chromium's launch configuration.

Support the abstraction for:

```text
Direct
HTTP
HTTPS
SOCKS5
```

Full proxy management and advanced network functionality remain in Stage 8.

Stage 4 only establishes the Chromium integration boundary.

---

## 12. Engine Configuration Boundary

Chromium-specific settings must be isolated:

```text
Profile Configuration
        ↓
Chromium Adapter
        ↓
ChromiumLaunchConfig
        ↓
Chromium
```

Do not expose raw Chromium flags as the primary user configuration model.

Keres should translate high-level choices into engine-specific configuration.

---

## 13. External Engine Integration

When using third-party Chromium projects or components:

* Verify license compatibility
* Track upstream version
* Record upstream repository
* Record modifications
* Maintain dependency metadata
* Avoid unnecessary source forks
* Keep the integration replaceable

The architecture must allow Keres to replace one Chromium implementation with another without redesigning the runtime system.

---

## 14. Chromium Version Management

Track:

```text
Keres Version
Chromium Version
Engine Provider Version
CDP Version
```

Compatibility must be validated before a runtime becomes available.

Example:

```text
Keres
  ↓
Engine Compatibility
  ↓
Chromium Version
  ↓
CDP Compatibility
```

---

## 15. Crash Recovery

Detect:

* Chromium startup failure
* Unexpected process exit
* CDP disconnect
* Corrupted runtime state
* Profile lock conflicts

Recovery should:

1. Detect failure
2. Update runtime state
3. Disconnect clients
4. Clean resources
5. Preserve profile data
6. Provide a recoverable error

Automatic restart should only occur when explicitly requested by the runtime/session policy.

---

## 16. Chromium Diagnostics

Provide diagnostic information:

```text
Chromium
├── Version
├── Executable
├── Process ID
├── Profile ID
├── CDP endpoint
├── Runtime state
├── Startup duration
└── Last error
```

Sensitive information such as credentials must never appear in diagnostics or logs.

---

## 17. Testing

Test:

### Runtime

* Chromium starts
* Chromium stops
* Chromium restarts
* Crash detection
* Cleanup

### Profiles

* Profile A remains isolated from Profile B
* Multiple profiles launch simultaneously
* Profile survives browser restart
* Profile data persists

### CDP

* Endpoint discovery
* Connection
* Disconnect
* Reconnect
* Target discovery

### Compatibility

Test supported:

* Windows
* macOS
* Linux
* x64
* ARM64 where supported

---

## Architecture

```text
                         Keres
                           │
                    Runtime Manager
                           │
                    Engine Provider
                           │
                  Chromium Provider
                           │
                ┌──────────┴──────────┐
                ↓                     ↓
         Launch Manager          CDP Adapter
                ↓                     ↓
          Chromium Process        CDP
                │
                ↓
          Profile Storage
```

---

## Important Boundaries

### Runtime Manager

Knows:

```text
Start
Stop
Health
Process
Endpoint
State
```

Does not know Chromium flags.

### Chromium Provider

Knows:

```text
Chromium binary
Chromium launch configuration
Chromium readiness
Chromium CDP
Chromium capabilities
```

### Profile System

Knows:

```text
Profile identity
Profile storage
Profile configuration
```

It does not know how Chromium internally works.

### CDP Adapter

Knows:

```text
CDP protocol
Targets
Connections
Protocol capabilities
```

It does not own profile or runtime lifecycle.

---

## Non-Goals

Stage 4 must not implement:

* Advanced fingerprint spoofing
* Custom fingerprint generation
* Gecko
* BiDi
* Full automation API
* MCP
* Playwright integration
* AI agents
* Detection testing
* Enterprise features
* Cloud synchronization

---

## Exit Criteria

Stage 4 is complete when:

* Keres can obtain a supported Chromium runtime.
* Keres can validate the runtime.
* A Keres profile can launch Chromium.
* Chromium uses isolated profile storage.
* Multiple Chromium profiles can run simultaneously.
* Chromium lifecycle is managed by the Runtime Manager.
* CDP can be discovered and connected.
* Chromium crashes are detected and cleaned up.
* Chromium capabilities are exposed through the generic runtime model.
* Network configuration can be passed through the engine boundary.
* Chromium-specific logic is isolated from the rest of Keres.
* Runtime/version information is tracked.
* Tests verify profile isolation and runtime reliability.

---

## Stage 4 Principle

> **Keres owns the runtime experience, not Chromium itself.**

Use existing Chromium infrastructure where it is technically and legally appropriate. Keep the engine replaceable, isolate Chromium-specific complexity behind the provider, and invest Keres' engineering effort in the runtime, profile, automation, and AI layers that differentiate the product.

```
```
