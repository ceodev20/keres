````markdown id="q3n7vz"
# Keres Browser — UX Principles

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Core Principle

> **Choose, don't configure.**

Keres should hide technical complexity behind simple, meaningful choices.

---

## 2. Simple by Default

A new user should be able to:

```text
Create Profile
    ↓
Choose Environment
    ↓
Launch
```
````

No technical knowledge should be required for the basic workflow.

---

## 3. Progressive Disclosure

Show only what the user needs.

```text
Basic
  ↓
Advanced
  ↓
Expert
```

Advanced settings must never clutter the primary interface.

---

## 4. Presets Over Parameters

Prefer:

```text
Environment
[ Standard ]
[ Private ]
```

Agent creation likewise offers exactly two modes with names deliberately
distinct from profile environments to avoid confusion:

```text
Agent
[ Helper ]
[ Observer ]
```

Helper can browse and interact; Observer is read-only. No goal templates,
purpose suggestions, or extra presets are shown during creation.

over exposing many low-level settings.

Presets should provide sensible defaults while allowing customization when necessary.

---

## 5. Meaningful Choices

Every visible option should answer a real user need.

Avoid exposing internal concepts simply because they exist in the implementation.

Prefer:

> **Browser Engine**

over:

> **Engine Adapter Implementation**

Prefer:

> **AI Access**

over:

> **MCP Transport Configuration**

---

## 6. Consistency

The same concepts should behave consistently across:

- Chromium
- Gecko
- Profiles
- Automation
- MCP
- Developer tools

Users should not need to learn two different interfaces for two browser engines.

---

## 7. Safe Defaults

The default configuration should be:

- Secure
- Stable
- Sensible
- Easy to understand

Users should not need to understand security or browser internals to use Keres safely.

---

## 8. Minimal Decisions

Reduce unnecessary choices.

Instead of asking users to configure ten related settings, provide one high-level choice that determines sensible defaults.

---

## 9. Advanced Users

Keres must still provide deep control for developers.

Advanced functionality should be accessible through:

```text
Profile
  ↓
Advanced
  ↓
Developer / Expert
```

Power should be available without becoming mandatory.

---

## 10. AI Experience

AI-agent setup should be simple.

Target experience:

```text
AI Access
    ↓
Enable
    ↓
Choose Agent Permissions
    ↓
Ready
```

Users should not manually configure browser ports, transports, or automation infrastructure unless they explicitly need to.

---

## 11. Profile Experience

Profiles should feel like simple browser workspaces.

A profile should primarily communicate:

```text
Name
Engine
Environment
Network
Status
```

Avoid overwhelming users with internal browser details.

---

## 12. Error Experience

Errors should explain:

1. What happened.
2. Why it happened when known.
3. What the user can do next.

Avoid exposing raw stack traces or internal implementation details in normal UI.

---

## 13. Performance Perception

Keres should feel responsive.

The UI should:

- Show clear loading states.
- Provide immediate feedback.
- Avoid unnecessary blocking.
- Clearly indicate browser/session state.

---

## 14. Terminology

Use simple, consistent language.

| Prefer      | Avoid                       |
| ----------- | --------------------------- |
| Profile     | Context container           |
| Browser     | Runtime process             |
| Environment | Fingerprint configuration   |
| AI Access   | MCP transport               |
| Session     | Browser instance identifier |
| Network     | Proxy subsystem             |

Technical terminology can appear in developer-facing interfaces.

---

## 15. Visual Principle

Keres should feel like a professional browser application, not a developer control panel.

The complexity should exist in the architecture, not in the interface.

---

## 16. UX Goal

> **A beginner should find Keres simple, while an expert should discover that it is powerful.**

```

```

---

## Stage 31 Addendum - Cloud UX (ADR-060)
Default flow:

1. Sign in.
2. Cloud -> Enable Cloud (choose the profile group).
3. Mark a task "Run in cloud".
4. Schedule the task.
5. Keres wakes a machine when it is due.

The default UI never mentions the infrastructure provider. Advanced users can
open region, machine size, key mode, usage, and recent runs. Remote login is a
single "Open cloud browser" action on a `needs_login` banner.

---

## Stage 32 Addendum — Agency-first default and Developer Mode (ADR-070)

Keres has two audiences and one build. The default UI is designed for the
agency owner; developers reach everything through one persisted toggle.

### Visible by default

```text
Home
Profiles
Workflows       (record / run / schedule)
Cloud
Browsers        (install Chromium / Firefox / Camoufox)
Backups
Files
Guide
Settings
```

Settings (basics): Appearance, Account, Integrations, Updates, Security notes.

### Behind Settings → Advanced (for developers)

```text
Developer Mode toggle
AI access          (MCP token, port, access preset)
Developer tools    (SDK / Playwright gateway, token, examples, endpoints)
Diagnostics        (runtimes, protocols, logs)
Profile → Sessions & automation
```

Rules:

1. Nothing is deleted when Developer Mode is off — it is not rendered.
2. The toggle is one setting, persisted locally, and changes disclosure only.
3. No token, port, endpoint, protocol name, tool slug, or example code appears
   on a default surface.
4. The word "Developer" never labels a normal-user area such as Settings.
5. Browser installation is a plain-language flow in default navigation;
   Diagnostics is never the required path.
6. Guide articles for developers are visibly tagged "For developers".

