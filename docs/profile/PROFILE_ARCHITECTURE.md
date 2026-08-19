````markdown
# PROFILE_ARCHITECTURE.md

**Project:** Keres  
**Status:** Planning

---

## 1. Purpose

The Keres Profile is the primary persistent identity container used to separate browser environments.

A profile represents an independent browsing environment containing the configuration and persistent state required to reproduce a user's intended browser workspace.

A profile may contain:

- Browser engine selection
- Browser configuration
- Persistent cookies
- Local storage
- Session storage
- IndexedDB
- Cache
- Extensions
- Permissions
- Proxy configuration
- User-agent configuration
- Locale configuration
- Timezone configuration
- Browser preferences
- Fingerprint configuration
- Network configuration
- Automation permissions
- Agent policies
- Profile metadata

The profile architecture must provide strong isolation while remaining portable between compatible Keres deployments.

---

# 2. Core Principle

A Keres Profile is a **portable logical browser environment**, not simply a browser data directory.

```text
Profile
│
├── Identity
├── Configuration
├── Browser State
├── Engine Configuration
├── Network Configuration
├── Fingerprint Configuration
├── Extensions
├── Permissions
├── Automation Policy
├── Agent Policy
└── Metadata
````

The physical implementation may differ between Chromium and Gecko.

The logical profile contract must remain consistent.

---

# 3. Profile Architecture

```text
                         Keres Profile
                              │
             ┌────────────────┼────────────────┐
             ↓                ↓                ↓
         Identity         Configuration      State
             │                │                │
             ↓                ↓                ↓
        Profile ID       Engine Settings    Cookies
        Workspace        Network            Storage
        Owner            Locale             Extensions
        Metadata         Fingerprint         Permissions
             │                │                │
             └────────────────┼────────────────┘
                              ↓
                       Profile Runtime
                              │
                  ┌───────────┴───────────┐
                  ↓                       ↓
              Chromium                  Gecko
```

---

# 4. Profile Identity

Every profile has a stable internal identity.

```text
Profile
├── profile_id
├── workspace_id
├── owner_id
├── name
├── description
├── created_at
├── updated_at
└── schema_version
```

`profile_id` must remain stable across:

* Restarts
* Backups
* Restores
* Server migration
* Desktop-to-server deployment

unless the user explicitly clones the profile.

---

# 5. Profile States

A profile can exist in several states.

```text
Created
   ↓
Configured
   ↓
Ready
   ↓
Running
   ↓
Stopped
   ↓
Archived
```

Additional states:

```text
Importing
Exporting
Migrating
Locked
Error
```

---

# 6. Profile Lifecycle

```text
Create
  ↓
Initialize
  ↓
Configure
  ↓
Validate
  ↓
Ready
  ↓
Launch
  ↓
Running
  ↓
Stop
  ↓
Persist
  ↓
Ready
```

The profile must not be considered ready until all required components pass validation.

---

# 7. Profile Ownership

Every profile belongs to a workspace.

```text
Organization
    ↓
Workspace
    ↓
Profile
```

The profile may additionally have an individual owner.

```text
Profile
├── Organization
├── Workspace
└── Owner
```

This integrates with `MULTI_USER_ARCHITECTURE.md`.

---

# 8. Profile Visibility

Profiles may support:

```text
Private
Workspace
Organization
```

Default:

```text
Private
```

Sensitive browser state should never become broadly visible merely because the profile is shared.

---

# 9. Profile Isolation

Each profile must maintain an isolated browser environment.

```text
Profile A
├── Cookies A
├── Storage A
├── Cache A
└── Extensions A

Profile B
├── Cookies B
├── Storage B
├── Cache B
└── Extensions B
```

No profile may unintentionally access another profile's persistent browser state.

---

# 10. Runtime Isolation

When profiles are running simultaneously:

```text
Keres
│
├── Profile A Runtime
│     └── Browser Process A
│
├── Profile B Runtime
│     └── Browser Process B
│
└── Profile C Runtime
      └── Browser Process C
```

The exact process architecture may differ between engines.

Keres Core owns lifecycle and resource management.

---

# 11. Engine Association

A profile specifies its browser engine.

```text
Profile
   │
   ├── Chromium
   │
   └── Gecko
```

Example:

```text
engine:
  type: chromium
  version: managed
```

or:

```text
engine:
  type: gecko
  version: managed
```

Engine selection is part of profile compatibility.

---

# 12. Engine Version

A profile should record the engine version it was created or last validated against.

```text
Profile
├── engine
├── engine_version
└── compatibility_version
```

Profiles must not silently migrate to incompatible engine versions.

Engine updates are governed by `ENGINE_UPDATES.md`.

---

# 13. Engine-Specific State

Some state cannot be represented identically between engines.

```text
Logical Profile
       │
       ├── Common State
       │
       ├── Chromium State
       │
       └── Gecko State
