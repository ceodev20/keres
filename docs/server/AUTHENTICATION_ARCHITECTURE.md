````markdown
# AUTHENTICATION_ARCHITECTURE.md

**Project:** Keres  
**Status:** Planning (Stage 26 desktop half implemented — see below)

> **Implementation status (Stage 27, Sept 2026):** the desktop half of this
> document is implemented (Stage 26 `MockAuthProvider` + Stage 27 real
> `SupabaseAuthProvider` behind the `KERES_BACKEND_URL` opt-in), and the
> backend half exists as the isolated `server/` project (Worker + Supabase
> service-data schema, ADR-032) — deployment via `server/scripts/deploy.md`
> is still pending. MFA/passkeys (§§19–20), pairing codes (§13), and the PWA
> half remain future work. See ADR-031, ADR-032 and `api/AUTH_API.md`.

---

## 1. Purpose

Keres Authentication provides secure identity management across:

- Keres Desktop
- Keres CLI
- Keres PWA
- Keres API
- Keres Server
- Keres Cloud

Authentication establishes **who** is accessing Keres.

Authorization determines **what that identity is allowed to do**.

These responsibilities must remain separate.

---

## 2. Architecture

```text
                         Identity
                            │
                 ┌──────────┴──────────┐
                 │ Authentication      │
                 └──────────┬──────────┘
                            │
                       User Session
                            │
                 ┌──────────┴──────────┐
                 ↓                     ↓
            Authorization          Device Trust
                 │                     │
        ┌────────┼────────┐            │
        ↓        ↓        ↓            │
     Profile   Agent    Server         │
     Access    Access   Access         │
                 │                     │
                 └──────────┬──────────┘
                            ↓
                        Keres Core
````

---

## 3. Core Principles

### Authentication ≠ Authorization

Authentication answers:

> Who are you?

Authorization answers:

> What are you allowed to access?

They must not be implemented as one mechanism.

---

### Secure by Default

Remote access must require authentication.

---

### Least Privilege

Users and devices receive only the permissions required for their operations.

---

### Explicit Trust

A device or server must not become trusted merely because it is on the same network.

---

### Credential Isolation

Authentication credentials must remain separate from browser profile credentials and website credentials.

---

### Offline Capability

Local Keres installations should remain usable without Keres Cloud when cloud authentication is not required.

---

## 4. Authentication Domains

Keres has several authentication boundaries.

```text
User
 │
 ├── Desktop Authentication
 ├── CLI Authentication
 ├── PWA Authentication
 ├── API Authentication
 │
 └── Server Authentication
        │
        └── Cloud Registration
```

Each boundary must have an explicit trust relationship.

---

## 5. User Identity

A Keres user represents a human or organizational identity.

A user may own or receive access to:

```text
User
├── Workspaces
├── Profiles
├── Agents
├── Tasks
├── Servers
├── Connectors
└── API Credentials
```

User identity should not be tied to a specific device.

---

## 6. Desktop Authentication

Keres Desktop may operate in two modes.

### Local Mode

```text
Desktop
   ↓
Local Keres Core
```

A local installation may operate without a cloud account.

### Connected Mode

```text
Desktop
   ↓
Keres Authentication
   ↓
Keres Cloud
```

Connected mode enables:

* Remote management
* Cloud deployment
* PWA access
* Device synchronization
* Server management

Cloud connectivity must not be required for features that are explicitly designed to operate locally.

---

## 7. CLI Authentication

The CLI must support local and remote authentication.

### Local

```text
CLI
 ↓
Local Core
```

### Remote

```text
CLI
 ↓
Authentication
 ↓
Remote Keres Server
```

Credentials should be stored using the operating system's secure credential storage where available.

The CLI must never require users to place long-lived secrets directly in shell history.

---

## 8. PWA Authentication

The PWA requires authenticated access to remote Keres services.

```text
Browser
   ↓
Keres PWA
   ↓
Authentication
   ↓
Authenticated Session
   ↓
Keres API
```

The PWA should support secure session expiration and revocation.

---

## 9. API Authentication

API clients may authenticate using short-lived sessions or explicitly provisioned API credentials.

```text
API Client
    ↓
Credential
    ↓
Authentication Layer
    ↓
Identity
    ↓
Authorization
    ↓
