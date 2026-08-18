# Chromium Patch Pipeline — Foundation Contract

- **Status:** Foundation (Phase D, Stage 7). Pipeline execution is future-stage.
- **Related:** `decisions/ADR-006-engine-fork-strategy.md`

This file captures the exact contract for maintaining a patched Chromium runtime.
It defines the scaffold that future stages will populate with real patches and
builds. No build artifacts or fake runtime code live here.

---

## 1. Purpose

Adopt/adapt an open-source single-surface C++ patch set (license-review
CloakBrowser / Fortress / Clearcote; prefer the clearest MIT/BSD set) to deliver
engine-level fingerprint control on Chromium, plus a small set of Keres-owned
patches that prove the pipeline.

## 2. Scaffold layout

```text
vendor/ (or build/)
├── UPSTREAM_REVISION      # pinned upstream revision (never "latest")
├── patches/               # single-surface .patch files + series
├── build.sh               # depot_tools sync → apply patches → gn gen → ninja
├── rebase-monthly.sh      # bump + 3-way apply + regression gate
└── args.gn
```

Rules:

- `UPSTREAM_REVISION` is pinned; the build is reproducible from it.
- Each patch is single-surface: one concern per patch, documented, attributable.
- Patches are applied in series order; the series file is the patch manifest.
- `build.sh` fails loudly on any step (sync, apply, gn gen, ninja) — a partial
  build is never treated as a success.

## 3. First Keres-owned patches (pipeline proof)

The first Keres-owned patches prove the pipeline end-to-end with minimal surface:

1. **Manifest reader** — a MaskConfig-style reader that consumes the
   `EnvironmentManifest` JSON payload (see `engines/FINGERPRINT_ARCHITECTURE.md`)
   with zero command-line footprint. Unknown fields/versions reject the launch
   with a structured error; they are never silently ignored.
2. **`navigator.webdriver`** source patch — coherent disclosure for automation
   presets.

Full canvas/WebGL/audio/font surface coverage is **not** a Stage 7 exit
criterion; it is iterative work that continues through Stage 13 (Compatibility
Lab).

## 4. Version discipline

- `UPSTREAM_REVISION` drives the build; the declared identity version
  (e.g. `149.0.0.0`) is informational and is audited against the resolved
  runtime (see `fingerprint/audit.rs`).
- Engine version assumptions are never hard-coded throughout the application.
- Every engine update runs the documented chain:
  `upstream → patches → build → runtime tests → automation tests → profile tests → release`.

## 5. Rebase cadence

`rebase-monthly.sh` performs: bump `UPSTREAM_REVISION`, 3-way apply of the
patch series, run the regression gate. Any patch that does not apply cleanly or
fails the gate blocks the bump — never "resolve by dropping the patch" without
explicit review.

## 6. Honesty

A patched Chromium runtime is an engine variant with its own capability matrix.
Surfaces it cannot represent are reported `Unsupported`, never silently claimed.
The manifest contract stays engine-neutral; the patched runtime simply honors
more of it.

## References

- `decisions/ADR-006-engine-fork-strategy.md`
- `engines/FINGERPRINT_ARCHITECTURE.md`
- `engines/CHROMIUM.md`, `engines/ENGINE_COMPATIBILITY.md`
- `stages/stage7.md` Phase D
