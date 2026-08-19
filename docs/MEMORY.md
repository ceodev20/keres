# Keres — Project Memory

> Working memory for AI coding agents, maintained like a session memory file.
> Read this before starting work; update it whenever the project state meaningfully changes.

---

## Project

**Keres Browser** — a local-first browser runtime platform: isolated browser profiles,
Chromium/Gecko runtimes, per-profile network configuration, automation, native MCP,
AI-agent control.

- Product vision: `docs/PRODUCT.md`
- Master roadmap: `stages/STAGES.md`

---

## Current State

| Field        | Value                                   |
| ------------ | --------------------------------------- |
| Stage        | **Stage 7A — Engine-Level Fingerprint Hardening & Fork Integration** (implemented) |
| Stage plan   | `stages/stage7a.md`                     |
| Next stage   | Stage 8 — Network Architecture          |
| Code present | Stage 1 foundation + runtime layer (`runtime/`) + profile system (`profile/`) + engine layer (`engines/core/` + `engines/protocol/` + `engines/chromium/` + `engines/gecko/` + `engines/common/` + `engines/gecko/camoufox/`) + fingerprint layer (`fingerprint/`: model/seed/generator/validator/repository/history/audit/manifest/manager/errors) |
| Verified     | `keres.exe` launches; **412 Rust tests + 38 TS tests**; fmt/clippy(-D warnings)/lint/typecheck/format/build all green (debug + release); engine contract tests pass; live Gecko integration test genuinely passes (`KERES_TEST_GECKO=1`); live Chromium test still passes (`KERES_TEST_CHROMIUM=1`); live Camoufox test gated (`KERES_TEST_CAMOUFOX=1`, skipped when no runtime — never fake-success) |

---

## Key Decisions Log

