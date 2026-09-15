// Deploy runbook: Supabase (project fxjblbllhnhetqjepnli) + Cloudflare Worker.
// Secrets travel via environment variables ONLY — never committed, never
// logged. `opencode_input.txt` (gitignored) holds the development tokens.

## Live deployment record (Sept 2026)

- Workers.dev subdomain registered: `keres` (via API; account
  `9f0a85b8305f312a984eae907dec2913` had none, deploy failed until created).
- KV namespaces: staging `LINKS` = `84b1903c3e3c447b913385db6edae231`,
  production `LINKS` = `e62b7dd8c3d946f7b11aeb5c5c3ca1a7` (pending links must
  be global across isolates — in-memory alone returned 404 on poll).
- Staging: https://keres-backend-staging.keres.workers.dev — smoke green
  (`node scripts/smoke.mjs`).
- Production: https://keres-backend-production.keres.workers.dev — smoke green.
- Secrets set per env: `SUPABASE_URL`, `ENTITLEMENT_WEBHOOK_SECRET`
  (generated 32-byte hex, handed to owner once — Cloudflare never reveals
  values again). `SUPABASE_ANON_KEY` / `SUPABASE_SERVICE_ROLE_KEY` NOT set:
  blocked (see Supabase note below) — entitlement/device endpoints honestly
  return `BACKEND_NOT_CONFIGURED` until they are.
- Desktop wiring: set `KERES_BACKEND_URL` to the staging or production URL
  above (env only, never committed); sign-in link issuance works end to end,
  poll stays `pending` until the account portal approves (future work).

## Supabase status: LIVE (Sept 2026 — new project, keys rotated in)

The old ref `fxjblbllhnhetqjepnli` was dead (bad `sbp_` token + NXDOMAIN).
With a fresh token the account held one paused project, so a new one was
created instead:

- Project `keclopuyzcfpndstejll` ("keres-backend", eu-central-1, free,
  ACTIVE_HEALTHY). API: `https://keclopuyzcfpndstejll.supabase.co`.
- Migration `0001_service_schema.sql` applied via the Management API
  `POST /v1/projects/{ref}/database/migrations` (recorded v20260915104749);
  all 5 `keres_*` tables verified reachable over REST. Direct Postgres was
  unusable from here (only IPv6 published for `db.*`, pooler auth rejected
  the creation-time password even after a confirmed API reset — the
  migrations endpoint is the reliable path).
- Worker secrets set on BOTH envs: `SUPABASE_URL` (new host),
  `SUPABASE_ANON_KEY`, `SUPABASE_SERVICE_ROLE_KEY` (legacy JWTs from
  `GET /v1/projects/{ref}/api-keys`).
- End-to-end proof per env (throwaway account, then deleted): Worker returns
  `200 plan=pro profileCap=null`, devices `200 []`, post-delete `404
  AUTH_SESSION_INVALID`. Nothing test-related remains in the database.
- Owner-held secrets (shown once at deploy time, never in git): DB password,
  both `ENTITLEMENT_WEBHOOK_SECRET` values, anon/service_role keys (always
  re-fetchable via the Management API with a valid token).

## Magic-link + Lemon Squeezy launch record (Sept 2026)

- Auth: Worker sends Supabase magic links (`POST /v1/auth/sign-in` with
  email), verifies callbacks, provisions the service identity on first
  verified sign-in, serves the `/signin` portal + `/billing/success` pages.
  Supabase redirect allow-list covers both Workers (callback/signin/success
  paths) via `PATCH /v1/projects/{ref}/config/auth`.
- Billing: Lemon Squeezy store `Keres` (475284). Webhooks registered per env
  (staging 134433, prod 134434) for order/subscription events, HMAC-verified
  in the Worker, flipping Pro/Free. `LEMON_SQUEEZY_VARIANT_ID=2129567`
  (monthly subscription) + API key set as secrets on both envs;
  `LEMON_SQUEEZY_TEST_MODE=true` until launch. Checkout creation verified
  live (test-mode URL returned). ⚠️ Dashboard shows the variant at
  1500000 ($15,000/mo?) and status pending — confirm price is 1500 ($15/mo)
  and publish it before going live.
