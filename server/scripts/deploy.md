// Deploy runbook: Supabase (project fxjblbllhnhetqjepnli) + Cloudflare Worker.
// Secrets travel via environment variables ONLY — never committed, never
// logged. `opencode_input.txt` (gitignored) holds the development tokens.

## Live deployment record (Sept 2026)

- Workers.dev subdomain registered: `keres` (via API; account
  `9f0a85b8305f312a984eae907dec2913` had none, deploy failed until created).
- KV namespaces: staging `LINKS` = `84b1903c3e3c447b913385db6edae231`,
  production `LINKS` = `e62b7dd8c3d946f7b11aeb5c5c3ca1a7` (pending links must
  be global across isolates — in-memory alone returned 404 on poll).
- Staging: https://staging-api.keresruntime.com — smoke green
  (`node scripts/smoke.mjs`).
- Production: https://api.keresruntime.com — smoke green.
- Custom domains (Oct 2026): `wrangler.toml` pins `staging-api` +
  `api.keresruntime.com` as `custom_domain` routes per env; deploy
  provisions cert + DNS automatically. The workers.dev hosts are disabled
  for these workers — the custom domains are the ONLY serving hosts.
  Magic-link URLs prefer `PUBLIC_ORIGIN` (set per env in `wrangler.toml`),
  so sign-in emails use the custom domain even when a request arrives via a
  legacy workers.dev host.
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

- Status (Nov 2026): Supabase `SITE_URL` = `https://api.keresruntime.com`; the
  allow-list covers `api.keresruntime.com` and `staging-api.keresruntime.com`; Worker
  `PUBLIC_ORIGIN` pins email, checkout, and cloud URLs. The workers.dev
  fallback is closed.

## Email redirect fix (Sept 2026 — the broken localhost link)

- Symptom: confirmation emails linked to `http://localhost:3000` (Supabase
  SITE_URL default) instead of the Worker callback.
- Root cause: per-request `redirect_to` with a dynamic `?link_id=` query did
  not match the redirect allow-list, so GoTrue silently fell back to
  SITE_URL. Fixes, all live:
  1. `SITE_URL` → `https://api.keresruntime.com`
     (fallbacks land on us, never localhost). OWNER ACTION on the Oct 2026
     custom-domain move: update `SITE_URL` in the Supabase dashboard
     (Authentication → URL Configuration) to the custom domain, and make
     sure the redirect allow-list includes `https://api.keresruntime.com/*`
     (magic-link callback) alongside staging's twin.
  2. `link_id` moved into the callback PATH (`/v1/auth/callback/<id>`;
     `?link_id=` still accepted) with `/*` allow-list entries, then
     origin-only entries — path form matches reliably.
  3. Worker callback parses the id from either form.
- Both Workers redeployed + smoke-green. First real signup with a readable
  inbox confirms the final click hop.
- Follow-up: bare origins do NOT match sub-paths in GoTrue's redirect
  validation, so every redirect was still falling back to SITE_URL `/` —
  which had no route (JSON 404 "Unknown endpoint"). Fixed: allow-list now
  carries `/*` wildcard entries for both Workers, and `GET /` serves a
  friendly landing page instead of 404ing. Old clicked links are orphaned
  (token consumed, callback never ran) — request a fresh link from the app.
- Real root cause (live-proven Sept 2026): Supabase delivers the verified
  session in the URL FRAGMENT (`#access_token=…&refresh_token=…`), which
  browsers never send to servers — so the old server-side callback could
  never see any proof, and no link under that design could ever complete.
  Redesign: `GET /v1/auth/callback/<id>` serves a page that reads the
  fragment and POSTs it to `POST /v1/auth/complete`, which verifies with
  Supabase (fragment tokens via `/auth/v1/user`, query tokens via
  `/auth/v1/verify`) before the desktop poll unblocks. Full loop proven live
  on production: sign-in → Supabase click (303 + fragment) → complete →
  poll `complete` with account + Free plan. Expired clicks land on `/` or the
  callback with `#error=otp_expired` — both pages now say so and point back
  to the app for a fresh link.

## SMTP sender rotation (Sept 2026 — "could not send the email")

- Symptom: sign-in returned 502 `AUTH_EMAIL_FAILED`; direct `/otp` gave 500
  "Error sending confirmation email".