| Date      | Decision                                                     |
| --------- | ------------------------------------------------------------ |
| 2026-08   | Stack: Tauri 2 + React 19 + TypeScript + Vite + Tailwind v4 + Zustand + react-router v7. |
| 2026-08   | Config: JSON at `<app_data>/config/config.json` with `schemaVersion`, atomic writes, migration hook. |
| 2026-08   | Logging: `tauri-plugin-log` with rotating file + stdout + webview; redaction of sensitive keys applied to every message. |
| 2026-08   | Errors: structured `KeresError` (code/category/context/recoverability) serialized over IPC as `KeresErrorDto`; frontend maps unknowns to `IPC_UNEXPECTED`. |
| 2026-08   | Storage: foundation is directories only (no DB) — profile DB deferred to Stage 3. |
| 2026-08   | Security: minimal capabilities (`core:default`, `log:default`); no shell/fs exposure; validate all IPC inputs. |
| 2026-08   | Identifier: `com.keres.browser`. Windows bundles: MSI + NSIS. |
| 2026-08   | Runtime: engine-neutral `RuntimeProvider` trait; dev `DummyProvider` is `#[cfg(debug_assertions)]`-gated and never ships. |
| 2026-08   | Process mgmt: `std::process` + platform tree-kill (`taskkill /T /F` / `kill -pid`); no new crates; only tracked processes controllable. |
| 2026-08   | Runtime events: in-process `EventBus` + Tauri emit on `runtime://event`; engine-independent. |
| 2026-08   | Resource limits: internal typed `ResourceLimits` (no config schema change); count validation only until real engines. |
| 2026-08   | Profiles: per-profile JSON metadata at `profiles/<id>/metadata/profile.json`; atomic writes; no DB this stage. |
| 2026-08   | Profile IDs: generated `profile_<millis>_<counter>`, strict `[a-z0-9_]` charset (traversal-proof); names are labels only. |
| 2026-08   | Profile status derived from runtime registry, never persisted; `runtime_create` validates profile binding. |
| 2026-08   | Profile ops serialized per-profile via mutex map; delete refused while active unless forced. |
| 2026-08   | Profile events on `profile://event`; payloads carry IDs only (never cookies/tokens). |
| 2026-08   | Profile errors under `Profile` category: `PROFILE_NOT_FOUND/ACTIVE/LOCKED/DATA_MISSING/DATA_CORRUPTED/INVALID_PROFILE`. |
| 2026-08   | Engine: real `ChromiumProvider` behind `RuntimeProvider`; resolution order env override → managed → system. |
| 2026-08   | Acquisition: explicit `engine_install` downloads Chrome for Testing; the CfT JSON API no longer publishes SHA-256 digests, so integrity = zip CRC-32 during extraction + extracted binary must exist; spawn never downloads. |
| 2026-08   | System discovery: Windows version from registry (`reg.exe query <hive>\<product>\BLBeacon /v version`, hives `HKCU\Software`/`HKLM\Software`/`WOW6432Node`, product `Google\Chrome`/`Microsoft\Edge`) because a running Chrome can hang `--version` forever; `detect_version` remains the fallback (non-Windows/Chromium). |
| 2026-08   | Engine errors under `Engine` category (see `ERROR_HANDLING.md`); version probe has hard 3 s timeout (`VERSION_PROBE_TIMEOUT`). |
| 2026-08   | Managed layout `<runtime_dir>/chromium/{versions,scratch}`; profile runtimes use profile `browser_data_dir`; scratch cleaned on stop. |
| 2026-08   | Proxy-mode profiles refused at launch (`NETWORK_PROXY_NOT_SUPPORTED`) until Stage 8; no silent direct fallback. |
| 2026-08   | CDP status-only in Stage 4: `/json/version` readiness + short-lived WS `Browser.getVersion` (`runtime_cdp_status`). |
| 2026-08   | Async runtime ops (`runtime_start/restart`, `profile_launch`, `engine_install`) run via `tauri::async_runtime::spawn_blocking`. |
| 2026-08   | Gecko engine behind `RuntimeProvider`; resolution `KERES_GECKO_PATH` → managed → system Firefox; same per-launch source reporting as Chromium. |
| 2026-08   | Gecko managed acquisition = Windows-only **MSI administrative extraction** (`msiexec /a /qn /norestart TARGETDIR=...`, exit 0/3010 = success, 300 s timeout). **Mozilla publishes no Windows `.zip`** — supersedes the original zip plan; see `ADR-004`. |
| 2026-08   | Latest Firefox version from `product-details.mozilla.org/1.0/firefox_versions.json` (`LATEST_FIREFOX_VERSION`); MSI at `ftp.mozilla.org/pub/firefox/releases/<v>/win64/en-US/Firefox Setup <v>.msi` (space in filename). Admin extraction nests app under `core/`; executable found by bounded scan (≤4 depth) for `firefox.exe` + sibling `browser/omni.ja`, shallowest wins. |
| 2026-08   | Gecko launch flags (proven): `--profile <dir> -no-remote --remote-debugging-port <port> [-headless] <startup_url>`, `MOZ_CRASHREPORTER_DISABLE=1`. Profile-bound runtimes use profile `browser_data_dir` + allowlisted `user.js`; scratch cleaned on stop. |
| 2026-08   | BiDi status-only in Stage 5: Firefox exposes **only** a WS at `ws://127.0.0.1:<port>/session` (no HTTP `/json/version`); readiness = TCP connect (`runtime/health.rs` branches on `endpoint.protocol`); session **ends when the connection closes** (no `session.end`); commands sent one at a time awaiting each response (flooding drops responses). |
| 2026-08   | `engine_status`/`engine_install` take an `engine` param; new `runtime_bidi_status` command; `ENGINE_NOT_SUPPORTED` removed; BiDi error codes added; `EngineStatus`/`EngineInstallResult`/`RuntimeSource`/`ResolvedExecutable` moved to `engines/mod.rs`; shared helpers in `engines/common/` (archive/download/ports/process/version_probe/test_support). |
| 2026-08   | Managed Gecko layout `<runtime_dir>/gecko/{manifest.json, downloads/, versions/, scratch/}` mirroring Chromium. |
| 2026-08   | Frontend engine store now per-engine: `status: Partial<Record<Engine, EngineStatus>>`, `load(engine)`/`loadAll()`/`install(engine)`; Runtimes page shows one banner per engine + protocol-aware endpoint probe (`cdp`→`runtime_cdp_status`, `bidi`→`runtime_bidi_status`). |
| 2026-08   | Engine layer Stage 6: `engines/core/` (registry, selection, capabilities, compatibility, config, descriptor, diagnostics, events, mapping, contract, dependency, manager, browser) + `engines/protocol/` (CDP/BiDi adapters). `Engines` struct → `EngineRegistry` (ordered Chromium → Gecko, `register_into`); automatic selection prefers Chromium → Gecko among usable engines; **explicit engine choice is never silently switched** (`ENGINE_INCOMPATIBLE`/runtime error instead); compatibility enforced before launch (`ensure_launchable`); capability matrix additive + honest (`network_control` Unsupported for both engines until Stage 8 — Gecko corrected from over-claim). |
| 2026-08   | Protocol abstraction is status-only in Stage 6: `BrowserProtocol` + normalized `ProtocolStatus` (engine/protocol/version/userAgent/pages); `runtime_cdp_status`/`runtime_bidi_status` both return it via `adapter_for`; sessions/subscriptions → `ENGINE_FEATURE_UNSUPPORTED` until Stage 9; common browser abstractions (`core/browser.rs`) + `BrowserEventKind` are type-foundation only (`allow(dead_code)` until Stages 9–10). |
| 2026-08   | New commands `engine_discover` (batch `EngineDescriptor[]`) + `engine_diagnostics` (standardized, no profile/session data); `engine_status`/`EngineStatus` retained for single-engine view. New errors `ENGINE_INCOMPATIBLE`/`ENGINE_FEATURE_UNSUPPORTED`/`ENGINE_PROTOCOL_UNSUPPORTED`. Frontend engine store now loads via batch `discoverEngines()`; Runtimes banners show descriptor source/version/compatibility; endpoint probe renders unified `ProtocolStatus`. See `decisions/ADR-005-engine-architecture.md`. |
| 2026-08   | `engines/common/test_support.rs::EnvGuard` now holds a reentrant per-thread global env lock (static `Mutex` + `thread_local` held flag) — fixes the parallel env-override flake where a momentarily-unset env var let system discovery resolve the *real* installed Chrome/Firefox and broke hermetic force-failure tests. |
| 2026-08   | Fingerprint (Stage 7): environment generated deterministically at profile-create (seed → generator → validated model → persist `profiles/<id>/environment.json`), carried into the runtime as an engine-neutral `EnvironmentManifest` in `RuntimeConfig`; each engine provider translates it via its own module (`engines/chromium/environment.rs` args, `engines/gecko/environment.rs` prefs) — a documented deviation from the planning `fingerprint/adapters/` layout (AGENTS.md §8). |
| 2026-08   | Fingerprint model: `EnvironmentModel` (schema v1) with coherent browser/os/display/graphics/canvas/fonts/locale/timezone/hardware/media/behavior; `ENVIRONMENT_SCHEMA_VERSION=1`/`ENVIRONMENT_GENERATOR_VERSION=1`; `migrate()` accepts only v1 today; seed = 16-hex from nanos+pid+counter via FNV-1a + SplitMix64 (std-only, **no `rand` crate**); deterministic regeneration for same seed+generator. |
| 2026-08   | Fingerprint identity: generator mirrors host OS platform (never claims another physical OS); `browser.family` from profile engine (Automatic|Chromium→"chromium", Gecko→"gecko"); identity version targets `149.0.0.0`/`153.0.0` are informational and audited against the resolved runtime. Coherence: locale↔timezone region agreement via 20 `LOCALE_PACKS`; laptop ~20%; `available_height` heuristic; memory class from cores. |
| 2026-08   | Fingerprint lifecycle: generation is internal to profile-create (rollback deletes the file on failure); regeneration/update are explicit + user-confirmed and refused while a runtime is active (`ENVIRONMENT_LOCKED`); `manifest_for_launch` generates on demand only for pre-Stage-7 legacy profiles (`ENVIRONMENT_NOT_FOUND`), never silently mutates existing identity; history (max 50 entries) in-memory. |
| 2026-08   | Fingerprint IPC: `environment_get/regenerate/update/validate/audit` in `commands/environment.rs`; `EnvironmentDescriptor` is IPC-safe (**seed excluded**); `EnvironmentUpdateRequest`/`DisplayUpdate` `deny_unknown_fields`; validation codes `ENV_INVALID_*`/`ENV_WARN_*`; audit `AuditStatus` consistent/warning/unsupported/unknown with honest engine resolution. |
| 2026-08   | Fingerprint capability honesty (Stage 7): Chromium `browser_identity`/`locale` supported, `timezone`/`display` partial, `graphics`/`canvas`/`fonts`/`audio` unsupported; Gecko `browser_identity`/`locale` supported, `timezone`/`display`/`canvas`/`fonts` partial (canvas/fonts via `privacy.resistFingerprinting`, private preset only), `graphics`/`audio` unsupported. Patched runtimes upgrade these later (ADR-006). |
| 2026-08   | Fingerprint errors: `Fingerprint` category + `ENVIRONMENT_NOT_FOUND/GENERATION_FAILED/INVALID/DATA_CORRUPTED/UNSUPPORTED_VALUE/LOCKED`; writes are atomic (temp + rename); `ValidationReport`/`EnvironmentAudit`/`EnvironmentDescriptor` serialize for Tauri IPC (validators use `String` codes, not `&'static str`, to satisfy serde lifetimes). |
| 2026-08   | Fork strategy (ADR-006): adopt open-source patched runtimes over in-house patches — Camoufox (MPL-2.0) for Gecko, clearest MIT/BSD Chromium patch set (CloakBrowser/Fortress/Clearcote review); license review mandatory; patches through a versioned pipeline (`build/CHROMIUM_PATCH_PIPELINE.md`, pinned `UPSTREAM_REVISION`, single-surface patches, monthly rebase); first Keres-owned Chromium patches = MaskConfig-style manifest reader + `navigator.webdriver` source patch only (full surface is Stage 13); patched runtimes are honest engine variants, never silent protocol substitutions; Camoufox rides Juggler so the stock BiDi contract must be validated before commit. |
| 2026-08   | Fingerprint frontend (minimal, Stage 7): types/service (`services/environment.ts`)/store (`stores/environmentStore.ts`) mirroring the profile pattern; Profiles page renders an environment summary card (browser, system, screen, locale, timezone, canvas + audit status line) with a confirmed **Regenerate** action; `ENVIRONMENT_NOT_FOUND` renders a muted "launch will create one" note; full env UX is Stage 14. |
| 2026-08   | Stage 7A surfaces: `media` (audio/video device flags) and `behavior` (navigator_webdriver) added to `EnvironmentModel`→manifest/descriptor/validator/audit; new capability keys `CAP_FINGERPRINT_MEDIA` + `CAP_FINGERPRINT_BEHAVIOR`. |
| 2026-08   | Stage 7A stock hardening: Chromium webdriver is native — `--enable-automation` when `navigator_webdriver=true`, else `--disable-blink-features=AutomationControlled` (no JS shims). Gecko `private` preset applies the coherent set `privacy.resistFingerprinting` + `privacy.fingerprintingProtection` (+ `overrides` explicitly empty = default protection set, Mozilla guidance) — never in isolation; stock Gecko emits NO webdriver pref (BiDi forces `true`; reported honestly, never a silent no-op). |
| 2026-08   | Stage 7A Camoufox variant: new `Engine::Camoufox` (serde `"camoufox"`) + `ProfileEngine::Camoufox` (explicit only; Automatic stays Chromium→Gecko); registered in the engine registry (provider/manager/capabilities; discovery order Chromium → Gecko → Camoufox). Gecko-family identity (`family="gecko"`, `GECKO_IDENTITY_VERSION`); BiDi protocol (`adapter_for` → BidiAdapter; `CAMOUFOX_PROTOCOL="bidi"`). Compatibility floor 128; new error `ENGINE_VARIANT_UNAVAILABLE`. **Explicit Camoufox request that cannot be resolved = hard error, never silent stock downgrade** (ADR-007; refines ADR-006 §5 "→ stock Gecko" tail). |
| 2026-08   | Stage 7A Camoufox mechanics (verified from source, not assumed): masking document is delivered via **`CAMOU_CONFIG`** env var (chunked `CAMOU_CONFIG_1..N`, UTF-8-safe splits, 16k chunks near Windows per-variable limit) — NOT `MASKING_CONFIG`; config keys are flat colon-namespaced (`screen.*`, `navigator.language`, `locale:*`, `timezone`, `os`, `fonts`, `mediaDevices:{enabled,micros,webcams}`, `webGl:{renderer,vendor}`); provider writes only base Gecko prefs (stock env prefs would fight C++ masking); acquisition = GitHub release `.zip` with `sha256:` digest verification (via `sha2`), assets `camoufox-<ver>-<win|lin|mac>.<arch>.zip`, API `api.github.com/repos/daijro/camoufox/releases/latest`. |
| 2026-08   | Stage 7A capability honesty: Camoufox `fingerprint.canvas/fonts/graphics/audio/media/browser_identity/locale/timezone/display` all `Supported` (C++-layer masking via `CAMOU_CONFIG`), `fingerprint.behavior` `Unsupported` (`navigator.webdriver` always false → disclosure not representable), `extensions`/`network_control` `Unsupported`. Audit family check accepts Camoufox↔"gecko" as Consistent; behavior audit notes the always-false limitation. |
| 2026-08   | Stage 7A docs/ADR: `decisions/ADR-007-engine-variant-and-hardening-policy.md` (honest-variant resolution + detection-claims boundary + hardening matrix acceptance); ADR-006 extended; `stages/STAGES.md` lists Stage 7A; `stage7a.md` Implemented; `engines/gecko/camoufox/README.md` Foundation → **Integrated** (live BiDi validation gate still pending); hardening matrix in `ENGINE_COMPATIBILITY.md` §6A (Controlled / HonestNoFalseSignal cells); `ERROR_HANDLING.md`/`GECKO.md`/`CHROMIUM.md`/`FINGERPRINT_ARCHITECTURE.md`/`RUNTIME_API.md` updated; TS `Engine` union includes `"camoufox"`. |

