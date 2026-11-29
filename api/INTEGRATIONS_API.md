# INTEGRATIONS_API.md

**Status:** Implemented (Stage 25)
**Stability:** Stable; additive changes only
**Channel:** Tauri IPC (`invoke`)

---

## 1. Scope

The external-integration surface connects Keres to third-party services
(Slack, email, CRM, …) through Composio — Keres owns tasks, results, and
permissions; Composio owns the hundreds of native SaaS integrations Keres
never rebuilds (STAGES.md Stage 25, ADR-030).

Two directions share one boundary:

- **Mid-run tools:** agents call `composio_list_tools` / `composio_execute`
  through the Stage 22 permission funnel (execution asks under every preset
  except Autonomous). The model sees account ids and payloads, never keys.
- **Recorder "AI decides" steps:** desktop replay offers the same two tools
  to the step's model with a bounded (4-round) discover→act→confirm loop;
  every call lands in run history (`ai_fixes`, kind `connector`). Replay is
  user-started, so the step's calls are user-authorized. Text-only when no
  key is saved.
- **Post-task delivery:** finished attempts hand results to Composio on a
  detached worker (see `TASK_API.md` §TaskDelivery). Decoupled from status.

Secret rules: the Composio project API key lives ONLY in the OS keyring
(`composio::api_key`) and travels over IPC once into it; connected-account
OAuth tokens never enter Keres (Composio manages them server-side). Nothing
returned by these commands contains key material. Error surfaces use
normalized `CONNECTOR_*` codes, never raw provider HTTP detail.

---

## 2. Commands

All requests/responses use camelCase; errors serialize as `KeresErrorDto`
(category `ENTERPRISE`).

