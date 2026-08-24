````markdown
# Keres Browser — Engine Updates

**Version:** 1.2  
**Status:** Implemented (acquisition + integrity ledger since Stages 4/5/7A/16; Stage 17 added update checking + rollback — see §2a and §3a)  
**Date:** August 2026

---

## 1. Purpose

ENGINE_UPDATES.md defines how Keres acquires, validates, updates, activates, and rolls back Chromium and Gecko runtimes.

The goal is:

> Update browser engines without breaking profiles, automation, or the application.

---

## 2. Supported Engines

```text
Keres
├── Chromium Runtime
└── Gecko Runtime
```
````

Each engine is updated independently.

---

## 2a. Acquisition integrity ledger (Stage 16)

Every managed install writes an `integrity` record into the engine's
`manifest.json` (`docs/SECURITY.md` §10a):

- **Camoufox** — verified against the GitHub release feed digest;
  fail-closed (no usable digest ⇒ refused before download).
- **Chromium / Gecko** — upstream publishes no digests; Keres records the
  computed SHA-256 as `self-recorded` evidence. This is provenance, not
  verification, and must not be described otherwise.

Rollback/activation machinery rides Stage 17 (Updates & Distribution);
that stage adds read-only update checking and non-destructive rollback
(`engines/common/updates.rs`, `engine_update_check` / `engine_rollback` IPC).
Side-by-side version directories are retained on upgrade; rollback quarantines
the newest `versions/<v>` into `versions/.disabled/<v>` so resolution falls
back to the previous version, and nothing is deleted (re-`engine_install`
restores the newest).

### 3a. Update checking + rollback (Stage 17)

```text
Resolved managed runtime
      ↓
engine_update_check        (read-only; same upstream feed as acquisition)
      ↓
Newer upstream? ── No ──▶ up to date
      ↓ Yes
update available (current → latest)
      ↓
engine_rollback            (optional, non-destructive)
      ↓
Quarantine newest version dir → previous version becomes active
```

- Update checking applies to **managed** installations only; a system or
  env-override runtime reports that honestly (`ENGINE_UPDATE_CHECK_FAILED`).
- Rollback requires at least two installed versions
  (`ENGINE_NO_PREVIOUS_VERSION` otherwise).
- Integrity guarantees are unchanged: the Stage 16 ledger remains the
  acquisition trust anchor; rollback never bypasses it.

---

## 3. Update Architecture

```text
Update Manager
      │
      ▼
Check Available Runtime
      │
      ▼
Download
      │
      ▼
Verify
      │
      ▼
Install Side-by-Side
      │
      ▼
Compatibility Tests
      │
      ▼
Activate
      │
      ▼
Retain Previous Version
```

---

## 4. Runtime Separation

Engine binaries must be stored separately from:

- Application files
- Profile data
- User settings
- Logs
- Automation configuration

```text
Keres/
├── app/
├── runtimes/
│   ├── chromium/
│   │   └── versions/
│   └── gecko/
│       └── versions/
├── profiles/
└── data/
```

---

## 5. Versioned Runtimes

Each runtime must have its own version directory.

```text
runtimes/
└── chromium/
    └── versions/
        ├── 1/
        ├── 2/
        └── 3/
```

The same structure applies to Gecko.

---

## 6. Active Runtime

Keres maintains an active runtime reference.

```text
chromium/
├── versions/
│   ├── 1/
│   └── 2/
└── active → 2
```

Activation should be atomic.

---

## 7. Update Sources

Keres may obtain runtimes from:

- Official Keres distribution infrastructure
- Authorized engine providers
- Approved third-party runtime providers
- User-provided compatible runtimes

Every source must have its licensing and redistribution rights verified.

---

## 8. Update Manifest

An update manifest should contain:

```text
Engine
Version
Provider Version
Supported Keres Version
Platform
Architecture
Download Metadata
Checksum
Signature
Release Notes
Minimum Requirements
```

Example:

```json
{
  "engine": "chromium",
  "version": "x",
  "provider_version": "x",
  "platform": "windows",
  "architecture": "x64",
  "checksum": "...",
  "signature": "..."
}
```