---

## Architecture Anchors

- `docs/ARCHITECTURE.md` — layers: UI → Tauri IPC → Rust Runtime → Engine Layer → Automation.
- `architecture/SYSTEM_ARCHITECTURE.md` — component overview.
- `architecture/RUNTIME_ARCHITECTURE.md` — Stage 2 runtime layer (manager, providers, process, state, health, events).
- `architecture/STORAGE_ARCHITECTURE.md` — storage layout (`config/`, `profiles/`, `sessions/`, `logs/`, `cache/`).
- `architecture/ENGINE_ARCHITECTURE.md` — Stage 6 engine layer (registry, selection, capabilities, compatibility, protocol adapters).
- `architecture/PROFILE_ARCHITECTURE.md`, `NETWORK_ARCHITECTURE.md`, `AUTOMATION_ARCHITECTURE.md`, `MCP_ARCHITECTURE.md` — later-stage contracts.
- `src-tauri/src/engines/core/` — engine-neutral layer (registry, selection, capabilities, compatibility, config translation, diagnostics, events, mapping, contract, common browser types).
- `src-tauri/src/engines/protocol/` — `BrowserProtocol` trait + `CdpAdapter`/`BidiAdapter` returning normalized `ProtocolStatus`.
- `src-tauri/src/engines/{chromium,gecko}/` — concrete engine implementations behind `RuntimeProvider`; shared helpers in `engines/common/`.
- `src-tauri/src/fingerprint/` — Stage 7 browser-environment layer (model/seed/generator/validator/repository/history/audit/manifest/manager/errors); the single authoritative persisted `EnvironmentModel` and the engine-neutral `EnvironmentManifest` contract.

