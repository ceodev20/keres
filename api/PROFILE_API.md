````markdown
# Keres Browser — PROFILE_API

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

> **Stage 3 status (2026-08):** the core subset below is implemented end-to-end
> (Rust + React): create / get / list / update / delete / launch / stop,
> per-profile JSON metadata, derived status via the runtime registry,
> `profile://event` events, and structured `PROFILE_*` errors. Not yet
> implemented (later stages): fingerprint configuration, proxy credentials,
> duplication, export/import/backup, search/tags/pagination, permissions.
> See `stages/stage3.md` and `decisions/ADR-002-profile-system.md`.

---

## 1. Purpose

PROFILE_API.md defines the API for creating, managing, launching, and isolating Keres browser profiles.

A profile represents one persistent browser identity and its associated configuration.

---

## 2. Core Principle

> A profile is the boundary between browser identities.

Each profile owns its own:

- Browser data
- Cookies
- Storage
- Extensions
- Engine selection
- Network configuration
- Fingerprint configuration
- Runtime preferences

---

## 3. Architecture

```text
UI / MCP / API
      ↓
Profile API
      ↓
Profile Manager
      ↓
Profile Storage
      ↓
Profile
      ↓
Runtime API
      ↓
Chromium / Gecko
```
````

---

## 4. Profile Model

```text
Profile
├── Identity
├── Metadata
├── Engine
├── Fingerprint
├── Network
├── Browser Data
├── Runtime Settings
└── Permissions
```

---

## 5. Profile Identity

Every profile has a unique immutable ID.

```json
{
  "id": "profile_01",
  "name": "Marketing",
  "created_at": "2026-08-16T10:00:00Z",
  "updated_at": "2026-08-16T10:00:00Z"
}
```

The ID must never change.

---

## 6. Profile CRUD

The API provides:

```text
create_profile()
get_profile()
list_profiles()
update_profile()
delete_profile()
```

---

## 7. Create Profile

Minimal creation:

```json
{
  "name": "Marketing"
}
```

Keres generates appropriate defaults.

Optional configuration:

```json
{
  "name": "Marketing",
  "engine": "chromium",
  "fingerprint_mode": "automatic",
  "network_mode": "direct"
}
```

---

## 8. Choice Over Configuration

The normal UI should not expose dozens of technical settings.

Prefer:

```text
Engine
○ Chromium
○ Firefox
○ Automatic
```

instead of:

```text
renderer
canvas
webgl
fonts
timezone
screen
user_agent
...
```

Advanced configuration may exist separately.

---

## 9. Profile Defaults

New profiles receive safe defaults for:

- Engine
- Fingerprint
- Language
- Timezone
- Screen configuration
- Network
- Browser preferences

Defaults should produce internally consistent configurations.

---

## 10. Profile Names

Profile names are user-facing labels.

Rules:

- Must not be used as identifiers.
- Must be editable.
- Must not contain secrets.
- Duplicate names may be allowed.

---

## 11. Engine

A profile specifies its preferred engine:

```text
chromium
gecko
automatic
```

The actual provider is resolved by the Runtime system.

---

## 12. Engine Changes

Changing the engine does not migrate browser state automatically.

```text
Chromium Profile
      ↓
Engine Change
      ↓
Migration / New Runtime
```

Keres must clearly communicate whether existing browser data is preserved.

---

## 13. Fingerprint Configuration

Profiles reference a fingerprint configuration.

```json
{
  "fingerprint_mode": "automatic"
}
```

Possible modes:

```text
automatic
preset
custom
```

---

## 14. Automatic Fingerprint

Recommended default:

```text
fingerprint_mode = automatic
```

Keres generates or selects a coherent configuration according to supported engine capabilities.

Users should not need to understand individual fingerprint vectors.

---

## 15. Fingerprint Presets

Users may select a preset:

```text
Windows / Chromium
macOS / Chromium
Linux / Chromium
Windows / Firefox
macOS / Firefox
Linux / Firefox
```

Actual availability depends on the engine provider.

---

## 16. Custom Fingerprint

Advanced users may configure supported values.

Possible fields:

```text
User Agent
Language
Timezone
Screen
WebGL
Canvas
Fonts
Hardware characteristics
```

Unsupported combinations must be rejected.

---

## 17. Fingerprint Validation

Before launch:

```text
Profile
  ↓
Validate Fingerprint
  ↓
Compatible?
 ┌────┴────┐
Yes        No
 ↓          ↓
Launch    Error
```

The API must prevent internally contradictory configurations.

---

## 18. Fingerprint Immutability During Runtime

Once a profile is running, its fingerprint configuration must remain stable.

Changes normally require:

```text
Stop Runtime
     ↓
Update Profile
     ↓
Start Runtime
```

---

## 19. Network Configuration

A profile may reference a network configuration.

```json
{
  "network_mode": "proxy",
  "proxy_id": "proxy_01"
}
```

Possible modes:

```text
direct
proxy
```

