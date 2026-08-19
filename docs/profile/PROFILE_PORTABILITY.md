````markdown
# PROFILE_PORTABILITY.md

**Project:** Keres  
**Status:** Planning

---

## 1. Purpose

Keres Profile Portability defines how profiles move safely between different Keres installations and execution environments.

Supported scenarios include:

- Desktop → Desktop
- Desktop → Keres Server
- Desktop → VPS
- Desktop → Cloud
- Server → Server
- Server → Desktop
- Backup → Restore
- Clone → New Environment

The goal is to allow a user to create a profile once and move it between compatible environments without manually rebuilding the browser environment.

---

## 2. Core Principle

A Keres profile is portable **logically**, not necessarily byte-for-byte.

```text
              Keres Profile
                    │
        ┌───────────┼───────────┐
        ↓           ↓           ↓
   Portable      Engine       Platform
     State        State         State
        │           │             │
        └───────────┼─────────────┘
                    ↓
             Compatibility
                 Layer
                    ↓
             Target Runtime
````

Keres must determine what can be transferred, what must be transformed, and what must be recreated.

---

# 3. Portability Categories

Every profile component belongs to one of four categories.

```text
Portable
   ↓
Portable with Migration
   ↓
Platform / Engine Specific
   ↓
Non-Portable
```

### Portable

Can move directly between compatible environments.

Examples:

* Profile metadata
* General preferences
* Automation policies
* Agent configuration
* Supported extension configuration

### Portable with Migration

Can move after transformation.

Examples:

* Browser storage
* Engine-specific preferences
* Path references
* Version-dependent state

### Platform / Engine Specific

Can only move when the target environment supports the same requirements.

Examples:

* Browser engine state
* Native extensions
* Platform-specific integrations

### Non-Portable

Must be recreated.

Examples may include:

* Hardware-bound credentials
* OS-specific secure-storage references
* Local filesystem paths
* Device-specific integrations

---

# 4. Portability Architecture

```text
Source Profile
      │
      ↓
Export Manager
      │
      ↓
Portability Manifest
      │
      ↓
Package
      │
      ↓
Transfer
      │
      ↓
Import Manager
      │
      ↓
Compatibility Engine
      │
 ┌────┼─────────────┐
 ↓    ↓             ↓
OK   Migrate      Unsupported
 │    │             │
 │    ↓             │
 │  Transform       │
 │    │             │
 └────┼─────────────┘
      ↓
Target Profile
```

---

# 5. Portability Manifest

Every exported profile should contain a manifest describing the environment.

Conceptually:

```yaml
profile_id: profile_123
schema_version: 3

source:
  keres_version: 1.0.0
  platform: windows
  architecture: x86_64

engine:
  type: chromium
  version: managed

components:
  browser_state: true
  extensions: true
  credentials: encrypted
  network_configuration: true
  native_integrations: false
```

The exact schema is implementation-specific.

---

# 6. Stable Profile Identity

Moving a profile must preserve its identity.

```text
Desktop
Profile A
profile_id = abc123
        ↓
Server
Profile A
profile_id = abc123
```

This allows:

* Agent references
* Task references
* Audit history
* Workspace references

to remain consistent.

---

# 7. Cloning

Cloning is different from migration.

### Migration

```text
Profile A
   ↓
Profile A
```

The identity remains the same.

### Clone

```text
Profile A
   ↓
Profile B
```

A clone receives a new profile identity.

---

# 8. Export

Export should perform:

```text
Profile
   ↓
Lock Profile
   ↓
Flush Browser State
   ↓
Collect Portable Components
   ↓
Encrypt Protected State
   ↓
Generate Manifest
   ↓
Generate Integrity Metadata
   ↓
Package
   ↓
Unlock Profile
```

Export should produce a self-contained Keres profile package where possible.

---

# 9. Export Consistency

Keres must avoid creating inconsistent profile packages.

For example:

```text
Browser State
    ↓
Cookies captured at T1

Local Storage
    ↓
Captured at T2
```

The export system should coordinate state capture so that related browser data represents a consistent snapshot.

---

# 10. Runtime Quiescence

Before exporting a running profile, Keres should preferably enter a controlled state.

```text
Running
   ↓
Pause Automation
   ↓
Stop New Operations
   ↓
Flush State
   ↓
Snapshot
   ↓