- Root cause: Zoho blocked the sender account
  (`5.4.6 Unusual sending activity detected`) after our test bursts — free
  Zoho accounts trip easily. Rotated to the next validated sender from
  `vallid_smtp.txt` (probe it with a direct send FIRST).
- Gotcha: PATCHing a subset of `smtp_*` fields WIPED the rest (host/port
  came back empty). Always PATCH the full mailer block with `smtp_port` as a
  STRING (`"465"`, not `465`), then GET to confirm every field.
- Verified: direct `/otp` → 200, Worker sign-in → 201.
- Standing warning: every live test burns the free-Zoho sending budget —
  prefer `generate_link` (no email) for loop tests, real sends only to prove
  delivery. Resend (or equivalent) remains the launch fix for mail volume.
- Brevo takeover (Sept 2026): user pointed Supabase custom SMTP at Brevo
  (`smtp-relay.brevo.com:587`, 300/day) via the dashboard. Note: auth config
  changes need ~1 min to propagate — retries during that window still fail
  with the old error. Verified after propagation: direct `/otp` → 200,
  Worker sign-in → 201.
- Redirect allow-list semantics (Sept 2026, live-traced): followed a real
  Brevo tracking link to Supabase and found the email STILL baked
  `redirect_to=<bare origin>` despite live `/*` allow-list entries — GoTrue's
  `*` does not span `/`, so multi-segment callback URLs never matched and
  every send fell back to SITE_URL. Fix: allow-list now carries wildcards at
  EVERY depth (`/v1/*`, `/v1/auth/*`, `/v1/auth/callback/*`) plus exact
  entries, for both Workers (14 entries). Any link sent before this fix is
  permanently baked wrong — a fresh link is required. Brevo click-tracking
  itself is transparent (clean 302, params intact) and stays on.
- Kill-shot redesign (Sept 2026): evil-redirect probe (`/otp` with
  `email_redirect_to=https://evil.example.test/cb`) returned 200 — GoTrue
  never honors our redirect loudly or at all, so depending on it was the
  whole outage. `/v1/auth/complete` now resolves by verified EMAIL when no
  live link_id is present (`LinkStore.findByEmail`, memory + KV), and `/`
  carries the same auto-complete script as the callback page. Proven live on
  production: complete with NO link_id → poll `complete` with the right
  account + device. Redirect honoring is now irrelevant — fallback clicks
  complete exactly like callback clicks.
- Session persistence (Sept 2026 — "session no longer valid" after restart):
  the desktop never reloaded the keyring refresh token into provider memory
  at startup, so the first backend call after every restart failed and the
  user had to magic-link again (each one burning SMTP budget). Fix (Rust):
  `AuthManager::hydrate_session()` on boot hands the keyring token to the
  provider with access marked expired, so the first call silently rotates.
  Live-proven refresh chain (rotate + reuse-tolerant). Full Rust suite:
  1470 passed, 0 failed. Net effect: sign in once per device, stay signed in
  ~30 days, ~1 email per user per device ever.
- Payment webhook blackhole (Sept 2026 — paid but stayed Free, Refresh did
  nothing): LS showed order paid + subscription active, Supabase had neither —
  the stored webhook secret didn't match LS, so every event got 403. Fix:
  rotated both webhook secrets (LS API PATCH needs ≤40 chars) + wrangler
  secrets, redeployed, replayed the user's subscription event signed
  correctly → entitlement `pro`, subscription `active`. Lesson: secret
  rotations must touch LS and Workers together; verify with a signed replay.
- Browser auto-open denied app-wide (Sept 2026): checkout box showed
  `system open failed (Not allowed to open url …)` — Tauri's
  `opener:allow-open-url` without a URL scope denies everything. NOT a user
  machine issue; every install affected. Fix: capability grants
  `allow: [{url: "https://**"}]` (frontend already enforces https-only);
  `security_baseline` test now asserts the scoped grant. Needs app
  rebuild/restart (Rust-adjacent config).
- Auto-listeners (Sept 2026): sign-in already self-completes via 2s poll;
  added entitlement auto-refresh on every sign-in appearance + a 15s watch
  (10-min cap) after checkout starts, so Pro unlocks by itself. Manual
  Refresh kept. Copy updated ("unlocks here by itself").

