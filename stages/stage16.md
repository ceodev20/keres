# Stage 16 — Security & Privacy Hardening

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 16 — Security & Privacy Hardening)
**Companion docs:** `docs/SECURITY.md`, `docs/THREAT_MODEL.md`, `docs/PRIVACY.md`,
`decisions/ADR-016-security-hardening-baseline.md`, `engines/ENGINE_UPDATES.md`,
`engines/gecko/camoufox/README.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Security baseline: threat-model review, external-communication inventory, ADR-016 | Done |
| B | Secrets & credentials: redaction parity contract, Camoufox payload key, launch-material audit | Done |
| C | Acquisition integrity: fail-closed digests, three-engine integrity ledger | Done |
| D | Webview & IPC hardening: strict CSP (+ config guards), hostile-input sweep, URL length bound | Done |
| E | Network endpoints & authorization evidence: loopback regressions, security counters + Diagnostics readout | Done |
| F | Supply chain (local gates): npm audit script, cargo-audit cadence, dependency checklist | Done |
| G | Tests, validation gates, docs closure | Done |

### Implementation record (2026-08)

- **Phase C (core):** new `src-tauri/src/engines/common/integrity.rs` —
  streaming `sha256_file` (64 KiB chunks; large archives never fully
  resident), `host_of` URL-host extraction (userinfo stripped), and
  `write_engine_manifest` producing the shared ledger shape
  (`artifactSha256` / `sourceHost` / `verifiedAgainst`). Camoufox
  verification is now **fail-closed**: `digest_hex` accepts only a
  well-formed 64-hex SHA-256 (`sha256:` prefix), anything else is treated as
  *no digest* and refuses the install before download begins
  (`ENGINE_RUNTIME_VERIFY_FAILED`); the old skip-with-WARN path is gone.
  Chromium and Gecko record what they downloaded as `self-recorded`
  evidence (upstream publishes no digest for CfT zips or Firefox MSIs) —
  tamper evidence, never claimed as verification.
- **Phase B:** `camou_config` added to both redaction lists (Rust
  `logging/mod.rs`, TS `src/lib/redact.ts`) with cross-language parity tests
  asserting the exact 18-key list on both sides — an edit to one side alone
  fails a gate. Verified by inspection that no provider/launcher log
  statement ever carries masking config or proxy material (logs carry IDs,
  endpoints, errors only).
- **Phase B/E:** MCP HTTP 401 path gained the missing
  `mcp.http.auth_rejected` WARN; gateway already warned both rejection paths.
  Three cumulative counters added to the Stage 15 metrics registry
  (`mcp_auth_failures`, `gateway_auth_failures`, `permission_denials`;
  counts only, never identifiers or presented token material) wired at:
  MCP HTTP auth gate, both gateway WS rejection sites, the MCP tier check
  (`server.rs`), and the gateway tier enforcement (`ensure_tier`). Surfaced
  via `metrics_snapshot.security` and a Diagnostics "Security" readout that
  flags nonzero values.
- **Phase D:** `tauri.conf.json` `"csp": null` replaced by a strict policy +
  dev-only `devCsp` (adds only the Vite HMR socket). New test-only module
  `security_baseline.rs` guards: production CSP presence/directives/no
  wildcards, `devCsp` divergence limited to the HMR grant, and IPC
  capabilities remaining exactly `["core:default", "log:default"]`.
  Hostile-input sweep: `profile::repository::hostile_ids_are_all_rejected`
  (17 traversal/unicode/control/overlong vectors through `profile_dir` AND
  `load`) and a real gap closed — `validate_startup_url` had **no length
  bound**; now capped at 2048 chars (`MAX_STARTUP_URL_LEN`).
- **Phase F:** `"audit": "npm audit --audit-level=high"` script added;
  first run recorded **0 vulnerabilities**. cargo-audit is documented as the
  Rust-side local gate with cadence and disposition recording in SECURITY.md
  §10.1; **first execution pending tool install** — this machine's disk
  (1.5 GB free) / RAM ceiling makes compiling it unsafe today, recorded
  honestly rather than skipped silently.
- **Phase G gates:** cargo fmt clean; clippy `-D warnings` green;
  hermetic suites green (**817 Rust**, +16 vs Stage 15's 801; **149 TS**,
  +3); npm lint/typecheck/format/test/build green.
- **Live engine gates re-run post-change (all three engines installed):**
  - `KERES_TEST_CAMOUFOX=1`: **both provider gates passed with real
    launches** (launch + masking evaluate ≈ 32 s total). Getting here fixed
    two latent defects the gates themselves carried (below).
  - `KERES_TEST_CHROMIUM=1`: passed (6.4 s) after one transient
    connection-timeout retry under parallel load (os error 10060 to system
    Chrome's DevTools port; machine has 2 GB RAM).
  - `KERES_TEST_GECKO=1`: passed (11.4 s) after one transient
    `ENGINE_BIDI_RESPONSE_TIMEOUT` retry — the documented RemoteAgent
    slow-first-response behavior, not a regression.
- **Live-gate fixes surfaced by actually running them (Stage 13's lesson
  applied where it had been missed):**
  - Both Camoufox provider live gates built their provider over a
    throwaway tempdir, making the managed install invisible — they had been
    *silently skipping forever*. They now resolve from `<app_data>/runtimes`
    via `live_runtime_dir()` (`KERES_TEST_LAB_RUNTIME_DIR` override),
    mirroring the lab/bench pattern.
  - First real execution hit the documented Stage 13 catalog facts: the
    probe reports `browser_name: "camoufox"` (the variant re-brands its UA)
    and the UA carries `Camoufox/<ver>` instead of the `Firefox/` token —
    assertions updated to accept the honest values instead of pre-discovery
    expectations.
  - The masking check was rewritten from raw `run_commands` (which targeted
    a context captured by another session and raced headless startup window
    churn: "no such frame") onto `session_for` — the exact session path
    every production consumer uses.
  - Two hermetic variant tests assumed `KERES_CAMOUFOX_PATH` was unset while
    sibling tests force-set it to an invalid value; under parallel scheduling
    they could observe the transient value and flip error codes
    (`ENGINE_RUNTIME_UNAVAILABLE` instead of `ENGINE_VARIANT_UNAVAILABLE`).
    Both now hold `EnvGuard::remove(...)` for the process-global env lock.
- **Environment note (honest):** the dev machine has 2 GB RAM and rustc-LLVM
  OOM-killed the first full-suite attempt (`Allocation failed`,
  `STATUS_STACK_BUFFER_OVERRUN`); the suite was re-run with `-j 1` and
  incremental compilation disabled to fit the memory budget. Same machine
  precedent as the Stage 12 disk incidents.

Honest deviations from the plan text:

- The optional "re-verify installed artifact against the ledger" idea was
  dropped: install removes the archive after successful extraction, so there
  is nothing local to re-hash — the ledger's value is provenance at install
  time, and pretending otherwise would invite fake checks.
- No automated "launcher never logs config" capture test was added; absence
  of logging cannot be honestly asserted by grepping our own source inside a
  unit test. The property holds by inspection (zero log statements touch
  `masking_config`) and the global redactor covers residual cases.

---

## Objective

Make Keres defensible rather than merely functional:

```text
Review  ─▶  Close gaps  ─▶  Make enforcement observable  ─▶  Prove it
(threat    (CSP, digests,   (counters, logs — never          (tests, live
 model)     bounds)           identifiers)                    gates)
