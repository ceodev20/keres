Stage 18 — Updates & Distribution

Keres Browser

---

1. Purpose

Stage 18 establishes the production-grade installation, update, runtime distribution, rollback, and release infrastructure for Keres.

By this stage, Keres has become a complex platform containing:

- Desktop application
- Chromium runtime
- Gecko runtime
- Profile system
- Agent runtime
- MCP
- Automation APIs
- AI providers
- Connectors
- PWA/remote interfaces
- CLI/server components

Updating such a system cannot be treated as simply replacing the Keres executable.

The goal is:

«Keres should be easy to install, safe to update, difficult to break, and capable of recovering from a failed update.»

---

2. Core Principle

«Updates must preserve user data, preserve profile integrity, and remain reversible whenever practical.»

The update system must never assume that an update is successful merely because the new binary starts.

A successful update means:

Download
   ↓
Verify
   ↓
Install
   ↓
Migrate
   ↓
Validate
   ↓
Start
   ↓
Health Check
   ↓
Commit

---

3. Distribution Architecture

Keres consists of multiple independently versioned components.

                    KERES DISTRIBUTION
                           │
          ┌────────────────┼────────────────┐
          │                │                │
          ▼                ▼                ▼
      Desktop App      Browser Runtimes   CLI/Server
          │                │                │
          ▼                ▼                ▼
        Tauri          Chromium/Gecko    Server Runtime
          │
          ▼
     Agent Runtime

The distribution system should understand each component independently.

---

4. Component Versioning

Each major component should have an identifiable version.

Example:

Keres Application     1.8.0
Chromium Runtime      128.x
Gecko Runtime         142.x
Agent Runtime         1.4.0
Profile Schema         3
Automation API         2

The exact versioning strategy may evolve, but compatibility must always be explicit.

---

5. Update Channels

Keres should support release channels.

Recommended initial channels:

Stable
Beta
Nightly

Stable

For normal users.

Beta

For users who want upcoming features.

Nightly

For developers and advanced testers.

---

6. Channel Selection

Users should not need to understand build infrastructure.

Normal UX:

Updates

Channel
[ Stable ▼ ]

✓ Automatically keep Keres updated

Advanced users can access:

Beta
Nightly

---

7. Update Types

Keres should distinguish:

Application updates

Keres Desktop

Engine updates

Chromium
Gecko

Agent runtime updates

Agent Runtime

Security updates

Security Fix

Data migrations

Profile Schema
Configuration Schema

---

8. Independent Engine Updates

Browser engines should be independently manageable where practical.

Example:

Keres
  1.8.0

Chromium
  128.0

Gecko
  142.0

Updating Chromium should not necessarily require rebuilding the entire Keres application.

---

9. Compatibility Matrix

Keres should maintain compatibility information.

Example:

Keres 1.8
 ├── Chromium 128 ✓
 ├── Chromium 129 ✓
 ├── Gecko 142 ✓
 └── Gecko 143 ⚠

The runtime manager should prevent unsupported combinations.

---

10. Update Manifest

Updates should be described by a signed manifest.

Conceptually:

Update Manifest
├── Version
├── Component
├── Platform
├── Architecture
├── Package
├── Hash
├── Signature
├── Minimum Keres Version
├── Maximum Compatible Version
└── Release Channel

---

11. Update Discovery

Keres periodically checks for available updates.

The check should return:

Current
Available
Required
Blocked

Example:

Keres is up to date.

Chromium update available.

[ Review update ]

---

12. Update Security

Every update package must be verified before installation.

Conceptually:

Package
   ↓
Hash verification
   ↓
Signature verification
   ↓
Publisher verification
   ↓
Compatibility verification
   ↓
Install

Never install an invalid package merely because it was downloaded from an expected URL.

---

13. Package Integrity

Packages should have cryptographic integrity metadata.

The system should detect:

- Corrupted downloads
- Partial downloads
- Modified packages
- Unexpected package contents

