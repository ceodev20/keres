Keres Cloud Recovery Architecture

Version: 1.0
Status: Architecture
Date: August 2026

---

1. Purpose

"CLOUD_RECOVERY.md" defines how Keres recovers cloud execution when a cloud machine, Keres runtime, browser process, deployment, provider API, or application state fails.

The recovery architecture is designed around one principle:

«Keres should recover the Keres workload, not become the user's infrastructure manager.»

Keres does not own:

- Cloud provider billing
- Provider account lifecycle
- Provider infrastructure
- Provider payment recovery
- Provider-side support
- Provider-specific infrastructure administration

Keres owns:

- Desired Keres state
- Keres deployment state
- Cloud runtime state
- Workload recovery
- Profile synchronization
- Agent/task recovery
- Application-level health
- Recovery orchestration

---

2. Recovery Model

Keres separates infrastructure failure from application recovery.

Cloud Provider
      │
      ▼
Infrastructure
      │
      ▼
Keres Deployment
      │
      ▼
Keres Runtime
      │
      ├── Profiles
      ├── Agents
      ├── Tasks
      └── Scheduler

A failure at any layer should be classified before recovery begins.

---

3. Failure Domains

Keres recognizes five primary failure domains.

3.1 Application Failure

Examples:

- Keres process crashes
- Agent worker crashes
- Scheduler stops
- API becomes unavailable
- Internal component fails

Recovery:

Detect
 ↓
Restart component
 ↓
Restore state
 ↓
Resume safe workloads

---

3.2 Browser Failure

Examples:

- Chromium crashes
- Gecko crashes
- Browser becomes unresponsive
- Session disconnects
- Page process crashes

Recovery:

Detect
 ↓
Validate session
 ↓
Restart browser/runtime
 ↓
Restore profile state
 ↓
Resume task if safe

---

3.3 Machine Failure

Examples:

- VM becomes unreachable
- Host reboot
- Disk failure
- Provider maintenance
- Instance termination

Keres should not assume the machine will return.

Recovery depends on the configured deployment policy.

---

3.4 Provider Failure

Examples:

- Provider API unavailable
- Provider outage
- Provider authentication failure
- Provider quota issue
- Provider-side provisioning failure

Keres should classify the deployment as degraded rather than repeatedly attempting destructive actions.

---

3.5 Billing / Account Failure

Examples:

- User's provider payment fails
- Provider account is suspended
- Provider subscription expires
- Provider quota is exhausted
- Provider requires account verification

Keres must not attempt to resolve provider billing itself.

The user must resolve the issue with the provider.

Keres should surface the provider status clearly.

---

4. Desired State Is the Recovery Source of Truth

Recovery must be based on the desired state.

Desired State
      │
      ▼
Observed State
      │
      ▼
State Difference
      │
      ▼
Recovery Plan
      │
      ▼
Execution

The desired state should remain available even if the cloud runtime disappears.

Example:

Deployment:

Provider: Contabo
Region: Germany
CPU: 8
RAM: 16 GB
Disk: 200 GB

Keres Version: 1.x
Engine: Chromium
Profiles: 12
Agents: 4
Scheduler: enabled

The cloud machine is disposable.

The desired state is not.

---

5. Recovery State Machine

A cloud deployment should expose explicit states.

HEALTHY
   │
   ▼
DEGRADED
   │
   ▼
RECOVERING
   │
   ├──────────────┐
   ▼              ▼
RECOVERED      BLOCKED
                  │
                  ▼
               ACTION_REQUIRED

Possible states:

- "HEALTHY"
- "DEGRADED"
- "RECOVERING"
- "RECOVERED"
- "BLOCKED"
- "ACTION_REQUIRED"
- "UNKNOWN"

Keres must never represent an unverified deployment as healthy.

---

6. Automatic Recovery

Keres may automatically recover failures that it controls.

Examples:

- Restart Keres runtime
- Restart browser
- Restart worker
- Restart scheduler
- Reconnect session
- Restore local state
- Replay safe initialization
- Reconcile desired state
- Resume eligible tasks

Automatic recovery must be bounded.

Failure
 ↓
Retry #1
 ↓
Retry #2
 ↓
Retry #3
 ↓
Recovery Backoff
 ↓
ACTION_REQUIRED

Keres must avoid infinite recovery loops.

---

7. Recovery Backoff

Repeated failures should trigger exponential backoff.

Example:

Attempt 1 → immediately
Attempt 2 → +5 seconds
Attempt 3 → +15 seconds
Attempt 4 → +30 seconds
Attempt 5 → +60 seconds

The exact values should remain configurable by the runtime.

The important rule is:

«Recovery attempts must become less aggressive as repeated failures continue.»

---

8. Browser Recovery

Browser crashes should not automatically be treated as task failures.

Example:

Task
 ↓
Browser crash
 ↓
Session lost
 ↓
Runtime recovery
 ↓
Browser restart
 ↓
Session reconstruction
 ↓
Task continuation

Continuation is only permitted when the task is safely resumable.

---

9. Task Recovery

Tasks must declare their recovery characteristics.

Possible policies:

Restart

Start the task again from the beginning.

Resume

Continue from the last known checkpoint.

Manual Review

Pause and request user intervention.

Fail

Mark the task as failed.

Example:

Task
 ├── recovery_policy
 │      ├── restart
 │      ├── resume
 │      ├── manual
 │      └── fail
 │
 └── checkpoint

---

10. Idempotency

Recovery must avoid duplicate actions.

This is especially important for actions such as:

- Sending messages
- Creating records
- Submitting forms
- Publishing content
- Making purchases
- Triggering external workflows

Keres should track action execution state where possible.

Action
 ↓
Action ID
 ↓
Execution State
 ├── pending
 ├── running
 ├── completed
 └── unknown

An "unknown" result must not automatically be retried when the action could have produced an irreversible external side effect.

---

11. Checkpoints

Long-running tasks should periodically create checkpoints.

Example:

Task
 ↓
Step 1 ✓
 ↓
Checkpoint
 ↓
Step 2 ✓
 ↓
Checkpoint
 ↓
Step 3
 ↓
Failure

Recovery:

Checkpoint
 ↓
Restore
 ↓
Continue Step 3

Checkpoint data should contain only the minimum information necessary to resume safely.

---

12. Profile Recovery

Profiles must be recoverable independently from the browser process.

Profile Data
     │
     ├── Portable State
     ├── Credentials
     ├── Cookies
     ├── Storage
     └── Metadata

Profile recovery must validate:

- Profile integrity
- Version compatibility
- Encryption state
- Engine compatibility
- Required dependencies
- Storage consistency

Corrupted profiles must not silently overwrite healthy backups.

---

13. Profile Backup Strategy

Keres should support multiple recovery points.

Profile
 ├── Current
 ├── Snapshot A
 ├── Snapshot B
 └── Snapshot C

Retention should be policy-driven.

For example:

Latest snapshot
Daily snapshot
Weekly snapshot

The exact retention policy should depend on deployment requirements.

---

14. Deployment Recovery

If the Keres deployment disappears but infrastructure remains available:

Provider VM
     │
     ▼
Bootstrap
     │
     ▼
Keres Installation
     │
     ▼
Desired State
     │
     ▼
Configuration
     │
     ▼
Profile Restore
     │
     ▼
Runtime Start

The deployment should be reconstructable from its desired state and protected application data.

---

15. Provider Infrastructure Recovery

Keres should distinguish between:

Infrastructure exists
Infrastructure unavailable
Infrastructure destroyed
Infrastructure unknown

Keres must not assume that an unavailable VM has been destroyed.

This prevents accidental duplicate deployments.

---

16. Provider API Failure

When a provider API becomes unavailable:

Provider API unavailable
        ↓