Resume
```

This reduces corruption risk.

---

# 11. Portable Browser State

Potentially portable state includes:

```text
Cookies
Local Storage
IndexedDB
Session Storage
Preferences
Permissions
Extensions
Bookmarks
History
Service Worker State
```

Actual portability depends on the browser engine and version.

Keres must not assume that copying raw browser directories is always safe.

---

# 12. Browser Engine Portability

Profiles may be moved between:

```text
Chromium → Chromium
Gecko → Gecko
```

These are the preferred portability paths.

Cross-engine migration:

```text
Chromium → Gecko
Gecko → Chromium
```

is a separate migration operation and should not be treated as ordinary profile portability.

---

# 13. Cross-Engine Migration

A logical profile can be converted where supported.

```text
Chromium Profile
       ↓
Logical Profile Representation
       ↓
Migration Layer
       ↓
Gecko Profile
```

Only state with a reliable semantic mapping should be migrated.

Unsupported browser-specific state must be reported rather than silently discarded.

---

# 14. Engine Compatibility

Before import:

```text
Source Engine
      ↓
Target Engine
      ↓
Compatibility Check
```

Possible results:

```text
Compatible
Compatible with Migration
Partially Compatible
Unsupported
```

---

# 15. Engine Version Portability

A profile created on one engine version may not be directly usable on another.

```text
Chromium X
    ↓
Compatibility Check
    ↓
Chromium Y
```

If migration is required:

```text
Backup
  ↓
Migration
  ↓
Validation
```

The original package should remain recoverable.

---

# 16. Platform Portability

Profiles may move across:

```text
Windows
macOS
Linux
```

However, platform-specific references must be detected.

Example:

```text
Windows
C:\Profiles\ClientA
```

must not be copied as a literal path to:

```text
Linux
/home/user/...
```

Keres should use logical resource references instead of absolute filesystem paths.

---

# 17. Architecture Portability

Keres may run on:

```text
x86_64
ARM64
```

A profile package should describe its source architecture when relevant.

Browser engine binaries themselves should not normally be embedded into a portable profile.

Instead:

```text
Profile
   ↓
Target Environment
   ↓
Compatible Engine
```

The target installation provides the appropriate runtime.

---

# 18. Browser Engine Binaries

Profile portability must not depend on copying entire browser installations.

Bad:

```text
Profile
└── Chromium Binary
```

Preferred:

```text
Keres Installation
├── Browser Engines
│
└── Profiles
    ├── Profile A
    └── Profile B
```

This reduces package size and platform incompatibility.

---

# 19. Extensions

Extensions require compatibility validation.

```text
Extension
├── ID
├── Version
├── Engine
├── Source
└── Configuration
```

The target environment must determine whether the extension can be installed or restored.

---

# 20. Extension Portability

Possible outcomes:

```text
Extension A
   ↓
Available → Restore

Extension B
   ↓
Different Version → Migration

Extension C
   ↓
Unsupported → Report
```

Keres should not silently replace an extension with an unrelated version.

---

# 21. Network Configuration

Network configuration may include:

```text
Proxy
Proxy Credentials
DNS Preferences
Routing Policy
```

Portable configuration:

```text
Proxy Host
Proxy Port
Protocol
```

Sensitive credentials must remain encrypted.

---

# 22. Network Environment Validation

A profile imported onto a server may require a network resource unavailable on the target.

```text
Profile
   ↓
Proxy Required
   ↓
Target Validation
   ↓
Proxy Available?
```

If unavailable:

```text
Profile → Needs Configuration
```

rather than silently launching with an unexpected network configuration.

---

# 23. Secrets

Secrets are the most sensitive portability component.

Examples:

```text
Website Cookies
Session Tokens
Proxy Credentials
API Keys
Connector Credentials
Saved Credentials
```

They must be handled separately from ordinary profile metadata.

---

# 24. Secret Portability

A secret should not simply be copied as plaintext.

```text
Source
Secret
   ↓
Protected Export
   ↓
Encrypted Package
   ↓
Secure Transfer
   ↓
Target Secret Store
```

The target environment must securely import the secret.

---

# 25. Encryption Model

The architecture should separate:

```text
Profile Package
      │
      ├── Public Metadata
      │
      ├── Portable Configuration
      │
      └── Protected State
```

Protected state should use authenticated encryption and secure key management.

Keres must rely on established cryptographic libraries rather than implementing cryptographic primitives itself.

---

# 26. Password-Protected Export

Users may optionally protect an exported profile with a password.

```text
Export
  ↓
Choose Password
  ↓
Derive Encryption Key
  ↓
Encrypt Protected State
  ↓
