# Keres Cloud API

**Version:** 1.0  
**Status:** Contract  
**Base URL:** `{KERES_BACKEND_URL}` (default `https://api.keresruntime.com`)  
**Auth:** Keres bearer session token for desktop endpoints; machine token for runner endpoints.

Service data only. Profile bundles are encrypted client-side; the control plane
never receives plaintext cookies, passwords, task outputs, or agent memory.

---

## 1. Concepts

```text
CloudMachine   one provider machine + volume per account group
CloudJob       one task occurrence (idempotent by occurrenceId)
CloudSession   one short-lived interactive login or runner lease
CloudUsage     one measured machine-running interval
KeyEnvelope    encrypted data key; see ADR-061
```

States:

```text
machine: stopped | waking | running | idle | stopping | error
job:     queued | waking | claimed | running | completed | failed
         | needs_login | needs_unlock | cancelled | missed
session: pending | active | closed | expired
```

---

## 2. Desktop endpoints

All require `Authorization: Bearer <session>`.

### Cloud packs

`POST /v1/cloud/enable` accepts `cloudPack` (`efficient`, `balanced`, or
`power`). The pack sets the machine size and its included compute/workspace/
Cloud Files allowance:

| Pack      | Machine  | Compute | Workspace | Cloud Files |
| --------- | -------- | ------: | --------: | ----------: |
| efficient | light    |   300 h |     10 GB |       10 GB |
| balanced  | standard |   150 h |      7 GB |        7 GB |
| power     | heavy    |    75 h |      5 GB |        5 GB |

Compute add-ons add 100 hours per unit; storage add-ons add 10 GB to both
storage quotas. Only an active Base subscription grants cloud access.

### `POST /v1/billing/checkout`

Body: `{ "accountId": "...", "productKey": "base" | "compute" | "storage" | "compute_once" | "storage_once", "quantity": 1 }`. One-time add-ons grant a server-side credit that expires at the current Base renewal date and never extends it.
The endpoint creates a Lemon Squeezy checkout for the corresponding variant.
Compute and storage checkouts require an active Base/cloud entitlement.

### `POST /v1/cloud/enable`

Enable managed cloud for the account (idempotent).

```json
{
  "mode": "managed",
  "profileGroupId": "pg_...",
  "region": "fra",
  "size": "standard",
  "keyMode": "device"
}
```

Response:

```json
{
  "machineId": "cm_...",
  "providerMachineId": "fly_machine_id",
  "state": "stopped",
  "region": "fra",
  "size": "standard",
  "keyMode": "device"
}
```

Errors: `UPGRADE_REQUIRED`, `CLOUD_NOT_CONFIGURED`, `CLOUD_QUOTA_EXCEEDED`.

### `GET /v1/cloud/status`

Returns machines, usage, and current jobs for the caller.

```json
{
  "enabled": true,
  "machines": [
    {
      "machineId": "cm_...",
      "state": "stopped",
      "keyMode": "device",
      "lastWakeAtMs": 0,
      "lastSleepAtMs": 0,
      "imageVersion": "0.1.3",
      "usageMinutesThisMonth": 12
    }
  ],
  "jobs": [],
  "caps": { "monthlyMinutes": 600 }
}
```

### `POST /v1/cloud/disable`

Stops the machine, deletes the schedule dispatch, and keeps the volume until
the user explicitly deletes data. For a `byo` machine, disable removes the
enrollment record and invalidates its runner token so the user can choose
managed cloud or enroll a different server.

### `POST /v1/cloud/profiles/sync`

Register an encrypted bundle and its key envelope. The bundle bytes are
uploaded directly to object storage using a signed URL returned here.

```json
{
  "profileGroupId": "pg_...",
  "revision": 14,
  "bundleSha256": "hex",
  "bundleBytes": 1048576,
  "keyEnvelope": { "mode": "device", "kdf": {}, "nonceB64": "...", "wrappedKeyB64": "..." }
}
```

Response:

```json
{
  "bundleId": "cb_...",
  "uploadUrl": "https://...",
  "expiresAtMs": 0
}
```

### `GET /v1/cloud/profiles/:bundleId/download-url`

Returns a short-lived signed URL for the runner or a restoring desktop.

### `POST /v1/cloud/schedules/sync`

Register the cloud dispatch plan for a task.

```json
{
  "taskId": "task_...",
  "profileGroupId": "pg_...",
  "occurrenceId": "task_...:0",
  "runAtMs": 0,
  "wakeAtMs": 0,
  "timezone": "Africa/Lagos",
  "missedPolicy": "skip"
}
```

The control plane stores one dispatch row per occurrence. Re-sending the same
`occurrenceId` is idempotent.

### `POST /v1/cloud/run-now`

Queue an immediate manual run.

```json
{ "taskId": "task_...", "profileGroupId": "pg_..." }
```