Rules of thumb that always apply:
- Rust owns runtime/process logic; React owns presentation. Never manage processes in React.
- Engines (Chromium/Gecko) stay behind the `RuntimeProvider` abstraction; no engine-specific code in shared layers.
- Profiles must remain isolated; no shared browser state.
- Secrets never appear in logs, errors, or commits.
- Local-first: no cloud dependency for core functionality.
- `stages/stage2.md` is authoritative for what Stage 2 covers.
- `stages/stage3.md` is authoritative for what Stage 3 covers.

---

## Working Journal

### Stage 7 — Fingerprint Architecture (2026-08)

- [x] `fingerprint/` created: `model` (EnvironmentModel + sub-structs, `ENVIRONMENT_SCHEMA_VERSION=1`, `migrate()`, `now_millis()` local, `sample_model()` test helper), `seed` (std-only FNV-1a + SplitMix64, `generate_seed()`), `generator` (20 LOCALE_PACKS, display/font tables, device-class roll, host-OS mirroring, `generate(environment_id, seed, preset, engine)`), `validator` (`Severity`/`ValidationIssue`/`ValidationReport`, `ENV_INVALID_*`/`ENV_WARN_*` codes), `repository` (atomic `environment.json` writes, `migrate()` on load, corrupt → `ENVIRONMENT_DATA_CORRUPTED`), `history` (in-memory, max 50), `audit` (`build_audit(profile_id, model, Option<Engine>)`), `manifest` (`EnvironmentManifest` + `EnvironmentDescriptor` — descriptor excludes the seed), `manager` (`EnvironmentManager`: generate/regenerate/update/get/manifest/manifest_for_launch/validate/audit/delete; `DisplayUpdate`/`EnvironmentUpdateRequest`; `ensure_unlocked`), `errors` (`Fingerprint` category + 6 codes).
- [x] Repository path fix: `save` is keyed by **profile id** (`save(profile_id, model)`), not `environment_id` — the initial version wrote under `<profiles>/<environment_id>/` while `load` read `<profiles>/<profile_id>/`, so round-trips failed. Caught by the persistence tests.
- [x] Runtime threading: `RuntimeConfig.environment: Option<EnvironmentManifest>`; `Runtime`/`create_runtime`/`start_runtime` carry it; `EngineConfig.environment` swapped from `ProfileEnvironment` to `Option<EnvironmentManifest>` (Eq derives dropped where f64/optional present); `runtime_create` fetches the profile's manifest via `ProfileManager::environment_manifest`.
- [x] Profile integration: `ProfileManager` owns `Arc<EnvironmentManager>`; `create()` generates + persists the environment (rollback = delete file on failure); `launch()` uses `manifest_for_launch` (on-demand generation for legacy profiles, logged); `delete()` clears in-memory history; environment lives inside the profile dir.
- [x] Engine adapters: `engines/chromium/environment.rs` (`apply_environment`: `--lang`, `--accept-lang`, `--user-agent` when set, `--window-size`, `TZ` env) wired into `build_launch_command`; `engines/gecko/environment.rs` (`environment_prefs`: `intl.locale.requested` double-serialized for valid JS, `general.useragent.override`, `privacy.resistFingerprinting` for `seededNoise`) appended via `write_profile_prefs(profile_dir, Option<&EnvironmentManifest>)`.
- [x] Capability matrix: `CAP_FINGERPRINT_*` constants + honest per-engine entries (see Key Decisions); matrix tests extended.
- [x] IPC + frontend: `commands/environment.rs` (get/regenerate/update/validate/audit) registered; TS types (`EnvironmentDescriptor`, `EnvironmentAudit`, `ValidationReport`, `EnvironmentUpdateRequest`, `CanvasPolicy`...), `services/environment.ts`, `stores/environmentStore.ts`, `EnvironmentCard` component; Profiles page renders the card + confirmed regenerate; `ErrorCategory.FINGERPRINT` added to TS.
- [x] Tauri IPC Serialize fixes: `ValidationReport`/`ValidationIssue`/`Severity` derive `Serialize`+`Deserialize`; `ValidationIssue.code` is `String` (not `&'static str`) to satisfy serde's `'de` bound.
- [x] Fork foundation: `decisions/ADR-006-engine-fork-strategy.md` (adopt Camoufox + MIT/BSD Chromium patch set over in-house patches; license review; versioned reproducible pipeline; honest variants); `engines/gecko/camoufox/README.md` (integration contract + validation gate + `KERES_TEST_CAMOUFOX=1`); `build/CHROMIUM_PATCH_PIPELINE.md` (scaffold + first patch specs: manifest reader + webdriver). No fake runtime stubs.
- [x] Docs updated: `stages/stage7.md` (Implemented), `engines/FINGERPRINT_ARCHITECTURE.md` (Implemented + adapters-in-engine-modules deviation), `architecture/STORAGE_ARCHITECTURE.md` (`environment.json`), `docs/ERROR_HANDLING.md` (Fingerprint category), `api/ENVIRONMENT_API.md` (new), `engines/CHROMIUM.md`/`GECKO.md`/`ENGINE_COMPATIBILITY.md` (Stage 7 status + matrix), `docs/MEMORY.md`.
- [x] Testing: 86 new Rust tests (371 total, fingerprint + adapters + caps) + 2 new TS tests (38 total, environment card). `sample_model()` is `pub(crate)` under `#[cfg(test)]` so engine-layer tests can build coherent manifests.
- [x] Verified: `cargo fmt`, `cargo clippy --all-targets -D warnings`, `cargo test` (371), `cargo check --release`; `npm lint/typecheck/format:check/test/build` all green.
- [ ] NOT done (future): Camoufox live BiDi validation gate execution (needs a real runtime); Chromium patch-set build execution; full fingerprint surface (Stage 13); full env UX wizard/editing (Stage 14).