---

## 9. Platform Packages

Runtime packages are platform-specific.

```text
Chromium
├── Windows x64
├── Windows ARM64
├── macOS Intel
├── macOS Apple Silicon
└── Linux x64
```

Gecko follows the same model where supported.

Keres must never install a runtime for the wrong platform or architecture.

---

## 10. Integrity Verification

Every downloaded runtime must be verified before installation.

```text
Download
   ↓
Checksum
   ↓
Signature
   ↓
Package Validation
   ↓
Install
```

Failed verification means:

```text
Do Not Install
```

---

## 11. Atomic Installation

Runtime installation must not replace the active version directly.

```text
Download
   ↓
Temporary Directory
   ↓
Verify
   ↓
Install New Version
   ↓
Validate
   ↓
Activate
```

An interrupted download must not corrupt the active runtime.

---

## 12. Existing Sessions

An update must never replace a runtime currently being used by a running browser session.

```text
Running
Chromium v1
      │
      ├── Update v2
      │
      ▼
Install v2
      │
      ▼
Activate for NEW sessions
```

Existing sessions continue using their current runtime until they close.

---

## 13. Update Activation

New versions should normally apply to new sessions.

```text
Old Session → Old Runtime
New Session → New Runtime
```

A restart is required only when the application itself requires it.

---

## 14. Engine Pinning

Profiles may optionally pin an engine version.

```text
Profile
├── Engine: Chromium
└── Version: pinned
```

Pinned profiles must not silently migrate to another runtime.

---

## 15. Default Version

Profiles without a pinned version use:

```text
Active Runtime
```

This allows normal users to receive updates automatically.

---

## 16. Update Policies

Keres should support:

```text
Automatic
Notify Me
Manual
```

### Automatic

Downloads and installs validated runtimes automatically.

### Notify Me

Shows an available update and allows the user to install it.

### Manual

The user controls runtime updates.

---

## 17. Recommended Default

Normal users should use:

```text
Automatic
```

Advanced users may select another policy.

---

## 18. Background Downloads

Large runtime updates should be downloadable in the background.

```text
Keres Running
      │
      ▼
Download Runtime
      │
      ▼
Validate
      │
      ▼
Ready to Activate
```

Downloads must not interrupt active browser sessions.

---

## 19. Bandwidth Management

Keres may support:

```text
Download Now
Download Later
Wi-Fi Only
Pause
Resume
```

Large engine packages should support resumable downloads.

---

## 20. Disk Space

Before installation Keres must check:

- Available disk space
- Package size
- Temporary installation space
- Existing runtime size

If insufficient:

```text
Update Not Installed
```

The active runtime remains unchanged.

---

## 21. Runtime Cleanup

Old runtimes may be removed when safe.

Keres must retain:

- Active runtime
- Runtime used by active sessions
- Configured rollback version
- Pinned runtime versions

---

## 22. Cleanup Policy

Example:

```text
Keep Active
Keep Previous
Keep Pinned
Delete Older
```

The cleanup system must never delete a runtime required by a running session.

---

## 23. Compatibility Validation

Every runtime must pass:

```text
Package Verification
        ↓
Runtime Launch
        ↓
Profile Launch
        ↓
Automation Connection
        ↓
Navigation
        ↓
Basic Interaction
        ↓
Shutdown
```

Only validated runtimes can become active.

---

## 24. Compatibility Matrix

Validation must be tracked by:

```text
Engine
Version
Platform
Architecture
Keres Version
Provider Version
```

Example:

```text
Chromium
Version X
Windows x64
Supported
```

---

## 25. Engine-Specific Tests

### Chromium

- Runtime launch
- CDP connection
- Profile isolation
- Automation
- Downloads
- Extensions
- Environment compatibility

### Gecko

- Runtime launch
- BiDi connection
- Profile isolation
- Automation
- Downloads
- Extensions
- Environment compatibility

---

## 26. Regression Testing

A new engine version must be compared against the previous stable version.

Test:

```text
Startup
Memory
CPU
Automation
Navigation
Profile Persistence
Environment Behavior
```