---

14. Publisher Verification

The updater should verify that the package comes from the expected publisher.

This protects against:

Compromised CDN
Man-in-the-middle attack
Tampered package
Unexpected binary replacement

---

15. Secure Transport

Update discovery and downloads should use authenticated encrypted transport.

The update mechanism should not depend solely on TLS for package authenticity.

The package itself should be independently verifiable.

---

16. Download Manager

The update system should support:

- Resumable downloads
- Retry
- Timeout
- Partial download recovery
- Download cancellation
- Bandwidth-aware behavior

---

17. Background Downloads

Large browser runtimes should preferably download in the background.

Example:

Chromium update available

Downloading...
██████████████░░░░ 72%

You can continue using Keres.

---

18. Installation Timing

Not every update should interrupt active work.

For example:

Agent currently running
        ↓
Update downloaded
        ↓
Wait
        ↓
Task completed
        ↓
Install

Users should not unexpectedly lose an active browser session.

---

19. Safe Restart

When an update requires restart:

Update ready

Keres needs to restart.

[ Restart now ]
[ Later ]

For security-critical updates, Keres may require stronger enforcement depending on severity.

---

20. Update Lock

Only one update operation should run for a component at a time.

Prevent:

Update Process A
       +
Update Process B

from simultaneously modifying the same runtime.

---

21. Atomic Installation

Where practical, updates should use atomic replacement.

Conceptually:

Old
 ├── current/

New
 ├── staging/

Validate
 ↓

Switch
 ↓

New becomes current

This reduces the risk of partially installed runtimes.

---

22. Staging Directory

Updates should first be installed into a temporary/staging location.

Example:

runtime/
├── current/
├── staging/
└── backup/

The new runtime must pass validation before becoming active.

---

23. Health Checks

After installation:

New Runtime
   ↓
Launch
   ↓
Health Check
   ↓
Capability Check
   ↓
Compatibility Check

If the runtime fails, the update should not be considered successful.

---

24. Application Health Check

After updating the desktop application, validate:

- Application launch
- Rust backend
- Frontend
- Storage
- IPC
- Configuration
- Profile repository
- Runtime manager

---

25. Browser Runtime Health Check

Validate:

- Engine launches
- Profile opens
- Automation connection works
- CDP/BiDi works
- Storage works
- Network works
- Required capabilities exist

---

26. Agent Runtime Health Check

Validate:

- Agent runtime starts
- Tool registry loads
- Permission system loads
- AI provider configuration loads
- Scheduler remains functional
- Connectors remain accessible

---

27. Automatic Rollback

If an update fails validation:

New Version
    ↓
Health Check
    ↓
FAILED
    ↓
Rollback
    ↓
Previous Version
    ↓
Health Check

The previous working version should remain available until the new version is proven healthy.

---

28. Rollback Conditions

Possible rollback triggers:

- Application fails to start
- Browser runtime crashes repeatedly
- Profile cannot open
- Automation API unavailable
- Agent runtime fails
- Critical migration fails
- Security validation fails
- Required component missing

---

29. Rollback State

The update system should track:

Previous version
Current version
Candidate version
Update state
Health status
Rollback availability

---

30. Rollback Retention

Do not immediately delete the previous version.

Keep a rollback copy until the new version has successfully passed a defined health period.

---

31. Profile Safety

Updates must never casually modify profile data.

Before migrations:

Profile
   ↓
Compatibility Check
   ↓
Backup / Recovery Point
   ↓
Migration
   ↓
Validation

---

32. Schema Migrations

Profile and configuration schemas should be versioned.

Example:

Profile Schema 1
       ↓
Migration
       ↓
Profile Schema 2

---

33. Migration Failure

If migration fails:

Migration
   ↓
FAILED
   ↓
Restore previous state
   ↓
Mark profile requiring attention

Never leave a profile half-migrated.

---

34. Backward Compatibility

Where practical, newer Keres versions should understand older profile formats.

