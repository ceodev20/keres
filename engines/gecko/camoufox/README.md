# Camoufox Runtime — Integration Contract

- **Status:** Foundation (Phase D, Stage 7). Integration work is future-stage.
- **Related:** `decisions/ADR-006-engine-fork-strategy.md`

This file captures the exact contract a Camoufox-based Gecko runtime must honor.
No runtime stubs live here; this is the contract the Stage 7 implementation
already expects and future stages will implement against.

---

## 1. Purpose

Camoufox is the adopted patched-Gecko base (MPL-2.0) for engine-level
fingerprint control. Stock Gecko remains the default; Camoufox is an explicit,
honest engine variant — never a silent protocol substitution.

## 2. Resolution order

```text
KERES_CAMOUFOX_PATH (explicit, if set and valid)
        ↓
managed Camoufox under <runtime_dir>/gecko/ (versioned)
        ↓
stock Gecko (fallback)
```

## 3. Acquisition

- Camoufox releases (MPL-2.0), pinned by version.
- Stored under the versioned `<runtime_dir>/gecko/` layout alongside stock Gecko.
- The exact release + checksum is recorded before use; never "latest".
- Licensing obligations (MPL-2.0 file-level copyleft) are tracked per
  `ADR-006` §2.

## 4. The environment manifest is the config payload

A Camoufox runtime consumes the **same** engine-neutral contract as stock
adapters: `EnvironmentManifest` (see `engines/FINGERPRINT_ARCHITECTURE.md`).

- Keres passes the manifest as Camoufox config JSON (the `MaskConfig`-style
  payload delivered via environment).
- Zero command-line footprint: no flags derived from identity values.
- `manifest.to_json()` is the single serialization point; a patched runtime that
  cannot parse a manifest version rejects the launch with a structured error
  rather than silently ignoring fields.

## 5. Capability honesty

A Camoufox variant extends the stock Gecko capability matrix. Engine-level
surfaces it can honor are upgraded from `Unsupported` to `Supported`/`Partial`
**only when the resolved build actually implements them**:

```text
fingerprint.browser_identity   supported
fingerprint.locale             supported
fingerprint.timezone           supported
fingerprint.display            partial
fingerprint.canvas             supported (seeded noise)
fingerprint.fonts              partial
fingerprint.graphics           supported (if WebGL surface implemented)
fingerprint.audio              supported (if audio surface implemented)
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
- `engines/FINGERPRINT_ARCHITECTURE.md`
- `engines/GECKO.md`, `engines/ENGINE_COMPATIBILITY.md`
- `stages/stage7.md` Phase D