Unexpected regressions should block activation.

---

## 27. Performance Testing

Keres should track:

```text
Startup Time
Memory Usage
CPU Usage
Automation Latency
Page Load Behavior
Concurrent Session Capacity
```

Results should be associated with the engine version.

---

## 28. Fingerprint Compatibility

Engine updates may change browser environment behavior.

Therefore:

```text
New Engine
    ↓
Fingerprint Compatibility Tests
    ↓
Environment Regression Check
```

Keres must detect unexpected changes before activation where practical.

---

## 29. Environment Migration

If an engine update changes environment capabilities:

```text
Old Environment
      ↓
Compatibility Check
      ↓
Migration Required?
```

If migration is required, Keres must not silently change the user's persisted environment.

---

## 30. Profile Safety

Engine updates must never automatically delete or recreate:

- Cookies
- Local storage
- IndexedDB
- Extensions
- Browser history
- Session data

Profile data is independent from runtime updates.

---

## 31. Update Failure

If installation fails:

```text
New Runtime
    ↓
Failure
    ↓
Remove Incomplete Installation
    ↓
Keep Existing Runtime
```

Keres must remain usable with the previous runtime.

---

## 32. Activation Failure

If the new runtime installs successfully but fails validation:

```text
New Runtime
    ↓
Validation Failed
    ↓
Do Not Activate
    ↓
Mark Version Failed
    ↓
Continue Existing Runtime
```

---

## 33. Rollback

Keres should retain at least one known-good previous runtime where disk space permits.

```text
Active v2
   ↓
Problem Detected
   ↓
Deactivate v2
   ↓
Activate v1
   ↓
Validate
```

Rollback must not modify profile data.

---

## 34. Automatic Rollback

Automatic rollback may occur when:

- Runtime cannot launch
- Required automation protocol fails
- Critical compatibility tests fail
- Runtime crashes repeatedly

Repeated failures must trigger a stable failure state rather than an endless update/rollback loop.

---

## 35. Update State Machine

```text
Available
   ↓
Downloading
   ↓
Downloaded
   ↓
Verifying
   ↓
Installing
   ↓
Testing
   ↓
Ready
   ↓
Active
```

Failure states:

```text
DownloadFailed
VerificationFailed
InstallFailed
CompatibilityFailed
ActivationFailed
RolledBack
```

---

## 36. Update Lock

Only one update operation for the same engine/runtime version should run at a time.

```text
Chromium Update Lock
Gecko Update Lock
```

Chromium and Gecko may update independently.

---

## 37. Concurrent Engine Updates

Allowed:

```text
Chromium → Updating
Gecko    → Updating
```

The two processes must not share temporary files or state.

---

## 38. Offline Behavior

Keres must remain usable when no update server is available.

```text
Internet Unavailable
        ↓
Use Installed Runtime
```

Updates are optional to normal browser operation.

---

## 39. Offline Runtime Installation

Advanced users may install a compatible runtime package manually.

The package must still pass:

- Integrity verification
- Platform validation
- Version validation
- Compatibility tests

---

## 40. Update Notifications

Notifications should be simple.

Example:

> A new Chromium runtime is ready.

Actions:

```text
[Update Now] [Later]
```

Avoid exposing unnecessary technical details.

---

## 41. Release Channels

Keres may support:

```text
Stable
Beta
Nightly
```

### Stable

Validated for normal users.

### Beta

Early compatibility testing.

### Nightly

Development and engine research.

Stable should be the default.

---

## 42. Channel Isolation

Profiles should not silently move between release channels.

Changing channels is an explicit user action.

---

## 43. Provider Updates

The engine provider may update independently from the browser engine.

```text
Keres
 ├── Chromium Runtime
 └── Chromium Provider
```

Both versions must be compatible.

---

## 44. Provider Compatibility

Before activation:

```text
Engine Version
      +
Provider Version
      ↓
Compatibility Check
```

Unsupported combinations must not activate.

---

## 45. Update Metadata

Keres should record:

```text
Installed Version
Previous Version
Installation Time
Activation Time
Update Source
Provider Version
Update Result
```