The system should clearly distinguish:

Compatible
Migration required
Unsupported
Corrupt

---

35. Forward Compatibility

Older Keres versions should not attempt to open newer profile formats blindly.

Example:

Profile Schema 5
        ↓
Keres supporting Schema 4
        ↓
BLOCK

rather than risking corruption.

---

36. Profile Backup Before Migration

For high-risk migrations, Keres should create a recovery point.

The user should not need to manually understand the migration process.

UX:

Preparing update...

✓ Profile backup created
✓ Configuration backup created
✓ Update downloaded

---

37. User Data Preservation

Updates must preserve:

- Profiles
- Agent definitions
- Tasks
- Schedules
- Connectors
- Settings
- Permissions
- Notification preferences
- Local memory where applicable

---

38. Secrets Preservation

Secrets should remain protected during migration.

Never:

Decrypt
 ↓
Write plaintext
 ↓
Re-encrypt

unless absolutely necessary.

Prefer secure migration mechanisms.

---

39. Agent Compatibility

Agent definitions may evolve.

Example:

Agent Definition v2
        ↓
Keres v3

The system should migrate or explicitly report incompatibility.

---

40. Permission Migration

Security policies must receive special treatment.

An update must never silently grant an agent new capabilities.

If a new capability is introduced:

New capability
      ↓
Default = denied
      ↓
User chooses whether to enable

---

41. Scheduler Compatibility

Existing scheduled tasks must survive updates.

Validate:

- Schedule
- Profile
- Agent
- Permissions
- Connector
- AI provider

before re-enabling a scheduled task.

---

42. Connector Compatibility

Connector APIs can change.

Keres should detect:

Connected
Requires reauthentication
Unsupported
Disabled

rather than silently failing.

---

43. AI Provider Compatibility

Provider configuration should survive updates.

If a provider changes its API:

Provider
 ↓
Adapter version
 ↓
Compatibility check

Provider credentials should remain protected.

---

44. MCP Compatibility

MCP clients should be protected from breaking changes.

Maintain:

- Protocol compatibility
- Tool schemas
- Capability discovery
- Version negotiation

---

45. Automation API Compatibility

Keres should version its automation API.

Breaking changes should be deliberate.

Example:

Automation API v1
Automation API v2

Adapters can preserve compatibility where practical.

---

46. Runtime Compatibility

The runtime manager must ensure:

Application
    ↕
Runtime
    ↕
Engine
    ↕
Automation

all use compatible versions.

---

47. Engine Rollback

Chromium and Gecko should have independent rollback capability where practical.

Example:

Chromium 129
   ↓
Problem detected
   ↓
Rollback
   ↓
Chromium 128

without necessarily rolling back the entire Keres application.

---

48. Engine Release Testing

Before an engine update becomes Stable:

- Launch tests
- Profile tests
- Automation tests
- Network tests
- Storage tests
- Fingerprint consistency tests
- MCP tests
- Agent tests

should pass.

---

49. Canary Engine Releases

New engines can initially be released to:

Nightly
 ↓
Beta
 ↓
Stable

This allows regressions to be detected before broad deployment.

---

50. Update Policies

Users should be able to choose a simple policy.

Example:

Updates

○ Automatic
○ Ask me
○ Manual

Advanced options can expose component-level policies.

---

51. Security Update Policy

Security updates may follow a separate policy.

Example:

Security updates

✓ Install automatically

Users should understand when an update is mandatory.

---

52. Offline Updates

Keres should support environments where internet access is restricted.

Possible mechanism:

Offline Package
      ↓
Integrity Verification
      ↓
Compatibility Check
      ↓
Install

---

53. Enterprise Offline Distribution

Enterprise administrators may distribute approved packages internally.

Keres Update Package
        ↓
Enterprise Repository
        ↓
Managed Devices

---

54. Update Repository

The distribution architecture should support configurable update sources where enterprise requirements justify it.

Possible sources:

Official Keres Repository
Enterprise Repository
Offline Package

---

55. CLI Updates

The CLI/server must support controlled updates.

Example:

keres update
keres update --check
keres update --rollback
keres version

The CLI must use the same package verification rules as the desktop application.

---

56. Server Upgrade Strategy

Remote Keres servers should support safe deployment.

Conceptually:

New Version
    ↓
Staging
    ↓
Health Check
    ↓
Traffic Switch
    ↓
Monitor

---

57. Server Rollback

If the new server version becomes unhealthy:

New Server
    ↓
Failure
    ↓
Previous Version
    ↓
Traffic restored

---

58. Database Migration Safety

Server upgrades may require database migrations.

Use:

Backup
 ↓
Migration
 ↓
Validation
 ↓
Application start

Destructive migrations should be carefully planned.

---

59. Zero-Downtime Considerations

Enterprise deployments may eventually support rolling upgrades.

Example:

Load Balancer
      │
 ┌────┴────┐
 ▼         ▼
Server A  Server B
  v1        v1

Update A

Server A  Server B
  v2        v1

Validate

Server A  Server B
  v2        v2

---

60. Deployment Compatibility

The deployment system must verify:

- OS
- CPU architecture
- Required libraries
- Runtime versions
- Storage
- Memory
- Database version

before installation.

---

61. Platform Support

The distribution system should account for supported platforms.

Potential desktop targets:

Windows
macOS
Linux

Potential server targets:

Linux
Containers
Cloud VMs

The exact support matrix should be maintained separately.

---

62. Architecture Packages

Packages should be architecture-specific.

Examples:

x86_64
ARM64

Keres must never install an incompatible binary.

---

63. Installer

Desktop installers should:

- Detect existing installation
- Preserve user data
- Verify package
- Install required components
- Register application
- Create shortcuts where appropriate
- Support uninstall
- Support rollback/recovery

---

64. First Launch

After installation:

Welcome to Keres

✓ Application ready
✓ Browser runtime ready
✓ Agent runtime ready

Create your first profile

Do not overwhelm users with technical setup.

---

65. Runtime Download Strategy

Keres may choose between:

Bundled

Runtime included with installer.

On-demand

Runtime downloaded after installation.

Hybrid

Core runtime bundled, additional engines downloaded when selected.

The architecture should support all three strategies where practical.

---

66. Runtime Storage

Runtime binaries should live separately from user data.

Conceptually:

Keres/
├── app/
├── runtimes/
│   ├── chromium/
│   └── gecko/
├── profiles/
├── agents/
└── data/

An application update must not accidentally replace profile data.

---

67. Disk Management

Large browser runtimes can consume significant storage.

Keres should provide:

Storage

Chromium     420 MB
Gecko        510 MB
Cache        1.2 GB

[ Manage ]

---

68. Runtime Cleanup

Unused engine versions may eventually be removable.

Example:

Chromium 127
No longer required

[ Remove ]

Never remove the active runtime.

---

69. Update Notifications

Notifications should be concise.

Example:

Keres update ready

Version 1.9.0

Security improvements
Browser runtime updates
Agent reliability improvements

[ Update ]
[ Later ]

---

70. Enterprise Update UX

Administrators may see:

Updates

Current: 1.9.0
Required: 1.9.1

Policy:
Managed by organization

Status:
Scheduled for tonight

---

71. Release Metadata

Each release should contain:

- Version
- Release channel
- Supported platforms
- Components
- Compatibility information
- Security status
- Migration requirements
- Release notes

---

72. Release Notes

Normal users should receive simplified release notes.

Example:

What's new

✓ Faster browser startup
✓ Improved agent reliability
✓ Better notifications
✓ Security improvements

Technical release notes can be available separately.

---

73. Update Observability

The system should record:

Update started
Download completed
Verification completed
Install started
Migration started
Health check
Success / failure
Rollback

---

74. Update Diagnostics

When an update fails, users should receive useful information.

