# Keres Browser — Security

**Version:** 2.0  
**Status:** Implemented (Stage 16 review, August 2026)  
**Date:** August 2026

---

## 1. Security Principles

Keres follows these principles:

1. Secure by default.
2. Least privilege.
3. Strong profile isolation.
4. Sensitive data stays local by default.
5. AI agents receive only authorized access.
6. Security controls must not be bypassed for convenience.

---

## 2. Profile Isolation

Each profile must have independent:

- Browser storage
- Cookies
- Sessions
- Local storage
- Extensions
- Configuration

Profiles must not share private browser state unless explicitly requested.

---

## 3. Sensitive Data

Treat the following as sensitive:

- Passwords
- Cookies
- Authentication tokens
- API keys
- Proxy credentials
- Browser storage
- Session data

Sensitive data must not be written to logs, telemetry, crash reports, or error messages.

---

## 4. Storage

Keres stores core data locally.

Requirements:

- Restrict profile-directory access.
- Protect sensitive credentials where practical.
- Validate filesystem paths.
- Never overwrite unrelated user files.
- Do not upload profile data without explicit user authorization.

---

## 5. IPC Security

All Tauri commands must:

- Validate inputs.
- Validate identifiers and paths.
- Return structured errors.
- Enforce permissions where required.

Avoid unrestricted interfaces such as arbitrary shell-command execution.

---

## 6. Browser Process Security

The runtime must:

- Track spawned browser processes.
- Validate process ownership before controlling them.
- Prevent unintended cross-profile attachment.
- Clean up processes correctly.
- Handle crashes safely.

---

## 7. MCP Security

MCP access must be permission-controlled.

Agents should be restricted by:

- Allowed profiles
- Allowed operations
- Session access

MCP tools must not expose passwords, cookies, tokens, or other sensitive data unless explicitly authorized.

---

## 8. Network Security

Network configuration must be isolated per profile.

Keres must avoid unintentionally exposing:

- Local services
- Proxy credentials
- Internal runtime endpoints

Local automation endpoints should not be exposed externally unless explicitly configured.

### 8.1 Proxy credentials (Stage 8)

Proxy credentials are stored in the **OS keyring** (`service = "com.keres.browser"`),
never in profile JSON or runtime configuration. A profile holds only a
`credential_id`. The secret:

- is resolved transiently at launch and embedded in engine launch material;
- never crosses IPC responses or status snapshots;
- is deleted with `credential_clear` or `profile_delete`;
- is per-profile — credentials never leak between profiles.

### 8.2 Fail-safe launch

A profile that requires a proxy **never launches direct**: launch resolves the
proxy and fails with a structured error (`NETWORK_PROXY_UNAVAILABLE`,
`NETWORK_PROXY_UNSUPPORTED`, ...) rather than silently switching networks.
Engines that cannot honor authenticated proxies (Gecko/Camoufox) refuse to
launch such profiles.

### 8.3 Network test

`network_test` probes a fixed URL through the resolved proxy; results are
plain-language and never include the proxy URL, userinfo, or credentials.

---

## 9. Logging

Never log:

- Passwords
- Cookies
- Tokens
- API keys
- Proxy credentials
- Sensitive browser contents

Logs should use profile IDs and session IDs rather than sensitive profile data.

---

## 10. Dependencies

Dependencies must be reviewed for:

- Security
- Maintenance status
- License compatibility
- Unnecessary permissions
- Supply-chain risk

Keep dependencies to the minimum required.

### 10.1 Local audit gates (Stage 16)

Keres has no CI; auditing is a documented local practice:

- **Frontend:** `npm run audit` (`--audit-level=high`). Run after dependency
  changes and before releases; findings are dispositioned in the stage
  journal.
- **Rust:** `cargo-audit` against the committed `Cargo.lock`. External tool —
  never a Cargo dependency. Cadence: per dependency change and monthly.
- **Dependency review checklist** (AGENTS §26): is an existing dependency
  already solving it? maintenance status? license compatible? binary size?
  security implications? runtime overhead? A "no" anywhere needs a written
  justification in the PR/ADR.
- `Cargo.lock` is committed and pinned. MPL-2.0 obligations for the Camoufox
  variant remain tracked by `decisions/ADR-006-engine-fork-strategy.md` §2.

## 10a. Engine artifact integrity (Stage 16)

Every managed engine install records into `<runtime_dir>/<engine>/manifest.json`:

