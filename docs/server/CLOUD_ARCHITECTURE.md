````markdown
# CLOUD_ARCHITECTURE.md

**Project:** Keres  
**Status:** Planning

---

## 1. Purpose

Keres Cloud provides remote infrastructure for running, managing, and monitoring Keres Server deployments.

It supports:

- Cloud-hosted Keres instances
- Remote agents
- Persistent browser profiles
- Scheduled tasks
- PWA access
- CLI/API access
- Notifications
- Profile deployment
- Multi-user environments

Keres Cloud must not require the Keres Desktop application.

---

## 2. Architecture

```text
                         Keres Cloud
                              │
                ┌─────────────┴─────────────┐
                │                           │
          Control Plane                Runtime Plane
                │                           │
        ┌───────┼────────┐          ┌───────┼────────┐
        ↓       ↓        ↓          ↓       ↓        ↓
     Accounts  API    Management  Servers  Profiles Agents
        │       │        │          │       │        │
        └───────┴────────┴──────────┴───────┴────────┘
                              │
                         Keres PWA
                              │
                            User
````

---

## 3. Control Plane

The Control Plane manages cloud-level resources.

Responsibilities include:

* User accounts
* Organizations
* Server registration
* Authentication
* Authorization
* Server discovery
* Deployment management
* Subscription/entitlement state
* Remote configuration
* Notifications
* Cloud metadata

The Control Plane must not directly execute browser automation.

---

## 4. Runtime Plane

The Runtime Plane contains actual Keres workloads.

```text
Keres Runtime
├── Keres Core
├── Browser Engines
├── Profiles
├── Sessions
├── Agents
├── Tasks
├── Scheduler
└── Local Storage
```

Browser execution remains inside the Runtime Plane.

---

## 5. Desktop-to-Cloud Flow

A user may create and test a profile locally.

```text
Keres Desktop
      ↓
Create Profile
      ↓
Configure / Test
      ↓
Export / Deploy
      ↓
Keres Cloud
      ↓
Keres Server
      ↓
Profile Available
```

The desktop application must never require users to manually reconstruct a profile on the cloud.

---

## 6. Profile Deployment

```text
Desktop Profile
      ↓
.kprofile
      ↓
Encrypted Transfer
      ↓
Cloud Validation
      ↓
Compatibility Check
      ↓
Migration if required
      ↓
Cloud Profile
```

Profile deployment must preserve supported portable state while identifying platform-bound state that cannot be transferred.

---

## 7. Server Model

Keres Cloud should support multiple deployment models.

### Dedicated Server

```text
User
 ↓
Keres Server
```

### Multiple Servers

```text
                 Keres Cloud
                     │
          ┌──────────┼──────────┐
          ↓          ↓          ↓
       Server A   Server B   Server C
```

A user may manage multiple Keres Servers from one account.

---

## 8. Server Registration

A Keres Server can securely register with Keres Cloud.

```text
Keres Server
     ↓
Registration
     ↓
Authentication
     ↓
Server Identity
     ↓
Cloud Management
```

Each server receives a unique identity.

Server credentials must be revocable.

---

## 9. Remote Management

Authorized users may:

* View server status
* View resource usage
* Deploy profiles
* Start/stop agents
* Manage tasks
* Manage schedules
* Review execution history
* Receive notifications
* Perform approved administrative operations

Commands must pass through authentication and authorization.

---

## 10. PWA Architecture

The PWA connects to Keres Cloud and, where authorized, to registered Keres Servers.

```text
                    Keres PWA
                        │
                 Keres Cloud API
                        │
               ┌────────┴────────┐
               ↓                 ↓
          Server A           Server B
               │                 │
             Agents            Agents
```

The PWA is a control and monitoring interface, not the browser runtime.

---

## 11. CLI Architecture

The CLI may operate:

### Locally

```text
CLI
 ↓
Local Keres Core
```

### Directly Against a Server

```text
CLI
 ↓
Authenticated API
 ↓
Keres Server
```

### Through Cloud Management

```text
CLI
 ↓
Keres Cloud
 ↓
