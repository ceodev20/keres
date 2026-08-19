# Camoufox Runtime — Integration Contract

- **Status:** Integrated (Stage 7A). `Engine::Camoufox` is a real, registered engine
  variant behind `src-tauri/src/engines/gecko/camoufox/` (provider, manager, launcher,
  masking config, acquisition, capabilities). Live validation gate still pending.
- **Related:** `decisions/ADR-006-engine-fork-strategy.md`,
  `decisions/ADR-007-engine-variant-and-hardening-policy.md`

This file captures the exact contract a Camoufox-based Gecko runtime must honor, updated
with the facts verified during Stage 7A integration.

---

## 1. Purpose

Camoufox is the adopted patched-Gecko base (MPL-2.0) for engine-level
fingerprint control. Stock Gecko remains the default; Camoufox is an explicit,
honest engine variant — never a silent protocol substitution.

## 2. Resolution order

```text
KERES_CAMOUFOX_PATH (explicit, if set and valid)
        ↓
managed Camoufox under <runtime_dir>/gecko/camoufox/ (versioned)
        ↓
explicit request cannot be resolved → ENGINE_VARIANT_UNAVAILABLE
```

There is **no silent fallback to stock Gecko**: an explicitly requested Camoufox runtime
that cannot be resolved is a hard error (ADR-007 §3). Stock Gecko remains the default only
for profiles that never choose the variant.

## 3. Acquisition

- Camoufox publishes self-contained platform `.zip` archives on GitHub releases, e.g.
  `camoufox-152.0.4-beta.28-win.x86_64.zip` (tokens: `win.x86_64`, `win.i686`,
  `lin.x86_64`, `lin.arm64`, `mac.x86_64`, `mac.arm64`).
- Each asset carries a `sha256:` digest in the release API; `engine_install` for
  `camoufox` downloads the latest release, verifies the digest, extracts, verifies the
  runtime, and writes `<runtime_dir>/gecko/camoufox/manifest.json`. Launch never downloads.
- Licensing obligations (MPL-2.0 file-level copyleft) are tracked per
  `ADR-006` §2.

## 4. The environment manifest is the config payload

A Camoufox runtime consumes the **same** engine-neutral contract as stock
adapters: `EnvironmentManifest` (see `engines/FINGERPRINT_ARCHITECTURE.md`).

- Keres delivers the manifest as a compact JSON document through the **`CAMOU_CONFIG`**
  environment variable (or the concatenated `CAMOU_CONFIG_1..N` chunks for payloads near
  Windows' per-variable size limit). The variable is `CAMOU_CONFIG`, **not**
  `MASKING_CONFIG`.
- Config keys are flat, namespace-prefixed, and versioned by Camoufox (documented at
  `https://camoufox.com/fingerprint/`). Keres translates only 1:1 mappings:
  `screen.{width,height,availWidth,availHeight,colorDepth}`, `navigator.language`,
  `navigator.languages`, `locale:{language,region,all}`, `timezone`, `navigator.platform`,
  `navigator.hardwareConcurrency`, `os`, `fonts`, `mediaDevices:{enabled,micros,webcams}`,
  `webGl:{renderer,vendor}`. Fields without a coherent equivalent are left to Camoufox's
  own synthesis rather than guessed (AGENTS.md §23).
- Zero command-line footprint: the masking document is env-delivered; no flags are derived
  from identity values.
- Only the base Gecko profile prefs are written — the stock environment prefs would fight
  the C++-level masking.

## 5. Capability honesty

A Camoufox variant extends the stock Gecko capability matrix. Engine-level
surfaces it can honor are upgraded from `Unsupported` to `Supported`/`Partial`
**only when the resolved build actually implements them** (implemented matrix in
`src-tauri/src/engines/gecko/camoufox/capabilities.rs`):

```text
fingerprint.browser_identity   supported   (masked navigator/UA at the C++ layer)
fingerprint.locale             supported   (locale:language / region / languages)
fingerprint.timezone           supported   (timezone via CAMOU_CONFIG)
fingerprint.display            supported   (screen.* via CAMOU_CONFIG)
fingerprint.canvas             supported   (built-in Resist Fingerprinting masking)
fingerprint.fonts              supported   (fonts via CAMOU_CONFIG)
fingerprint.graphics           supported   (webGl:renderer / vendor via CAMOU_CONFIG)
fingerprint.audio              supported   (AudioContext spoofing at the C++ layer)
fingerprint.media              supported   (mediaDevices count spoofing)
fingerprint.behavior           unsupported (navigator.webdriver is always false;
                                             honest disclosure is not representable)
```

If BiDi is unavailable on Camoufox (it rides Juggler), the runtime is
represented as an engine variant with honest capability reporting — not a silent
switch of the protocol contract established in Stage 5.

## 6. Validation gate (before commit)

```text
launch Camoufox with a generated manifest
verify stock BiDi endpoint contract still works     ← if unavailable, fail honest
evaluate navigator / screen / UA against the manifest
compare against stock Gecko baseline
```

**Status:** pending. A real Camoufox runtime is not present in this environment, so the
gate is implemented as the `KERES_TEST_CAMOUFOX=1` live test (skipped, never
fake-success, until a runtime is resolvable) plus a genuine BiDi status probe against the
launched variant. The variant is registered and testable now; production-readiness is
confirmed once the gate passes against a real build.

## 7. Live integration test

`KERES_TEST_CAMOUFOX=1` — launch, apply a generated manifest, evaluate that
navigator/screen/UA match the manifest, then clean up. Skipped when Camoufox is
not installed (never fake-success).

## 8. Coherence

Camoufox honors the same coherence rules as stock engines: a manifest is a
single coherent environment, never a pile of independent switches. Identity
values are never modified independently of the environment model.

## References

- `decisions/ADR-006-engine-fork-strategy.md`
- `decisions/ADR-007-engine-variant-and-hardening-policy.md`
- `engines/FINGERPRINT_ARCHITECTURE.md`
- `engines/GECKO.md`, `engines/ENGINE_COMPATIBILITY.md`
- `stages/stage7.md` Phase D, `stages/stage7a.md`
