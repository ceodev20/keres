Keres — Cloud Sync Architecture

Version: 1.0
Date: August 2026
Status: Architecture
Scope: Desktop ↔ Cloud synchronization of Keres profiles, agents, tasks, configuration, and execution state

---

1. Purpose

This document defines how Keres synchronizes data between a user's local Keres installation and a remote Keres instance.

The goal is to make cloud synchronization feel like a simple product action while preserving:

- Profile isolation
- Data ownership
- Security
- Version compatibility
- Conflict handling
- Offline operation
- Explicit user control
- Runtime independence
- Provider independence

The primary user experience should be:

«Push to Cloud»

rather than requiring users to understand deployment, databases, APIs, file transfers, or server administration.

---

2. Core Principle

Cloud synchronization is a data synchronization system, not a deployment system.

Deployment answers:

«"How do I create and install a Keres environment?"»

Sync answers:

«"How do I move and keep selected Keres data consistent between environments?"»

These systems must remain separate.

Deployment

Provider
   ↓
Server
   ↓
Keres Installation


Synchronization

Desktop
   ↓
Sync Engine
   ↓
Cloud Keres

---

3. Architectural Position

Cloud Sync sits above the storage layer and below the user-facing experience.

Keres UX
    ↓
Sync Manager
    ↓
Sync Protocol
    ↓
Remote Keres API
    ↓
Remote Sync Manager
    ↓
Remote Storage

The sync layer must not directly manipulate another machine's filesystem.

---

4. Supported Environments

Cloud Sync should support:

Desktop
   ↕
Local Server
   ↕
Dedicated Server
   ↕
Cloud Keres Instance

The synchronization protocol should remain independent of where the remote Keres instance is physically hosted.

---

5. Ownership Model

The user owns the data.

User
 │
 ├── Desktop Data
 │
 └── Cloud Data

The infrastructure provider owns the infrastructure.

Keres does not transfer ownership of user data to the infrastructure provider merely because the data is stored on that provider's server.

---

6. What Can Be Synchronized

Keres data should be classified into synchronization categories.

Portable Data

Examples:

- Profiles
- Profile metadata
- Profile configuration
- Browser identity configuration
- Agents
- Agent definitions
- Tasks
- Schedules
- Connector configuration metadata
- AI provider configuration metadata
- User preferences

Execution State

Examples:

- Running task state
- Agent state
- Scheduler state
- Task history
- Execution history
- Pending approvals

Sensitive Data

Examples:

- Cookies
- Session storage
- Authentication state
- API keys
- Connector credentials
- AI provider credentials
- Provider credentials

Machine-Specific State

Examples:

- Browser process IDs
- Local paths
- Temporary files
- OS-specific runtime state
- Hardware-specific configuration
- Local caches
- Active window state

Machine-specific state must not be blindly synchronized.

---

7. Sync Classification

Every resource should declare a sync policy.

SYNCABLE
SYNCABLE_IF_ENCRYPTED
LOCAL_ONLY
REMOTE_ONLY
EXECUTION_STATE
USER_SELECTED

Example:

Profile
 ├── Identity          → SYNCABLE
 ├── Configuration     → SYNCABLE
 ├── Cookies           → SYNCABLE_IF_ENCRYPTED
 ├── Session Storage   → SYNCABLE_IF_ENCRYPTED
 ├── Cache             → LOCAL_ONLY
 └── Process State     → LOCAL_ONLY

---

8. User-Controlled Sync

Keres should never silently synchronize sensitive profile data merely because a cloud instance exists.

The user should explicitly choose what is synchronized.

Example:

Push to Cloud

What do you want to push?

☑ Profile
☑ Browser Identity
☑ Agent
☑ Tasks
☐ Login Sessions
☐ Cookies

For advanced users:

Advanced

Profile Data
Identity
Cookies
Local Storage
Session Storage
Extensions
Agent Memory
Execution History

---

9. Simple UX

The normal workflow should be:

Profile
   ↓
[ Push to Cloud ]
   ↓
Choose Cloud Instance
   ↓
Choose Data
   ↓
Review
   ↓
[ Push ]
   ↓
Complete

The user should not need to understand synchronization protocols.

---

10. Push vs Sync

Keres should distinguish between two operations.

Push

One-way transfer:

Desktop
   ↓
Cloud

Sync

Two-way reconciliation:

Desktop
   ↕
Cloud

Push should be the simplest operation and the default entry point.