Create Package
```

Incorrect passwords must not reveal protected profile data.

---

# 27. Hardware / Device-Bound Secrets

Some credentials may be bound to the source device.

```text
Source Device
   ↓
Hardware-Bound Credential
   ↓
Export
```

Such credentials may not be portable.

The export system must mark them:

```text
non_portable
```

and inform the user before export.

---

# 28. Local Secure Storage

If a profile references credentials stored in an operating system credential store:

```text
Profile
   ↓
Credential Reference
   ↓
OS Secure Storage
```

The reference itself may not work on another device.

During migration:

```text
Reference
   ↓
Detect Source Dependency
   ↓
Request Reauthentication / Re-Provisioning
```

---

# 29. Profile Package Structure

Conceptual package:

```text
client-a.kprofile
│
├── manifest.json
├── metadata/
│   └── profile.json
│
├── configuration/
│   ├── browser.json
│   ├── network.json
│   ├── locale.json
│   └── automation.json
│
├── browser-state/
│   ├── cookies
│   ├── storage
│   └── permissions
│
├── extensions/
│
├── engine/
│   └── engine-state
│
├── protected/
│   └── secrets
│
└── integrity/
```

This is a logical structure, not a requirement for the final physical archive format.

---

# 30. Integrity

Every package should provide integrity verification.

```text
Package
   ↓
Integrity Check
   ↓
Valid
   │
   └── Continue

Invalid
   ↓
Reject
```

Integrity metadata must detect accidental corruption and unauthorized modification.

---

# 31. Authenticity

Where appropriate, profile packages may be signed.

```text
Source
   ↓
Sign Package
   ↓
Transfer
   ↓
Verify Signature
   ↓
Import
```

Signing provides authenticity in addition to encryption.

Encryption and signing solve different problems.

---

# 32. Import Validation

Import should validate:

```text
✓ Package format
✓ Integrity
✓ Signature if present
✓ Profile schema
✓ Engine compatibility
✓ Keres compatibility
✓ Platform compatibility
✓ Extensions
✓ Network requirements
✓ Secret requirements
```

Only after validation should the profile become available.

---

# 33. Import Isolation

An imported profile should initially be placed into an isolated staging area.

```text
Package
   ↓
Staging
   ↓
Validation
   ↓
Migration
   ↓
Final Profile
```

This prevents partially imported state from becoming a live profile.

---

# 34. Failed Import

If import fails:

```text
Import
 ↓
Failure
 ↓
Cleanup Staging
 ↓
Preserve Original Package
 ↓
Report Reason
```

The existing profile must not be corrupted.

---

# 35. Existing Profile Protection

If the target already contains:

```text
Profile A
```

and the user imports another Profile A:

```text
Import
  ↓
Conflict Detected
  ↓
Choose:
  ├── Replace
  ├── Restore as New
  └── Cancel
```

Replacement must require explicit authorization.

---

# 36. Desktop → Cloud

Typical flow:

```text
Keres Desktop
      ↓
Profile Export
      ↓
Encrypted Transfer
      ↓
Keres Cloud / Server
      ↓
Validation
      ↓
Migration
      ↓
Profile Ready
```

The cloud should not unnecessarily expose raw profile secrets.

---

# 37. Desktop → VPS

Technical users may use:

```text
Desktop
   ↓
Export
   ↓
CLI
   ↓
Secure Transfer
   ↓
VPS Keres Server
```

Or:

```text
Desktop
   ↓
Authenticated Deployment
   ↓
VPS
```

Both paths should produce the same logical profile.

---

# 38. Server → Server

```text
Server A
   ↓
Export
   ↓
Encrypted Package
   ↓
Server B
   ↓
Compatibility Check
   ↓
Import
```

Server-to-server transfer must not assume identical infrastructure.

---

# 39. Backup → Restore

A backup is a portability artifact.

```text
Backup
   ↓
New Installation
   ↓
Compatibility Check
   ↓
Restore
   ↓
