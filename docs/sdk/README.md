# Keres SDK

Two clients, deliberately separate:

| Client | Talks to | Use for |
| --- | --- | --- |
| `keres.connect()` / `keresRequest()` | the local Keres gateway | browser profiles, pages, automation, workflows |
| `KeresCloudClient` | the Keres Cloud control plane | cloud machines, schedules, runs, Cloud Files |

```bash
npm install @keres/sdk
```

```ts
import { keres, KeresCloudClient } from "@keres/sdk";
```

- [Browser and management API](BROWSER.md)
- [Cloud API](CLOUD.md)
- [Low-level gateway requests](MANAGEMENT.md)

## Configuration

| Variable | Purpose |
| --- | --- |
| `KERES_GATEWAY_ENDPOINT` | Gateway WebSocket URL. Defaults to the desktop's published endpoint file. |
| `KERES_GATEWAY_TOKEN` | Gateway bearer token. |
| `KERES_CLOUD_TOKEN` | Keres account access token for cloud. |
| `KERES_CLOUD_URL` | Cloud base URL. Defaults to `https://api.keresruntime.com`. |

Tokens are sent in headers or the gateway's first frame. They never belong in
URLs or logs.

## Python cloud client

`keres-sdk` now includes `KeresCloudClient` for the account control plane, with
the same status, run, schedule, remote-login, and Cloud Files operations as the
JavaScript client. It uses the standard library HTTP client and reads
`KERES_CLOUD_TOKEN` / `KERES_CLOUD_URL`.