### Stage 7A — Engine-Level Fingerprint Hardening & Fork Integration (2026-08)

- [x] Phase A surfaces: `MediaEnvironment { audio, video }` + `BehaviorCharacteristics { navigator_webdriver }` in `EnvironmentModel`; manifest/descriptor include `media` + `behavior`; validator checks present; `CAP_FINGERPRINT_MEDIA` + `CAP_FINGERPRINT_BEHAVIOR` capability keys; audit reports media (per engine) + behavior (per engine).
- [x] Phase A/B adapters: `chromium/environment.rs` webdriver flag decision (`--enable-automation` vs `--disable-blink-features=AutomationControlled`) + tests; `gecko/environment.rs` adds the coherent RFP + `privacy.fingerprintingProtection` (+ empty `overrides`) set for the `private`/seeded preset, no webdriver no-op pref + tests; chromium/gecko capability matrices + matrix tests updated.
- [x] Phase C1 Camoufox variant: `Engine::Camoufox` + `ProfileEngine::Camoufox` (+ Display + serde tests); `engines/gecko/camoufox/` = `mod` (never auto-selected), `manager` (resolution `KERES_CAMOUFOX_PATH` → managed `<runtime_dir>/gecko/camoufox/versions`; no system discovery; hard `ENGINE_VARIANT_UNAVAILABLE`), `launcher` (proven Gecko flags + `CAMOU_CONFIG`/`CAMOU_CONFIG_1..N` env delivery), `masking` (manifest → compact `CAMOU_CONFIG` JSON, 1:1 keys only), `capabilities` (honest matrix), `provider` (biDi readiness gate, base prefs only, scratch cleanup), `acquisition` (GitHub latest release, platform asset, `sha256:` digest verify via `sha2`, extract, verify runtime, manifest.json).
- [x] Wiring: registry registers Camoufox (provider/manager/capabilities; order Chromium → Gecko → Camoufox); `EngineManager` impl; `selection.rs` resolves explicit Camoufox (Automatic unchanged Chromium→Gecko); generator Gecko family/version; `compatibility.rs` `MINIMUM_CAMOUFOX_MAJOR=128`; `engines/errors.rs` `ENGINE_VARIANT_UNAVAILABLE` (Engine category); `protocol/mod.rs` `adapter_for` → BidiAdapter; `contract.rs` expected protocol; `dependency.rs` provenance record; `audit.rs` family + behavior Camoufox arms; `profile/manager.rs` StubSelector; Cargo.toml adds `sha2 = "0.10"`.
- [x] Camoufox env/config facts verified from upstream source/docs: `CAMOU_CONFIG` (chunked `_1..N`), flat colon-namespaced config keys, GitHub release assets `camoufox-<ver>-<win|lin|mac>.<arch>.zip` + `sha256:` digests, latest v152.0.4-beta.28 (2026-07). `navigator.webdriver` always false → `CAP_FINGERPRINT_BEHAVIOR` Unsupported with honest note.
- [x] Tests: 412 Rust tests (41 new: masking/launcher/manager/provider/acquisition/caps/dependency/registry/selection/generator/compatibility/errors/protocol/audit/chromium-webdriver/gecko-fpp/media-behavior). Live `KERES_TEST_CAMOUFOX=1` present (skipped w/o runtime — never fake-success).
- [x] Docs: `stages/STAGES.md` lists Stage 7A; `stages/stage7a.md` → Implemented (resolution decision + verified facts recorded); `decisions/ADR-007-engine-variant-and-hardening-policy.md` new + `ADR-006` extended (resolution tail corrected: no silent stock fallback); `engines/gecko/camoufox/README.md` → Integrated; hardening matrix in `ENGINE_COMPATIBILITY.md` §6A; `FINGERPRINT_ARCHITECTURE.md`/`GECKO.md`/`CHROMIUM.md`/`ERROR_HANDLING.md`/`RUNTIME_API.md` Stage 7A notes; TS `Engine` union += `"camoufox"`; `docs/MEMORY.md`.
- [x] Verified: `cargo fmt`, `cargo clippy --all-targets -D warnings`, `cargo test` (412), `cargo check --release`; npm lint/typecheck/format:check/test/build green. Live stock-engine tests unaffected.
- [ ] NOT done (future): Camoufox live BiDi validation gate execution (needs a real Camoufox runtime); Chromium patch-set build execution; full fingerprint surface (Stage 13); full env UX (Stage 14); frontend Camoufox engine banners/install UX (minimal-frontend scope kept Camoufox out of Runtimes/Profiles UI for now).

