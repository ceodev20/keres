# Stage 13 — Compatibility & Detection Lab

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 13 — Compatibility & Detection Lab)
**Companion docs:** `docs/TESTING.md`, `docs/COMPATIBILITY.md`,
`docs/engines/ENGINE_COMPATIBILITY.md`, `engines/gecko/camoufox/README.md` §6–7,
`decisions/ADR-013-compatibility-lab.md`, `docs/ERROR_HANDLING.md`,
`docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Lab foundation (`src-tauri/src/lab/`: model, errors, matrix, deterministic test-profile factory) | Done |
| B | Local fixture server + JS probe library (engine-neutral measurement collectors) | Done |
| C | Baseline store + regression analyzer + severity rules + release gate + reports | Done |
| D | Core suites: browser API compatibility, identity consistency, storage isolation, network behavior | Done |
| E | Camoufox first-class: identity verification vs manifest (CAMOU_CONFIG conformance), §6 gate completion, EXPECTED_DIFFERENCE catalog | Done |
| F | Interface regression aggregation (automation contract per engine; MCP/Playwright gate ingestion) | Done |
| G | Detection research harness (env-gated external probes, observation records) | Done |
| H | CI/docs: ADR-013, TESTING/COMPATIBILITY/ERROR_HANDLING updates, camoufox README, MEMORY | Done |

### Implementation record (2026-08)

- `src-tauri/src/lab/` created (test-only module, `#![cfg(test)]` — never
  ships): `model.rs` (`LabStatus`
  Pass/Fail/Warning/Unsupported/ExpectedDifference, `Severity` Info→Critical,
  `LabCheck`/`SuiteResult`/`LabRunMetadata`/`LabReport`, aggregation + release
  gate), `errors.rs` (`ErrorCategory::Lab` + `LAB_BASELINE_NOT_FOUND` /
  `LAB_BASELINE_CORRUPTED` / `LAB_ENGINE_UNAVAILABLE`), `matrix.rs` (engine ×
  seed expansion with env filter `KERES_TEST_LAB_ENGINES`), `factory.rs`
  (deterministic manifests from fixed seeds via the production generator),
  `probes.rs` (JS probe library returning JSON; dpr read from
  `window.devicePixelRatio` — Firefox has no `screen.devicePixelRatio`),
  `fixtures.rs` (embedded pages + loopback HTTP server on port 0 with graceful
  close for cookie/storage/network tests),
  `collect.rs` (probe → structured measurements over the session backend),
  `identity.rs` (declared-manifest ↔ observed conformance analyzer driven by
  the honest capability matrices; per-engine EXPECTED_DIFFERENCE catalog:
  stock-Gecko forced webdriver under BiDi, Camoufox UA re-branding accepted
  as family proof, CAMOU_CONFIG dpr gap documented),
  `baseline.rs` (versioned JSON baselines + value-level diffing),
  `suites.rs` (API compatibility, network reachability, release-blocking
  cross-profile cookie isolation), `report.rs` (machine JSON + human
  markdown), `research.rs` (env-gated digest-only observation records),
  `runner.rs` (matrix orchestration over real providers — engines resolve
  from the production managed-install location so Camoufox is reachable;
  BiDi sessions strictly serialized because stock Gecko allows exactly one
  active session), `live.rs` (env-gated gates).
- Live gate executed green on this machine (`KERES_TEST_LAB=1`,
  2026-08): **Chromium 151** 16 pass/0 fail · **Gecko 154** 15 pass/0 fail +
  1 ExpectedDifference (forced webdriver) · **Camoufox 152.0.4-beta.28**
  **21 pass/0 fail** with in-page masking conformance vs its manifest;
  cross-profile isolation passed on all three engines; automation contracts
  passed; **release gate PASSED**. Research harness exercised
  (`KERES_TEST_RESEARCH=1`) recording digest-only observations.
  The Camoufox leg formally closes the pending
  `engines/gecko/camoufox/README.md` §6 stock-BiDi validation gate.