## No-browser sign-in UX (Sept 2026)

- The app no longer auto-opens the portal: after entering the email it shows
  an in-app "email sent" confirmation with spam/junk guidance, keeps the
  portal link visible + copyable, and polls. Portal page carries the same
  spam note. Copy updated in AccountCard + portal; tests updated.

## Device trust + operator console launch record (Oct 2026)- Migrations via the Management API (`POST /v1/projects/{ref}/database/migrations`,

Node `fetch` — PowerShell `ConvertTo-Json` mangles the body):
`0002_plan_aware_device_cap` (Free 2 / Pro unlimited trigger),
`0003_device_trust_states` (status/approved_by/client/last_country),
`0004_account_suspension` (suspended/reason/at). All three verified in the
migration list afterwards.

- Worker (device-bound leases, owner approval, caller verification,
  heartbeats, `/admin` console + `/v1/admin/*`): staging smoke-green
  (health/version/sign-in/poll/401-shape all hold), then production.
  `/version` now reports per-plan caps; `/v1/admin/accounts` 403s without
  the key and lists with it on both envs.
- `ADMIN_API_KEY` (64-hex) set via `wrangler secret put` on BOTH envs and
  recorded in `opencode_input.txt` (`admin_operator_key` — gitignored,
  memory-only). Rotation = generate + put + hand over once.
- Console: `https://api.keresruntime.com/admin`
  (staging twin on the staging host). Key in page memory only.

## Admin fixes + Free-disable follow-up (Oct 2026)

Live diagnosis showed two real issues, both fixed and redeployed:

- Search/detail returned nothing (`or=` filter silently matched zero rows
  on real PostgREST): admin queries now fetch bounded tables and merge in
  code; detail uses exact id. Verified live: `search=tunagee` → Pro row,
  detail 200.
- The desktop never wrote devices server-side, so the console showed 0/0
  for real accounts: new `POST /v1/devices` upsert, called best-effort on
  sign-in + every revalidation (backfills old accounts on next update).
- Old builds broke on the new required device fields: refresh/entitlements
  treat them as optional (legacy rotates unbound, never 400s).
- Free-disable: migration `0005_suspension_message`; suspend accepts a
  user-facing message shown verbatim in-app; suspended mode fails every
  feature gate + every launch (sign-out/export stay); admin page gained the
  message field and mobile CSS (stacked rows, 44px targets, scrolling
  tables under 640px).

## Anonymous telemetry launch record (Oct 2026, ADR-042)

- Migration `0007_anonymous_installs` via the Management API (verified in
  the list). Worker with `POST /v1/telemetry/heartbeat` + `/v1/admin/installs/*`:
  staging proven end to end against the live DB (heartbeat creates the
  row → admin lists it → suspend → heartbeat returns suspended + verbatim
  message → unsuspend → clear), then production + smoke-green. One test row
  `install_verify001` remains in the shared table (left active, clearly
  labeled) — no delete endpoint exists by design.
- Desktop (shipped in code, live on next app rebuild/restart): stable
  `install.json`, once-daily background heartbeat (desktop) / gated
  synchronous heartbeat (CLI, never in tests), `auth_telemetry[_set]` IPC,
  Settings toggle with exact-payload copy.
- PRIVACY.md §3a documents the payload + opt-out (the §21 approval gate).

## 0. Prerequisites

- Supabase CLI (`supabase --version`)
- Wrangler (`npx wrangler --version`), run from `server/`
- Tokens in env (PowerShell shown; values from `opencode_input.txt`):

`powershell
$env:SUPABASE_ACCESS_TOKEN = "<sbp_...>"
$env:SUPABASE_DB_PASSWORD = "<db password>"
$env:CLOUDFLARE_API_TOKEN = "<cfut_...>"
`

Verify without printing secrets:

`powershell
if (-not $env:SUPABASE_ACCESS_TOKEN) { throw "missing SUPABASE_ACCESS_TOKEN" }
if (-not $env:CLOUDFLARE_API_TOKEN) { throw "missing CLOUDFLARE_API_TOKEN" }
`

## 1. Link + push the service-data schema

`powershell
Set-Location server
supabase link --project-ref fxjblbllhnhetqjepnli
supabase db push   # applies supabase/migrations/0001_service_schema.sql
`