```json
{
  "integrity": {
    "artifactSha256": "…",
    "sourceHost": "objects.githubusercontent.com",
    "verifiedAgainst": "release-digest | self-recorded"
  }
}
```

- **`release-digest` (Camoufox):** the GitHub release feed publishes a
  `sha256:` digest; the download is verified against it and a missing or
  malformed digest **refuses the install before download**
  (`ENGINE_RUNTIME_VERIFY_FAILED`) — fail-closed by policy (ADR-016 D1).
- **`self-recorded` (Chromium CfT, Firefox MSI):** upstream publishes no
  digest, so Keres records what it downloaded. This is tamper *evidence*,
  not verification — stated as such everywhere it appears (ADR-016 D2).

Launch paths never read the ledger; installs are its only writers.
Pre-Stage-16 manifests load unchanged (additive field).

## 10b. Built-in AI sidecar (ADR-023)

The optional local-model runtime (`keres_local`) follows the same discipline
plus the workspace-tool boundaries:

- **Acquisition**: binary + model GGUFs come from the Keres release mirror,
  described by a pinned-digest manifest (sha256 + size). Downloads verify
  streaming sha256 FAIL-CLOSED before activation; a mismatch deletes the
  staged artifact and refuses. Size guards reject hostile manifest values
  before any byte flows.
- **Loopback only**: the llama-server sidecar binds `127.0.0.1` on a dynamic
  free port; no external interface, no remote access.
- **Process hygiene**: tracked child, killed in shutdown order beside
  MCP/gateway; readiness is bounded (`/health`); crashes mark unhealthy and
  the next demand heals with a fresh process. No telemetry, no phone-home
  beyond the user-initiated download.
- **Workspace sandbox**: file/table tools see ONLY
  `<data>/agents/<id>/workspace/` — absolute paths, `..` and symlink escapes
  refuse structurally; reads/writes are size-capped.
- **OS-level surface**: `os_click/os_type/os_key` and clipboard read leave
  the browser sandbox. The permission engine never auto-allows OS input
  (ASK under every preset; only an explicit per-class override loosens it),
  clipboard reads default to ASK under `safe`/`balanced`, and every decision
  is audited. Agent tool results are returned to the model — never logged,
  traced, or audited beyond the permission metadata funnel (AGENTS.md §22).

---

## 11. Updates

Browser engines and security-sensitive dependencies must be kept reasonably current.

Updates must be tested before release.

Engine updates must not silently weaken existing security controls.

### 11a. Application update security (Stage 17, ADR-017)

- **Feed: built-in default, user-overridable, one switch off.** With
  automatic updates on (the default) Keres checks the built-in GitHub
  Releases feed at startup and on explicit checks; a custom HTTPS feed URL
  (Advanced) replaces it; the Off toggle stops all update traffic. Checks
  transmit only the version number and platform. Loopback HTTP feeds are
  accepted for tests/dev only.
- **Minisign-verified artifacts.** Every download is verified against the
  committed public key (`src-tauri/updater.pubkey`, generated by
  `tauri signer`) **before** it is staged or executed; a failed signature
  discards the artifact (`UPDATE_SIGNATURE_INVALID`). Same verifier family as
  the official Tauri updater (`minisign-verify`); keys and signatures are
  interoperable.
- **Hard size caps.** Feeds ≤1 MiB, artifacts ≤512 MiB; oversized responses
  are refused (`UPDATE_ARTIFACT_TOO_LARGE`), never parsed.
- **Key custody.** The private key lives outside the repo and in GitHub
  Actions secrets (`KERES_UPDATER_PRIVATE_KEY[_PASSWORD]`). Loss of key =
  updates stop; rotation invalidates installed trust anchors (RELEASE.md §2).
- **No Authenticode signing yet** (ADR-017 D2); update integrity does not
  depend on it. SmartScreen reality documented in RELEASE.md §5.
- Engine updates: `engine_update_check` is read-only; `engine_rollback`
  quarantines the newest version dir (non-destructive). Both follow the
  Stage 16 integrity ledger as the acquisition trust anchor.

---

## 12. Security Changes

Any change affecting:

- Profile isolation
- Credentials
- IPC
- MCP permissions
- Network security
- Process isolation
- Data storage

must include appropriate security review and tests.

---

## 13. Security Goal

> **Keres should provide powerful browser and AI automation without sacrificing profile isolation, local data ownership, or least-privilege security.**

---

## 14. Implemented Security Model (Stage 16 map)

What follows is the *as-built* statement of this document, with the code and
tests that prove each row. Statuses are honest: "evidence" rows record what
happened rather than asserting a guarantee that does not exist.

