# CLI — Keres Cloud

Cloud is part of Pro and requires a signed-in account. The CLI uses the same
control-plane API and the same machine as the Desktop.

```bash
keres auth login --email you@example.com
keres cloud status
```

## Machine

```bash
keres cloud enable --profile "Client A" --pack efficient
keres cloud sync --profile "Client A"
keres cloud disable
keres cloud remove
keres cloud enroll --profile "Client A"
```

Packs: `efficient` (1 GB / 10 GB workspace), `balanced` (2 GB / 7 GB),
`power` (4 GB / 5 GB). `sync` uploads the encrypted profile bundle with escrow
enabled so scheduled runs can unlock it offline.

## Tasks and schedules

```bash
keres cloud run "Daily report" --profile "Client A"
keres cloud schedules
keres cloud jobs
keres cloud clear
```

The full schedule API is available through the authenticated escape hatch:

```bash
keres cloud api POST /v1/cloud/schedules/sync --body '{
  "taskId":"task_123",
  "taskName":"Daily report",
  "scheduleLabel":"Every day at 09:00",
  "profileGroupId":"profile_123",
  "recurrence":"daily",
  "periodMs":86400000,
  "runAtMs":1790000000000,
  "timezone":"America/Los_Angeles",
  "missedPolicy":"skip",
  "definition":{"kind":"daily","timezone":"America/Los_Angeles","hour":9,"minute":0}
}'

keres cloud api POST /v1/cloud/schedules/<SCHEDULE_ID>/pause
keres cloud api POST /v1/cloud/schedules/<SCHEDULE_ID>/resume
keres cloud api DELETE /v1/cloud/schedules/<SCHEDULE_ID>
```

The server resolves the IANA timezone (including DST) and stores
`taskName`/`scheduleLabel` so run history is human-readable.

## Cloud browser

```bash
keres cloud browser --profile "Client A"
```

Prints the secured remote-login URL. Open it to sign in or clear a challenge.
The session is short-lived and account-scoped.

## Cloud Files

```bash
keres cloud files list [docs]
keres cloud files upload report.pdf --path docs/report.pdf
keres cloud files download docs/report.pdf --output ./report.pdf
keres cloud files mkdir backups
keres cloud files delete docs/old.pdf
keres cloud files copy docs/a.pdf docs/b.pdf
keres cloud files move docs/b.pdf archive/b.pdf
```

Collisions are never overwritten. Files, folders, and copies auto-version as
`name (1).ext`, `name (2).ext`, and so on; the returned path is the actual one.

## Any other cloud API

The escape hatch is limited to `/v1/cloud/` and keeps the account token in the
Authorization header:

```bash
keres cloud api GET /v1/cloud/usage
keres cloud api GET /v1/cloud/files?path=backups
keres cloud api POST /v1/cloud/jobs/<JOB_ID>/cancel
keres cloud api POST /v1/cloud/remote-login --body '{"machineId":"...","profileId":"...","loginUrl":"about:blank"}'
```
