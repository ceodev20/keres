# Camoufox Runtime — Integration Contract

- **Status:** Integrated (Stage 7A); live validation gate executed (Stage 13
  lab, 2026-08 — see §6). `Engine::Camoufox` is a real, registered engine
  variant behind `src-tauri/src/engines/gecko/camoufox/` (provider, manager,
  launcher, masking config, acquisition, capabilities).
- **Related:** `decisions/ADR-006-engine-fork-strategy.md`,
  `decisions/ADR-007-engine-variant-and-hardening-policy.md`,
  `stages/stage13.md`, `decisions/ADR-013-compatibility-lab.md`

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
  `camoufox` downloads the latest release, verifies the digest, extracts, verifies
  the runtime, and writes `<runtime_dir>/gecko/camoufox/manifest.json`. Launch never downloads.
- **Fail-closed (Stage 16):** a release asset without a well-formed 64-hex
  `sha256:` digest refuses to install _before download_ — an unverified
  artifact is never extractable (`ENGINE_RUNTIME_VERIFY_FAILED`). The verified
  digest and source host are recorded in the manifest via the shared integrity
  ledger (`verifiedAgainst: "release-digest"`; see ADR-016 D1/D2).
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

**Status:** executed (2026-08, Stage 13 Compatibility Lab). The
`KERES_TEST_LAB=1` live matrix launched managed Camoufox 152.0.4-beta.28
headless through the production provider, established a stock WebDriver BiDi
session (`session_for` → `BidiSession`, shared with stock Gecko), and verified
the masking contract in-page:

- `navigator.webdriver === false` over an active BiDi session
- screen/locale/timezone/platform/hardware/media/WebGL values match the
  declared `EnvironmentManifest` delivered via `CAMOU_CONFIG`
- UA presents as `… rv:152.0) Gecko/20100101 Camoufox/152.0.4-beta.28`
  (the variant re-brands its UA; the family check accepts either marker)
- cross-profile cookie isolation holds against a second fresh runtime

Result: **21 pass / 0 fail** on the Camoufox cell; release gate PASSED across
all three engines. Known documented gaps surfaced as ExpectedDifference:
CAMOU_CONFIG exposes no devicePixelRatio key (declared ratio not deliverable)
and behavior disclosure remains unrepresentable (`navigator.webdriver` always
false). Reports: `%TEMP%\keres-lab-report.{json,md}` from each run.

## 7. Live integration test

`KERES_TEST_CAMOUFOX=1` — launch, apply a generated manifest, evaluate that
navigator/screen/UA match the manifest, then clean up. Skipped when Camoufox
is not installed (never fake-success). The Stage 13 lab runs a superset of
this contract on every `KERES_TEST_LAB=1` execution (API + identity +
isolation + automation suites per engine); the narrower provider gates remain
for quick single-engine checks.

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
