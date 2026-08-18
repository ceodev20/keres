````markdown
# Stage 7 — Fingerprint Architecture

**Status:** Planning

## Objective

Build Keres' browser identity system so each profile has a coherent, persistent, engine-aware identity.

The system must prioritize **consistency and realism over arbitrary randomization**.

---

## 1. Fingerprint Model

Create the core fingerprint model.

```text
Fingerprint
├── id
├── seed
├── platform
├── browser
├── language
├── timezone
├── screen
├── hardware
├── graphics
├── media
├── fonts
├── network
└── version
````

The model must be versioned.

---

## 2. Identity vs Fingerprint

Keep these concepts separate.

```text
Profile
   │
   ↓
Identity
   │
   ↓
Fingerprint
   │
   ↓
Engine Representation
```

### Identity

Represents what the profile is intended to be.

Examples:

* Windows
* English
* Europe/Berlin
* Desktop
* 1920×1080

### Fingerprint

Represents the technical browser characteristics derived from that identity.

### Engine Representation

Represents how Chromium or Gecko implements those characteristics.

---

## 3. Fingerprint Seed

Each profile receives a stable fingerprint seed.

The seed should provide deterministic generation.

```text
Profile ID
    +
Fingerprint Seed
    ↓
Deterministic Identity
```

Restarting the same profile must not unexpectedly generate a completely different identity.

---

## 4. Identity Generation

Create an identity generator that produces internally compatible combinations.

Example:

```text
Platform
   ↓
Browser Family
   ↓
Browser Version
   ↓
Screen
   ↓
Graphics
   ↓
Fonts
   ↓
Locale
   ↓
Timezone
   ↓
Hardware
```

The generator must avoid obviously contradictory combinations.

---

## 5. Browser Identity

Represent:

* Browser family
* Browser version
* Engine
* Platform
* Operating-system characteristics

The system must respect real compatibility relationships between these properties.

---

## 6. Locale & Language

Support:

* Primary language
* Accepted languages
* Locale
* Timezone

These values should remain consistent across the browser identity.

Example:

```text
Locale: en-GB
Timezone: Europe/London
Languages: en-GB, en
```

The system should avoid generating arbitrary incompatible combinations.

---

## 7. Screen Characteristics

Represent:

* Screen width
* Screen height
* Available width
* Available height
* Device pixel ratio
* Color depth
* Orientation

Screen characteristics should be internally consistent.

---

## 8. Hardware Characteristics

Represent:

* Logical CPU count
* Memory class
* Device category
* Hardware capabilities

Values should remain plausible for the selected platform and browser environment.

Do not attempt to claim hardware characteristics that the underlying engine cannot reliably represent.

---

## 9. Graphics Characteristics

Create the abstraction for:

* WebGL vendor
* WebGL renderer
* Graphics capabilities
* WebGPU characteristics where supported

Graphics identity must remain consistent with the selected platform and hardware model.

---

## 10. Canvas & Rendering Characteristics

Create the architecture for browser rendering characteristics.

Support the representation of:

* Canvas behavior
* Rendering characteristics
* Text rendering characteristics
* Pixel behavior

Do not introduce unnecessary per-request randomization.

The same profile should produce stable behavior.

---

## 11. Fonts

Represent the profile's expected font environment.

The system should distinguish between:

```text
Declared Identity
       ↓
Expected Fonts
       ↓
Engine Implementation
```

Font configuration must not blindly claim fonts that cannot actually exist in the runtime environment.

---

## 12. Media Capabilities

Represent:

* Audio capabilities
* Video capabilities
* Media codecs
* Device categories

Only capabilities supported by the selected runtime should be exposed.

---

## 13. WebRTC Identity

Create the architecture for WebRTC-related identity.

The system must prevent accidental leakage of network information where the selected runtime and network configuration provide controls for doing so.

Implementation must remain inside the engine/network boundaries.

---

## 14. Engine Fingerprint Adapter

Translate the generic fingerprint into engine-specific behavior.

```text
Keres Fingerprint
        │
        ├──────────────┐
        ↓              ↓
Chromium Adapter   Gecko Adapter
        ↓              ↓
Chromium          Gecko
```

The fingerprint system must not directly manipulate engine internals.

---

## 15. Fingerprint Capability Matrix

Not every fingerprint property will be equally controllable on both engines.

Example:

```text
Property             Chromium       Gecko
──────────────────────────────────────────
Language                ✓             ✓
Timezone                ✓             ✓
Screen                  ✓             ✓
Hardware                ✓             ✓
WebGL                   ✓             ✓
Canvas                  Partial       Partial
Fonts                   Partial       Partial
WebGPU                  Version       Version
```

Actual capability values must come from the runtime rather than assumptions.

---

## 16. Native vs Controlled Properties

Classify fingerprint properties.

```text
Fingerprint Property
        ↓
┌─────────────────────────────┐
│ Native                      │
│ Configurable                │
│ Engine Controlled            │
│ Environment Controlled       │
│ Unsupported                 │
└─────────────────────────────┘
```

Keres must not claim to control a property that the selected runtime cannot reliably control.

---

## 17. Fingerprint Consistency Engine

Create validation rules between fingerprint properties.

Examples:

```text
OS
 ↕
