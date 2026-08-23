# Stage 15 — Reliability & Performance

**Status:** Planning → Implemented (2026-08)
**Last Updated:** August 2026
**Parent:** `stages/STAGES.md` roadmap (Stage 15 — Reliability & Performance)
**Companion docs:** `docs/PERFORMANCE.md`, `docs/architecture/RUNTIME_ARCHITECTURE.md`,
`docs/TESTING.md` §13–14, `decisions/ADR-015-reliability-performance.md`,
`stages/stage13.md`, `docs/MEMORY.md`

## Phase Progress

| Phase | Content | Status |
| ----- | ------- | ------ |
| A | Measurement foundation: metrics registry, launch-phase timing, env-gated PERF harness + baselines | Done |
| B | Startup optimization: engine-resolution cache, adaptive readiness polling, port-bind retry, parallel launch steps | Done |
| C | Concurrency & IPC: health-probe fan-out, frontend event-refetch coalescing, cap-coherence review | Done |
| D | Reliability hardening: limits enforcement, Recover action + capped opt-in auto-restart, PID-file orphan sweep, EventBus unsubscribe, leak audit | Done |
| E | Long-run stability: env-gated SOAK harness, failure-injection tests, CAMOU_CONFIG chunk stress | Done |
| F | UX performance & Diagnostics: runtime-health surfacing, metrics readouts, Recover/auto-restart UI | Done |
| G | Tests, validation gates, docs (ADR-015, PERFORMANCE/RUNTIME_ARCHITECTURE/MEMORY) | Done |

### Implementation record (2026-08)

- **Phase A:** `runtime/metrics.rs` — std-only bounded-ring registry
  (launches with phase detail, per-start totals, operation latency,
  health-pass duration) exposed via the new `metrics_snapshot` IPC command.
  `RuntimeDescriptor.startup_duration_ms` added; `started_at_ms` documented as
  uptime-elapsed rather than silently repurposed. `perf/bench.rs` +
  `perf/soak.rs` created (`#![cfg(test)]`, lab convention).
- **Phase B:** `engines/common/resolution_cache.rs` memoizes executable
  resolution per provider (managed/env until invalidated — `engine_install`
  now invalidates via a weak-handle registry; system source TTL 60 s).
  Adaptive readiness polling (25 ms → 200 ms cap) in all three providers;
  port reservation retries transient bind failures ×3.
- **Phase C:** health probes fan out across ≤8 scoped threads per pass; pass
  duration recorded. Frontend: `src/lib/coalesce.ts` (~100 ms trailing window)
  wired into runtime/profile/session store event handlers — one launch's ≥5
  event burst costs one refetch per store. Cap coherence documented
  (MCP 4 / sessions 64 / runtimes 8 are distinct resources at distinct layers).
- **Phase D:** `ResourceLimits.max_concurrent_sessions` replaces the bare
  constant (validated, read by the session layer). `recover_runtime` +
  `runtime_recover` IPC + `RUNTIME_RECOVERED` event; profile schema v3 adds
  opt-in `autoRestart` (default off, 3 attempts/hour in-memory budget,
  `PROFILE_AUTO_RESTART_EXHAUSTED` on exhaustion). Orphan sweep via PID records
  written into managed scratch roots at spawn, removed on cleanup; startup
  sweep kills only record-backed processes whose image name matches
  (negative-tested). EventBus gained token-based unsubscribe.
- **Phase E:** SOAK gate passed live (below); failure-injection coverage:
  occupied-port structured error, missing-binary spawn error, sha256 mismatch
  (existing acquisition tests), CAMOU_CONFIG chunk stress covered by existing
  launcher tests plus max-manifest round-trip through the production masking
  path during soak.