### `POST /v1/cloud/jobs/:jobId/cancel`

Request cancellation. The runner stops at the next safe point; a watchdog stop
is the fallback.

### `POST /v1/cloud/remote-login`

Start an interactive cloud login session.

```json
{ "machineId": "cm_...", "profileId": "profile_...", "reason": "session_expired" }
```

Response:

```json
{
  "sessionId": "cs_...",
  "websocketUrl": "wss://...",
  "expiresAtMs": 0
}
```

The URL is single-use, account-bound, and expires in five minutes.

### `POST /v1/cloud/remote-login/:sessionId/close`

Close the session and save the current profile state. The response returns
immediately with `state: "closed"` and `stateStatus: "saving"` (or `"saved"`
when no save is needed). Clients poll `POST .../heartbeat` with the session
token and follow `saveProgress` until `stateStatus` becomes `"saved"` or
`"failed"`.

Managed interactive save allows 300 seconds for capture, upload, and
retirement. On transient failures the runner keeps the packed bundle alive and
waits up to 170 seconds for a retry request; the control plane accepts retries
for 180 seconds after the failure.

### `POST /v1/cloud/remote-login/:sessionId/retry-save`

Re-arm a closed session whose save failed or timed out. Requires the session
token in the JSON body:

```json
{ "token": "..." }
```

The response is the session in `stateStatus: "saving"` with
`saveProgress: "retrying"` and a fresh `saveRetryRequestedAtMs`. Calling it on
an already saved session is idempotent (200). It returns 409
`CLOUD_SESSION_SAVE_UNAVAILABLE` when the retry grace has elapsed, the machine
is gone, or the session is still active.

Heartbeat responses expose `saveProgress`, `saveRetryAvailable`,
`stateStatus`, and `stateError`; runner session status exposes
`saveProgress`, `saveRetryRequestedAtMs`, and `latestBundleId` so the runner can
rebase a conflicted upload onto the newest bundle.

### `GET /v1/cloud/usage`

```json
{
  "periodStartMs": 0,
  "minutesUsed": 42,
  "minutesCap": 600,
  "entries": [{ "jobId": "cj_...", "startedAtMs": 0, "endedAtMs": 0, "seconds": 180 }]
}
```

---

## 3. Runner endpoints

All require `Authorization: Bearer <machine-token>`. Tokens are short-lived and
scoped to one machine.

### `POST /v1/cloud/runner/ready`

Announce boot.

```json
{ "machineId": "cm_...", "runnerVersion": "0.1.3", "imageVersion": "0.1.3" }
```

### `POST /v1/cloud/jobs/claim`

Claim the next queued job for this machine. Long-poll, max 30 seconds.

```json
{ "machineId": "cm_...", "limit": 1 }
```

Response:

```json
{
  "job": {
    "jobId": "cj_...",
    "taskId": "task_...",
    "profileGroupId": "pg_...",
    "occurrenceId": "task_...:0",
    "kind": "scheduled",
    "bundleId": "cb_...",
    "downloadUrl": "https://...",
    "keyEnvelope": {},
    "deadlineMs": 0
  }
}
```

`job` is `null` when nothing is due.

### `POST /v1/cloud/jobs/:jobId/result`

Report the terminal result.

```json
{
  "status": "completed",
  "startedAtMs": 0,
  "finishedAtMs": 0,
  "summary": "optional short text",
  "outputs": [{ "name": "result.csv", "contentType": "text/csv", "bytes": 1234 }],
  "errorCode": null
}
```

For `needs_login`, include the login URL and the runner stays alive only long
enough to accept an interactive session, then exits.

### `POST /v1/cloud/jobs/:jobId/heartbeat`

Extends the lease and reports progress. The watchdog uses the absence of
heartbeats as a failure signal.

```json
{ "phase": "browser_ready", "atMs": 0 }
```

### `POST /v1/cloud/machines/:id/sleep`

Runner announces it is about to exit. The control plane marks the machine
`stopping`; provider auto-stop completes the transition.

### `POST /v1/cloud/sessions/:sessionId/attach`

Runner opens the outbound WebSocket bridge for an interactive session.

---

## 4. Provider callbacks

### `POST /v1/cloud/provider/events`

Provider lifecycle events (if the provider supports them). HMAC-verified.

```json
{
  "provider": "fly",
  "machineId": "fly_machine_id",
  "event": "started|stopped|destroyed",
  "atMs": 0
}
```

---

## 5. Error codes

