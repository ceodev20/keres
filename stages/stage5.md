````markdown
# Stage 5 — Gecko Engine

**Status:** Implemented (2026-08)

## Stage 5 status

This stage is implemented and verified:

- Gecko engine provider behind the same `RuntimeProvider` abstraction as Chromium (`src-tauri/src/engines/gecko/`): runtime resolution, launch configuration, profile preparation, spawn with readiness polling, BiDi endpoint discovery, lifecycle, capabilities, and version detection.
- Runtime resolution order: `KERES_GECKO_PATH` env override → managed installation → discovered system Firefox (`LOCALAPPDATA\..\Mozilla Firefox\firefox.exe` / `PROGRAMFILES[ (X86)]\Mozilla Firefox\firefox.exe`; `/Applications/Firefox.app/...`; `/usr/bin/firefox`/`firefox-esr`).
- Managed runtime acquisition (`engine_install`, Windows-only): the official Firefox MSI is downloaded from Mozilla's FTP and extracted with `msiexec /a /qn TARGETDIR=<versions>/<version>/` (no elevation, no system install), then the real Firefox root is located inside the extracted tree (bounded scan for `firefox.exe` with a sibling `browser/omni.ja`). **Mozilla publishes no Windows `.zip`** — only `.exe`/`.msi` — so the original zip plan was replaced by MSI administrative extraction (see `decisions/ADR-004-gecko-runtime-acquisition.md`). Non-Windows returns a structured error (`ENGINE_RUNTIME_DOWNLOAD_FAILED`).
- Launch: proven flags `--profile <dir> -no-remote --remote-debugging-port <port> [-headless] <startup_url>` with `MOZ_CRASHREPORTER_DISABLE=1`; profile-bound runtimes use the profile's `browser_data_dir` as the Firefox profile and receive an allowlisted `user.js` (`profile_adapter.rs`), profile-less runtimes use a throwaway scratch directory cleaned up on stop.
- BiDi integration (status only): Firefox's remote agent exposes **only** a WebSocket at `ws://127.0.0.1:<port>/session` — there is no HTTP `/json/version` (verified against a live 153.0.4 instance). Readiness/health is a TCP connect to the debug port (`runtime/health.rs` branches on `endpoint.protocol`); `runtime_bidi_status` opens a short-lived session, runs `session.new` + `browsingContext.getTree`, and closes the connection (which ends the session — no `session.end` needed).
- Shared-layer cleanup: `engines/errors.rs` messages neutralized ("the browser runtime"), `ENGINE_NOT_SUPPORTED` removed (Gecko now exists), BiDi codes added; `EngineStatus`/`EngineInstallResult`/`RuntimeSource`/`ResolvedExecutable` moved to `engines/mod.rs`; `engine_status`/`engine_install` now take an `engine` argument; shared helpers extracted to `engines/common/` (`archive`, `download`, `ports`, `process`, `version_probe`, `test_support`) and Chromium refactored to use them.
- Frontend: per-engine status map in the engine store, one banner per engine with an Install action, and a protocol-aware endpoint probe (`CDP` → `runtime_cdp_status`, `BIDI` → `runtime_bidi_status`) on the Runtimes page.
- Tests: 230 Rust tests (49 new) including a `KERES_TEST_GECKO=1`-gated live test that launches a real headless Firefox, discovers the BiDi endpoint, opens a session, lists contexts, stops it, and verifies scratch cleanup. 36 TS tests (2 new).
- Verified: `cargo fmt`, `cargo clippy -D warnings`, `cargo test`, `cargo check --release`, `npm lint/typecheck/format:check/test/build` all green.

> **Note:** Firefox BiDi floods can drop in-flight responses, so the BiDi client sends one command at a time and awaits each response (`bidi/client.rs`).

## Objective

Integrate Gecko as Keres' second browser engine while preserving the same Runtime, Profile, Session, and Automation abstractions used by Chromium.

Keres should reuse suitable open-source Gecko/Firefox infrastructure where possible rather than maintaining an unnecessary Firefox fork.

---

## 1. Gecko Engine Provider

Implement the Gecko-specific runtime provider.

```text
Runtime Manager
      ↓
Engine Provider
      ↓
Gecko Provider
      ↓
Gecko Runtime
````

Responsibilities:

* Locate Gecko/Firefox runtime
* Validate installation
* Build launch configuration
* Start Gecko
* Detect readiness
* Discover BiDi endpoint
* Monitor process
* Stop Gecko
* Report capabilities
* Report version

---

## 2. Gecko Runtime Distribution

Define how Keres obtains the Gecko runtime.

Support:

```text
Keres
  │
  ↓