### 14.1 Trust boundaries & enforcement

| Boundary | Enforcement | Proof |
| -------- | ----------- | ----- |
| Webview → Rust | Minimal capabilities (`core:default`, `log:default`); typed IPC; no shell/fs plugins | `security_baseline.rs::ipc_capabilities_stay_minimal`; Stage 1 capability decision |
| Webview content | Strict CSP, Tauri nonce injection, `object-src 'none'` | `security_baseline.rs` CSP tests |
| MCP client → Keres | Bearer token (keyring), constant-time compare, auth gates every method incl. initialize | `mcp/auth.rs` (+ tests), `http.rs` 401 suite |
| Gateway client → Keres | Same token machinery, independent credential; header or first-frame auth; 30 s unauth idle | `gateway/auth.rs`, `ws.rs` real-socket suites |
| Authenticated client → operations | User-chosen preset enforced at tools/list AND tools/call; gateway tier mirror | `mcp/preset.rs`, `server.rs` tier gate, `gateway/core.rs::ensure_tier` |
| Client → sessions | Owner defaults: User/System full; Agent/Task/ApiClient observation-only; desktop-user sessions never adopted via API | `session/model.rs`, `browser_open` privilege guard tests |
| Browser → OS/filesystem | Profile-ID charset guard (`[a-z0-9_]`, ≤64) before every path join; http(s)-only + ≤2048-char startup URLs; archive extraction traversal-proof | `profile/repository.rs` hostile-input sweep, `profile/validation.rs`, `archive.rs` traversal test |
| Process control | PID records + image-name match before any kill; untracked processes never touched | Stage 15 orphan-sweep negative tests |

### 14.2 Secrets ledger

| Secret | Storage | Crosses IPC? | Logged? |
| ------ | ------- | ------------ | ------- |
| Proxy credentials | OS keyring (`com.keres.browser`), per-profile id | Never (only `credential_id`) | Never (redaction list + design) |
| MCP token | Keyring `mcp::local` | Only via explicit user-triggered reveal | Never |
| Gateway token | Keyring `gateway::local` | Same | Never |
| Environment seed | `profiles/<id>/environment.json` on disk | No — descriptors exclude it | Not secret-class by design (documented) |
| Camoufox identity payload | Child-scoped env at launch | No | Never logged; `camou_config` redacted defensively |

### 14.3 Observability of enforcement (ADR-016 D4)

Three cumulative counters in the metrics registry —
`mcp_auth_failures`, `gateway_auth_failures`, `permission_denials` — wired at
the five enforcement points above, surfaced via `metrics_snapshot.security`
and the Diagnostics Security readout. Counts only; identifiers, addresses,
and presented token material never reach a counter.

### 14.4 Residual risks (stated honestly)

- Same-user keyring access remains possible for any process running as the
  user (documented since ADR-011 §5); loopback binding keeps other machines
  out, not other same-user processes.
- Chromium/Firefox artifact digests are self-recorded evidence only — upstream
  publishes nothing to verify against.
- A compromised upstream release account (GitHub/CfT/Mozilla feed) sits
  outside Keres's trust boundary; see THREAT_MODEL §9.
- Keres cannot protect data from an attacker with unrestricted admin/root
  access to the machine (THREAT_MODEL §8).

---

## 15. Enterprise authorization & audit (Stage 18)

The enterprise layer (`src-tauri/src/enterprise/`, ADR-018) adds a
fail-closed local authorization model and an append-only audit log:

| Control | As-built | Proof |
| ------- | -------- | ----- |
| Central authorization | `enterprise/authz.rs` role×permission matrix; any unresolved context ⇒ Deny; policy restrictions applied after Allow | `authz.rs` matrix + fail-closed suites |
| Resource ownership | Centralized registry (`enterprise/resources.json`); resources without entries are inaccessible even to the Owner | `registering_a_resource…` / `local_user_is_owner…` tests |
| Launch policy | Engine allow-list + concurrent-runtime cap enforced at the `LaunchPolicy` seam inside `ProfileManager::launch` (all launch paths incl. MCP) | `launch_gate_blocks_disallowed_engines_and_caps_concurrency` |
| Managed settings | Config-mutating commands diff serialized configs; pinned paths refused (`SETTINGS_PINNED`) | `settings_pins_refuse_changed_paths_only`, pin checks in config/MCP/Gateway commands |
| Audit log | Append-only JSONL under `<data>/enterprise/audit/`; records actual outcome of protected ops incl. denied attempts | `guarded_records_denied_failed_and_allowed_outcomes`, audit store suite |