Profile
```

Restore must preserve profile identity unless explicitly restoring as a clone.

---

# 40. Portable Profile vs Backup

These concepts are related but different.

### Portable Profile

Designed for migration:

```text
Profile → Another Environment
```

### Backup

Designed primarily for recovery:

```text
Profile → Safe Copy
```

A backup may contain additional recovery metadata that is unnecessary in a portable deployment package.

---

# 41. Portable Profile vs Clone

### Migration

```text
A → A
```

### Clone

```text
A → B
```

### Backup

```text
A → Backup A
```

These operations must remain distinct in the API.

---

# 42. Profile Portability API

Conceptual operations:

```text
profile.export
profile.import
profile.validate_package
profile.inspect_package
profile.migrate
profile.clone
profile.backup
profile.restore
```

The API should expose compatibility results before destructive operations.

---

# 43. CLI

Example commands:

```bash
keres profile export "Client A" --output client-a.kprofile
```

Inspect:

```bash
keres profile inspect client-a.kprofile
```

Validate:

```bash
keres profile validate client-a.kprofile
```

Import:

```bash
keres profile import client-a.kprofile
```

Restore as a clone:

```bash
keres profile restore client-a.kprofile --as "Client A Copy"
```

Remote deployment:

```bash
keres profile deploy client-a.kprofile --server production
```

Exact syntax may evolve.

---

# 44. PWA

The PWA should make portability accessible without requiring technical knowledge.

Example:

```text
Profile
 ├── Export
 ├── Import
 ├── Backup
 ├── Restore
 └── Move to Server
```

The UI should explain compatibility problems in human-readable language.

---

# 45. Compatibility Report

Before migration, Keres should generate a report.

Example:

```text
Profile: Client A

✓ Profile format
✓ Chromium engine
✓ Extensions
✓ Cookies
✓ Local storage

⚠ Proxy credentials require reauthentication
⚠ Native extension unavailable on Linux

Result:
Compatible with migration
```

This should be available before the user commits the migration.

---

# 46. Portability Levels

Profiles may have a portability score or classification.

```text
Fully Portable
Portable with Migration
Partially Portable
Platform Bound
Non-Portable
```

Example:

```text
Profile A
──────────────
Metadata       ✓
Browser State  ✓
Extensions     ✓
Proxy          ⚠
Secrets        ⚠
Native Plugin  ✗

Result:
Portable with Migration
```

---

# 47. Platform Adaptation

Keres should use logical paths and references.

Bad:

```text
C:\Users\User\Keres\Profiles\ClientA
```

Preferred:

```text
${KERES_PROFILE_ROOT}/ClientA
```

The runtime resolves the logical path for the target platform.

---

# 48. Runtime Resource References

Profiles should avoid storing direct references to:

* Temporary process IDs
* Browser process paths
* Local ports
* OS-specific sockets
* Temporary files
* Device-specific identifiers

These must be regenerated when the profile starts.

---

# 49. Session Portability

A browser session may be portable only if its underlying state is portable.

```text
Cookies
+
Local Storage
+
IndexedDB
+
Browser State
```

Even when state is copied successfully, the target environment may require reauthentication depending on the website's security model.

Keres must not guarantee that every website session survives migration.

---

# 50. Network Identity

Moving a profile between environments may change:

```text
Network
IP
Proxy
DNS
Machine
```

Keres must distinguish profile configuration from external network conditions.

The portability system must not claim that moving a profile guarantees identical external behavior.

---

# 51. Fingerprint Configuration Portability

Fingerprint-related profile configuration should be represented at the logical policy layer.

```text
Source
   ↓
Logical Fingerprint Policy
   ↓
Target Engine Adapter
   ↓
Target Environment
```

Hardware-dependent characteristics may not be exactly reproducible.

Keres should report differences rather than pretending portability is perfect.

---

# 52. Hardware Differences

The target machine may have different:

* GPU
* CPU
* Display
* Audio devices
* Fonts
* Memory
* Operating system

Therefore:

```text
Profile Configuration
        +
Target Hardware
        ↓
Actual Runtime Characteristics
```

Some properties must remain target-environment-dependent.

---

# 53. Portability and Fingerprint Consistency

Keres should prioritize internal consistency.

A migrated profile must avoid contradictory configuration such as:

```text
Locale → US
Timezone → Europe/London
Language → French
```

where such combinations are unintended.

The profile compatibility layer should detect inconsistent configurations.

---

# 54. Portability and Automation

Automation policies should travel with the profile where appropriate.

Example:

```text
Profile A
 ├── Automation Policy
 ├── Agent Policy
 └── Allowed Domains
```

However, server-level policies may override profile-level policies.

```text
Server Policy
      ↓
Workspace Policy
      ↓
Profile Policy
      ↓
Agent Policy
```

The most restrictive applicable policy should prevail.

---

# 55. Portability and Agents

When a profile moves:

```text
Profile
   ↓
Agent references profile
```

Keres must determine whether the agent should:

```text
Remain attached
Require reassignment
Be disabled
Be migrated
```

An agent must never silently operate against a different profile.

---

# 56. Portability and Tasks

Tasks referencing a profile must be validated after migration.

```text
Profile A
   ↓
