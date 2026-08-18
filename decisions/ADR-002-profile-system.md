# ADR-002 — Profile System

- **Status:** Accepted
- **Date:** August 2026
- **Stage:** Stage 3 — Profile System

---

## Context

Keres needs a persistent profile model: users create isolated browser
environments that keep their own browser data, engine preference, environment
choice, and network mode. The runtime layer (Stage 2) already provides engine-
neutral runtime management, but profiles must own their configuration and bind
to at most one active runtime. We need to define how profiles are stored, how
their status is derived, how concurrent access is prevented, and how the
frontend observes profile state.

## Decisions

### 1. Per-profile JSON metadata on disk

Each profile is a directory under `<data_dir>/profiles/<id>/` containing
`metadata/profile.json` plus empty `browser-data/`, `extensions/`, and `state/`
subdirectories. Metadata is the single authoritative profile representation
(`ProfileMetadata`, versioned, schema-version migration hook). The JSON file is
written atomically via the shared `storage::atomic_write` helper so an
interrupted write never corrupts the previous metadata. No database is
introduced this stage; filesystem scanning gives an ordered, isolated, and
crash-safe profile index without a new dependency.

### 2. Profile IDs are opaque, generated, and validated

IDs use the `profile_<millis>_<counter>` scheme and are matched against a
strict `[a-z0-9_]` charset. This makes path traversal structurally impossible:
profile IDs are never derived from user input. Names are free-form labels
(validated length/charset) and are never used as identifiers.

### 3. Status is derived from the runtime registry, not persisted

A profile's `status` and `runtime_id` are computed by asking the
`RuntimeManager` which active runtime is bound to the profile. Metadata stores
only persistent facts (engine, environment, network, startup URL, headless,
timestamps). This avoids a second source of truth for liveness and lets the
Runtime layer (the authoritative owner of process state) drive status.

### 4. Profile ↔ runtime binding is validated

`runtime_create` rejects an unknown `profile_id` with `PROFILE_NOT_FOUND`.
Runtime bindings are one profile ↔ at most one active runtime; a second runtime
for the same profile is rejected. `profile_launch` resolves the profile's
engine preference (`automatic` → first registered provider) and otherwise
delegates to the Runtime layer. A debug-only `DummyProvider` (Stage 2, ADR-001)
serves Chromium requests; release builds without an engine provider fail with a
structured `ENGINE_PROVIDER_NOT_FOUND` until the engine stage lands.

### 5. Operations serialize per profile via a mutex map

A per-profile lock map guarantees that create/update/delete/launch/stop on the
same profile are serialized, and that delete is refused while the profile's
runtime is active unless the caller explicitly forces shutdown. This prevents
two processes corrupting the same browser data directory.

### 6. Engine-neutral profile events on `profile://event`

An in-process `EventBus` publishes `ProfileCreated/Updated/Deleted/Launched/
Stopped/Locked/Unlocked`; the Tauri layer re-emits them on the `profile://event`
channel. Payloads contain only profile IDs (and the bound runtime ID) — never
cookies, tokens, or page data. The frontend reacts by reloading the profile
list.

### 7. Structured profile errors

Profile failures map to stable codes under a `Profile` error category:
`PROFILE_NOT_FOUND`, `PROFILE_ACTIVE`, `PROFILE_LOCKED`, `PROFILE_DATA_MISSING`,
`PROFILE_DATA_CORRUPTED`, `INVALID_PROFILE`, plus forward contracts
`INVALID_ENGINE` / `INVALID_NETWORK` for later stages. Corrupt or missing
browser data is surfaced as an explicit error state on the descriptor, never
silently repaired.

## Consequences

- **Positive:** profiles are portable, human-inspectable JSON; isolation is
  enforced by directory ownership and validated IDs; the UI has a single
  status source (the runtime registry); the storage shape matches
  `architecture/STORAGE_ARCHITECTURE.md`.
- **Trade-off:** filesystem scanning is a simple index; very large profile
  counts will need a real index in a later storage stage.
- **Future work:** real engine providers (engine stages), network mode
  enforcement before launch (network stage), fingerprint/environment
  implementation, profile duplication/export/import/backup, permission gates
  for MCP access.

## References

- `AGENTS.md` §9-10 (isolation/profile model), §12 (process ownership), §15
  (IPC), §42 (backward compatibility), §34 (ADRs).
- `stages/stage3.md`, `architecture/PROFILE_ARCHITECTURE.md`,
  `architecture/STORAGE_ARCHITECTURE.md`, `api/PROFILE_API.md`.
- `decisions/ADR-001-runtime-architecture.md` (Stage 2 runtime dependency).
- Implementation: `src-tauri/src/profile/`, `src-tauri/src/commands/profile.rs`,
  `src/pages/Profiles.tsx`, `src/stores/profileStore.ts`, `src/services/profile.ts`.
