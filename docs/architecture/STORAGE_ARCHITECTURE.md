````markdown
# Keres Browser — Storage Architecture

**Version:** 1.0  
**Status:** Partially implemented (foundation, profiles, runtimes — Stage 4)  
**Date:** August 2026

> **Stage 4 status (2026-08):** managed Chromium runtimes and scratch data are
> stored under `<runtime_dir>/chromium/`:
>
> ```text
> <runtime_dir>/chromium/
> ├── versions/<version>/chrome[.exe]   (managed installs)
> └── scratch/<runtime_id>/             (throwaway user-data dir)
> ```
>
> Managed runtimes are separate from profile data; profile-bound runtimes use
> the profile's own browser-data directory (per-profile `user-data-dir`), and
> scratch directories are removed when the runtime stops. See
> `decisions/ADR-003-chromium-runtime-acquisition.md`.

> **Stage 5 status (2026-08):** Gecko mirrors the Chromium layout under
> `<runtime_dir>/gecko/`:
>
> ```text
> <runtime_dir>/gecko/
> ├── manifest.json                    (last install metadata)
> ├── downloads/<version>.<ext>        (staging download)
> ├── versions/<version>/firefox[.exe] (extracted runtime)
> └── scratch/<runtime_id>/            (throwaway Firefox profile)
> ```
>
> Profile-bound Gecko runtimes use the profile's own `browser_data_dir` as the
> Firefox profile and receive an allowlisted `user.js`; scratch directories are
> removed when the runtime stops. Gecko acquisition is Windows-only MSI
> administrative extraction (no system install; see
> `decisions/ADR-004-gecko-runtime-acquisition.md`).

> **Stage 7 status (2026-08):** each profile's browser environment is persisted
> as `environment.json` inside the profile directory:
>
> ```text
> profiles/<profile-id>/
> ├── profile.json
> ├── environment.json        (Stage 7)
> └── browser-data/
> ```
>
> `environment.json` holds the single authoritative `EnvironmentModel`
> (`schema_version` 1, `environment_id`, seed, preset, generator version, and the
> coherent browser/os/display/graphics/canvas/fonts/locale/timezone/hardware/
> media/behavior fields). It is written atomically (temp file + rename) and
> loaded through `migrate()` so a future schema version can migrate instead of
> being rejected. Environment files are never shared between profiles and are
> removed with the profile directory.

> **Stage 8 status (2026-08):** each profile's network configuration is persisted
> in `profile.json` under `network` (schema v2): `{ mode, proxy: { protocol,
> host, port, auth }, dnsMode }`. `auth` is `{ type: "none" }` or
> `{ type: "credentials", credentialId }` — the profile holds only a reference.
> The **secret itself never touches profile storage**: proxy credentials live in
> the OS keyring (`keyring` crate, `service = "com.keres.browser"`; Credential
> Manager / Keychain / Secret Service) behind the `CredentialStore` trait. A
> `credentialId` maps to a keyring entry per profile; deleting a profile also
> deletes its keyring entry via `NetworkManager::delete_profile`. Profile JSON
> and backups therefore contain no plaintext secrets.

---

## 1. Purpose

The Storage Layer manages Keres application data, profile metadata, browser state, configuration, and runtime state.

Storage must be:

- Local-first
- Reliable
- Versioned
- Isolated
- Recoverable
- Secure

---

## 2. Storage Structure

```text
Keres Data
├── config/
├── profiles/
│   └── <profile-id>/
│       ├── metadata/
│       ├── browser-data/
│       ├── extensions/
│       └── state/
├── sessions/
├── enterprise/          (Stage 18)
│   ├── org.json
│   ├── resources.json
│   ├── policies.json
│   └── audit/*.jsonl
├── agents/              (Stage 19–21)
│   ├── providers.json
│   └── <agent-id>/
│       ├── agent.json
│       ├── memory/items.json          (Stage 21 agent-scoped long-term memory,
│       │                               schema v1, admission-gated, never secrets)
│       └── executions/exec_*.json
│           executions/exec_*.trace.jsonl   (Stage 20 sanitized traces)
├── tasks/               (Stage 23 — durable work; definitions ≠ attempts)
│   └── <task-id>/
│       ├── task.json                  (TaskDefinition schema v1: goal, agent
│       │                               reference, retry policy, constraints;
│       │                               no machine-specific fields, no secrets)
│       └── attempts/att_*.json        (AttemptRecord: attempt number, pinned
│                                       task version, prompt snapshot, status,
│                                       structured failure, result summary)
├── logs/
└── cache/
```
````

---

## 3. Storage Ownership

```text
Storage Manager
├── Application Configuration
├── Profile Metadata
├── Profile State
├── Session State
└── Runtime Data
```

