# ADR-030: Composio Integration — External Services Without a Connector Ecosystem

**Status:** Accepted
**Date:** September 2026
**Stage:** 25
**Supersedes:** none
**Related:** ADR-022 (permissions/HITL), ADR-024 (task system), ADR-029
(scheduler), `stages/STAGES.md` Stage 25,
`docs/output/CONNECTOR_ARCHITECTURE.md`, `docs/output/OUTPUT_ARCHITECTURE.md`,
`docs/agent/TASK_ARCHITECTURE.md` §79–82, `api/INTEGRATIONS_API.md`

## Context

Stages 19–24 built the agent platform, durable tasks, and scheduling, but
every result stayed inside Keres: the `OutputPolicy` enum had exactly one
variant (`SaveResult`), and `TASK_ARCHITECTURE.md` §79–82 explicitly deferred
delivery to Stage 25. Meanwhile `CONNECTOR_ARCHITECTURE.md` (123 sections)
and `OUTPUT_ARCHITECTURE.md` (117 sections) describe the full horizon —
connector marketplace, profile connectors, PWA push, digesting, cloud worker
queues. Building all of that for a local-first desktop runtime would violate
stage discipline (AGENTS.md §31–32) and the productization rule ("Integrate
the layers we have; do not rebuild what already exists").

Stage 25 must therefore connect Keres tasks to external applications (Slack,
email, CRM, …) in both natural directions — agents acting mid-run and
results delivered on completion — without building a native connector
ecosystem, a second permission system, or a second runtime.

## Decisions

### D1 — Composio owns integrations; Keres owns orchestration

`src-tauri/src/integrations/composio/` (client, manager, model) fronts
Composio REST API v3.1 over the existing `ureq` dependency — no new crates.
Keres owns tasks, results, permissions, delivery records, retries, audit,
and UX. Composio owns tool catalogs, OAuth/token refresh, and provider
invocation. The `integrations::<provider>` module layout keeps a future
second provider additive. `POST /tools/execute/{tool_slug}` (body:
`user_id` + `arguments` + optional `connected_account_id`) and Connect Links
(`POST /connected_accounts/link`) are the only write paths. Catalog reads
use the dedicated `GET /toolkits` endpoint (paginated, cursor loop capped
at 5×1000) — an earlier revision distilled toolkits from one `/tools`
page and silently dropped everything past the page edge (live-found:
gmail missing from 16 distilled entries vs 1532 real ones).

### D2 — Keyring-only secrets; account tokens never enter Keres

The project API key lives ONLY in the OS keyring under `composio::api_key`
(same `CredentialStore` as proxy/provider credentials) and is resolved per
call — never cached, logged, returned over IPC, or handed to the model.
Connected-account OAuth tokens never pass through Keres at all: hosted
Connect Links create them server-side, and Keres holds only account nanoids.
Desktop hosts no OAuth callback server; the UI opens the link URL and polls
`list_accounts` until the ACTIVE account appears (also sidestepping
Composio's documented link-identity-substitution risk). Response parsing
suppresses anything shaped like credential material, and the existing
`SENSITIVE_KEYS` redaction already covers `api_key`/`token`/`secret`.

### D3 — Mid-run tools ride the existing permission funnel (no second policy)

`composio_list_tools` (Safe tier, Connector/Low) and `composio_execute`
(Standard tier so Helper agents can propose, Connector/High always) join the
agent catalog and are intercepted in `invoke_tool_inner` exactly like
workspace tools — ceiling gate, `classify`, `evaluate`, Allow/Ask/Deny with
audit, approval preview without secrets. `Balanced` asks on High-risk
connector actions; `Safe` asks on all of them; only `Autonomous` (explicit)
or a per-class override auto-runs external effects. A new
`ActionClass::Connector` + `ClassOverrides::connector` carries this; unknown
connector actions fail closed to ASK. Lite mode drops both tools (tiny
models must not drive external side effects). Parity and preset-matrix
tests pin the classification.

### D4 — Delivery is structurally decoupled from task status

`TaskDefinition.delivery: Option<TaskDelivery>` (≤4 channels; `{task}` /
`{status}` / `{summary}` placeholders) triggers a detached worker from
`finalize()` for `completed`/`failed` attempts only — cancelled/interrupted
attempts never emit external side effects. The worker appends
`DeliveryRecord`s (`tasks/<id>/deliveries/*.json`) and `DeliveryFinished`
events; it cannot rewrite task state by construction. Only
transport/provider failures retry (3 attempts, 10s backoff); missing config,
expired auth, invalid requests, and unknown tools record honest `skipped`.
Idempotency keys (`attempt:channel`) bind retries to one record. A task is
COMPLETED even when its notification FAILED (OUTPUT_ARCHITECTURE §53).

### D5 — Enterprise-guard the surface with the existing matrix

All eleven `integrations_*` commands guard through `enterprise.guarded`
with the pre-declared `ConnectorRead/Create/Update/Delete` permissions
(reads Member-compatible; mutations Manager+) and land in the audit log with
sanitized metadata. No new roles, no new resource kinds, no RBAC matrix
change (ADR-024 D7 pattern).

### D6 — Prove generic + two providers; defer the rest

The boundary is a generic toolkit/action passthrough; Slack + Gmail/Email
are the documented manual end-to-end proofs (CI uses a mock transport —
no live calls in tests). Explicitly deferred: Composio triggers
(webhook/event → task), the connector marketplace, profile connectors, PWA
push/digests, cloud worker queues, multi-user/shared connectors.

## Post-acceptance corrections (live verification)

Verifying the v3.1 wire shapes against the documented API reference (and
live against `backend.composio.dev`) exposed four Stage-25 bugs that would
break even a valid key — all fixed without architectural change:

1. `GET /connected_accounts` filters are plural arrays (`user_ids`,
   `toolkit_slugs`, `statuses`); the singular `user_id` is rejected. The
   client now sends `user_ids`.
2. `POST /connected_accounts/link` responds 201 with `{link_token,
redirect_url, expires_at, connected_account_id}` — no session id. The
   connected account id doubles as the poll key (INITIALIZING → ACTIVE).
3. Tool/account payloads nest identity: `toolkit: {slug}`, tool schema in
   `input_parameters`, tool display name in `name`, account auth config in
   `auth_config: {id}`. The parsers read the nested shapes (flat fallbacks
   retained for tolerance). Transitional account states
   (`INITIALIZING`/`INITIATED`) map to inactive, not error.
4. v3.1 error envelopes nest (`{error: {message, code, slug}}`); the
   transport mapper reads the nested message.

OAuth-first connect (no dashboard ids for users): `GET /auth_configs`
discovery + `default_auth_config_for` (ENABLED, Composio-managed OAuth
preferred) + `integrations_connect_service(toolkit)` give one-click
"Connect Slack" flows — with a duplicate-click guard that refuses a second
pending setup for the same toolkit (finish-or-remove guidance instead of
another row). The sign-in URL opens in the system browser through the
`tauri-plugin-opener` (`opener:allow-open-url`, least privilege) because
Tauri blocks new windows and bare links silently do nothing; when the
system open fails the card says exactly why, falls back to a new tab, and
auto-copies the link so a manual paste is one step. The project API key remains a one-time setup —
Composio requires it on every API call including link creation, so a
keyless integration is not possible without a Keres backend proxy (a
Stage 27 decision, not this one); the UI frames it honestly as step 1 of
an OAuth-first flow rather than the integration itself.

Auto-provisioning (no "do it in Composio first" dead-end): `connect_service`
resolves via `ensure_auth_config_for`, which reuses an existing usable
config or creates a Composio-managed OAuth one through
`POST /auth_configs` (`use_composio_managed_auth`, no user OAuth
credentials needed) and links against it. The explicit "Connect" click is
the consent for provisioning — benign, reversible, dashboard-visible.
When creation fails (non-OAuth-scheme services, scoped keys without config
permission), the error maps to dashboard guidance instead of a dead link.

Website-created accounts ("I connected Gmail on the Composio site but
Settings shows nothing/inactive"): connected accounts carry whatever user
id created them, so filtering the list by the local user hides the user's
own website connections. The manager therefore lists the whole project
unfiltered (single-user desktop: the project list IS the user's list), and
execution omits `user_id` whenever a `connected_account_id` is pinned so
Composio resolves identity from the account instead of mismatching on the
caller. Account usability has two independent axes — lifecycle `status`
plus the administrative `is_disabled` switch — and the UI speaks plain
language (Connected / Finishing… / Paused / Reconnect needed / Needs
attention) with automatic re-checks while a connection settles and a
one-click Reconnect for expired ones, instead of raw slugs and a manual
refresh loop.

Key-model clarification (real support episode): Composio has three key
kinds — project (`x-api-key`, full access to one project), organization
(`x-org-api-key`), and scoped project keys — plus a separate personal
"For you" area whose consumer key (`x-consumer-api-key`) is NOT valid for
the REST API. Keres requires the Platform project key (dashboard: Platform
→ project → Settings → API Keys); the UI names that exact path, and the
401 handler distinguishes invalid-key from refusal cases. A scoped key
without config permissions fails provisioning with guidance toward a
full-access project key.

Recorder "AI decides" steps reach connected services (D7): previously the
recorder's AI step sent a tool-less prompt, so asking it to touch Slack or
email always failed — the model could only answer from text. Desktop replay
(`human_recording_replay`, `human_recording_replay_draft`) now passes the
`ComposioManager` into `playback_recording_with_ai`; when a key is saved
the step offers the same two connector tools (`composio_list_tools`,
`composio_execute`) and runs a bounded tool loop (8 turns: discover → act →
confirm; raised from 4 after live measurement showed a login-class flow
needs ~6 dependent calls and 4 turns only succeeded when the model batched
nearly perfectly) before answering. Replay is user-started, so the step's
calls carry the same standing as its clicks and fills; every call lands in
run history (`ai_fixes`, kind `connector`, slug + outcome only — arguments
may carry message text) and validation/provider failures return as text
the model can react to, never a replay crash. Without a key the step is
exactly text-only as before (no phantom tools); adapters that reject
tool-bearing requests retry once without tools. MCP replay and live smoke
pass `None` — the MCP backend seam has no Composio handle, and smoke runs
keyless — so those paths keep the old behavior deliberately.

Live end-to-end proof (Sept 2026): `live_composio_gmail_read_executes`
runs GMAIL_FETCH_EMAILS through the exact manager path the recorder step
uses — against the user's real (reconnected, ACTIVE) Gmail account — and
passes without printing message content. This closed a real support case:
"AI decides: read my Gmail inbox" answered "unable to connect" because the
model was paraphrasing an auth failure from EXPIRED accounts, not because
the tools were missing. Two consequences: auth-shaped execute failures now
carry the reconnect fix inline (`with_reconnect_hint`), so the model says
"reconnect Gmail in Settings" instead of a vague "unable to connect".

Second support case, same symptom, different path: the step editor's "Run
& preview result" (`human_ai_run`) sent its own tool-less prompt — the
replay fix never touched it, so preview ALWAYS failed while replay would
have worked. Preview now calls the same shared
`run_recorder_ai_step` (same tools, same loop, same honesty rules) and
returns each connector call for display under the result, so preview and
replay agree by construction.

Third case: the model said "no send action exists" because the first
catalog page (20 tools) cut off before GMAIL_SEND_EMAIL. The recorder
list now defaults to the full 50-tool page, every line carries REQUIRED
input names (so the model passes real arguments instead of guessing),
and the prompt forbids concluding "missing" before re-listing at max —
the whole connected catalog is visible to the model by default.

Fourth: the model now knows WHICH apps are connected. Each AI step
injects the live usable-account list into the prompt ("Connected services
you can act on right now: gmail, slack…"), so any connected app's tools
work the same way — nothing Gmail-specific anywhere in the path — and
unconnected services get a "connect it in Settings first" answer instead
of an opaque failure.

Sixth (safety model): reads and ordinary writes run on authorship-plus-Run
as consent — no popups, ever. Delete-class actions (conservative slug
heuristic) run only when the step's own `meta.allowDestructive` toggle is
ticked in the editor; otherwise they refuse naming the checkbox, and the
model is told up front not to attempt them. Preview and replay share the
flag through one funnel. The documented limit: a write-class tool with
destructive _effects_ cannot be caught by slug shape.

Seventh (AI-decides toolset): the step's model now sees one unified tool
list and routes by description — connected-service actions (everywhere),
local saved-data counts (everywhere), a sandboxed AI file workspace
(list/read/write everywhere; delete obeys the step toggle), and live-page
tools (snapshot/click/fill/press_key/scroll/navigate, specs built from the
agent catalog so the model learns one tool language). Page tools run at
replay and in preview when the editor names the live recorder page
(validated against the session; otherwise preview stays page-blind and
says so — the response carries `pageAttached` plus the concrete reason:
no session sent, session unreachable, no open pages, or page closed).
When the editor sends nothing usable, preview falls back to any live page
of a Running runtime (same reuse policy as replay) instead of giving up.
The fallback prefers the visible tab (Ready/Active, same rule as replay's
page resolution) over session order — a hand-opened tab is rarely
`pages[0]`. The preview command is async (model round-trips no longer
freeze the window).

A failed browser action reports its REAL failure (pipeline status plus the
error code and message) instead of "empty": a failed snapshot once hid
behind "the page snapshot came back empty", which is now reserved for a
genuinely empty Completed snapshot. Tab questions are answerable too —
`list_tabs` (count + ids, rendered count-first) and `switch_tab` (validated
against the live set, moves the run's current page) round out the page
tools; `switch_tab` on a dead id answers with the live set so the model
retargets instead of dying on a stale id.

Provider resolution is self-healing, not first-configured-or-bust: the step
tries each connected provider in turn (explicit step pick first, then the
rest in catalog order), because a single flaky key, endpoint, or model name
must never stop a run the user already set up. Rounds exhausted WITH
answers is a prompt-level stall and stops there; transport/setup/call
failures move to the next provider. Total failure reports every attempt
(`The AI call failed on every connected provider (OpenAI: 401 …; …)`)
instead of the old generic "no provider is connected" — that message now
appears only when nothing is connected at all. Preview surfaces the same
note instead of "AI returned an empty result".

The step also teaches what the agent already knows: snapshots render refs
as `[el_..]`, but calls need the bare id (`{"target": {"ref": "el_.."}}`) —
in the system prompt AND the click/fill/press_key specs — plus the working
method (act on snapshot refs, fill every field then submit, re-snapshot to
confirm, then answer with ONLY the text). And the shared target parser
unwraps bracket-copied refs (`[el_..]` → ref) at the boundary, since that
shape is never meaningful CSS; real selectors pass through untouched.

Snapshots render through the agent's own renderer (interactive-first,
document order, 120 lines / 6000 chars) instead of a weaker recorder fork
that rendered in reverse with no control prioritization and buried primary
actions on big pages — the model then scrolled past the login and burned
its turns. And a failed preview now reports the calls it actually made
(`… Calls made: browser — navigate → done | browser — snapshot → URL: …`),
so the dialog shows the whole story instead of shrugging.

Reliability upgrades from the Nairaland-login live sessions (Sept 2026):
page-changing recorder actions (`navigate`, `click`, `press_key`) auto-settle
with a best-effort wait-for-load before the model observes again — mirroring
the agent's `settle_after_navigate` — so the next snapshot never catches the
old page mid-unload; and the prompt teaches batching (independent calls in
one turn) plus clicking visible controls over scrolling. A dedicated live
smoke (`live_recorder_nairaland_login_view`) drives the recorder's exact
calls against the real site and asserts the login control and form stay
visible to the model.

Session resilience (Sept 2026): the browser drops flattened CDP sessions on
restart, crash, or manual tab churn while Keres keeps working — every later
op then failed with ENGINE_CDP_CONNECT_FAILED ("Session with given id not
found"). `command_on` (the funnel behind snapshot/click/fill/scroll/… plus
`navigate`, which now routes through it) detects exactly that error class,
drops the cached attach, re-attaches once, and retries once — drift heals
inside the call. Real failures never trigger a pointless re-attach
(unit-tested wording). On top, the AI step re-checks its tracked page every
turn: a manually closed tab auto-moves to the tab the user is looking at
(Active first, then Ready) with a note telling the model to re-observe —
no dead-id failures, no user friction.

"Add N steps instead" (Sept 2026): a successful AI preview can materialize
its demonstrated browser actions as plain replay steps — navigate, click,
fill, press, scroll (offsets preserved), switch_tab (URL hint, since page
ids are ephemeral), plus one page-scope extract when the run answers
exactly one value. Element actions resolve their ephemeral ref to the
stable locator AT CALL TIME (later the ref is dead); replay prefers the
locator, falls back to CSS. Conversion is lossless-only: jumps, service /
file / data calls, failed or unresolved actions, and multi-value answers
keep the run AI-driven instead of replaying half a flow — the button simply
doesn't appear. Judgment (conditions, services) stays in the AI step; the
deterministic actions become inspectable, editable steps that replay with
no model, no tokens, no flakiness. Two exactness fixes: consecutive
verbatim repeats (the model re-issuing navigate/click across turns)
collapse to one step in the converter, and editor insertion is a single
bulk `addSteps` with restamped seqs — per-step `Date.now()` loop inserts
shared one seq, corrupting list keys, removal, and counts.

Session truthfulness, round 2 (Sept 2026): three gaps the field exposed.
(1) The AI could park on `chrome://newtab` — CDP cannot drive browser UI
pages, so every op failed with a confusing session error (the agent already
guarded this; the recorder didn't). Page selection (preview fallback, drift
guard) now skips privileged URLs (`chrome://`, `edge://`, non-blank
`about:`, …; single shared `is_privileged_page_url`), and the drift guard
also moves OFF a live-but-undrivable tab. (2) Attach failures now say "tab
closed" (verified against the live browser target list) instead of raw CDP
text, and a retried re-attach that still fails says so in the message.
(3) `wait_for_load` exits at once on a dead tab instead of hammering attach
for 30s. The materialization gate is now a pure, unit-tested function
(jumps / non-browser calls / gaps / failed actions / multi-value answers
each block loudly in tests).

Self-provisioning preview (Sept 2026): a freshly launched profile browser
has NO session until something creates one, so previews intermittently ran
page-blind ("no usable live page") with the browser visibly open. When
editor ids and the cross-runtime fallback both miss, preview now creates
one user-owned session on the profile's active runtime and binds its
visible drivable page — never opening tabs, never tearing down. Later
previews reuse that session through the normal fallback. Conversion
additionally requires at least one demonstrated action step (an extract
with unknown provenance is not a replay step).

Inbuilt explicit wait (Sept 2026): replay auto-waits for element targets
(30s) and settles AI actions, but nothing settled the page after plain
navigation steps — targetless followers (page extracts, reads, conditions,
screenshots) and SPA mounts raced the load and broke runs. `execute_step`
(the funnel behind every replay path: main loop, If sub-steps, AI repairs)
now settles navigation-class steps (navigate/reload/back/forward) with a
bounded best-effort wait-for-load (10s, ignored on failure/timeout), so the
next step never races. No new step kinds, no UI, no config — the explicit
`Wait` step and per-step `settle_before_ms` remain for the cases only a
human can judge. A `{"goto_step": N}` answer jumps instead of filling values
(strict single-key shape; unknown numbers fall through as visible text).
All saved values travel in-context so users never hand-place `{{tokens}}`.
The New-agent creation surface left the Workflows page (engine untouched);
scheduling with zero agents auto-provisions a quiet replay runner.

Fifth: typed service names work. The connect command used an id validator
that rejected any whitespace, so "Google Drive" died with "the service
reference is invalid" before any lookup. The manager now resolves input
to a canonical slug against the live catalog (names, slugs, spaced
variants), leniently falling through to provisioning for unknown names,
and the UI replaced the guess-the-slug text field with a searchable
picker over the real catalog — only real services can be submitted.

Sixth: key-based services connect in-app (Sept 2026). Managed OAuth covers
only part of the catalog — API-key/bearer/Basic services (Apify and
friends) died at provisioning with "service X does not exist" because the
connect path spoke only managed OAuth. The boundary now reads each
toolkit's own sign-in options (`GET /toolkits/{slug}` →
`composio_managed_auth_schemes` + `auth_config_details`) and the UI asks
before choosing a flow: managed services keep the one-click link;
credential services render an inline form from the provider's own field
names (secrets masked, hint links to where the key lives). Connect reuses
or creates a custom auth config (`use_custom_auth`, empty credentials)
and creates the connected account in one call; provision failure consults
the toolkit detail before giving up (key guidance for credential schemes,
honest not-found for true unknowns). Provider credentials are memory-only
— validated by length, never logged, echoed, or stored; a provider refusal
is fixed guidance text, never Composio's detail (which can echo the
value). This extends D1/D2, not a new decision: same passthrough
boundary, same secret rules, one more auth path.

Seventh: live smoke proved the shapes and added the third path (Sept
2026). The user's Apify token drove the real chain and exposed two facts
no documentation stated: (1) the `auth_config` object speaks the SDK's
camelCase (`authScheme`) — snake_case `auth_scheme` 400s, so the first
custom-config attempt failed and only the probe matrix found the working
shape; account creation nests `user_id` inside `connection`, not at top
level. (2) Custom toolkits like `apify_mcp` authenticate with `DCR_OAUTH`
— neither managed nor key-based. The fallback now provisions an empty-
credentials custom config for OAuth methods with no creation requirements
and links immediately (one click, verified live: custom DCR config →
hosted link → delete, net zero); methods demanding app credentials keep
dashboard guidance. Apify itself verified end-to-end (discover → connect
with a real key → ACTIVE account → delete, net zero). Field names are
never assumed: the live detail named the Apify field `generic_api_key`,
not the guessed `api_key` — the dynamic form was the right call.

## Live verification (KERES_TEST_COMPOSIO_LIVE)

`integrations/composio/live.rs` smokes the real boundary with the
keyring-saved key (env-gated, following the agent/task live-suite
convention). Verified live: key acceptance, unfiltered account listing
with both lifecycle and disabled axes, 1532-toolkit catalog, gmail tool
search with real schemas, auth-config discovery resolving the managed
OAuth config, and a full connect round-trip (provision → hosted link →
revoke + delete, net zero). Tool execution is deliberately never smoked —
it would act in the user's real external services. Live run also
explained a real support case: website-connected Gmail accounts showing
EXPIRED (refresh tokens expire) with stale INITIALIZING rows from repeated
connect clicks — hence the plain-language states, auto-refresh, and
one-click Reconnect.

## Consequences

- Agents can act in external services under the same policy that governs
  the browser; task results can reach Slack/email without Keres rebuilding
  either integration.
- `cargo test` stays hermetic (mock client, in-memory keyring); live proofs
  are manual and documented, not gated.
- The permission, task, and scheduler subsystems are untouched in behavior:
  existing suites pass unchanged (delivery defaults to `None`; connector
  tools are inert without an attached manager + key).
- New dependency surface is zero crates; new failure modes are normalized
  `CONNECTOR_*` codes with disjoint retry/skip classes, pinned by tests.
- Disk note (Sept 2026): the dev drive filled during this stage
  (`cargo clean -p keres` recovered 3.5GiB); linking the test binary needs
  ~1GiB free — a standing environment constraint, not a code issue.