```

Example:

```text
profile/
├── manifest
├── common/
├── chromium/
└── gecko/
```

The profile format must clearly distinguish portable state from engine-specific state.

---

# 14. Browser State

Persistent browser state may include:

```text
Cookies
Local Storage
Session Storage
IndexedDB
Cache
Service Worker State
Permissions
Preferences
Extensions
History
Bookmarks
```

Users should be able to configure which categories are included in backups and exports where technically safe.

---

# 15. Credentials

Profile credentials are sensitive.

Examples:

* Website sessions
* Cookies
* Authentication tokens
* Saved credentials
* Connector secrets

Credentials must be treated differently from ordinary profile metadata.

```text
Profile
├── Public Metadata
├── Runtime Configuration
└── Protected Secrets
```

Secrets must be encrypted at rest where applicable.

---

# 16. Keres Authentication vs Profile Authentication

These systems are independent.

```text
Keres Account
      │
      ↓
Access to Keres
      │
      ↓
Profile
      │
      ↓
Website Sessions
```

Logging out of Keres must not automatically destroy website sessions stored inside a profile.

---

# 17. Network Configuration

A profile may contain network settings such as:

```text
Proxy
Proxy Authentication
DNS Configuration
Network Routing Policy
Connection Preferences
```

Network settings belong to the profile when they are intended to travel with that profile.

Secrets must remain protected.

---

# 18. Locale Configuration

A profile may define:

```text
Language
Locale
Timezone
Date Format
Number Format
Keyboard Preferences
```

Example:

```text
locale:
  language: en
  region: US
  timezone: America/New_York
```

These values should be applied consistently across supported browser engines.

---

# 19. Fingerprint Configuration

Fingerprint-related configuration belongs to the profile architecture but must be implemented through the engine abstraction.

```text
Profile
   ↓
Fingerprint Policy
   ↓
Engine Adapter
   ↓
Chromium / Gecko
```

The profile should define desired consistency rather than directly manipulating browser internals.

Examples of profile-controlled characteristics may include:

```text
Viewport
Display Configuration
Locale
Timezone
Fonts Policy
Media Capabilities
Graphics Configuration
Browser Feature Configuration
```

Implementation details belong to `FINGERPRINT_ARCHITECTURE.md`.

---

# 20. Fingerprint Stability

A profile should maintain a stable configuration across sessions.

```text
Profile A
Session 1 → Configuration A
Session 2 → Configuration A
Session 3 → Configuration A
```

Unnecessary changes between launches should be avoided.

The goal is consistency, not arbitrary randomization.

---

# 21. Extensions

Extensions belong to the profile when they are required by that browser environment.

```text
Profile
└── Extensions
    ├── Extension A
    ├── Extension B
    └── Extension C
```

Each extension should have:

* Identifier
* Version
* Source
* Configuration
* Permissions

Extensions must be validated before installation.

---

# 22. Permissions

Profile permissions may include browser-level permissions such as:

```text
Notifications
Camera
Microphone
Geolocation
Clipboard
Downloads
Popups
Site Permissions
```

These must remain separate from Keres user permissions.

---

# 23. Automation Policy

A profile may define what automation is allowed to do.

```text
Profile
   ↓
Automation Policy
   ├── Navigation
   ├── Clicking
   ├── Typing
   ├── Downloads
   ├── Uploads
   └── External Communication
```

Automation policy is separate from browser permissions.

---

# 24. Agent Policy

An agent operating a profile must receive an explicit policy.

```text
Profile
   │
   └── Agent Policy
         ├── Allowed Actions
         ├── Allowed Domains
         ├── Allowed Tools
         ├── Approval Rules
         └── Execution Limits
```

An agent must not automatically receive unrestricted access to every capability of the profile.

---

# 25. Profile + Agent Relationship

A profile can be used by one or more agents depending on the execution policy.

```text
Workspace
   │
   ├── Profile A
   │     ├── Agent 1
   │     └── Agent 2
   │
   └── Profile B
         └── Agent 3
```

Keres must prevent conflicting concurrent sessions where the browser environment cannot safely support them.

---

# 26. Profile Locking

Profiles may be locked while being modified.

```text
Available
   ↓
Locked
   ↓
Editing
   ↓
Validated
   ↓
Available
```

A profile that is actively running may also require a runtime lock.

---

# 27. Concurrent Profile Access

Multiple users may view a profile according to their permissions.

However, destructive operations require stronger controls.

Example:

```text
Alice → Profile A → Running
Bob   → Profile A → Requests Delete
```

Deletion should be rejected or require the appropriate administrative authorization.

---

# 28. Profile Cloning

Users may clone a profile.

```text
Profile A
   ↓