### Stage 6 — Engine Architecture (2026-08)

- [x] `engines/core/` created: `registry` (`EngineEntry`/`EngineRegistry`, order Chromium → Gecko, `register_into`/`descriptors`/`is_usable`), `selection` (`EngineSelector` + `RegistrySelector`; automatic prefers first usable engine; explicit choice never silently switched), `capabilities` (additive `EngineCapabilities` matrix, canonical ids), `compatibility` (Chromium ≥120 / Gecko ≥128, `CompatibilityReport`/`CompatibilityIssue`), `config` (`EngineConfig`/`EngineLaunchSpec`/`EngineConfigTranslator`), `descriptor`/`diagnostics` (`EngineDescriptor` + `engine_diagnostics`), `events` (`BrowserEventKind` + `EventTranslator`), `mapping`, `contract` (`assert_engine_contract`), `dependency`, `manager` (`EngineManager` impl for both providers), `browser` (common types).
- [x] `engines/mod.rs`: `Engines` struct removed → `pub use core::registry::EngineRegistry`; `engines/protocol/{mod,cdp,bidi}.rs` — `BrowserProtocol` trait, `ProtocolStatus`, `adapter_for`, `CdpAdapter` (probe_http + WS `Browser.getVersion`) and `BidiAdapter` (WS `browsingContext.getTree` + pages), plus CDP/BiDi event translators.
- [x] Commands: `engine_discover` (batch descriptors), `engine_diagnostics`; `runtime_cdp_status`/`runtime_bidi_status` both return unified `ProtocolStatus` via `adapter_for`; `engine_status`/`engine_install` kept. Errors `ENGINE_INCOMPATIBLE`/`ENGINE_FEATURE_UNSUPPORTED`/`ENGINE_PROTOCOL_UNSUPPORTED` added.
- [x] Profile integration: `profile::manager` takes `Arc<dyn EngineSelector>` (`RegistrySelector`), `resolve_engine` delegates, `launch` calls `ensure_launchable`; `runtime::manager::available_engine` removed; chromium/gecko managers `#[derive(Clone)]`.
- [x] Capability honesty: Gecko `RuntimeCapabilities.network_control` corrected to `false`; both engines report `network_control` Unsupported until Stage 8.
- [x] Flake fix: `EnvGuard` reentrant per-thread env lock (root cause: real Chrome/Firefox installed on machine; parallel env override race let system discovery resolve them and break hermetic force-failure tests).
- [x] Frontend: Stage 6 types (EngineDescriptor, EngineDiagnostics, CapabilityReport, CompatibilityReport, ProtocolStatus, Page); services `discoverEngines`/`getEngineDiagnostics`; `getRuntimeCdpStatus`/`getRuntimeBidiStatus` return `ProtocolStatus`; engineStore loads via batch `discoverEngines()`; Runtimes banners use descriptor source/version/compatibility; EndpointProbe renders unified ProtocolStatus (version + context count).
- [x] Testing: engine contract tests (2) + registry/selection/capability/compatibility/config/diagnostics/events/mapping tests; 285 Rust tests; Runtimes test fixtures moved to `ProtocolStatus` + descriptors.
- [x] Documents updated: `stages/stage6.md`, `decisions/ADR-005-engine-architecture.md`, `architecture/ENGINE_ARCHITECTURE.md`, `docs/MEMORY.md`.
- [x] Verified: `cargo fmt`, `cargo clippy --all-targets -D warnings`, `cargo test` (285), `cargo check --release`; `npm lint/typecheck/format:check/test/build` all green.

### Stage 5 — Gecko Engine (2026-08)