- Validation gate at close: **756 Rust tests** hermetic green (70 in the lab)
  + clippy `-D warnings`; **97 TS** observed via direct project runs (71 web +
  25 gateway package + 2 live skips); fmt/lint/typecheck/format green. Live
  gates skip without runtimes and never fake success.

---

## Objective

Build the testing and measurement laboratory that makes Keres' browser behavior
**measurable, consistent, and regression-tested** before it ships:

```text
Test Runner ─▶ Matrix (engine × deterministic profile)
                   ├─ Chromium (CdpSession)
                   ├─ Gecko   (BidiSession)
                   └─ Camoufox(BidiSession)   ← first-class variant
             ▶ Collectors (JS probes via AutomationBackend.evaluate)
             ▶ Identity analyzer (manifest ↔ observed, capability-aware)
             ▶ Baseline compare ▶ Regression analyzer ▶ Reports ▶ Release gate
```

The central rule is fixed in the vision and `stages/STAGES.md`:

> «Stage 13 does not make Keres invisible. It makes Keres measurable.»

Keres measures consistency, compatibility, stability, predictability, and
regression. It does not promise universal invisibility or bypass of third-party
detection systems (AGENTS §4, vision §48).

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Plan format | Phased rewrite of this file (stage12 pattern); the former vision text lives in git history, principles stay in STAGES.md §13 |
| Camoufox role | **Full first-class engine**: a dimension of every matrix cell, an explicit CAMOU_CONFIG-conformance suite proving observed == declared identity, formal completion of the pending README §6 stock-BiDi validation gate, and a maintained EXPECTED_DIFFERENCE catalog vs stock Gecko |
| Detection research | Env-gated harness (`KERES_TEST_RESEARCH=1`) recording structured observations of public research pages; local fixtures remain the source of truth; never release-gating |
| Scoring | No black-box score. Concrete per-test measurements only («what changed, where, why») |
| Production separation | The lab spawns its own throwaway scratch runtimes with factory-generated environments; it never touches production profiles |

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 12A close:

- `engines/common/live_automation.rs::run_automation_contract` — shared
  automation contract already exercised by all three engines' live gates.
- Per-engine live gates exist and skip without runtimes:
  `KERES_TEST_CHROMIUM=1`, `KERES_TEST_GECKO=1`, `KERES_TEST_CAMOUFOX=1`.
  Providers spawn headless via `Provider::new(runtime_dir)` + `spawn(&RuntimeConfig)`
  + `cleanup(runtime_id)` — the lab reuses exactly this pattern.
- `fingerprint/` layer: `EnvironmentGenerator::generate(environment_id, seed,
  preset, engine)` is deterministic for `(seed, generator_version)`;
  `EnvironmentManifest` travels inside `RuntimeConfig.environment`; providers
  translate it (Chromium args, Gecko prefs, Camoufox `CAMOU_CONFIG`).
- Honest capability matrices: `chromium_capability_matrix()` /
  `gecko_capability_matrix()` / `camoufox_capability_matrix()`. Fingerprint
  levels encode exactly what each engine claims to represent — these levels
  drive which identity checks are hard assertions vs informational.
- Sessions: `session_for(engine, endpoint) -> Box<dyn AutomationSession>`
  exposes `evaluate(native_page_id, script) -> serde_json::Value` on CDP and
  BiDi alike — the single measurement channel.
- Known honest signals already documented: Gecko/Camoufox BiDi forces
  `navigator.webdriver=true` on stock Gecko (Camoufox always false); Chromium
  reports false on plain launches; `--enable-automation` flips it deliberately.
- Baselines have no prior infrastructure; `ureq` (socks-proxy feature) and
  `sha2` are existing dependencies usable by the research harness.
- Test counts at start: 683 Rust + 115 TS + 33 Python; CI runs hermetic suites
  only (frontend job + backend matrix), live gates are developer-run.

## Phase A — Lab Foundation (`src-tauri/src/lab/`)

- `mod.rs` — constants (`LAB_SCHEMA_VERSION = 1`, suite ids, env-flag names);
  `lab_enabled()` / `research_enabled()` helpers reading
  `KERES_TEST_LAB` / `KERES_TEST_RESEARCH`.