Clone
   ↓
Profile B
```

A clone receives a new:

```text
profile_id
```

The cloned profile may inherit selected configuration and browser state.

---

# 29. Clone Policy

When cloning, the user should be able to control whether to copy:

```text
Configuration
Cookies
Local Storage
Extensions
Permissions
Network Configuration
History
Agent Policy
```

Sensitive credentials should require explicit confirmation.

---

# 30. Profile Export

Profiles must be exportable into a portable Keres profile package.

Example:

```text
client-a.kprofile
```

Conceptual structure:

```text
.kprofile
├── manifest
├── metadata
├── configuration
├── browser-state
├── engine-state
├── extensions
└── encrypted-secrets
```

The exact archive format is an implementation detail.

---

# 31. Profile Import

Import flow:

```text
Profile Package
      ↓
Validate
      ↓
Authenticate
      ↓
Verify Integrity
      ↓
Check Compatibility
      ↓
Migration
      ↓
Import
      ↓
Ready
```

Invalid or incompatible profiles must not be launched.

---

# 32. Profile Portability

Profiles should be portable between:

```text
Windows Desktop
Linux Desktop
Keres Server
VPS
Cloud Server
```

However, portability is conditional.

The system must distinguish:

```text
Portable State
Platform-Specific State
Engine-Specific State
Secret State
```

---

# 33. Profile Compatibility

Compatibility must be evaluated using:

```text
Profile Schema
Keres Version
Engine
Engine Version
Operating System
Architecture
Installed Extensions
Required Runtime Components
```

Example:

```text
Profile
   ↓
Compatibility Checker
   ├── Compatible
   ├── Migration Required
   └── Unsupported
```

---

# 34. Migration

Profile migrations must be versioned.

```text
Profile v1
   ↓
Migration
   ↓
Profile v2
   ↓
Migration
   ↓
Profile v3
```

Migration must not silently destroy state.

Backups should be created before destructive migrations.

---

# 35. Backup

Profile backups must preserve enough information to reconstruct the supported profile environment.

```text
Profile
   ↓
Snapshot
   ↓
Encrypted Backup
```

Backups may be:

* Local
* External
* Cloud
* Manual
* Scheduled

---

# 36. Restore

Restore flow:

```text
Backup
   ↓
Validate
   ↓
Decrypt
   ↓
Compatibility Check
   ↓
Create Restore Point
   ↓
Restore
   ↓
Validate
   ↓
Ready
```

Existing profiles must not be overwritten without explicit confirmation.

---

# 37. Backup Security

Profile backups may contain extremely sensitive information.

Therefore:

* Encryption is required for protected profile state.
* Encryption keys must be handled separately from profile metadata.
* Backup files must not be logged.
* Backup credentials must not be printed by the CLI.
* Cloud storage must not receive raw secrets unnecessarily.

---

# 38. Profile Storage

Conceptually:

```text
Keres Data
└── profiles/
    ├── profile-a/
    │   ├── manifest
    │   ├── configuration
    │   ├── browser-state
    │   └── protected/
    │
    └── profile-b/
        ├── manifest
        ├── configuration
        ├── browser-state
        └── protected/
```

The physical storage layout may differ between platforms.

Keres Storage owns the implementation.

---

# 39. Profile Database

Profile metadata should be indexed independently from large browser state.

```text
Profile Registry
├── ID
├── Name
├── Workspace
├── Engine
├── Status
├── Created
└── Updated
```

Large browser state should not be unnecessarily loaded into the registry database.

---

# 40. Profile Runtime Mounting

When a profile starts:

```text
Profile Registry
      ↓
Load Metadata
      ↓
Resolve Storage
      ↓
Resolve Engine
      ↓
Resolve Configuration
      ↓
Create Runtime
      ↓
Launch Browser
```

The browser runtime must operate against the correct profile state.

---

# 41. Profile Shutdown

When stopping:

```text
Stop Automation
      ↓
Stop Agent
      ↓
Close Browser
      ↓
Flush Browser State
      ↓
Persist Runtime State
      ↓
Release Lock
      ↓
Profile Ready
```

Unexpected termination must trigger recovery procedures.

---

# 42. Crash Recovery

If a browser process crashes:

```text
Browser Crash
     ↓
Runtime Detects Failure
     ↓
Preserve State
     ↓
Mark Session Failed
     ↓
Release Resources
     ↓
Determine Recovery Policy
```

Automatic restart should only occur when permitted by the task and agent policy.

---

# 43. Profile Health

Keres should be able to validate profile health.

Checks may include:

```text
✓ Manifest
✓ Storage
✓ Engine Compatibility
✓ Extensions
✓ Configuration
✓ Permissions
✓ Protected State
```

A profile may be marked:

```text
Healthy
Warning
Needs Migration
Corrupted
Incompatible
```

---

# 44. Profile Metadata

Example conceptual metadata:

```yaml
profile_id: profile_123
name: Client A
workspace_id: workspace_sales
engine:
  type: chromium
  version: managed
