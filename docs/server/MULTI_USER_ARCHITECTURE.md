````markdown
# MULTI_USER_ARCHITECTURE.md

**Project:** Keres  
**Status:** Partially Implemented — local primitives (Stage 18)

> **Stage 18 note (2026-08):** the organizational model, centralized
> ownership registry, role-based authorization (fail closed), policy
> engine, and local audit log are implemented as local primitives in
> `src-tauri/src/enterprise/` with a single provisioned personal
> organization/workspace/user. Real identities, remote clients, and
> multi-machine management arrive with Stages 29–36 and consume these
> contracts unchanged. As-built detail:
> `docs/architecture/ENTERPRISE_ARCHITECTURE.md`,
> `decisions/ADR-018-enterprise-foundation.md`.

---

## 1. Purpose

Keres Multi-User Architecture defines how multiple people can safely use the same Keres environment while maintaining isolation, ownership, permissions, and accountability.

It supports:

- Individual users
- Teams
- Organizations
- Shared workspaces
- Shared profiles
- Shared agents
- Shared tasks
- Shared servers
- Role-based access
- Resource-level permissions
- Auditability

Multi-user functionality must not compromise the isolation of profiles, credentials, browser sessions, or autonomous agents.

---

## 2. Core Model

The fundamental hierarchy is:

```text
Organization
    │
    ├── Users
    │
    ├── Workspaces
    │      │
    │      ├── Profiles
    │      ├── Agents
    │      ├── Tasks
    │      ├── Schedules
    │      └── Connectors
    │
    └── Servers
````

A user belongs to one or more organizations.

A workspace provides the primary boundary for shared Keres resources.

---

## 3. Architecture

```text
                         Organization
                              │
              ┌───────────────┼────────────────┐
              ↓               ↓                ↓
            Users         Workspaces         Servers
                              │
                    ┌─────────┼─────────┐
                    ↓         ↓         ↓
                 Profiles   Agents     Tasks
                    │         │         │
                    └─────────┼─────────┘
                              ↓
                         Keres Core
```

---

## 4. Core Principles

### Isolation

Users must only access resources they are authorized to access.

### Explicit Sharing

Resources are private by default unless explicitly shared.

### Least Privilege

Users receive only the permissions required for their role.

### Ownership

Every managed resource has a clear owner.

### Organization Boundaries

Resources belonging to one organization must not leak into another organization.

### Auditability

Important actions must identify the user or service that performed them.

### Agent Safety

Autonomous agents must not automatically inherit unrestricted organizational permissions.

---

## 5. Organization

An organization is the highest logical tenant boundary.

Example:

```text
Acme Agency
├── Users
├── Workspaces
├── Servers
├── Profiles
└── Agents
```

Organization data must remain isolated from other organizations.

---

## 6. Users

A user represents an authenticated human identity.

Example:

```text
User
├── Identity
├── Devices
├── Sessions
├── Organization memberships
└── Permissions
```

A user may belong to multiple organizations.

---

## 7. Organization Membership

Membership connects a user to an organization.

```text
User
  ↓
Membership
  ↓
Organization
```

Membership contains:

```text
Membership
├── User
├── Organization
├── Role
├── Status
├── Created
└── Permissions
```

A user may have different roles in different organizations.

---

## 8. Roles

Keres should support role-based access control.

Initial roles may include:

```text
Owner
Administrator
Manager
Operator
Developer
Viewer
```

Roles should represent common responsibilities rather than exposing every internal permission as a UI option.

---

## 9. Example Roles

### Owner

Can:

* Manage organization
* Manage administrators
* Manage billing/entitlements where applicable
* Manage all resources
* Delete organization

### Administrator

Can:

* Manage users
* Manage workspaces
* Manage servers
* Manage profiles
* Manage agents
* Manage policies

### Manager

Can:

* Manage assigned workspaces
* Manage profiles
* Manage agents
* Manage tasks
* Review execution history

### Operator

Can:

* Run assigned tasks
* Monitor agents
* Manage permitted profiles
* Respond to approvals

### Developer

Can:

* Access APIs
* Manage API credentials
* Develop integrations
* Access permitted technical resources

### Viewer

Can:

* View permitted resources
* View task results
* View status
* Cannot execute privileged actions

---

## 10. Workspace

A workspace is the primary collaborative boundary.

```text
Workspace
├── Members
├── Profiles
├── Agents
├── Tasks
├── Schedules
├── Connectors
└── Activity
```

Example:

```text
Acme Agency
│
├── Sales Workspace
│   ├── Sales profiles
│   ├── Sales agents
│   └── Sales tasks
│
└── Support Workspace
    ├── Support profiles
    ├── Support agents
    └── Support tasks