- [x] `engines/common/` extracted: `archive` (zip extraction + zip-slip guard), `download`, `ports`, `process` (`wait_for_exit`), `version_probe` (`run_version_probe`, `VERSION_PROBE_TIMEOUT=3s`), `test_support` (`EnvGuard`); Chromium refactored to use them.
- [x] `engines/gecko/`: provider, manager (resolution `KERES_GECKO_PATH` → managed → system Firefox), capabilities, version (`Mozilla Firefox 153.0.4`, 2+ part parser), launcher (proven flags), profile_adapter (allowlisted `user.js`), acquisition (MSI admin-extract), test_support, bidi/{status,client}.
- [x] Discovered Mozilla ships **no Windows `.zip`** for Firefox (only `.exe`/`.msi`); user approved switching managed acquisition to **MSI administrative extraction** (`msiexec /a /qn`, exit 0/3010 = success, 300 s timeout) — recorded in `decisions/ADR-004-gecko-runtime-acquisition.md`.
- [x] BiDi status client + `runtime_bidi_status`: WS-only at `/session`, `session.new` + `browsingContext.getTree`, session ends when connection closes (no `session.end`), sequential send/await per command (flooding drops responses).
- [x] `runtime/health.rs` readiness branches on `endpoint.protocol` (cdp → HTTP `/json/version`, bidi → TCP connect).
- [x] `engine_status`/`engine_install` take an `engine` param; `EngineStatus`/`EngineInstallResult`/`RuntimeSource`/`ResolvedExecutable` moved to `engines/mod.rs`; `ENGINE_NOT_SUPPORTED` removed; `ENGINE_BIDI_*` codes added; error messages neutralized ("the browser runtime").
- [x] Frontend: per-engine status store (`load`/`loadAll`/`install`), per-engine Runtimes banners, protocol-aware endpoint probe (`runtime_cdp_status`/`runtime_bidi_status`).
- [x] Testing: 49 new Rust tests (230 total) incl. `KERES_TEST_GECKO=1` live launch → BiDi session probe → cleanup; 2 new TS tests (36 total).
- [x] Documents updated: `stages/stage5.md`, `decisions/ADR-004-gecko-runtime-acquisition.md`, `docs/ERROR_HANDLING.md`, `engines/GECKO.md`, `protocols/BIDI.md`, `api/RUNTIME_API.md`, `engines/ENGINE_COMPATIBILITY.md`, `architecture/STORAGE_ARCHITECTURE.md`, `docs/MEMORY.md`. Note: `engines/CHROMIUM.md` was reformatted by prettier (format:check had flagged it).
- [x] Verified: `cargo fmt`, `cargo clippy -D warnings`, `cargo test` (230), `cargo check --release`; `npm lint/typecheck/format:check/test/build` all green; live Gecko test passes.

### Stage 4 — Chromium Engine (2026-08)

- [x] `engines/` layer: `mod.rs`, `errors.rs` (Engine category), `chromium/{mod,capabilities,manager,provider,version}.rs`.
- [x] Runtime resolution order: `KERES_CHROMIUM_PATH` → managed → system browser discovery (Chrome/Edge/Chromium/Brave).
- [x] Version detection with hard 3 s probe timeout (`VERSION_PROBE_TIMEOUT`) so a hung `--version` becomes `ENGINE_RUNTIME_INVALID` instead of blocking.
- [x] Managed acquisition (`acquisition.rs` + `engine_install`): CfT manifest, download, SHA-256 verify, zip-slip-guarded extraction, flatten, `scan_installed_versions`.
- [x] Launch config (`launcher.rs`): allowlisted args, ephemeral loopback CDP port, headless/proxy/startup-url wiring; profile-bound runtimes use profile `browser_data_dir`, profile-less use scratch.
- [x] Provider `spawn` with readiness polling (`/json/version`) + startup timeout/exit detection; `cleanup(runtime_id)` removes scratch only.
- [x] CDP status client (`cdp/client.rs` short-lived WS `Browser.getVersion`) + `runtime_cdp_status` command.
- [x] Shared-layer wiring: `RuntimeConfig`/`Runtime` fields (`profile_data_dir`, `proxy_url`), provider `cleanup` hook, `Runtime::update_health` signature, `runtime_create`/`profile_launch` async, health endpoint probe.
- [x] Proxy-mode profiles refused at launch (`NETWORK_PROXY_NOT_SUPPORTED`) until Stage 8.
- [x] Commands: `engine_status`, `engine_install`, `runtime_cdp_status`; async `runtime_start`/`runtime_restart`/`profile_launch` via `spawn_blocking`.
- [x] Frontend: `ErrorCategory.Engine`, engine service/store, Chromium status banner (with Install), per-runtime CDP probe on Runtimes page.
- [x] Testing: 38 new Rust tests (181 total) incl. `KERES_TEST_CHROMIUM=1` live launch/CDP/cleanup test; 3 new TS Runtimes tests (34 total).
- [x] Documents updated: `stages/stage4.md`, `decisions/ADR-003-chromium-runtime-acquisition.md`, `docs/ERROR_HANDLING.md`, `engines/CHROMIUM.md`, `api/RUNTIME_API.md`, `engines/ENGINE_COMPATIBILITY.md`, `architecture/STORAGE_ARCHITECTURE.md`, `docs/MEMORY.md`.
- [x] Verified: debug + release build clean, clippy `-D warnings`, fmt, lint, typecheck, format:check, tests; live Chromium integration test passes.
- [x] Post-implementation fixes (from `opencode_input.txt`): CfT manifest no longer has `sha256` (removed field + verify step; CRC-32 + binary-exists instead); system discovery now reads Windows registry for the version (a running Chrome hung `--version` and was skipped); `HttpVersionInfo` field names corrected to Chrome's actual `/json/version` schema (`Browser`, `Protocol-Version`, `User-Agent`, `webSocketDebuggerUrl` — they are NOT camelCase) — this was a latent bug the integration test had never exercised because the old version probe silently skipped; `get_version` now uses the `webSocketDebuggerUrl` from `/json/version` (bare `/devtools/browser` returns 404 on recent Chrome); `terminate()` kills the tree before the parent is reaped and `cleanup()` retries removal so child-process shutdown cannot race it. Test count 184 → 185 with `parses_real_chromium_version_response`.