Audit secrets posture: metadata passes the shared cross-language
`SENSITIVE_KEYS` filter before writing; token reveal/rotate events record
that they happened, never token values; rotation (daily UTC + size caps +
30-file retention) bounds growth. Residual: with a single always-Owner
actor, denials are reachable only through injected actors today — the
evaluator is exercised by tests now and by real identities from Stage 32.

---

## 16. Agent platform & AI provider keys (Stage 19)

Agents (ADR-019) reuse the existing security envelope; nothing new is
trusted:

| Control | As-built |
| ------- | -------- |
| BYOK storage | Provider API keys live only in the OS keyring (`com.keres.browser`, id `ai::<provider>`); never in agent definitions, config files, logs, events, or execution records |
| Key handling | Keys travel over IPC once at save time; adapters receive resolved connections per call so rotation applies mid-run; diagnostics strip URLs' query strings (Gemini `key=`) |
| Authority | Agent sessions are `SessionOwner::Agent` with the SAME three presets users chose for MCP; mapping pinned to `mcp::preset` by test; tools above the preset are not offered to the model and denied underneath |
| No-bypass | Every browser action goes through `AutomationManager::execute`; tool tiers pinned against `operation_tier` so no agent naming can escape what MCP allows |
| Execution bounds | Runtime-enforced step/tool-call/wall-clock limits; cooperative cancellation; one execution per agent; structured results persisted without page content |
| Execution state machine (Stage 20) | Explicit phase machine with validated transitions (exhaustive table test); deadline exhaustion is a distinct `timed_out` outcome; child timeouts derive from the remaining wall clock so a model/tool call can delay but never extend the boundary |
| Recovery bounds (Stage 20) | One shared retry budget (ceiling 10) for provider transport faults + session interruptions with capped backoff; browser actions are never auto-retried; reconnect attempts re-resolve pages inside the same session, never adopting foreign ones |
| Concurrency cap (Stage 20) | At most 3 executions process-wide (`EXECUTION_LIMIT_REACHED` otherwise), internal constant, not user configuration |
| Trace sanitization (Stage 20) | JSONL traces are written during runs and are structurally incapable of holding prompts/page content — the `TraceEvent` type has only ids/kinds/statuses/durations/error codes, pinned by test |
| Enterprise | Agent create/update/delete/run pass enterprise authorization + audit via `guarded`; agents register ownership entries (`ResourceKind::Agent`) |

Residuals, stated plainly: prompt-injection defense is structural
(untrusted-content framing), not semantic — later stages own hardening;
approvals/HITL do not exist yet (Stage 22), so presets bound authority up
front; provider prompts necessarily include observation summaries of pages
the agent was pointed at.

---

## 17. Agent memory (Stage 21)

Memory (`agent/memory/`, ADR-021) adds a persistence surface for agents and
therefore gets its own explicit controls:

| Control | As-built |
| ------- | -------- |
| Not a credential store | Every save (model proposal or user note) passes a pinned secret-shape deny list (PEM blocks, `sk-`/`ghp_`/`xoxb-`/AWS token shapes, `Bearer`, `password=`/`api_key=` assignments); hits are refused with `AGENT_MEMORY_SECRET_REJECTED` before storage |
| Explicit, not ambient | Nothing is persisted automatically; only the model's `memory_save` proposals through the admission gate and explicit user notes reach disk; browser observations stay in working memory and die with the execution |
| Bounded | ≤ 2000 chars/item, 200 items/agent, 10 saves/execution, retrieval top-8 under a 1024-token slice — no unbounded growth path |
| Ownership | Storage paths derive from the agent id; items pin `agent_id`; there is no API that reads another agent's store. Model-initiated deletion does not exist (Stage 22 approvals) — users delete via guarded IPC |
| Metadata hygiene | Memory item content never enters events (`MEMORY_SAVED` carries ids/flags only), traces (no free-text field), or metrics (counts only). Injection blocks are marked `<retrieved_memory>` with the "context, not authority" line so stored text cannot silently masquerade as instructions |
| Poisoning posture | External page content can become memory ONLY through the model's own save proposal, recorded as `source=agent, confidence=inferred` — never as trusted user knowledge; the system prompt states current observation outranks retrieved memory |
| Encryption at rest | Honest note: items.json is plaintext JSON like every other local Keres store (profiles, config); the platform threat model assumes local-user access. Platform-appropriate secure storage for sensitive material remains the OS keyring |

