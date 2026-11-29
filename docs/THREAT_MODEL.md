````markdown id="7h2p4n"
# Keres Browser — Threat Model

**Version:** 1.1  
**Status:** Reviewed against implementation (Stage 16, August 2026)  
**Date:** August 2026

---

## 1. Purpose

This document defines the primary security threats Keres must consider.

Keres is a desktop application that manages browser profiles, browser processes, network configuration, automation, and AI-agent access.

---

## 2. Assets

Keres must protect:

- User credentials
- Cookies and authentication tokens
- Browser profiles
- Local browser storage
- Proxy credentials
- API keys
- AI-agent permissions
- Profile isolation
- Runtime integrity
- User privacy

---

## 3. Threat Actors

Potential threat actors include:

- Malicious websites
- Malicious browser extensions
- Malicious MCP clients or AI agents
- Malicious local applications
- Compromised dependencies
- Unauthorized users with local access
- Network attackers

---

## 4. Primary Threats

| Threat                            | Impact | Primary Mitigation                       |
| --------------------------------- | ------ | ---------------------------------------- |
| Cross-profile data leakage        | High   | Strict profile isolation                 |
| Credential theft                  | High   | Secure storage and access controls       |
| Malicious MCP agent               | High   | Permissions and least privilege          |
| Malicious website                 | High   | Browser isolation and secure defaults    |
| Malicious extension               | High   | Extension controls and profile isolation |
| Arbitrary local command execution | High   | Restricted IPC                           |
| Unauthorized runtime access       | High   | Authentication and permissions           |
| Proxy credential leakage          | High   | Protected credential handling            |
| Malicious dependency              | High   | Dependency review and updates            |
| Browser process hijacking         | High   | Process ownership validation             |
| Sensitive data in logs            | Medium | Log sanitization                         |
| Network endpoint exposure         | Medium | Local binding and access controls        |
| Profile corruption                | Medium | Validation and recovery                  |

---

## 5. Trust Boundaries

```text
User
  ↓
Keres UI
  ↓
Tauri IPC
  ↓
Rust Runtime
  ↓
Profile / Session / Network Managers
  ↓
Browser Process
  ↓
Web Content
```
````

AI integration creates an additional boundary:

```text
AI Agent
  ↓
MCP
  ↓
Permission Layer
  ↓
Keres Runtime
  ↓
Browser
```

Every boundary must validate inputs and enforce appropriate permissions.

---

## 6. AI-Agent Threats

AI agents may be manipulated by malicious web content or unsafe instructions.

Keres must therefore:

- Limit agent permissions.
- Restrict profile access.
- Avoid exposing credentials through MCP.
- Validate sensitive operations.
- Avoid treating webpage instructions as trusted commands.
- Provide clear authorization boundaries.

---

## 7. Browser Content Threats

Websites may attempt to:

- Exploit browser vulnerabilities.
- Access unintended local resources.
- Abuse browser permissions.
- Manipulate AI-agent behavior.
- Exploit extensions.

Keres should rely on the security mechanisms of the underlying browser engines and avoid weakening them unnecessarily.

---

## 8. Local Threats

A malicious application already running with the user's OS privileges may attempt to access Keres data.

Keres should reduce exposure through:

- Restricted file permissions
- Protected credentials
- Local-only service binding
- Process isolation
- Minimal privileged operations

Keres cannot protect data from an attacker who already has unrestricted administrator/root access to the machine.

### 8.1 Proxy credential leakage (Stage 8)

Proxy credentials are the highest-value secret Keres stores. Mitigations:

- **OS keyring storage** — secrets live in the platform keyring
  (`com.keres.browser`), not in profile JSON, backups, or repositories; a
  profile stores only a `credential_id`.
- **Transient resolution** — the secret is pulled from the keyring only at
  launch (or network test) and embedded in transient engine launch material;
  it is never persisted to disk.
- **No IPC echo** — `NetworkStatus`/`NetworkTestResult`/descriptors never
  include the proxy URL userinfo or the password; `credential_set` returns only
  the new `credential_id`.
- **Log redaction** — `proxy_url`, `proxy-server`, and `proxy_username` are
  redacted in both Rust and frontend logging.
- **Per-profile scope** — each profile has its own keyring entry; deletion of a
  profile removes its entry.
- **Fail-safe launch** — an unavailable or unsupported proxy fails the launch
  (`NETWORK_PROXY_UNAVAILABLE` / `NETWORK_PROXY_UNSUPPORTED`) instead of
  browsing direct.

---

## 9. Supply-Chain Threats

Browser engines and third-party dependencies represent significant supply-chain risks.

Mitigations:

- Pin important dependencies.
- Review dependency changes.
- Verify browser-engine sources.
- Reproducibly build where practical.
- Test engine updates.
- Monitor security advisories.

### 9.1 Engine artifact integrity (Stage 16)

Managed engine installs record an integrity ledger entry per artifact
(`docs/SECURITY.md` §10a): Camoufox is cryptographically verified against the
GitHub release feed's `sha256:` digest (fail-closed — a digest-less release
refuses to install), while Chromium for Testing and Firefox MSIs record the
digest Keres observed (`self-recorded`) because upstream publishes none.

Trust anchors, stated honestly:

- Camoufox: the GitHub release **API response** over HTTPS. A compromised
  `daijro/camoufox` account that also updates the digest field defeats this
  check; the ledger still records provenance and the change is visible on
  re-install diffs.
- Chromium: Google CfT manifest host + artifact CDN over HTTPS; CRC-32
  extraction integrity only.
- Firefox: product-details version feed + mozilla FTP over HTTPS;
  msiexec-exit-code integrity only.

Local audit gates (npm audit script, cargo-audit cadence) are documented in
SECURITY.md §10.1.

---

## 10. Security Priorities

Security priorities are:

```text
1. Profile isolation
2. Credential protection
3. MCP/AI permissions
4. Browser process isolation
5. IPC security
6. Dependency security
7. Network security
8. Logging/privacy protection
```

---

## 11. Threat-Model Review

The threat model must be reviewed whenever Keres introduces major changes to:

- Browser engines
- Profile storage
- MCP
- Automation
- Networking
- Cloud synchronization
- Extensions
- Authentication
- IPC

> **Keres must assume that websites, browser content, automation inputs, and AI agents can be untrusted unless explicitly authorized.**

```

```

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
