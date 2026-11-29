# ADR-069 — Cloud Usage Ledger and Run Observability

**Status:** Accepted  
**Date:** November 2026  
**Related:** ADR-060 (managed cloud execution), ADR-065 (cloud control surfaces)

## Context

Cloud compute was calculated by summing every usage row. Interactive sessions,
job records, and expiry records could overlap for the same machine wake, so the
same wall-clock time could be billed more than once. Usage rows also lost their
`kind`, making interactive time appear as scheduled job time. Completed runs
were not visible in the PWA unless a success alert happened to be enabled.

## Decision

- Billable compute is the union of machine uptime intervals, not the sum of
  per-session records.
- Record one machine-level interval per wake (`cu_machine_*`) and close it when
  the machine stops, errors, or is replaced. Job/session rows remain detail.
- Persist `kind` on usage rows. Classify legacy rows by ID prefix.
- Keep prior-run alerts until the next run reaches a terminal state so recovery
  alerts can be emitted. Never silently archive a failure before the terminal
  outcome is known.
- Expose last-run and recent-run status in the PWA, including completed jobs.
- Preserve authored schedule timezones. Show timezone guidance only when the
  schedule timezone differs from the device timezone.
- Success alerts remain opt-in per schedule.

## Consequences

- Historical totals are recomputed as a union; overlapping records no longer
  inflate the displayed allowance.
- Existing raw usage rows are retained for audit.
- Future interactive sessions cannot multiply billable machine time.
- The PWA can explain usage and run outcomes without relying on alerts.