- `model.rs` — serde camelCase types:
  - `LabStatus`: `Pass | Fail | Warning | Unsupported | ExpectedDifference`.
    Five statuses so legitimate engine differences never count as bugs
    (vision §39).
  - `Severity`: `Info | Low | Medium | High | Critical`.
  - `LabCheck { test_id, category, status, severity, detail, expected, observed }`
    — one measurement assertion; `observed` carries the raw value for baselines.
  - `SuiteResult { suite_id, engine, engine_version, checks, started_at_ms, duration_ms }`.
  - `LabRunMetadata { keres_version, os, arch, suite_versions }`.
  - `LabReport { metadata, suites, regressions?, gate }` with aggregation
    helpers and `release_gate()` (any Fail@Critical ⇒ BLOCKED; any Fail/WARNING
    ⇒ REVIEW_REQUIRED; else PASSED).
- `errors.rs` — `ErrorCategory::Lab` (+ Display arm) with
  `LAB_BASELINE_NOT_FOUND`, `LAB_BASELINE_CORRUPTED`,
  `LAB_ENGINE_UNAVAILABLE`.
- `matrix.rs` — `MatrixCell { engine, profile_engine, seed }`; expansion over
  all three engines × fixed seeds; `KERES_TEST_LAB_ENGINES=chromium,gecko,...`
  filters (default: all).
- `factory.rs` — `test_manifest(engine, seed)` builds a deterministic
  `EnvironmentManifest` through the production generator with pinned
  environment id and timestamps; hermetic determinism tests (same seed ⇒ equal
  manifest bytes modulo timestamps).

## Phase B — Fixture Server + Probes

- `probes.rs` — JS sources as consts, each an IIFE returning a JSON string:
  navigator (userAgent/platform/languages/hardwareConcurrency/deviceMemory/
  maxTouchPoints/webdriver), screen (width/height/avail/colorDepth/dpr),
  Intl (locale + resolvedOptions().timeZone), WebGL (vendor/renderer/
  unmasked vendor+renderer via debug ext, context existence), canvas (2D +
  toDataURL hash of fixed drawing), fonts (width-probe availability of common
  families), media (enumerateDevices counts + canPlayType samples), WebRTC
  (RTCPeerConnection existence), storage (localStorage/sessionStorage round-trip),
  cookies (document.cookie read). Probes must be engine-neutral: same script on
  CDP and BiDi.
- `fixtures.rs` — embedded static pages served by a minimal loopback HTTP server
  (`std::net::TcpListener` on `127.0.0.1:0`, connection-per-request threads,
  `stop()`): `/lab/blank`, `/lab/cookies/set?name=&value=` (Set-Cookie header),
  `/lab/cookies/read` (JS renders document.cookie into the DOM). Real-socket
  unit tests use `ureq`. This gives cookies an HTTP origin so the isolation
  suite works headless.

## Phase C — Baselines, Runner, Reports

- `baseline.rs` — `BaselineRecord { schema_version, metadata, entries }`;
  save/load against a directory of JSON files named
  `<engine>-<suite>.json`; `diff(current, baseline) -> Vec<Regression>` with
  severity rules:
  - entry missing in baseline → Low;
  - status downgrade Pass→Fail: Critical when the check category is profile
    isolation or security, otherwise High;
  - config-derived observed value changed (identity surfaces) → Medium;
  - host-derived value changed (WebGL strings, fonts, codecs) → Info/Low.
  Corrupted baseline files surface `LAB_BASELINE_CORRUPTED`, never silent skips.
- `runner.rs` — orchestrates a matrix run: spawn provider headless with the
  factory manifest → `session_for` → navigate to fixture blank → collectors →
  identity analysis → optional baseline diff → terminate + cleanup. Also wraps
  the Stage 10 automation contract as an interface-suite entry per engine.
- `report.rs` — machine report = `serde_json` pretty print of `LabReport`;
  human report = markdown summary (per-suite counts, failures with expected/
  actual, gate decision). No composite score anywhere.

## Phase D — Core Suites

