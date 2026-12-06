# CLIENT_ACCESS_API

**Status:** Implemented (Stage 32G)
**Base:** `https://<backend>/v1`
**Contract:** `server/src/client/handlers.ts`

All responses are JSON. Errors use `{ "code", "message" }` with a stable HTTP
status. Invite codes and passkeys are accepted only in request bodies and are
never returned after creation/setup.

---

## Agency routes (Keres account session)

### Create a client access key

```http
POST /v1/orgs/{orgId}/workspaces/{workspaceId}/access-keys
```

```json
{ "label": "Client A ops", "role": "viewer", "expiresInDays": 14 }
```

`201`:

```json
{
  "keyId": "wk_...",
  "orgId": "org_...",
  "workspaceId": "ws_...",
  "label": "Client A ops",
  "role": "viewer",
  "status": "active",
  "expiresAtMs": 1790000000000,
  "createdAtMs": 1789000000000,
  "code": "ck_wk_....<secret>"
}
```

The `code` is shown once. Only a PBKDF2 verifier is stored.

### List keys

```http
GET /v1/orgs/{orgId}/workspaces/{workspaceId}/access-keys
```

Returns metadata only; no secret or verifier.

### Revoke a key

```http
DELETE /v1/orgs/{orgId}/workspaces/{workspaceId}/access-keys/{keyId}
```

Revokes the key, its seats, and their sessions.

### Seats

```http
GET    /v1/orgs/{orgId}/workspaces/{workspaceId}/seats
DELETE /v1/orgs/{orgId}/workspaces/{workspaceId}/seats/{seatId}
```

### Messages

```http
POST /v1/orgs/{orgId}/workspaces/{workspaceId}/messages
{ "title": "Welcome", "body": "Your workspace is ready.", "priority": "normal", "seatId": null, "expiresInDays": 30 }
```

```http
GET    /v1/orgs/{orgId}/workspaces/{workspaceId}/messages
GET    /v1/orgs/{orgId}/workspaces/{workspaceId}/messages/{messageId}/receipts
DELETE /v1/orgs/{orgId}/workspaces/{workspaceId}/messages/{messageId}
```

Owner list includes `delivered`, `read`, and `acknowledged` counts.

Permissions: `client_key.manage` (create/revoke), `message.send`,
`message.read`, `workspace.read`. A viewer cannot create keys or send messages.

---

## Client routes (no Keres account)

### Exchange an invite

```http
POST /v1/client/auth/key
{ "key": "ck_wk_....<secret>", "deviceId": "device_1", "deviceName": "Client phone" }
```

`201`:

```json
{
  "seatId": "seat_...",
  "setupToken": "...",
  "setupExpiresAtMs": 1789000900000,
  "workspaceId": "ws_...",
  "orgId": "org_...",
  "role": "viewer",
  "label": "Client A ops"
}
```

The invite is consumed atomically; a replay returns `403`. A paused workspace
returns `423`. No workspace data is available yet.

### Set the client passkey (mandatory)

```http
POST /v1/client/seat/passkey
{ "seatId": "seat_...", "setupToken": "...", "passkey": "at-least-8-chars" }
```

`200` sets an HttpOnly `keres_client` cookie and returns
`{ seatId, workspaceId, role, expiresAtMs }`.

### Sign in

```http
POST /v1/client/auth/passkey
{ "seatId": "seat_...", "passkey": "...", "deviceId": "device_1" }
```

Device-bound. A different device returns `403` until an agency reset. Five
failures lock the seat for 15 minutes (`429`).

### Session surface

```http
GET  /v1/client/me
GET  /v1/client/messages
POST /v1/client/messages/{id}/read
POST /v1/client/messages/{id}/acknowledge
POST /v1/client/logout
```

`/v1/client/me` returns the seat label, role, workspace identity,
`pausedUntilMs`, and capabilities. When client access is paused, data routes
return `423`; `/me` remains available.

---

## Security properties

- One key = one workspace; one device per seat by default.
- Client routes resolve workspace from the session, never from the URL/body.
- A client seat cannot call organization, billing, member, settings, or
  sibling-workspace routes.
- Invite secret, passkey verifier, and session hash never appear in list
  responses, logs, or audit.
- Revocation kills derived sessions immediately.

---

## Platform announcements (Stage 32I)

Operator (requires `x-admin-key: $ADMIN_API_KEY`; `x-operator-id` is recorded):

```http
GET    /v1/admin/announcements
POST   /v1/admin/announcements
DELETE /v1/admin/announcements/{announcementId}
```

Create body:

```json
{
  "title": "Maintenance",
  "body": "Tonight at 22:00 UTC.",
  "priority": "normal",
  "link": "https://status.keresruntime.com",
  "audienceKind": "all | agencies | client_seats | orgs | workspaces | seats",
  "audienceIds": ["org_...", "ws_...", "seat_..."],
  "ttlDays": 30,
  "confirmBroadAudience": true
}
```

`confirmBroadAudience` is required for `all`, `agencies`, and `client_seats`.
Audiences are resolved server-side; a caller never supplies its own audience.

Account and client-seat feeds:

```http
GET  /v1/announcements
POST /v1/announcements/{announcementId}/read
GET  /v1/client/announcements
POST /v1/client/announcements/{announcementId}/read
```

Announcements are separate from agency messages and task alerts. They never
contain tenant data, credentials, cookies, or task output.

---

## Credits (Stage 32E)

Credit enforcement is enabled with `CLOUD_CREDITS_ENFORCED=1`. A run reserves
`MAX(50, 200)` credits before boot; measured compute settles on completion.
Settlement is idempotent by run id, and a wallet never goes below zero.
`CLOUD_CREDIT_MARKUP` defaults to `3`.

```http
GET  /v1/orgs/{orgId}/credits
GET  /v1/orgs/{orgId}/workspaces/{workspaceId}/credits
POST /v1/orgs/{orgId}/credits/topup            (owner: organization.billing)
POST /v1/admin/orgs/{orgId}/credits/topup      (operator: ADMIN_API_KEY)
```

Top-up body: `{ "credits": 10000, "idempotencyKey": "pack:..." }`. The ledger
never stores tenant content or secrets.

## LLM proxy (Stage 32F)

```http
POST /v1/llm/chat
{
  "workspaceId": "ws_...",
  "messages": [{ "role": "user", "content": "..." }],
  "mode": "managed | zdr | byok",
  "byok": { "apiKey": "...", "baseUrl": "https://...", "model": "..." },
  "maxTokens": 1024,
  "tools": []
}
```

`managed` uses DeepSeek then OpenRouter; `zdr` uses OpenRouter only with data
collection denied; `byok` uses the caller key and skips token debits. Responses
return `{ provider, model, requestId, result }`. Keys are never returned or
logged.