Registered Server
```

The CLI must clearly identify the target environment.

---

## 12. Cloud API

The Cloud API manages cloud-level resources such as:

* Accounts
* Organizations
* Servers
* Deployments
* Notifications
* Remote access
* Entitlements
* Server metadata

Browser automation APIs remain part of Keres Server rather than the Cloud Control Plane.

---

## 13. Communication

Cloud communication should use secure, authenticated channels.

```text
PWA ───────────────→ Cloud
CLI ───────────────→ Cloud
Desktop ───────────→ Cloud
Server ────────────→ Cloud
```

Server-to-cloud communication should preferably use outbound connections so servers do not need unnecessary public inbound ports.

---

## 14. Events

Keres Servers publish relevant events to the cloud.

Examples:

```text
AgentStarted
AgentCompleted
AgentFailed
ApprovalRequired
TaskCompleted
TaskFailed
ServerOffline
ResourceWarning
```

The cloud can route these events to:

* PWA notifications
* Email
* Other configured connectors

---

## 15. Notification Flow

```text
Agent
  ↓
Task Event
  ↓
Keres Server
  ↓
Cloud Event Channel
  ↓
Notification Router
  ↓
PWA / External Connector
```

The server must continue operating if the cloud notification service is temporarily unavailable.

Events requiring persistence should be queued locally.

---

## 16. Offline Server Operation

A Keres Server must remain functional when temporarily disconnected from Keres Cloud.

It should continue:

* Running existing agents
* Executing scheduled tasks
* Managing profiles
* Storing results
* Recording audit events

When connectivity returns:

```text
Server
  ↓
Reconnect
  ↓
Authenticate
  ↓
Synchronize pending events
  ↓
Resume normal cloud communication
```

---

## 17. Multi-Tenant Isolation

When Keres Cloud supports multiple organizations:

```text
Organization A
├── Users
├── Servers
├── Profiles
└── Agents

Organization B
├── Users
├── Servers
├── Profiles
└── Agents
```

Tenant data must remain isolated.

Cross-organization access must never occur without explicit authorization.

---

## 18. Secrets

Sensitive information must be protected separately from ordinary metadata.

Examples:

* Browser credentials
* API keys
* Connector credentials
* Server credentials
* Authentication tokens

Secrets must use encrypted storage and must never be returned through ordinary management APIs.

---

## 19. Scaling

The cloud architecture should allow independent scaling of:

```text
API
Authentication
Notifications
Event Processing
Server Management
Storage
```

Browser execution scales through Keres Server resources rather than requiring the Cloud Control Plane to run browsers directly.

---

## 20. Reliability

Cloud services must tolerate:

* Server disconnection
* Network interruption
* API failures
* Notification failures
* Server restarts
* Duplicate events
* Delayed events

Operations that may be retried must be designed to be idempotent where possible.

---

## 21. Cloud Does Not Own Browser State

The Cloud Control Plane should primarily store metadata and encrypted cloud-managed state.

Actual browser runtime state remains with the Keres Server unless explicitly backed up or synchronized.

```text
Cloud
├── Server metadata
├── User metadata
├── Task metadata
└── Cloud-managed secrets

Keres Server
├── Browser profiles
├── Sessions
├── Browser state
├── Agent runtime
└── Local execution state
```

---

## 22. Deployment

Keres Cloud may eventually support:

* Managed Keres Servers
* User-owned VPS
* Dedicated infrastructure
* Enterprise private deployments

The same Keres Core should operate across these environments.

---

## 23. Security Boundary

```text
User
 ↓
PWA / CLI / Desktop
 ↓
Cloud Authentication
 ↓
Authorization
 ↓
Registered Keres Server
 ↓
Keres Core
 ↓
Profile / Agent / Browser
```

No cloud client should directly access browser processes or profile storage.

---

## 24. Non-Goals

Keres Cloud must not:

* Replace Keres Core
* Directly control browser processes
* Require every Keres installation to use the cloud
* Require constant internet connectivity for local/server operation
* Store sensitive browser state unnecessarily
* Make cloud connectivity mandatory for offline deployments

---

## 25. Architectural Rule

**Keres Cloud is the management and communication layer around Keres Server, not the browser execution layer.**

```text
Keres Cloud
     │
     ├── Identity
     ├── Management
     ├── Events
     ├── Notifications
     └── Remote Access
             │
             ↓
       Keres Server
             │
             ├── Profiles
             ├── Agents
             ├── Tasks
             └── Browsers
```
