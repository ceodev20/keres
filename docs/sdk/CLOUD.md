# SDK — Keres Cloud

```ts
import { KeresCloudClient } from "@keres/sdk";

const cloud = new KeresCloudClient({
  token: process.env.KERES_CLOUD_TOKEN!,
  // baseUrl: "https://api.keresruntime.com"
});

const status = await cloud.status();
```

The cloud client is account-scoped and Pro-gated on the server. It uses the
same HTTPS API as the Desktop app. Tokens stay in the `Authorization` header.

## Machines

```ts
await cloud.enable({
  profileGroupId: "profile_123",
  pack: "efficient",   // efficient | balanced | power
  keyMode: "escrow",   // escrow enables unattended runs
  region: "fra",
});
await cloud.disable("cm_123");
await cloud.remove("cm_123");
await cloud.enrollServer("profile_123");
```

## Sync a profile bundle

```ts
const bytes = new Uint8Array(await readFile("workspace.kbundle"));
const bundleId = await cloud.syncProfile({
  profileGroupId: "profile_123",
  bundle: bytes,
  keyMode: "escrow",
  dataKeyB64: process.env.KERES_BUNDLE_KEY,
});
```

The bundle must already be encrypted by the Desktop/CLI. The SDK never sees
plaintext profile data.

## Runs and schedules

```ts
const job = await cloud.runNow({
  taskId: "task_123",
  taskName: "Daily report",
  profileGroupId: "profile_123",
});

await cloud.syncSchedule({
  taskId: "task_123",
  taskName: "Daily report",
  scheduleLabel: "Every day at 09:00",
  profileGroupId: "profile_123",
  recurrence: "daily",
  periodMs: 86_400_000,
  runAtMs: Date.now() + 60_000,
  timezone: "America/Los_Angeles",
  missedPolicy: "skip",
  definition: {
    kind: "daily",
    timezone: "America/Los_Angeles",
    hour: 9,
    minute: 0,
  },
});

await cloud.setScheduleState("schedule_123", "pause");
await cloud.deleteSchedule("schedule_123");
await cloud.cancelJob(job.jobId);
await cloud.clearJobs();
```

The server resolves IANA timezones (including DST) and stores task/schedule
labels for history.

## Cloud Files

```ts
const listing = await cloud.filesList("backups");
await cloud.filesUpload("backups/workspace.kbackup", bytes);
const downloaded = await cloud.filesDownload("backups/workspace.kbackup");
await cloud.filesMkdir("archive");
await cloud.filesCopy("backups/a.kbackup", "archive/a.kbackup");
await cloud.filesMove("archive/a.kbackup", "archive/b.kbackup");
await cloud.filesDelete("archive/b.kbackup");
```

Uploads, folders, copies, and moves auto-version collisions
(`name (1).ext`) instead of overwriting. The returned path is the actual one.

## Remote browser

```ts
const session = await cloud.remoteLogin("cm_123", "profile_123", "about:blank");
console.log(session.viewUrl); // short-lived, account-scoped noVNC URL
await cloud.closeRemoteLogin(session.sessionId);
```

## Billing and usage

```ts
await cloud.usage();
await cloud.checkout("compute");       // returns { url }
await cloud.checkout("storage_once");  // one-time variant
```