The Storage Manager is the only runtime component responsible for persistent application data.

Browser engines own their internal browser-data structures.

---

## 4. Profile Storage

Each profile receives a dedicated storage boundary.

```text
profiles/
├── profile-a/
├── profile-b/
└── profile-c/
```

Profile directories must never overlap.

---

## 5. Profile Metadata

Metadata may include:

```text
id
name
engine
environment
network configuration
created_at
updated_at
schema_version
```

Sensitive credentials should not be stored as ordinary metadata.

---

## 6. Browser Data

Browser engines manage their own persistent browser state, including:

- Cookies
- Local storage
- Cache
- History
- Preferences
- Sessions
- Extensions

Keres should avoid modifying engine-owned data unnecessarily.

---

## 7. Configuration

Application configuration should be separate from profile browser data.

```text
config/
├── application
├── preferences
└── runtime
```

Configuration schemas must be versioned.

---

## 8. Session State

Active runtime sessions should be tracked separately from persistent profile metadata.

```text
sessions/
├── session-a
├── session-b
└── session-c
```

Session state should be recoverable or safely discarded after abnormal termination.

---

## 9. Sensitive Data

Sensitive values include:

- Passwords
- Proxy credentials
- API keys
- Authentication tokens

Requirements:

- Never store secrets in logs.
- Avoid plaintext storage where secure platform storage is available.
- Limit access to authorized runtime components.
- Never expose secrets through normal UI or MCP responses.

### 9.1 Proxy credentials (Stage 8)

Proxy credentials are the only secrets Keres stores per-profile. They are kept in
the OS keyring, not in profile storage:

```text
profile.json  →  network.proxy.auth = { type: "credentials", credentialId }
keyring       →  com.keres.browser / credentialId → username + password
```

- `CredentialStore` (`credential_store.rs`) is the only entry point; the runtime
  never touches keyring internals directly.
- Credentials are resolved transiently at launch (`NetworkManager::resolve_proxy`)
  and embedded in engine launch material; they are never persisted to disk.
- `credential_clear` deletes the keyring entry and removes the profile reference;
  `profile_delete` does the same cleanup.
- Keyring entries are per-profile; credentials never leak across profiles.

---

## 10. Storage Access

Components should access storage through defined services.

```text
Runtime Component
       ↓
Storage API
       ↓
Storage Manager
       ↓
Filesystem / Secure Storage
```

Components should not directly manipulate unrelated profile directories.

---

## 11. Atomic Operations

Important writes should be atomic where practical.

For example:

```text
Write Temporary Data
        ↓
Validate
        ↓
Atomic Replace
```

A failed write must not leave the application with corrupted metadata.

---

## 12. Schema Versioning

Persistent schemas must include version information.

```text
Schema v1
   ↓
Migration
   ↓
Schema v2
```

Migrations must be:

- Explicit
- Tested
- Recoverable where possible
- Backward-aware where practical

---

## 13. Backup and Recovery

Implemented (Stage 30, ADR-036, `api/BACKUP_API.md`).

Two user-owned formats, one engine (`src-tauri/src/backup/`, shared by IPC
`backup_create/inspect/verify/restore/history` and `keres backup`):

```text
.kprofile   one profiles/<id>/ tree + manifest.json + integrity.json
            (per-file SHA-256 ledger, verified on restore when present)
.kbackup    workspace snapshot: manifest.json + workspace/{profiles, agents,
            tasks, config, enterprise, opt-in recordings}
            optional per-file password encryption (Argon2id → AES-256-GCM)
```

Backup operations must clearly distinguish:

```text
Profile Configuration
Browser Data
Sensitive Credentials   (keyring-only references; never archive contents)
```

Restoration must not overwrite unrelated profiles.

---

## 14. Deletion

Deleting a profile must remove its Keres-managed data after confirmation.

```text
Delete Profile
      ↓
Stop Session
      ↓
Remove Profile Data
      ↓
Remove Metadata
      ↓
Confirm Completion
```

Deletion of one profile must never affect another.

---

## 15. Corruption Handling

If storage is invalid or corrupted:

```text
Storage Error
     ↓
Detect
     ↓
Prevent Unsafe Write
     ↓
Attempt Recovery
     ↓
Notify User
```

Keres must never silently overwrite corrupted data.

---

## 16. Performance

Storage operations should:

- Avoid unnecessary disk scans.
- Minimize repeated writes.
- Avoid blocking the UI.
- Cache appropriate metadata.
- Keep large browser data outside application metadata.

---

## 17. Privacy

Storage follows `PRIVACY.md`.

Core profile data remains local unless the user explicitly chooses an operation that transfers it.

---

## 18. Storage Goal

> **Keres storage should keep profiles independent, persistent, recoverable, and private without making browser data management visible or complicated to normal users.**
