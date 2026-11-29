# SDK — low-level gateway requests

`keresRequest` opens a short-lived authenticated gateway connection, sends one
method, and closes it.

```ts
import { keresRequest } from "@keres/sdk";

const profiles = await keresRequest("profiles.list", {}, {
  endpoint: "ws://127.0.0.1:9379/gateway",
  token: process.env.KERES_GATEWAY_TOKEN,
});
```

## Methods

| Method | Params |
| --- | --- |
| `connection.info` | none |
| `profiles.list` | none |
| `profile.get` | `profileId` |
| `profile.create` | profile fields (`name`, `engine`, `environment`, ...) |
| `profile.update` | `profileId` + fields |
| `profile.delete` | `profileId`, `force` |
| `profile.launch` | `profileId` |
| `profile.stop` | `profileId` |
| `sessions.list` | none |
| `session.close` | `sessionId` |
| `workflows.list` | none |
| `workflow.get` | `recordingId` |
| `workflow.replay` | `recordingId`, `profileId` |
| `automation.capabilities` | `sessionId` |

Browser operations ride the `Browser`/`Page` classes; they are not raw
`keresRequest` methods.

## Authentication

The gateway token is sent as the first WebSocket frame, never in the URL. The
desktop publishes the endpoint at
`<app data>/gateway/endpoint.json`; `resolveEndpoint()` reads it when no
explicit endpoint or `KERES_GATEWAY_ENDPOINT` is supplied.

## Errors

Gateway failures are typed (`KeresError`, `ConnectionError`, `TimeoutError`,
`PermissionDeniedError`, `UnsupportedCapabilityError`). Capability errors mean
the selected engine honestly cannot perform that action; they are not silent
downgrades.