Residual: the secret deny list is shape-based defense in depth, not a
guarantee — arbitrary prose containing a pasted credential may evade it.
The authoritative rule stands: secrets belong in the keyring; memory is
context, not a vault.

## 18. Agent permissions & human-in-the-loop (Stage 22)

The permission engine (`agent/policy.rs` + `agent/approvals.rs`, ADR-022) is
the security gate between autonomous decisions and browser actions:

| Control | As-built |
| ------- | -------- |
| Centralized enforcement | Every browser tool call resolves ALLOW/DENY/ASK inside the single tool funnel (`RunContext::invoke_tool`) before any automation execution — there is no per-tool branch and no path around the engine; the loop core cannot authorize anything |
| Two-layer authority | The MCP access preset remains the capability ceiling (shared matrix, pinned test vs MCP/Gateway); the agent approval policy only ever narrows what runs underneath it |
| Fail-closed defaults | Unclassified actions resolve to ASK; unknown approval ids refuse replay (`APPROVAL_NOT_FOUND`); a non-empty domain allow list denies every unmatched host |
| Approval integrity | Each request is bound by SHA-256 over the canonical operation, is single-use (first decision wins atomically), expires on a fixed 5-minute TTL, and is re-validated (binding + fresh policy evaluation) before execution — approvals cannot be replayed, widened, or outlive policy changes to DENY |
| Bounded interaction | Max 12 approval requests per execution prevents approve/deny spirals; waits never outlive the execution deadline |
| Stop authority | Pause/resume/stop/emergency-stop are runtime flags honored at safe points independent of model cooperation; stop force-resolves pending approvals and cancels the in-flight automation action id |
| Payload hygiene | Approval previews are the ONLY surface carrying action payload text — size-capped (300 chars) and secret-screened before leaving the process; previews never enter events, traces, metrics, or audit records |
| Auditable | Permission allowed/denied, full approval lifecycle, pause/resume/emergency stop append to the enterprise audit store via one sink seam; `AgentCounters` expose volumes without identifiers |

Residual: classification is tool-level (+ navigation domains). Semantic
actions (a "send message" that is really a fill+click) are not separately
detectable yet, so policies reason about capabilities, not intents — this is
documented honestly in stage22.md rather than claimed otherwise.

---

## Stage 31 Addendum - Cloud Security Controls (ADR-060/061)

- Machine tokens: 2-hour TTL, machine-scoped, hashed at rest.
- Job tokens: single-use, issued at claim, checked on heartbeat/result.
- Remote-login tokens: 5-minute TTL, single-use, account + machine bound.
- Fly API token: Worker secret only; never in desktop, runner, logs, or git.
- Provider debugging ports and VNC ports are never publicly exposed; remote
  login uses an outbound bridge.
- Bundle integrity is checked before KDF work; tampering and wrong keys share
  `CLOUD_DECRYPT_FAILED`.
- No plaintext profile fallback. Missing key -> `CLOUD_NEEDS_UNLOCK`.
- Per-task timeout, boot deadline, monthly minute cap, and a global kill switch
  bound runaway cost.
- Logs record identifiers and outcomes only, never tokens, cookies, passwords,
  or key material.

---

## Media primitives security (ADR-099)

Script recipes gained `tts_generate` and `render_timeline` (primitives v12) without exposing shell or process access to Rhai.

- **Sandbox:** every media path goes through `agent::workspace::resolve_sandboxed`; absolute paths, `..`, and symlink escapes are refused. Inputs must be files; outputs require `.mp3`/`.ass`/`.mp4` and cannot overwrite inputs.
- **Private process execution:** FFmpeg is invoked with `std::process::Command` using an absolute binary path and native argument arrays — no `cmd.exe`/`sh`. Explicit `-map` selects clip video + voiceover audio; silent scenes use `anullsrc`.
- **Filter injection prevented:** no user path or user filter string enters `-vf`/`-filter_complex`. ASS captions are staged as `sub_N.ass` in a per-run temp directory; transitions come from an allowlist; offsets/durations are validated numbers. Unknown scene fields fail.
- **Verified lazy FFmpeg:** never bundled. Managed binary first, probed system binary (absolute `PATH` entries only) second, then a pinned HTTPS gzip download with embedded SHA-256. Hash mismatch fails closed; decompression is size-capped; installation is locked; the installed binary must probe `ass`/`xfade`/`acrossfade`/`sidechaincompress`/`libx264`/`aac`. Source/version/license/hash are recorded in a local `NOTICE.txt`.
- **Bounded execution:** per-process wall-clock timeouts kill hanging FFmpeg children; stderr capture is bounded; two concurrent renders max; scene count, per-scene/total duration, TTS text length, audio bytes, and download sizes are capped; temp dirs and partial `.part.mp4` outputs are removed on failure.
- **Dry-run:** proof runs call no TTS network, download no FFmpeg, spawn no process, and write no files.
- **Logging:** metadata only (character counts, voice, duration, scene counts, sizes) — never utterance text, captions, or file contents.

