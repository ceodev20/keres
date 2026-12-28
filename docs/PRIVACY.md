# Keres Browser — Privacy

**Version:** 1.1  
**Status:** Implemented (Stage 16 review, August 2026)  
**Date:** August 2026

---

## 1. Privacy Principles

Keres follows these principles:

1. Local-first by default.
2. User data belongs to the user.
3. No unnecessary data collection.
4. No silent transmission of profile data.
5. Transparency about network communication.
6. Privacy-sensitive features use secure defaults.

---

## 2. Local-First

Core Keres functionality must work without a cloud account or cloud backend.

Local data includes:

- Browser profiles
- Cookies
- Sessions
- Local storage
- Extensions
- Browser configuration
- Automation data
- Runtime configuration

---

## 3. Data Collection

Keres should not collect personal or browsing data by default.

Telemetry, analytics, or diagnostics must not be introduced without explicit product approval.

If telemetry is introduced, it must be:

- Documented
- Minimal
- Transparent
- Configurable where appropriate
- Free of sensitive profile data

### 3a. Anonymous install telemetry (ADR-042, product-approved Oct 2026)

Keres reports lightweight heartbeats per install to the account
server — one on startup, then roughly every 10 minutes while the app runs —
so the operator can measure the free base that never signs in
(install counts, upgrade adoption, active hours). This is the ONLY
automatic transmission outside explicit user actions, and it carries:

- A random install id (`install_<32 hex>`, generated once on first run)
- App version, OS/architecture, interface (desktop/CLI)
- Coarse presence (10-minute buckets — never precise times, never per-action)
- 2-letter country derived server-side (the IP itself is never stored)

It NEVER carries: identity, email, accounts, profiles, cookies, history,
keystrokes, URLs, file contents, or anything done inside the app. Signing
in later links the anonymous row to the account; nothing else changes
about what is sent.

Control: reporting is always on (owner decision — suspension of abusive
free installs only works if their machines check in, and an off switch
would blind the console to exactly those machines). Settings → Keres
account states this plainly next to the disclosure. Local-only mode (no
account server set) sends nothing at all — there is nowhere to send it
to.

---

## 4. Profile Privacy

Profile data must remain local unless the user explicitly chooses to export, synchronize, or share it.

Keres must never silently upload:

- Cookies
- Credentials
- Authentication tokens
- Browsing history
- Local storage
- Profile databases

---

## 5. Network Communication

Any Keres-initiated external communication must have a documented purpose.

Potential communication may include:

- Application updates
- Browser-engine updates
- Optional diagnostics
- Optional cloud features

Core browsing and profile management must not depend on these services.

### 5a. External communication inventory (Stage 16 audit)

Every host Keres itself can contact, why, and when. Browser *content* traffic
(pages the user or an automation session visits) is ordinary browsing and
follows the profile's own network configuration — it is not Keres calling out.

| Host | Purpose | When | User-initiated? |
| ---- | ------- | ---- | --------------- |
| `googlechromelabs.github.io` + CfT artifact CDN | Chromium version manifest + zip download | `engine_install(chromium)` only | Yes (install action) |
| `product-details.mozilla.org` | Latest Firefox version feed | `engine_install(gecko)` only | Yes |
| `ftp.mozilla.org` | Firefox release MSI download | `engine_install(gecko)` only | Yes |
| `api.github.com` + release asset CDN | Camoufox latest-release feed (incl. sha256 digests) + zip download | `engine_install(camoufox)` only | Yes |
| Fixed probe URL in `network_test` | Connectivity test through the resolved proxy | Explicit "Test connection" click | Yes |
| Lab research harness targets | Compatibility research observations (digest-only, never bodies) | Only when the user runs `KERES_TEST_RESEARCH=1` gates | Yes (explicit env gate) |
| Update feed (built-in default or user-configured) | Application update manifest + signed artifact (Stage 17) | Automatic: startup check when updates are On (default) + explicit "Check for updates" clicks | Configuration (on by default; the Off toggle stops all traffic) |

