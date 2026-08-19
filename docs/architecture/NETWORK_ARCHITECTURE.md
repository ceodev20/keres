````markdown id="3n8v1p"
# Keres Browser — Network Architecture

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Purpose

The Network Layer manages per-profile network configuration and provides a consistent interface between profiles and browser engines.

```text
Profile
   ↓
Network Manager
   ↓
Network Configuration
   ↓
Browser Engine
   ↓
Network
```
````

---

## 2. Supported Network Modes

Keres supports:

```text
Direct
HTTP
HTTPS
SOCKS5
```

Each profile may have its own network configuration.

---

## 3. Network Manager

The Network Manager is responsible for:

- Configuration validation
- Proxy configuration
- Credential handling
- Launch configuration
- Network status
- Network-related errors

It must not directly control browser UI.

---

## 4. Profile Network Model

```text
Profile
├── Network Mode
├── Host
├── Port
├── Credentials
└── Options
```

Network configuration belongs to the profile and must not unintentionally affect other profiles.

---

## 5. Launch Flow

```text
Profile
   ↓
Network Manager
   ↓
Validate Configuration
   ↓
Generate Launch Configuration
   ↓
Engine Manager
   ↓
Browser Process
```

Invalid network configuration must prevent launch rather than silently falling back to an unintended network.

---

## 6. Credential Handling

Proxy credentials are sensitive.

Requirements:

- Never log credentials.
- Avoid exposing credentials to the UI unnecessarily.
- Store them using appropriate secure mechanisms.
- Do not include them in error messages.
- Do not expose them through MCP unless explicitly required and authorized.

---

## 7. Network Isolation

Network configuration must remain scoped to the profile.

```text
Profile A → Network A
Profile B → Network B
Profile C → Direct
```

One profile changing its network configuration must not modify another profile.

---

## 8. Runtime Endpoints

Browser automation endpoints should be:

- Bound locally by default.
- Dynamically assigned where appropriate.
- Unreachable from external networks unless explicitly enabled.
- Associated with the correct browser session.

---

## 9. DNS and Browser Networking

Keres should rely primarily on the selected browser engine's networking stack.

Engine-specific networking behavior must remain behind the engine abstraction.

Keres must clearly distinguish between:

```text
Browser Network Configuration
Runtime Network Configuration
Operating System Network
```

---

## 10. WebRTC

WebRTC behavior must be controlled through supported browser-engine capabilities and documented configuration.

Keres must not claim guaranteed network anonymity.

---

## 11. Network Status

The runtime may expose:

```text
Connected
Disconnected
Configuration Error
Proxy Error
Unknown
```

Status information must not expose sensitive network credentials.

---

## 12. Failure Handling

```text
Network Failure
      ↓
Network Manager
      ↓
Session State Updated
      ↓
Automation Notified
      ↓
User Notified
```

Keres must not silently switch to an unintended network configuration.

---

## 13. Security

The Network Layer must:

- Validate hosts and ports.
- Protect credentials.
- Prevent unsafe endpoint exposure.
- Validate proxy configuration.
- Restrict network-related IPC operations.
- Avoid leaking network credentials through logs.

---

## 14. Future Extensions

The architecture may later support:

- Additional proxy protocols
- Network health checks
- Per-session routing
- Network profiles
- Optional remote network services

These must remain optional and must not complicate the basic user experience.

---

## 15. Network Goal

> **Keres should make per-profile network configuration reliable and simple while keeping network credentials, runtime endpoints, and profile boundaries secure.**

```

```
