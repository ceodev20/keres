# ADR-007 — Engine Variant & Hardening Policy

- **Status:** Accepted (amended October 2026 — see Amendment A30 below)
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

---

## Amendment A30 (October 2026) — Clean browser, device classes, mobile OS pins

### Context

Three frictions surfaced after Stage 29:

1. Every Automation-preset Chromium launch shows Chrome's permanent
   _"Chrome is being controlled by automated test software"_ infobar
   (summoned by `--enable-automation`). Users read it as "this is a test
   browser", get confused, and lose trust in the profile — pure friction
   with zero automation value (CDP attaches through
   `--remote-debugging-port`, which is unrelated to the switch).
2. Camoufox follows the host OS theme, so on a dark machine the whole
   browser renders dark — surprising for fresh profiles and incoherent
   with the light-first Keres UI.
3. Users want Playwright-style device replication (phone/tablet/desktop)
   plus the OS choice, so a profile can stand in for a real device. The
   model already pins desktop OSes and draws desktop screens; it has no
   user-chosen device and no mobile OS.

### Decisions

**A30.1 — Automation disclosure is retired; Keres ships a clean browser.**
Stock Chromium couples `navigator.webdriver = true` to
`--enable-automation`, and that switch _is_ the testing infobar — the two
cannot be separated on a stock build (the only separator is a custom
Chromium patch, still future work per §5). Keres therefore never passes
`--enable-automation`: every stock Chromium launch presents
`navigator.webdriver = false`, the posture Camoufox always had. This
changes §2's Chromium bullet (which also wrongly claimed
`--disable-blink-features=AutomationControlled` was passed — it never
was; it summons the "unsupported command-line flag" warning bar and stays
banned) and the §4 matrix: `fingerprint.behavior` is `Unsupported` on
Chromium, like Camoufox, with the retired-disclosure reason. A stored
`true` (legacy Automation environments, explicit Custom overrides) is
reported, never translated. The generator stores `false` for every
preset; the manifest slot stays reserved for patched runtimes. The
Automation preset still means CDP/BiDi-driven with a native canvas — it
just no longer announces itself to websites.

**A30.2 — Camoufox defaults to light.** The variant's `user.js` gains the
native `browser.theme.content-theme = 1` / `browser.theme.toolbar-theme =
1` prefs (light chrome, light web content). This is not masking — chrome
theme is never web-exposed, and light content matches what stock RFP
standardizes to. Stock Gecko is untouched (private already standardizes
via RFP; other presets deliberately follow the user's OS theme).

**A30.3 — Device classes.** `device_class` becomes a user choice —
`desktop` (default), `laptop`, `tablet`, `mobile` — at creation
(`--device`, `Device` picker), changeable later on a stopped profile
(`keres env device`, `environment_set_device`). Each class draws from its
own real-device display rows (e.g. 390×844 @3 for mobile, 820×1180 @2 for
tablet). `tablet` pairs with any OS (Surface-style tablets are real);
`mobile` requires a mobile OS pin and vice versa — the generator, the
`set_appearance`/`set_device` mutations, and the validator all refuse
incoherent pairs with messages that name the required order, never silent
coercion. Regeneration preserves the device class (a fresh seed must not
re-roll a phone screen into a desktop draw).

**A30.4 — Mobile OS pins.** `target_os` gains `android` and `ios`, with
real handheld UA branches (Pixel 8 Chrome-Mobile, iPhone CriOS/FxiOS),
ARM/iPhone platform strings, Android/iOS client hints, and neutral fonts.
Tablets present real tablet strings (no `Mobile` token; iPads in desktop
mode). Stock-engine gaps are reported, not hidden: touch/`isMobile` have
no launch-time control, and a pinned mobile UA on stock Chromium keeps the
host's `navigator.platform` — the same accepted divergence desktop OS
pins already have (Stage 29). Camoufox refuses mobile pins at generation:
it is a desktop fork whose C++ masking cannot coherently present a
handheld (creation, `set_appearance`, and `set_device` all enforce this
with the profile's real engine).

### Consequences

- **Positive:** no testing UI text on any engine (the Gecko robot was
  already CSS-suppressed; the Chromium infobar is gone by construction,
  guarded by a launch-command regression test); Camoufox opens light;
  users replicate real devices with two visible choices instead of a flag
  soup — _choose, don't configure_ held.
- **Trade-off:** Keres no longer declares automation to websites on stock
  engines. This is a deliberate product stance (clean user-facing browser),
  recorded here — not a detection claim (AGENTS.md §4 still holds: no
  guarantees are made about third-party systems).
- **Compatibility:** no schema migration — `target_os`/`device_class` are
  value-vocabulary extensions on existing fields; legacy environments load
  unchanged (a stored `navigator_webdriver = true` simply reports
  `Unsupported` now).
- **Future work:** named-device catalog (iPhone 17, Pixel 9, …) on top of
  the class system; protocol-level touch/mobile emulation when an engine
  honestly supports it; Chromium patch-set adoption for true disclosure
  without the infobar.
