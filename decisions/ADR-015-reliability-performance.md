# ADR-015 — Reliability & Performance Approach

**Status:** Accepted
**Date:** August 2026
**Stage:** 15 — Reliability & Performance
**Supersedes:** none
**Related:** `docs/PERFORMANCE.md`, `docs/architecture/RUNTIME_ARCHITECTURE.md`,
`stages/stage15.md`, ADR-013 (test-only lab precedent)

---

## Context

Stage 14 left Keres feature-complete on the browser platform, but reliability
and performance properties were unmeasured and partially unimplemented:

- No startup-time measurement existed (`RuntimeDescriptor.started_at_ms`
  actually carried elapsed-uptime — a misnomer).
- The health monitor probed every runtime **serially on one thread**, so N slow
  browsers stretched a pass to N × probe-timeout and degraded crash-detection
  latency under load.
- Frontend stores refetched full lists on **every** backend event; one launch
  emits ≥5 events.
- `ResourceLimits` were validated but only count-enforced; the session quota
  lived in a bare constant.
- RUNTIME_ARCHITECTURE §9 promised an orphan sweep that did not exist.
- Crash recovery was manual-only; no bounded auto-restart policy existed.

## Decision

### D1 — Measure first, optimize second

All performance work lands on top of an in-process metrics registry
(`runtime/metrics.rs`): std-only, bounded ring buffers, aggregates exposed over
IPC (`metrics_snapshot`), never persisted, never leaving the machine. Providers
record launch phase timings (resolve / prepare / spawn+readiness); the runtime
manager records total start durations; the automation pipeline records
operation latency; the health monitor records pass duration. The process-global
registry is documented infrastructure telemetry, not global mutable
configuration state (AGENTS §35).

### D2 — Benchmarks are env-gated live gates, not a new framework

Consistent with repo culture (zero new crates; `KERES_TEST_*` convention from
Stages 10/13): `KERES_TEST_PERF=1` runs an engine × concurrency launch matrix
over real providers and writes JSON reports to `target/perf/`;
`KERES_TEST_SOAK=1` runs a duration-bounded soak with memory-growth bounds.
Both skip without installed engines and never fake success. Criterion and other
bench crates are explicitly rejected for this stage.

### D3 — Health-probe fan-out with a recorded pass duration

Endpoint probes fan out across at most 8 scoped threads per pass so a single
hung CDP endpoint cannot stretch crash detection beyond the configured health
interval. Pass duration is a metric, making the property observable rather than
assumed.

### D4 — Recovery is explicit or opt-in-and-capped; sessions never silently restore

The documented no-silent-session-restore decision is preserved verbatim:

- New `recover_runtime` op + `runtime_recover` IPC: clean recovery from
  `Crashed`/`Failed` through `Stopped`, reusing existing state transitions.
- Per-profile `autoRestart` (schema v3, serde default **false**) opts a profile
  into automatic recovery after crashes, capped by an in-memory sliding budget
  of 3 attempts/hour/profile. Exhaustion publishes
  `PROFILE_AUTO_RESTART_EXHAUSTED` and stops trying. The budget resets on app
  restart — the conservative direction.

### D5 — Orphan reclamation via PID files, validated ownership

Providers write `<runtime_dir>/<engine>/scratch/<runtime_id>.pid.json` after a
successful spawn and remove it during cleanup. At app start a sweep reads
surviving records and terminates a process only when **all** hold:

1. the file lives inside a Keres-managed scratch root,
2. a live process exists at the recorded pid, and
3. its image name matches the recorded binary name.

Dead pids → record deleted; mismatched identity → record kept-with-warning and
**never killed**. Foreign processes are never enumerated. This avoids fragile
WMI/command-line parsing entirely and satisfies AGENTS §12 (only control
processes you verified belong to you). Unit tests prove the must-NOT-match
cases.

### D6 — Coalesced frontend refetches

Event-driven store refetches collapse into one trailing invocation per ~100 ms
window (`src/lib/coalesce.ts`). Action-triggered loads remain immediate. One
launch's ≥5-event burst costs one refetch per store instead of five.

### D7 — Quotas move into typed limits

The session quota moved from `MAX_CONCURRENT_SESSIONS` into
`ResourceLimits.max_concurrent_sessions` (default unchanged at 64), validated
with every other quota and read by the session layer from the runtime manager.
Values stay internal defaults — no Settings exposure (AGENTS §40).

## Consequences

- Startup durations are visible per engine in Diagnostics (Developer surface).
- Camoufox cold starts are measured, including RemoteAgent's historically slow
  first `session.new`, instead of being assumed Chromium-like.
- Engine installs invalidate memoized executable resolutions; system-source
  resolutions carry a 60 s TTL so out-of-band upgrades are still noticed.
- Readiness polling is adaptive (25 ms → 200 ms cap): fast startups are detected
  sooner without changing worst-case deadlines.
- Port reservation retries transient bind failures (documented: post-release
  port theft still fails loudly at spawn).
- `EventBus` gained token-based unsubscribe (additive; existing subscribers
  untouched).

## Rejected alternatives

- **criterion benches**: wrong tool for live-browser gating; adds a dependency.
- **Always-on auto-restart**: contradicts the no-silent-restore decision and
  invites crash-loop thrash without user consent.
- **WMI/command-line orphan matching**: heavyweight, brittle across Windows
  versions, unnecessary given PID-record provenance.
- **Exposing resource-limit settings**: configuration explosion for values
  users should never need to touch.