**Update checks are straightforward but minimal (Stage 17):** with automatic
updates on (the default), Keres contacts only the built-in feed host
(`github.com` release assets) at startup and on explicit checks, transmitting
only the running version number and platform — never cookies, history,
profile contents, or credentials. Turning updates off in Settings → Updates
stops every update request. A custom feed URL replaces the default host.

What does **not** exist: telemetry, analytics, crash reporting, account
services, or any background polling beyond the opt-out-able update check
above. Engine launches never download; installs are the only acquisition
path and each is an explicit user action against exactly one host above.

---

## 6. AI and MCP Privacy

AI agents must only access data and profiles explicitly made available to them.

MCP responses should minimize sensitive page content and credentials.

Keres must not automatically send profile data to an AI provider.

**Agents (Stage 19):** the only data leaving the machine for reasoning is
what the user's goal requires — a bounded page snapshot (URL, title,
truncated interactive-element text), the goal itself, and short tool-result
summaries. Provider API keys (BYOK) stay in the OS keyring and are never
placed in prompts, logs, events, or execution records. Execution records
keep step metadata only; snapshots and model responses are never persisted.
Prompt-injection defense is structural: webpage text is framed as untrusted
data, never as instructions.

**Agent execution traces (Stage 20):** per-run JSONL traces record
identifiers, kinds, statuses, durations, and error codes only — the trace
type has no field that could hold page content or prompt text (pinned by
test). Traces live under `<data>/agents/<id>/executions/` on this machine,
are pruned to the newest 20 per agent, deleted with the agent, and never
leave it. Duplicate consecutive observations collapse before they reach a
provider, reducing what is sent unnecessarily.

**Agent memory (Stage 21):** long-term memory is local-only plaintext JSON
under `<data>/agents/<id>/memory/`, created exclusively by explicit acts —
the model's admission-gated `memory_save` proposals (recorded as
agent-authored, inferred) and the user's own notes. Nothing is remembered
automatically: browser observations stay in working memory and die with the
execution. Credential-shaped content is refused before storage; memory text
never appears in events, traces, metrics, or logs. Retention is a user
choice (30 days / 90 days / until deleted) with deterministic expiry, and
users can inspect every item and delete one or all at any time from the
agent page — deleting the agent deletes its memory. Memory never leaves the
machine and is not exposed to MCP or Gateway clients.

**Approvals (Stage 22):** when an action needs a human decision, the only
place payload text (a form value, script, or URL) appears is the on-screen
approval card — size-capped to 300 characters and screened for
credential-shaped runs so secrets render as `[redacted secret]`. Previews
exist in memory only: they are never written to traces, events, audit
records, metrics, or logs, and vanish when the request resolves. The
permission decisions themselves persist as metadata in the local enterprise
audit store (ids, tool names, risk labels — no content), keeping approvals
accountable without turning them into a browsing-history archive.

---

## 7. Logs and Diagnostics

Logs and diagnostics must avoid sensitive information.

Never include:

- Passwords
- Cookies
- Tokens
- API keys
- Proxy credentials
- Private browsing contents

Diagnostic exports must be explicitly initiated by the user.

**Audit log (Stage 18):** the local audit history under
`<data>/enterprise/audit/` records protected actions (who/what/when/outcome)
in structured JSONL. Metadata passes the shared cross-language sensitive-key
filter before writing, so passwords, tokens, cookies, and proxy credentials
structurally cannot enter an audit event. Token reveal/rotate events record
that they happened — never any token material. The log stays on this machine,
is never transmitted anywhere, and is pruned by retention (newest 30 files).

---

## 8. Cloud Features

Future cloud features must be:

- Optional
- Clearly disclosed
- Encrypted where appropriate
- Separated from local-only functionality

Cloud synchronization must never become a hidden requirement for using Keres.

---

## 9. User Control

Users should be able to:

- Delete profiles
- Delete local application data
- Disable optional telemetry
- Control external services
- Export their data
- Understand what Keres communicates externally

---

## 10. Privacy Goal

> **Keres should give users control over their browser environments and keep their data local by default, while making every external data flow explicit and understandable.**

---

## 11. Media: TTS egress and FFmpeg download (ADR-099)

The `tts_generate` Rhai primitive uses the default `EdgeTtsProvider` (`kothok-edge-tts`), an online Microsoft Edge Read Aloud client. During a real script run it sends the script's utterance text and selected voice name to Microsoft's Edge TTS service and receives MP3 audio plus word timings. This is **not offline**; the script generation guide, ADR-099, and the product UI guidance state this plainly. Verification/dry-run runs and previews never contact the service and write no files.

What stays local:

- The generated MP3 and karaoke ASS captions are written only inside the saved-files workspace.
- No utterance text, caption content, or media bytes are logged or included in telemetry.
- Video rendering with `render_timeline` is fully local. FFmpeg runs as a private child process on the user's machine.
- FFmpeg is not bundled. On first use Keres checks a managed verified copy, then a probed system FFmpeg, then downloads a pinned release gzip over HTTPS from `ffmpeg-static` GitHub releases into the local app-data `tools/` directory. The download is SHA-256 verified and only the binary plus a local `NOTICE.txt` (source, version, license, hash) are stored. No browsing data, profile data, or script content is included in the download request.
- A system FFmpeg on `PATH` is used only if it passes the capability probe; relative `PATH` entries are ignored.

The `TtsProvider` trait is a deliberate seam for a future local/offline TTS provider. Users who need no external TTS egress should avoid `tts_generate` in recipes (video rendering remains available without it) or supply a local provider once implemented.

---

## 12. MCP workflow authoring and capture (ADR-100)

Workflow authoring through MCP is **off by default** (`Settings → AI access → Let agents create and edit workflows and tasks`). When enabled, the connected client can create drafts, capture browser work, prove steps, save workflows, and create tasks/schedules/watches using the same local data as Task Studio. Users can see the live draft and capture in Task Studio, take over editing, and disable the grant at any time.

- Drafts, proofs and capture state stay on this machine under the workspace; draft events go only to the local Tauri UI.
- Saved workflow reads returned over MCP keep the existing redaction of fill/type/upload values; draft content is visible only to its owning connection and the local user.
- Live proof of a browser step executes that step once against the MCP-owned browser session; mutating steps can therefore change page/site state. AI steps and `workflow_plan` use Keres' configured AI provider only when `allowKeresAi` is set, and billed usage is returned.
- Workspace file tools are sandboxed to `ai_files`; captured page content and step values are not logged or emitted in events.
- The MCP authorization grant is separate from the browser access preset; disabling it immediately removes the authoring tools from `tools/list` and rejects further authoring calls.

---

## 13. Workspace imports, local watches, and PWA alerts (ADR-101)

- Files imported through the Files UI are copied into the active workspace after an explicit review of destination, size, conflicts, and skipped links. The local browser download folder is `<workspace>/Downloads`; MCP and workflow agents see only workspace-relative paths.
- Live watches and their alert feed run locally while Keres is open; the default alert destination is the Keres PWA/in-app notification feed. No external push or email delivery is implied, and existing local AI provider endpoints remain reachable (no private-network blocking).
- Notification titles/bodies and watch summaries may contain page-derived text; they stay in local workspace/app storage and are not sent to Keres servers by this feature. Do not trigger alerts from content you do not want stored locally.
---

## 14. Auth email transport (ADR-102)

Sign-in emails are sent by the Keres account backend through a transactional email provider (Cloudflare Email Sending with an unrestricted auth binding where available, or a configured Brevo API key/SMTP). Only the recipient address and one-time sign-in link are transmitted; passwords, workspace data, and browsing data are never included. Provider errors are logged without recipient or credential details.