````markdown
# Keres Browser — Engine Compatibility

**Version:** 1.1  
**Status:** Implemented (Chromium, Gecko — Stage 7; Stage 7A hardening + Camoufox variant)  
**Date:** August 2026

> **Stage 8 status (2026-08):** both engines now apply a profile's network
> configuration at launch. Chromium passes `--proxy-server=<url>` (credentials
> embedded when configured); Gecko/Camoufox write `network.proxy.*` prefs to
> `user.js`. Network capability matrix: `network_control` and the three proxy
> protocol capabilities are `supported` on all engines; `network.proxy_auth` is
> `supported` on every engine — credentialed SOCKS5 is bridged locally
> (`SocksBridgeMap`) for Chromium, Gecko, and Camoufox, while authenticated
> HTTP/HTTPS proxies are refused at launch on the Gecko engines
> (`NETWORK_PROXY_UNSUPPORTED`). Proxy credentials live in the OS keyring; the
> profile holds only a `credentialId`. See
> `docs/architecture/NETWORK_ARCHITECTURE.md` and
> `decisions/ADR-008-network-and-credential-storage.md`.

> **Stage 7A status (2026-08):** every modeled environment surface is now translated at
> launch or honestly reported (media, behavior/webdriver). Stock hardening: Chromium
> controls `navigator.webdriver` natively via flags — `--enable-automation` when the
> manifest discloses automation, no flag when masked (plain stock Chromium already
> reports `navigator.webdriver=false`; the redundant `--disable-blink-features=AutomationControlled`
> switch was removed because it triggers Chrome's "unsupported command line flag" infobar);
> Gecko's `private` preset applies the
> coherent RFP + `privacy.fingerprintingProtection` set (empty overrides). Camoufox is a
> registered `Engine::Camoufox` variant with its own provider, manager, acquisition,
> masking-config translation, and honest capability matrix; explicit Camoufox requests
> that cannot be resolved fail with `ENGINE_VARIANT_UNAVAILABLE` — never a silent stock
> downgrade. See `stages/stage7a.md` and `decisions/ADR-007-engine-variant-and-hardening-policy.md`.

> **Stage 7 status (2026-08):** both engines translate a profile's environment
> manifest through their own adapter modules and expose a coherent fingerprint
> capability matrix. Honesty rule: a surface a stock engine cannot represent is
> reported `unsupported`, never silently claimed. Chromium:
> `browser_identity`/`locale` supported, `timezone`/`display` partial,
> `graphics`/`canvas`/`fonts`/`audio` unsupported. Gecko: `browser_identity`/
> `locale` supported, `timezone`/`display`/`canvas`/`fonts` partial (canvas/fonts
> via resist-fingerprinting, private preset only), `graphics`/`audio`
> unsupported. A patched runtime variant (Camoufox / Chromium patch set) will
> upgrade those surfaces once integrated (see `decisions/ADR-006`).

> **Stage 4 status (2026-08):** Chromium is implemented behind the
> `RuntimeProvider` abstraction. Runtime sources are recorded per launch
> (`env` / `managed` / `system`) and exposed via `engine_status`; version
> detection reads the Windows registry first and falls back to `--version` with
> a hard timeout so a running browser cannot hang discovery.

> **Stage 5 status (2026-08):** Gecko is implemented behind the same
> `RuntimeProvider` abstraction (`src-tauri/src/engines/gecko/`) with the same
> resolution-order and per-launch source reporting as Chromium. Capabilities,
> version detection (`Mozilla Firefox 153.0.4`), launch flags, and profile
> wiring below reflect the implemented behavior. The two engines diverge in
> transport and readiness probing: Chromium uses HTTP `/json/version` + a CDP
> WebSocket; Gecko uses a BiDi WebSocket only (`ws://127.0.0.1:<port>/session`)
> with a TCP-connect readiness probe (`runtime_cdp_status` vs
> `runtime_bidi_status`). Status-only probing is implemented for both; the full
> cross-engine automation contract and contract tests remain later-stage work.

---

## 1. Purpose

ENGINE_COMPATIBILITY.md defines how Keres maintains consistent behavior across Chromium and Gecko.

The goal is:

> One Keres experience, multiple browser engines.

Users should not need to understand CDP, BiDi, Chromium internals, or Gecko internals.

---

## 2. Supported Engines

```text
Keres
├── Chromium
├── Gecko
└── Camoufox (patched Gecko variant — explicit choice only, never auto-selected)
```
````

Each engine is implemented behind the same engine abstraction.

---

## 3. Compatibility Layers

```text
Keres API
    ↓
Engine Abstraction
    ↓
┌───────────────┬───────────────┐
│ Chromium      │ Gecko         │
│ Adapter       │ Adapter       │
├───────────────┼───────────────┤
│ CDP           │ WebDriver BiDi│
└───────────────┴───────────────┘
```

Application code must depend on the abstraction, not the underlying protocol.

---

## 4. Engine Selection

A profile may specify:

```text
Recommended
Chromium
Firefox
```

Internally:

```text
Recommended
    ↓
Compatibility Resolver
    ↓
Best Available Engine
```

The resolver considers:

- Required capabilities
- Profile configuration
- Runtime availability
- Platform
- Engine stability
- Automation requirements

---

## 5. Capability Model

Each engine exposes capabilities.

```text
EngineCapabilities
├── navigation
├── tabs
├── windows
├── input
├── screenshots
├── evaluation
├── downloads
├── network
├── cookies
├── storage
├── extensions
└── advanced_automation
```

Capabilities are discovered at runtime.

---

## 6. Capability States

Each capability should have one of:

```text
Supported
PartiallySupported
Unsupported
Unavailable
```

Example:

```text
Chromium
  screenshots: Supported

Gecko
  screenshots: Supported
```

---

## 6A. Routine-Signal Hardening Matrix (Stage 7A)

The honest, defensible proxy for "defeats routine/basic automated-browser detection" is a
per-signal coverage table over each engine. Exactly two cell values are allowed:

```text
Controlled            — the signal is natively translated from the manifest (args/prefs/config)
HonestNoFalseSignal   — the signal is not translated, but the produced configuration never
                        creates an internal contradiction (the real value is coherent)
```

No cell may produce an internal contradiction. Advanced fingerprinting (canvas/WebGL/
fonts/audio beyond what stock or Camoufox natively do) and website-specific detection
systems are not claimed — those stay iterative through Stage 13.

| Routine signal                | Chromium (stock)                                                 | Gecko (stock)                                                             | Camoufox                                                 |
| ----------------------------- | ---------------------------------------------------------------- | ------------------------------------------------------------------------- | -------------------------------------------------------- |
| navigator.webdriver           | Controlled (native flags)                                        | HonestNoFalseSignal (true under BiDi; disclosure requested → unsupported) | Controlled (always false; disclosure unsupported)        |
| headless indicators           | HonestNoFalseSignal (headless reports honestly)                  | HonestNoFalseSignal                                                       | HonestNoFalseSignal                                      |
| navigator.userAgent family    | Controlled (when declared) / HonestNoFalseSignal (stock real UA) | Controlled (when declared) / HonestNoFalseSignal                          | HonestNoFalseSignal (Camoufox synthesizes coherently)    |
| navigator.language            | Controlled (`--lang`)                                            | Controlled (`intl.locale.requested`)                                      | Controlled (`navigator.language` / `locale:*`)           |
| Accept-Language               | Controlled (`--accept-lang`)                                     | Controlled (derived from locale prefs)                                    | Controlled (`locale:all`)                                |
| window vs display             | Controlled (`--window-size`)                                     | HonestNoFalseSignal                                                       | Controlled (`screen.*`)                                  |
| devicePixelRatio / colorDepth | HonestNoFalseSignal                                              | HonestNoFalseSignal                                                       | Controlled (`screen.colorDepth`)                         |
| timezone (Intl)               | Controlled (TZ env, POSIX)                                       | HonestNoFalseSignal (locale↔region coherence)                             | Controlled (`timezone`)                                  |
| hardwareConcurrency           | HonestNoFalseSignal                                              | HonestNoFalseSignal                                                       | Controlled (`navigator.hardwareConcurrency`)             |
| deviceMemory class            | HonestNoFalseSignal                                              | HonestNoFalseSignal                                                       | HonestNoFalseSignal                                      |
| platform / OS                 | HonestNoFalseSignal (host OS mirrored)                           | HonestNoFalseSignal                                                       | Controlled (`os` / `navigator.platform`)                 |
| fonts                         | HonestNoFalseSignal (no fabricated list)                         | HonestNoFalseSignal (RFP reduces in private)                              | Controlled (`fonts`)                                     |
| canvas                        | HonestNoFalseSignal (real)                                       | Controlled (RFP, private preset)                                          | Controlled (C++ RFP masking)                             |
| webgl                         | HonestNoFalseSignal (real)                                       | HonestNoFalseSignal                                                       | Controlled (`webGl:*`)                                   |
| audio                         | HonestNoFalseSignal (real)                                       | HonestNoFalseSignal                                                       | HonestNoFalseSignal (C++ synthesis; not manifest-driven) |

The matrix is enforced by config-level simulation tests (D2) and the live engine tests
(D3). See `stages/stage7a.md`.

---

## 7. Automation Compatibility

Keres exposes engine-neutral operations:

```text
navigate()
click()
type()
fill()
scroll()
screenshot()
snapshot()
evaluate()
```

Adapters translate them to the appropriate engine protocol.

```text
navigate()
   │
   ├── Chromium → CDP
   │
   └── Gecko → BiDi
```

---

## 8. Protocol Differences

Keres must not assume CDP and BiDi are identical.

Protocol-specific behavior belongs inside adapters.

```text
Automation Manager
        ↓
Protocol Adapter
   ┌────┴────┐
  CDP       BiDi
   │          │
Chromium    Gecko
```

---

## 9. Feature Matrix

The project should maintain a machine-readable compatibility matrix.

Example:

| Feature               | Chromium           | Gecko              |
| --------------------- | ------------------ | ------------------ |
| Navigation            | Full               | Full               |
| Tabs                  | Full               | Full               |
| Windows               | Full               | Full               |
| Click/Input           | Full               | Full               |
| Screenshot            | Full               | Full               |
| DOM Snapshot          | Full               | Full               |
| JavaScript Evaluation | Full               | Full               |
| Downloads             | Full               | Full/Partial       |
| Network Control       | Full               | Full               |
| Proxy: HTTP/HTTPS/SOCKS5 | Full            | Full               |
| Proxy: Authentication | Full               | SOCKS5 only (bridged) |
| Extensions            | Full               | Full               |
| Advanced Automation   | Engine-dependent   | Engine-dependent   |

### Stage 8 network capability matrix (implemented)

| Capability | Chromium | Gecko | Camoufox |
| ---------- | -------- | ----- | -------- |
| `network_control` | Supported | Supported | Supported |
| `network.proxy_http` | Supported | Supported | Supported |
| `network.proxy_https` | Supported | Supported | Supported |
| `network.proxy_socks5` | Supported | Supported | Supported |
| `network.proxy_auth` | Supported | Supported (SOCKS5 via bridge) | Supported (SOCKS5 via bridge) |

Credentialed SOCKS5 is bridged to a local credential-free endpoint
(`SocksBridgeMap`) on every engine, so the browser never receives credentials.
Authenticated HTTP/HTTPS proxies are refused at launch on Gecko/Camoufox
(`NETWORK_PROXY_UNSUPPORTED`) — never silently downgraded to unauthenticated or
direct. Translation tables are in `docs/architecture/NETWORK_ARCHITECTURE.md` §5.

### Stage 9 session capability matrix (implemented)

Session-level capabilities are reported per engine by `SessionCapabilities`
(`src-tauri/src/session/model.rs`); they describe the runtime, not the caller.

| Capability | Chromium | Gecko | Camoufox |
| ---------- | -------- | ----- | -------- |
| `pageOps` (create/list/close page) | Supported | Supported | Supported |
| `navigationEvents` | Supported (targetInfoChanged) | Supported (BiDi lifecycle) | Supported (BiDi lifecycle) |
| `webdriverDisclosure` | Supported (flag-controlled) | Unsupported (BiDi forces true) | Unsupported (always false) |
| `webdriverValue` | `true` | `true` | `false` |

Camoufox reports `navigator.webdriver = false` because the engine patches it to
always be false; the disclosure setting is not representable there (ADR-007). One
active session per running runtime is enforced (BiDi binds a session to its
WebSocket); multiple sessions per runtime arrive with Playwright-style contexts
(Stage 12).

### Stage 10 automation capability matrix (implemented)

Automation-level capabilities are reported per engine by `AutomationCapabilities`
(`src-tauri/src/automation/capabilities.rs`) and enforced by the Automation
Manager before every operation. Gecko and Camoufox share the BiDi adapter
(ADR-007) and claim only what the shared live contract exercises.

| Capability | Chromium | Gecko | Camoufox |
| ---------- | -------- | ----- | -------- |
| `automation.navigation` | Supported | Supported | Supported |
| `automation.locators` | Supported | Supported | Supported |
| `automation.input` | Supported | Supported | Supported |
| `automation.keyboard` | Supported | Supported | Supported |
| `automation.mouse` | Supported | Supported | Supported |
| `automation.waits` | Supported | Supported | Supported |
| `automation.snapshots` | Supported | Supported | Supported |
| `automation.screenshots` | Supported | Supported | Supported |
| `automation.evaluation` | Supported | Supported | Supported |
| `automation.cookies` | Supported | Supported | Supported |
| `automation.storage` | Supported | Supported | Supported |
| `automation.frames` | Supported | Supported | Supported |
| `automation.dialogs` | Supported | Supported | Supported |
| `automation.downloads` | Unsupported (deferred) | Unsupported (deferred) | Unsupported (deferred) |
| `automation.network_observe` | Supported | Unsupported (not exercised) | Unsupported (not exercised) |
| `automation.network_intercept` | Unsupported (deferred) | Unsupported (deferred) | Unsupported (deferred) |
| `automation.batch` | Supported | Supported | Supported |

Unsupported operations return `CAPABILITY_UNSUPPORTED` — never a silent fallback
to different behavior. The live cross-engine contract is exercised by
`KERES_TEST_CHROMIUM=1` / `KERES_TEST_GECKO=1` / `KERES_TEST_CAMOUFOX=1`
(`src-tauri/src/engines/common/live_automation.rs`).

This matrix must be updated as implementations change.

---

## 10. No Fake Parity

Keres must never pretend a feature works identically across engines when it does not.

If a feature is unavailable:

```text
UnsupportedFeature {
    engine,
    feature,
    reason
}
```

The UI should provide a useful explanation.

---

## 11. Graceful Degradation

When an optional feature is unavailable:

```text
Feature Requested
       ↓
Capability Check
       ↓
Unsupported?
       ↓
Graceful Response
```

The entire browser session must not fail because an optional capability is missing.

---

## 12. Required vs Optional Capabilities

Capabilities are divided into:

### Required

```text
Launch
Navigation
Basic Input
Tabs
Windows
Shutdown
Profile Persistence
```

### Optional

```text
Advanced Network Control
Advanced Debugging
Advanced Automation
Engine-Specific Features
```

A runtime is usable only when all required capabilities are available.

---

## 13. Engine Health

An engine must report:

```text
NotInstalled
Invalid
Available
Starting
Ready
Running
Unhealthy
Crashed
```

The Compatibility Manager must not select an engine whose required runtime is unavailable.

---

## 14. Runtime Compatibility

Each engine runtime declares:

```text
Engine
Version
Provider Version
Platform
Architecture
Supported Keres Version
```

Example:

```text
Chromium
Version: X
Provider: Y
Platform: Windows
Architecture: x64
```

---

## 15. Platform Compatibility

Keres initially targets:

```text
Windows
macOS
Linux
```

Compatibility must be tracked independently for:

```text
Windows x64
Windows ARM64
macOS Intel
macOS Apple Silicon
Linux x64
Linux ARM64
```

Unsupported combinations must be detected before launch.

---

## 16. Engine Version Compatibility

Keres must maintain compatibility ranges.

```text
Keres Runtime
      ↓
Supported Engine Versions
      ↓
Installed Version
      ↓
Compatible?
```

If incompatible:

```text
Engine version is not supported.
Update the browser runtime before launching.
```

---

## 17. Engine Updates

An engine update must pass compatibility testing before activation.

```text
New Engine
    ↓
Integrity Check
    ↓
Version Check
    ↓
Launch Test
    ↓
Automation Test
    ↓
Profile Test
    ↓
Performance Test
    ↓
Activate
```

---

## 18. Rollback

Keres should retain the previous working runtime when practical.

```text
Active Runtime
      ↓
New Runtime
      ↓
Validation
   ┌──┴──┐
Pass   Fail
 ↓       ↓
Use    Rollback
```

Profile data must not be modified by runtime rollback.

---

## 19. Profile Compatibility

A profile contains an engine preference.

Changing engines may require environment translation.

```text
Chromium Profile
      ↓
Engine Change
      ↓
Compatibility Resolver
      ↓
Environment Translation
      ↓
Gecko Profile Session
```

---

## 20. Fingerprint Compatibility

Fingerprint configuration is engine-aware.

```text
Environment
    │
    ├── Chromium Adapter
    │
    └── Gecko Adapter
```

Values that cannot be represented by another engine must not be silently copied.

---

## 21. Environment Migration

When moving from Chromium to Gecko:

```text
Shared Values
├── Locale
├── Timezone
└── Display
        │
        ▼
Engine-Specific Translation
        │
        ▼
Gecko Environment
```

Engine-specific values are regenerated or translated where necessary.

---

## 22. Profile Data

Browser data should remain isolated from engine runtime files.

```text
Profile
├── Metadata
├── Environment
└── Browser Data

Runtime
├── Chromium
└── Gecko
```

Updating an engine must not delete profile data.

---

## 23. Session Compatibility

A running session is bound to one engine.

```text
Session A → Chromium
Session B → Gecko
Session C → Chromium
```

Sessions must not dynamically switch engines.

An engine switch creates a new session.

---

## 24. Parallel Engines

Keres may run both engines simultaneously.

```text
Keres Runtime
│
├── Chromium Session A
├── Chromium Session B
├── Gecko Session C
└── Gecko Session D
```

Each session must have independent:

- Process tree
- Profile data
- Automation connection
- Session identifier
- Environment

---

## 25. Automation Abstraction

The Automation Manager exposes one interface.

```text
BrowserSession
├── navigate()
├── click()
├── type()
├── fill()
├── scroll()
├── screenshot()
├── snapshot()
└── evaluate()
```

The adapter handles protocol differences.

---

## 26. MCP Compatibility

MCP tools must use the engine-neutral automation API.

```text
MCP
 ↓
Automation Manager
 ↓
Engine Adapter
 ├── CDP
 └── BiDi
```

MCP tools must not directly communicate with Chromium or Gecko.

---

## 27. MCP Capability Reporting

If an MCP tool requires an unavailable capability:

```text
MCP Request
    ↓
Capability Check
    ↓
Unsupported
    ↓
Structured MCP Error
```

The error should identify:

- Requested operation
- Active engine
- Capability
- Reason
- Available alternative, if applicable

---

## 28. Engine-Specific Features

Keres may expose engine-specific features when valuable.

Example:

```text
Advanced Engine Controls
├── Chromium-specific
└── Gecko-specific
```

These must be clearly labeled as engine-specific.

They must not leak into the core abstraction.

---

## 29. Recommended Engine Logic

The resolver may use:

```text
Required Capability
        +
Profile Preference
        +
Platform
        +
Runtime Availability
        +
Stability
        ↓
Engine Selection
```

The resolver should produce a deterministic result.

---

## 30. User Experience

Normal users should see:

```text
Browser

[ Recommended ]
```

Advanced users may see:

```text
Browser Engine

○ Recommended
○ Chromium
○ Firefox
```

Users should not need to choose CDP or BiDi.

---

## 31. Compatibility Warnings

Warnings should be concise.

Example:

> Firefox cannot provide this automation feature yet. Keres can launch this profile using Chromium instead.

Avoid exposing unnecessary implementation details.

---

## 32. Automatic Fallback

Automatic fallback may be used for non-persistent or recommended engine selection.

Example:

```text
Recommended
     ↓
Chromium unavailable
     ↓
Compatible Gecko available
     ↓
Use Gecko
```

Explicit engine selection should not silently switch engines.

---

## 33. Explicit Engine Selection

If the user explicitly selects Firefox:

```text
Firefox unavailable
      ↓
Do not silently use Chromium
      ↓
Show error
```

This preserves user intent.

---

## 34. Website Compatibility

Keres may maintain compatibility information for common website categories.

Examples:

```text
Web Applications
Social Platforms
E-commerce
Developer Tools
Media
```

This information must be treated as advisory rather than guaranteed.

---

## 35. No Detection Guarantees

Engine compatibility must never be described as:

```text
Guaranteed bypass
Undetectable
Impossible to block
Guaranteed account survival
```

Websites may change their behavior independently of Keres.

---

## 36. Compatibility Testing

Every supported engine/version combination must test:

### Launch

- Process startup
- Profile creation
- Window creation

### Automation

- Connection
- Navigation
- Input
- Screenshot
- Snapshot
- Evaluation

### Persistence

- Cookies
- Local storage
- Session state
- Extensions

### Recovery

- Crash
- Restart
- Shutdown
- Runtime failure

---

## 37. Cross-Engine Tests

The same logical test suite should run against both engines.

```text
Test Suite
   │
   ├── Chromium
   │
   └── Gecko
```

This prevents Chromium-specific assumptions from entering shared code.

---

## 38. Contract Tests

Every engine adapter must satisfy the same contract.

```text
EngineAdapter Contract
        ↓
Chromium Adapter
Gecko Adapter
```

A new engine cannot be added without passing the contract suite.

---

## 39. Regression Testing

Engine updates must detect changes in:

- Navigation
- Automation
- Profile persistence
- Environment behavior
- Performance
- Memory usage
- Process lifecycle

Failed regressions block activation.

---

## 40. Performance Compatibility

Compatibility testing should include:

```text
Startup Time
Memory Usage
CPU Usage
Session Capacity
Automation Latency
```

Results should be tracked per:

```text
Engine
Version
Platform
Architecture
```

---

## 41. Compatibility Metadata

Conceptually:

```json
{
  "engine": "gecko",
  "version": "x",
  "platform": "windows",
  "architecture": "x64",
  "status": "supported",
  "provider_version": "x"
}
```

The exact schema is defined during implementation.

---

## 42. Architecture Directory

```text
runtime/
└── compatibility/
    ├── mod.rs
    ├── resolver.rs
    ├── capabilities.rs
    ├── versions.rs
    ├── platforms.rs
    ├── matrix.rs
    ├── migration.rs
    └── tests/
        ├── chromium.rs
        └── gecko.rs
```

---

## 43. Responsibility Boundaries

### Compatibility Manager

Owns:

- Capability resolution
- Engine selection
- Version compatibility
- Platform compatibility
- Fallback decisions
- Compatibility matrix

### Engine Manager

Owns:

- Runtime lifecycle
- Engine processes
- Engine health

### Profile Manager

Owns:

- Profile identity
- Profile metadata
- Profile lifecycle

### Automation Manager

Owns:

- Browser actions
- Protocol abstraction
- Automation sessions

### Fingerprint System

Owns:

- Environment generation
- Environment validation
- Engine translation

---

## 44. What Compatibility Must Not Own

It must not own:

- Browser process lifecycle
- Profile storage
- Fingerprint implementation
- MCP transport
- Network routing
- UI state
- Billing
- Cloud synchronization

---

## 45. Final Architecture

```text
                         Keres
                           │
                    Compatibility
                       Manager
                           │
             ┌─────────────┴─────────────┐
             │                           │
       Chromium Runtime             Gecko Runtime
             │                           │
        CDP Adapter                  BiDi Adapter
             │                           │
             └─────────────┬─────────────┘
                           │
                   Automation API
                           │
                    Automation Manager
                           │
                    ┌──────┴──────┐
                    │             │
                   MCP           UI
```

---

## 46. Architectural Goal

> **Keres should make Chromium and Gecko feel like one browser platform while preserving their technical differences internally.**

The compatibility system should prioritize:

1. One stable API.
2. Explicit capability detection.
3. No false parity.
4. Deterministic engine selection.
5. Safe runtime updates.
6. Profile preservation.
7. Cross-engine contract testing.
8. Simple user choices.

> **Different engines underneath. One Keres experience above.**

```

```
