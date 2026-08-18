````markdown
# Stage 7 — Fingerprint Architecture

**Status:** Implemented
**Last Updated:** August 2026
**Companion docs:** `engines/FINGERPRINT_ARCHITECTURE.md`, `architecture/STORAGE_ARCHITECTURE.md`, `docs/ERROR_HANDLING.md`, `docs/MEMORY.md`, `decisions/ADR-006-engine-fork-strategy.md`, `api/ENVIRONMENT_API.md`

---

## Objective

Build Keres' browser identity system so every profile has a **deterministic, coherent,
persistent, engine-aware identity** — and so the architecture is genuinely capable of
*engine-level* fingerprint control (C++ patch contract), not JS shims.

> **Exit criterion (STAGES.md):** a profile has a deterministic identity that remains
> consistent across launches and is correctly represented by the selected engine.

> **Stage 7 principle:** a Keres fingerprint is a coherent browser identity, not a bag
> of randomized values.

---

## Confirmed Scope Decisions (2026-08)

| Decision | Choice |
| -------- | ------ |
| Subsystem location | Top-level `src-tauri/src/fingerprint/` (sibling of `profile/`, `runtime/`, `engines/`) |
| Launch threading | Engine-neutral environment carried in `RuntimeConfig`; each provider translates it via its own adapter |
| Environment lifecycle | Generated deterministically at profile-create, persisted to `profiles/<id>/environment.json`; regeneration is an explicit confirmed action |
| Engine contract | A versioned **environment manifest** consumed by both stock and patched engines (MaskConfig-style reader) |
| Engine patches | Stage 7 **starts both forks**: Camoufox-based Gecko runtime + Chromium patch-set pipeline. Fork work is scoped to *foundation* (pipeline, contract, first patches) — full canvas/WebGL/audio/font surface coverage is iterative and continues through Stage 13 |
| Frontend | Minimal: environment summary + regenerate (with confirmation) on the Profiles page. Full UX is Stage 14 |

Recording the fork decision requires an ADR (AGENTS.md §4/§24/§33): Keres does not maintain a
Chromium fork unless there is a clear product requirement that cannot reasonably be satisfied
otherwise. The user has declared that requirement; the stage must record it in
`decisions/ADR-006-engine-fork-strategy.md` before any fork work starts.

---

## Phase A — Fingerprint Core (Rust, engine-neutral)

New `src-tauri/src/fingerprint/` module. The core is **engine-neutral**: it knows nothing
about Chromium, Gecko, CDP, or BiDi.

```text
src-tauri/src/fingerprint/
├── mod.rs          # wiring + pub exports
├── model.rs        # EnvironmentModel + schema_version
├── seed.rs         # deterministic seed generation + derivation
├── generator.rs    # seed + preset → coherent EnvironmentModel (tracks generator_version)
├── presets.rs      # templates for standard/private/automation/developer/custom
├── validator.rs    # coherence validation (locale/timezone, display, engine/platform, preset/custom)
├── repository.rs   # profiles/<id>/environment.json, atomic writes, migration hook
├── manager.rs      # EnvironmentManager: get / generate-on-create / regenerate / update / audit
├── audit.rs        # consistency report (Consistent | Warning | Unsupported | Unknown)
├── history.rs      # change log (created/regenerated/migrated/restored)
└── manifest.rs     # engine contract — serializes EnvironmentModel to a versioned manifest
```

### Model — `model.rs`

`EnvironmentModel` (versioned, persisted) covers the FINGERPRINT_ARCHITECTURE layers:

```text
EnvironmentModel (schemaVersion: 1)
├── environment_id              # env_<millis>_<counter>
├── seed
├── generator_version
├── preset                      # standard | private | automation | developer | custom
├── browser                     # family, version, user_agent, language, navigator_webdriver
├── os                          # platform, architecture, device_class
├── display                     # width, height, available_*, device_pixel_ratio, color_depth
├── graphics                    # webgl_vendor, webgl_renderer, capabilities
├── canvas                      # behavior policy (seeded noise, native, disabled)
├── fonts                       # expected font families
├── locale                      # language + language_preferences
├── timezone
├── hardware                    # logical_cores, memory_class
└── media                       # audio/video capability expectations
```

