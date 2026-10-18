# KOOFR_API.md

**Status:** Implemented (Stage 29 setup surface — manual backup sync)
**Stability:** Stable; additive changes only
**Channel:** Tauri IPC (`invoke`)
**UI:** Settings → Backup sync (`KoofrCard`, optional)

---

## 1. Scope

Koofr is the user's own cloud storage: Keres talks to it over standard
WebDAV (`https://app.koofr.net/dav/Koofr`, HTTP Basic with email + app
password) and only ever touches a `Keres Backups` folder inside the user's
account. Credentials live ONLY in the OS keyring (`koofr::account`) —
verified against the live endpoint before anything is stored, so a typo can
never brick the saved account.

Honest scope: **manual backup sync** — upload `.kbackup` files, list remote
backups, download them for restore. Backups are timestamped immutable
snapshots, so sync is conflict-free by construction. There is deliberately
no auto-sync toggle and no background uploading; continuous two-way merge
remains future (Stage 29) work, and the UI says so.

The app password is a revocable token the user generates in the Koofr web
app (account menu → Preferences → App passwords) — never the Koofr login
password. Every auth error says this explicitly, because mixing them up is
the most common failure.

---

## 2. Commands

All requests/responses use camelCase; errors serialize as `KeresErrorDto`
(`KOOFR_*` codes: `Security` for auth state, `Network` for
connectivity/transfer). No sign-in or entitlement required — this is
user-owned storage plumbing, not a premium capability.

| Command            | Args                   | Returns               | Notes                                                                                                                                                                                                                                                                                                                                                                                                               |
| ------------------ | ---------------------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `koofr_status`     | —                      | `KoofrStatus`         | `{connected, email}`; keyring read only, never the password                                                                                                                                                                                                                                                                                                                                                         |
| `koofr_connect`    | `{email, appPassword}` | `KoofrStatus`         | Validates format, PROPFINDs the live root, stores in keyring only on success; records `koofr.connected` audit                                                                                                                                                                                                                                                                                                       |
| `koofr_disconnect` | —                      | `void`                | Forgets the account (idempotent); records `koofr.disconnected` audit                                                                                                                                                                                                                                                                                                                                                |
| `koofr_test`       | —                      | `KoofrTestReport`     | Reachability + remote file count                                                                                                                                                                                                                                                                                                                                                                                    |
| `koofr_list`       | —                      | `KoofrRemoteFile[]`   | `.kbackup` names only (server listings are filtered + strictly validated); missing folder = empty list; newest first                                                                                                                                                                                                                                                                                                |
| `koofr_upload`     | `{path}`               | `KoofrUploadResult`   | Local `.kbackup` → Koofr folder (MKCOL idempotent); 1 GiB cap; records `koofr.uploaded` audit                                                                                                                                                                                                                                                                                                                       |
| `koofr_backup_now` | `{encrypt, password?}` | `KoofrUploadResult`   | Fresh full-workspace backup to temp, upload, temp removed; history recorded by the backup engine. The scratch file lives under the storage temp dir and uses engine-internal staging, which bypasses the user-facing "inside the workspace" destination guard (that guard stops users backing up _into_ collected folders — not applicable to an engine-created temp file that is uploaded and deleted immediately) |
| `koofr_download`   | `{name, path}`         | `string` (local path) | Name validated against the live listing first (`KOOFR_FILE_NOT_FOUND` on typos/stale entries); atomic write; 1 GiB cap                                                                                                                                                                                                                                                                                              |

Transfer limits: 1 GiB per file in either direction (`KOOFR_TOO_LARGE`
with a narrowing hint). Timeouts: 30 s for connect/test, 10 min for
transfers. No new crates: ureq (existing) + a small local multistatus
parser (namespace-tolerant, degrades to fewer rows on unknown shapes).

---

## 3. Verification

- `cargo check` + `cargo check --tests`: clean, zero warnings.
- Unit tests (`koofr::`, hermetic fake transport): connect stores only on
  success, 401 rejected without storing, listing filters to backup names,
  missing folder lists empty, upload lands under the folder, non-backup
  files refused, download validates names + writes atomically, helpers.
- Frontend: `KoofrCard.test.tsx` (setup explainer, connect validation +
  success, upload + download flows) — all pass; full web suite green.
- Rust test _execution_ is CI-gated on this workstation (linking the lib
  test harness needs more free disk than the 60 GB box currently has —
  established Stage 28 pattern: `check`/`check --tests` locally).