```

The central rules follow AGENTS §20/§51/§52:

> Security wins over convenience when they conflict. Choose the safer
> implementation under security-relevant ambiguity. Compilation is not
> validation — every claim in this file points at a test or a gate.

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Plan format | Phased rewrite of this file (stage13–15 pattern); the former stale "Reliability & Performance" vision text lives in git history — Stage 15 shipped that content |
| Camoufox missing-digest | **Fail-closed**: install refuses releases without a verifiable sha256 (was skip + WARN) |
| Integrity ledger | Computed SHA-256 recorded into all three engines' `manifest.json` (Camoufox additionally verified against the release digest) |
| Webview CSP | Strict production CSP included; separate `devCsp` carrying only the Vite HMR grant |
| Dependency auditing | Local gates only (`npm audit` script + documented cargo-audit cadence); **no CI workflows** this stage |
| Deferred boundaries | Per-profile/per-agent ACLs + central agent authorization = Stage 23; app updater/signing = Stage 17 |

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 15 close:

- **Exists:** keyring-backed bearer tokens for MCP (`mcp::local`) and gateway
  (`gateway::local`) with constant-time compare, rotation, 30 s unauth idle;
  loopback-only bindings everywhere (gateway WS even re-checks peer address
  post-accept); 2 MiB MCP body cap + idle-read timeout + chunked rejection;
  concurrency cap 4; OS-keyring proxy credentials with transient resolution,
  no IPC echo; Rust+TS log-redaction lists (identical 15→17 keys); minimal
  Tauri capabilities; traversal-proof profile-ID charset `[a-z0-9_]`; PID-file
  ownership validation before any kill (Stage 15); Camoufox sha256
  verification at install; session-owner defaults with agents observation-only;
  user-chosen MCP access presets enforced at tools/list AND tools/call.
- **Gaps found by review:** `"csp": null` in `tauri.conf.json`; Chromium CfT
  zip CRC-only and Gecko MSI exit-code-only integrity (no upstream digests);
  Camoufox **skipped** digest verification when a release lacked one
  (fail-open, `acquisition.rs` old line 129); zero audit tooling (no npm
  audit script, no cargo-audit config, repo has no CI at all);
  SECURITY/THREAT_MODEL/PRIVACY docs still "Status: Planning"; no
  authorization-event observability; `validate_startup_url` unbounded;
  no consolidated hostile-input suite.

## Phase A — Security Baseline & Documentation Review

- Walked THREAT_MODEL §4 threat table against the implementation: each threat
  row now names its enforcing code and its proving tests (SECURITY.md v2 §14).
- External-communication inventory recorded in PRIVACY.md §5a — every host
  Keres can contact, why, and when: Chrome for Testing manifest + artifacts,
  Mozilla product-details + release FTP, GitHub API + release CDN (Camoufox),
  the fixed `network_test` probe, and the explicitly user-triggered lab
  research harness. Launches never download; nothing contacts a host outside
  this list; no telemetry exists.
- `decisions/ADR-016-security-hardening-baseline.md` records D1–D6 (below).

## Phase B — Secrets & Credential Protection

- Keyring coverage audit result: the secret-class set is exactly {proxy
  credentials, MCP token, gateway token} — all keyring-backed
  (`com.keres.browser` service; per-surface credential ids), all transiently
  resolved, none echoed over IPC. The environment seed is deliberately *not*
  secret-class (documented in `fingerprint/model.rs`); descriptors exclude it.
- Redaction lists become a cross-language **contract**: `camou_config` joins
  both lists defensively (identity payload is sensitive-adjacent); each side
  asserts the exact list contents so one-sided edits fail.
- Launch-material lifetime verified: `Command::env` values are child-scoped;
  no log statement touches `masking_config` or proxy URLs (provider/launcher
  sources inspected; global redactor covers residuals).

## Phase C — Engine Acquisition Integrity & Update Verification

- Shared `engines/common/integrity.rs`: streaming SHA-256, URL host parsing,
  manifest writer. All three installs route through it.
- Camoufox (the variant keeps leading on integrity): digest required before
  download; shape-validated; mismatch or absence ⇒ structured error; verified
  digest + GitHub host recorded as `release-digest`.
- Chromium / Gecko: computed digest + artifact host recorded as
  `self-recorded` — honest tamper evidence given upstream publishes no
  digests. Residual risk stated in ENGINE_UPDATES.md instead of papered over.
- Manifest schema change is additive (absent field on pre-Stage-16 files).

## Phase D — Webview & IPC Hardening

- Strict CSP (see ADR-016 D3). Screenshot previews drove `img-src data:`/`blob:`;
  Tauri IPC transports drove `connect-src ipc:` + `http://ipc.localhost`.
