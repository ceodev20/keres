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