Keres API
```

API credentials must be:

* Scoped
* Revocable
* Expirable where appropriate
* Stored securely
* Audited

---

## 10. Server Identity

Every registered Keres Server must have a unique server identity.

```text
Keres Server
      ↓
Registration
      ↓
Server Identity
      ↓
Credential
      ↓
Keres Cloud
```

The identity belongs to the server installation, not to an individual browser profile.

---

## 11. Server Registration

A server registration flow may look like:

```text
1. Start Keres Server
        ↓
2. Generate server identity
        ↓
3. Authenticate administrator
        ↓
4. Register server
        ↓
5. Establish trusted relationship
        ↓
6. Server becomes manageable
```

Registration must not expose server credentials in logs or terminal output.

---

## 12. Device Trust

Devices may be associated with user accounts.

```text
User
 │
 ├── Windows Desktop
 ├── Linux Server
 ├── Android PWA
 └── Developer Laptop
```

Each device should have a distinct identity.

Revoking one device must not require revoking the user's entire account.

---

## 13. Device Pairing

Keres may support pairing for convenient setup.

Example:

```text
Desktop
   ↓
Generate Pairing Code
   ↓
PWA / CLI
   ↓
Authenticate User
   ↓
Approve Pairing
   ↓
Secure Device Relationship
```

Pairing codes must:

* Expire quickly
* Be single-use
* Be cryptographically unpredictable
* Never contain reusable credentials

---

## 14. Session Management

Authenticated sessions must have:

* Unique session identity
* Creation time
* Expiration
* Last activity
* Device association
* Revocation state

Example:

```text
Session
├── User
├── Device
├── Created
├── Expires
├── Last Activity
└── Status
```

---

## 15. Session Revocation

Users must be able to revoke sessions.

```text
User
 ↓
Security Settings
 ↓
Active Sessions
 ↓
Revoke
 ↓
Session Invalid
```

Revoking a session must prevent further authenticated access.

---

## 16. API Token Architecture

API tokens should be scoped.

Example:

```text
Token
├── Owner
├── Server
├── Permissions
├── Created
├── Expires
└── Status
```

Example scopes:

```text
profiles:read
profiles:write
agents:read
agents:run
tasks:read
tasks:write
server:read
server:admin
```

Highly privileged scopes should require explicit confirmation when created.

---

## 17. Token Storage

Tokens must not be stored in:

* Plain-text configuration files
* Browser local storage where avoidable
* Shell history
* Logs
* Error messages
* Source code

Preferred storage:

```text
Desktop → OS Secure Credential Store
CLI     → OS Secure Credential Store
Server  → Protected Secret Store
Cloud   → Encrypted Secret Storage
```

---

## 18. Password Handling

If Keres manages passwords directly, passwords must never be stored in plaintext.

Authentication systems should use established password hashing mechanisms rather than custom cryptography.

Keres should avoid implementing its own authentication cryptographic primitives.

---

## 19. Multi-Factor Authentication

Keres Cloud should support multi-factor authentication where appropriate.

Possible mechanisms include:

* Authenticator applications
* Passkeys
* Hardware security keys
* Recovery mechanisms

MFA should be enforced for privileged organizational accounts where appropriate.

---

## 20. Passkeys

Passkeys should be supported where practical for modern user authentication.

Benefits include:

* Reduced password dependence
* Phishing resistance
* Device-backed credentials
* Improved PWA experience

Passkey implementation should use platform-standard authentication mechanisms.

---

## 21. Authorization Boundary

After authentication:

```text
Authentication
      ↓
Identity
      ↓
Authorization
      ↓
Resource
```

Example:

```text
User A
 ↓
Authenticated
 ↓
Can access Profile X
 ↓
Cannot access Profile Y
```

Authentication alone must never grant resource access.

---

## 22. Profile Authentication vs Keres Authentication

These are different systems.

### Keres Authentication

Controls access to Keres itself.

```text
User → Keres
```

### Website Authentication

Controls access to websites inside a Keres Profile.

```text
Profile → Website
```

Keres must not confuse the two.

A user logging into Keres must not automatically expose website credentials.

---

## 23. Agent Authentication

Agents execute under an explicitly defined identity and permission context.

```text
User
 ↓
Agent
 ↓
Permission Policy
 ↓
Profile
 ↓
