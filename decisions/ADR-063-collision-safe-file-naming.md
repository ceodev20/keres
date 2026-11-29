# ADR-063 — Collision-Safe File Naming

**Status:** Accepted
**Date:** November 2026
**Amends:** ADR-036 (backup/file ergonomics only)
**Related:** Files page, agent workspace tools, Cloud Files, CLI/SDK cloud files

---

## 1. Context

A user or an AI agent can create, copy, move, upload, or rename a file to a name
that already exists. Rejecting the operation creates friction; silently
overwriting destroys data. Both behaviors were present in different surfaces
(local copy/move refused, staging used `_2`, Cloud Files refused).

## 2. Decision

Every surface uses one deterministic policy:

```text
report.txt  ->  report (1).txt  ->  report (2).txt
docs        ->  docs (1)        ->  docs (2)
```

- The extension is preserved for files (`.env` keeps its leading-dot stem).
- A folder name with dots keeps them (`v1.2` -> `v1.2 (1)`).
- An existing numeric suffix continues (`report (2).txt` -> `report (3).txt`).
- Nothing is silently overwritten. `overwrite: true` remains an explicit
  caller opt-in where the API offers it.
- The operation returns the actual path/name so callers (and models) can
  reference what was written.

Applies to local rename/copy/move/write/upload, human recording staging,
agent `write_file`/`write_table`, and Cloud Files upload/folder/copy/move.

## 3. Consequences

- No data loss from name collisions and no error-driven friction.
- A model that retries a write gets a versioned artifact instead of a silent
  overwrite; the tool result names the real path.
- Two files with the same display name can coexist; the UI shows the versioned
  names exactly as stored.
- Cleanup remains the user's action; Keres does not auto-delete old versions.