Migrated
   ↓
Task References Profile A
   ↓
Validate
```

If the profile cannot be started:

```text
Task → Paused
```

rather than silently executing against another environment.

---

# 57. Portability and Multi-User Access

When moving a profile:

```text
Profile
   ↓
Workspace
   ↓
Members
```

Workspace permissions should remain intact where the destination belongs to the same organization.

Cross-organization import should require explicit authorization.

---

# 58. Portability and Cloud

Cloud storage should support:

* Encrypted profile backups
* Profile packages
* Versioned snapshots
* Controlled restore
* Deployment artifacts

Cloud services must not expose protected profile state unnecessarily.

---

# 59. Portability and Security

Portability introduces a major security boundary:

```text
Source
   ↓
Package
   ↓
Network
   ↓
Target
```

Every stage must protect:

* Confidentiality
* Integrity
* Authenticity
* Authorization

---

# 60. Threat Model

Potential threats include:

* Modified profile packages
* Malicious imports
* Stolen backup files
* Credential extraction
* Unauthorized profile deployment
* Cross-organization imports
* Malicious extensions
* Path traversal
* Archive extraction attacks
* Resource exhaustion

Importers must treat profile packages as untrusted input.

---

# 61. Archive Security

The import system must protect against:

```text
Path Traversal
Zip Bombs
Unexpected Symlinks
Executable Injection
Oversized Files
Malformed Metadata
```

Files must only be extracted into controlled staging directories.

---

# 62. Extension Security

Imported extensions must be validated.

Keres should not automatically execute arbitrary code simply because it appears inside a profile package.

Extension installation must follow the extension trust policy.

---

# 63. Portability Audit

Important operations must be recorded:

```text
ProfileExported
ProfileImported
ProfileMigrated
ProfileCloned
ProfileRestored
ProfileDeploymentStarted
ProfileDeploymentCompleted
ProfileDeploymentFailed
```

Sensitive profile contents must not appear in the audit record.

---

# 64. Version Compatibility

The portability system must distinguish:

```text
Keres Version
Profile Schema Version
Engine Version
Extension Versions
Agent Runtime Version
```

Example:

```text
Keres:
  2.0

Profile:
  Schema 4

Engine:
  Chromium Managed X

Agent:
  Runtime 3
```

Compatibility must be evaluated independently.

---

# 65. Forward Compatibility

A newer Keres version should preferably understand older profile schemas through migrations.

```text
Profile v1
   ↓
Migration
   ↓
Profile v2
```

The system should not promise that old installations can consume newer profile schemas.

---

# 66. Backward Compatibility

When exporting for an older Keres installation:

```text
Current Profile
      ↓
Compatibility Check
      ↓
Supported Older Schema?
```

If unsupported:

```text
Export → Rejected
```

rather than producing a package that appears valid but fails later.

---

# 67. Downgrade Protection

Downgrading Keres may make newer profile state unreadable.

Before downgrade:

```text
Check Profile Compatibility
        ↓
Backup
        ↓
Downgrade
```

Keres should warn users before a downgrade that may require irreversible migrations.

---

# 68. Storage Efficiency

Large profiles can become expensive to transfer.

The portability system should support:

* Compression
* Incremental backups
* Deduplication where appropriate
* Selective export
* Snapshot reuse

Large browser caches may optionally be excluded because they can often be regenerated.

---

# 69. Selective Export

Users may choose:

```text
Export Everything
Export Configuration Only
Export Browser State
Export Without Cache
Export Without Credentials
```

The default should be safe and clearly explain what is excluded.

---

# 70. Cache Handling

Cache is generally less important than persistent authentication state.

Keres may provide:

```text
Include Cache
Exclude Cache
```

Excluding cache can substantially reduce package size.

The browser should regenerate missing cache after restore.

---

# 71. Temporary State

Temporary state should normally not be exported.

Examples:

```text
Process IDs
Temporary files
Temporary sockets
Crash dumps
Runtime locks
Ephemeral ports
```

These must be recreated on the destination.

---

# 72. Restore Points

Before replacing or migrating an existing profile:

```text
Existing Profile
      ↓
Restore Point
      ↓
Migration
```

If migration fails:

```text
Restore Point
      ↓
Original Profile
```

---

# 73. Atomic Migration

Where practical, migration should be atomic.

```text
Old Profile
     │
     ├── Keep
     │
     └── Create Migrated Copy
               ↓
           Validate
               ↓
            Activate