- Config-guard tests (`security_baseline.rs`) pin CSP directives, forbid
  wildcard/remote origins and ws:// in production, and freeze IPC
  capabilities at the Stage 1 minimum.
- Hostile-input sweep consolidated at the boundary that actually enforces it
  (repository charset guard) plus a genuine fix: startup URLs are now
  length-bounded (2048) alongside the existing scheme allowlist.

## Phase E — Network Endpoints & Authorization Evidence

- Existing loopback/caps coverage retained (real-socket gateway/MCP tests,
  SOCKS bridge bind assertions); no weakening anywhere in the diff.
- Security counters (ADR-016 D4) wired into five enforcement points and
  surfaced end-to-end: metrics registry → `metrics_snapshot` IPC → TS types
  → Diagnostics Security readout (nonzero values visually flagged).
- Dev-access disclosure stays default-off; endpoint URLs remain copyable only
  behind that explicit toggle.

## Phase F — Supply Chain (Local Gates)

- `npm run audit` (high threshold) added; run recorded in the stage journal.
- cargo-audit documented as the Rust-side local gate: install once, run per
  dependency change and monthly, record findings + dispositions in the stage
  journal. External tool — never a Cargo dependency (repo culture preserved).
- SECURITY.md §10 gained the dependency-review checklist (maintenance status,
  license, binary size, permissions, supply-chain risk per AGENTS §26).
- Cargo.lock committed and pinned; MPL-2.0 obligations for Camoufox remain
  tracked by ADR-006 §2 (referenced, not duplicated).