This supports diagnostics and rollback.

---

## 46. Logging

Engine updates should generate structured events:

```text
engine_update_available
engine_update_download_started
engine_update_download_completed
engine_update_verification_failed
engine_update_installed
engine_update_validation_failed
engine_update_activated
engine_update_rollback
```

Sensitive data must not be logged.

---

## 47. Security

Runtime updates are a high-trust operation.

Keres must:

- Verify package integrity
- Verify signatures
- Validate source
- Prevent path traversal
- Use safe temporary directories
- Avoid executing partially downloaded files
- Restrict update permissions

---

## 48. Update Server Security

Update infrastructure should use:

```text
HTTPS
Signed Manifests
Signed Packages
Checksums
Version Validation
```

Keres must not trust an update merely because it is available from a network endpoint.

---

## 49. Downgrades

Downgrades should normally require explicit authorization.

Exceptions may include:

```text
Automatic Rollback
Critical Compatibility Failure
```

A downgrade must use a previously verified runtime.

---

## 50. User Data Protection

Runtime updates must never upload:

- Cookies
- Browser history
- Profile contents
- Authentication tokens
- Saved passwords
- Local storage

Update systems should operate independently of browser profile contents.

---

## 51. Testing Strategy

### Unit Tests

- Version comparison
- Manifest validation
- State transitions
- Disk-space checks
- Policy handling

### Integration Tests

- Download
- Verification
- Installation
- Activation
- Rollback

### Engine Tests

- Chromium launch
- Gecko launch
- CDP
- BiDi
- Profile persistence

### Failure Tests

- Interrupted download
- Corrupt package
- Invalid signature
- Insufficient disk space
- Failed launch
- Failed activation

---

## 52. Update Testing Pipeline

```text
New Runtime
     ↓
Static Validation
     ↓
Security Validation
     ↓
Launch Tests
     ↓
Automation Tests
     ↓
Profile Tests
     ↓
Performance Tests
     ↓
Compatibility Matrix
     ↓
Release
```

---

## 53. Architecture Directory

```text
runtime/
└── updates/
    ├── mod.rs
    ├── manager.rs
    ├── manifest.rs
    ├── downloader.rs
    ├── verifier.rs
    ├── installer.rs
    ├── activation.rs
    ├── rollback.rs
    ├── cleanup.rs
    ├── policy.rs
    └── tests/
        ├── chromium.rs
        └── gecko.rs
```

Exact structure may evolve during implementation.

---

## 54. Responsibility Boundaries

### Update Manager

Owns:

- Update discovery
- Download
- Verification
- Installation
- Activation
- Rollback
- Cleanup

### Engine Manager

Owns:

- Runtime lifecycle
- Running sessions
- Process ownership
- Engine health

### Compatibility Manager

Owns:

- Version compatibility
- Capability validation
- Platform compatibility
- Regression testing

### Profile Manager

Owns:

- Profile data
- Profile metadata
- Profile persistence

---

## 55. What Update Manager Must Not Own

It must not own:

- Browser profiles
- Browser cookies
- Automation sessions
- MCP
- Fingerprint generation
- Network routing
- AI-agent state
- Billing

---

## 56. Final Architecture

```text
                     Keres
                       │
                 Update Manager
                       │
          ┌────────────┴────────────┐
          │                         │
      Chromium                    Gecko
       Update                    Update
          │                         │
     Download                    Download
          │                         │
     Verify                      Verify
          │                         │
     Install                     Install
          │                         │
     Validate                    Validate
          │                         │
     Activate                    Activate
          │                         │
          └────────────┬────────────┘
                       │
                Engine Manager
                       │
                Browser Sessions
```

---

## 57. Architectural Goal

> **Engine updates must be independent, verifiable, reversible, and invisible to normal profile data.**

The update system should prioritize:

1. Safety over speed.
2. Side-by-side installation.
3. Atomic activation.
4. Automatic rollback.
5. Profile preservation.
6. Offline operation.
7. Signed and verified runtimes.
8. Independent Chromium and Gecko updates.
9. Simple user-facing controls.

> **Update the engine, not the user's profile.**

```

```