```

---

## 11. Resource Ownership

Every resource must have an owner or owning workspace.

```text
Profile
├── Organization
├── Workspace
└── Owner
```

Resources should not exist without a clearly defined ownership boundary.

---

## 12. Resource Visibility

Resources should support visibility levels such as:

```text
Private
Workspace
Organization
```

### Private

Only explicitly authorized users can access the resource.

### Workspace

Members of the workspace may access the resource according to their permissions.

### Organization

The resource may be shared across authorized workspaces/users according to policy.

Private should be the default for sensitive resources.

---

## 13. Resource Permissions

Permissions should be applied at the resource level where necessary.

Example:

```text
Profile: Client A

Alice → Owner
Bob   → Operator
John  → Viewer
```

This allows collaboration without granting everyone administrative access.

---

## 14. Permission Structure

Permissions should follow:

```text
Organization
    ↓
Workspace
    ↓
Resource
    ↓
Action
```

Example:

```text
User
 ↓
Sales Workspace
 ↓
Client A Profile
 ↓
profile:start
```

A user must satisfy every relevant authorization boundary.

---

## 15. Agents

Agents are workspace resources.

```text
Workspace
   ↓
Agent
   ├── Profile
   ├── Task permissions
   ├── Tool permissions
   └── Connector permissions
```

An agent must have an explicit permission policy.

---

## 16. Agent Identity

An agent is not a human user.

```text
Human Identity
      │
      ↓
Creates / Controls
      │
      ↓
Agent Identity
      │
      ↓
Agent Permissions
```

Actions performed by an agent must be attributable to both:

* The agent
* The initiating or owning user/context

---

## 17. Agent Permission Isolation

An agent must not automatically receive all permissions of its creator.

Example:

```text
User:
  Can manage 20 profiles

Agent:
  Can operate Profile A only
  Can send routine messages
  Cannot modify profile settings
  Cannot access Profile B
```

This prevents accidental privilege escalation.

---

## 18. Tasks

Tasks belong to a workspace and may reference an agent and profile.

```text
Workspace
   ↓
Task
   ├── Agent
   ├── Profile
   ├── Schedule
   ├── Permissions
   └── Output
```

A user must have permission to operate every resource referenced by the task.

---

## 19. Schedules

Schedules inherit the authorization boundary of their associated task.

```text
Workspace
   ↓
Task
   ↓
Schedule
```

A user cannot create a schedule that grants an agent access to resources the user cannot access.

---

## 20. Profiles

Profiles are sensitive resources.

They may contain:

* Cookies
* Local storage
* Website sessions
* Extensions
* Browser configuration
* Network configuration
* Other persistent state

Therefore profile access must be more restrictive than ordinary metadata access.

---

## 21. Profile Permissions

Example:

```text
Profile Permissions

profile:view
profile:start
profile:stop
profile:edit
profile:export
profile:import
profile:delete
profile:manage_credentials
```

Highly sensitive permissions should be restricted to trusted roles.

---

## 22. Profile Sharing

Sharing a profile must not automatically share its underlying credentials with the recipient.

Example:

```text
Alice shares Profile A with Bob
        ↓
Bob can operate Profile A
        ↓
Bob does not automatically receive
raw credential access
```

Keres should prefer controlled session access over exposing secret material.

---

## 23. Servers

Servers may belong to an organization.

```text
Organization
     ↓
Server
     ├── Workspaces
     ├── Profiles
     ├── Agents
     └── Tasks
```

Server administration must be separated from ordinary profile operation.

---

## 24. Server Roles

A user may have:

```text
Server:
  Administrator
  Operator
  Viewer
```

A user who can operate a profile does not necessarily need permission to administer the underlying server.

---

## 25. API Access

API credentials must belong to a user, organization, or service identity according to their purpose.

Example:

```text
API Credential
├── Owner
├── Scope
├── Workspace
├── Created
├── Expiration
└── Status
```

API credentials should never receive broader permissions than necessary.

---

## 26. Service Identities

Keres may support non-human service identities for automation.

```text
Organization
     ↓
Service Identity
     ↓
API Credential
     ↓
Allowed Resources
```

Example:

```text
CI/CD Service
 ├── Read profiles
 ├── Deploy profiles
 └── Cannot access website credentials
```

Service identities must be independently auditable.

---

## 27. Human Approval

Approval requests must be associated with:

```text
Organization
Workspace
Task
Agent
Profile
User
```

Example:

```text
Agent
 ↓
Needs Approval
 ↓
Workspace
 ↓
Authorized User
 ↓
Approve / Reject
```

Only users with appropriate permission may approve an action.

---

## 28. Multi-User Agent Monitoring

Users should see only agents they are authorized to monitor.

Example:

```text
Alice
 └── Sales Workspace
      ├── Sales Agent A
      └── Sales Agent B