Supported proxy types depend on the Network API.

---

## 20. Proxy Assignment

A profile may have one active proxy configuration.

```text
Profile
   ↓
Proxy
```

Proxy credentials must be stored securely.

---

## 21. Proxy Changes

Changing a proxy while the runtime is active is not assumed to be supported.

Default behavior:

```text
Update Proxy
     ↓
Restart Required
```

---

## 22. Browser Data

Each profile receives an isolated data directory.

```text
profiles/
└── profile_01/
    └── browser-data/
```

The exact filesystem layout is internal.

---

## 23. Data Isolation

Profiles must never share:

- Cookies
- Local storage
- Session storage
- IndexedDB
- Cache
- History
- Browser preferences
- Extensions

unless explicitly designed for sharing.

---

## 24. Profile Launch

```text
launch_profile(profile_id)
```

Flow:

```text
Profile API
     ↓
Load Profile
     ↓
Validate Configuration
     ↓
Resolve Engine
     ↓
Resolve Network
     ↓
Resolve Fingerprint
     ↓
Runtime API
     ↓
Browser
```

---

## 25. Profile Stop

```text
stop_profile(profile_id)
```

The Profile API delegates runtime shutdown to the Runtime API.

---

## 26. Profile State

A profile may report:

```text
STOPPED
STARTING
RUNNING
STOPPING
CRASHED
ERROR
```

---

## 27. Profile Runtime

A profile normally has zero or one active primary runtime.

```text
Profile
  └── Runtime
```

If multiple runtimes are supported in the future, they must have explicit ownership rules.

---

## 28. Profile Locking

A persistent profile should be locked while its browser runtime is active.

```text
Profile
   ↓
LOCKED
   ↓
Runtime Active
```

This prevents two processes from corrupting the same browser data.

---

## 29. Profile Duplication

Profiles may be duplicated.

```text
duplicate_profile(source_id)
```

Result:

```text
Profile A
   ↓
Duplicate
   ↓
Profile B
```

The new profile receives a new identity.

---

## 30. Duplication Rules

A duplicated profile should not blindly copy sensitive or runtime-specific state.

The implementation must define whether the following are copied:

```text
Cookies
Storage
Extensions
History
Fingerprint
Proxy
```

The default should favor predictable and safe behavior.

---

## 31. Profile Export

Profiles may be exported for backup or migration.

```text
export_profile(profile_id)
```

Exports should contain only explicitly supported data.

Secrets must be encrypted or excluded.

---

## 32. Profile Import

```text
import_profile(package)
```

Imported profiles receive:

- New internal ID when required
- Validation
- Compatibility checks
- Conflict resolution

---

## 33. Profile Backup

A profile backup should preserve supported persistent state without requiring a running browser.

```text
Profile
  ↓
Backup
  ↓
Encrypted Package
```

---

## 34. Profile Deletion

```text
delete_profile(profile_id)
```

Deletion must fail if the runtime is active unless the caller explicitly requests forced shutdown.

Recommended flow:

```text
Stop Runtime
     ↓
Confirm Deletion
     ↓
Delete Profile Data
     ↓
Remove Profile Metadata
```

---

## 35. Recovery

If profile metadata exists but browser data is missing:

```text
PROFILE_DATA_MISSING
```

Keres must not silently create a replacement profile.

---

## 36. Corruption

If browser data appears corrupted:

```text
PROFILE_DATA_CORRUPTED
```

Recovery options may include:

```text
Restore Backup
Repair
Reset Browser Data
Delete Profile
```

Resetting browser data must require explicit confirmation.

---

## 37. Profile Reset

A profile may support:

```text
reset_profile()
```

Possible reset levels:

```text
browser_data
network
fingerprint
all
```

Reset operations must clearly describe what will be lost.

---

## 38. Profile Metadata

Metadata may include:

```text
id
name
created_at
updated_at
engine
status
last_used_at
runtime_id
```

Sensitive browser contents should not be stored in metadata.

---

## 39. Profile Search

The API should support:

```text
search_profiles(query)
```

Search may use:

- Name
- Tags
- Engine
- Status

---

## 40. Tags

Profiles may have optional tags.

```json
{
  "tags": ["client-a", "social", "production"]
}
```

Tags are organizational only.

---

## 41. Sorting

Supported sorting may include:

```text
name
created_at
updated_at
last_used_at
status
```

---

## 42. Pagination

Large profile collections should support pagination.

```json
{
  "page": 1,
  "limit": 50
}
```

The UI should remain responsive with thousands of profiles.

---

## 43. Bulk Operations

Supported bulk operations may include:

```text
launch
stop
delete
tag
export
```

Bulk operations must report individual successes and failures.

---

## 44. Permissions

Profile operations must pass authorization.

```text
Caller
  ↓
Permission Check
  ↓
Profile API
```

Possible permissions:

```text
profile.read
profile.create
profile.update
profile.launch
profile.stop
profile.delete
profile.export
profile.import
```