Every dimension is represented. Whether an engine can *apply* a dimension is a separate
question answered by the capability matrix — never silently assumed.

### Seed — `seed.rs`

```text
Profile ID
    +
Fingerprint Seed
    ↓
Deterministic Environment
```

- The same seed + generator version must produce the same environment (reproducibility,
  stable profiles, testing, migration).
- Different profiles must not unintentionally share an identity.
- Launching a profile must **never** silently regenerate its environment.

### Generator — `generator.rs` + presets

`generator_version` is tracked so environment behavior can change explicitly, never silently.

- `standard` → a neutral, coherent environment derived from the host platform.
- `private` → a privacy-leaning but still coherent environment (native RFP-style prefs where
  the engine supports them).
- `automation` → a stable, deterministic, WebDriver-friendly environment.
- `developer` → minimal interference, near-native.
- `custom` → user-specified dimensions; requires validation before persist.

The generator must avoid obviously contradictory combinations (e.g. `en-US` +
`Asia/Tokyo` when the preset implies a single coherent user environment).

### Validation — `validator.rs`

Detects and reports with actionable errors:

- impossible combinations,
- unsupported engine values,
- unsupported platform values,
- invalid locale / timezone / display configuration,
- provider capability mismatches.

### Persistence — `repository.rs`

```text
profiles/
└── <profile-id>/
    ├── metadata/profile.json
    ├── environment.json        # NEW (Stage 7)
    └── browser-data/
```

- Atomic writes (reuses `storage::atomic_write`).
- `migrate()` mirrors the config/profile managers: accepts the current schema version,
  rejects unknown versions instead of silently rewriting.
- Generation failure must not modify an existing environment (atomic update; keep previous).

### Manager — `manager.rs`

```text
get(profile_id)                       # ENVIRONMENT_NOT_FOUND if missing
generate(profile_id, preset)          # create-time path, persisted
regenerate(profile_id)                # explicit, confirmed; refused while runtime active
update(profile_id, request)           # custom env; validated; refused while active
audit(profile_id)
```

Fingerprint-affecting changes are refused while the profile has an active runtime
(`ENVIRONMENT_LOCKED`), mirroring `PROFILE_ACTIVE`.

### Errors

New `Fingerprint` error category + codes (mirrored in TS):

```text
ENVIRONMENT_NOT_FOUND
ENVIRONMENT_GENERATION_FAILED
ENVIRONMENT_INVALID
ENVIRONMENT_DATA_CORRUPTED
ENVIRONMENT_UNSUPPORTED_VALUE
ENVIRONMENT_LOCKED
```

### Profile wiring

- `ProfileManager::create()` generates + persists the environment via `EnvironmentManager`.
- `ProfileManager::launch()` resolves the profile's environment and threads it through the
  runtime (Phase B).

---

## Phase B — Environment Manifest Contract + Launch Threading

### Manifest — `manifest.rs`

The manifest is the single machine-readable contract between the fingerprint core and any
engine — stock or patched:

```json
{
  "schema_version": 1,
  "environment_id": "env_...",
  "seed": "...",
  "generator_version": 1,
  "browser": { "family": "chromium", "user_agent": "...", "language": "en-US" },
  "os": { "platform": "windows", "architecture": "x86_64", "device_class": "desktop" },
  "display": { "width": 1920, "height": 1080, "device_pixel_ratio": 1, "color_depth": 24 },
  "graphics": { "webgl_vendor": "...", "webgl_renderer": "..." },
  "fonts": { "families": ["Arial", "..."] },
  "locale": { "language": "en-US", "preferences": ["en-US", "en"] },
  "timezone": "America/New_York",
  "hardware": { "logical_cores": 8, "memory_class": "16gb" },
  "behavior": { "navigator_webdriver": false }
}
```

Adapters translate the manifest into each engine's consumption mechanism:

```text
EnvironmentManifest
     ├── Stock Chromium  → allowlisted launch args
     ├── Stock Gecko     → allowlisted user.js prefs + args
     ├── Patched Gecko   → Camoufox MaskConfig JSON (env-delivered)
     └── Patched Chromium → Keres MaskConfig-style JSON (env/flag-delivered)
```

### Launch threading

```text
ProfileManager::launch
    ↓
EnvironmentManager.get(profile_id)
    ↓
EnvironmentConfig (engine-neutral, in RuntimeConfig)
    ↓
provider.spawn(config)
    ↓
fingerprint adapter → native args / prefs / manifest file
```

- Add `environment: Option<EnvironmentConfig>` to `RuntimeConfig`
  (`runtime/model.rs`). `None` for profile-less runtimes.
- `RuntimeManager::create_runtime` gains an `environment` parameter (`None` everywhere
  except the profile launch path).
- `EngineConfig` (`engines/core/config.rs`, currently `dead_code`) gains the environment
  field; the `EngineConfigTranslator` becomes the single translation seam as intended in
  Stage 6. The launch path moves toward `EngineConfig` as providers are touched.

---

## Phase C — Stock-Engine Adapters (works today, no fork needed)

`fingerprint/adapters/` translate the manifest into what stock Chromium/Gecko genuinely
support at launch:

### Chromium — `fingerprint/adapters/chromium.rs`

Allowlisted args (extend `engines/chromium/launcher.rs`):

- `--lang=<locale>`
- `--user-agent=<ua>` (only when the manifest declares one)
- `--window-size=<WxH>` / `--device-scale-factor`
- timezone via `TZ` env on POSIX (Windows timezone application is protocol-emulation scope)

### Gecko — `fingerprint/adapters/gecko.rs`

Allowlisted `user.js` prefs (extend `engines/gecko/profile_adapter.rs`):

- `intl.locale.requested`
- `general.useragent.override` (only when declared)
- `privacy.resistFingerprinting` where the preset is `private` and the pref is applied
  as a coherent set, never in isolation
- window/screen via launch args where supported

### Capability honesty

Extend `engines/core/capabilities.rs` with fingerprint capability keys:

```text
FingerprintCapability         Chromium(stock)  Gecko(stock)  Chromium(patched) Gecko(patched)
browser_identity                  ✓               ✓               ✓                ✓
locale                            ✓               ✓               ✓                ✓
timezone                          Partial          Partial          ✓               ✓
display                           Partial          Partial          ✓               ✓
graphics (webgl)                  Unsupported      Unsupported      ✓               ✓
canvas                            Unsupported      Partial          ✓               ✓
fonts                             Unsupported      Unsupported      ✓               ✓
audio/media                       Unsupported      Unsupported      ✓               ✓
```

Notes are mandatory when a level is not `Supported`. Keres never claims to control a
property the selected runtime cannot reliably control.

---

## Phase D — Engine Fork Foundations (long pole)

### ADR-006 — Engine Fork Strategy

Recorded first (AGENTS.md §33). Content:

- Product requirement: coherent engine-level fingerprint control is core to Keres.
- Patch policy: documented, reproducible, versioned, testable, isolated from application
  code, tracked against upstream versions (AGENTS.md §24).
- Update policy: never blindly upgrade; every engine update runs the
  upstream → patches → build → runtime tests → automation tests → profile tests → release
  chain (AGENTS.md §25).
- Licensing review for every integrated fork component.

### Gecko → Camoufox-based runtime — `engines/gecko/camoufox/`

Camoufox (MPL-2.0) is the mature, active patched-Gecko base (C++ `MaskConfig` reader,
config delivered as JSON via environment). AGENTS.md §5 endorses evaluating it.

- Resolution: `KERES_CAMOUFOX_PATH` → managed → (fallback to stock Gecko).
- Acquisition: Camoufox releases (MPL-2.0), versioned under `<runtime_dir>/gecko/` layout.
- Launcher: pass the Keres manifest as Camoufox config JSON.
- **Validation gate:** Camoufox rides Juggler; verify the stock BiDi endpoint (Stage 5
  contract) still works before committing. If BiDi is unavailable, the Camoufox runtime is
  represented as an engine variant with honest capability reporting rather than a silent
  protocol substitution.
