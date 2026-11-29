````markdown
# Keres Browser — Product Requirements

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Product Overview

Keres Browser is a local-first browser platform for creating, managing, and automating isolated browser profiles.

Keres combines:

- Persistent browser profiles
- Chromium and Gecko browser engines
- Per-profile network configuration
- Browser automation
- Native MCP integration
- AI-agent browser control
- Developer APIs
- Privacy-oriented browser environments

The product is designed to make sophisticated browser infrastructure simple to use.

---

## 2. Vision

> **Make powerful browser environments as simple to create and operate as opening a browser.**

Users should be able to create an isolated browser profile, choose an environment, and start browsing without understanding browser internals, automation protocols, or runtime configuration.

---

## 3. Product Principles

### 3.1 Simple by Default

The common workflow should require minimal decisions.

### 3.2 Choose, Don't Configure

Prefer presets and structured choices over low-level configuration.

### 3.3 Powerful Underneath

Advanced capabilities should remain available without complicating the default experience.

### 3.4 Local-First

Core functionality must work without requiring a cloud service.

### 3.5 Profile Isolation

Every profile must maintain independent browser state and configuration.

### 3.6 Engine Independence

Chromium and Gecko must operate through a common browser-engine abstraction.

### 3.7 Automation Interoperability

Keres should work with established automation technologies such as Playwright, CDP, and WebDriver BiDi.

### 3.8 Native AI Integration

AI agents should be able to interact with Keres through a first-class MCP interface.

---

## 4. Target Users

The **primary** audience is the non-developer professional (agency owner,
freelancer, operator). The default product experience — navigation, wording,
and first-run flow — is designed for this audience. Developers are a
first-class **secondary** audience served by the same build through an
explicit Developer Mode (ADR-070), never by polluting the default surface.

### Professionals (primary)

- SEO professionals
- Affiliate marketers
- Digital agencies
- E-commerce operators
- Research teams
- Operations teams

### Developers (secondary, via Developer Mode)

- Browser automation developers
- AI-agent developers
- Automation engineers
- Software developers building browser-based workflows

### Organizations

- Agencies managing multiple client environments
- Teams requiring isolated browser workspaces
- Organizations running controlled browser automation

---

## 5. Core Use Cases

### 5.1 Isolated Profiles

Users create separate browser environments for different accounts, clients, projects, or workflows.

Each profile maintains its own:

- Cookies
- Sessions
- Local storage
- Extensions
- Browser settings
- Network configuration

---

### 5.2 Multi-Engine Browsing

Users can choose the browser engine for a profile:

```text
Chromium
Gecko
```
````

The underlying implementation remains transparent to normal users.

---

### 5.3 Profile-Based Workflows

Users can create profiles such as:

```text
Personal
Client A
Client B
Research
Testing
Automation
```

Each can be launched independently.

---

### 5.4 Browser Automation

Developers and automation systems can control Keres profiles programmatically.

Supported technologies include:

- Playwright
- CDP
- WebDriver BiDi
- Keres Automation API

---

### 5.5 AI-Agent Automation

AI agents can interact with authorized Keres profiles through MCP.

Example:

```text
AI Agent
   ↓
Keres MCP
   ↓
Profile
   ↓
Browser
```

Agents can perform supported browser operations such as:

- Navigate
- Click
- Type
- Fill
- Scroll
- Snapshot
- Screenshot
- Manage sessions

---

### 5.6 Local Browser Infrastructure

Developers can use Keres as a local browser runtime instead of building and maintaining browser lifecycle infrastructure themselves.

---

## 6. User Experience

The primary workflow should be:

```text
Install Keres
    ↓
Create Profile
    ↓
Choose Environment [ Standard | Private ]
    ↓
Launch
    ↓
Browse
```

Each profile receives its own unique fingerprint, so managing different
accounts in different profiles keeps their browser environments distinct.

AI workflow:

```text
Create Agent
    ↓
Choose Mode [ Helper | Observer ]
    ↓
Select Profile
    ↓
Agent Controls Browser
```

Agent mode names are deliberately distinct from profile environments to avoid
confusion. Helper can interact; Observer is read-only. No templates or extra
presets are shown during agent creation.

Technical configuration should remain hidden unless explicitly requested.

