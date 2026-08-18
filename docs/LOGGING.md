````markdown
# Keres Browser — Logging

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Purpose

Keres logging exists to:

- Diagnose failures
- Monitor runtime behavior
- Support development
- Assist troubleshooting

Logging must never compromise user privacy or security.

---

## 2. Log Levels

Keres uses:

| Level | Purpose                  |
| ----- | ------------------------ |
| ERROR | Operation failed         |
| WARN  | Potential problem        |
| INFO  | Important runtime events |
| DEBUG | Development diagnostics  |
| TRACE | Detailed debugging       |

---

## 3. What to Log

Appropriate events include:

- Application startup/shutdown
- Profile creation/deletion
- Browser launch/termination
- Runtime state changes
- Automation session lifecycle
- MCP connections
- Engine failures
- Configuration errors
- Update failures

Use identifiers such as:

```text
profile_id
session_id
runtime_id
```
````

instead of sensitive data.

---

## 4. What Must Never Be Logged

Never log:

- Passwords
- Cookies
- Authentication tokens
- API keys
- Proxy credentials
- Private page contents
- Full browser storage
- Sensitive form values

URLs containing sensitive query parameters must also be sanitized.

---

## 5. Log Structure

Logs should use structured fields where practical.

Example:

```text
level=INFO
event=profile.launch
profile_id=profile_123
engine=chromium
status=started
```

Avoid unstructured messages when structured information is available.

---

## 6. Error Logging

Errors should include enough information to diagnose the problem:

```text
event=browser.launch_failed
profile_id=profile_123
engine=chromium
error_code=ENGINE_STARTUP_FAILED
```

Do not include secrets or sensitive browser data.

---

## 7. Frontend Logging

Frontend logs should be limited to UI and application-level diagnostics.

Sensitive runtime information must remain in the Rust logging layer.

Production builds should avoid unnecessary debug logging.

---

## 8. Runtime Logging

Rust is responsible for authoritative runtime logging, including:

- Process lifecycle
- Engine lifecycle
- Profile lifecycle
- Automation sessions
- MCP activity
- Security-relevant events

---

## 9. Log Storage

Logs should be stored locally by default.

Keres should:

- Rotate logs
- Limit log growth
- Avoid storing logs indefinitely
- Allow users to clear logs

---

## 10. Diagnostics

Diagnostic exports must sanitize sensitive information before sharing.

A diagnostic package should contain useful technical information without exposing:

- Credentials
- Cookies
- Tokens
- Private browsing data
- Proxy authentication

---

## 11. Privacy

Logging must follow `PRIVACY.md`.

Keres must not silently transmit logs or diagnostics to external services.

---

## 12. Logging Goal

> **Provide enough information to understand what went wrong without recording information that Keres does not need to know.**

```

```