Full bidirectional synchronization should be introduced only when the data model and conflict handling are mature enough.

---

11. Pull

Keres should support explicit pull operations.

Cloud
  ↓
Desktop

Example:

Cloud Profile

[ Pull to This Computer ]

The user should receive a clear warning if the operation could overwrite local changes.

---

12. Bidirectional Sync

Once supported:

Desktop
    │
    ├── Local Changes
    │
    ▼
 Sync Engine
    ▲
    │
    ├── Remote Changes
    │
Cloud

The sync engine determines:

- what changed
- who changed it
- whether changes conflict
- which version is authoritative
- whether user intervention is required

---

13. Resource Identity

Every synchronizable resource must have a stable global identifier.

Example:

Profile ID:
profile_01J...

Agent ID:
agent_01J...

Task ID:
task_01J...

IDs must remain stable across environments.

A profile copied from Desktop to Cloud should retain its logical identity.

---

14. Resource Metadata

Each synchronized resource should carry metadata.

Resource

ID
Type
Version
Created At
Updated At
Owner
Origin
Revision
Sync Policy
Encryption Policy

Example:

Profile
 ├── ID
 ├── Revision: 17
 ├── Origin: Desktop
 └── Last Modified: Desktop

---

15. Revision Model

Resources should use revisions.

Profile
Revision 1
   ↓
Revision 2
   ↓
Revision 3

A synchronization operation should specify:

Base Revision
Local Revision
Remote Revision

This allows Keres to detect concurrent changes.

---

16. Change Sets

Keres should synchronize changes rather than blindly replacing entire datasets wherever practical.

Example:

Change Set

Profile
 ├── Identity changed
 ├── Proxy changed
 └── Name unchanged

This reduces:

- transfer size
- conflict surface
- unnecessary overwrites

---

17. Sync Protocol

Conceptually:

Client
  ↓
Authenticate
  ↓
Identify Instance
  ↓
Request Sync Manifest
  ↓
Compare Revisions
  ↓
Create Change Set
  ↓
Transfer
  ↓
Validate
  ↓
Apply
  ↓
Commit
  ↓
Return New Revision

---

18. Sync Manifest

Before transferring large data, Keres should exchange manifests.

Desktop Manifest
       ↕
Cloud Manifest

Manifest entries may include:

Resource ID
Revision
Content Hash
Size
Modified At
Sync Policy

The manifest allows Keres to determine what actually needs to move.

---

19. Content Hashing

Synchronizable objects should have content hashes.

Example:

Profile
Revision: 12
Hash: SHA-256(...)

Hashes provide:

- change detection
- integrity verification
- duplicate detection
- transfer optimization

---

20. Large Profile Transfer

Large data should not necessarily be sent as one request.

Use chunked transfer.

Profile
   ↓
Package
   ↓
Chunk 1
Chunk 2
Chunk 3
...
Chunk N
   ↓
Reassemble
   ↓
Verify

Interrupted transfers should resume from the last confirmed chunk.

---

21. Transfer Encryption

All synchronization traffic must use secure transport.

Desktop
   │
   │ TLS
   ▼
Cloud Keres

Sensitive packages should additionally use application-level encryption where appropriate.

This protects sensitive profile data even when stored on infrastructure that Keres does not control.

---

22. End-to-End Encryption

For highly sensitive profile state, Keres should support an architecture where encryption occurs before data leaves the user's trusted environment.

Desktop
   ↓
Encrypt
   ↓
Cloud
   ↓
Store Encrypted Data

The remote Keres instance receives only the minimum plaintext required for execution.

The exact boundary should depend on the resource.

---

23. Profile Encryption

Profiles containing authentication state require special treatment.

Examples:

Cookies
Session Storage
Authentication Tokens
Local Storage

These should never be treated like ordinary profile metadata.

Possible policy:

Profile Configuration
→ Normal Sync

Authentication State
→ Explicit User Approval
→ Encrypted Transfer

---

24. Cloud Profile Activation

A profile should not become active immediately after raw data transfer.

Instead:

Transfer
   ↓
Decrypt / Validate
   ↓
Schema Validation
   ↓
Profile Compatibility Check
   ↓
Runtime Compatibility Check
   ↓
Restore
   ↓
Health Check
   ↓
Activate

---

25. Profile Compatibility

Before synchronization, Keres should compare:

Keres Version
Profile Schema
Engine Version
Engine Variant
Fingerprint Schema
Platform Compatibility