- Supabase built-in mailer is heavily rate-limited (hit
  `over_email_send_rate_limit` after a couple of test sends): set custom
  SMTP (Supabase dashboard → Auth → SMTP) before production sign-in volume.
- simplicty rule kept: one email field to sign in, one Upgrade button,
  webhook-driven Pro via the existing Refresh — no new user concepts.

## Email deliverability record (Sept 2026 — custom SMTP live)

- Built-in mailer is hard-capped (`rate_limit_email_sent` stuck at 2 without
  custom SMTP — raising it requires SMTP fields present), so custom SMTP is
  mandatory, not optional.
- Supabase Auth now sends via `smtp.zoho.com:465` as
  `debbieblake88456@zohomail.com` (line 2 of `vallid_smtp.txt` — proven to
  both AUTH and SEND; line 1 could AUTH but Zoho refused sending with
  `550 5.4.6 unusual sending activity`). `rate_limit_email_sent=30`.
- OTP send verified live through the Worker (`sign-in → 201`). The
  token_hash click-through forwards verbatim to GoTrue `/verify` (same
  endpoint proven returning sessions); first real signup confirms the final
  hop. For production volume, move to Resend/Postmark — a personal Zoho
  account has daily sending caps.
- Billing E2E: checkout creation verified live on staging (test-mode URL
  returned for variant 2129567); webhook signature unit-tested; event→plan
  mapping (active/on_trial/past_due→Pro, else Free) applied via upserts that
  never clobber existing rows.

## 0. Prerequisites

- Supabase CLI (`supabase --version`)
- Wrangler (`npx wrangler --version`), run from `server/`
- Tokens in env (PowerShell shown; values from `opencode_input.txt`):

```powershell
$env:SUPABASE_ACCESS_TOKEN = "<sbp_...>"
$env:SUPABASE_DB_PASSWORD = "<db password>"
$env:CLOUDFLARE_API_TOKEN = "<cfut_...>"
```

Verify without printing secrets:

```powershell
if (-not $env:SUPABASE_ACCESS_TOKEN) { throw "missing SUPABASE_ACCESS_TOKEN" }
if (-not $env:CLOUDFLARE_API_TOKEN) { throw "missing CLOUDFLARE_API_TOKEN" }
```

## 1. Link + push the service-data schema

```powershell
Set-Location server
supabase link --project-ref fxjblbllhnhetqjepnli
supabase db push   # applies supabase/migrations/0001_service_schema.sql
```

Expected: only `keres_*` service tables; RLS enabled; device-cap trigger
present. Roll back with `supabase migration repair` / down-migration — never
hand-edit production tables.

## 2. Configure Worker secrets (never in wrangler.toml)

```powershell
Set-Location server
$env:SUPABASE_URL = "https://fxjblbllhnhetqjepnli.supabase.co"
npx wrangler secret put SUPABASE_URL
npx wrangler secret put SUPABASE_ANON_KEY
npx wrangler secret put SUPABASE_SERVICE_ROLE_KEY
npx wrangler secret put ENTITLEMENT_WEBHOOK_SECRET
```

## 3. Deploy (staging first)

```powershell
Set-Location server
npx wrangler deploy --env staging
# smoke:
Invoke-RestMethod https://<staging-host>/health
Invoke-RestMethod https://<staging-host>/version
npx wrangler deploy --env production
```

## 4. Smoke the contract (no secrets in output)

1. `POST /v1/auth/sign-in` with `{"deviceId":"smoke_1"}` → 201 + link.
2. `GET /v1/auth/poll?link_id=...` → `pending` (no approval in smoke).
3. `GET /health`, `GET /version` → 200.
4. Unknown route → 404 `NOT_FOUND`; unauthenticated
   `/v1/entitlements` → 401 `AUTH_REQUIRED`.
5. Desktop: set `KERES_BACKEND_URL=https://<staging-host>`, exercise
   `auth_sign_in` → `auth_poll` → `auth_entitlements` → `auth_sign_out`.