Mark provider state UNKNOWN
        ↓
Stop destructive operations
        ↓
Retry with backoff
        ↓
Recheck

Keres should not repeatedly create replacement infrastructure while provider state is uncertain.

---

17. Provider Payment Failure

Payment failures belong to the provider.

Example:

Keres
  │
  ▼
Provider
  │
  ▼
Payment Failed
  │
  ▼
Provider Action Required

Keres should show:

Cloud server requires attention

Your provider reported an account or
billing issue.

[Open Provider]

Keres should not:

- Collect the provider's infrastructure payment
- Store provider payment cards unnecessarily
- Retry provider billing
- Change provider billing settings
- Claim that the server has been deleted unless verified

---

18. Provider Credential Failure

If provider credentials stop working:

Credential Failure
      ↓
Deployment Access Blocked
      ↓
Do Not Rotate Automatically
      ↓
Request User Action

The user should see a simple action:

Reconnect Provider

Advanced provider credential details remain hidden unless required.

---

19. Recovery Without SSH

Users should never need SSH for normal Keres recovery.

The preferred recovery flow is:

Keres
 ↓
Cloud Deployment
 ↓
Health Check
 ↓
Recovery
 ↓
Provider API / Bootstrap
 ↓
Keres Runtime

SSH should be considered an optional developer escape hatch, not part of the standard product workflow.

---

20. Cloud Recovery Flow

The normal recovery flow is:

Failure Detected
      ↓
Classify Failure
      ↓
Can Keres Fix It?
      │
   ┌──┴──┐
   │     │
  YES    NO
   │     │
   ▼     ▼
Recover  User Action
   │     │
   └──┬──┘
      ▼
Reconcile Desired State
      ↓
Validate Deployment
      ↓
Restore Runtime
      ↓
Restore Workloads
      ↓
Health Check
      ↓
HEALTHY

---

21. Recovery Safety Rules

Keres must follow these rules.

Rule 1

Never destroy infrastructure automatically unless explicitly authorized by policy.

Rule 2

Never create duplicate infrastructure because provider state is uncertain.

Rule 3

Never overwrite healthy profile data with corrupted recovery data.

Rule 4

Never automatically repeat an irreversible external action when its previous result is unknown.

Rule 5

Never expose provider credentials unnecessarily.

Rule 6

Never treat an unreachable server as automatically destroyed.

Rule 7

Never hide a provider-side billing problem behind a generic Keres error.

Rule 8

Never retry indefinitely.

Rule 9

Always preserve enough state to explain what happened.

Rule 10

Recovery must be observable by the user.

---

22. Recovery History

Keres should maintain a recovery history.

Example:

10:42  Browser became unresponsive
10:42  Session disconnected
10:42  Runtime restart initiated
10:43  Browser restored
10:43  Session restored
10:43  Task resumed
10:44  Task completed

Users should see a simplified version of this history.

Technical users may access detailed diagnostics.

---

23. User Experience

Recovery should not expose infrastructure complexity.

Instead of:

systemd service failed
Docker container exited
VM health check timeout
provider API returned HTTP 503

Show:

Cloud worker temporarily unavailable.

Keres is attempting to recover it.

Recovery attempt 2 of 3.

If user action is required:

Keres needs your attention.

Your cloud provider reported a problem
with this server.

[Open Provider]
[View Details]

---

24. Recovery Notifications

Recovery events should integrate with the Output and Notification architecture.

Recovery Event
      ↓
Output Event
      ↓
Notification Router
      ├── Desktop
      ├── PWA
      ├── Email
      └── Other Connectors

The recovery subsystem should not implement notification delivery directly.

---

25. Disaster Recovery

Disaster recovery concerns loss of the entire deployment.

Deployment Lost
      ↓
Protected State Available
      ↓
Provision Replacement
      ↓
Bootstrap Keres
      ↓
Restore Configuration
      ↓
Restore Profiles
      ↓
Restore Agents
      ↓