- **Phase F:** Diagnostics gained a Performance section (per-engine start
  timings, health pass, automation latency) consuming `metrics_snapshot`;
  crashed/failed rows expose Recover with honest copy ("sessions are not
  restored"); ProfileDetail edit drawer carries the auto-restart switch.
- **Phase G gates:** cargo fmt clean; clippy `-D warnings` green (all
  targets); **801 Rust tests** hermetic green (+45 vs Stage 14's 756);
  npm lint/typecheck/format/test/build green (**146 TS tests**, +14).
- **Live PERF gate** (`KERES_TEST_PERF=1`, real engines, report under
  `target/perf/`): chromium x1 4376 ms / x3 avg 2253 ms · gecko x1 2128 ms /
  x3 avg 2643 ms · **camoufox x1 8315 ms / x3 avg 10 251 ms** — the variant's
  RemoteAgent cold start is now a recorded baseline instead of an assumption.
- **Live SOAK gate** (`KERES_TEST_SOAK=1`, 60 s): Chromium + Gecko + Camoufox
  concurrently, **18 full automation-contract cycles**, worst child-memory
  growth **0 KB** against the 300 MB bound, every runtime alive throughout,
  PID records verified removed after cleanup.

Honest deviations from the original plan text:

- "Parallelize user-data-dir creation ∥ port pick" was dropped: after
  resolution caching both steps are sub-millisecond and a thread join would
  cost more than it saves. The measured prepare phase proves the point.
- Port-bind retry covers bind-time failures only; post-release port theft
  still fails loudly at spawn (documented in ADR-015 D2/22.2).
- `EventBus::unsubscribe` has no runtime consumer yet (kept public for gateway
  pumps/future windows; annotated accordingly).
- The soak drives the proven live-contract harness without a startup URL:
  passing one raced Camoufox's context teardown
  (`DiscardedBrowsingContextError`) on first attach — aligned with the Stage 13
  pattern instead of papering over it with retries.

---

## Objective

Make Keres **measurable first, then faster and harder to break** under realistic
concurrent workloads:

```text
Measure  ─▶  Optimize  ─▶  Harden  ─▶  Soak  ─▶  Surface  ─▶  Gate
(metrics)   (startup,      (limits,    (long-  (diagnostics) (never fake
             IPC, health)   recovery,    run)                 success)
                            orphans)
```

The central rule follows the repo convention established in Stage 13:

> No optimization without a baseline. No success claim without a live gate.
> Crash detection latency must not degrade as concurrent runtimes grow.

## Confirmed Scope Decisions

| Decision | Choice |
| -------- | ------ |
| Plan format | Phased rewrite of this file (stage13/14 pattern); the former "AI Automation Experience" vision text lives in git history — agents remain Stages 20+ per `STAGES.md` |
| Stale sibling docs | `stage16.md`–`stage18.md` hold offset-by-one vision text; left untouched until each stage begins (smallest change, AGENTS §49) |
| Benchmark tooling | Env-gated live gates (`KERES_TEST_PERF=1`, `KERES_TEST_SOAK=1`) using std-only timing; JSON reports; zero new crates (repo culture) |
| Crash recovery | One-click **Recover** action + **opt-in** per-profile auto-restart (default off, retry-capped); sessions stay Failed — the documented no-silent-restore decision is preserved |
| Resource limits | Enforcement becomes real; values stay internal typed defaults — no Settings exposure (AGENTS §40); additive profile field `autoRestart` only |
| Orphan strategy | PID files written into managed scratch dirs at spawn; startup sweep validates ownership before acting — never touches untracked processes (AGENTS §12) |

## Verified Current State (grounding for the implementer)

Confirmed in the repo at Stage 14 close:

- **Exists:** crash *detection* via 2 s health polling (`runtime/health.rs`
  `try_wait`), session invalidation on stop/fail/crash (`session/manager.rs`
  `arm_runtime_monitor`), tree-kill + Drop-guard (`runtime/process.rs`),
  count-level `max_concurrent_runtimes`, snapshot cost caps
  (`SnapshotLimits`, depth-64 collector), lab `duration_ms` pattern,
  `restart_runtime`, `shutdown_all` on exit.
- **Missing/gaps:** no launch-time measurement (`RuntimeDescriptor.started_at_ms`
  is actually uptime — misnomer), no benchmarks or soak tests, no orphan sweep
  (promised by RUNTIME_ARCHITECTURE §9), serialized blocking health probes on one
  monitor thread (N slow browsers stretch a pass to N×probe-timeout), frontend
  stores refetch full lists on every event (≥5 backend events per single launch),
  `runtime_health` IPC exists but no UI consumes it, `ResourceLimits` validated but
  only count-enforced, EventBus has no unsubscribe, `SessionState::Recovering`
  exists but is never entered.
- **Key constants:** startup/shutdown timeout 30 s / 5 s; health interval 2 s;
  provider readiness poll fixed 200 ms; CDP probe HTTP timeout 1 s; BiDi TCP
  connect 300 ms; `VERSION_PROBE_TIMEOUT` 3 s; `MAX_CONCURRENT_SESSIONS` 64;
  MCP connection cap 4; port pick = bind :0 once with an acknowledged race and
  no retry.

## Phase A — Measurement Foundation

- New `src-tauri/src/runtime/metrics.rs`: std-only in-process metrics registry
  owned by app state — bounded ring buffers of recent samples, never persisted,
  never leaves the machine (local-first, AGENTS §21).
  - Launch records per runtime: phase timings `resolve_ms` / `spawn_ms` /
    `readiness_ms` / total `startup_duration_ms`, engine, source.
  - Health-pass duration samples; automation operation latency samples.
  - Snapshot accessor returns aggregates (count/min/max/last) — IPC-safe DTO.
- Instrumentation points: `ProfileManager::launch` phases, provider spawn,
  readiness loop, `HealthMonitor::check_once`, automation execute pipeline
  (cheap `Instant` timing only; no hot-path allocation).
- `RuntimeDescriptor` gains additive `startup_duration_ms`; `started_at_ms`
  documented honestly as uptime-elapsed (TS type updated additively).
- Env-gated benchmark harness `src-tauri/src/perf/` (`#![cfg(test)]`,
  `KERES_TEST_PERF=1`): matrix engine × concurrency level over real providers
  (lab runner pattern), writes JSON reports under `target/perf/`, skips without
  runtimes, never fakes success. Baselines recorded for Chromium / Gecko /
  Camoufox on the dev machine and quoted in this file's implementation record.

## Phase B — Startup Optimization

- Engine-resolution cache (`engines/core/resolution_cache.rs`): memoized
  executable resolution + version discovery keyed by `(engine, source)`;
  managed-source entries valid until `engine_install` invalidates them;
  system-source entries TTL-capped so upgrades are still noticed. Launch path
  stops re-probing binaries it already resolved this process lifetime.
- Adaptive readiness polling replaces the fixed 200 ms sleep: fast early checks
  (25 ms) backing off to 200 ms cap inside the existing deadline — quicker
  detection of fast startups, identical worst case.
- Port allocation: `pick_free_port` bind race gets a bounded retry (3 attempts)
  before failing loudly — the acknowledged single-shot race becomes recoverable.
- Independent launch steps (user-data dir creation ∥ free-port pick) run on two
  joined std threads ahead of spawn; proxy resolution stays strictly sequenced
  (it feeds the bridge decision).
- Per-engine budgets recorded through Phase A metrics; regressions visible as
  data, not guessed.

## Phase C — Concurrency & IPC Optimization

- Health-monitor probe fan-out (`runtime/health.rs`): probes are distributed
  over a bounded set of scoped threads per pass instead of running serialized
  on the monitor thread. One hung CDP endpoint can no longer stretch crash
  detection beyond `health_check_interval_ms`. Pass duration recorded as a
  metric (Phase A) so the property is observable.
- Frontend event coalescing (`src/lib/coalesce.ts` + store wiring): the full-list
  refetches in `runtimeStore` / `profileStore` / `sessionStore` collapse bursts
  of backend events into one refresh per ~100 ms trailing window. A single
  launch's ≥5-event burst costs one refetch per store instead of five.
- Cap-coherence review documented (no silent retuning): MCP connections 4,
  concurrent sessions 64, concurrent runtimes 8 — distinct resources at distinct
  layers; rationale written into RUNTIME_ARCHITECTURE.md.

## Phase D — Reliability Hardening

- Limits enforcement beyond count: `max_concurrent_sessions` moves from a bare
  constant into enforced `ResourceLimits`; auto-restart attempts get a typed
  hourly budget (below). Enforcement is tested, values stay internal defaults.
- Crash recovery (policy refined per confirmed decision):
  - New `recover_runtime` manager op: allowed from `Crashed`/`Failed`, runs
    cleanup then a fresh start; wrong-state requests fail with the existing
    `STATE_TRANSITION_INVALID`.
  - New `runtime_recover` IPC command; new `RuntimeRecovered` event variant.
  - Profile schema v3 adds optional `autoRestart` (serde default false, trivial
    migration). When enabled and a runtime crashes, Keres auto-recovers with a
    sliding-window cap of 3 attempts/hour per profile; exhaustion emits a WARN +
    event and stops. Sessions are never silently restored — a fresh session is
    created by whoever needs one, exactly as today.
- Orphan sweep (RUNTIME_ARCHITECTURE §9 finally implemented, safely):
  - Providers write `<runtime_dir>/<engine>/scratch/<runtime_id>.pid.json`
    after successful spawn (pid, exe name/path, profile id, engine, timestamp);
    removed on cleanup.
  - At app start a sweep reads surviving files, confirms the process is alive
    AND its image name matches the recorded engine binary, and only then
    reuses the existing tree-kill path; stale/invalid files are deleted.
    Untracked processes are never enumerated or touched. Ownership validation
    unit-tested, including must-NOT-match cases.
- `EventBus` gains token-based `unsubscribe` (additive; existing subscribers
  untouched) so long-lived consumers can detach — pumps currently rely on
  boolean flags because detachment was impossible.
- Leak audit: SOCKS bridge map, protocol event-forwarder threads, health thread
  lifecycle asserted stable across repeated start/stop cycles in tests.

## Phase E — Long-Run Stability

- Env-gated soak harness `src-tauri/src/perf/soak.rs` (`KERES_TEST_SOAK=1`,
  duration via `KERES_TEST_SOAK_SECS`, default modest): concurrent runtimes
  across installed engines incl. Camoufox cell, periodic navigate/evaluate/
  snapshot operations, child-RSS sampling (tasklist parse on Windows),
  assertions on bounded growth and stable internal registries (bridges,
  sessions, refs). Skips without runtimes; never fakes success.
- Hermetic failure-injection suite: port conflict, missing binary override,
  sha256-mismatch install verification (fixture-based, no network), proxy-
  unreachable state transitions — every failure lands in a clean documented
  state with no zombie processes and no partial user-data dirs left behind.
- CAMOU_CONFIG chunking stress: maximum-size identity manifest round-trips
  through the chunk builder within Windows per-variable limits, UTF-8-safe.

## Phase F — UX Performance & Diagnostics Surfacing

- Diagnostics page gains a Performance section (Aurora primitives only):
  per-running-runtime health readout finally consuming the existing
  `runtime_health` service (uptime, endpoint availability, last error, new
  `startup_duration_ms`) plus aggregate metrics from the registry (recent
  launch durations per engine, last health-pass duration).
- Crashed/failed runtime rows expose the **Recover** action; crashed rows show
  honest state copy ("Keres can attempt to relaunch this browser").
- Profile detail edit drawer (advanced section) gains the **Auto-restart after
  crash** switch wired to schema v3 `autoRestart`; default off everywhere.
- Render audit: event-storm rendering verified against the coalesced loaders;
  snapshot-cap stress test proves collector truncation under pathological DOM
  depth instead of hangs.

## Phase G — Tests, Validation Gates & Docs

- Rust: metrics registry, resolution cache, adaptive poll bounds, port retry,
  fan-out pass latency, limits enforcement, recover transitions, auto-restart
  budget, orphan matcher (positive + negative), EventBus unsubscribe, leak
  stability, failure injection, CAMOU_CONFIG stress.
- TS: coalescing utility (fake timers), store burst behavior (selector-aware
  mocks — the recurring trap), Diagnostics performance section, Recover
  actions, auto-restart toggle.
- Live gates executed once on this machine with all three engines; results
  recorded verbatim in the implementation record below. Gates skip without
  runtimes and never fake success.
- Docs: `PERFORMANCE.md` Planning → Implemented; `RUNTIME_ARCHITECTURE.md`
  (fan-out health, orphan sweep, recovery policy, cap coherence);
  `ERROR_HANDLING.md` (no new categories; transition reuse documented);
  `decisions/ADR-015-reliability-performance.md`; `docs/MEMORY.md` journal;
  this file closed out. `stages/STAGES.md` unchanged (already correct).

---

## Camoufox in Stage 15 (explicit)

- First-class dimension of every perf/soak matrix cell alongside Chromium and
  stock Gecko — install/status/benchmarks at parity.
- Cold-start budget **measures** RemoteAgent's historically slow first
  `session.new` (10–30 s observed pre-retry-fix era) instead of assuming
  Chromium-like timings; the adaptive poll and startup budget reflect it.
- `CAMOU_CONFIG` chunking stressed at maximum-size manifests near Windows
  per-variable limits (Phase E) — UTF-8-safe splits proven, not assumed.
- Install resilience covered: GitHub API failure paths, sha256 mismatch
  cleanup, partial-download removal (Phase E failure injection).
- BiDi session constraints are *measured* before any concurrency change;
  nothing assumes Camoufox behaves like stock Gecko.
- Memory footprint reported side-by-side with the other engines; no claims
  beyond measurements (AGENTS §4, ADR-007 boundary).

## Non-Goals

Stage 15 must not implement:

- Agent/task/scheduler backends or UX (Stages 20+; superseded vision text
  remains in git history).
- Any telemetry/metrics upload — everything measured stays local-first.
- New crates or dependencies (std-only measurement; tasklist/reg reuse matches
  existing shell-out precedent).
- Config-schema settings exposure for resource limits (internal typed defaults
  only; the sole schema addition is profile `autoRestart`).
- UI redesign — Aurora primitives and existing pages only (Stage 14 system).
- Changes to `lab/`'s test-only boundary (ADR-013 stands).
- Engine version bumps or update infrastructure (Stage 17).

## Exit Criteria

Stage 15 is complete when:

- Baselines exist for Chromium, Gecko, and Camoufox and are reproducible via
  the env-gated PERF gate.
- Crash-detection latency stays ≤ the configured health interval under full
  concurrent load (8 mixed-engine runtimes), proven by fan-out + metric.
- A single profile launch triggers exactly one coalesced refetch per store
  (was ≥5), verified by tests.
- Recover works from Crashed/Failed; capped opt-in auto-restart honors its
  budget; no code path silently restores sessions or mutates identity.
- The orphan sweep removes only Keres-owned leftovers; negative tests prove
  foreign processes are never matched.
- The SOAK gate completes with bounded memory growth and stable registries on
  all three engines.
- All validation gates pass: cargo fmt/clippy `-D warnings`/tests green,
  npm lint/typecheck/format/test/build green, live results recorded honestly.

## Risks

| Risk | Mitigation |
| ---- | ---------- |
| PID reuse could point a stale file at an innocent process | Sweep validates image-name match + managed-dir file provenance before any kill; unit-tested negatives |
| Auto-restart crash loops | Sliding 3-attempts/hour budget per profile; exhaustion emits WARN + event and stops |
| Coalescing delays UI freshness | Short trailing window (~100 ms); freshness asserted in tests |
| Fan-out thread churn per pass | Bounded worker count derived from runtime count; scoped threads reused per pass only |
| Soak flakes on busy dev machine | Generous growth thresholds, duration env-overridable, skip-without-runtimes contract preserved |
| Metrics add hot-path cost | `Instant` timing + ring push only; no locks held across probes; snapshot computed on demand |