Bad:

Error 0x8921

Better:

Keres couldn't complete the update.

Your previous version is still working.

[ Retry ]
[ View details ]

---

75. Failed Update Recovery

The update system must prioritize keeping Keres usable.

Update failed
      ↓
Restore previous version
      ↓
Verify
      ↓
Start Keres
      ↓
Notify user

---

76. Corrupt Installation Recovery

If the installation itself becomes corrupted:

Repair Keres
      ↓
Verify installation
      ↓
Restore missing components
      ↓
Validate profiles

---

77. Repair Mode

Keres should eventually provide a recovery mode capable of repairing:

- Application files
- Runtime files
- Configuration
- Installation metadata

without deleting user profiles.

---

78. Safe Uninstall

Uninstall should clearly distinguish:

Remove application

from:

Delete profiles and user data

User data should not be silently destroyed.

---

79. Data Export Before Uninstall

Where appropriate:

Before uninstalling:

Would you like to export your profiles and agents?

[ Export & Continue ]
[ Continue ]
[ Cancel ]

---

80. Version Pinning

Advanced and enterprise users may need to pin a runtime.

Example:

Chromium
Version: 128
Policy: Pinned

This should be an explicit advanced feature.

---

81. Security Exceptions

Version pinning must not silently prevent critical security updates.

If a pinned component becomes critically unsafe:

Pinned version has a critical security issue.

[ Update ]
[ Review policy ]

---

82. Update Policy Engine

The update system should evaluate:

Current version
Available version
Channel
Compatibility
Security severity
User policy
Enterprise policy

before deciding whether an update can be installed.

---

83. Update State Machine

AVAILABLE
    ↓
DOWNLOADING
    ↓
VERIFYING
    ↓
STAGING
    ↓
MIGRATING
    ↓
INSTALLING
    ↓
HEALTH_CHECK
    │
    ├── SUCCESS → COMMITTED
    │
    └── FAILURE → ROLLBACK

---

84. Interrupted Update

If the computer shuts down during an update:

Interrupted
   ↓
Detect incomplete state
   ↓
Discard invalid staging
   ↓
Restore known-good version
   ↓
Restart normally

---

85. Crash During Migration

If Keres crashes during migration:

Migration interrupted
        ↓
Recovery point
        ↓
Restore
        ↓
Retry migration

The migration system must be designed to be recoverable.

---

86. Update Concurrency

Only one migration or installation operation should modify a given resource at a time.

Profile migrations should also use locking to prevent concurrent corruption.

---

87. Update Permissions

Only authorized users/processes should be able to modify Keres runtime binaries.

This protects against malicious local modification.

---

88. Runtime Integrity Monitoring

Keres may periodically verify critical runtime files.

If unexpected modification is detected:

Runtime integrity issue detected.

[ Repair ]

---

89. Distribution Security Boundary

The updater itself is security-sensitive.

It should have minimal privileges necessary to:

- Verify packages
- Replace application files
- Replace runtime files
- Perform migrations

It should not expose arbitrary privileged operations to agents.

---

90. Agent Restrictions

Agents must never be able to:

Install Keres updates
Modify runtime binaries
Disable update verification
Change security policies

unless an explicitly authorized administrative workflow exists.

---

91. Update API

The update system should expose structured operations such as:

checkUpdates()
downloadUpdate()
verifyUpdate()
stageUpdate()
installUpdate()
rollbackUpdate()
getUpdateStatus()

These should be permission-controlled.

---

92. Update Events

Components should be able to observe:

update.available
update.download.started
update.download.completed
update.verification.completed
update.install.started
update.health_check
update.completed
update.failed
update.rollback

---

93. Update Audit

Security-sensitive update actions should be auditable.

Example:

2026-08-20 09:12
Chromium 129 installed
Actor: Keres Updater
Result: Success

---

94. Testing Strategy

Unit Tests

- Manifest parsing
- Version comparison
- Compatibility rules
- State transitions
- Hash verification