If incompatible:

Profile cannot be synchronized

Reason:
The destination runtime does not support this profile version.

[ Upgrade Destination ]
[ Cancel ]

---

26. Machine-Specific State

Machine-specific information must never overwrite destination state blindly.

Example:

Desktop Path
C:\Users\User\Keres\Profiles\123

must not be copied as a cloud path.

Instead:

Portable Profile
      ↓
Destination Adapter
      ↓
Cloud Storage Path

---

27. Conflict Model

Conflicts can occur when:

Desktop changes Profile
        +
Cloud changes same Profile
        ↓
Conflict

Keres should detect this before overwriting data.

---

28. Conflict Types

Metadata Conflict

Example:

Desktop:
Profile name = Work

Cloud:
Profile name = Client

Configuration Conflict

Example:

Desktop:
Proxy A

Cloud:
Proxy B

Execution Conflict

Example:

Desktop:
Task running

Cloud:
Task modified

Sensitive-State Conflict

Example:

Desktop:
Session state A

Cloud:
Session state B

Sensitive conflicts should never be silently merged.

---

29. Conflict Resolution

Simple conflicts may use:

Keep Local
Keep Cloud
Create Copy

Advanced users may see:

Compare Changes

Example:

Profile changed in two locations.

○ Keep Desktop version
○ Keep Cloud version
○ Create a new copy

---

30. Avoid Automatic Merging of Browser State

Browser state is particularly difficult to merge safely.

Keres should avoid attempting to intelligently merge:

- cookies
- session storage
- authentication state
- browser databases
- browser caches

Instead:

Keep Local
Keep Cloud
Replace

or require explicit user selection.

---

31. Sync Transactions

Synchronization should be transactional.

Prepare
   ↓
Validate
   ↓
Transfer
   ↓
Stage
   ↓
Verify
   ↓
Commit

If commit fails:

Rollback

The destination should never be left with a partially applied profile.

---

32. Sync Journal

The sync engine should maintain a local journal.

Sync Journal

Operation ID
Resource ID
Source Revision
Destination Revision
Operation
Status
Timestamp

Example:

sync_123
Profile abc
17 → 18
Push
Completed

The journal supports:

- recovery
- debugging
- audit
- resumable operations

---

33. Offline Behavior

Desktop Keres must continue working when offline.

If a sync cannot happen:

Offline

Your changes are safe locally.

[ Retry Sync ]

Local data must not be lost because the cloud is unavailable.

---

34. Sync Queue

Pending synchronization operations may be queued.

Local Change
    ↓
Sync Queue
    ↓
Network Available
    ↓
Sync

Users should be able to see pending operations.

Pending Sync
3 changes waiting

---

35. Sync Retry

Retryable failures:

- network timeout
- temporary provider failure
- server unavailable
- rate limiting

Non-retryable failures:

- authentication revoked
- incompatible schema
- permission denied
- invalid profile
- corrupted package

The retry system must distinguish these categories.

---

36. Sync Status

Every synchronized resource should have a visible status.

✓ Synced
↻ Syncing
● Local Changes
⚠ Conflict
✕ Sync Failed
○ Not Synced

The user should never need to inspect logs to understand synchronization status.

---

37. Cloud Instance Relationship

A user may have multiple Keres instances.

My Keres

Desktop
Cloud — London
Cloud — Frankfurt
Server — Office

Each instance has an identity.

Profiles may be assigned to one or more instances depending on synchronization policy.

---

38. Instance Selection

When pushing:

Push to Cloud

Choose destination

● Production
○ Development
○ Backup

The user should see friendly names rather than raw IP addresses.

---

39. Environment Labels

Instances should support:

Personal
Development
Staging
Production
Backup

This reduces accidental deployment to the wrong environment.

---

40. Profile Ownership

Profiles must retain ownership metadata.

Profile
 ├── Owner
 ├── Workspace
 ├── Created By
 └── Access Policy

When multi-user architecture becomes available, synchronization must respect workspace permissions.

---

41. Agent Synchronization

Agents should be synchronizable independently from browser profiles.

Agent
 ├── Definition
 ├── Instructions
 ├── Provider Configuration
 ├── Permissions
 └── Memory Policy

Provider secrets should not automatically be copied with the agent definition.

---

42. Agent Memory

Memory requires separate synchronization policies.

Possible categories:

Working Memory
Task Memory
Long-Term Memory
Execution History

