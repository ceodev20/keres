````markdown
# Stage 3 — Profile System

**Status:** Implemented
**Last Updated:** August 2026
**Companion docs:** `docs/MEMORY.md`, `api/PROFILE_API.md`, `architecture/PROFILE_ARCHITECTURE.md`, `architecture/STORAGE_ARCHITECTURE.md`, `docs/ERROR_HANDLING.md`, `docs/TESTING.md`, `decisions/ADR-002-profile-system.md`

---

## Objective

Make profiles real: persistent, isolated browser environments that can be created,
configured, listed, updated, deleted, and bound to a single runtime — while remaining
engine-neutral and keeping process/filesystem responsibility out of React.

> **A profile is the boundary between browser identities.** (PROFILE_API §2)

The profile layer never knows what an engine does. It only knows: "this profile
exists", "which engine it prefers", "it is stopped / running", "it is locked".

---

## Pinned Technology Decisions (Stage 3)

| Area                  | Choice                                                                 |
| --------------------- | ---------------------------------------------------------------------- |
| Metadata storage      | Per-profile JSON `profiles/<id>/metadata/profile.json`, atomic writes   |
| Metadata serialization| `serde_json` (already in tree), `schemaVersion: 1`, camelCase DTOs      |
| Profile ID            | `profile_<millis>_<counter>` (reuses `runtime/id.rs` pattern)           |
| Profile enumeration   | Directory scan of the `profiles/` root; corrupt entries reported individually |
| Profile state         | Persistent metadata + live status derived from the Runtime registry     |
| Engine selection      | `chromium \| gecko \| automatic`; `automatic` resolves at launch        |
| Environment           | Stored as data only (`standard` default); application deferred to engine/fingerprint stages |
| Network               | `network.mode: direct \| proxy` stored + validated; no proxy implementation (Stage 8) |
| Profile locking       | In-memory: one active runtime per profile; update/delete refused while active unless `force` |
| Events                | `profile://event` channel (mirrors `runtime://event`)                   |
| Runtime binding       | `runtime_create` rejects unknown `profile_id`; one runtime per profile  |
| Frontend              | Profiles page + store + service + nav (mirrors Runtimes pattern)        |

### Dependency Policy (unchanged)

No new dependencies were added in Stage 3. Profile persistence uses `serde_json`
plus small filesystem helpers (atomic temp-file + rename), consistent with the
Stage 1 config manager. Browser data directories are created empty; engines own
their contents from Stage 4 onward.

---

## Data Model — `profile/model.rs`

```text
ProfileMetadata (persisted, schemaVersion: 1)
├── schema_version
├── id                          # profile_<millis>_<counter>, immutable
├── name                        # user-facing label, duplicates allowed
├── engine                      # chromium | gecko | automatic
├── environment                 # standard | private | automation | developer | custom
├── network                     # { mode: direct | proxy }
├── startup_url                 # Option<String> (http/https only)
├── headless                    # bool
├── created_at_ms
└── updated_at_ms

ProfileDescriptor (IPC-safe = metadata + live runtime state)
├── id, name, engine, environment, network, startup_url, headless
├── status                      # STOPPED|STARTING|RUNNING|STOPPING|CRASHED|ERROR
├── runtime_id                  # Option<String>, from the runtime registry
├── data_dir                    # diagnostics only (never secrets)
├── created_at_ms
└── updated_at_ms
```

`migrate()` mirrors the config manager: accepts the current schema version and
rejects unknown/older versions instead of silently rewriting profile data.

### Profile Storage Layout — `profile/repository.rs`

```text
profiles/
└── <profile-id>/
    ├── metadata/profile.json
    ├── browser-data/           # created empty; engines own this (Stage 4+)
    ├── extensions/             # created empty
    └── state/                  # created empty (future sessions/state)
```

Layout matches `architecture/STORAGE_ARCHITECTURE.md` §2. Profile directories never
overlap. Directory names come only from generated profile IDs; an ID charset check
(`[a-z0-9_]`) makes path traversal impossible.

---

## Profile Manager — `profile/manager.rs`

Central service owning profile metadata and lifecycle. It does **not** control
browser processes directly — it delegates to the `RuntimeManager`.

```text
create(name, engine?, environment?, network?, startup_url?, headless?)
get(id) / list()
update(id, request)               # refused while an active runtime exists
delete(id, force: bool)           # active && !force → PROFILE_ACTIVE; force → stop runtime first
launch(id)                        # validate → resolve engine (automatic → first provider)
                                  # → PROFILE_LOCKED if already active → runtime create + start
stop(id)                          # find the runtime bound to the profile → runtime stop
exists(id)                        # used by runtime binding validation
```

Dependency is one-way: profile → runtime. `RuntimeManager` gains two small
engine-neutral helpers (`profile_has_active_runtime`, `find_active_runtime_for_profile`)
used by the profile manager and the `runtime_create` command validation.