| Code                              | Meaning                                           |
| --------------------------------- | ------------------------------------------------- |
| `CLOUD_NOT_CONFIGURED`            | Managed cloud is not enabled on this deployment   |
| `UPGRADE_REQUIRED`                | Account lacks the cloud entitlement               |
| `CLOUD_QUOTA_EXCEEDED`            | Monthly cloud minutes exhausted                   |
| `CLOUD_MACHINE_NOT_FOUND`         | Unknown or unauthorized machine                   |
| `CLOUD_JOB_NOT_FOUND`             | Unknown or expired job                            |
| `CLOUD_JOB_LEASE_EXPIRED`         | Runner missed its lease                           |
| `CLOUD_NEEDS_UNLOCK`              | Profile key envelope requires the desktop         |
| `CLOUD_NEEDS_LOGIN`               | Cloud session expired and needs interactive login |
| `CLOUD_PROVIDER_ERROR`            | Provider API rejected the operation               |
| `CLOUD_PROVIDER_UNAVAILABLE`      | Provider API is unreachable                       |
| `CLOUD_DECRYPT_FAILED`            | Wrong key or tampered bundle                      |
| `CLOUD_SESSION_EXPIRED`           | Remote-login token is no longer valid             |
| `CLOUD_SESSION_CLOSED`            | Remote-login session already ended (410)          |
| `CLOUD_BROWSER_MACHINE_GONE`      | Machine disappeared while the session was live    |
| `CLOUD_BROWSER_UNSUPPORTED`       | Runner/provider cannot stream a browser           |
| `CLOUD_BROWSER_ENDPOINT_REQUIRED` | BYO runner has no public HTTPS browser URL        |
| `CLOUD_RUNNER_OFFLINE`            | BYO runner has not checked in or is expired       |
| `CLOUD_RUNNER_OUTDATED`           | Runner image does not support the requested task  |
| `CLOUD_BUSY`                      | Machine already has a browser or cloud job        |
| `CLOUD_RATE_LIMITED`              | Too many requests                                 |

Errors are structured as:

```json
{ "code": "CLOUD_QUOTA_EXCEEDED", "message": "Your cloud minutes for this month are used up." }
```

---

## 6. Scheduler contract

The control plane cron runs every minute:

1. Select dispatches with `wake_at_ms <= now` and `state = queued`.
2. Group by machine.
3. If the machine is `running`, leave the job queued.
4. If `stopped`, call the provider start API with a single-use job token and
   mark `waking`.
5. If `waking` exceeds the boot deadline, mark `failed` and stop the machine.
6. If a job is `claimed`/`running` beyond its deadline, mark `failed`, stop the
   machine, and record the watchdog event.
7. Advance the next occurrence and persist it. Never re-fire a completed
   `occurrenceId`.

Wake buffer: 60 seconds before `run_at_ms`. Jobs missed by more than the grace
window follow the task's missed policy (`skip` default).

---

## 7. Security rules

- Desktop tokens are account-scoped; machine tokens are machine-scoped.
- Job tokens are single-use and expire with the job deadline.
- Remote-login tokens are single-use, account + machine + session bound, 5 min
  TTL.
- No endpoint returns cookies, passwords, key material, or raw profile bytes.
- No endpoint exposes a browser debugging port.
- All payloads are size-capped and validated.
- Rate limits apply per account and per machine.

---

## 8. Stage 31C/31D additions

### Encrypted bundle sync

`POST /v1/cloud/profiles/sync` accepts either:

- `keyMode: "escrow"` + `dataKeyB64` - the Worker wraps the key with
  `CLOUD_ESCROW_KEY` and returns `bundleKey` to the authenticated runner on
  claim; or
- `keyMode: "device"` - no key travels; the runner reports
  `CLOUD_NEEDS_UNLOCK` until the desktop releases it.

The response includes `uploadPath`, `downloadPath`, and `uploadUrl`. Upload is
`POST /v1/cloud/profiles/:bundleId/upload` with
`Content-Type: application/octet-stream`; delete is
`DELETE /v1/cloud/profiles/:bundleId` (removes the R2 object and row).

### BYO enrollment

`POST /v1/cloud/enroll` (session bearer) creates a `byo` machine and returns:

```json
{
  "machineId": "cm_...",
  "token": "single-machine runner credential",
  "controlUrl": "https://staging-api.keresruntime.com",
  "runCommand": "docker run ... -e KERES_ENROLL_TOKEN=... ..."
}
```

### Cloud replay

Saved task recordings (`recordingId`) may target `cloud` as well as
`recording`. Desktop dispatch still replays them LLM-free; the cloud runner
installs the synced bundle and runs the same recording. Moving a scheduled
recording to cloud from the Cloud page syncs profile data and the schedule in
one action.

The runner uses `KERES_ENROLL_TOKEN` instead of `KERES_MACHINE_TOKEN`. It
polling-claims jobs continuously and never calls the provider sleep path.
`KERES_MODE=byo` is implied when the enroll token is present.

---

## Stage 31E additions

`POST /v1/cloud/remote-login` accepts `profileId` and `loginUrl` and returns
`viewUrl` - a noVNC page served through the Worker session proxy:

```text
GET /v1/cloud/sessions/:sessionId/vnc/vnc.html?token=...
```

The proxy authenticates the one-time session token (query or HttpOnly cookie),
resolves the machine, and forwards HTTP/WebSocket traffic to that machine with
`fly-force-instance-id`. Assets and the `/websockify` socket stay under the same
session path. The desktop embeds `viewUrl` in an iframe.

The runner interactive mode uses:

- `KERES_PROFILE_ID`
- `KERES_LOGIN_URL`
- optional `KERES_BUNDLE_DOWNLOAD_PATH` + `KERES_BUNDLE_KEY`
- `KERES_MAX_INTERACTIVE_MINUTES` (default 30)

---

## Cloud Files (Stage 31F)

Cloud Files is account-scoped durable storage in the same R2 bucket as profile
bundles, isolated under the `files/<accountId>/` prefix. It is **not** profile
data and is not exposed to the browser or the runner filesystem. The default
per-account quota is 10 GiB; the Worker-level cap is 50 MiB per file. Paths are
relative, normalized, and reject traversal/control characters.

### `GET /v1/cloud/files?path=<relative path>`

Lists one folder. `path` is empty for the root. Response:

```json
{
  "path": "docs",
  "entries": [
    {
      "name": "reports",
      "path": "docs/reports",
      "isDir": true,
      "size": 0,
      "updatedMs": 0,
      "contentType": null
    },
    {
      "name": "brief.txt",
      "path": "docs/brief.txt",
      "isDir": false,
      "size": 12,
      "updatedMs": 0,
      "contentType": "text/plain"
    }
  ],
  "usageBytes": 12,
  "quotaBytes": 10737418240
}
```

### `POST /v1/cloud/files/upload?path=<relative path>`

Raw request body; `Content-Type` is stored as the object type. Returns the
uploaded `CloudFileEntry`. Empty bodies, files over 50 MiB, and quota overruns
are rejected.

### `GET /v1/cloud/files/download?path=<relative path>`

Returns the object as an attachment with `Content-Disposition` and `nosniff`.

### `DELETE /v1/cloud/files?path=<relative path>`

Deletes a file or a folder tree. Returns `{ "ok": true, "deleted": <count> }`.

### `POST /v1/cloud/files/folder`

```json
{ "path": "docs/reports" }
```

Creates an empty folder marker. Returns a folder `CloudFileEntry`.

### `POST /v1/cloud/files/move`

```json
{ "from": "docs/old.txt", "to": "docs/new.txt" }
```

Copies then deletes a file or folder tree. Destination collisions return
`CLOUD_FILES_CONFLICT`.

### `POST /v1/cloud/jobs/clear`

Deletes terminal cloud jobs (`completed`, `failed`, `cancelled`, `missed`,
`needs_login`, `needs_unlock`) for the signed-in account. Queued/claimed/running
jobs are never removed. Returns `{ "cleared": <count> }`.

### Machine specs

`GET /v1/cloud/status` machines now include:

```json
"specs": {
  "cpu": "1 shared vCPU",
  "memoryMb": 2048,
  "storageGb": 10,
  "region": "fra"
}
```

`status` reconciles the stored machine state with the provider, so a runner that
exited after a completed job reports `stopped` without a manual Turn off.

### Automatic task artifacts

After a cloud task finishes, the runner hashes the cloud `ai_files` workspace
before and after the run, then uploads **new or changed** files (up to 50 MiB
each) to Cloud Files at the same relative path. This is how a CSV written by a
Script step appears in Files → Cloud. Uploads use the machine token, not a
desktop session; failures are logged and do not change a completed task to
failed. Unchanged bundle files are not re-uploaded.

---

## Cloud copies (ADR-071)

A cloud task is now a **copy** with its own id and a `cloudCopyOf` origin.
The desktop original is never mutated.

- Copy: `task_duplicate(taskId, target: "cloud", includeSchedule)` creates the
  copy (READY, named "<name> (Cloud)"). Task copies drop the schedule and
  enter the cloud task catalog; schedule copies keep it, are excluded from the
  catalog, and appear only under Cloud schedules (paused). Copying a schedule
  also switches the local schedule off.
- Start (Unstarted): resume the server schedule then `POST /v1/cloud/run-now`
  (PWA parity). No desktop task is changed; the local copy is not required.
- Delete: `POST /v1/cloud/tasks/:taskId/delete` removes that task's schedules,
  cancels active jobs, deletes terminal jobs, and removes the catalog row;
  the desktop then deletes the local copy. Legacy cloud tasks (no origin) get
  a desktop copy first.

The Desktop IPC facade adds `cloud_task_delete`. Cloud queues no longer offer
an Update action: Start re-syncs the latest definition.
