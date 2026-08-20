# Keres Browser — Security

**Version:** 1.0  
**Status:** Planning  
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

---

## 11. Updates

Browser engines and security-sensitive dependencies must be kept reasonably current.

Updates must be tested before release.

Engine updates must not silently weaken existing security controls.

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
