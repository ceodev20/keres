````markdown id="3h7v2k"
# Keres Browser — Update Architecture

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Purpose

The Update System manages updates for:

- Keres Desktop
- Rust Runtime
- Browser engines
- MCP components
- Supporting resources

Updates must be reliable, verifiable, and recoverable.

---

## 2. Update Architecture

```text
Update Service
      ↓
Check
      ↓
Download
      ↓
Verify
      ↓
Stage
      ↓
Install
      ↓
Validate
```
````

---

## 3. Update Types

```text
Application Update
Runtime Update
Chromium Update
Gecko Update
Resource Update
```

Each component should have an independent version.

---

## 4. Versioning

Keres uses semantic versioning where appropriate:

```text
MAJOR.MINOR.PATCH
```

Engine versions must also retain their upstream version information.

Example:

```text
Keres:    1.4.0
Chromium: 140.x
Gecko:    142.x
```

---

## 5. Update Manifest

The updater should retrieve a signed update manifest containing:

```text
component
version
platform
architecture
download
checksum
signature
release_notes
```

The manifest must be validated before use.

---

## 6. Verification

Downloaded updates must be verified before installation.

```text
Download
   ↓
Checksum Verification
   ↓
Signature Verification
   ↓
Package Validation
   ↓
Install
```

Unverified packages must never be executed.

---

## 7. Platform Support

Updates must account for:

```text
Windows
macOS
Linux
```

and supported CPU architectures.

An incompatible package must never be installed.

---

## 8. Browser Engine Updates

Engine updates are particularly sensitive because they may affect:

- Profile compatibility
- Automation
- Browser behavior
- Performance
- Security

Before release:

```text
New Engine
   ↓
Compatibility Tests
   ↓
Profile Tests
   ↓
Automation Tests
   ↓
Release
```

---

## 9. Safe Installation

Updates should be staged before replacing active components.

Running browser sessions should not be corrupted by an update.

Where necessary:

```text
Active Session
      ↓
Finish / Close
      ↓
Install Update
```

---

## 10. Rollback

Updates must support rollback where practical.

```text
Current Version
      ↓
Backup / Preserve
      ↓
New Version
      ↓
Validation
      ↓
Success
```

If validation fails:

```text
Failed Update
      ↓
Rollback
      ↓
Previous Version
```

---

## 11. Failed Updates

A failed update must:

- Preserve existing installation where possible.
- Report the failure.
- Avoid partial installation.
- Leave the application launchable.

---

## 12. Profile Safety

Updates must never intentionally delete or overwrite user profiles.

Profile schema migrations must follow the storage migration system.

```text
Update
  ↓
Profile Migration
  ↓
Validation
  ↓
Runtime Ready
```

---

## 13. Update Channels

Keres may support:

```text
Stable
Beta
Nightly
```

Stable should be the default.

---

## 14. User Experience

Normal users should not need to manually manage browser binaries.

The UI should provide:

```text
Update Available

Keres 1.4.0

[Update]
```

Advanced users may view detailed version information.

---

## 15. Offline Behavior

Keres must continue working when update servers are unavailable.

```text
Update Check Failed
      ↓
Continue Using Installed Version
```

Updates must never be required for normal offline browser operation unless a security policy explicitly requires otherwise.

---

## 16. Privacy

Update checks should transmit the minimum information necessary.

Keres must not upload:

- Browser history
- Cookies
- Profile contents
- Credentials
- Private browsing data

---

## 17. Update Goal

> **Keres should keep its runtime and browser engines current without making updates a maintenance burden or putting user profiles at risk.**

```

```
