# BACKUP_API.md

**Status:** Implemented (Stage 30 — ADR-036)
**Stability:** Stable; additive changes only
**Channel:** Tauri IPC (`invoke`) + headless CLI (`keres backup`)
**ADR:** ADR-036

---

## 1. Scope

Workspace backup & restore gives users reliable ownership and recovery of
their Keres workspace without Keres ever storing the backup centrally
(STAGES.md Stage 30). One `.kbackup` file preserves profiles, agents, tasks
(with schedules), application configuration, and enterprise policy documents.
Single-profile `.kprofile` files (Stage 28) keep working unchanged, now with
per-file integrity ledgers.

Principle: **backup is controlled by the user, not Keres.** Destinations are
local disk, external drives, or any user-selected path — never the Keres
backend (data-ownership model). Backup is not synchronization: sync keeps
devices aligned; backup preserves recoverable historical state.

Secrets never enter an archive: profile JSON carries only `credentialId`
references, provider/connector keys and the entitlement seal stay in the OS
keyring. Restore reports credential references as `needsReauth`.

---

## 2. Archive format (`.kbackup` v1)

A zip with forward-slash paths:

```text
manifest.json                        plaintext: format, version, scope,
                                     per-file SHA-256, KDF params, keyring refs
workspace/profiles/<id>/...          profile dirs (caches, locks, logs skipped)
workspace/agents/...                 definitions, memory, executions, providers.json
workspace/tasks/...                  definitions, attempts, deliveries
workspace/config/config.json         application configuration
workspace/enterprise/*.json          org.json, resources.json, policies.json
workspace/recordings/...             opt-in only (large, regenerable)
```

`manifest.json` stays plaintext even for encrypted backups so `inspect` and
`verify` work without the password; encryption protects file _contents_
(per-file AES-256-GCM, one Argon2id salt per backup, unique nonce per file —
the vault construction from Stage 29). Hashes cover ciphertext, so tampering
is detected before any password is asked. Unknown versions fail closed with
`BACKUP_VERSION_UNSUPPORTED`. Safety limits: 100k files, 1 GiB per file,
4 GiB total (`BACKUP_TOO_LARGE` with a narrowing hint).

Excluded by design: browser caches (`Cache`, `Code Cache`, `GPUCache`,
`ShaderCache`, `Crashpad`), locks/sockets/temp/logs, `enterprise/audit/*.jsonl`
(append-only local log), live runtime state. Creation refuses profiles with
an active runtime (`PROFILE_ACTIVE` — stop first, torn browser state is not
backed up). Destinations inside the live workspace are refused
(`BACKUP_DESTINATION_INVALID`).

---

## 3. IPC commands

All requests/responses use camelCase; errors serialize as `KeresErrorDto`
(`BACKUP_*` / `RESTORE_*` codes, category `STORAGE`). Recovery is ungated:
no sign-in, no Pro entitlement — paywalling recovery would violate
local-first. (The CLI surface itself stays Pro-gated via `require_cli`.)

| Command                  | Args                   | Returns                | Notes                                                                                                                                                                                          |
| ------------------------ | ---------------------- | ---------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `backup_create`          | `BackupCreateRequest`  | `BackupHistoryEntry`   | Refuses live profiles; records history + `backup.created` audit                                                                                                                                |
| `backup_inspect`         | `path`                 | `InspectReport`        | No password needed; profiles, scopes, sizes, warnings                                                                                                                                          |
| `backup_verify`          | `path`                 | `VerifyReport`         | Recomputes every hash; `valid` + `failures`                                                                                                                                                    |
| `backup_restore`         | `BackupRestoreRequest` | `RestoreReport`        | Staging-first; conflicts skip unless `replace`; validates restored profiles via `profiles.get` with rollback; records `backup.restored` audit                                                  |
| `backup_history`         | —                      | `BackupHistoryEntry[]` | Local `<data>/backups/history.json`, last 200, metadata only                                                                                                                                   |
| `backup_peek`            | `path`                 | `BackupPeek`           | Format + headline fields only (no extraction); routes workspace vs single-profile flows                                                                                                        |
| `backup_restore_profile` | `{path, name?}`        | `SingleRestoreReport`  | One `.kprofile` via the shared single engine (staging, ledger, vault check, manager validation + rollback, adoption); existing target is a hard error; records `backup.restored_profile` audit |

