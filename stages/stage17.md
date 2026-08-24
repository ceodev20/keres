# Stage 17 — Updates & Distribution

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 17 — Updates & Distribution)
**Companion docs:** `docs/RELEASE.md`, `docs/architecture/UPDATE_ARCHITECTURE.md`,
`docs/engines/ENGINE_UPDATES.md`, `docs/SECURITY.md` §11a, `docs/PRIVACY.md` §5a,
`decisions/ADR-017-updates-and-distribution.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Groundwork: ci.yml trigger fix (main→master + v\* tags), ADR-017, RELEASE.md runbook, signing keys generated + pubkey committed | Done |
| B | Release pipeline: `release.yml` (tag push → Windows MSI+NSIS + checksums + signed updater artifacts + `latest.json`) | Done — **executed: Release v0.1.0 live with all assets** |
| C | Application updater: self-owned `updates/` module (feed/verify/install/manager), config schema v4, IPC commands, Settings Updates card | Done |
| D | Update proof: hermetic manager tests + real loopback HTTP end-to-end (signed feed + artifact, tamper refusal, size caps) | Done |
| E | Engine updates: `engine_update_check` + `engine_rollback` (non-destructive quarantine), Diagnostics affordances | Done |
| F | SDK publishing: `@keres/playwright` compiled dist + public publish config, `keres-playwright` built + twine-validated, publish workflows | Done — **both packages PUBLISHED** (npm + PyPI) |
| G | Gates & docs closure | Done |

### Implementation record (2026-08)

- **Phase A:** `.github/workflows/ci.yml` triggered on `main` while the repo's
  branch is `master` — CI never ran on push. Fixed to `master` + added `v*`
  tags + `workflow_dispatch`. `decisions/ADR-017-updates-and-distribution.md`
  records D1–D6. `docs/RELEASE.md` is the release runbook (version sync
  checklist, signing-key custody, cut-a-release flow, feed notes, code-signing
  status, SDK publishing paths, secrets inventory). Update signing keypair
  generated with `tauri signer generate`; private key + password live outside
  the repo (`%USERPROFILE%\.keres\release\`) and are the documented GitHub
  secrets; `src-tauri/updater.pubkey` is committed as the trust anchor.
- **Phase B:** `release.yml` builds MSI + NSIS with `--features
  custom-protocol` (the documented dev-mode trap), signs updater artifacts via
  the Actions secrets, writes `SHA256SUMS.txt` and a Tauri-format `latest.json`
  (artifact URL defaults to the GitHub download origin, overridable with the
  `RELEASE_BASE_URL` repo variable), and uploads everything to the GitHub
  Release. **Executed successfully (2026-08-24):** tag `v0.1.0` produced
  Release https://github.com/tunagy/keres/releases/tag/v0.1.0 —
  `Keres_0.1.0_x64_en-US.msi`, `Keres_0.1.0_x64-setup.exe`, both `.sig`
  minisign signatures, `SHA256SUMS.txt`, and `latest.json`. Two first-run
  fixes were needed and are recorded: (1) `createUpdaterArtifacts: true`
  requires a `plugins.updater` config block (pubkey + endpoints) even though
  Keres's own updater never reads it — added as bundler metadata; (2) Tauri v2
  signs the **raw** installers (`*.msi` + `*.msi.sig`) rather than zip-wrapped
  artifacts, so `latest.json` points at the signed MSI directly. The published
  MSI's SHA-256 was downloaded back and verified byte-for-byte against
  `SHA256SUMS.txt`.
- **Phase C:** `src-tauri/src/updates/` — `model` (Tauri-updater static-feed
  wire format, numeric-aware version compare, URL policy), `feed` (ureq
  fetcher with hard size caps), `verify` (minisign-verify against the
  committed pubkey; hand-rolled base64 decoder per repo convention), `install`
  (msiexec/NSIS launcher + deterministic staging), `manager` (check →
  download → **verify before trust** → SHA-256 evidence → stage → launch).
  **Recorded deviation from the plan-phase recommendation:** implemented as a
  thin self-owned module speaking the exact Tauri-updater format instead of
  `tauri-plugin-updater` (ADR-017 D3) — same crypto (minisign-verify is what
  the plugin uses), no reqwest/hyper tree, fully hermetic-testable; swap later
  is contained. Config schema **v3→v4**: `UpdateSettings.feedUrl` (default
  empty = updates disabled, no host contacted). IPC: `update_status` /
  `update_check_now` / `update_install`; Settings **Updates card** with
  honest "disabled" state, feed URL save (validated), check-now, download &
  install. Startup auto-check is opt-in/log-only.
- **Phase D:** hermetic manager tests (not-configured, up-to-date, available,
  tamper refused before staging, verified artifact stages + launches the
  installer seam) and `loopback_test.rs`: a real in-process HTTP server
  serving a signed feed + the fixture artifact signed with the **release key**,
  driven through the production `UreqFetcher` — full check → download → verify
  → stage → install-launch path on loopback; plus mid-flight tamper refusal
  and a real-HTTP oversize-feed refusal.
- **Phase E:** `engines/common/updates.rs` — `engine_update_check` (read-only
  comparison against the same upstream feeds acquisition uses; managed-only,
  honest error for system/env runtimes) and `quarantine_newest_version` for
  non-destructive rollback (newest `versions/<v>` → `versions/.disabled/<v>`,
  nothing deleted). Acquisition wrappers `latest_stable_version` /
  `latest_release_version`; `EngineManager` trait extended; IPC
  `engine_update_check` / `engine_rollback`; Diagnostics engine banners show
  Check/Rollback for managed runtimes + "update available" badge.
- **Phase F:** `@keres/playwright` now ships a compiled `dist/` (new
  `tsconfig.build.json`, `main/types/exports` → dist, `publishConfig.access:
  public`); fixed a latent `TargetSource` import bug surfaced by the new
  build. `npm pack`/`publish --dry-run` green (41 files, public access).
  `keres-playwright` built (`python -m build`) and `twine check` PASSED.
  Publish workflows `publish-npm.yml` / `publish-python.yml` (tag-triggered,
  secrets `NPM_TOKEN` / `PYPI_API_TOKEN`; provenance/Trusted-Publishing
  documented as the public-repo flip path). **Both packages are PUBLISHED
  (2026-08-24):** `keres-playwright 0.1.0` on PyPI
  (https://pypi.org/project/keres-playwright/) and `@keres/playwright 0.1.0`
  on npm — the npm publish initially hit `404 Scope not found` because the
  `@keres` org did not exist yet; once the owner created it, `npm publish`
  succeeded on the first retry (the registry document lags a brand-new scope
  for a few minutes; the owner's dashboard + confirmation email are the
  authoritative proof). GitHub Actions secrets `KERES_UPDATER_PRIVATE_KEY`/
  `..._PASSWORD`, `NPM_TOKEN`, and `PYPI_API_TOKEN` were all created via the
  provided GitHub PAT (libsodium-sealed API), so `release.yml` and both
  publish workflows are runnable without further setup.
- **Phase G:** fmt clean; clippy `-D warnings` all-targets green; **841 Rust** hermetic (+24 vs Stage 16's 817) incl. the updates module suite + loopback end-to-end + engine update/rollback + config v4 migration; **153 TS** (+4 net; UpdatesCard suite + Diagnostics engine-banner affordances), lint/typecheck/format/test/build all green; `npm pack`/`publish --dry-run` + `python -m build`/`twine check` validated. Docs: UPDATE_ARCHITECTURE → Implemented v1.1 (+§18 as-built map); ENGINE_UPDATES → Implemented v1.2 (+§2a/§3a rollback+check); SECURITY → Implemented (+§11a update security); PRIVACY → Implemented (+§5a update-feed row, opt-in-by-construction note); ERROR_HANDLING (+Updates category + new engine codes); RELEASE.md; ADR-017; this file; MEMORY journal.

Honest deviations from the plan text:

- **Self-owned updater instead of tauri-plugin-updater** (ADR-017 D3) — see
  Phase C. Feed format, keys, and signatures are fully compatible with the
  official plugin, so the escape hatch is real.
- **Both SDKs shipped** (`keres-playwright` on PyPI, `@keres/playwright` on
  npm) after the `@keres` org was created mid-stage; the first npm publish
  attempt failed only because the scope did not yet exist.
- **Release v0.1.0 is published** with signed updater artifacts; the
  pipeline's first run needed two layout fixes (see Phase B record), both now
  permanent in the workflow.
- Install-time integrity ledger is unchanged (Stage 16); Phase E adds
  *checking* and *rollback*, not new download integrity — download integrity
  remains the acquisition trust anchor.

## Objective

Make updates reliable, verifiable, and safe — and distribution repeatable:

```text
Install  →  Update check  →  Verify (minisign)  →  Stage  →  Install  →  Rollback
(installers,    (user-configured,    before anything     (cache,     (app exit    (engine:
 release.yml,    privacy-first)       is trusted)        atomic)     + installer)  non-destructive
 SDK publishing)