Residual: the default TTS provider is an online Microsoft Edge Read Aloud client; see `docs/PRIVACY.md` for the disclosed egress.

---

## MCP workflow authoring security (ADR-100)

- **Separate grant:** `mcp.workflowAuthoring` (Settings → AI access, default off) exposes workflow/task/watch/file authoring tools; `workflow_capabilities` remains discoverable. Browser access presets still cap step capabilities; `WorkflowAuthority` records the connection/client, allowed profiles, external-effect/script/upload/evaluate/AI flags and bounds, is enforced during authoring and checked by playback before each step.
- **Server-owned proof:** step proof metadata is stripped from client input, computed before a draft mutation, bound to step content (edits invalidate it), and carries `captured_live` / `live_verified` / `dry_run_verified` / `declared` / `unverified`. Failed proof never mutates a draft; clients cannot forge proof.
- **Session ownership:** capture/live proof uses MCP-owned `ApiClient` sessions only; another connection or a desktop-user session is refused. Drafts are owner-scoped; optimistic revisions prevent silent clobbering.
- **Capture:** browser operations and tab events are recorded into drafts; agent-driven capture suppresses DOM event capture so operations are not duplicated. Pill/Task Studio stay UI-bound.
- **Workspace files:** `workspace_file_*` uses the same `ai_files` sandbox resolver with read/write caps; delete is Fully automate-only.
- **Idempotency/audit:** mutating tools accept `idempotencyKey` (10-minute per-connection cache). Existing enterprise task guards and audit events apply to task mutations. No step values, secrets, cookies or page content enter logs or events.

---

## Workspace-only agent files, local watches, and PWA alerts (ADR-101)

- **Single sandbox:** every agent/workflow/MCP/Files path uses `agent::workspace` resolvers. Absolute paths, traversal, ADS, reserved device names, control characters, symlinks, junctions, and reparse points are refused. Legacy absolute paths are accepted only when already inside the active workspace.
- **Explicit import boundary:** OS paths enter only through Files UI/picker review (`human_files_import_plan`/`apply`), which rejects links/junctions and enforces file, depth, per-file, and total-size caps. MCP/workflow/script tools never accept host paths.
- **Clipboard:** MCP does not expose clipboard tools; MCP-derived workflows never receive clipboard authority. Playback conditions, tab URLs, app arguments, recursive branch steps, and direct clipboard steps all enforce the same ceiling. `browser_upload` accepts existing workspace-relative files only.
- **Downloads:** browser downloads are routed to `<workspace>/Downloads`; `browser_downloads` and `browser_wait_for_download` hide partial files and expose only workspace-relative metadata/text paths. Document/image reads stay inside the sandbox.
- **Concurrency:** session events are published outside locks; subscribers are snapshotted as `Arc` callbacks. Watch start detects an active non-user MCP session for the bound profile and returns `WATCH_SESSION_CONFLICT`; a SameTab watch restores its watched page after a run.
---

## Auth email and MCP desktop parity (ADR-102)

- **Auth vs lead email:** auth mail never uses the destination-restricted `LEAD_EMAIL` Cloudflare binding. It uses `AUTH_EMAIL` only when the account plan permits arbitrary recipients, with optional Brevo API fallback; provider errors are structured (`AUTH_EMAIL_FAILED`) and logged without recipient addresses or credentials. The desktop maps backend error codes for all HTTP statuses to actionable messages.
- **MCP tool visibility:** tier-allowed authoring tools remain listed so existing sessions see them immediately; `mcp.workflowAuthoring` is enforced at every call and unauthorized calls return `MCP_PERMISSION_DENIED`. `workflow_capabilities` reports the current grant.
- **CLI parity:** `system_status`, `system_logs` (bounded 500-line/40k-char, sanitized local tail, no caller paths), `system_help`, and `task_studio_state` are read-only MCP tools. Agents are instructed never to shell out to `keres-cli.exe` or direct HTTP scripts. Task/workflow values and proofs remain redacted.