Gecko Runtime Manager
  │
  ├── Bundled Runtime
  ├── Managed Runtime
  └── Development Runtime
```

The production implementation should prefer a maintained compatible Gecko-based runtime.

Track:

* Runtime source
* Version
* Architecture
* Platform
* License
* Checksum
* Update channel

---

## 3. Runtime Validation

Before launching Gecko, verify:

* Binary exists
* Binary is executable
* Platform compatibility
* Architecture compatibility
* Supported version
* Runtime integrity
* Required dependencies

Invalid runtimes must fail before creating a browser session.

---

## 4. Profile Integration

Connect Keres profiles to Gecko.

```text
Profile
   ↓
Runtime Manager
   ↓
Gecko Provider
   ↓
Gecko
   ↓
Profile Storage
```

Each profile must receive an isolated Gecko/Firefox profile directory.

Keres must never accidentally launch two independent profiles using the same persistent browser data.

---

## 5. Gecko Profile Mapping

Create a Gecko-specific profile adapter.

The adapter translates the generic Keres profile configuration into Gecko-compatible configuration.

```text
Keres Profile
     ↓
Gecko Profile Adapter
     ↓
Firefox/Gecko Profile
```

Do not expose raw Firefox preferences as the primary Keres configuration model.

---

## 6. WebDriver BiDi Integration

Establish WebDriver BiDi as Gecko's primary browser-control protocol.

```text
Gecko
  ↓
WebDriver BiDi
  ↓
Gecko Adapter
  ↓
Keres Runtime
```

Support the foundation for:

* Endpoint discovery
* Connection
* Disconnection
* Reconnection
* Session discovery
* Protocol version/capability detection
* Basic browsing context discovery

Full automation belongs to later stages.

---

## 7. Gecko Lifecycle

Implement:

```text
Create Runtime
      ↓
Start Gecko
      ↓
Wait for Readiness
      ↓
Discover BiDi
      ↓
Running
      ↓
Monitor
      ↓
Stop
      ↓
Cleanup
```

Startup failures must clean up partially initialized processes and resources.

---

## 8. Gecko Capabilities

Expose Gecko capabilities through the generic runtime capability model.

Example:

```text
GeckoCapabilities
├── bidi
├── screenshots
├── javascript
├── downloads
├── network
├── tabs
└── extensions
```

Capabilities should be determined from the actual runtime where practical.

Do not assume Chromium and Gecko expose identical capabilities.

---

## 9. Browser Window Management

Support the common window abstraction established in Stage 4.

```text
Browser Window
├── visible
├── headless
├── width
├── height
├── state
└── lifecycle
```

Engine-specific implementation remains inside the Gecko provider.

---

## 10. Storage Isolation

Verify independent Gecko profile storage.

Test isolation of:

* Cookies
* Local storage
* IndexedDB
* Cache
* Service workers
* History
* Preferences
* Extensions
* Downloads

Example:

```text
Profile A
   ↓
Gecko Data A

Profile B
   ↓
Gecko Data B
```

---

## 11. Network Integration Boundary

Connect the profile network abstraction to Gecko.

Support the engine boundary for:

```text
Direct
HTTP
HTTPS
SOCKS5
```

Advanced proxy management remains part of Stage 8.

---

## 12. Gecko Configuration Boundary

Keep Gecko-specific configuration inside the Gecko provider.

```text
Profile Configuration
        ↓
Gecko Adapter
        ↓
GeckoLaunchConfig
        ↓
Gecko
```

Do not allow Gecko-specific preferences or command-line arguments to leak throughout Keres.

---

## 13. Open-Source Gecko Integration

Evaluate suitable open-source Gecko projects and components before implementing custom functionality.

Possible integration sources may include:

* Firefox/Gecko
* Camoufox
* Other compatible Gecko-based projects

For every external component:

* Verify license
* Verify commercial-use rights
* Track upstream version
* Track modifications
* Record source repository
* Document patches
* Avoid unnecessary forks
* Keep the provider replaceable

Keres should integrate upstream work rather than permanently coupling itself to one project unless there is a strong technical reason.

---

## 14. Gecko Version Management

Track:

```text
Keres Version
Gecko Version
Engine Provider Version
BiDi Version
```

Validate compatibility before enabling a runtime.

```text
Keres
  ↓