Expected: only `keres_*` service tables; RLS enabled; device-cap trigger
present. Roll back with `supabase migration repair` / down-migration — never
hand-edit production tables.

## 2. Configure Worker secrets (never in wrangler.toml)

`powershell
Set-Location server
$env:SUPABASE_URL = "https://fxjblbllhnhetqjepnli.supabase.co"
npx wrangler secret put SUPABASE_URL
npx wrangler secret put SUPABASE_ANON_KEY
npx wrangler secret put SUPABASE_SERVICE_ROLE_KEY
npx wrangler secret put ENTITLEMENT_WEBHOOK_SECRET
`

## 3. Deploy (staging first)

``powershell
Set-Location server
npx wrangler deploy --env staging

# smoke:

Invoke-RestMethod https://<staging-host>/health
Invoke-RestMethod https://<staging-host>/version
npx wrangler deploy --env production
``

## 4. Smoke the contract (no secrets in output)

1. `POST /v1/auth/sign-in` with `{"deviceId":"smoke_1"}` → 201 + link.
2. `GET /v1/auth/poll?link_id=...` → `pending` (no approval in smoke).
3. `GET /health`, `GET /version` → 200.
4. Unknown route → 404 `NOT_FOUND`; unauthenticated
   `/v1/entitlements` → 401 `AUTH_REQUIRED`.
5. Desktop: set `KERES_BACKEND_URL=https://<staging-host>`, exercise
   `auth_sign_in` → `auth_poll` → `auth_entitlements` → `auth_sign_out`.

## Operator power tools (Oct 2026, Stage 31)

- Broadcasts: `POST /v1/admin/notifications` (title, body, priority,
  audience checkboxes, accountIds, link, ttlDays) → every app's bell;
  high priority also pops a must-close modal. Public feed
  `GET /v1/notifications?audience=` excludes account-targeted items;
  `GET /v1/notifications/mine` (bearer) serves them;
  `GET /v1/admin/notifications` lists everything for the console.
- Anomalies: computed from device rows (fleet ≥5, free-cap overage,
  24h burst ≥3, 2+ countries/week, revoke churn, 30d stale) — shown
  per account + as ⚠ counts in the list. The audit tail hides routine
  `device.auto_approved*` by default with a Show-all toggle.
- Timed Pro: migration `0008_timed_pro_grant.sql` adds
  `pro_expires_at_ms/granted_by/granted_at_ms` to `keres_entitlements`
  (APPLIED Oct-12 via the `database/query` endpoint — the `migrations`
  endpoint 400s with an empty body; record accordingly).
  `POST /v1/admin/accounts/:id/plan {plan, days 0–3650}` grants;
  expiry reads as Free; purchases clear the window.
- Deletes: `DELETE /v1/admin/accounts/:id` (devices/entitlements/subs/
  audit cascade) and `DELETE /v1/admin/installs/:id`, both behind
  confirms in the console.

## Schema repair log (Oct 2026 — read before adding columns)

- The `database/query` endpoint accepts SINGLE statements only (a
  multi-statement file 400s). Apply migrations statement-by-statement.
- 2026-10-12: `keres_devices` was missing `app_version` + `sign_in_count`
  (0006 never applied) — every device SELECT/INSERT 400d, so no device
  row ever persisted while audits (0001 columns) piled up on every call.
  Fixed live + added 0009 `keres_devices_account_device_unique`.
  Lesson: `register` now audits ONLY on confirmed creation and logs
  insert failures loudly instead of returning phantom rows.

## Stage 31 cloud control plane (Nov 2026)

Apply migration `0010_cloud_control_plane.sql` to staging first. Create the R2
buckets named in `wrangler.toml` (`keres-cloud-bundles-staging` and
`keres-cloud-bundles-production`). Set these Worker secrets per environment:

- `FLY_API_TOKEN` - a scoped Fly token for the managed app
- `FLY_APP_NAME` - e.g. `keres-cloud-runner`
- `KERES_CLOUD_IMAGE` - e.g. `registry.fly.io/keres-cloud-runner:v0.1.3`
- `KERES_CLOUD_CONTROL_URL` - e.g. `https://api.keresruntime.com`
- optional `KERES_CLOUD_VOLUME_GB` (default 3)
- optional `CLOUD_MONTHLY_MINUTES` (default 600)
- optional `CLOUD_MAX_JOB_MINUTES` (default 15)

