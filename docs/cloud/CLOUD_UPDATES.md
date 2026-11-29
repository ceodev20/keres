CLOUD_UPDATES.md

Version: 1.0
Status: Architecture
Date: August 2026
Purpose: Define how Keres updates cloud-hosted Keres runtimes without taking ownership of infrastructure, provider billing, or server administration.

---

1. Purpose

Keres cloud execution must support reliable application and runtime updates while preserving the core architectural boundary:

«Keres manages the Keres software running on a server. The infrastructure provider manages the server and its billing.»

Keres must therefore be capable of:

- Detecting available Keres updates.
- Determining whether a cloud runtime can accept an update.
- Preparing an update.
- Applying an update safely.
- Verifying the result.
- Recovering from failed updates.
- Preserving profiles, tasks, agents, and configuration.
- Reporting update status to the user.
- Supporting controlled rollout and rollback.

Keres must not become a cloud infrastructure management platform merely because it manages software updates.

---

2. Architectural Boundary

The responsibility boundary is:

┌─────────────────────────────────────────────┐
│              Infrastructure Provider        │
│                                             │
│ VM / CPU / RAM / Disk / Network             │
│ Infrastructure Availability                 │
│ Provider Billing                            │
│ Provider Account                            │
│ Provider Hardware                           │
└──────────────────────┬──────────────────────┘
                       │
                       │ Provider API
                       │
┌──────────────────────▼──────────────────────┐
│                    Keres                    │
│                                             │
│ Keres Runtime                               │
│ Keres Version                               │
│ Cloud Bootstrap                             │
│ Desired State                               │
│ Runtime Updates                             │
│ Health Checks                               │
│ Rollback                                    │
│ Profiles                                    │
│ Agents                                      │
│ Tasks                                       │
└─────────────────────────────────────────────┘

Keres controls the software layer.

The provider controls the infrastructure layer.

---

3. Update Goals

Cloud updates must be:

1. Safe
2. Atomic where practical
3. Recoverable
4. Observable
5. Version-aware
6. Backward-compatible where required
7. Non-destructive
8. User-controlled
9. Provider-independent
10. Automatable

A failed update must not unnecessarily destroy:

- Profiles
- Credentials
- Agents
- Tasks
- Schedules
- Connector configuration
- User configuration
- Persistent data

---

4. What Keres Updates

Keres may update several independent software layers.

Keres Cloud Runtime
│
├── Keres Application
│
├── Agent Runtime
│
├── Browser Runtime
│   ├── Chromium
│   └── Gecko
│
├── Automation Components
│
├── MCP Components
│
└── Supporting Runtime Components

These components should not necessarily be updated simultaneously.

---

5. Update Types

5.1 Application Update

Updates the Keres server/application itself.

Examples:

Keres 1.4.0
    ↓
Keres 1.5.0

---

5.2 Security Update

A security-critical update requiring accelerated deployment.

Keres 1.5.0
    ↓
Keres 1.5.1

Security updates may bypass normal rollout timing when necessary.

---

5.3 Browser Runtime Update

Updates Chromium or Gecko.

Chromium 140
    ↓
Chromium 141

Browser updates require additional compatibility validation.

---

5.4 Agent Runtime Update

Updates autonomous execution components.

Agent Runtime v3
    ↓
Agent Runtime v4

---

5.5 Configuration Update

Updates configuration without replacing the application.

Examples:

- Provider configuration
- Feature flags
- Capability definitions
- Policy definitions
- Runtime defaults

---

6. Version Model

Every cloud installation should expose a complete runtime version manifest.

Example:

{
  "keres": "1.5.0",
  "agent_runtime": "2.1.0",
  "chromium": "140.x",
  "gecko": "142.x",
  "automation_api": "1.3",
  "runtime_contract": "v1"
}

This allows Keres to determine compatibility before attempting an update.

---

7. Runtime Contract Version

The most important compatibility boundary is the Keres runtime contract.

Runtime Contract
        │
        ├── API
        ├── Profile format
        ├── Task format
        ├── Agent format
        ├── Desired state
        └── Cloud synchronization

A runtime contract should change less frequently than individual application versions.

Example:

Keres 1.5
Runtime Contract v1

Keres 1.6
Runtime Contract v1

Keres 1.7
Runtime Contract v1

A major architectural change may introduce:

Runtime Contract v2

Keres must validate compatibility before upgrading.

---

8. Update Manifest

Every release should provide a signed update manifest.

Conceptually:

{
  "version": "1.6.0",
  "minimum_runtime_contract": "v1",
  "release_channel": "stable",
  "components": {
    "keres": "1.6.0",
    "agent_runtime": "2.2.0",
    "chromium": "141.x",
    "gecko": "143.x"
  },
  "requires_migration": false,
  "rollback_supported": true
}

The manifest describes what the release contains and what environments it supports.

---

9. Update Channels

Keres should support controlled release channels.

Stable
   ↓
Preview
   ↓
Nightly

Stable

Recommended for normal users.

Preview

For users who want early features.

Nightly

For development and testing.

Cloud runtimes should default to:

Stable

---

10. Update Discovery

The runtime periodically checks for updates.

Cloud Runtime
     │
     ▼
Update Service
     │
     ▼
Update Manifest
     │
     ▼
Compatibility Check

The runtime should report:

Current:
Keres 1.5.0

Available:
Keres 1.6.0

Status:
Compatible

---

11. Update Policy

Users should not need to understand package managers, containers, binaries, or deployment systems.

Instead:

Keres Update Available

Keres 1.6.0

✓ Security improvements
✓ Performance improvements
✓ Browser compatibility improvements

[Update now]
[Schedule update]
[Later]

Technical details remain available under advanced diagnostics.

---

12. Automatic Updates

Keres may support automatic updates.

Recommended default behavior:

Security Updates
    → Automatic

Minor Updates
    → Automatic or scheduled

Major Updates
    → User approval

Enterprise administrators may override these policies.

---

13. Update State Machine

Updates should have explicit states.

AVAILABLE
    ↓
VALIDATING
    ↓
PREPARING
    ↓
DOWNLOADING
    ↓
VERIFYING
    ↓
STAGING
    ↓
READY
    ↓
APPLYING
    ↓
RESTARTING
    ↓
HEALTH_CHECK
    ↓
COMPLETED

Failure may transition to:

FAILED
   ↓
ROLLBACK
   ↓
HEALTH_CHECK

---

14. Update Preparation

Before applying an update Keres should verify:

- Current version
- Target version
- Runtime contract compatibility
- Disk space
- Required files
- Required migrations
- Browser compatibility
- Active tasks
- Running agents
- Backup availability
- Update signature
- Package integrity

The update should not begin if required preconditions fail.

---

15. Active Task Handling

Keres must avoid destroying active work.

Before updating:

Active Tasks
     │
     ├── Safe to finish
     │
     ├── Pause
     │
     └── Cannot interrupt

The scheduler should stop creating new work when an update enters the application phase.

Example:

UPDATE_PENDING

Scheduler
   ↓
No new executions

Existing Tasks
   ↓
Complete / Pause

Runtime
   ↓
Update

---

16. Graceful Update

Preferred update sequence:

1. Announce update
2. Stop accepting new tasks
3. Allow safe tasks to finish
4. Pause remaining tasks
5. Persist execution state
6. Snapshot required metadata
7. Apply update
8. Restart runtime
9. Restore state
10. Health check
11. Resume scheduler

---

17. Zero-Downtime Strategy

Zero-downtime is desirable but not required for every deployment.

For future server deployments Keres may support:

Old Runtime
     │
     │ running
     ▼
New Runtime
     │
     │ health check
     ▼
Traffic Switch
     │
     ▼
New Runtime

This is especially useful for:

- Enterprise deployments
- Multi-worker servers
- High-availability environments
- Cloud clusters

Single-machine deployments may use graceful restart instead.

---

18. Database and Storage Migration

Updates must treat persistent data as a first-class concern.

Application
     │
     ▼
Storage Schema

Before a migration:

Backup
   ↓
Migration
   ↓
Validation

Destructive migrations should be avoided whenever possible.

Preferred strategy:

Add
 ↓
Migrate
 ↓
Validate
 ↓
Remove old representation later

---

19. Profile Compatibility

Profiles are particularly sensitive.

An update must not silently invalidate profiles.

Before upgrading:

Profile
   ↓
Compatibility Check
   ↓
Supported?
 ┌─┴─┐
Yes No
 │   │
 ↓   ↓
Use  Migration / Block

If a profile requires migration, Keres must explicitly report it.

---

20. Browser Runtime Updates

Browser updates require additional validation.

Keres Update
     │
     ├── Application Compatibility
     │
     ├── Chromium Compatibility
     │
     └── Gecko Compatibility

A browser update should not be deployed merely because a newer browser binary exists.

It must pass:

- Launch tests
- Profile tests
- Automation tests
- Compatibility tests
- Fingerprint consistency tests
- Session tests
- Crash tests

---

21. Browser Version Pinning

