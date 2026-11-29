# Keres Remote API (PWA)

Base: `https://api.keresruntime.com` or the same-origin proxy
`https://app.keresruntime.com/api`.

Authentication: a **device passkey** generated in the signed-in Desktop app.
The passkey is entered once per phone; the server returns an opaque
`__Host-keres_pwa` HttpOnly cookie. There is no email magic-link flow on the PWA.

State-changing cookie requests must present the PWA origin and `x-keres-pwa: 1`.

## Device passkeys (Desktop, bearer auth)

```text
POST   /v1/pwa/passkeys        { label }
GET    /v1/pwa/passkeys
DELETE /v1/pwa/passkeys/:id
```

`POST` returns the readable `passkey` once. The server stores only a PBKDF2
verifier; the readable value is kept in the Desktop OS keyring so settings can
hide/show it later. One passkey binds to one PWA device on first use.

## PWA sign-in

```text
POST /v1/pwa/auth/passkey
{
  "passkey": "kp_pk_...",
  "deviceId": "pwa_...",
  "deviceName": "iPhone",
  "platform": "iOS"
}
GET  /v1/pwa/session
POST /v1/pwa/logout
```

Unlock never returns account tokens. It sets the opaque session cookie. A
passkey already bound to a different device is rejected with
`PASSKEY_ALREADY_BOUND`; generate a new passkey in Desktop.

## Devices and passkeys

```text
GET    /v1/pwa/devices
DELETE /v1/pwa/devices/:sessionId
```

Revoking a device also revokes its bound passkey and all sessions on it.

## Push

```text
GET    /v1/pwa/push/public-key
POST   /v1/pwa/push/subscribe  { endpoint, keys: { p256dh, auth } }
DELETE /v1/pwa/push/subscribe  { endpoint }
```

## Alerts

```text
GET  /v1/pwa/alerts?view=current|past
POST /v1/pwa/alerts/:id/acknowledge
POST /v1/pwa/alerts/:id/resolve
POST /v1/pwa/alerts/:broadcastId/read
POST /v1/pwa/schedules/:scheduleId/alerts/archive-run
POST /v1/pwa/events
```

`/v1/pwa/events` is the Desktop bridge for local schedules. It accepts task,
schedule, run, status, and error metadata only.

## Cloud

The PWA uses the normal cloud API with its cookie session:

```text
GET  /v1/cloud/status
GET  /v1/cloud/tasks
POST /v1/cloud/tasks/sync
POST /v1/cloud/schedules/sync
POST /v1/cloud/schedules/:id/pause|resume
DELETE /v1/cloud/schedules/:id
POST /v1/cloud/run-now
POST /v1/cloud/remote-login
POST /v1/cloud/remote-login/:id/close
GET  /v1/cloud/files?path=
...
```

Remote-login responses include `wsUrl` for the native noVNC client. Mobile requests may send `viewportWidth` and `viewportHeight`; the server clamps them and starts the machine at that exact remote resolution.

## Alert policy

```json
{
  "events": ["failed", "missed", "needs_login", "recovered"],
  "destinations": ["keres_remote"],
  "autoArchive": "next_run"
}
```

When the next run starts, previous-run alerts become `superseded`. Security
alerts are never run-scoped.