The cron trigger (`* * * * *`) is declared in `wrangler.toml`. Smoke first
with one staging account: enable cloud, sync a bundle, schedule one task one
minute ahead, verify the machine wakes, completes, and stops. Never point the
desktop at staging with a production profile.

## Stage 31 staging deployment record (Nov 2026)

Live staging control plane:

- Supabase project `keclopuyzcfpndstejll`: migration 0010 applied via the
  Management API query endpoint (6 `keres_cloud_*` tables + atomic claim
  function verified).
- R2 buckets created: `keres-cloud-bundles-staging`,
  `keres-cloud-bundles-production`.
- Worker `keres-backend-staging` deployed at
  `https://staging-api.keresruntime.com`; health/version green, cloud status
  returns 401 without a session, cron trigger `* * * * *` active.
- Worker secrets set: Supabase URL/anon/service-role, `FLY_API_TOKEN`,
  `FLY_APP_NAME=keres-cloud-runner-staging`,
  `KERES_CLOUD_IMAGE=registry.fly.io/keres-cloud-runner-staging:v0.1.4`,
  `KERES_CLOUD_CONTROL_URL`, `KERES_CLOUD_VOLUME_GB=3`,
  `CLOUD_MONTHLY_MINUTES=600`, `CLOUD_MAX_JOB_MINUTES=15`.
- Fly app `keres-cloud-runner-staging` created under org `onilude-shina`.
  Runner image v0.1.4 built on Fly's remote builder and pushed; it includes
  Xvfb, Chromium, noVNC tools, and the Tauri runtime libraries (`ldd` check in
  the Dockerfile fails the build if a shared library is missing).
- Proven live: a throwaway Pro account enabled cloud, created a Fly machine +
  volume, a one-time schedule woke the machine ~60s early, the runner claimed
  the job, reported `TASK_NOT_FOUND` (no bundle was synced yet), and the
  machine stopped. Machine, volume, account, and auth user were deleted after
  the test; cloud tables are empty.

Known boundary: desktop bundle creation/escrow upload and interactive noVNC
are still Stage 31E work. The control plane, Fly provisioning, wake, runner
execution path, encrypted bundle storage, and usage ledger are live on staging.

## Production rollout (Nov 2026)

- Fly app `keres-cloud-runner-production` created; image
  `registry.fly.io/keres-cloud-runner-production:v0.1.6` built and pushed.
- Production Worker secrets set for cloud (`FLY_API_TOKEN`, `FLY_APP_NAME`,
  `KERES_CLOUD_IMAGE`, control URL, volume, caps, `CLOUD_ESCROW_KEY`).
- Worker `keres-backend-production` deployed with the cloud routes, R2 binding
  `keres-cloud-bundles-production`, and the one-minute cron trigger.
- Production `/health` and `/version` green; `/v1/cloud/status` returns 401
  without a session.
- Existing auth/billing/device routes were not modified by the cloud work.

## Managed integrations + cloud copies deploy record (Nov 2026)

- Worker secret `COMPOSIO_API_KEY` set on `keres-backend-staging` and
  `keres-backend-production` (value from gitignored opencode_input.txt, never
  logged).
- Migration `0017_integration_usage.sql` applied to Supabase project
  `keclopuyzcfpndstejll` via the Management API `database/query` endpoint,
  one statement at a time (comments stripped first; the endpoint 400s on
  multi-statement bodies).
- `npx wrangler deploy --env staging` -> staging-api.keresruntime.com, then
  `--env production` -> api.keresruntime.com. Smoke: `/health` and `/version`
  green; `GET /v1/integrations/status` returns 401 without a session (expected).
- Direct Composio probe with the platform key: `GET /toolkits?limit=1` 200.
- Rollback: delete the Worker secret (managed mode then 503s honestly) and
  drop `keres_integration_usage`; desktop BYO mode keeps working without the
  backend.

## Follow-up redeploy (Nov 2026)

- Worker proxy body fix deployed: staging version `3d505c58`, production
  `e634a52a`; `/health` green, `/v1/integrations/status` 401 unauthenticated.
- Desktop binary rebuilt with the new duplicate/catalog/managed-mode changes.
