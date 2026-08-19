````markdown
# Stage 7A — Engine-Level Fingerprint Hardening & Fork Integration

**Status:** Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/stage7.md` (Fingerprint Architecture, Implemented)
**Companion docs:** `engines/FINGERPRINT_ARCHITECTURE.md`, `decisions/ADR-006-engine-fork-strategy.md`,
`decisions/ADR-007-engine-variant-and-hardening-policy.md`,
`engines/gecko/camoufox/README.md`, `build/CHROMIUM_PATCH_PIPELINE.md`,
`api/ENVIRONMENT_API.md`, `docs/MEMORY.md`

---

## Objective

Two goals, in order:

1. **Close the dead-surface gaps** left by Stage 7 so every modeled dimension of the
   environment is either *translated* at launch or *honestly reported* — never silently inert.
2. **Turn the fork foundation into a real, testable engine path** (Camoufox as an engine
   variant, Chromium patch-set pipeline pinned) and **harden the stock engines as far as
   honestly possible**, so Keres defeats the *routine/basic* automated-browser signals
   (navigator.webdriver, headless indicators, UA/locale/timezone/window contradictions).

> **User goal (2026-08):** handle anti-detection "as much as possible in this stage" so
> users feel comfortable using Keres. Target: prevent detection on **>90% of routine
> browsing scenarios** — NOT full anti-detection, and no "undetectable" claim (AGENTS.md §4).

> **Why this stage exists:** `STAGES.md` has no dedicated fork stage. Stage 7 scoped fork
> work to *foundation* only (pipeline, contract, ADR-006). Stage 7A is the fork stage.

---

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Stage identity | Sub-stage of 7, named **Stage 7A** — do **not** renumber Stages 8–20 |
| Engine variant modeling | New `Engine::Camoufox` variant (additive, `serde` `"camoufox"`); **not** a variant-string field |
| ADR | New `decisions/ADR-007-engine-variant-and-hardening-policy.md` (records honest-variant resolution + detection-claims boundary); `ADR-006` is extended, not replaced |
| Chromium fork depth | Docs + build scaffold + first-patch specs only (no binary builds possible in this environment) — recorded explicitly, never faked |
| Hardening claim | "Isolated, consistent, hardened browser profiles" — targets routine automated-browser signals; advanced fingerprinting (canvas/WebGL/fonts/audio on Chromium stock) stays iterative through Stage 13 |
| Frontend | Minimal — extend the existing environment audit/card; no new UI structure (full UX is Stage 14) |

---

## Verified Current State (grounding for the implementer)

All of the following were confirmed in the repo at Stage 7 close; re-verify before editing.

- `EnvironmentModel` includes `media: MediaEnvironment { audio, video }` and
  `behavior: BehaviorCharacteristics { navigator_webdriver }`
  (`src-tauri/src/fingerprint/model.rs:136-150`).
- `media` is **excluded** from `EnvironmentManifest` and `EnvironmentDescriptor`
  (`src-tauri/src/fingerprint/manifest.rs:25-41`, `85-100`) and from `validator.rs`.
- `navigator_webdriver` is generated (`generator.rs:346-402`) but **never translated**:
  `chromium/environment.rs` and `gecko/environment.rs` do not touch it.
- Generator sets `browser.user_agent = None` for all presets (`generator.rs:361`) — stock
  engines present their real UA (honest, but not identity-matched).
- Capability matrix already has `CAP_FINGERPRINT_AUDIO` (`engines/core/capabilities.rs:45`)
  but no `media` or `behavior`/`webdriver` key.
- Chromium adapter applies `--lang`, `--accept-lang`, `--user-agent` (when declared),
  `--window-size`, `TZ` env (`src-tauri/src/engines/chromium/environment.rs:17-50`).
- Gecko adapter produces `user.js` prefs: `intl.locale.requested`,
  `general.useragent.override` (when declared), `privacy.resistFingerprinting`
  (only when `canvas == SeededNoise`) (`src-tauri/src/engines/gecko/environment.rs:15-46`).
- Gecko provider threads `config.environment` into
  `profile_adapter::write_profile_prefs` (`gecko/provider.rs:73`);
  chromium launcher threads it into `environment::apply_environment`
  (`chromium/launcher.rs:62-63`). These are the fork-variant seams.
- `Engine` enum is `{ Chromium, Gecko }` (`src-tauri/src/runtime/model.rs:10`).
- Camoufox contract already written: `engines/gecko/camoufox/README.md`
  (resolution order, manifest-as-config-JSON via `manifest.to_json()`, honest capability
  matrix, `KERES_TEST_CAMOUFOX=1` gate).
- Validation gate baseline: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, `cargo check --release`; npm `lint/typecheck/format:check/test/build`.
  371 Rust tests + 38 TS tests.

---

## Phase A — Close Dead-Surface Gaps

### A1. Media surface

- Add `media: MediaEnvironment` to `EnvironmentManifest` and `EnvironmentDescriptor`
  (`manifest.rs`) and to the `From<&EnvironmentModel>` projection.
- Validator (`validator.rs`): add coherence checks — `audio`/`video` flags must be
  consistent with `preset` expectations (e.g. `automation` does not imply disabled
  media; `private` may disable video). At minimum, validate the flags are structurally
  present and add warning-level checks; do not invent invalid combinations.
- Capability key `CAP_FINGERPRINT_MEDIA` in `engines/core/capabilities.rs`:
  Chromium(stock) `Unsupported`, Gecko(stock) `Unsupported` (RFP does not disable
  `navigator.mediaDevices`), Camoufox `Supported`.
- Audit (`audit.rs`): include the media surface status per engine.

### A2. Behavior / webdriver surface

- New capability key `CAP_FINGERPRINT_BEHAVIOR` (`fingerprint.behavior`):
  - Chromium(stock): **Supported** — `navigator.webdriver` is controlled by the
    `--enable-automation` flag. When `navigator_webdriver == false`, **omit**
    `--enable-automation` and pass `--disable-blink-features=AutomationControlled`;
    when `true` (automation preset), pass `--enable-automation`. This is native
    engine-level control — **no JS shims**.
  - Gecko(stock): **Unsupported / Partial** with honest note — BiDi requires
    marionette/remote, which sets `navigator.webdriver = true`; stock Firefox cannot
    mask it while automation is active.
  - Camoufox: **Supported** (patched; per `engines/gecko/camoufox/README.md` §5).
- Translate `behavior.navigator_webdriver` in `chromium/environment.rs` (allowlisted
  flag decision) and in `gecko/environment.rs` (record honest limitation; do not emit a
  pref that stock Firefox will ignore). Never emit a pref/flag that silently fails.
- Update `chromium/capabilities.rs` and `gecko/capabilities.rs` matrices + tests.

---

## Phase B — Maximum Stock-Engine Hardening

Everything here must be genuinely translatable on stock engines today and covered by the
hardening matrix (Phase D). No stock-engine canvas/WebGL/fonts/audio spoofing is attempted
(impossible without a fork); those stay `Unsupported` and honest.

### B1. Chromium (stock)

- Webdriver control (from A2): `--enable-automation` presence decided by
  `behavior.navigator_webdriver`; add `--disable-blink-features=AutomationControlled`
  when masking.
- Coherent UA generation: decide and document whether `browser.user_agent` should be
  `None` (stock presents real UA — honest and coherent) **or** a generated
  family+OS+version-matched UA. Prefer the simplest honest choice: keep `None` on stock
  unless the manifest explicitly declares one. The hardening matrix must not list a
  "contradiction" where none exists (real UA IS the identity when not spoofing).
- Keep existing: `--lang`, `--accept-lang`, `--window-size`, `TZ` (POSIX-only note stays).
- Add `--window-position` **only if** it improves display coherence; otherwise skip
  (avoid configuration explosion, AGENTS.md §40).

### B2. Gecko (stock)

- Keep `intl.locale.requested`, `general.useragent.override` (when declared), RFP for
  `private` preset.
- **Add the newer coherent set** for the `private` preset:
  `privacy.fingerprintingProtection` + `privacy.fingerprintingProtection.overrides`
  (applied as a coherent set with RFP, never in isolation — mirrors `stage7.md` Phase C
  rule). Gecko capability notes updated to reference it.
- Webdriver: honest limitation recorded (A2); no masking pref emitted on stock.

### B3. Generator refinements

- Verify generated `browser.version` is coherent with the **resolved engine version**
  (already audited in Stage 7; keep). Do not regress determinism.
- If `user_agent` remains `None` on stock, add an audit/validation note so the identity
  "declared UA" and "presented UA" divergence is visible, not silent.

---

## Phase C — Fork Stage (real, testable, no fake stubs)

### C1. Camoufox as a Gecko engine variant

New under `src-tauri/src/engines/gecko/camoufox/` (contract already in
`engines/gecko/camoufox/README.md`):

- `resolve.rs` — resolution: `KERES_CAMOUFOX_PATH` (if set & valid) → managed
  `<runtime_dir>/gecko/camoufox/`. **No silent stock-Gecko fallback:** an explicit Camoufox
  request that cannot be resolved is a hard `ENGINE_VARIANT_UNAVAILABLE` error (ADR-007 §3;
  refines the earlier plan wording "→ stock Gecko fallback"). Validate binary existence +
  pinned version/checksum. Return a structured result; never silently swap protocols.
- `config.rs` — `EnvironmentManifest` → Camoufox config JSON (MaskConfig-style payload via
  `manifest.to_json()`). Fully unit-tested round-trip; a manifest version the runtime
  cannot parse must produce a structured error, not a silent ignore.
- `launcher.rs` — provider launch: binary = resolved Camoufox path, env-delivered config
  JSON, plus the same allowlisted `user.js` prefs from stock Gecko (locale/UA coherence).
- `camoufox_capabilities()` — honest matrix upgrade relative to stock Gecko:
  `canvas` `Supported` (seeded noise), `graphics` `Supported` (if WebGL surface
  implemented), `fonts` `Partial`, `audio` `Supported` (if audio surface implemented),
  `behavior` `Supported`, `timezone`/`display` `Supported`/`Partial` per actual build.
  Any surface the build does **not** implement stays `Unsupported` (capability honesty,
  AGENTS.md §23/§48).
- Engine variant: add `Engine::Camoufox` to `runtime/model.rs` (serializes `"camoufox"`),
  extend `Display`, and route provider selection. **Gecko provider is the host** — do not
  create a parallel runtime manager.
- Protocol honesty: Camoufox rides Juggler; keep the stock-BiDi contract validation gate
  from `engines/gecko/camoufox/README.md` §6. If BiDi is unavailable, represent it as an
  engine variant with honest capability/protocol reporting — never a silent substitution.
- Live integration test: `KERES_TEST_CAMOUFOX=1` — launch, apply a generated manifest,
  evaluate navigator/screen/UA, cleanup. Skipped (never fake-success) when not installed.
- New error `ENGINE_VARIANT_UNAVAILABLE` in `docs/ERROR_HANDLING.md` + Rust error module
  if resolution fails for an explicitly requested variant.

### C2. Chromium patch-set pipeline (docs + scaffold only)

No Chromium binary builds are possible in this environment. Deliverables are real
artifacts, not runtime stubs:

- Pin the upstream revision and choose the patch-set base in `build/CHROMIUM_PATCH_PIPELINE.md`
  (license-review: prefer the clearest MIT/BSD single-surface set; record the decision).
- Write the **first Keres-owned patch specs** (each a single-surface `.patch` design):
  1. MaskConfig-style manifest reader (consumes `EnvironmentManifest` JSON, zero
     command-line footprint).
  2. `navigator.webdriver` source patch (engine-level, mirroring the Camoufox behavior
     surface).
- Keep `build/` scaffold current: `UPSTREAM_REVISION`, `patches/` + `series`,
  `build.sh`, `rebase-monthly.sh`, `args.gn`. Version discipline and the
  upstream→patches→build→runtime→automation→profile→release chain (AGENTS.md §25) are
  already recorded in `ADR-006`.
- Full canvas/WebGL/audio/font coverage on Chromium remains **iterative through Stage 13** —
  not a 7A exit criterion.

---

## Phase D — Detection-Simulation Test Harness & Acceptance

### D1. Hardening matrix (the measurable ">90%")

Define once in the stage (and encode as a table in `engines/ENGINE_COMPATIBILITY.md` and
`engines/FINGERPRINT_ARCHITECTURE.md`): the set of **routine automated-browser signals**
and, for each engine × preset cell, a coverage level from exactly two allowed values:

```text
Controlled            — the signal is natively translated from the manifest (args/prefs)
HonestNoFalseSignal   — the signal is not translated, but the produced config never
                        creates an internal contradiction (real value is coherent)