- `suites/api.rs` — universal web-platform presence (JSON/Promise/canvas2D/
  localStorage/Intl/RTCPeerConnection/permissions.query). Truly universal APIs
  failing ⇒ Fail; engine-specific surface ⇒ Unsupported/informational.
- `suites/identity.rs` (the heart) — declared-vs-observed conformance driven by
  the engine's own capability matrix level:
  - `Supported` ⇒ hard match (Fail on mismatch): locale languages (all three
    engines), timezone (Camoufox), display metrics (Camoufox), WebGL
    renderer/vendor when the manifest declares them (Camoufox), media device
    counts (Camoufox), navigator.platform/os coherence (Camoufox).
  - `Partial` ⇒ compare informationally: mismatch ⇒ Warning with expected/
    observed recorded (Chromium/Gecko display+timezone).
  - `Unsupported` ⇒ status Unsupported, values still recorded for baselines.
  - Behavior honesty: expected webdriver value comes from the manifest preset
    adjusted by the documented per-engine reality (stock Gecko under BiDi is
    always true ⇒ ExpectedDifference with the ADR-007 note; Chromium and
    Camoufox hard-assert false for standard presets).
  - Canvas/fonts: recorded for every engine; asserted only where an engine
    claims control AND the policy is representable (kept informational this
    stage — flake-prone GPU/font hosts must not fail the gate falsely).
- `suites/isolation.rs` — two scratch runtimes of the same engine, different
  data dirs: set cookie in A via fixture page, read in B ⇒ must be absent.
  Fail ⇒ Critical (release-blocking, vision §30/§56).