Engine Compatibility
  ↓
Gecko Version
  ↓
BiDi Compatibility
```

---

## 15. Crash Recovery

Detect:

* Startup failure
* Unexpected Gecko exit
* BiDi disconnect
* Profile lock conflicts
* Corrupted runtime state

Recovery:

```text
Failure
  ↓
Detect
  ↓
Update Runtime State
  ↓
Disconnect Clients
  ↓
Cleanup
  ↓
Preserve Profile
  ↓
Report Error
```

Automatic restart should be controlled by runtime/session policy.

---

## 16. Gecko Diagnostics

Expose:

```text
Gecko
├── Version
├── Executable
├── Process ID
├── Profile ID
├── BiDi endpoint
├── Runtime state
├── Startup duration
└── Last error
```

Never expose credentials, cookies, tokens, or other sensitive profile data through diagnostics.

---

## 17. Cross-Engine Contract

After Stage 5, Chromium and Gecko must satisfy the same high-level runtime contract.

```text
                 Keres Runtime
                       │
             Engine Provider API
                 /           \
                ↓             ↓
           Chromium          Gecko
               ↓                ↓
              CDP              BiDi
```

The rest of Keres should be able to ask:

```text
start()
stop()
health()
capabilities()
endpoint()
version()
```

without knowing which engine is running.

---

## 18. Capability Differences

Keres must not force false parity between engines.

For example:

```text
Feature
   ↓
Supported?
   ├── Chromium → Yes
   └── Gecko    → No
```

The capability system should allow:

* Supported
* Unsupported
* Partially supported
* Version dependent

The UI and Automation API can then make appropriate decisions.

---

## 19. Testing

### Runtime

* Gecko starts
* Gecko stops
* Gecko restarts
* Crash detection
* Cleanup

### Profiles

* Profile isolation
* Persistent data
* Multiple concurrent profiles
* Restart persistence

### BiDi

* Endpoint discovery
* Connection
* Session creation
* Disconnect
* Reconnect
* Browsing-context discovery

### Cross-Engine

Run common runtime tests against:

```text
Chromium
Gecko
```

The same test contract should be used wherever the capability exists.

---

## Architecture

```text
                         Keres
                           │
                    Runtime Manager
                           │
                    Engine Provider
                           │
                     Gecko Provider
                           │
                ┌──────────┴──────────┐
                ↓                     ↓
         Launch Manager          BiDi Adapter
                ↓                     ↓
          Gecko Process           WebDriver BiDi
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

Does not know Gecko-specific launch arguments.

### Gecko Provider

Knows:

```text
Gecko binary
Gecko configuration
Gecko readiness
Gecko BiDi
Gecko capabilities
```

### Profile System

Knows:

```text
Profile identity
Profile storage
Profile configuration
```

It does not know Firefox internals.

### BiDi Adapter

Knows:

```text
WebDriver BiDi
Connections
Sessions
Browsing contexts
Protocol capabilities
```

It does not own profile or runtime lifecycle.

---

## Non-Goals

Stage 5 must not implement:

* Advanced fingerprint architecture
* Fingerprint spoofing
* Custom Gecko patching
* Full automation API
* MCP
* Playwright
* AI agents
* Detection testing
* Enterprise features
* Cloud synchronization

---

## Exit Criteria

Stage 5 is complete when:

* Keres can obtain a supported Gecko runtime.
* Keres can validate the runtime.
* A Keres profile can launch Gecko.
* Gecko uses isolated persistent profile storage.
* Multiple Gecko profiles can run simultaneously.
* Gecko lifecycle is controlled by the Runtime Manager.
* BiDi can be discovered and connected.
* Gecko crashes are detected and cleaned up.
* Gecko capabilities are exposed through the generic runtime model.
* Network configuration can pass through the engine boundary.
* Gecko-specific logic is isolated inside the provider.
* Gecko/version information is tracked.
* Chromium and Gecko satisfy the same high-level runtime contract.
* Cross-engine runtime tests pass.

---

## Stage 5 Principle

> **Gecko is a replaceable engine, not the foundation of Keres.**

Keres should own the orchestration, profile, automation, and user experience layers while reusing and integrating mature Gecko/Firefox infrastructure wherever practical.

```
```
