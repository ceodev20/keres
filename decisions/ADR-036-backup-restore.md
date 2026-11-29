# ADR-036: Workspace Backup & Restore

**Status:** Accepted
**Date:** September 2026
**Stage:** 30
**Supersedes:** none
**Amended by:** ADR-062 (Koofr destination removed; Cloud Files backups replace it)
**Related:** ADR-002 (profile system), ADR-008 (credential storage),
ADR-031 (auth/licensing), `stages/STAGES.md` Stage 30,
`docs/profile/PROFILE_PORTABILITY.md`, `api/BACKUP_API.md`

## Context

Stages 19–28 built the agent platform, durable tasks, licensing, and the CLI,
but the user still has no reliable recovery story: the only export path is
the single-profile `.kprofile` from Stage 28 (no integrity hashes, no
encryption, no history, no workspace scope). STAGES.md Stage 30 requires
backup creation, format, manifest, versioning, integrity, encryption,
destinations, history, full + selective restore, corruption detection, and
restore validation — with the hard boundary that Keres never stores backups
centrally and backup stays distinct from (not-yet-built) Stage 29 sync.

## Decisions

### D1 — New `.kbackup` workspace format; `.kprofile` stays single-profile

`src-tauri/src/backup/` (manager, model, crypto, password, errors) owns a
filesystem-level engine both IPC (`commands/backup.rs`) and the headless CLI
call directly — one engine, one format, one history, mirroring the Stage 28
"one runtime, two interfaces" split. `.kprofile` is hardened additively
(`integrity.json` + manifest flag; old builds skip the unknown entry, old
files restore without checks) rather than version-bumped, so nothing breaks.

### D2 — Plaintext manifest, per-file authenticated encryption

The manifest stays plaintext so `inspect`/`verify` never need the password;
contents are encrypted per file (Argon2id → AES-256-GCM, one salt per
backup, unique nonce per file — the exact Stage 29 vault construction, no
new crypto). Hashes cover ciphertext: tampering is caught pre-password, and
wrong-password vs tampering stay indistinguishable (`BACKUP_DECRYPT_FAILED`).
Passwords arrive via stdin/`KERES_BACKUP_PASSWORD` only — no flags, no logs.

### D3 — Secrets travel by reference or not at all

Keyring material (proxy credentials, provider keys, connector keys,
entitlement seal) never enters an archive. Profile JSON keeps `credentialId`
references; collection sweeps them into `manifest.keyring_refs`, and restore
reports them as `needsReauth`. Audit logs stay machine-local. History
(`<data>/backups/history.json`, last 200) is metadata only.

### D4 — Staging-first restore with skip-by-default conflicts

Extraction always lands in `temp/` staging with zip-slip, size, and count
guards; live data is touched only after structural validation (definition
JSON parses, embedded ids match directories). Existing items are skipped
(`skippedExisting`) unless `--replace`/`replace` is set with explicit
confirmation, in which case restore-point copies enable rollback. `--as`
remaps exactly one profile to a fresh id (metadata patched: id, name,
timestamps). Restored profiles are additionally validated through
`profiles.get` with removal-on-failure, mirroring the `.kprofile` contract.

### D5 — Recovery is ungated core, not premium

IPC backup commands require no entitlement: paywalling disaster recovery
would violate local-first. The CLI surface stays Pro-gated through the
existing `require_cli` (CLI access is the premium capability, not the
backup itself). Frontend `replace` restores must confirm first; creation
refuses live profiles (`PROFILE_ACTIVE`) and in-workspace destinations.

### D6 — Two parser repairs ride along (documented, minimal)

`--output FILE` destinations now pass through the lexer (the global
`--output json|table` previously made documented `export --output` /
`create --output` invocations unusable), and `backup inspect` matches before
the global `inspect → get` alias. Both are required for the Stage 30 CLI to
work as documented; behavior for `--output json|table` is unchanged.

## Consequences

- Users own recovery: local disk, external drives, or their Koofr folder
  (user-pointed, no sync code dependency).
- Stage 29 sync (when built) reuses the manifest/integrity vocabulary; the
  `.kbackup` format is already a syncable artifact shape.
- Recordings travel only opt-in (size); browser caches/locks/logs never do.
- Pre-existing failures noted, not introduced: `task rm` alias,
  `ENGINE_STARTUP_FAILED` exit mapping, clippy `never_loop` in
  `human/playback.rs`.