## Phase G — Tests, Gates & Docs Closure

- Hermetic additions: integrity module suite (7), fail-closed digest tests
  (2 new + 1 rewritten), redaction parity + camou_config (Rust 3 / TS 2),
  metrics security counters (1), config guards (3), hostile-id sweep (1),
  URL bound (1), Diagnostics security readout (1) — **817 Rust / 149 TS**.
- Live gates: all three engine gates re-run post-change with real launches
  (results verbatim in the implementation record); skipped-without-runtime
  contracts preserved, never fake-success.
- Docs closure: SECURITY.md → Implemented v2.0 (threat-mitigation map §14);
  THREAT_MODEL.md → Reviewed v1.1 (+§9.1 trust anchors); PRIVACY.md →
  Implemented v1.1 (+§5a communication inventory); ENGINE_UPDATES.md →
  Partially Implemented v1.1 (+§2a ledger); camoufox README §3 fail-closed;
  ERROR_HANDLING.md unchanged (no new categories — reuse of
  `ENGINE_RUNTIME_VERIFY_FAILED`); ADR-016; MEMORY.md journal; this file.

---

## Camoufox in Stage 16 (explicit)

- **Origin of the integrity model.** Camoufox was already the only engine
  verifying downloads cryptographically; Stage 16 adopts its pattern as the
  repo-wide ledger and makes it strict: missing/malformed digest ⇒ refused
  install, decided *before* any bytes are downloaded. Its README §3 contract
  is updated to fail-closed.
- **First-class test cell.** The variant appears wherever engines do:
  isolation checks, capability honesty, live automation gates
  (`KERES_TEST_CAMOUFOX=1` remains its regression proof), perf/soak matrices.
- **CAMOU_CONFIG handling audited.** UTF-8-safe chunking near Windows'
  per-variable limits stays covered by existing stress tests; delivery is
  child-scoped environment only; zero log statements carry the payload; the
  key is redacted defensively in both logging stacks.
- **Supply-chain honesty.** Trust anchor = the GitHub release API over HTTPS;
  residual risks (compromised upstream account, CDN swap without feed update)
  are named in THREAT_MODEL §9 rather than hidden. Capability honesty is
  unchanged — `fingerprint.behavior` stays Unsupported, and nothing in the
  security docs claims detection evasion (AGENTS §4, ADR-007).

## Non-Goals

Stage 16 must not implement:

- Per-profile/per-agent ACLs or central agent authorization (Stage 23);
  APPROVAL_REQUIRED flows stay reserved.
- Application auto-updater, code signing, release channels (Stage 17).
- CI workflows (explicitly declined this stage; local gates documented).
- Telemetry of any kind — counters are local, bounded, and count-shaped.
- New runtime crates (integrity work uses the existing `sha2`; audit tools
  are external developer tooling, not dependencies).
- Engine version bumps; `lab/` boundary changes (ADR-013 stands).

## Exit Criteria

Stage 16 is complete when:

- An engine install without verifiable integrity either fails loudly
  (release-digest engines) or records honest self-recorded evidence
  (Chromium/Firefox) — proven by tests on all three acquisition paths.
- The webview runs under a strict CSP guarded by tests; UI smoke passes.
- Authorization enforcement is observable (counters + WARNs) with zero
  sensitive material in any counter, log line, or snapshot.
- Both redaction stacks assert the same key list; a one-sided edit fails.
- Profile-boundary hostile inputs (ids, URLs) land in structured errors —
  including the previously unbounded startup URL.
- Dependency-audit gates exist locally and have been executed once with
  results recorded.
- SECURITY/THREAT_MODEL/PRIVACY accurately describe the implemented system.
- All validation gates pass: fmt/clippy `-D warnings`/hermetic suites/npm
  lint+typecheck+format+test+build, live results recorded verbatim.

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| CSP breaks UI loading (asset protocol quirks) | Tauri asset-CSP modification injects nonces; `devCsp` isolates HMR; config-guard + build + manual smoke across routes/screenshots |
| Upstream drops Camoufox release digests someday | Install fails loudly with a structured error — visible, diagnosable, honest (AGENTS §48) |
| Ledger gives false confidence for self-recorded engines | `verifiedAgainst` field forces callers/docs to distinguish evidence from verification; wording audited |
| Counters normalize failed logins as noise | Counts only surface in Diagnostics with attention styling; thresholds stay human judgment, not automation |
| Low-RAM machine OOMs during gates | Re-run with `-j 1` + no incremental (documented); same class as prior disk-pressure incidents |
