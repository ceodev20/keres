````markdown
# Keres Browser — Compatibility

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Supported Platforms

Keres targets:

- Windows
- macOS
- Linux

Platform-specific behavior must remain isolated behind appropriate abstractions.

---

## 2. Browser Engines

Keres supports:

| Engine   | Primary Role                | Automation     |
| -------- | --------------------------- | -------------- |
| Chromium | General web compatibility   | CDP            |
| Gecko    | Firefox-based compatibility | WebDriver BiDi |

Both engines must implement the common Keres browser-runtime interface.

---

## 3. Web Compatibility

Keres should prioritize compatibility with modern web applications, including:

- JavaScript-heavy applications
- Authentication flows
- WebSockets
- WebRTC
- File uploads/downloads
- Notifications
- Extensions where supported
- Modern CSS and web APIs

Engine-specific limitations must be documented rather than hidden.

---

## 4. Automation Compatibility

Keres should support:

- Playwright
- CDP-based tooling
- WebDriver BiDi tooling
- Keres Automation API
- MCP-compatible AI agents

Automation behavior should remain as consistent as possible across supported engines.

---

## 5. MCP Compatibility

The native MCP interface should follow the MCP specification and maintain stable tool schemas.

Keres must avoid unnecessary vendor-specific behavior that prevents compatibility with standard MCP clients.

---

## 6. Profile Compatibility

Profiles must remain compatible across Keres updates whenever practical.

Changes to profile schemas require versioning and migration.

Profiles must not be silently corrupted or discarded during upgrades.

---

## 7. Engine Versioning

Each Keres release must define the supported:

```text
Keres Version
    ↓
Chromium Version
    ↓
Gecko Version
```
````

Browser-engine updates must be tested for:

- Startup
- Profile loading
- Web compatibility
- Automation
- MCP
- Network configuration
- Existing profile compatibility

---

## 8. API Compatibility

Public or developer-facing APIs should follow versioning rules.

Breaking changes must be:

- Documented
- Versioned where appropriate
- Tested
- Communicated before removal

---

## 9. Compatibility Testing

Each release should test:

```text
Platform
  ↓
Browser Engine
  ↓
Profile
  ↓
Network
  ↓
Automation
  ↓
MCP
```

Critical workflows must be tested on every supported platform before release.

---

## 10. Compatibility Goal

> **Keres should provide a consistent user and developer experience across supported operating systems, browser engines, automation tools, and MCP clients while clearly documenting unavoidable engine-specific differences.**