---

## 45. MCP Access

MCP should use the same Profile API.

```text
MCP
 ↓
Profile API
```

An MCP agent must not directly access profile storage.

---

## 46. Playwright Access

Playwright compatibility should identify profiles through the Runtime API.

```text
Playwright
 ↓
Runtime API
 ↓
Profile
```

Playwright must not directly manipulate profile configuration.

---

## 47. Tauri Access

The React UI communicates through typed Tauri commands.

```text
React
 ↓
Tauri
 ↓
Profile API
```

---

## 48. Profile Events

The Profile API should emit:

```text
profile_created
profile_updated
profile_deleted
profile_launched
profile_stopped
profile_crashed
profile_locked
profile_unlocked
profile_imported
profile_exported
```

---

## 49. Errors

Standard errors include:

```text
PROFILE_NOT_FOUND
PROFILE_ALREADY_EXISTS
PROFILE_ACTIVE
PROFILE_LOCKED
PROFILE_DATA_MISSING
PROFILE_DATA_CORRUPTED
INVALID_PROFILE
INVALID_FINGERPRINT
INVALID_ENGINE
INVALID_NETWORK
PERMISSION_DENIED
IMPORT_FAILED
EXPORT_FAILED
```

---

## 50. Error Structure

```json
{
  "code": "PROFILE_ACTIVE",
  "message": "The profile must be stopped before this operation.",
  "recoverable": true
}
```

---

## 51. API Example

Create:

```json
{
  "name": "Client A",
  "engine": "chromium",
  "fingerprint_mode": "automatic",
  "network_mode": "direct"
}
```

Launch:

```json
{
  "profile_id": "profile_01"
}
```

Get:

```json
{
  "id": "profile_01",
  "name": "Client A",
  "engine": "chromium",
  "status": "RUNNING"
}
```

---

## 52. Internal Interface

Conceptually:

```rust
trait ProfileService {
    fn create(&self, request: CreateProfile) -> Result<Profile>;
    fn get(&self, id: ProfileId) -> Result<Profile>;
    fn list(&self, query: ProfileQuery) -> Result<ProfileList>;
    fn update(&self, id: ProfileId, request: UpdateProfile) -> Result<Profile>;
    fn delete(&self, id: ProfileId) -> Result<()>;

    fn launch(&self, id: ProfileId) -> Result<RuntimeId>;
    fn stop(&self, id: ProfileId) -> Result<()>;
}
```

The actual implementation may differ.

---

## 53. Storage Boundary

The Profile API must not depend directly on filesystem implementation.

```text
Profile API
     ↓
Profile Repository
     ↓
Storage
```

This allows storage implementation to change without changing the API.

---

## 54. Security

Profile APIs must:

- Validate all IDs.
- Validate configuration.
- Enforce permissions.
- Protect credentials.
- Prevent path traversal.
- Prevent cross-profile access.
- Avoid exposing browser secrets.
- Audit sensitive operations.

---

## 55. Concurrency

Profile updates must be serialized where necessary.

Example:

```text
Update Profile
      +
Launch Profile
```

must not produce an inconsistent runtime configuration.

---

## 56. Transactional Updates

Profile configuration changes should be atomic.

```text
Old Configuration
       ↓
Validate New Configuration
       ↓
Commit
```

If validation fails, the old configuration remains unchanged.

---

## 57. Runtime Synchronization

If a profile is running:

```text
Profile Configuration
        ↕
Runtime Configuration
```

The API must explicitly determine whether a change:

```text
applies immediately
```

or:

```text
requires restart
```

No silent divergence is allowed.

---

## 58. Repository Structure

```text
profile/
├── api.rs
├── model.rs
├── manager.rs
├── repository.rs
├── validation.rs
├── lifecycle.rs
├── duplication.rs
├── import.rs
├── export.rs
├── backup.rs
├── permissions.rs
├── events.rs
├── errors.rs
└── tests/
```

Exact structure may evolve.

---

## 59. Responsibility Boundaries

### Profile API

Owns:

- Profile lifecycle
- Configuration
- Profile identity
- Profile validation
- Profile permissions

### Profile Repository

Owns:

- Persistent metadata
- Profile storage abstraction

### Runtime API

Owns:

- Browser process
- Runtime lifecycle
- Browser automation

### Fingerprint System

Owns:

- Fingerprint generation
- Fingerprint validation
- Engine-specific fingerprint configuration

### Network System

Owns:

- Proxy configuration
- Network validation

---

## 60. Architectural Goal

> **The Profile API should make browser identity management simple for users while providing strict isolation and predictable behavior for the rest of Keres.**

```text
                Profile API
                     │
       ┌─────────────┼─────────────┐
       ↓             ↓             ↓
  Fingerprint     Network       Storage
       │             │             │
       └─────────────┼─────────────┘
                     ↓
                Runtime API
                     ↓
             Chromium / Gecko
```

**One profile = one isolated browser identity.**

```

```
