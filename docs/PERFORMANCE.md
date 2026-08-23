````markdown id="m9w3kq"
# Keres Browser — Performance

**Version:** 1.1
**Status:** Implemented (Stage 15)
**Date:** August 2026

---

## 1. Performance Principles

Keres:

- Starts quickly.
- Remains responsive while browsers are running.
- Minimizes unnecessary CPU and memory usage.
- Scales efficiently across multiple profiles.
- Avoids unnecessary background work.
- **Measures before it optimizes** (Stage 15 rule: no baseline, no claim).

---

## 2. Resource Ownership

The Rust runtime owns resource-intensive operations.

The UI must not perform heavy work that can block rendering.

```text
React UI
   ↓
Rust Runtime
   ↓
Browser Processes
```
````

---

## 3. Browser Processes

Each active profile runs its own browser process.

Keres:

- Avoids unnecessary browser launches.
- Reuses active sessions when appropriate.
- Shuts down inactive processes when configured.
- Detects and cleans up orphaned processes — implemented in Stage 15 as a
  startup sweep over PID records in Keres-managed scratch roots; only processes
  whose identity is proven against the record are reclaimed, and foreign
  processes are never enumerated.
- Avoids keeping unused resources alive indefinitely.

---

## 4. Profile Startup

Profile launch minimizes filesystem operations, configuration parsing, IPC
calls, and process startup overhead.

Stage 15 mechanics:

- Engine executable resolution is memoized per provider (`managed`/`env` until
  invalidated by an install, `system` with a short TTL).
- Readiness polling is adaptive: fast early checks backing off to a 200 ms cap
  inside the unchanged startup deadline.
- Port reservation retries transient bind failures instead of failing on the
  first attempt.
- Launches record real phase timings (resolve / prepare / spawn+readiness /
  total), surfaced as per-engine aggregates in Diagnostics → Performance.

The UI provides clear launch-state feedback rather than appearing frozen.

---

## 5. Memory

Keres monitors memory usage as concurrent profiles increase:

- Browser process memory — sampled by the soak gate (`KERES_TEST_SOAK=1`)
  against a generous growth bound.
- Runtime memory — metrics registry uses bounded ring buffers that cannot grow.
- UI memory — activity feed is a capped ring buffer (~200 entries,
  session-scoped).

The runtime avoids duplication of large data structures; environment manifests
are shared by reference through launch.

---

## 6. CPU

Avoided:

- Serial health probes under load — Stage 15 fans endpoint probes out across a
  bounded worker set so one hung browser cannot stretch crash detection.
- Fixed-interval busy polling — readiness checks adapt to observed latency.
- Unnecessary evaluations — automation waits poll with explicit deadlines.

Event-driven communication remains the default.

---

## 7. Disk I/O

Profile and runtime operations minimize disk access. Scratch directories are
removed with bounded retry on stop; PID records are one small JSON file per
spawn, removed on cleanup.

---

## 8. Concurrent Profiles

Keres remains usable when multiple profiles are active.

The runtime tracks CPU/RAM indirectly through measured timings and enforces
typed quotas (`ResourceLimits`): max concurrent runtimes, max concurrent
sessions, startup/shutdown timeouts, health interval. Resource-heavy launches
run off the UI thread (`spawn_blocking`) and never block other profiles'
runtime state (per-runtime locks, never a global lock).

---

## 9. UI Performance

The interface stays responsive during startup, shutdown, profile operations,
automation, diagnostics, and multiple active sessions.

Stage 15: event-driven refetches are coalesced into one trailing load per
~100 ms window per store — a single launch's event burst costs one refresh per
store instead of five.

---

## 10. Automation Performance

The automation layer minimizes protocol round trips; element actions resolve
through stable selectors inside a single evaluated expression. Operation
latency (last/max/call count) is recorded and visible in Diagnostics →
Performance.

---

## 11. Performance Monitoring

Measured in-process by `runtime::metrics`, exposed via the `metrics_snapshot`
IPC command and the Diagnostics page:

- Startup time per engine (min/last/max, plus phase detail)
- Health-pass duration (crash-detection latency proxy)
- Automation operation latency
- Session/runtime counts via existing descriptors

Regression detection happens through the env-gated live gates
(`KERES_TEST_PERF=1`, `KERES_TEST_SOAK=1`) which produce JSON reports under
`target/perf/`. Reports are baselines to measure against, not scores; gates
skip without installed engines and never fake success.

---

## 12. Performance Goal

> **Keres remains responsive and resource-efficient while managing multiple isolated browser profiles without sacrificing reliability or security — and every optimization claim is backed by a recorded measurement.**