```

The central rules follow AGENTS §48/§52:

> Never claim an update works without proving it. Every verification refusal
> in this file points at a test or a gate.

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Plan format | Phased rewrite of this file (stage13–16 pattern); the former stale "Security & Privacy Hardening" vision text lives in git history — Stage 16 shipped that content |
| Distribution | Repo stays private for now; installers via GitHub Releases (collaborator-visible), shared manually; all machinery built against a **configurable feed URL** that works unchanged once hosting goes public (ADR-017 D1) |
| Code signing | **Deferred**; unsigned MSI/NSIS; SmartScreen reality documented honestly in RELEASE.md (ADR-017 D2); update integrity does not depend on Authenticode |
| App updater | Self-owned module speaking the Tauri-updater wire format with minisign-signed artifacts (ADR-017 D3; recorded deviation from the plan-phase plugin recommendation) |
| Channels/platforms | Stable-only, Windows-first; CI keeps typechecking/building the other OSes |
| SDK publishing | Token-based now (npm `NPM_TOKEN`, PyPI `PYPI_API_TOKEN`); npm provenance off while repo is private; PyPI Trusted Publishing documented as the public-repo flip (ADR-017 D5). **Both packages shipped 0.1.0** |
| Engine updates | Read-only update-check reusing acquisition feeds; non-destructive rollback via version quarantine (ADR-017 D6) |

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 16 close:

- `UpdateSettings {enabled, channel, check_on_startup}` existed since Stage 1
  but was never consumed (no updater). No `feedUrl`.
- Config schema v3; `ConfigUpdates` handled theme/language/logLevel only.
- `.github/workflows/ci.yml` triggered on `main`; repo branch is `master`.
- No git tags; no release artifacts; no updater code; no signing keys.
- Managed engines install side-by-side into `versions/<version>/`; resolution
  picks the newest; `scan_installed_versions` filters by binary presence.
- Stage 16 integrity ledger (`manifest.json` + `integrity.rs`) is the
  acquisition trust anchor and stays authoritative.

## Phase A — Groundwork

- `ci.yml` triggers fixed (`master`, `v*` tags, `workflow_dispatch`) so CI
  finally runs on push.
- `decisions/ADR-017` records D1–D6 (distribution privacy, signing deferral,
  self-owned updater on the Tauri format, stable-only, SDK publishing
  policy, engine update-check/rollback).
- `docs/RELEASE.md`: version single-source checklist, signing-key custody +
  rotation warning, cut-a-release flow, update-feed notes, code-signing
  status, SDK publishing table, secrets inventory.

## Phase B — Release Pipeline

- `release.yml` (tag `v*`): windows-latest, npm ci, rust-toolchain, build
  `--bundles msi nsis --features custom-protocol` with the signing secrets,
  SHA-256 sums, `latest.json` (version from the tag, `windows-x86_64` entry,
  signature from the `.sig` file, artifact URL from `RELEASE_BASE_URL` or the
  GitHub download origin), softprops/action-gh-release upload.
- Honest boundary: first real execution requires the secrets to be added to
  the repo and a tag pushed; not claimed green before that.

## Phase C — Application Updater

- `updates/` module (see implementation record). Config v4; IPC; Settings
  Updates card; startup auto-check opt-in and log-only.
- Security posture: size caps, scheme policy (HTTPS or loopback-HTTP),
  signature-first verification, staged-then-launch, secret-free messages.

## Phase D — Update Proof

- Hermetic manager suite + `loopback_test.rs` real-HTTP end-to-end with the
  release key. Every claim in Phase C is backed by a test here.

## Phase E — Engine Updates & Rollback

- `engine_update_check` (managed-only, read-only) and `engine_rollback`
  (non-destructive quarantine). Diagnostics UI affordances.

## Phase F — SDK Publishing

- npm package now builds `dist/`; PyPI artifacts build + validate; publish
  workflows written; real publishes attempted and blocked on invalid tokens
  (see implementation record). Version policy pinned to `KERES_GATEWAY_V1`.

## Phase G — Tests, Gates & Docs Closure

- **Hermetic additions:** updates model/feed/verify/install/manager (~20
  tests incl. the loopback end-to-end + tamper + size-cap), config v3→v4
  migration, engine update/rollback helpers + quarantine, frontend
  UpdatesCard (4) + Settings fixture/mock updates. Full counts recorded in
  the MEMORY journal.
- Live gates: none added this stage that require real engines; existing
  engine gates untouched (Phase E only reads acquisition feeds and reuses
  installs). The updater's live gate is the loopback end-to-end test.
- Docs closure: see implementation record.

## Camoufox in Stage 17 (explicit)

- Camoufox is first-class in engine update checking and rollback: its
  acquisition feed (GitHub releases, sha256-verified) is used for
  `engine_update_check(camoufox)`, and its manager gets the same
  non-destructive rollback as Chromium/Gecko.
- No new masking/fingerprint behavior; nothing here changes
  `fingerprint.behavior` honesty or detection claims (ADR-007 stands).

## Non-Goals

Stage 17 must not implement:

- Public distribution / making the repo public (decision deferred; machinery
  is ready).
- Authenticode code signing (deferred; minisign covers update integrity).
- Beta/nightly release channels (stable-only field exists for forward
  compat).
- Application-level rollback of a *completed* app update (MSI/NSIS
  uninstall/repair paths; not required by exit criteria this stage).
- Telemetry of any kind; the update check transmits only version + platform.
- Per-profile ACLs / central agent authorization (Stage 23).

## Exit Criteria

Stage 17 is complete when:

- Installers + signed updater artifacts are produced by CI on a `v*` tag
  — **proven: Release v0.1.0 is live with MSI, NSIS, `.sig` files,
  SHA256SUMS.txt, and latest.json; the downloaded artifact hash was
  re-verified against the published sums.**
- The app can check a user-configured feed, download an artifact, verify its
  minisign signature against the committed key, and refuse tampered or
  oversized artifacts **before staging** — all proven by tests including a
  real loopback HTTP end-to-end run.
- Updates are disabled-by-default with zero network contact until a feed URL
  is configured (privacy inventory accurate).
- Engine runtimes report upstream updates and can be rolled back
  non-destructively, proven by tests.
- `keres-playwright` is published to PyPI and `@keres/playwright` to npm
  (both 0.1.0), with tag-triggered publish workflows for future releases.
- SECURITY/PRIVACY/UPDATE docs describe the implemented system.
- All validation gates pass: fmt/clippy `-D warnings`/hermetic suites/npm
  lint+typecheck+format+test+build.

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| `release.yml` first-run layout assumptions | Both fixed and proven by the successful v0.1.0 run; future tag pushes reuse the validated path |
| Self-owned updater drifts from Tauri tooling | Wire format + keys are plugin-compatible; ADR-017 D3 documents the escape hatch |
| Engine rollback with a single installed version | Refused loudly (`ENGINE_NO_PREVIOUS_VERSION`) |
| 2 GB RAM machine during heavy builds | Established `-j 1` + no-incremental precedent; CI does release builds |