---

## Implemented Deliverables

### 1. Profile Identity — `profile/model.rs` + `runtime/id.rs`

```text
profile_<millis>_<counter>
```

Stable for the profile lifetime, independent of OS state, safe to expose through
APIs and to use as a directory name.

### 2. Profile Metadata — `profile/model.rs`

Versioned JSON metadata with safe defaults: `engine: automatic`,
`environment: standard`, `network.mode: direct`, `headless: false`.
Only non-sensitive configuration is stored — never cookies, tokens, or credentials.

### 3. Profile Storage — `profile/repository.rs`

- Creates the documented directory layout on profile creation.
- Atomic metadata writes (temp file + rename); a failed write never corrupts the profile.
- Corrupt metadata is reported as `PROFILE_DATA_CORRUPTED`, never silently overwritten.
- Missing `browser-data/` is reported as `PROFILE_DATA_MISSING`.
- Deletion removes the entire profile directory without touching other profiles.

### 4. Profile Configuration — `profile/validation.rs`

- Name: non-empty, trimmed, ≤ 64 chars, no control characters; duplicates allowed.
- Engine: `chromium | gecko | automatic`.
- Environment: `standard | private | automation | developer | custom`.
- Network: `direct | proxy` (proxy application deferred to Stage 8).
- Startup URL: `http://` / `https://` only.

### 5. Profile → Runtime Relationship — `profile/manager.rs`

```text
Profile
   ↓
Validate Profile
   ↓
Resolve Engine (automatic → first available provider)
   ↓
RuntimeManager.create_runtime(engine, profile_id, ...)
   ↓
RuntimeManager.start_runtime(runtime_id)
```

One active runtime per profile (enforced by the registry). Stopping a profile
delegates to the runtime manager; the profile never touches processes itself.

### 6. Profile → Engine Selection — `profile/model.rs` + `profile/manager.rs`

Profiles store `chromium`, `gecko`, or `automatic`. `automatic` is resolved to the
first provider registered for a supported engine at launch time. In debug builds
this is the `DummyProvider`; in release builds it correctly fails with
`ENGINE_PROVIDER_NOT_FOUND` until real engines exist (Stage 4+).

### 7. Profile → Network Configuration — `profile/model.rs`

Profiles store and validate a network mode. `direct` is the default. `proxy` is
representable at the data level; proxy implementation and application belong to
Stage 8. No half-implemented proxy behavior is presented as working.

### 8. Profile Locking — `profile/manager.rs` + `runtime/registry.rs`

A profile is considered locked while it has a non-terminal runtime. This prevents
two processes from corrupting the same browser data (Stage 4 will enforce this at
the provider level too). `update`/`delete` return `PROFILE_ACTIVE` while locked;
`delete(force)` stops the runtime before removing profile data. `launch` on an
already-active profile returns `PROFILE_LOCKED`.

### 9. Profile API — `commands/profile.rs`

Typed Tauri commands (all validate input, return structured errors):

```text
profile_create / profile_get / profile_list / profile_update
profile_delete / profile_launch / profile_stop
```

Frontend communicates through these commands via `src/services/profile.ts`.

### 10. Profile Events — `profile/events.rs` + `lib.rs`

```text
PROFILE_CREATED / PROFILE_UPDATED / PROFILE_DELETED
PROFILE_LAUNCHED / PROFILE_STOPPED
PROFILE_LOCKED / PROFILE_UNLOCKED
```

A `ProfileEventBus` mirrors the runtime `EventBus`; the Tauri layer re-emits on the
`profile://event` channel. Payloads contain only profile IDs and engine-neutral
fields — never sensitive data.

### 11. Runtime Binding Validation — `commands/runtime.rs`

`runtime_create` with a `profile_id` now validates that the profile exists via the
`ProfileManager`; unknown profiles fail with `PROFILE_NOT_FOUND`. The Runtimes page
profile field becomes a selector of existing profiles. Temporary profile-less
runtimes remain available for development/testing.

### 12. Frontend — `src/pages/Profiles.tsx`

Profiles page: create form (name, engine, environment, optional start page,
headless), profile list with status badges, launch/stop, edit, delete with
confirmation, and error banner. Zustand store (`src/stores/profileStore.ts`)
subscribes to `profile://event` and `runtime://event` so status stays coherent
with actions performed on the Runtimes page.

---

## Architecture

```text
                    Keres
                      │
                      ↓
              Profile Manager
                      │
          ┌───────────┼───────────┐
          ↓           ↓           ↓
     Repository   Validation   Profile Events
          │
          ↓
      profiles/<id>/ (metadata / browser-data / extensions / state)
                      │
                      ↓
               Runtime Manager
                      │
          ┌───────────┴───────────┐
          ↓                       ↓
     Runtime Registry        Runtime Provider
```

Frontend:

```text
React (Profiles page)
   ↓
Tauri command (profile_*)
   ↓
Profile Manager
   ↓
Repository / Runtime Manager
```