| Command                            | Args                                                  | Returns                         | Notes                                                                                                                                                                                                                                                                                                 |
| ---------------------------------- | ----------------------------------------------------- | ------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `integrations_status`              | —                                                     | `IntegrationsStatus`            | Key presence + one lightweight probe; never errors on unhealthy                                                                                                                                                                                                                                       |
| `integrations_set_key`             | `apiKey`                                              | `void`                          | Paste-forgiving (trims whitespace/quotes/`Bearer `), refuses personal `ck_…` "For you" keys with dashboard guidance, stores in keyring; `ConnectorUpdate`. UI probes config access after save and warns on scoped/limited keys                                                                        |
| `integrations_clear_key`           | —                                                     | `void`                          | Removes keyring entry; `ConnectorDelete`                                                                                                                                                                                                                                                              |
| `integrations_test`                | —                                                     | `number`                        | Reachability probe; returns connected-account count                                                                                                                                                                                                                                                   |
| `integrations_toolkits`            | —                                                     | `ToolkitInfo[]`                 | Distinct toolkits distilled from the tool catalog                                                                                                                                                                                                                                                     |
| `integrations_tools`               | `toolkit?`, `limit?`                                  | `IntegrationTool[]`             | Descriptions truncated; side-effect class per tool                                                                                                                                                                                                                                                    |
| `integrations_accounts`            | —                                                     | `ConnectedAccount[]`            | Ids, toolkit, status — no credential material                                                                                                                                                                                                                                                         |
| `integrations_auth_configs`        | `toolkit?`                                            | `AuthConfig[]`                  | Sign-in methods per service (OAuth-first discovery)                                                                                                                                                                                                                                                   |
| `integrations_connect`             | `authConfigId`                                        | `LinkSession`                   | Hosted Connect Link URL; frontend opens it, then polls accounts                                                                                                                                                                                                                                       |
| `integrations_connect_service`     | `toolkit`                                             | `ServiceLink`                   | One-click OAuth: resolves display names/slugs to the canonical toolkit via the live catalog, then the default sign-in; starts the flow. When managed provisioning fails for a credential-scheme service, routes to key guidance (`CONNECTOR_AUTH_REQUIRED`); unknown names stay `CONNECTOR_NOT_FOUND` |
| `integrations_toolkit_auth`        | `toolkit`                                             | `ToolkitAuth`                   | How a service signs in (managed OAuth and/or credential methods with the provider's own field names); read-only, no values cross it                                                                                                                                                                   |
| `integrations_connect_with_key`    | `toolkit`, `mode`, `fields: [{name, value}]`          | `ConnectedAccount`              | Key connect for API-key/bearer/Basic services; values travel once into Composio (stored on the account there), never persisted/logged/returned; `ConnectorCreate`                                                                                                                                     |
| `integrations_disconnect`          | `accountId`                                           | `void`                          | Revokes at provider, then deletes; `ConnectorDelete`                                                                                                                                                                                                                                                  |
| `integrations_set_account_enabled` | `accountId`, `enabled`                                | `void`                          | Disable keeps config for re-enable; `ConnectorUpdate`                                                                                                                                                                                                                                                 |
| `integrations_execute_tool`        | `request: {toolSlug, arguments, connectedAccountId?}` | `{successful, preview, error?}` | Manual test action; bounded preview; `ConnectorUpdate`                                                                                                                                                                                                                                                |

Reads guard as `connector.read` (Member-compatible); mutations guard as the
matching `connector.create/update/delete` (Manager+). Every guarded operation
lands in the enterprise audit log. See `ENTERPRISE_API.md` for the matrix.

### IntegrationsStatus

```jsonc
{ "configured": true, "health": "healthy" | "degraded" | "auth_required" | "disconnected", "accountCount": 1,
  "keyLen": 43 /* saved-key length; truncated-paste diagnostic, never the key */ }
```

When `health` is `auth_required`, auth failures name the cause Composio
reported (e.g. invalid project key) plus the exact next step, and the UI
shows a troubleshooting box with the saved-key length. Rejected keys never
echo key fragments anywhere in the chain.

### ConnectedAccount

```jsonc
{ "id": "ca_…", "toolkit": "slack", "status": "active" | "inactive" | "expired" | "connecting" | "error",
  "disabled": false }
```

`status` is the OAuth lifecycle (`connecting` = still settling on
Composio's side — re-check, don't despair); `disabled` is the independent
administrative switch. Only `active` + enabled accounts execute or
deliver; anything else surfaces as `CONNECTOR_AUTH_REQUIRED` with an
honest `skipped` delivery record.

The account list is deliberately unfiltered by user: website-created
connections carry the dashboard user's id, and filtering would hide the
user's own accounts. Execution pins identity from an explicit
`connectedAccountId` (no `user_id` sent); `user_id` travels only for
default-account resolution.

### AuthConfig / ServiceLink

```jsonc
// AuthConfig: { "id": "ac_…", "toolkit": "slack", "name": "Slack OAuth",
//   "authScheme": "OAUTH2", "managed": true, "enabled": true }
// ServiceLink: { "accountId": "ca_…", "redirectUrl": "https://…",
//   "toolkit": "slack", "authConfigName": "Slack OAuth" }
```

`integrations_connect_service` reuses an existing usable config, or
provisions a Composio-managed OAuth one (`POST /auth_configs`,
`use_composio_managed_auth`) and links against it — the user never visits
the dashboard for setup. When a setup for the same toolkit is already
settling, it refuses with finish-or-remove guidance instead of stacking
another pending row. The returned `accountId` is the poll key (it
transitions to ACTIVE once the user authorizes on the hosted page). When
managed provisioning fails, the toolkit's own sign-in options are read
before giving up: credential-scheme services (Apify and friends) route to
key guidance (`CONNECTOR_AUTH_REQUIRED`, "connect it with an API key");
unmanaged OAuth with no config-creation requirements (e.g. DCR toolkits)
gets a custom config provisioned and links immediately — still one click;
methods needing the user's own app credentials, and truly unknown names,
keep the honest guidance / `CONNECTOR_NOT_FOUND`. A known service whose
detail fetch fails reports the hiccup (`CONNECTOR_PROVIDER_ERROR`,
"couldn't read how X signs in"), never the stale dashboard text. The
sign-in URL opens via the system browser (opener plugin); copy-link is the
always-available fallback.

### ToolkitAuth / key connect

```jsonc
// ToolkitAuth: { "slug": "apify", "name": "Apify", "managedOauth": false,
//   "methods": [{ "mode": "API_KEY", "name": "API Key",
//     "hintUrl": "https://…", "fields": [
//     { "name": "api_key", "label": "API token", "secret": true, "required": true }] }],
//   "guideUrl": null }
```

Managed OAuth covers only part of the catalog: API-key, bearer-token, and
Basic-auth services have no Composio-managed sign-in, so the OAuth-only
path used to dead-end on them ("service X does not exist"). The UI asks
`integrations_toolkit_auth` first: managed services keep the one-click
link; credential services render an inline form from the provider's own
field names (secrets as password inputs, hint links to where the key
lives). `integrations_connect_with_key` then reuses or creates a custom
auth config (`use_custom_auth` with camelCase `authScheme` — live-probed:
snake_case is rejected by Composio; empty credentials) and creates the
connected account in one call (`POST /connected_accounts` with the pasted
values and `user_id` nested inside `connection`, per the v3.1 schema).
Field names are revalidated against the live toolkit detail —
unknown names fail loudly, required ones must be present. A provider-side
refusal becomes "rejected those credentials — check the key and try
again" (fixed text; Composio's detail is never appended because provider
messages can echo the submitted value). Values are memory-only: validated
by length, never logged, never echoed, never stored — Composio holds them
on the account server-side.