Profiles may optionally pin a compatible browser version.

Example:

Profile: Marketing-US

Browser:
Chromium 140

Update Policy:
○ Automatic
● Compatible versions only
○ Manual

This prevents unexpected browser changes from affecting sensitive workflows.

---

22. Rollback

Every update should have a rollback strategy where technically possible.

Current
  ↓
Backup
  ↓
Update
  ↓
Health Check
  │
  ├── PASS → Complete
  │
  └── FAIL
        ↓
      Rollback
        ↓
    Health Check

---

23. Automatic Rollback

Keres should automatically rollback when critical health checks fail.

Examples:

- Runtime cannot start.
- Storage cannot open.
- Browser cannot launch.
- Automation API unavailable.
- Required services fail.
- Critical configuration cannot load.

The user should see:

Update could not be completed.

Keres restored the previous working version.

Your profiles and tasks were preserved.

---

24. Health Checks

Post-update health checks should validate:

Application

- Server starts
- API responds
- Storage opens

Runtime

- Runtime manager starts
- Browser processes launch
- Sessions can initialize

Browser

- Chromium launches
- Gecko launches
- Profiles load

Agent

- Agent runtime starts
- Tools register
- Permissions initialize

Scheduler

- Scheduler starts
- Existing schedules load

Connectors

- Connector registry loads
- Credentials remain accessible

---

25. Health Check Levels

Use progressively deeper checks.

Level 1
Process alive

      ↓

Level 2
Application healthy

      ↓

Level 3
Runtime healthy

      ↓

Level 4
Browser healthy

      ↓

Level 5
Agent platform healthy

An update should not be considered fully successful until required checks pass.

---

26. Failed Update

A failed update should produce a structured event.

{
  "type": "update_failed",
  "from": "1.5.0",
  "to": "1.6.0",
  "phase": "health_check",
  "rollback": "completed"
}

The user-facing interface should translate this into understandable language.

---

27. Update History

Keres should maintain update history.

Example:

Aug 24
Keres 1.6.0
✓ Updated successfully

Aug 10
Keres 1.5.0
✓ Updated successfully

Jul 28
Keres 1.4.2
⚠ Update failed
✓ Automatically rolled back

Enterprise administrators may receive a more detailed audit trail.

---

28. Cloud Sync Interaction

Cloud updates must integrate with desired-state architecture.

Desktop
   │
   │ Desired State
   ▼
Cloud Runtime
   │
   ▼
Update Controller
   │
   ▼
Actual State

The cloud runtime should reconcile itself toward the desired software state.

Example:

Desired:

Keres = 1.6.0
Chromium = 141
Agent Runtime = 2.2

Actual:

Keres = 1.5.0
Chromium = 140
Agent Runtime = 2.1

The runtime determines that an update is required.

---

29. Desired State vs Actual State

Updates must never rely exclusively on imperative commands such as:

"Run this update command."

Instead:

Desired State
      ↓
Reconciliation
      ↓
Actual State

This allows recovery after:

- Network interruption
- Server restart
- Client disconnect
- Failed update
- Temporary provider outage

---

30. Interrupted Update

If an update is interrupted:

Update
  ↓
Network Lost
  ↓
Process Restart
  ↓
Runtime Starts
  ↓
Reads Desired State
  ↓
Reads Actual State
  ↓
Continues / Repairs

The system should not assume that the desktop remained connected.

---

31. Desktop Disconnect

Cloud updates must continue independently from the desktop.

Example:

Desktop
   │
   │ "Update to 1.6"
   ▼
Cloud
   │
   ├── Downloading
   ├── Installing
   ├── Restarting
   └── Verifying

If the desktop closes:

Cloud
   ↓
Continues update

The desktop can reconnect later and retrieve the current state.

---

32. Update Commands

Keres should support high-level commands:

Check for update
Update now
Schedule update
Pause update
Cancel pending update
Rollback
Retry update

Users should not need to execute:

apt
docker
systemctl
ssh
curl
wget

These are implementation details.

---

33. Provider Independence

The update architecture must not depend on a specific cloud provider.

Keres Update Controller
        │
        ├── Provider A
        ├── Provider B
        ├── Provider C
        └── Provider D

The provider layer is responsible only for infrastructure-level operations required by the deployment architecture.

Keres' update mechanism remains provider-independent.

---

34. No SSH Requirement

Normal Keres updates must not require the user to SSH into the server.

The intended experience is:

Update Available

[Update]

Behind the scenes:

Keres
 ↓
Authenticated Runtime
 ↓
Update Package
 ↓
Verification
 ↓
