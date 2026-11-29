# ADR-064 — Free Backup Lifetime Cap and Cloud Backup Boundary

**Status:** Accepted
**Date:** November 2026
**Amends:** ADR-036 (backup entitlements), ADR-038 (Free/Pro table)
**Related:** Backups page, `keres backup`, profile export, Cloud Files

---

## 1. Context

Free/Anonymous accounts have a concurrent profile cap of 3. Local backups were
ungated, so a user could back up 3 profiles, delete them, create 3 more, and
repeat — preserving unlimited profile state while only ever holding 3 live
profiles. Cloud backups were also reachable from the Backups page for Free
accounts (the server rejected them, but the UI offered the action).

## 2. Decision

- Free/Anonymous accounts may create **3 local backups over the lifetime of the
  install**, not merely retain 3 files.
- The count lives in `backup_ledger.json` under the data directory. Missing
  ledger = 0; a corrupt ledger fails closed. Existing backup history is a
  floor, so an install with 3 old backups cannot add more.
- The cap is enforced at the shared engine boundary used by Desktop IPC, CLI
  `backup workspace`, CLI `backup create`, and `profile export`.
- Reservations are recorded before the archive is written and released if the
  write fails, so a crash cannot create an uncounted successful backup.
- Restore, inspect, verify, history, and list remain uncapped.
- Cloud backups are **Pro-only**. The Backups page shows the upgrade state for
  Free accounts and does not offer the upload action; the server's Cloud Files
  route independently requires `cloudEnabled`.

## 3. Consequences

- The delete-and-recreate workaround no longer yields unlimited preserved
  profiles.
- Local-first limits remain best-effort against a user who deletes the ledger;
  the product does not pretend to be tamper-proof on a machine the user owns.
- Pro is the honest path for unlimited local backups and Cloud Files backups.