```

Signals (proposed set; refine while implementing):

```text
navigator.webdriver
headless indicators
navigator.userAgent family
navigator.language
Accept-Language
window.innerWidth/Height vs display
devicePixelRatio / colorDepth
timezone (Intl)
hardwareConcurrency
deviceMemory class
platform / OS
fonts (no fabricated list on stock)
canvas / webgl / audio (fork-only; honest Unsupported on stock)
```

**Exit criterion:** for every signal × engine × preset, the cell is `Controlled` or
`HonestNoFalseSignal`; **no cell produces an internal contradiction** (e.g. never a
Windows UA with a macOS platform). This is the honest, defensible proxy for "defeats
routine/basic automated-browser detection on >90% of scenarios."

### D2. Config-level simulation tests (no browser needed)

Unit tests over `(preset, engine, engine_variant)` producing the translated launch config
(args/prefs/manifest JSON) and asserting coherence:

- language ↔ `--lang`/`intl.locale.requested`
- UA family ↔ engine
- webdriver ↔ `--enable-automation` presence / Gecko honesty
- window ↔ display; accept-lang ↔ preferences
- Camoufox: manifest JSON ↔ model (round-trip, version-reject)

These are pure Rust tests in the existing fingerprint/engine test modules. They are the
anti-regression guarantee for the hardening matrix.

### D3. Live engine tests (extended)

- Extend `KERES_TEST_CHROMIUM=1` / `KERES_TEST_GECKO=1`: after launch, evaluate
  `navigator.language`, `navigator.webdriver`, `navigator.userAgent`, `screen` and assert
  coherence with the manifest.
- `KERES_TEST_CAMOUFOX=1` (gated; skipped when not installed — never fake-success).

---

## Phase E — IPC, Frontend, Docs

### E1. Minimal frontend

- Extend `environment_audit` (`src-tauri/src/commands/environment.rs`) to report the new
  surfaces (media, behavior/webdriver) with per-engine status.
- `src/components/EnvironmentCard.tsx` shows the added status lines (no new UI structure).
- TS types mirrored in `src/types/index.ts` + `src/services/environment.ts` only if the
  descriptor shape changes (media added to descriptor → TS `EnvironmentDescriptor`).

### E2. Docs

- `stages/stage7a.md` (this file → Implemented when done).
- `STAGES.md`: add "Stage 7A — Engine-Level Fingerprint Hardening & Fork Integration"
  under Stage 7 in the roadmap + development order. Do **not** renumber Stages 8–20.
- New `decisions/ADR-007-engine-variant-and-hardening-policy.md`:
  - Engine variants are resolved honestly at launch, never a silent protocol substitution.
  - The detection-claims boundary (routine signals vs advanced fingerprinting vs
    website-specific systems; AGENTS.md §4).
  - Camoufox is the Gecko variant; Chromium patched runtime is future via the pipeline.
  - Hardening matrix is the acceptance mechanism; no "undetectable" claims.
- Extend `decisions/ADR-006-engine-fork-strategy.md` (point to 7A/ADR-007).
- `engines/gecko/camoufox/README.md`: status Foundation → **Integrated** (7A).
- `engines/FINGERPRINT_ARCHITECTURE.md`: Stage 7A status note (media/behavior surfaces
  wired; hardening matrix; fork variant).
- `engines/CHROMIUM.md`, `engines/GECKO.md`, `engines/ENGINE_COMPATIBILITY.md`:
  capability matrix + hardening matrix tables.
- `docs/ERROR_HANDLING.md`: `ENGINE_VARIANT_UNAVAILABLE` (and any new codes).
- `docs/MEMORY.md`: Current State → Stage 7A; Key Decisions + Working Journal.

### E3. Validation gate

```text
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
cargo check --release
npm lint / typecheck / format:check / test / build
```

Baseline grows from 371 Rust + 38 TS tests.

---

## Non-Goals

Stage 7A must not implement:

- Guaranteed anti-detection / CAPTCHA bypass / website-security bypass claims
- Network proxy infrastructure (Stage 8)
- Sessions / protocol sessions (Stage 9)
- Full automation API (Stage 10)
- MCP / AI agents (Stages 11/15)
- Playwright compatibility (Stage 12)
- The full Compatibility & Detection Lab (Stage 13) — 7A provides the harness, not the lab
- Stock-engine canvas/WebGL/fonts/audio spoofing (impossible without a fork)
- Chromium patched-runtime binary builds (environment cannot build Chromium)
- Full desktop environment UX (Stage 14)
- Any "undetectable browser" positioning

---

## Exit Criteria

Stage 7A is complete when:

- Every modeled environment surface is either translated at launch or honestly reported —
  `media` and `behavior.navigator_webdriver` are in the manifest, descriptor, validator,
  and adapter surfaces (no dead fields).
- The hardening matrix exists and passes: every signal × engine × preset cell is
  `Controlled` or `HonestNoFalseSignal`, with no cell producing an internal contradiction.
- Config-level simulation tests cover every preset × engine combo and pass.
- `navigator.webdriver` is natively controlled on stock Chromium (flag-based) and honestly
  reported on stock Gecko.
- Gecko `private` preset uses the coherent RFP + fingerprintingProtection set.
- Camoufox is a real `Engine::Camoufox` variant: resolution, manifest→config JSON
  translation (unit-tested), provider launch, honest capability matrix, `KERES_TEST_CAMOUFOX=1`
  gated live test. Stock Gecko remains the default fallback.
- ADR-007 records the variant + hardening-claims policy; ADR-006 is extended.
- Chromium pipeline scaffold + first Keres-owned patch specs are pinned and documented
  (no faked runtime).
- `STAGES.md` lists Stage 7A; all companion docs updated.
- No fingerprint logic leaks into the Runtime Manager; no universal detection-evasion
  claims are built into the product (AGENTS.md §4, §47, §48).
- Full validation gate is green.

---

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| ">90%" could be read as a detection guarantee | Hardening matrix + honest claim boundary in ADR-007; only routine signals are claimed; advanced fingerprinting is Stage 13. |
| Camoufox rides Juggler, not stock BiDi | Keep the `engines/gecko/camoufox/README.md` §6 validation gate; honest capability/protocol reporting if incompatible. |
| Gecko `fingerprintingProtection` pref drift across versions | Apply as a coherent set, version-gated; capability notes say when it applies; regression tests. |
| Webdriver masking conflicts with automation needs | `--enable-automation` decision derives from `behavior.navigator_webdriver` (automation preset keeps honest disclosure). |
| Chromium fork cannot be built in this environment | 7A delivers scaffold + patch specs only; binary integration stays future, recorded explicitly, never faked. |
| Scope creep toward Stages 8–13 | Non-goals list enforced; 7A builds the harness, not the lab. |

---

## Stage 7A Principle

> **Every modeled surface is either applied natively or reported honestly — and the
> routine automated-browser signals are closed at the engine level, not the JS level.**

Keres hardens what stock engines can natively do, integrates the fork that closes the
deeper surfaces, and measures its own honesty with the hardening matrix — without ever
promising invisibility.

---

## Implementation Notes (final, deviating from plan where verified)

- **Resolution (C1):** no silent stock-Gecko fallback for an explicit Camoufox request —
  `ENGINE_VARIANT_UNAVAILABLE` instead (ADR-007 §3). Stock Gecko remains default for
  non-explicit use. The plan's literal "→ stock Gecko fallback" wording was superseded.
- **Config delivery:** the masking document is delivered via **`CAMOU_CONFIG`** (chunked
  `CAMOU_CONFIG_1..N`), verified from Camoufox's source — not `MASKING_CONFIG` as some
  plan text suggested. Config keys are flat colon-namespaced (`screen.width`,
  `locale:language`, `mediaDevices:micros`, `webGl:renderer`, ...).
- **Acquisition (C1):** Camoufox publishes platform `.zip` archives on GitHub releases with
  `sha256:` digests; managed install verifies the digest (SHA-256 via `sha2` crate) before
  extraction — stronger than Chromium's CRC-32 fallback.
- **Behavior surface (A2):** stock Chromium uses native flags
  (`--enable-automation` vs `--disable-blink-features=AutomationControlled`); stock Gecko
  emits no pref (BiDi forces `webdriver=true`; reported honestly); Camoufox is `Unsupported`
  for disclosure because `navigator.webdriver` is always `false` there.
- **Media surface (A1):** `mediaDevices:{enabled,micros,webcams}` on Camoufox; stock
  engines remain `Unsupported` (RFP does not disable `navigator.mediaDevices`).
- **Gecko hardening (B2):** `private` preset applies the coherent set
  `privacy.resistFingerprinting` + `privacy.fingerprintingProtection` with `overrides`
  explicitly empty (default protection set, Mozilla guidance; avoids version token drift).
- **Fingerprint surface on stock:** canvas/fonts remain `partial` (private RFP) and
  graphics/audio remain `unsupported` — unchanged, honest.
- **Test count:** 412 Rust tests (41 new since the 371 baseline), all green with
  fmt/clippy `-D warnings`. Live `KERES_TEST_CAMOUFOX=1` test present but skipped (no
  runtime in this environment — never fake-success).
````