- Live integration test: `KERES_TEST_CAMOUFOX=1` — launch, apply a generated manifest,
  evaluate that navigator/screen/UA match the manifest.

### Chromium → patch-set pipeline

Adopt/adapt an open-source single-surface C++ patch-set (license-review
CloakBrowser/Fortress/Clearcote; prefer the clearest MIT/BSD set). Scaffold:

```text
vendor/ (or build/)
├── UPSTREAM_REVISION
├── patches/            # single-surface .patch files + series
├── build.sh            # depot_tools sync → apply patches → gn gen → ninja
├── rebase-monthly.sh   # bump + 3-way apply + regression gate
└── args.gn
```

- First Keres-owned patches prove the pipeline: a MaskConfig-style manifest reader
  (consumes the environment manifest, zero command-line footprint) + `navigator.webdriver`
  source patch.
- Chromium-from-source reality is stated explicitly in the plan and ADR: depot_tools,
  large disk + memory, long builds, and an ongoing upstream-rebase cadence.
- Full canvas/WebGL/audio/font surface coverage is **not** a Stage 7 exit criterion; it is
  iterative and continues through Stage 13 (Compatibility Lab).

---

## Phase E — IPC + Minimal Frontend

### Commands (`commands/environment.rs`)

```text
environment_get(profile_id)            → EnvironmentDescriptor
environment_regenerate(profile_id)     → EnvironmentDescriptor   (explicit + confirmed)
environment_update(profile_id, request)→ EnvironmentDescriptor   (custom env, validated)
environment_validate(environment)      → ValidationReport
environment_audit(profile_id)          → EnvironmentAudit
```

All commands validate IDs, return structured errors, and never expose secrets. Profile
create already generates the environment internally (no separate command).

### Frontend (minimal)

- Types + service + store additions mirroring the existing `profile` pattern.
- Profiles page: environment summary card (preset, locale, timezone, display, engine
  representation status) + **Regenerate environment** action with confirmation.
- Full environment UX (preset selection wizard, custom editing, audit display) is Stage 14.

---

## Phase F — Validation, Tests, Docs

### Tests

- **Generator**: same seed → same environment; different profiles do not share identity;
  invalid combinations rejected; `generator_version` handling.
- **Persistence**: survives restart; migration works; generation failure preserves the
  previous environment; atomic writes.
- **Validation/coherence**: locale/timezone, display, browser identity, graphics, engine
  compatibility, preset vs custom.
- **Manifest contract**: round-trip; schema versioning; per-engine adapter translation.
- **Adapters**: Chromium args / Gecko prefs / Camoufox JSON unit tests; capability matrix
  honesty (stock vs patched).
- **Live engine tests**: `KERES_TEST_CHROMIUM=1`, `KERES_TEST_GECKO=1`, and new
  `KERES_TEST_CAMOUFOX=1` (launch → apply manifest → verify representation → cleanup).
- **Runtime verification**: launched browser reports configured values; mismatches surface
  as diagnostics, never silent modification.

### Validation gate

```text
cargo fmt
cargo clippy --all-targets -D warnings
cargo test
cargo check --release
npm lint / typecheck / format:check / test / build
```

### Docs

- `stages/stage7.md` (this file → Implemented when done)
- `decisions/ADR-006-engine-fork-strategy.md`
- `engines/FINGERPRINT_ARCHITECTURE.md` (Planning → Implemented)
- `architecture/STORAGE_ARCHITECTURE.md` (`environment.json` layout)
- `docs/ERROR_HANDLING.md` (Fingerprint category + codes)
- `docs/MEMORY.md` (state, decisions, working journal)
- `api/` environment surface (PROFILE_API or a new ENVIRONMENT_API)
- `engines/CHROMIUM.md`, `engines/GECKO.md`, `engines/ENGINE_COMPATIBILITY.md`

---

## Identity vs Fingerprint (conceptual)

```text
Profile
   ↓
Identity       ← what the profile is intended to be (Windows, English, Europe/Berlin, 1920×1080)
   ↓
Fingerprint    ← the technical browser characteristics derived from that identity
   ↓
Engine Repr    ← how Chromium or Gecko implements those characteristics
```

