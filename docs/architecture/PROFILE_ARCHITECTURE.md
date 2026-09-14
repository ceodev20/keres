````markdown
# Keres Browser — Profile Architecture

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Purpose

A Keres Profile is an isolated, persistent browser environment.

```text
Profile
├── Metadata
├── Browser Engine
├── Environment
├── Network
├── Browser Data
├── Extensions
└── Permissions
```
````

---

## 2. Profile Identity

Each profile has a stable unique ID.

```text
Profile
├── id
├── name
├── engine
├── environment
├── network
└── settings
```

The ID must remain stable even if the profile name changes.

---

## 3. Profile Storage

Each profile has its own data directory.

```text
profiles/
├── <profile-id>/
│   ├── metadata/
│   ├── browser-data/
│   ├── extensions/
│   └── state/
```

Profiles must never share browser-data directories.

---

## 4. Profile Isolation

A profile must isolate:

- Cookies
- Local storage
- Session storage
- Cache
- History
- Preferences
- Extensions
- Authentication state

No cross-profile state sharing should occur by default.

---

## 5. Engine Selection

Each profile specifies an engine:

```text
chromium
gecko
```

The engine implementation remains behind the runtime engine abstraction.

Changing engines must not silently merge incompatible browser data.

---

## 6. Environment

Profile creation offers exactly two environments. Each profile generates its
own unique fingerprint from a fresh seed, so no two profiles share an
environment.

```text
Standard
Private
```

Standard is the balanced everyday default. Private applies stronger coherence
and automation-signal reduction and pairs best with Camoufox. Legacy presets
(automation/developer/custom) remain honored for existing profiles but are not
offered during creation.

Advanced users may override supported settings after creation.

---

## 7. Network Configuration

Network configuration belongs to the profile.

```text
Profile
   ↓
Network
   ├── Direct
   ├── HTTP
   ├── HTTPS
   └── SOCKS5
```

Network credentials must be handled as sensitive data.

---

## 8. Profile Lifecycle

```text
Create
  ↓
Configure
  ↓
Ready
  ↓
Launch
  ↓
Running
  ↓
Stopped
  ↓
Archived / Deleted
```

The runtime must maintain a valid state throughout the lifecycle.

---

## 9. Profile Sessions

A profile may have an active session.

```text
Profile
   ↓
Session
   ↓
Browser Process
```

By default, a profile should not have multiple conflicting sessions using the same browser-data directory.

---

## 10. Profile Manager

The Profile Manager owns profile metadata and lifecycle.

Responsibilities:

- Create profiles
- Load profiles
- Update profiles
- Delete profiles
- Validate profiles
- List profiles
- Manage migrations

It does not directly control browser processes.

---

## 11. Profile Launch

```text
User
 ↓
Profile Manager
 ↓
Validate Profile
 ↓
Session Manager
 ↓
Engine Manager
 ↓
Network Manager
 ↓
Browser Process
 ↓
Session Ready
```

---

## 12. Profile Deletion

Deletion must be explicit.

```text
Delete Profile
      ↓
Confirm
      ↓
Stop Active Session
      ↓
Remove Profile Data
      ↓
Remove Metadata
      ↓
Profile Deleted
```

Deletion must not affect other profiles.

---

## 13. Profile Export

Profiles may support export/import in the future.

Export must clearly define what is included:

- Profile configuration
- Browser data
- Extensions
- Network configuration

Sensitive data must receive appropriate protection.

---

## 14. Profile Migration

Profile schema changes must use versioned migrations.

```text
Profile v1
   ↓
Migration
   ↓
Profile v2
```

Failed migrations must not destroy the original profile.

---

## 15. Profile Security

The Profile Manager must enforce:

- Valid profile IDs
- Safe filesystem paths
- Profile ownership
- Session ownership
- Permission checks
- Isolation boundaries

---

## 16. Profile Architecture Goal

> **A Keres Profile should behave like a completely independent browser workspace while remaining simple to create, manage, and launch.**

```

```