Large memory stores should support:

- incremental sync
- selective sync
- retention policies
- encrypted transfer

---

43. Task Synchronization

Tasks should be portable.

Task
 ├── Agent
 ├── Profile
 ├── Goal
 ├── Schedule
 ├── Permissions
 └── Output Policy

The task definition can synchronize independently from execution state.

---

44. Running Tasks

Running tasks require special handling.

A task running on Desktop should not automatically be duplicated on Cloud.

Example:

Desktop
Task #123
RUNNING

Cloud
Task #123
STOPPED

If ownership is transferred:

Desktop
STOP
 ↓
Checkpoint
 ↓
Cloud
RESUME

Task migration should be explicit.

---

45. Scheduler Synchronization

Schedules must be synchronized separately from execution state.

Example:

Schedule

Every weekday
09:00
Timezone: Africa/Lagos

The scheduler on the destination should understand whether it owns execution.

---

46. Execution Ownership

Every task execution should have an execution owner.

Task
   ↓
Execution
   ↓
Owner Instance

Example:

Task:
Daily Lead Research

Execution Owner:
Cloud — Production

This prevents duplicate execution across multiple Keres instances.

---

47. Distributed Locking

Cloud execution may require distributed locks.

Example:

Task #123

Desktop requests execution
        ↓
Lock
        ↓
Cloud cannot execute simultaneously

Locks must have:

- owner
- timestamp
- expiration
- renewal
- recovery

---

48. Sync vs Execution

Synchronization should never accidentally start an agent.

Example:

Push Agent

must mean:

Transfer Agent Definition

not:

Start Agent

Activation must be explicit.

---

49. Deployment + Sync Relationship

The complete flow is:

Provider
   ↓
Infrastructure
   ↓
Keres Deployment
   ↓
Remote Keres Instance
   ↓
Cloud Sync
   ↓
Profiles / Agents / Tasks
   ↓
Execution

Deployment creates the destination.

Sync populates it.

Execution uses it.

---

50. Push-to-Cloud Complete Flow

The ideal user experience:

User
 ↓
Push to Cloud
 ↓
Select Instance
 ↓
Select Data
 ↓
Keres validates compatibility
 ↓
Keres prepares package
 ↓
Encrypt
 ↓
Transfer
 ↓
Verify
 ↓
Restore
 ↓
Health check
 ↓
Ready

The user sees:

Pushing to Production...

✓ Preparing
✓ Encrypting
✓ Uploading
✓ Verifying
✓ Restoring
✓ Checking compatibility

Complete

---

51. Sync API

The sync layer should expose provider-neutral operations.

Conceptually:

sync.manifest()

sync.compare()

sync.prepare()

sync.upload()

sync.download()

sync.validate()

sync.apply()

sync.commit()

sync.rollback()

sync.status()

The browser runtime must not depend on these operations.

---

52. Sync Events

The sync system should emit structured events.

sync.started
sync.manifest_created
sync.changes_detected
sync.transfer_started
sync.transfer_progress
sync.transfer_completed
sync.validation_started
sync.validation_failed
sync.commit_started
sync.completed
sync.conflict_detected
sync.failed
sync.cancelled

These events feed:

- Activity
- Notifications
- Audit
- PWA
- Remote Control

---

53. Cancellation

Users must be able to cancel long transfers.

Syncing...

[ Cancel ]

Cancellation should safely clean up temporary transfer state.

It must not corrupt the destination.

---

54. Integrity Verification

Before activation:

Transferred Package
        ↓
Hash Verification
        ↓
Schema Validation
        ↓
Signature / Integrity Validation
        ↓
Restore

If verification fails:

Sync failed

The transferred data could not be verified.

No changes were activated on the destination.

---

55. Data Compression

Large portable packages should be compressed before transfer where practical.

Data
 ↓
Package
 ↓
Compress
 ↓
Encrypt
 ↓
Transfer

Compression should occur before encryption.

---

56. Storage Efficiency

The sync system should eventually support:

- deduplication
- incremental changes
- content-addressed objects
- delta transfers
- compression
- garbage collection

These optimizations should not complicate the basic UX.

---

57. Cloud Storage Boundaries

Cloud synchronization storage should distinguish:

Durable Keres Data
Temporary Sync Data
Browser Runtime Data
Logs
Backups

Temporary synchronization packages should be deleted after successful commit according to retention policy.

---

58. Privacy

Keres should minimize cloud data.

The default principle should be:

«Do not synchronize data that does not need to be synchronized.»

Examples:

Browser Cache
→ Never synchronize

Temporary Runtime Files
→ Never synchronize

Profile Identity
→ Synchronize when selected

Authentication State
→ Explicitly selected and encrypted

---

59. Enterprise Sync Policies

Enterprise administrators may define policies such as:

Allow Profile Sync
Allow Credential Sync
Allow Agent Memory Sync
Allow Cross-Region Sync
Require Encryption
Require Approval
Retention Period

Policies must be enforced by the sync engine rather than only hidden in the UI.

---

60. Auditability

Sensitive synchronization operations should create audit events.

Example:

User: Alice
Action: Profile Push
Profile: Work-US
Source: Desktop
Destination: Production
Data: Identity + Configuration
Result: Success

Credential synchronization should receive stronger audit treatment.

---

61. Security Boundaries

The sync system must respect these boundaries:

User
 ↓
Keres Account
 ↓
Instance Authorization
 ↓
Sync Permission
 ↓
Resource Permission
 ↓
Data Transfer

An authenticated user should not automatically have permission to synchronize every resource.

---

62. Sync Authorization

Every operation should verify:

Who is requesting?
What resource?
Which source?
Which destination?
What data?
What operation?
Is it permitted?

---

63. Remote Instance Authorization

A Desktop instance must be explicitly authorized to sync with a remote instance.

Example:

Production

Connection request from:
Halabi's Desktop

[ Approve ]

Once trusted:

Desktop ↔ Production

The trust relationship should be revocable.

---

64. Revocation

Users should be able to revoke an instance.

Settings
 → Devices
 → Production
 → Revoke Access

After revocation:

Desktop
   X
Cloud

Future synchronization must fail.

---

65. Sync Security Failure

If authorization expires:

Cloud sync unavailable

Your Keres connection has expired.

[ Reconnect ]

Local data remains intact.

---

66. Version Upgrade

If a destination is older:

Desktop
Keres 1.4

Cloud
Keres 1.2

Keres should not blindly sync incompatible data.

Possible actions:

Cloud needs an update.

[ Update Cloud ]
[ Cancel ]

---

67. Forward and Backward Compatibility

The sync protocol should support explicit protocol versions.

KERES_SYNC_V1
KERES_SYNC_V2

Instances must negotiate a compatible protocol.

Desktop
Sync Protocol V2

Cloud
Sync Protocol V1

Negotiation
 ↓
Compatible subset

If no compatible protocol exists, synchronization must stop safely.

---

68. Sync Protocol Independence

The sync protocol must not depend on:

- Chromium
- Gecko
- CDP
- BiDi
- Playwright
- specific cloud providers

It is a Keres platform protocol.

---

69. Cloud Sync and Browser Engines

Browser engines are downstream consumers.

Sync
 ↓
Profile
 ↓
Runtime
 ↓
Engine

Sync should never need to know how Chromium or Gecko internally stores its process state.

---

70. Sync and Profile Portability

"PROFILE_PORTABILITY.md" defines how a profile is represented as a portable package.

"CLOUD_SYNC_ARCHITECTURE.md" defines how that package moves between Keres environments.

Profile Portability
        ↓
Portable Representation
        ↓
Cloud Sync
        ↓
Remote Keres

The two architectures should remain complementary.

---

71. Sync and Deployment

"DEPLOYMENT_ARCHITECTURE.md" defines how a Keres instance is created.

"CLOUD_SYNC_ARCHITECTURE.md" defines how Keres data is moved to that instance.

Neither system should absorb the responsibilities of the other.

---

72. Recommended Initial Implementation

Do not begin with full bidirectional synchronization.

Implement in this order:

Phase 1

Desktop
 ↓
Push
 ↓
Cloud

Support:

- Profiles
- Profile metadata
- Identity configuration
- Agents
- Tasks
- Selected configuration

Phase 2

Cloud
 ↓
Pull
 ↓
Desktop

Phase 3

Conflict detection.

Phase 4

Bidirectional synchronization.

Phase 5

Incremental synchronization.

Phase 6

Advanced encrypted credential/session synchronization.

This keeps the first implementation substantially simpler.

---

73. Recommended Initial Data Policy

For the first cloud-sync implementation:

Profile Metadata       ✓
Profile Configuration ✓
Browser Identity      ✓
Agent Definitions     ✓
Task Definitions      ✓
Schedules              ✓