Installation
 ↓
Restart
 ↓
Health Check

SSH remains an optional developer/administrator recovery mechanism, not a normal user workflow.

---

35. Recovery Mode

A cloud runtime should have a minimal recovery mechanism.

Keres Runtime
     │
     ├── Normal Mode
     │
     └── Recovery Mode

Recovery mode can:

- Validate installation
- Restore previous version
- Repair runtime metadata
- Restore configuration
- Report diagnostics
- Reconcile desired state

It should have minimal dependencies.

---

36. Update Lock

Only one update operation may execute at a time.

Update Lock
     │
     ├── Acquire
     ├── Update
     ├── Verify
     └── Release

This prevents:

Update A
+
Update B

from modifying the same runtime simultaneously.

---

37. Distributed Runtime Updates

If multiple Keres workers exist:

                 Controller
                     │
          ┌──────────┼──────────┐
          ▼          ▼          ▼
       Worker A   Worker B   Worker C

Updates should support rolling deployment.

Worker A
   ↓
Update
   ↓
Health Check

Worker B
   ↓
Update
   ↓
Health Check

Worker C
   ↓
Update
   ↓
Health Check

If a failure occurs, rollout should stop.

---

38. Canary Updates

For large deployments:

Production
    │
    ├── Canary Worker
    │
    ▼
Health Check
    │
    ├── Pass → Continue
    │
    └── Fail → Stop

This reduces the blast radius of faulty releases.

---

39. Enterprise Update Policies

Enterprise administrators may define:

Update Policy

Channel:
[ Stable ]

Automatic Updates:
[ Enabled ]

Maintenance Window:
[ 02:00 – 04:00 ]

Browser Updates:
[ Compatible only ]

Major Updates:
[ Require approval ]

Rollback:
[ Enabled ]

These policies should be centrally enforced.

---

40. Security

Update packages must be authenticated.

The runtime should verify:

- Signature
- Package integrity
- Expected version
- Trusted publisher
- Manifest integrity
- Compatibility

Never execute an unverified update package.

---

41. Supply Chain Protection

The update system should use:

- Signed artifacts
- Reproducible or verifiable builds where practical
- Dependency scanning
- Release provenance
- Immutable release artifacts
- Secure transport
- Key rotation procedures

Update trust should not depend solely on HTTPS.

---

42. Update Credentials

Update credentials must be separated from:

- Cloud provider credentials
- User credentials
- Browser credentials
- Connector credentials
- AI provider credentials

An application update should not require exposing provider credentials to the Keres application unless the deployment architecture explicitly requires it.

---

43. Secrets Preservation

Updates must preserve encrypted secrets.

Before Update
    ↓
Encrypted Secrets
    ↓
Update
    ↓
Same Secret Store
    ↓
After Update

Secrets must never be serialized into ordinary update backups.

---

44. Configuration Preservation

Configuration should be separated from application binaries.

Application
   +
Configuration
   +
Persistent Data
   +
Profiles

This allows:

New Application
      +
Existing Configuration
      +
Existing Data

without rebuilding the environment.

---

45. Update API

Conceptually:

GET  /updates
GET  /updates/current
POST /updates/check
POST /updates/apply
POST /updates/rollback
GET  /updates/history
GET  /updates/status

The exact API surface belongs to the server/runtime API architecture.

---

46. Update Events

The runtime should emit structured events.

Examples:

update.available
update.validation_started
update.validation_failed
update.download_started
update.download_completed
update.verification_started
update.verification_failed
update.staging_started
update.started
update.restarting
update.health_check_started
update.completed
update.failed
update.rollback_started
update.rollback_completed

These events feed:

- PWA
- Desktop UI
- Audit system
- Monitoring
- Notifications

---

47. User Experience

The default experience should remain simple.

Available

Keres Update Available

Version 1.6.0

[Update now]
[Later]

Updating

Updating Keres…

Preparing
████████░░ 80%

Completed

Keres is up to date.

Version 1.6.0
✓ Runtime healthy
✓ Browser healthy
✓ Tasks preserved

Failed

Update could not be completed.

Keres restored the previous working version.

[View details]

Technical diagnostics remain behind:

Advanced → Diagnostics

---

48. Update Notification Policy

Updates should integrate with the notification architecture.

Update Controller
       ↓
Output Event
       ↓
Notification Router

The update controller must not directly implement:

- Email
- Push notifications
- PWA notifications
- Messaging
- Desktop notification UI

This preserves output separation.

---

49. Update Audit

Enterprise environments should record:

Who initiated the update
Target version
Previous version
Start time
Completion time
Result
Rollback
Reason for failure

Example:

Admin
↓
Updated Keres
↓
1.5.0 → 1.6.0
↓
Successful

---

50. Update Compatibility Matrix

Keres should maintain compatibility information.

Example:

Keres| Runtime Contract| Chromium| Gecko| Status
1.5| v1| 140| 142| Supported
1.6| v1| 141| 143| Supported
2.0| v2| 145| 147| Future

The runtime should reject incompatible combinations rather than attempting an unsafe update.

---

51. Rollback Compatibility

Rollback must consider data migrations.

Preferred rule:

«Never perform an irreversible storage migration before confirming rollback safety.»

If rollback is impossible after a migration, Keres must clearly identify that limitation before updating.

---

52. Update Recovery Matrix

Failure| Response
Download failure| Retry
Signature failure| Reject
Disk space failure| Abort
Compatibility failure| Block
Installation failure| Rollback
Startup failure| Rollback
Browser launch failure| Rollback
Health-check failure| Rollback
Desktop disconnect| Continue
Server restart| Resume/reconcile
Provider outage| Preserve state and retry

---

53. Relationship With Other Architecture

DESIRED_STATE_ARCHITECTURE
        ↓
CLOUD_SYNC_ARCHITECTURE
        ↓
CLOUD_BOOTSTRAP
        ↓
CLOUD_RUNTIME
        ↓
CLOUD_UPDATES
        ↓
Health / Actual State

The update system is therefore a reconciliation mechanism, not an isolated installer.

---

54. Architectural Principles

Principle 1 — Keres Owns Software Updates

Keres controls the lifecycle of its own software.

Principle 2 — Providers Own Infrastructure

Keres does not manage provider billing or infrastructure ownership.

Principle 3 — Desired State Wins

The runtime continuously works toward its declared desired state.

Principle 4 — Updates Are Recoverable

A failed update should have a defined recovery path.

Principle 5 — Persistent Data Survives Software Updates

Application replacement must not imply data destruction.

Principle 6 — Browser Updates Are Controlled

Browser versions must pass compatibility checks.

Principle 7 — No SSH for Normal Operations

Normal users should never need to administer a server manually.

Principle 8 — Desktop Disconnect Must Not Break Cloud Operations

Cloud execution must remain autonomous after deployment.

Principle 9 — Provider Independence

The update architecture must work across supported providers.

Principle 10 — Complexity Stays Hidden

Users choose:

Update now
Schedule update
Stay on current version

They should not choose:

Docker image
Package manager
Binary
System service
SSH command

---

55. Complete Update Flow

                    Keres Control Plane
                           │
                           ▼
                    Desired State
                           │
                           ▼
                    Cloud Runtime
                           │
                    Compare State
                           │
                    ┌──────┴──────┐
                    │             │
                 Current       Different
                    │             │
                    │             ▼
                    │       Update Controller
                    │             │
                    │       Compatibility
                    │             │
                    │         Preparation
                    │             │
                    │        Download
                    │             │
                    │        Verification
                    │             │
                    │         Staging
                    │             │
                    │          Apply
                    │             │
                    │         Restart
                    │             │
                    │        Health Check
                    │             │
                    │       ┌─────┴─────┐
                    │       │           │
                    │     Success      Failure
                    │       │           │
                    │       ▼           ▼
                    │   Actual State  Rollback
                    │       │           │
                    └───────┴───────────┘
                            │
                            ▼
                     Report State
                            │
                 ┌──────────┼──────────┐
                 ▼          ▼          ▼
              Desktop      PWA       Audit

---

56. Final Architecture Rule

«Keres should make cloud software updates feel like updating an application, not administering a server.»

The user should never need to understand the infrastructure underneath.

The intended experience is:

Cloud Runtime

Current version:
1.5.0

Update available:
1.6.0

Compatibility:
✓ Compatible

Data:
✓ Preserved

Rollback:
✓ Available

        [ Update ]

Everything else belongs underneath the architecture.
---

## Stage 31 Addendum - Image Updates On Wake (ADR-060)

Cloud runtime updates use immutable image tags:

1. CI publishes `keres-cloud-runner:<version>`.
2. The control plane records the image version per machine.
3. On the next wake, if the machine image is older and compatible, the
   provider updates the machine image before start.
4. The volume at `/data` is untouched.
5. The runner reports its version; a mismatch fails closed with
   `CLOUD_RUNNER_VERSION_MISMATCH`.

A running job is never updated in place. Rollback is a pointer change to the
previous image tag, applied on the next wake.