### Stage 3 — Profile System (2026-08)

- [x] `stages/stage3.md` plan written (mirrors `stages/stage2.md` format; exit criteria included).
- [x] Profile layer under `src-tauri/src/profile/`: `model` (metadata/descriptor/enums/migrate), `errors`, `validation`, `repository` (documented layout + atomic writes + scan + delete), `events` (`profile://event`), `manager` (CRUD + per-profile locking + lifecycle).
- [x] `ProfileMetadata` per-profile JSON with schema version + migration hook; status/`runtime_id` derived from the runtime registry.
- [x] Profile IDs `profile_<millis>_<counter>` + strict charset; `next_profile_id()` in `runtime/id.rs`.
- [x] Shared `storage::atomic_write` extracted; `StoragePaths.profiles_dir` added; `config/manager.rs` refactored to use it.
- [x] `Profile` ErrorCategory + structured profile error codes; TS mirror updated.
- [x] Typed IPC commands `profile_create/get/list/update/delete/launch/stop`; wired in `lib.rs`/`AppState`; events re-emitted on `profile://event`.
- [x] `runtime_create` validates `profile_id` (unknown → `PROFILE_NOT_FOUND`); one profile ≤ one active runtime.
- [x] Frontend: profile types, `services/profile.ts`, `stores/profileStore.ts` (profile + runtime event reload), Profiles page (create/list/launch/stop/edit/delete-with-confirm), `/profiles` route + nav, Runtimes profile selector.
- [x] Testing: 63 new Rust profile/storage/id tests (142 total) + 9 new TS Profiles tests (31 total).
- [x] Documents updated: `stages/stage3.md`, `decisions/ADR-002-profile-system.md`, `api/PROFILE_API.md` (status note), `docs/MEMORY.md`, `docs/ERROR_HANDLING.md`.
- [x] Verified: debug + release build clean, clippy `-D warnings`, fmt, lint, typecheck, format:check, tests.

### Stage 2 — Core Runtime (2026-08)

- [x] Engine-neutral runtime layer under `src-tauri/src/runtime/`: `model`, `state`, `id`, `provider`, `process`, `dummy_provider`, `events`, `registry`, `manager`, `health`, `session`, `resources`, `errors`.
- [x] State machine `Created → Starting → Running → Stopping → Stopped` + `Failed`/`Crashed`; invalid transitions rejected.
- [x] `RuntimeProvider` trait + `ProviderRegistry`; `DummyProvider` (debug-only) spawns real OS processes (`ping`/`sleep`) for lifecycle/cleanup tests.
- [x] `ManagedProcess` with platform tree spawn config and tree termination (`taskkill /T /F` / `kill -pid`); Drop guard kills survivors.
- [x] `RuntimeManager` (create/start/stop/restart/get/list/health/capabilities/endpoint/shutdown_all) with per-profile guard and resource-limit validation.
- [x] `EventBus` + Tauri re-emit on `runtime://event`; `RunEvent::ExitRequested → shutdown_all()`.
- [x] Error categories `RUNTIME` + `PROCESS` and 13 runtime error codes; mirrored in TS types.
- [x] Typed IPC commands `runtime_create/start/stop/restart/get/list/health/capabilities/endpoint`.
- [x] Frontend: runtime types, `services/runtime.ts`, `stores/runtimeStore.ts`, Runtimes page + route + nav.
- [x] Testing: 79 Rust tests (real process lifecycle) + 22 TS tests.
- [x] Verified: debug + release build clean, clippy `-D warnings`, fmt, lint, typecheck, format:check, build.
- [x] Documents updated: `stages/stage2.md`, `api/RUNTIME_API.md` (status note), ADRs, memory.
- [x] Fixed doc typo: `architecture/lRUNTIME_ARCHITECTURE.md` → `architecture/RUNTIME_ARCHITECTURE.md`.

### Stage 1 — Foundation (2026-08)

- [x] Scaffold Tauri 2 + React + TS project (create-tauri-app) into repo root.
- [x] Rust foundation modules: `errors`, `config` (+ `manager`), `logging` (+ redaction), `platform`, `storage`, `state`.
- [x] IPC commands: `app_info`, `app_health`, `config_get`, `config_update`, `paths_list`.
- [x] Minimal capabilities: `core:default`, `log:default`.
- [x] Frontend shell: `AppShell`, `Dashboard`, `Settings`, state components, store, typed services, logger, redaction.
- [x] Testing: 28 Rust + 17 TS tests passing.
- [x] Tooling: ESLint flat config, Prettier, Vitest, Tailwind v4.
- [x] CI: `.github/workflows/ci.yml` (frontend + Rust matrix on 3 OSes).
- [x] Verified: `tauri build` produces EXE + MSI + NSIS; app launches and creates config/log.
- [x] Documents updated: `stages/stage1.md` (executable plan + status).

---

## Conventions & Guardrails

- Never log/commit: passwords, cookies, tokens, proxy credentials, API keys, session data.
- Never `unwrap()`/`expect()` in production paths without justification.
- Never introduce browser-engine assumptions into shared code.
- Never add cloud/telemetry without explicit product approval.
- Before architectural changes: consult `AGENTS.md` §33 and create/update an ADR.
- Commits must be focused and prefixed per AGENTS.md §47; never commit build artifacts.
- A task is done only when: code compiles, tests pass, lint/fmt/typecheck pass, docs updated, no secrets introduced.