Website
```

An agent must not automatically inherit every permission of the human who created it.

---

## 24. Agent Credentials

Agents may require access to:

* AI provider credentials
* Website sessions
* Connector credentials
* API credentials

These credentials must be scoped and isolated.

```text
Agent
├── Allowed AI Provider
├── Allowed Profile
├── Allowed Connectors
└── Allowed Actions
```

---

## 25. Human Approval

Authentication must remain active during human approval workflows.

```text
Agent
 ↓
Approval Required
 ↓
PWA Notification
 ↓
User Authentication Check
 ↓
Approve / Reject
 ↓
Agent Continues
```

A stale or revoked session must not be allowed to approve an action.

---

## 26. Cloud Authentication Flow

```text
User
 ↓
Keres PWA / Desktop / CLI
 ↓
Cloud Authentication
 ↓
User Session
 ↓
Cloud Authorization
 ↓
Registered Server
 ↓
Server Authorization
 ↓
Keres Core
```

There may therefore be two authorization boundaries:

```text
Cloud Authorization
        ↓
Server Authorization
```

Neither should be skipped.

---

## 27. Server-to-Cloud Authentication

Servers should authenticate to Keres Cloud using server-specific credentials.

```text
Server
 ↓
Server Identity
 ↓
Secure Authentication
 ↓
Cloud
```

Server credentials must be:

* Unique
* Revocable
* Rotatable
* Protected

---

## 28. Local Network Authentication

LAN access must not automatically imply authorization.

```text
LAN Device
    ↓
Authentication
    ↓
Authorization
    ↓
Keres Server
```

This prevents an untrusted device on the same network from controlling Keres.

---

## 29. Authentication Events

Important events must be auditable.

Examples:

```text
UserAuthenticated
UserAuthenticationFailed
SessionCreated
SessionRevoked
DevicePaired
DeviceRevoked
TokenCreated
TokenRevoked
ServerRegistered
ServerRevoked
MfaEnabled
MfaDisabled
```

Sensitive credentials must never be included in audit records.

---

## 30. Brute-Force Protection

Remote authentication must include appropriate protections such as:

* Rate limiting
* Temporary lockouts where appropriate
* Progressive delays
* Suspicious activity detection
* Credential abuse monitoring

Protection mechanisms must avoid creating trivial denial-of-service attacks against legitimate users.

---

## 31. Credential Rotation

Keres should support credential rotation for:

* API tokens
* Server credentials
* Connector credentials
* Cloud credentials

Rotation should allow controlled replacement without unnecessary downtime.

---

## 32. Logout

Logout should invalidate the appropriate user session.

For remote systems:

```text
Logout
 ↓
Session Revoked
 ↓
Refresh / Access Credentials Invalid
```

Local browser website sessions inside profiles must not automatically be deleted merely because the user logs out of Keres.

---

## 33. Recovery

Account recovery must be separated from normal authentication.

Recovery mechanisms must not expose:

* Browser credentials
* Profile secrets
* Agent credentials
* API tokens

Recovery should restore access to the Keres account without revealing unrelated secrets.

---

## 34. Security Boundaries

```text
                    User Identity
                         │
                  Authentication
                         │
                    User Session
                         │
                   Authorization
                         │
              ┌──────────┼──────────┐
              ↓          ↓          ↓
           Profile     Agent      Server
           Access      Access     Access
              │          │          │
              └──────────┼──────────┘
                         ↓
                     Keres Core
```

Each boundary must independently validate authorization.

---

## 35. Non-Goals

The authentication system must not:

* Store website passwords unnecessarily
* Expose profile credentials to the Cloud Control Plane
* Treat LAN access as authentication
* Share one credential across all devices
* Use one global API token for every operation
* Implement custom cryptographic primitives unnecessarily
* Make Keres Cloud mandatory for local-only operation

---

## 36. Architectural Rule

**Keres authentication establishes identity; authorization establishes permission; profile credentials remain isolated from Keres identity credentials.**

```text
                    Keres Identity
                         │
                  Authentication
                         ↓
                    User / Device
                         │
                   Authorization
                         ↓
              ┌──────────┼──────────┐
              ↓          ↓          ↓
           Profiles    Agents     Servers
              │          │          │
              └──────────┼──────────┘
                         ↓
                     Keres Core
```