schema_version: 1
status: ready
created_at: ...
updated_at: ...
```

Sensitive information must not be stored in ordinary metadata.

---

# 45. Profile API Boundary

The Profile API provides controlled operations:

```text
Create
Read
Update
Delete
Clone
Import
Export
Backup
Restore
Start
Stop
Validate
```

The API must not expose internal browser storage directly.

---

# 46. Profile and MCP

MCP tools may interact with a profile through controlled Keres APIs.

```text
MCP Agent
    ↓
MCP Tool
    ↓
Profile API
    ↓
Session API
    ↓
Browser Runtime
```

MCP must not bypass profile permissions.

---

# 47. Profile and CDP / BiDi

Browser protocol connections must be scoped to the correct profile runtime.

```text
Profile
   ↓
Browser Runtime
   ↓
CDP / BiDi
   ↓
Automation Client
```

A protocol client must not automatically gain access to other profiles.

---

# 48. Profile and Playwright

Playwright integrations should operate through the Keres browser/session abstraction where supported.

```text
Playwright
    ↓
Keres Automation API
    ↓
Session
    ↓
Profile
    ↓
Browser Engine
```

The integration must preserve Keres profile isolation.

---

# 49. Profile and CLI

Example operations:

```bash
keres profile list
keres profile create
keres profile inspect
keres profile start
keres profile stop
keres profile clone
keres profile export
keres profile import
keres profile backup
keres profile restore
keres profile validate
```

Commands must enforce authentication and authorization for remote environments.

---

# 50. Profile and PWA

The PWA should expose high-level profile management:

```text
Profiles
├── Create
├── Start
├── Stop
├── Configure
├── Clone
├── Export
├── Backup
└── Restore
```

Raw browser filesystem access must never be required.

---

# 51. Profile Deployment

Deployment follows:

```text
Desktop Profile
      ↓
Package
      ↓
Encrypt
      ↓
Transfer
      ↓
Server Validation
      ↓
Migration
      ↓
Install
      ↓
Ready
```

This integrates with `DEPLOYMENT_ARCHITECTURE.md`.

---

# 52. Profile Versioning

Profile schema versions must be independent from:

* Keres application version
* Browser engine version
* Agent version
* API version

Example:

```text
Keres:
  1.8.0

Profile Schema:
  3

Chromium:
  Managed Version X

Agent Runtime:
  2
```

This prevents unnecessary coupling.

---

# 53. Profile Deletion

Deletion should be explicit.

```text
Delete Requested
      ↓
Permission Check
      ↓
Confirm
      ↓
Stop Runtime
      ↓
Backup if configured
      ↓
Delete State
      ↓
Delete Metadata
      ↓
Audit
```

Sensitive deleted state should be handled according to the platform's secure deletion capabilities.

---

# 54. Profile Archiving

Instead of deleting a profile, users may archive it.

```text
Active
  ↓
Archived
```

Archived profiles:

* Cannot normally start
* Remain recoverable
* Consume reduced runtime resources
* Can be restored

---

# 55. Profile Security Boundary

The profile is a major security boundary:

```text
User
 ↓
Authorization
 ↓
Profile
 ↓
Session
 ↓
Browser
 ↓
Website
```

Access to a profile must not imply unrestricted access to:

* Other profiles
* Other users
* Server administration
* Cloud administration

---

# 56. Non-Goals

The profile architecture must not:

* Treat profiles as simple browser folders
* Mix state between profiles
* Expose raw credentials when sharing profiles
* Assume Chromium and Gecko have identical storage
* Automatically migrate incompatible profiles
* Allow MCP to bypass authorization
* Allow one profile to control another profile's browser session
* Make cloud connectivity mandatory for local profiles

---

# 57. Architectural Rule

**A Keres Profile is an isolated, persistent, portable logical browser environment whose runtime is implemented by the selected browser engine.**

```text
                         Keres Profile
                              │
          ┌───────────────────┼───────────────────┐
          ↓                   ↓                   ↓
      Identity           Configuration          State
          │                   │                   │
          └───────────────────┼───────────────────┘
                              ↓
                       Profile Runtime
                              │
                    ┌─────────┴─────────┐
                    ↓                   ↓
                Chromium              Gecko
                    │                   │
                    └─────────┬─────────┘
                              ↓
                        Browser Session
                              ↓
                         Automation
                              ↓
                           Website
```

The Profile API, Session API, Agent Runtime, MCP Runtime, CLI, PWA, Desktop, and Cloud layers must all interact with profiles through controlled interfaces rather than directly manipulating profile internals.

```
```