Bob
 └── Support Workspace
      └── Support Agent A
```

Alice should not automatically see Bob's agent activity.

---

## 29. Notifications

Notifications must respect authorization boundaries.

```text
Agent Event
    ↓
Workspace
    ↓
Authorized Recipients
    ↓
PWA / Connector
```

A notification must never reveal information to a user who cannot access the underlying event.

---

## 30. Audit Trail

Every important action should record:

```text
Actor
Organization
Workspace
Resource
Action
Timestamp
Result
Source
```

Example:

```text
User: Alice
Workspace: Sales
Resource: Client A
Action: Started Profile
Result: Success
Source: PWA
```

Agent actions should identify the agent and originating context.

---

## 31. Organization Isolation

At every request:

```text
Request
  ↓
Authenticated Identity
  ↓
Organization Membership
  ↓
Workspace Membership
  ↓
Resource Permission
  ↓
Action
```

The server must never rely solely on client-provided organization or workspace identifiers.

---

## 32. Cross-Organization Access

Cross-organization access is denied by default.

If future functionality requires controlled sharing, it must use an explicit mechanism such as:

```text
Organization A
      ↓
Explicit Resource Share
      ↓
Organization B
```

The receiving organization must receive only the permissions explicitly granted.

---

## 33. Organization Removal

When a user leaves an organization:

```text
Remove Membership
       ↓
Revoke Sessions
       ↓
Revoke Organization Credentials
       ↓
Remove Resource Access
       ↓
Preserve Audit Records
```

Owned resources must be transferred or handled according to organization policy rather than silently deleted.

---

## 34. User Removal

Removing a user must revoke:

* Active sessions
* Device access
* API credentials
* Workspace permissions
* Server permissions
* Agent control permissions

Existing audit records should remain intact.

---

## 35. Concurrent Access

Multiple authorized users may interact with the same resource.

Keres must handle conflicts explicitly.

Example:

```text
Alice editing Profile
       │
       └── Bob attempts destructive change
```

The system should use appropriate locking, versioning, or conflict detection rather than silently overwriting state.

---

## 36. Agent Concurrency

Two users must not unintentionally start conflicting executions against the same profile.

Example:

```text
Alice → Start Agent A
Bob   → Start Agent B
             │
             ↓
        Same Profile
```

Keres should detect resource conflicts and apply a defined execution policy.

Possible policies:

```text
Queue
Reject
Share Session where supported
Require Approval
```

---

## 37. Data Isolation

Tenant-sensitive data must be isolated at the storage layer.

```text
Organization A
 └── Data A

Organization B
 └── Data B
```

Application-level filtering alone should not be considered sufficient protection for highly sensitive resources.

---

## 38. Cloud and Self-Hosted Environments

The same multi-user model should work in:

```text
Keres Cloud
Keres Server
Enterprise Private Deployment
LAN Deployment
```

Self-hosted deployments may choose different identity providers while preserving the Core authorization model.

---

## 39. Local Single-User Mode

Keres Desktop should remain simple for individual users.

A local installation may effectively operate as:

```text
Local User
    ↓
Personal Workspace
    ↓
Profiles / Agents / Tasks
```

The multi-user architecture should not force unnecessary organizational configuration on a single-user installation.

---

## 40. Enterprise Extension

Future enterprise capabilities may include:

* SSO
* Directory synchronization
* Group-based permissions
* Enterprise identity providers
* Centralized audit
* Organization policies
* Device management
* Approval policies

These must extend the existing authorization model rather than replace it.

---

## 41. Security Rules

Keres must enforce:

1. Authentication before protected access.
2. Organization membership before organization resources.
3. Workspace membership before workspace resources.
4. Resource permissions before resource actions.
5. Agent permissions independently from human permissions.
6. Server permissions independently from profile permissions.
7. Explicit sharing across organizational boundaries.
8. Auditability of privileged actions.

---

## 42. Non-Goals

Multi-user architecture must not:

* Make every resource public inside an organization
* Give agents human-level permissions automatically
* Expose browser credentials when sharing profiles
* Allow LAN access to bypass authorization
* Treat workspace membership as unlimited access
* Mix data between organizations
* Require multi-user configuration for simple local installations

---

## 43. Architectural Rule

**Keres multi-user access is based on Organization → Workspace → Resource → Action authorization.**

```text
                         Organization
                              │
                          Membership
                              │
                           Workspace
                              │
                    ┌─────────┼─────────┐
                    ↓         ↓         ↓
                 Profile    Agent      Task
                    │         │         │
                    └─────────┼─────────┘
                              ↓
                           Action
                              ↓
                         Keres Core
```

**No user, agent, API client, or server may bypass this authorization chain.**

```
```