`BackupCreateRequest`: `profileIds?` (empty = all), `includeAgents/tasks/config/enterprise` (default true), `includeRecordings` (default false), `outputPath`, `encrypt`, `password?` (memory-only, never logged).

`BackupRestoreRequest`: `path`, `only[]` / `exclude[]` (`kind:id` selectors: `profile:abc`, `tasks`, `config`, …), `replace` (frontend must confirm first), `renameProfileTo?` (exactly one selected profile is remapped to a fresh id with the new display name), `password?`.

Restore conflicts never overwrite silently: existing items are skipped and
listed in `skippedExisting` unless `replace` is set, in which case each
replaced item gets a restore-point copy first and any failure rolls back.
`needsReauth` names credential references to re-enter after restore.

Definition files are BOM-tolerant on both sides: backup and restore accept
exactly what the live stores accept (a UTF-8 BOM from an editor no longer
fails restore with a misleading "is invalid"). Creation additionally
pre-validates every collected profile/task/agent definition (parseable JSON,
embedded id matches its folder) and fails fast with `BACKUP_CORRUPTED`
naming the damaged item and its folder — a backup that could never restore
is never written.

---

## 4. CLI

```text
keres backup create --profile NAME [--output FILE]          single profile (.kprofile)
keres backup workspace [--profiles A,B] [--no-agents] [--no-tasks]
  [--no-config] [--no-enterprise] [--include-recordings]
  [--output FILE] [--encrypt]                               full workspace (.kbackup)
keres backup restore FILE [--as NAME] [--only kind:id,…]
  [--exclude kind:id,…] [--replace]                         auto-detects format
keres backup inspect FILE | verify FILE | history | list [--dir DIR]
```

Passwords arrive via stdin prompt or `KERES_BACKUP_PASSWORD` — never a flag,
never logs. `--dry-run` prints the plan without mutating. `--replace` asks
first unless `--yes`. Exit codes follow the stable map (corruption → general
error, bad selectors → validation).

Two parser repairs shipped with this stage: `--output FILE` file
destinations pass through the lexer instead of erroring (previously
`profile export --output f.kprofile` and `backup create --output f.kprofile`
were unusable — the global `--output json|table` swallowed the flag), and
`backup inspect` matches before the global `inspect → get` action alias.

---

## 5. `.kprofile` integrity (additive, forward-compatible)

Exports now write `integrity.json` (SHA-256 per archived file, streamed so
large browser-data files never sit fully in memory) and set
`"integrity": true` in the manifest. Restores verify every hash when the
flag is present; v1/v2 files without a ledger stay restorable. Older Keres
builds skip the unknown entry, so new files remain readable backwards.

---

## 6. Verification

- `cargo check` + `cargo check --tests`: clean, zero warnings.
- Unit tests (`backup::`): round-trips (plain + encrypted), live-profile
  refusal, destination guards, conflict skip/replace with rollback,
  selective restore + rename, tamper rejection without touching live data,
  selector parsing, KDF indistinguishability, BOM-prefixed agent round-trip,
  damaged-definition fail-fast, internal temp staging — 16 passed.
- CLI parser tests: workspace flags, restore selectors, inspect/verify/
  history actions — 3 added, all pass.
- Full lib suite: 1523 passed; 2 failures are pre-existing on untouched
  paths (`ENGINE_STARTUP_FAILED` exit mapping, `task rm` alias).
- Pre-existing clippy deny error in `human/playback.rs` (`never_loop`)
  untouched; no new clippy warnings from Stage 30 code.
