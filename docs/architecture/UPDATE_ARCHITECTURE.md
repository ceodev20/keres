````markdown id="3h7v2k"
# Keres Browser — Update Architecture

**Version:** 1.1  
**Status:** Implemented (Stage 17, August 2026 — see §18 as-built map)  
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

---

## 18. As-Built Map (Stage 17)

Decisions and mechanics live in `decisions/ADR-017-updates-and-distribution.md`
and `docs/RELEASE.md`; this section maps the plan sections above to what is
implemented.

### 18.1 Application updates (`updates/`)

- Wire format is the Tauri-updater static JSON feed (§5) with minisign-signed
  artifacts (same verifier family as the official plugin — `minisign-verify`;
  keys produced by `tauri signer`). The implementation is a thin self-owned
  module rather than `tauri-plugin-updater` (ADR-017 D3) so every
  verification path is hermetically testable.
- Feed URL is **user configuration** (`UpdateSettings.feedUrl`, default empty).
  Empty ⇒ update checking disabled and Keres contacts **no** host — the
  privacy-first default (§16). HTTPS required; loopback HTTP accepted for
  tests/dev only.
- Pipeline: check → download (size-capped) → **minisign verify before
  anything is trusted** → SHA-256 evidence → stage to
  `<cache>/updates/` → launch the platform installer → app exits so the
  install can land. Any verification failure discards the artifact (§6).
  Per-OS installers: Windows MSI (`/passive`) / NSIS (`/S`) handoff;
  macOS `.app.tar.gz` extract + bundle swap + reopen; Linux AppImage
  swap + relaunch (package installs refuse with apt guidance). A feed
  entry without a working installer is treated as a broken promise, so
  unsupported build targets fail compilation (`platform_installer`).
- IPC: `update_status` / `update_check_now` / `update_install`; Settings
  "Updates" card. Startup auto-check is opt-in, log-only, and transmits only
  the version number.
- Installers are **not** Authenticode-signed (ADR-017 D2); SmartScreen
  reality is documented in RELEASE.md §5. Update integrity does not depend on
  it.

### 18.2 Engine/runtime updates (`engines/common/updates.rs`)

- `engine_update_check(engine)`: read-only comparison of the resolved managed
  version against the same upstream feed acquisition uses (CfT JSON /
  Mozilla product-details / Camoufox GitHub releases). System or env-override
  runtimes report honestly that they have no managed update feed.
- `engine_rollback(engine)`: non-destructive quarantine — the newest installed
  `versions/<v>` directory moves to `versions/.disabled/<v>`, so resolution
  falls back to the previous version (§10). Nothing is deleted; re-running
  `engine_install` restores the newest.
- Install-time integrity ledger (Stage 16) is unchanged and remains the
  acquisition trust anchor.

### 18.3 Distribution & publishing

- `release.yml` (tag `v*`): a 3-OS matrix (Windows x64 MSI+NSIS, macOS
  universal DMG+`.app.tar.gz`, Linux x64 AppImage+`.deb`) plus standalone
  `keres-cli-<os>` binaries. Each job emits a feed fragment
  (`.github/scripts/feed-fragment.mjs`); the merge job
  (`merge-feed.mjs`) combines them into one multi-platform `latest.json`
  (refuses to publish unless all four platform keys are present and every
  URL resolves to a mirrored file), writes `SHA256SUMS.txt`, publishes to
  this repo's Release, and mirrors everything to the PUBLIC
  `tunagy/keres-releases` repo that the built-in feed points at (via the
  `RELEASE_PAT` secret) - see RELEASE.md sections 3-4. Universal macOS
  serves both `darwin-aarch64` and `darwin-x86_64` keys from one artifact.

Source stays private: this repo's own release assets are collaborator-only; the public gets installers + feed only, never source (hosting overridable via the `RELEASE_BASE_URL` repository variable).

- Client SDKs: `@keres/playwright` (npm, now ships compiled `dist/` with
  types) and `keres-playwright` (PyPI) publish on `client-*-v*` tags via
  `publish-npm.yml` / `publish-python.yml`; version policy is pinned to the
  `KERES_GATEWAY_V1` protocol contract (ADR-017 D5). npm provenance stays off
  while the source repo is private; PyPI Trusted Publishing is documented as
  the flip-when-public path.

```

```