```

The old version should not be destroyed until validation succeeds.

---

# 74. Migration Failure

Failure should produce:

```text
Migration Failed

Reason:
Engine state incompatible

Affected:
IndexedDB

Action:
Original profile preserved
```

Errors should be actionable rather than exposing internal implementation details unnecessarily.

---

# 75. Portability Testing

The portability system must test:

### Same Platform

```text
Windows → Windows
Linux → Linux
```

### Cross Platform

```text
Windows → Linux
Linux → Windows
macOS → Linux
```

### Same Engine

```text
Chromium → Chromium
Gecko → Gecko
```

### Cross Engine

```text
Chromium → Gecko
Gecko → Chromium
```

### Deployment

```text
Desktop → Server
Desktop → VPS
Server → Server
```

---

# 76. Portability Test Matrix

```text
                 Target
             Desktop  Server  VPS
Source
Desktop         ✓       ✓      ✓
Server          ✓       ✓      ✓
VPS             ✓       ✓      ✓
```

Each combination must validate:

```text
Metadata
Configuration
Browser State
Extensions
Secrets
Automation
Agent References
Tasks
Permissions
```

---

# 77. User Experience

The user should not need to understand portability internals.

Instead of:

```text
IndexedDB schema incompatible
```

show:

```text
This profile needs a browser-state migration
before it can be used on this server.
```

Advanced users may access technical details.

---

# 78. Portability Workflow

Ideal user experience:

```text
Select Profile
      ↓
Move / Export
      ↓
Choose Destination
      ↓
Compatibility Check
      ↓
Show Report
      ↓
Confirm
      ↓
Transfer
      ↓
Migrate
      ↓
Validate
      ↓
Ready
```

---

# 79. Desktop → Cloud Example

```text
User creates:

Client A
   │
   ├── Chromium
   ├── Extensions
   ├── Browser State
   ├── Network Policy
   └── Agent Policy
          │
          ↓
      "Move to Server"
          │
          ↓
    Compatibility Check
          │
          ↓
       Transfer
          │
          ↓
       Migration
          │
          ↓
      Server Profile
          │
          ↓
      Agent Available
```

The user should not need to manually recreate the profile.

---

# 80. Cloud → Desktop Example

```text
Cloud Server
      ↓
Select Profile
      ↓
Export / Restore
      ↓
Desktop
      ↓
Compatibility Check
      ↓
Migration
      ↓
Profile Ready
```

The user may then interact with the profile locally.

---

# 81. Portability and CLI Hosting

Technical users may use Keres CLI to maintain portable infrastructure.

Example:

```text
Desktop
   ↓
keres profile export
   ↓
scp / secure transfer
   ↓
Cloud VPS
   ↓
keres profile import
```

Keres should make this possible without requiring manual browser-directory manipulation.

---

# 82. Portability and Server Hosting

A profile created on Windows should be deployable to a Linux server when its requirements are compatible.

```text
Windows Desktop
      ↓
Logical Profile Package
      ↓
Linux Keres Server
      ↓
Linux Browser Runtime
```

Platform-specific components must be adapted or reported.

---

# 83. What Portability Guarantees

Keres can guarantee:

```text
✓ Profile identity
✓ Supported configuration
✓ Supported metadata
✓ Supported browser state
✓ Supported extensions
✓ Agent/task references
```

when compatibility requirements are satisfied.

---

# 84. What Portability Cannot Guarantee

Keres cannot guarantee:

```text
✗ Identical hardware
✗ Identical GPU
✗ Identical operating-system behavior
✗ Identical external network
✗ Identical website behavior
✗ Website session survival in every case
✗ Native integration portability
```

These limitations must be communicated clearly.

---

# 85. Architectural Rule

**Profile portability means reconstructing a compatible logical browser environment on a different Keres runtime—not blindly copying a browser directory from one machine to another.**

```text
                    Source
                  Keres Profile
                        │
                        ↓
                 Portable Package
                        │
              ┌─────────┴─────────┐
              ↓                   ↓
        Compatibility         Integrity
           Check                Check
              │                   │
              └─────────┬─────────┘
                        ↓
                    Migration
                        ↓
                  Target Runtime
                        │
              ┌─────────┴─────────┐
              ↓                   ↓
          Chromium              Gecko
              │                   │
              └─────────┬─────────┘
                        ↓
                 Target Profile
                        │
                        ↓
                   Validation
```

The portability layer must preserve what is semantically portable, migrate what can safely be transformed, explicitly identify what cannot move, and never silently discard important profile state.

```
```