Browser
 ↕
Engine
 ↕
Fonts
 ↕
Graphics
 ↕
Screen
 ↕
Locale
```

A fingerprint should be rejected or regenerated when it creates obviously contradictory combinations.

---

## 18. Fingerprint Lifecycle

```text
Create Profile
      ↓
Generate Identity
      ↓
Generate Fingerprint
      ↓
Validate
      ↓
Persist
      ↓
Launch Engine
      ↓
Apply Engine Representation
      ↓
Validate Runtime
```

Fingerprint changes must be explicit.

Launching a profile should not silently regenerate its identity.

---

## 19. Fingerprint Versioning

Fingerprint schemas must be versioned.

```text
Fingerprint v1
Fingerprint v2
Fingerprint v3
```

When the schema changes:

* Existing profiles remain readable.
* Migration is explicit.
* Existing identities are preserved.
* Unsupported properties are handled safely.

---

## 20. Fingerprint Locking

When a profile is running:

```text
Profile
   ↓
Fingerprint
   ↓
Locked
```

Fingerprint-affecting changes should require stopping the profile first.

This prevents an identity from changing unexpectedly during a session.

---

## 21. Runtime Verification

After engine startup, Keres should verify that important configured properties are represented as expected.

```text
Configured Identity
        ↓
Browser Runtime
        ↓
Verification
        ↓
Consistent?
   ├── Yes
   └── No → Diagnostic
```

Verification should identify mismatches rather than silently modifying the profile.

---

## 22. Fingerprint Diagnostics

Provide diagnostics such as:

```text
Fingerprint
├── Identity
├── Engine
├── Version
├── Locale
├── Timezone
├── Screen
├── Hardware
├── Graphics
├── Fonts
├── Media
└── Verification Status
```

Sensitive profile data must not be exposed through diagnostics or logs.

---

## 23. Testing

Create deterministic fingerprint tests.

### Generation

* Same seed produces same identity.
* Different profiles do not unintentionally share identity.
* Invalid combinations are rejected.

### Persistence

* Fingerprint survives restart.
* Profile duplication creates an independent identity.
* Fingerprint migration works.

### Engine

Test the same fingerprint against:

```text
Chromium
Gecko
```

### Consistency

Test relationships between:

* OS
* Browser
* Engine
* Locale
* Timezone
* Screen
* Hardware
* Graphics
* Fonts

### Regression

Fingerprint behavior must be tested whenever:

* Browser engines update.
* Fingerprint adapters change.
* Profile schemas change.

---

## Architecture

```text
                         Profile
                            │
                            ↓
                         Identity
                            │
                            ↓
                     Fingerprint Model
                            │
                  ┌─────────┴─────────┐
                  ↓                   ↓
          Consistency Engine      Versioning
                  │
                  ↓
          Fingerprint Adapter
             /            \
            ↓              ↓
       Chromium          Gecko
            ↓              ↓
           CDP            BiDi
            \              /
             └──────┬───────┘
                    ↓
              Runtime Browser
                    ↓
               Verification
```

---

## Important Boundaries

### Profile System

Owns:

* Identity association
* Fingerprint persistence
* Fingerprint lifecycle

### Fingerprint System

Owns:

* Fingerprint generation
* Consistency
* Validation
* Versioning
* Identity representation

### Engine Adapter

Owns:

* Engine-specific implementation
* Engine-specific limitations
* Runtime application
* Runtime verification

### Runtime

Owns:

* Process
* Lifecycle
* Health

The fingerprint system must not manage browser processes.

---

## Security & Privacy

Fingerprint configuration is profile data.

Therefore:

* Do not expose it unnecessarily.
* Do not include it in logs.
* Do not transmit it externally without explicit authorization.
* Do not use remote fingerprint-generation services by default.
* Keep fingerprint generation local.
* Protect exported profiles containing fingerprint configuration.

---

## Non-Goals

Stage 7 must not implement:

* Guaranteed anti-detection
* Guaranteed CAPTCHA bypass
* Guaranteed Cloudflare bypass
* Per-request fingerprint randomization
* Arbitrary browser-property spoofing
* Network proxy infrastructure
* MCP
* AI agents
* Full automation API
* Enterprise synchronization

---

## Exit Criteria

Stage 7 is complete when:

* Every profile can have a persistent identity.
* Fingerprints are deterministic and versioned.
* Fingerprints are internally consistent.
* Chromium and Gecko have separate fingerprint adapters.
* Engine-specific limitations are represented through capabilities.
* Fingerprint-affecting changes are controlled.
* Fingerprints survive browser restarts.
* Profile duplication produces independent identities.
* Runtime verification detects important mismatches.
* Fingerprint behavior has deterministic and cross-engine tests.
* No fingerprint logic leaks into the Runtime Manager.
* No universal detection-evasion claims are built into the product.

---

## Stage 7 Principle

> **A Keres fingerprint is a coherent browser identity, not a bag of randomized values.**

Keres should make profiles internally consistent, persistent, and engine-aware rather than attempting to randomly manipulate every browser signal.

```
```
