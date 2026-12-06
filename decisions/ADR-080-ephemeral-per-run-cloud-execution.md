# ADR-080 â€” Ephemeral Per-Run Cloud Execution

**Status:** Accepted - production managed Cloud is ephemeral-only; legacy volumes pending cleanup
**Date:** November 2026
**Related:** ADR-060, ADR-061, ADR-079

## Context

The current managed cloud keeps one sleeping Fly Machine and one Fly Volume
per profile group. Volumes cost money while idle, pin a workspace to one host,
and leave sibling data on a shared host disk. The multi-tenant model requires
that one execution can see only one workspace.

## Decision

1. **One ephemeral Fly Machine per run**, `auto_destroy: true`, **no Fly
   Volumes**.
2. **Hydrate from object storage:** the runner receives a short-lived,
   single-object download for the workspace's encrypted bundle, decrypts with
   the workspace DEK, runs Chromium/Camoufox under Xvfb, uploads a new bundle
   revision, reports, and exits.
3. **Control plane remains the only R2 reader/writer of bundle bytes.**
   The runner never receives a bucket credential.
4. **Watchdogs are mandatory:** per-run deadline (default 15 min), boot
   deadline, per-day wake cap, global kill switch, exit-on-complete.
5. **Idempotency:** a job carries a stable execution id; retries return the
   current state instead of creating duplicate work.
6. **Interactive live view** also uses one workspace per machine, with idle
   timeout and explicit close.
7. **No volume migration** is attempted. A live browser is machine-bound;
   only portable bundle state moves.

## Consequences

- Zero idle compute/volume cost and instant region placement.
- A run machine physically contains only one workspace.
- Cold start and R2 hydration become part of the run budget.
- Existing volume-based rows must be drained and removed safely.

## Implementation

- `CloudMachine.executionMode` (`persistent` | `ephemeral`) in migration
  `0024`. An ephemeral enable creates a template record only: no provider
  machine, no volume.
- `run-now` and scheduled occurrences provision a fresh Fly Machine with
  `auto_destroy: true` and no mounts, attach the job, then destroy the machine
  and remove the record when the job reports, is cancelled, or times out.
- `status` hides transient run machines; jobs remain visible.
- Empty-volume templates are removed without provider calls.

## Remaining work

- Per-workspace DEK injection (escrow is still account-scoped).
- Interactive live view on an ephemeral run (currently persistent only).
- Legacy Fly Volume drain/cleanup tooling.