---

## 7. Profile Model

A Keres profile represents a persistent isolated browser environment.

Conceptually:

```text
Profile
├── Identity
├── Browser Engine
├── Environment
├── Network
├── Browser State
├── Extensions
└── Permissions
```

Profiles must remain isolated from one another.

---

## 8. Browser Engines

Keres will support:

### Chromium

Used for broad web compatibility and established browser automation.

### Gecko

Used where Firefox/Gecko compatibility provides additional value.

Both engines must expose a common Keres browser-runtime interface.

---

## 9. Automation

Keres will provide a unified automation layer over supported browser protocols.

```text
Keres Automation API
├── Chromium → CDP
└── Gecko → BiDi
```

The application should not depend directly on engine-specific automation throughout the codebase.

---

## 10. MCP

Keres includes a native MCP server.

MCP provides AI agents with controlled access to:

- Profiles
- Browser sessions
- Navigation
- Browser interaction
- Screenshots
- Page snapshots
- Other supported automation operations

Access must be permission-controlled.

---

## 11. Privacy and Security

Keres must:

- Keep core profile data local.
- Isolate profile storage.
- Protect credentials and session data.
- Avoid unnecessary telemetry.
- Use secure defaults.
- Restrict AI-agent access.
- Prevent sensitive information from appearing in logs.

Keres must not promise guaranteed invisibility or guaranteed bypassing of third-party security systems.

---

## 12. Advanced Controls

Advanced users may access deeper controls through progressive disclosure.

The UI should prioritize:

```text
Preset
   ↓
Structured choices
   ↓
Advanced options
   ↓
Expert controls
```

Low-level configuration should never be exposed by default when a safe, understandable choice can represent the same intent.

The default surface (Home, Profiles, Workflows, Cloud, Browsers, Backups,
Files, Guide, Settings) contains no tokens, ports, endpoints, protocol names,
tool slugs, or example code. MCP/AI access, the SDK/Playwright gateway, raw
endpoints, and Diagnostics live behind one persisted **Developer Mode** toggle
(ADR-070). Nothing is deleted; with the toggle on, every surface is available
where it has always been.

---

## 13. Platform Support

Keres targets:

- Windows
- macOS
- Linux

The architecture must account for platform-specific browser, filesystem, process, and networking behavior.

---

## 14. Product Scope

### Core

- Profile management
- Browser runtime
- Chromium
- Gecko
- Network configuration
- Profile isolation
- Automation
- MCP
- Local persistence
- Diagnostics

### Future

- Workflow recording
- AI workflow assistance
- Team collaboration
- Self-hosted synchronization
- External API
- Developer SDK
- Reusable automation skills

---

## 15. Non-Goals

Keres is not intended to:

- Require a cloud service for core operation.
- Force users to manually configure automation infrastructure.
- Replace established automation frameworks unnecessarily.
- Expose complex browser internals to normal users.
- Guarantee bypassing third-party security or detection systems.

---

## 16. Success Criteria

Keres should achieve:

- Profile creation in seconds.
- Browser launch with minimal configuration.
- Strong profile isolation.
- Reliable Chromium and Gecko operation.
- Reliable automation.
- Simple native MCP setup.
- AI-agent access without complex manual configuration.
- Consistent experience across supported platforms.
- Advanced capabilities without compromising basic UX.

---

## 17. Product Statement

> **Keres Browser is a local-first browser platform that makes isolated browser environments, automation, and AI-agent control simple for everyone while providing the underlying infrastructure developers need for advanced browser workflows.**

---

## 18. Pricing (ADR-038, trial in ADR-039)

Free: 3 browser profiles; Desktop app, CLI, Automation API, MCP server,
Playwright adapter, agents, tasks, scheduler, Script steps, agent memory,
permission engine + review, 3 local backups per install, Chromium and Gecko
engines; app integrations (Composio): connect free, 10 runs/month. Pro
($29/mo): everything unlimited plus Camoufox hardening, unlimited
integrations, unlimited local backups, Cloud Files backup and restore,
priority support, and future paid features.

Standing rule: paywalled surfaces stay visible — only the action is gated.
Pre-existing setups keep working (grandfathered); trial exhaustion opens the
upgrade moment.

```

```