Integration Tests

- Download
- Installation
- Migration
- Rollback
- Runtime switching

Failure Tests

- Corrupt package
- Interrupted download
- Invalid signature
- Crash during install
- Crash during migration
- Disk full
- Permission failure

---

95. Update Chaos Testing

Intentionally simulate:

Power loss
Process crash
Network interruption
Disk full
Corrupted package
Invalid runtime
Failed migration

The system should recover to a known-good state.

---

96. Stage 18 Deliverables

Distribution

- Installers
- Package manager integration where appropriate
- Runtime distribution
- Platform packages
- Architecture detection

Update System

- Update discovery
- Update manifest
- Secure download
- Package verification
- Staging
- Installation
- Health checks
- Rollback

Runtime Management

- Independent engine updates
- Runtime compatibility
- Runtime version management
- Runtime integrity
- Runtime cleanup

Data Safety

- Schema versioning
- Profile migrations
- Agent migrations
- Configuration migrations
- Recovery points
- Migration rollback

Desktop

- Update UI
- Background downloads
- Restart management
- Repair mode
- Uninstall/recovery

Server / CLI

- CLI updates
- Server deployment
- Server rollback
- Database migration safety
- Offline packages

Enterprise

- Managed updates
- Update policies
- Version pinning
- Enterprise repositories
- Centralized deployment

Testing

- Update regression tests
- Failure recovery tests
- Migration tests
- Runtime compatibility tests
- Security verification tests
- Chaos testing

---

97. Exit Criteria

Stage 18 is complete when:

- Keres can be safely installed on supported platforms.
- Updates can be discovered automatically.
- Packages are cryptographically verified.
- Updates can be downloaded without interrupting active work.
- Application updates preserve user data.
- Browser runtime updates can be managed independently.
- Profile migrations are versioned and recoverable.
- Agent configurations survive updates.
- Scheduled tasks survive updates.
- Connector configurations survive updates.
- AI provider configurations survive updates.
- MCP compatibility is maintained.
- Failed updates automatically recover where possible.
- Previous working versions remain available for rollback.
- Interrupted updates do not leave broken installations.
- Runtime compatibility is validated before activation.
- Security updates can be prioritized.
- Offline update packages are supported.
- CLI/server deployments have controlled upgrade paths.
- Enterprise deployments can enforce update policies.
- Users are not overwhelmed by technical update details.
- Advanced users can inspect update diagnostics.
- Agents cannot modify Keres's own update/security infrastructure.
- Uninstall does not silently destroy user data.
- The update system has been tested against realistic failure scenarios.

---

98. Final Architecture

                    KERES UPDATE SYSTEM
                           │
                           ▼
                    UPDATE DISCOVERY
                           │
                           ▼
                    SIGNED MANIFEST
                           │
                           ▼
                    DOWNLOAD MANAGER
                           │
                           ▼
                    INTEGRITY CHECK
                           │
                           ▼
                  COMPATIBILITY CHECK
                           │
                           ▼
                       STAGING
                           │
             ┌─────────────┴─────────────┐
             │                           │
       DATA MIGRATION              RUNTIME UPDATE
             │                           │
             └─────────────┬─────────────┘
                           │
                           ▼
                      INSTALLATION
                           │
                           ▼
                      HEALTH CHECK
                           │
                 ┌─────────┴─────────┐
                 │                   │
              SUCCESS              FAILURE
                 │                   │
                 ▼                   ▼
             COMMIT              ROLLBACK
                 │                   │
                 └─────────┬─────────┘
                           ▼
                         AUDIT

---

99. Core Rule

«Never replace a working Keres installation with an unverified candidate.»

The update system should always maintain a known-good recovery path.

The user should experience:

Update available
       ↓
Update
       ↓
Done

while Keres internally handles:

verification
compatibility
staging
migration
installation
health checks
rollback
integrity

The complexity belongs in the platform—not in the user's workflow.