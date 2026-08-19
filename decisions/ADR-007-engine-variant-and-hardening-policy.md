# ADR-007 — Engine Variant & Hardening Policy

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 7A — Engine-Level Fingerprint Hardening & Fork Integration
- **Related:** `decisions/ADR-006-engine-fork-strategy.md` (extended, not replaced)

---

## Context

Stage 7 delivered a coherent, deterministic browser identity per profile and left a
series of "dead surfaces" — modeled environment dimensions that were neither translated
at launch nor reported honestly (`media`, `behavior.navigator_webdriver`). It also
established the fork foundation (ADR-006): Camoufox as the patched-Gecko base and a
Chromium patch-set pipeline, with runtime integration deferred.

Stage 7A must close those dead surfaces, harden the stock engines as far as they can
honestly go, and turn the Camoufox foundation into a real, testable engine variant —
without inventing detection guarantees (AGENTS.md §4) and without silently swapping
engines or protocols.

## Decisions

### 1. Every modeled surface is either translated at launch or honestly reported

`media` and `behavior.navigator_webdriver` now exist in the manifest, the descriptor, the
validator, the per-engine adapters, and the audit. A surface a runtime cannot represent is
reported `unsupported` in the capability matrix and audit — never silently ignored.

### 2. Stock hardening is native and coherent (no JS shims)

- **Chromium:** `navigator.webdriver` is controlled by native flags — `--enable-automation`
  when the manifest discloses automation, otherwise `--disable-blink-features=AutomationControlled`.
  No JavaScript shims are injected.
- **Gecko:** the `private` preset applies the coherent Resist Fingerprinting set
  (`privacy.resistFingerprinting` + `privacy.fingerprintingProtection` with an empty
  `overrides` value = the default protection set, mirroring Mozilla's guidance against
  custom targets). `navigator.webdriver` is honestly NOT translated: stock Firefox's BiDi
  agent forces `true` while automation is active and no `user.js` pref can mask it, so the
  capability matrix and audit report the limitation instead of emitting a silent no-op.

### 3. Camoufox is a real `Engine::Camoufox` variant — explicit only

- New `Engine::Camoufox` enum variant (serializes `"camoufox"`), registered in the engine
  registry with its own provider, manager, and capability matrix.
- **Never auto-selected:** `Automatic` resolves only among Chromium → Gecko.
- The environment manifest is delivered as a `CAMOU_CONFIG` JSON document (chunked into
  `CAMOU_CONFIG_1..N` near Windows' per-variable limit); the profile gets only the base
  Gecko prefs so stock environment prefs cannot fight the C++-level masking.
- **An explicitly requested Camoufox runtime that cannot be resolved is a hard
  `ENGINE_VARIANT_UNAVAILABLE` error — never a silent stock-Gecko downgrade.** This
  refines ADR-006 §5's literal "→ stock Gecko" resolution tail: Keres' established rule is
  that an explicit engine choice is never silently switched, and a patched variant is
  exactly that kind of explicit choice. "Stock Gecko remains the default" still holds for
  users who never select Camoufox.
- Capability honesty per build: surfaces Camoufox controls through `CAMOU_CONFIG` or its
  C++ masking are `Supported`; `fingerprint.behavior` is `Unsupported` because Camoufox
  always presents `navigator.webdriver = false` and honest disclosure is not representable.
- The stock-BiDi contract validation gate (Juggler vs stock BiDi) stays mandatory before
  the variant is considered production-ready; until then the variant is a real, testable
  path behind `KERES_TEST_CAMOUFOX=1`, never a fake stub.

### 4. The hardening matrix is the acceptance mechanism

The measurable claim is bounded to **routine automated-browser signals**, each assessed per
engine × preset with exactly two allowed cell values:

```text
Controlled            — the signal is natively translated from the manifest (args/prefs/config)
HonestNoFalseSignal   — the signal is not translated, but the produced configuration never
                        creates an internal contradiction (the real value is coherent)
```

No cell may produce an internal contradiction (e.g. a Windows UA with a macOS platform).
Advanced fingerprinting (canvas/WebGL/fonts/audio beyond what stock or Camoufox natively
do) and website-specific detection systems are explicitly **not** claimed; those remain
iterative through Stage 13.

### 5. Chromium patched runtime stays a documented pipeline, not a binary

No Chromium binary builds are possible in this environment. The pipeline scaffold and the
first Keres-owned patch specs (manifest reader, `navigator.webdriver` source patch) remain
the deliverable; integration of a patched Chromium runtime is future work and is never
faked.

## Consequences

- **Positive:** every modeled surface is now honest (no dead fields); stock Chromium and
  Gecko close the routine-signal gaps they can natively close; Camoufox becomes a real
  testable variant that will upgrade the deeper surfaces once a runtime is installed and
  the BiDi gate passes.
- **Trade-off:** an explicit Camoufox choice requires the runtime to be present
  (installed or `KERES_CAMOUFOX_PATH`); the UI must surface `ENGINE_VARIANT_UNAVAILABLE`
  clearly so the user can install it or change engines.
- **Trade-off:** the ">90% of routine scenarios" goal is proxied by the hardening matrix,
  not by a guarantee. The matrix is the honest, defensible measurement.
- **Future work:** live Camoufox validation gate execution; Chromium patch-set adoption;
  full fingerprint surface (Stage 13); full environment UX (Stage 14).

## References

- `AGENTS.md` §4 (positioning), §23 (coherence), §33–34 (ADRs), §48 (no fake implementations).
- `stages/stage7a.md` (this stage), `stages/stage7.md` Phase D.
- `decisions/ADR-006-engine-fork-strategy.md` (extended by this record).
- `engines/FINGERPRINT_ARCHITECTURE.md`, `engines/ENGINE_COMPATIBILITY.md`,
  `engines/gecko/camoufox/README.md`, `docs/ERROR_HANDLING.md`.