- `suites/network.rs` — in-browser fetch of the fixture server URL succeeds
  (traffic flows through whatever proxy path the runtime resolved); result
  recorded per engine (proxy-path verification itself remains
  `NetworkManager::test`'s job — the lab asserts browser-level reachability).

## Phase E — Camoufox First-Class

- Every matrix cell includes Camoufox; nothing is Chromium/Gecko-only.
- `identity.rs` implements the CAMOU_CONFIG conformance table 1:1 with
  `camoufox/masking.rs` keys: screen.*, navigator.language(s), locale:*,
  timezone, navigator.platform, navigator.hardwareConcurrency, mediaDevices
  counts, webGl.renderer/vendor — observed values must equal the manifest.
- Stock-Gecko differential: the same suite runs on both engines; differences
  land in the EXPECTED_DIFFERENCE catalog (e.g. stock Gecko cannot mask
  display/timezone under Standard ⇒ Unsupported there, Supported here) instead
  of being treated as bugs.
- The Camoufox leg of the live lab run IS the formal execution of
  `engines/gecko/camoufox/README.md` §6 (launch with generated manifest →
  verify stock-BiDi contract → evaluate navigator/screen/UA vs manifest →
  compare against stock Gecko baseline). Gate evidence recorded in the README.
- `fingerprint.behavior` limitation stays honestly asserted:
  `navigator.webdriver === false` even under automation presets (capability
  Unsupported with note), verified in-page.

## Phase F — Interface Regression Aggregation

- The runner records per-engine automation-contract results (Stage 10
  `run_automation_contract`) as suite entries so the lab report is one artifact
  covering engine + automation health.
- `LabReport::ingest(suite_result)` lets CI merge outcomes of the existing
  MCP (`mcp/http.rs`) and Playwright gateway live gates into a combined report
  without duplicating those stacks. No second permission/backend system.

## Phase G — Detection Research Harness

- `research.rs` — gated by `KERES_TEST_RESEARCH=1` with URLs from
  `KERES_TEST_RESEARCH_URLS` (comma-separated). Each probe records a
  `ResearchObservation { label, http_status, elapsed_ms, sha256_hex, byte_len,
  at_ms }` via `ureq` (15 s timeout). Response bodies are never persisted —
  only digests and metadata (privacy §49). Observations are appended to the
  machine report; they inform regression analysis and never gate releases.

## Phase H — CI + Docs

- Hermetic lab tests join the default `cargo test` run (no engines needed);
  live gates stay developer-run env flags, documented in TESTING.md.
- `decisions/ADR-013-compatibility-lab.md` — lab-not-runtime separation,
  five-status model, capability-driven assertion strength, baseline versioning,
  no-score rule, research-harness privacy boundary.
- Updates: `docs/TESTING.md`, `docs/COMPATIBILITY.md`,
  `docs/ERROR_HANDLING.md` (Lab category), `docs/engines/ENGINE_COMPATIBILITY.md`
  (measurement note), `engines/gecko/camoufox/README.md` §6/§7 (gate evidence),
  `stages/stage13.md` → Implemented record, `docs/MEMORY.md`.

---

## Camoufox in Stage 13 (explicit)

- **First-class matrix dimension**: every suite runs on Camoufox through the
  same BiDi adapter as stock Gecko (ADR-007: no separate protocol path, no
  silent substitution).
- **Declared-identity proof**: the masking conformance suite verifies in-page
  that what `CAMOU_CONFIG` declares is what the page actually observes — the
  strongest statement Keres can honestly make about the variant.
- **§6 closure**: the pending validation-gate evidence since Stage 7A is
  produced by `KERES_TEST_LAB=1` (or the narrower `KERES_TEST_CAMOUFOX=1`
  provider tests) against a real managed Camoufox install.
- **Honest limitations preserved**: behavior disclosure unsupported (webdriver
  always false), extensions unsupported, authenticated HTTP/HTTPS proxies
  refused — all surfaced as Unsupported/ExpectedDifference cells, never hidden.
- **No undetectability claims** anywhere in code, notes, or docs.

## Non-Goals

Stage 13 must not implement:

- Any production runtime feature change; the lab consumes Stages 4–12 contracts
  as-is.
- Production-profile mutation (factory profiles + scratch dirs only).
- Composite detection scores, "undetectable" language, or third-party-site
  dependence for correctness (external research is supplementary and gated).
- A CLI/UI surface for the lab (developer tooling via cargo test this stage;
  diagnostics UX belongs to Stage 14's choices-first design).
- New engine capabilities to make tests pass (capability matrices are inputs,
  not outputs).

## Exit Criteria

Stage 13 is complete when:

- One unified framework measures Chromium, Gecko, and Camoufox through the same
  session/automation contracts.
- Deterministic test profiles (fixed seeds) reproduce identical manifests.
- Browser APIs, navigator/screen/Intl/hardware values, WebGL, canvas, fonts,
  media, WebRTC, and cookies are measured per engine and recorded.
- Declared identity is checked against observed identity according to each
  engine's honest capability matrix (Supported⇒hard, Partial⇒warn,
  Unsupported⇒record-only).
- Profile isolation is tested cross-runtime and is release-blocking.
- Baselines can be saved, versioned, and diffed; regressions are classified
  with severities; reports exist in machine (JSON) and human (markdown) form.
- The Camoufox masking conformance suite passes against a real Camoufox
  runtime, closing the README §6 gate with recorded evidence.
- Automation, MCP, and Playwright regression outcomes are aggregated into the
  lab report story without duplicated stacks.
- The research harness exists behind env flags and stores observations only.
- Hermetic suites join CI; live gates skip without runtimes and never fake
  success; critical failures block the release gate.
- No undetectability claims and no black-box scores exist anywhere.

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| Host-dependent values (GPUs, fonts, codecs) churn baselines | Config-derived vs host-derived field split; host fields recorded but low-severity; tolerance thresholds for Partial surfaces |
| Headless rendering variance causes flaky hard asserts | Hard asserts restricted to Supported capability cells with deterministic semantics (locale/timezone/screen/media counts); canvas/fonts informational this stage |
| Camoufox beta drift changes masking keys | Conformance table mirrors `masking.rs` 1:1 and is unit-tested against it; upstream key changes surface as explicit diffs, not silent passes |
| Live suite duration | Engines run sequentially, headless, with bounded startup timeouts; matrix filter env var trims local iterations |
| Research harness touches third-party sites | Env-gated, opt-in, digest-only persistence, never in CI defaults, never release-gating |
| Lab accretes production logic | Module boundary enforced: `lab/` depends on engines/fingerprint/session types, nothing depends on `lab/` except tests and docs |
