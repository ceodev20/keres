# ADR-062 — Koofr Removal and Cloud Files Backups

**Status:** Accepted
**Date:** November 2026
**Amends:** ADR-036 (backup destinations), ADR-038 (Pro sync leg), ADR-039 (Koofr gate)
**Related:** ADR-060 (managed cloud execution), `stages/STAGES.md` Stage 29,
`docs/PRODUCT.md` §18, `docs/CLI.md` backup section

---

## 1. Context

Koofr provided user-controlled off-device backup through a WebDAV account.
In practice it added a second account and app-password flow, transport-specific
failure modes (MKCOL/PROPFIND status handling, 405 on existing folders), and
ongoing support burden. Cloud Files already exists as part of Keres Cloud with
a quota the user can see, and the Backups page already produces ordinary
`.kbackup` files.

Keeping two off-device paths also meant two credential stores and two sets of
error messages for a single user goal: "keep a copy of my workspace off this
machine."

## 2. Decision

Remove the Koofr integration entirely:

- Delete the Koofr service, Rust module, IPC commands, CLI commands, docs,
  guide assets, and Settings UI.
- Delete stored Koofr credentials (`koofr::account`) from the OS keyring at
  Desktop and CLI startup. Cleanup is best-effort, idempotent, and never logs
  the secret.
- Remove Koofr from pricing and stage descriptions.

Replace off-device backup with explicit Cloud Files upload/download:

- The Backups page uploads a user-selected `.kbackup` file to the `backups`
  folder in Cloud Files.
- It lists remote backups and downloads one to a user-selected location.
- Restore continues through the existing backup engine.
- Keres never uploads or syncs workspace data automatically.
- Cloud Files quota applies; quota errors name Cloud Files.
- The capability is Pro-gated like other Cloud Files use.

Existing Koofr users keep any local `.kbackup` files they already downloaded.
They can upload those files to Cloud Files, or keep using local backup
destinations. No automatic migration of Koofr-hosted files is attempted
because Keres no longer holds Koofr credentials.

## 3. Consequences

- One off-device path, one quota, one set of errors.
- Backup remains opt-in and manual; there is no background sync.
- Cloud Files availability and quota become prerequisites for cloud backups.
- The architecture keeps the backup engine independent of the destination, so
  another destination can be added later without reintroducing a sync engine.
- ADR-036's "user controls the destination" principle still holds: the user
  chooses whether and when to upload.

## 4. Non-goals

- Automatic cross-device synchronization.
- A generic third-party storage provider framework.
- Migrating existing Koofr-hosted backups.