The fingerprint system owns generation, consistency, validation, versioning, and identity
representation. Engines own their native implementation and limitations. The Runtime
manager owns processes, lifecycle, and health — **no fingerprint logic may leak into the
Runtime Manager.**

---

## Architecture

```text
                         Profile
                            │
                            ↓
                 EnvironmentManager
                            │
              ┌─────────────┴─────────────┐
              │                           │
        EnvironmentModel            Validator
              │                           │
              └─────────────┬─────────────┘
                            ↓
                  EnvironmentManifest
                            │
              ┌─────────────┼─────────────┐
              ↓             ↓             ↓
     Stock Chromium   Stock Gecko   Patched Engines
     (launch args)    (user.js)     (Camoufox / Keres Chromium)
                          │             │
                          ↓             ↓
                       Browser Runtime
                          ↓
                      Verification
```

---

## Important Boundaries

### Profile System owns

- Identity association, environment persistence, environment lifecycle.

### Fingerprint System owns

- Environment identity, generation, validation, versioning, persistence, migration,
  auditing, engine translation (manifest).

### Engine owns

- Actual browser implementation, engine-specific behavior, engine capabilities.

### Runtime owns

- Process, lifecycle, health. The fingerprint system must not manage browser processes.

### Network Manager owns (unchanged)

- Proxy, routing, health. The fingerprint system must not implement proxy routing.

---

## Non-Goals

Stage 7 must not implement:

- Guaranteed anti-detection / CAPTCHA bypass / website-security bypass claims
- Per-request fingerprint randomization
- Network proxy infrastructure (Stage 8)
- Sessions / protocol sessions (Stage 9)
- Full automation API (Stage 10)
- MCP / AI agents (Stages 11/15)
- Playwright compatibility (Stage 12)
- Full fingerprint surface coverage in the forks (iterative, Stage 13+)
- Enterprise synchronization

---

## Exit Criteria

Stage 7 is complete when:

- Profile creation deterministically generates and persists a coherent environment.
- The environment survives restarts unchanged; regeneration is an explicit confirmed action.
- The selected engine correctly represents the environment: native dimensions on stock
  engines, manifest-verified dimensions on patched engines.
- The capability matrix honestly reports per-engine fingerprint support (no over-claiming).
- The environment manifest contract is defined, versioned, and consumed by both stock and
  patched engine adapters.
- Fingerprint-affecting changes are locked while a profile is running.
- The Camoufox-based Gecko runtime launches and consumes the manifest (or its protocol
  limitation is honestly reported).
- The Chromium patch pipeline builds and applies at least the first Keres-owned patches
  (manifest reader + `navigator.webdriver`).
- Fingerprint behavior has deterministic and cross-engine tests; runtime verification
  detects mismatches as diagnostics.
- No fingerprint logic leaks into the Runtime Manager.
- No universal detection-evasion claims are built into the product.

---

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| Engine forks are a long pole; cannot be fully completed in one stage | Scoped to *foundation* (pipeline, contract, first patches). Surface coverage continues through Stage 13. |
| Camoufox rides Juggler, not stock BiDi | Validation gate before committing; honest capability/protocol reporting if incompatible. |
| Chromium-from-source toolchain burden (disk/memory/build time/upstream rebase) | Stated explicitly in ADR-006; single-surface patches designed to re-apply cleanly; gauntlet-style regression gate. |
| Fork base licensing (e.g. BINARY-LICENSE variants) | Licensing review before adoption; prefer clear MIT/BSD patch-sets. |
| Capability over-claiming (silently not applying a dimension) | Capability matrix + notes are mandatory; runtime verification surfaces mismatches. |

---

## Stage 7 Principle

> **A Keres fingerprint is a coherent browser identity, not a bag of randomized values.**

Keres makes profiles internally consistent, persistent, and engine-aware — and it builds
the engine-level machinery (manifest contract + patched runtimes) needed to represent that
identity faithfully, without ever promising universal invisibility.
````