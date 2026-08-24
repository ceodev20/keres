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