Cookies               Explicit
Session Storage       Explicit
Local Storage         Explicit
Credentials           Explicit
Agent Memory          Explicit

Browser Cache         ✕
Runtime Process State ✕
Temporary Files       ✕
Machine Paths         ✕
Process IDs           ✕

---

74. What "Push to Cloud" Means

The meaning must be deterministic.

«Push to Cloud means: synchronize the user-selected portable Keres resources from this local instance to the selected remote Keres instance, validate them, and make them available there without automatically starting execution.»

This definition prevents ambiguity.

---

75. What "Deploy to Cloud" Means

Deployment means:

«Provision or connect infrastructure and install/register a Keres instance capable of receiving synchronized resources.»

Therefore:

Deploy
=
Create Destination


Push
=
Populate Destination


Run
=
Execute Work

These are three different actions.

---

76. Final Architecture

                         Keres Desktop
                              │
                    ┌─────────┴─────────┐
                    │                   │
               Deployment            Sync
                    │                   │
                    ▼                   ▼
               Provider API       Sync Protocol
                    │                   │
                    ▼                   ▼
               Infrastructure     Remote Keres
                                        │
                              ┌─────────┼─────────┐
                              │         │         │
                           Profiles   Agents    Tasks
                              │         │         │
                              └─────────┼─────────┘
                                        │
                                   Agent Runtime
                                        │
                                  Keres Runtime
                                        │
                              ┌─────────┴─────────┐
                              ▼                   ▼
                           Chromium             Gecko

---

77. Final Architectural Rules

Rule 1 — Sync Is Not Deployment

Deployment creates the environment.

Sync populates the environment.

Rule 2 — Push Is Explicit

Sensitive data must never be synchronized merely because a cloud instance exists.

Rule 3 — Local Data Is Safe

Cloud failures must never destroy local data.

Rule 4 — No Partial Activation

A destination activates synchronized data only after validation succeeds.

Rule 5 — Machine State Is Not Portable State

Machine-specific runtime state must remain local.

Rule 6 — Sensitive Data Requires Stronger Controls

Cookies, credentials, and authentication state require explicit policies.

Rule 7 — Tasks Do Not Automatically Migrate

Synchronization must never unexpectedly duplicate running work.

Rule 8 — Execution Has Ownership

A task execution belongs to one Keres instance at a time.

Rule 9 — Conflicts Are Visible

Keres must not silently overwrite concurrent user changes.

Rule 10 — Sync Is Provider-Independent

The sync protocol must work regardless of where the remote Keres instance is hosted.

Rule 11 — Simple by Default

The primary UX should be:

[ Push to Cloud ]

not a technical synchronization console.

Rule 12 — Progressive Disclosure

Ordinary users see:

Syncing...
✓ Complete

Advanced users can inspect:

Resources
Revisions
Transfer
Conflicts
Encryption
Diagnostics

Rule 13 — User Owns the Data

Infrastructure providers provide compute and storage; Keres manages the application-level synchronization.

---

78. Core Cloud Sync Promise

«Keres should make moving work between a user's desktop and cloud feel like pushing code to a remote environment—without requiring the user to understand servers, databases, file transfers, or browser runtime internals.»

The architectural model is:

Deploy
   ↓
Create Keres Environment

Push
   ↓
Transfer Selected Keres Data

Sync
   ↓
Keep Selected Data Consistent

Run
   ↓
Execute on the Chosen Environment

This separation keeps the architecture simple while leaving room for secure, enterprise-grade distributed execution later.
---

## Stage 31 Addendum - Encrypted Bundle Sync (ADR-061)

Cloud sync transfers an encrypted workspace bundle, not a raw browser profile
directory. The bundle is a ZIP of allowlisted workspace trees
(`profiles/`, `tasks/`, `agents/`, `recordings/`, `human_recordings/`,
`ai_files/`) wrapped in the established Argon2id + AES-256-GCM envelope.

Rules:

- The control plane stores bundle metadata and an encrypted key envelope only.
- Bundle bytes live in R2 under the account/bundle id.
- The runner extracts with a zip-slip guard and writes only allowlisted roots.
- No key -> `CLOUD_NEEDS_UNLOCK`; never a plaintext fallback.
- Device-key mode requires the desktop to release the key.
- Escrow mode is explicit consent and is disclosed in the UI.
- Provider keys and proxy credentials are not in the bundle; they arrive via
  machine environment or require re-authentication.