---

## Error Surface (Stage 3)

New error category: `Profile` (mirrored in `src/types/index.ts`).

| Code                       | Recoverable |
| -------------------------- | ----------- |
| `PROFILE_NOT_FOUND`        | yes         |
| `PROFILE_ACTIVE`           | yes         |
| `PROFILE_LOCKED`           | yes         |
| `PROFILE_DATA_MISSING`     | yes         |
| `PROFILE_DATA_CORRUPTED`   | yes         |
| `INVALID_PROFILE`          | yes         |
| `INVALID_ENGINE`           | yes         |
| `INVALID_NETWORK`          | yes         |

Reused: `STORAGE_ERROR`, `IPC_INVALID_ARGUMENT`, `ENGINE_PROVIDER_NOT_FOUND`,
runtime codes for launch/stop delegation.

---

## Security Notes (Stage 3)

- Profile IDs are generated internally and validated against `[a-z0-9_]`;
  user input never becomes a filesystem path.
- Profile metadata stores configuration only — never passwords, cookies, tokens,
  proxy credentials, or browsing data.
- Deletion is explicit and guarded; a running profile cannot be deleted without
  an explicit forced shutdown.
- IPC commands validate every input and return structured errors.
- The profile layer contains no engine-specific code; binding to providers remains
  the runtime's responsibility.
- Event payloads contain only profile IDs and engine-neutral state.

---

## Testing

- **Rust:** unit tests across model/migrate, validation, repository (directory
  layout, atomic round-trip, corrupt metadata, missing browser-data, scan sorting,
  deletion), manager CRUD, locking (update/delete while active, force delete,
  double launch), lifecycle with `DummyProvider` (launch binds a runtime, stop
  unbinds, automatic engine resolution), events, and error codes.
- **TypeScript:** store and page tests for the Profiles page (render, create,
  launch/stop, delete confirmation, error banner) plus runtime binding selector
  changes on the Runtimes page.
- Verified locally: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, `npm run lint`, `npm run typecheck`, `npm run format:check`,
  `npm test`, `npm run build`, and `cargo check --release`.

---

## Milestone Status

| Milestone | Content                                             | Status |
| --------- | --------------------------------------------------- | ------ |
| M1        | Profile model, identity, validation, error codes    | Done   |
| M2        | Repository (layout, metadata.json, scan, delete)    | Done   |
| M3        | ProfileManager CRUD + locking + events              | Done   |
| M4        | Lifecycle (launch/stop) + runtime binding validation| Done   |
| M5        | IPC commands + AppState wiring                      | Done   |
| M6        | Frontend Profiles page + store + Runtimes selector  | Done   |
| M7        | Tests, documentation, ADR, memory                   | Done   |

---

## Exit Criteria

Stage 3 is complete when (all verified):

- [x] Users can create unlimited local profiles (no artificial cap).
- [x] Profiles have isolated, persistent browser-data directories.
- [x] Multiple profiles can run independently (each bound to its own runtime).
- [x] Profile metadata survives application restarts.
- [x] Engine selection is stored per profile and `automatic` resolution works.
- [x] Network configuration is stored and validated per profile.
- [x] Profile CRUD works through typed IPC commands.
- [x] Profile locking prevents update/delete while a runtime is active.
- [x] `runtime_create` rejects unknown profiles; one runtime per profile is enforced.
- [x] Profile events are emitted on the `profile://event` channel.
- [x] Tests pass; lint/format/typecheck/build are clean (debug + release).
- [x] No engine-specific assumptions exist in the profile layer.

---

## Non-Goals

Stage 3 does **not** implement: real browser data creation or management (Stages
4-5), network proxy application (Stage 8), fingerprint/environment application
(Stage 7), sessions (Stage 9), automation (Stage 10), MCP (Stage 11), or profile
duplication/export/import/search/pagination/bulk operations/tags (later profile
and UX stages). Those remain PROFILE_API forward contracts.

---

## Risks & Notes

- **Release launch behavior:** in release builds no engine provider exists until
  Stage 4, so `profile_launch` returns `ENGINE_PROVIDER_NOT_FOUND`. This is
  correct and documented; debug builds exercise real lifecycle via `DummyProvider`.
- **Enumeration:** listing scans the `profiles/` root. This is simple and robust at
  this scale; a catalog/index (and search/pagination) is deferred until profiles
  are large or the UI needs it.
- **Atomic writes:** profile metadata uses the same temp-file + rename approach as
  the config manager, keeping failed writes safe.
- **Locking is in-memory:** the app is single-instance and the profile manager is
  the single authority, so an in-memory lock derived from the runtime registry is
  sufficient. Persistent/process-level locking may be revisited with real engines.
- **PROFILE_API.md:** the file remains a forward contract; Stage 3 implements its
  CRUD/storage/configuration sections (status note added at the top).
````