````markdown
# Keres Browser — Fingerprint Architecture

**Version:** 1.0  
**Status:** Implemented  
**Date:** August 2026

---

> **Stage 7 status (2026-08):** the fingerprint system is implemented at
> `src-tauri/src/fingerprint/` (`model`, `seed`, `generator`, `validator`,
> `repository`, `history`, `audit`, `manifest`, `manager`, `errors`). The
> environment is generated deterministically at profile-create, persisted to
> `profiles/<id>/environment.json`, carried into the runtime as an engine-neutral
> `EnvironmentManifest`, and translated by each engine provider through its own
> module. **Implementation deviation:** per AGENTS.md §8 ("do not allow
> Chromium-specific assumptions to spread"), engine translation lives in the
> engine modules (`engines/chromium/environment.rs`,
> `engines/gecko/environment.rs`) rather than under `fingerprint/adapters/` as
> the planning doc's §53 diagram shows. The fingerprint layer stays engine-neutral
> and owns only the manifest contract. Capability coverage: stock engines honor
> browser identity, locale, timezone (partial), and display (partial); canvas /
> graphics / fonts / audio remain `Unsupported` and are reported honestly until a
> patched runtime (see `ADR-006`) is integrated.

> **Stage 7A status (2026-08):** the dead-surface gaps are closed. `media`
> (`MediaEnvironment { audio, video }`) and `behavior` (`BehaviorCharacteristics
{ navigator_webdriver }`) are in the manifest, descriptor, validator, per-engine
> adapters, and audit. Stock hardening (see the matrix in
> `ENGINE_COMPATIBILITY.md` §6A): Chromium controls `navigator.webdriver` natively
> via flags; Gecko's `private` preset applies the coherent RFP +
> `privacy.fingerprintingProtection` set. The **Camoufox variant**
> (`Engine::Camoufox`, `engines/gecko/camoufox/`) consumes the same manifest as a
> `CAMOU_CONFIG` JSON document and upgrades the deeper surfaces (canvas, fonts,
> graphics, audio, media) with honest capability reporting. Explicit Camoufox
> requests that cannot be resolved fail with `ENGINE_VARIANT_UNAVAILABLE` (never a
> silent stock downgrade). See `stages/stage7a.md` and
> `decisions/ADR-007-engine-variant-and-hardening-policy.md`.

> **Stage 30 status (2026-10, ADR-007 amendment A30):** automation disclosure
> is retired — Keres never passes `--enable-automation`, so no Chromium
> launch ever shows the "controlled by automated test software" infobar and
> stock Chromium presents `navigator.webdriver = false` (the Camoufox
> posture). `fingerprint.behavior` is `Unsupported` on Chromium; a stored
> `true` is reported, never translated. Device classes are user-chosen
> (`desktop`/`laptop`/`tablet`/`mobile`, each with real-device display rows)
> and `target_os` gains `android`/`ios` with handheld UA branches; incoherent
> device↔OS pairs are refused at generation, never coerced. Camoufox refuses
> mobile pins and defaults to a light theme (`browser.theme.*-theme = 1`).

---

## 1. Purpose

The Fingerprint System manages browser environment characteristics for each Keres profile.

It is responsible for:

- Profile environment definitions
- Fingerprint consistency
- Engine-specific translation
- Environment generation
- Configuration validation
- Fingerprint persistence
- Fingerprint compatibility
- Environment auditing

Fingerprint functionality must remain behind the engine abstraction.

---

## 2. Core Principle

A fingerprint is an **environment**, not a collection of unrelated values.

```text
Profile
   ↓
Environment Identity
   ↓
Fingerprint Configuration
   ↓
Engine Provider
   ↓
Browser Runtime
```
````

Keres must avoid allowing users to independently configure dozens of unrelated fingerprint values.

---

## 3. Architecture

```text
                 Profile
                    │
                    ▼
           Environment Manager
                    │
          ┌─────────┴─────────┐
          │                   │
   Environment Profile    Validation
          │
          ▼
   Fingerprint Configuration
          │
    ┌─────┴──────┐
    │            │
 Chromium      Gecko
 Provider      Provider
    │            │
    ▼            ▼
Chromium      Firefox
```

---

## 4. Fingerprint Layers

The system should consider several browser-environment layers:

```text
Browser
├── Browser Identity
├── Operating Environment
├── Display
├── Graphics
├── Locale
├── Timezone
├── Fonts
├── Media
├── Storage
├── Sensors
├── Network
└── Protocol / Transport Characteristics
```

Not every layer is directly controlled by Keres.

---

## 5. Browser Identity

The environment may contain browser identity information such as:

```text
Browser Family
Browser Version
Platform
User-Agent
Language
```

Values must remain internally coherent.

---

## 6. Operating Environment

The environment may describe:

```text
Operating System
CPU Architecture
Platform
Device Class
```

Keres must not claim to transform an operating system into another physical operating system merely through browser configuration.

---

## 7. Display Environment

Supported display characteristics may include:

```text
Screen Width
Screen Height
Available Width
Available Height
Device Pixel Ratio
Color Depth
Pixel Depth
```

Values should be generated as a coherent set.

---

## 8. Graphics Environment

Where supported by the engine:

```text
WebGL
GPU Characteristics
Renderer
Vendor
Graphics Capabilities
```

Graphics values must correspond to the selected environment.

---

## 9. Canvas

Canvas behavior may contribute to browser fingerprinting.

Keres should treat canvas behavior as an engine/provider capability.

```text
Profile
   ↓
Fingerprint Policy
   ↓
Engine Provider
   ↓
Canvas Behavior
```

The implementation must preserve normal website functionality wherever possible.

---

## 10. WebGL

WebGL characteristics may include:

```text
Vendor
Renderer
Supported Extensions
Capabilities
```

Keres must avoid producing combinations that are internally inconsistent.

---

## 11. Audio

Audio fingerprinting may be affected by browser and system behavior.

If Keres provides an audio-related environment policy, it must be implemented by the engine provider.

The Profile Manager must not directly manipulate browser internals.

---

## 12. Fonts

Font availability can contribute to fingerprinting.

Keres should treat fonts primarily as an operating-system/environment characteristic rather than attempting arbitrary per-profile font fabrication.

Where font controls are supported, they must be:

- Engine-specific
- Profile-scoped
- Tested
- Consistent with the selected environment

---

## 13. Locale

Locale configuration may include:

```text
Language
Language Preferences
Regional Formatting
```

Example:

```text
en-US
```

Locale must remain consistent with related environment settings.

---

## 14. Timezone

Timezone is part of the environment configuration.

Example:

```text
America/New_York
```

Timezone must be consistent with the selected environment where possible.

---

## 15. Screen and Timezone Coherence

Keres should avoid arbitrary combinations such as:

```text
Locale: en-US
Timezone: Asia/Tokyo
```

when the selected environment is intended to represent a consistent user environment.

The system should validate obvious contradictions without pretending that every legitimate combination is impossible.

---

## 16. Network Environment

Network information is handled by the Network Manager.

```text
Fingerprint Environment
          │
          ├── Browser Characteristics
          │
          └── Network Configuration
                       │
                       ▼
                    Proxy
```

The Fingerprint System must not implement proxy routing itself.

---

## 17. IP and Browser Environment

Keres should treat network identity and browser environment as related but separate systems.

```text
Browser Environment
        +
Network Environment
        =
Session Environment
```

The system should be capable of identifying obvious mismatches.

---

## 18. TLS / Transport

Transport characteristics may vary according to:

- Browser engine
- Browser version
- Operating system
- Network stack
- Runtime implementation

Keres must not assume that a browser-level configuration can arbitrarily change every transport characteristic.

Where transport configuration is supported, it belongs to the appropriate engine/network provider.

---

## 19. Environment Identity

Each profile should have a stable environment identity.

Conceptually:

```text
Environment
├── environment_id
├── seed
├── engine
├── platform
├── locale
├── timezone
├── display
├── graphics
└── capabilities
```

The environment identity must persist across launches unless the user intentionally changes it.

---

## 20. Seed-Based Generation

Generated environments should use a deterministic seed.

```text
Seed
 ↓
Environment Generator
 ↓
Fingerprint Configuration
```

The same seed should produce the same configuration for the same generator version.

This allows:

- Reproducibility
- Stable profiles
- Debugging
- Testing
- Migration

---

## 21. Generator Version

The seed alone is insufficient.

The generated environment should also track:

```text
generator_version
engine_version
environment_schema_version
```

Example:

```text
Environment
├── seed: ...
├── generator: 2
├── schema: 1
└── engine: chromium
```

This prevents silent changes after generator updates.

---

## 22. Stable Profiles

A normal profile should maintain a stable environment.

```text
Profile Created
      ↓
Environment Generated
      ↓
Environment Persisted
      ↓
Every Launch
      ↓
Same Environment
```

Keres must not regenerate a new environment on every browser launch unless the user explicitly requests it.

---

## 23. Environment Rotation

If Keres supports environment regeneration, it must be an explicit operation.

```text
Profile
   ↓
Regenerate Environment
   ↓
New Environment
   ↓
User Confirmation
   ↓
Persist
```

Regeneration may affect compatibility with existing sessions and website state.

---

## 24. Environment Locking

Once a profile is actively used, Keres should treat its environment as stable.

Changing major environment characteristics should require explicit confirmation.

Example:

```text
Change Environment?

This may affect sites that remember
your previous browser environment.

[Cancel] [Change]
```

---

## 25. Profile Environment Modes

Profile creation offers exactly two choices.

```text
Environment

● Standard
○ Private
```

Each choice generates its own unique, coherent environment from a fresh seed —
no two profiles share a fingerprint. Advanced fingerprint values remain hidden
by default. Legacy presets (automation/developer/custom) are still honored for
existing profiles but are never offered during creation.

---

## 26. Standard Mode

Standard mode generates a coherent environment automatically with a stable
default locale (en-US) so the browser language never surprises the user.
Display, hardware class, and fonts vary per seed, so each Standard profile is
still unique.

```text
User
 ↓
Create Profile
 ↓
Standard
 ↓
Keres generates unique environment
 ↓
Profile Ready
```

The user should not need to understand fingerprinting.

---

## 27. Private Mode

Private mode generates a unique coherent environment with stronger
signal reduction: a seed-drawn locale/timezone pair (always region-coherent),
a seed-drawn display from the curated device pool, common cross-platform
fonts, seeded canvas noise, and `navigator.webdriver=false`. Best paired with
the Camoufox engine, which enforces these values at C++ level via
`CAMOU_CONFIG`. No mode promises invisibility against third-party detection —
Private only reduces routine automation signals while staying coherent.

---

## 28. Validation

Validation should detect:

- Impossible combinations
- Unsupported engine values
- Unsupported platform values
- Invalid locale
- Invalid timezone
- Invalid display configuration
- Provider capability mismatches

Validation should produce actionable errors.

---

## 29. Capability Model

Not every engine supports every fingerprint capability.

```text
FingerprintCapabilities
├── browser_identity
├── locale
├── timezone
├── display
├── graphics
├── canvas
├── audio
├── fonts
├── media
└── network_environment
```

Capabilities must be queried from the active engine provider.

---

## 30. Engine Translation

The same high-level environment may need different implementation for Chromium and Gecko.

```text
Environment
    │
    ├───────────────┐
    ▼               ▼
Chromium          Gecko
Adapter            Adapter
    │               │
    ▼               ▼
Chromium          Firefox
```

The Profile Manager must not contain Chromium- or Firefox-specific fingerprint logic.

---

## 31. Browser Engine Compatibility

An environment may be valid for Chromium but unavailable for Gecko.

Example:

```text
Environment
      ↓
Gecko Capability Check
      ↓
Unsupported?
      ↓
Generate Compatible Environment
```

Keres should not silently apply incompatible configuration.

---

## 32. Environment Migration

When the engine changes:

```text
Chromium
   ↓
Change Engine
   ↓
Compatibility Check
   ↓
Environment Translation
   ↓
New Engine Environment
```

Keres must determine which environment properties can be preserved.

---

## 33. Engine-Specific Values

Some values should not be shared between engines.

```text
Shared Environment
        │
   ┌────┴────┐
   │         │
Chromium   Gecko
Specific   Specific
Values     Values
```

Engine-specific values belong to the provider layer.

---

## 34. Fingerprint Storage

Fingerprint configuration should be stored separately from general profile metadata.

Conceptually:

```text
profiles/
└── <profile-id>/
    ├── profile.json
    ├── environment.json
    └── browser-data/
```

The exact storage implementation is defined by `STORAGE_ARCHITECTURE.md`.

---

## 35. Example Environment

```json
{
  "environment_id": "env_01",
  "seed": "generated-seed",
  "schema_version": 1,
  "generator_version": 1,
  "engine": "chromium",
  "locale": "en-US",
  "timezone": "America/New_York",
  "display": {
    "width": 1920,
    "height": 1080,
    "device_pixel_ratio": 1
  }
}
```

This is an architectural example, not a fixed fingerprint preset.

---

## 36. Realism

Keres should prioritize **coherence over randomness**.

Bad approach:

```text
Random User-Agent
Random Screen
Random Timezone
Random GPU
Random Locale
```

Better:

```text
Environment Seed
       ↓
Coherent Environment
       ↓
Validated Configuration
```

Randomness alone does not create a believable environment.

---

## 37. Stability

Fingerprint stability should be measured across:

```text
Launch 1
Launch 2
Launch 3
Engine Restart
Application Restart
```

A stable profile should produce the expected stable environment.

---

## 38. Environment Auditing

Keres may provide an environment audit.

```text
Environment Audit
├── Browser
├── Display
├── Graphics
├── Locale
├── Timezone
├── Storage
├── Network
└── Engine
```

The audit should report:

```text
Consistent
Warning
Unsupported
Unknown
```

---

## 39. Detection Testing

Keres may provide a testing environment for development and diagnostics.

Testing should focus on:

- Environment consistency
- Browser compatibility
- Privacy behavior
- Automation compatibility
- Regression detection

Results should not be presented as a guarantee that a profile will be accepted by a third-party website.

---

## 40. Detection Lab Boundary

The Detection Lab is a diagnostic component.

```text
Detection Lab
      ↓
Test Browser
      ↓
Collect Results
      ↓
Environment Audit
```

It must not become a mechanism for guaranteeing circumvention of a particular website's security controls.

---

## 41. Fingerprint Changes

Changes should be classified:

### Low Impact

```text
Language Preference
Display Preference
```

### Medium Impact

```text
Timezone
Graphics Configuration
Browser Environment
```

### High Impact

```text
Major Engine Change
Operating Environment Change
Profile Regeneration
```

The exact classification can evolve with testing.

---

## 42. Environment History

Keres should optionally record environment changes:

```text
Environment History
├── Created
├── Modified
├── Regenerated
├── Migrated
└── Restored
```

This assists debugging and profile recovery.

---

## 43. Fingerprint Backup

Environment configuration should be included in profile backup.

```text
Profile Backup
├── Metadata
├── Environment
├── Browser State
└── Extensions
```

Restoring a profile should restore its environment configuration.

---

## 44. Security

Fingerprint configuration may reveal information about a user's environment.

Keres must protect it like other profile configuration.

It must not be unnecessarily transmitted to external services.

---

## 45. Privacy

By default:

```text
Fingerprint Configuration
        ↓
Local Storage
```

Keres should not upload fingerprint configurations to a Keres server unless the user explicitly enables a service requiring it.

---

## 46. MCP Access

MCP tools should not expose raw fingerprint internals by default.

Prefer:

```text
create_profile()
update_environment()
get_environment_summary()
```

over unrestricted low-level fingerprint manipulation.

AI agents should operate within the same capability and permission boundaries as other automation clients.

---

## 47. Automation Isolation

An automation agent must not be able to silently change a profile's environment unless the operation is explicitly authorized.

```text
Agent
 ↓
Automation API
 ↓
Permission Check
 ↓
Environment Manager
 ↓
Change
```

---

## 48. Fingerprint Reset

Keres should provide:

```text
Reset Environment
```

as an explicit profile action.

Reset should:

1. Generate a new environment.
2. Validate it.
3. Preserve profile browser data unless the user requests a full reset.
4. Record the change.
5. Require confirmation where appropriate.

---

## 49. Full Profile Reset

Fingerprint reset must be distinct from profile deletion.

```text
Reset Environment
      ≠
Delete Profile
```

A user should not accidentally lose:

- Cookies
- Sessions
- Local storage
- Browser history

when only changing the environment.

---

## 50. Failure Handling

If environment generation fails:

```text
Generation Failed
      ↓
Do Not Modify Existing Environment
      ↓
Report Error
      ↓
Keep Previous Environment
```

Updates must be atomic.

---

## 51. Testing

### Generator Tests

- Deterministic seed behavior
- Schema validation
- Generator version handling
- Invalid input handling

### Coherence Tests

- Locale/timezone
- Display configuration
- Browser identity
- Graphics configuration
- Engine compatibility

### Persistence Tests

- Restart
- Profile reload
- Backup
- Restore
- Migration

### Engine Tests

- Chromium translation
- Gecko translation
- Capability detection
- Unsupported features

---

## 52. Regression Testing

Every engine update must verify:

```text
Environment Generation
        ↓
Engine Translation
        ↓
Browser Launch
        ↓
Environment Exposure
        ↓
Consistency
```

Changes that unexpectedly alter established environment behavior should fail compatibility tests.

---

## 53. Architecture Directory

Conceptually:

```text
runtime/
└── fingerprint/
    ├── mod.rs
    ├── environment.rs
    ├── generator.rs
    ├── seed.rs
    ├── validator.rs
    ├── capabilities.rs
    ├── migration.rs
    ├── history.rs
    ├── audit.rs
    └── adapters/
        ├── chromium.rs
        └── gecko.rs
```

Exact structure may change during implementation.

---

## 54. Responsibility Boundaries

### Fingerprint System Owns

```text
Environment Identity
Environment Generation
Environment Validation
Environment Persistence
Environment Migration
Environment Auditing
Engine Translation
```

### Engine Owns

```text
Actual Browser Implementation
Engine-Specific Behavior
Engine Capabilities
```

### Profile Manager Owns

```text
Profile Identity
Profile Lifecycle
Profile Metadata
```

### Network Manager Owns

```text
Proxy
Network Routing
Network Health
```

---

## 55. What the Fingerprint System Must Not Own

It must not own:

- Browser process lifecycle
- MCP transport
- AI agents
- User authentication
- Billing
- Cloud synchronization
- Website-specific behavior
- Guaranteed detection bypass

---

## 56. Final Architecture

```text
                         Keres Profile
                              │
                              ▼
                    Environment Manager
                              │
                    ┌─────────▼─────────┐
                    │ Fingerprint Model │
                    └─────────┬─────────┘
                              │
                    ┌─────────▼─────────┐
                    │    Validator      │
                    └─────────┬─────────┘
                              │
                    ┌─────────▼─────────┐
                    │ Engine Translation│
                    └─────────┬─────────┘
                              │
                    ┌─────────┴─────────┐
                    │                   │
                Chromium              Gecko
                Adapter               Adapter
                    │                   │
                    ▼                   ▼
                Chromium             Firefox
```

---

## 57. Architectural Goal

> **Keres should generate stable, coherent browser environments while hiding fingerprint complexity from normal users.**

The system should prioritize:

1. Coherence over randomization.
2. Stability over unnecessary rotation.
3. Engine compatibility over arbitrary configuration.
4. Choices over technical settings.
5. Local ownership over unnecessary data collection.
6. Explicit changes over silent environment mutation.
7. Replaceable engine-specific implementations.

> **One profile. One coherent environment. Stable by default. Configurable when necessary.**

```

```
