# ADR-006 — Engine Fork Strategy

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 7 — Fingerprint Architecture (Phase D)

---

## Context

Stage 7 delivers a coherent, deterministic browser identity per profile. The
stock Chromium and Gecko runtimes can honor parts of that identity honestly
(flags, locales, timezone, user-agent, window size), but engine-level control —
canvas noise, WebGL vendor/renderer, font enumeration, audio context, coherent
engine-wide identity — requires a patched browser runtime.

The capability matrix introduced in Stage 6 is deliberately honest: stock
engines report `unsupported` for engine-level fingerprint surfaces. Closing that
gap requires a strategy for maintaining custom Chromium and Gecko builds that is
documented, reproducible, versioned, testable, isolated from application code,
and trackable against upstream versions (AGENTS.md §24, §25).

Two paths exist:

1. Maintain in-house patches on upstream Chromium and Gecko.
2. Adopt/adapt existing open-source patched runtimes (Camoufox for Gecko;
   CloakBrowser / Fortress / Clearcote-style patch sets for Chromium).

Building and maintaining browser engines from source is expensive: depot_tools,
large disk and memory requirements, long builds, and an ongoing upstream-rebase
cadence. Keres should not pay that cost for surface coverage that mature open
source projects already provide — provided licensing and maintainability are
acceptable (AGENTS.md §26).

## Decisions

### 1. Prefer adopted open-source patched runtimes over in-house patches

Keres adopts existing, license-clean, actively maintained patched runtimes as
the engine-level fingerprint implementation:

- **Gecko:** Camoufox (MPL-2.0) as the patched-Gecko base.
- **Chromium:** a single-surface open-source C++ patch set (license-review
  CloakBrowser / Fortress / Clearcote; prefer the clearest MIT/BSD set).

Keres-own patches are added only where they cannot be upstreamed to an adopted
set and only through the documented patch pipeline (§3).

### 2. Licensing review is mandatory before integration

Every integrated fork component — patch sets, build scripts, vendored source —
undergoes a licensing review before it enters the runtime layer. MPL-2.0
(Camoufox) is compatible with Keres' local-first architecture but carries
file-level copyleft obligations; the review records those obligations and where
they apply. The Chromium set must be the clearest MIT/BSD-compatible option
available at adoption time.

### 3. Patches flow through a versioned, reproducible pipeline

Chromium-from-source work happens through a documented scaffold that stays
isolated from application code:

```text
vendor/ (or build/)
├── UPSTREAM_REVISION      # pinned upstream revision (never "latest")
├── patches/               # single-surface .patch files + series
├── build.sh               # depot_tools sync → apply patches → gn gen → ninja
├── rebase-monthly.sh      # bump + 3-way apply + regression gate
└── args.gn
```

Rules:

- `UPSTREAM_REVISION` is pinned; builds are reproducible from it.
- Each patch is single-surface (one concern per patch), documented, and
  attributable.
- Every engine update runs the documented chain:
  `upstream → patches → build → runtime tests → automation tests → profile tests → release`.
- Engine version assumptions are never hard-coded throughout the application; the
  declared identity version (e.g. `149.0.0.0`) is informational and audited
  against the resolved runtime.

### 4. First Keres-owned patches prove the pipeline only

The first Keres-owned Chromium patches are deliberately small and prove the
pipeline end-to-end: a MaskConfig-style manifest reader that consumes the
environment manifest JSON (zero command-line footprint) plus a
`navigator.webdriver` source patch. Full canvas/WebGL/audio/font surface coverage
is explicitly **not** a Stage 7 exit criterion; it is iterative work continuing
through Stage 13 (Compatibility Lab).

### 5. Patched runtimes are represented honestly

A patched runtime is an engine variant with its own capability matrix, never a silent
protocol substitution:

- Resolution order for Gecko: `KERES_CAMOUFOX_PATH` → managed Camoufox. **An explicit
  Camoufox request that cannot be resolved is a hard `ENGINE_VARIANT_UNAVAILABLE` error,
  never a silent downgrade to stock Gecko** (stock Gecko remains the default only for
  users who never select the variant). Refined by `decisions/ADR-007-engine-variant-and-hardening-policy.md`.
- Camoufox rides Juggler rather than stock BiDi; before it is committed, the
  stock BiDi endpoint contract (Stage 5) must be verified against it. If BiDi is
  unavailable, Camoufox is represented as an engine variant with honest
  capability reporting instead of a silent switch.
- The environment manifest is the single engine-neutral contract consumed by both
  stock and patched adapters (`EnvironmentManifest`); patched runtimes receive it
  as the config JSON payload.

## Consequences

- **Positive:** Keres avoids a large, error-prone in-house browser-patching
  effort for surface it can inherit from mature open source; licensing and
  provenance stay documented; the engine abstraction means the rest of Keres does
  not branch on patched vs stock.
- **Trade-off:** adoption depends on upstream projects staying active and
  license-compatible; MPL-2.0 file-level obligations must be tracked.
- **Trade-off:** Chromium-from-source builds are expensive (disk, memory, time)
  and carry a monthly rebase cadence; the cost is accepted only for the surface
  stock Chromium cannot provide.
- **Future work:** live Camoufox validation-gate execution (Juggler vs stock BiDi);
  Chromium patch-set adoption and pipeline execution; full fingerprint surface
  coverage (Stage 13). Camoufox runtime integration and capability extension now
  land in Stage 7A — see `decisions/ADR-007-engine-variant-and-hardening-policy.md`.

## References

- `AGENTS.md` §23–26 (environment consistency, engine modifications, upstream
  updates, dependency/licensing discipline), §33–34 (ADRs).
- `stages/stage7.md` Phase D; `stages/stage7a.md` (Stage 7A).
- `decisions/ADR-007-engine-variant-and-hardening-policy.md` (variant + hardening policy).
- `engines/FINGERPRINT_ARCHITECTURE.md` (manifest contract and capabilities).
- Related: `decisions/ADR-005-engine-architecture.md`,
  `decisions/ADR-003-chromium-runtime-acquisition.md`,
  `decisions/ADR-004-gecko-runtime-acquisition.md`.