Key model: Keres requires the Platform **project** API key (`x-api-key`,
dashboard: Platform → project → Settings → API Keys) — not the personal
"For you" consumer key and not an organization key.

### IntegrationTool

```jsonc
{ "slug": "SLACK_SEND_MESSAGE", "toolkit": "slack", "name": "", "description": "…", "actionClass": "read" | "write" | "destructive" }
```

`read` tools observe; `write` changes external state; `destructive` deletes.
Unknown slugs classify `write` (conservative), and agent-side execution of
any `composio_execute` call is High risk regardless of this hint.

---

## 3. Connect flow (desktop)

Desktop Keres hosts no callback server. The flow is link + poll:

1. `integrations_connect(authConfigId)` → `{id, redirectUrl}`.
2. Frontend opens `redirectUrl` in a browser (the user authorizes at the provider; Composio creates the account server-side).
3. Frontend polls `integrations_accounts` until the new `active` account appears.
4. `integrations_disconnect(accountId)` revokes + deletes at any time.

Key-based services (no managed OAuth) skip the browser: `integrations_toolkit_auth`
renders the form, `integrations_connect_with_key` returns the created
`ConnectedAccount` directly, and the UI reloads status + accounts (values
are cleared from form state on settle, success or failure).

---

## 4. Error codes

`CONNECTOR_NOT_CONFIGURED`, `CONNECTOR_AUTH_REQUIRED`,
`CONNECTOR_PERMISSION_DENIED`, `CONNECTOR_RATE_LIMITED` (with retry hint),
`CONNECTOR_TIMEOUT`, `CONNECTOR_NETWORK_ERROR`,
`CONNECTOR_INVALID_REQUEST` (never retried), `CONNECTOR_NOT_FOUND`,
`CONNECTOR_PROVIDER_ERROR`. Retryable for delivery: rate-limited, timeout,
network, provider errors (3 attempts, 10s backoff); everything else is
terminal or an honest skip. Messages never contain key material.

---

## 5. What this API must not own

Browser execution, agent reasoning, permission decisions (the Stage 22
engine decides; this layer only transports), credential storage beyond the
single keyring entry, workspace data (never sent to Keres servers — only to
Composio per explicit user configuration), and inbound triggers
(webhook/event → task is a later stage).

---

## 6. Managed integrations (ADR-072)

The default transport is **managed**: no Composio key exists on the device.
The desktop calls the Keres backend, which holds the platform key and proxies
a strict operation allowlist (`server/src/integrations/proxy.ts`).

- `integrations_status` gains `mode: "managed" | "byo"`.
- `integrations_mode` returns `auto | managed | byo`; `auto` resolves to managed
  (BYO is explicit, so a legacy key is never used silently).
- `integrations_set_mode` persists the choice and switches immediately.
- Managed errors: `INTEGRATION_NOT_CONFIGURED` (deployment),
  `INTEGRATION_PATH_DENIED`, `INTEGRATION_ACCOUNT_NOT_FOUND`, and
  `INTEGRATION_QUOTA_EXHAUSTED` (402, translated to the upgrade moment).
- Identity is server-owned: the Keres account maps to `keres-<accountId>`.
  A client-supplied `user_id` is ignored and account-scoped writes verify
  ownership before forwarding.
- Free accounts get 10 executions per UTC month; Pro is unlimited. Reads are
  never metered.
- Platform auth configs (`GET /auth_configs`) are surfaced as one-click
  "Ready to connect" services in the desktop; adding a service on Composio
  makes it appear automatically.
- Cloud delivery uses the same proxy with the runner's machine token and
  `x-keres-job-id` / `x-keres-job-token`; managed bundles carry no key.

BYO mode keeps the original keyring flow and direct Composio calls. The key UI
and mode switch exist only under Settings -> Advanced -> Developer tools.