Restore Tasks
      ↓
Restore Scheduler
      ↓
Validate

Disaster recovery requires:

- Protected profile data
- Deployment configuration
- Desired state
- Version information
- Encryption metadata
- Backup metadata
- Recovery credentials

---

26. Recovery Boundaries

Keres owns recovery up to the provider boundary.

┌─────────────────────────────────┐
│             KERES               │
│                                 │
│ Runtime                         │
│ Profiles                        │
│ Agents                          │
│ Tasks                           │
│ Scheduler                       │
│ Desired State                   │
│ Deployment State                │
│ Recovery                        │
└────────────────┬────────────────┘
                 │
                 │ Provider API
                 ▼
┌─────────────────────────────────┐
│        CLOUD PROVIDER            │
│                                 │
│ VM                              │
│ CPU                             │
│ RAM                             │
│ Disk                            │
│ Network                         │
│ Billing                         │
│ Account                         │
└─────────────────────────────────┘

Keres does not cross the boundary into provider billing or account management.

---

27. Recovery Data Model

A deployment should maintain recovery metadata similar to:

DeploymentRecoveryState

deployment_id
desired_state_version
observed_state_version

health_state

last_healthy_at
last_recovery_at

recovery_attempts
recovery_reason

provider_state
infrastructure_state
runtime_state

active_task_count
active_agent_count

last_checkpoint
last_backup

action_required
action_required_reason

---

28. Recovery Architecture

The final architecture is:

                    Desired State
                         │
                         ▼
                  State Reconciler
                         │
                         ▼
                    Health Monitor
                         │
             ┌───────────┴───────────┐
             │                       │
          Healthy                 Failure
                                     │
                                     ▼
                              Failure Classifier
                                     │
              ┌──────────────────────┼──────────────────────┐
              │                      │                      │
          Keres Fix             Provider Issue         Unknown
              │                      │                      │
              ▼                      ▼                      ▼
         Auto Recovery          User Action             Retry
              │                      │                      │
              └──────────────────────┼──────────────────────┘
                                     ▼
                              State Reconciliation
                                     │
                                     ▼
                              Runtime Recovery
                                     │
                                     ▼
                              Workload Recovery
                                     │
                                     ▼
                               Health Check
                                     │
                            ┌────────┴────────┐
                            ▼                 ▼
                         Healthy        Action Required

---

29. Architectural Principle

The cloud server is replaceable infrastructure.

The Keres state and workloads are the durable product state.

Therefore:

«A failed machine should be an operational event, not the loss of a Keres deployment.»

Keres should be able to reconstruct its runtime from protected state, desired state, and provider capabilities without requiring the user to understand infrastructure administration.

---

30. Final Rule

The recovery system should make the following experience possible:

Something went wrong.

Keres detected it.

Keres is recovering.

              ↓

Recovered successfully.

Only when Keres genuinely cannot recover should the user be asked to intervene.

The user should never need to understand:

- SSH
- systemd
- Docker
- browser processes
- runtime services
- deployment scripts
- provider APIs

to recover a normal Keres cloud deployment.

Recovery is Keres's responsibility. Infrastructure ownership remains the provider's responsibility.
---

## Stage 31 Addendum - Recovery (ADR-060)

| Failure | Recovery |
|---|---|
| Runner crashes or exits early | Lease expires; watchdog marks the job failed and stops the machine |
| Machine stuck waking | Boot deadline fails the machine and stops it |
| Provider start fails | Machine state `error`; next cron retries when a job is still queued |
| Volume lost | Re-sync the encrypted bundle; task history is not reconstructed |
| Key envelope lost | Device-key mode requires desktop unlock; escrow mode requires re-consent |
| Duplicate cron tick | `occurrence_id` unique constraint and atomic claim prevent duplicates |
| Overlapping schedules | Second job stays queued on the same machine; no second machine starts |

Recovery never silently reruns a completed occurrence and never falls back to
plaintext profile data.
