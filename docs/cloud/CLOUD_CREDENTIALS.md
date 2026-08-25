Keres — Cloud Credentials Architecture

Version: 1.0
Status: Architecture
Date: August 2026

---

1. Purpose

"CLOUD_CREDENTIALS.md" defines how Keres handles credentials used to connect to user-owned cloud and infrastructure provider accounts.

The goal is to make cloud deployment simple without making Keres responsible for infrastructure ownership or infrastructure billing.

The user should be able to:

Choose Provider
      ↓
Connect Provider Account
      ↓
Authorize Keres
      ↓
Choose Server
      ↓
Deploy

The user should not need to:

- SSH into a server
- manually install Keres
- copy API credentials into configuration files
- edit environment variables
- manage deployment scripts
- understand provider APIs
- give Keres unrestricted access to unrelated infrastructure

---

2. Core Principle

«Keres manages the connection to a user's provider account, not the provider account itself.»

The infrastructure remains owned and billed by the provider.

User
  ↓
Provider Account
  ↓
Provider Infrastructure
  ↓
Keres Runtime

Keres is the orchestration and execution layer.

It is not:

- a cloud provider
- an infrastructure merchant
- a payment processor for infrastructure
- a custodian of provider accounts

---

3. Credential Ownership

Cloud credentials originate from the user or provider.

Keres must never generate ownership credentials on behalf of the provider.

Examples include:

API tokens
OAuth grants
Scoped access tokens
Service credentials
Provider application credentials

The provider remains the authority that issues and revokes them.

---

4. Credential Flow

The preferred architecture is:

User
 ↓
Keres
 ↓
Connect Provider
 ↓
Provider Authentication
 ↓
Provider Authorization
 ↓
Credential / OAuth Grant
 ↓
Keres Credential Vault
 ↓
Provider Adapter
 ↓
Provider API

Keres should never ask the user to paste credentials into arbitrary text fields when a secure provider authorization mechanism exists.

---

5. Preferred Authentication Methods

Keres should prefer authentication methods in this order:

1. OAuth / provider authorization
2. Scoped API token
3. Short-lived credential
4. Service account
5. Long-lived API credential
6. Manual credential entry

The safest available mechanism should be selected based on provider capabilities.

---

6. OAuth

When a provider supports OAuth, Keres should prefer OAuth.

Example:

Keres
 ↓
Connect Provider
 ↓
Provider Login
 ↓
User Authentication
 ↓
Permission Consent
 ↓
Provider Redirect
 ↓
Keres
 ↓
Connection Established

The user's provider password must never pass through Keres.

---

7. OAuth Permissions

Keres should request only the scopes required by the selected workflow.

Example:

Read account
Read servers
Create servers
Manage servers

Avoid requesting:

Full account access
Billing administration
Account deletion
Unrelated resources

unless the provider requires such permissions and the feature genuinely needs them.

---

8. Scoped API Tokens

When OAuth is unavailable, Keres should support provider tokens where the provider supports scoped permissions.

Example:

server.read
server.create
server.delete
server.network
server.deploy

The exact scopes are provider-specific.

Keres normalizes their meaning through the provider adapter.

---

9. Least Privilege

Keres follows:

«The credential should have only the permissions necessary to perform the requested Keres workflow.»

For example, a deployment credential should not automatically receive:

billing.write
account.delete
organization.admin
user.manage

unless required by the provider's architecture.

---

10. Credential Classes

Keres should distinguish between credential types.

Provider Connection Credential
Server Access Credential
Deployment Credential
Application Secret
Runtime Secret
User Credential

These must not be treated as interchangeable.

---

11. Provider Connection Credential

This credential allows Keres to communicate with the user's provider account.

Conceptually:

Provider Connection
 ├── provider_id
 ├── account_id
 ├── credential_reference
 ├── scopes
 ├── status
 └── expiration

The actual secret must never be stored in ordinary application metadata.

---

12. Credential References

Application objects should reference credentials indirectly.

Bad:

{
  "provider": "example",
  "api_token": "secret-token"
}

Preferred:

{
  "provider": "example",
  "credential_ref": "cred_123"
}

The secret belongs in secure credential storage.

---

13. Credential Storage

Credentials must be stored using a secure secret-storage mechanism.

Desktop environments should use the operating system's secure credential facilities where practical.

Examples include:

Windows Credential Manager
macOS Keychain
Linux Secret Service / Secret Store

The exact implementation belongs to the platform security layer.

---

14. Server-Side Credential Storage

For Keres Server or Cloud deployments, credentials must be stored using a dedicated secret-management mechanism.

Possible implementations include:

Encrypted secret store
Operating-system secret store
Managed cloud secret manager
Dedicated secrets service

The server database should store references and metadata rather than plaintext provider credentials.

---

15. Encryption

Credentials must be encrypted at rest when stored outside a platform-managed secure credential facility.

Conceptually:

Provider Credential
       ↓
Encryption
       ↓
Secret Store

Encryption keys must not be stored beside encrypted credentials in plaintext.

---

16. Credential Encryption Keys

Key management must be separated from credential data.

Bad:

Database
 ├── encrypted_secret
 └── encryption_key

Preferred:

Application
      ↓
Key Management
      ↓
Encryption / Decryption
      ↓
Secret Store

Production deployments should use an appropriate external or platform-backed key-management mechanism where available.

---

17. Credential Access

Credentials should only be decrypted at the moment they are required.

Preferred flow:

Provider Operation
      ↓
Permission Check
      ↓
Credential Resolver
      ↓
Secure Secret Store
      ↓
Provider Adapter
      ↓
Provider API

Credentials should not remain in application memory longer than necessary.

---

18. Credential Exposure

Credentials must never appear in:

- UI logs
- application logs
- audit logs
- task results
- agent memory
- screenshots
- error messages
- telemetry
- analytics
- crash reports

Example:

BAD

Authorization failed for token:
sk_live_xxxxxxxxx

Preferred:

Provider authorization failed.

Reconnect the provider account and try again.

---

19. Log Redaction

Any provider response that could contain credentials must pass through redaction before entering logs.

Potential sensitive patterns include:

Authorization headers
Bearer tokens
API keys
OAuth tokens
Secret keys
Private keys
Passwords
Cookies
Session tokens

Redaction must occur before persistence.

---

20. Agent Access

Agents must not receive raw cloud credentials.

An agent should request a capability:

Create cloud server

not:

Give me the provider API token.

Architecture:

Agent
 ↓
Permission Engine
 ↓
Cloud Capability
 ↓
Credential Resolver
 ↓
Provider Adapter
 ↓
Provider API

The credential remains an infrastructure concern.

---

21. Agent Permission Example

An agent may have:

✓ provider.read
✓ server.create
✓ server.read
✗ server.delete
✗ billing.manage
✗ account.manage

The agent never sees the underlying token.

---

22. Human Approval

High-impact credential-backed actions may require human approval.

Example:

Agent requests:

Create a new cloud server
Estimated provider cost:
$X/month

[ Approve ] [ Deny ]

After approval:

Agent
 ↓
Permission Engine
 ↓
Credential Resolver
 ↓
Provider

The credential remains invisible to the user and agent.

---

23. Credential Lifecycle

Every provider connection should have a lifecycle.

DISCOVERED
    ↓
CONNECTING
    ↓
AUTHORIZED
    ↓
ACTIVE
    ↓
EXPIRING
    ↓
EXPIRED
    ↓
REVOKED
    ↓
DISCONNECTED

Provider-specific states should be normalized into this model.

---

24. Credential Expiration

Short-lived credentials should be refreshed automatically when possible.

Credential
   ↓
Near expiration
   ↓
Refresh
   ↓
New credential
   ↓
Continue operation

If refresh is impossible:

Credential expired.

Reconnect your provider account to continue.

Keres should not silently fall back to weaker credentials.

---

25. OAuth Refresh Tokens

Refresh tokens are sensitive credentials and must receive the same protection as provider API keys.

They must:

- never appear in logs
- never be sent to agents
- never be included in task results
- be stored securely
- be revoked when the provider connection is removed

---

26. Provider Disconnect

When the user disconnects a provider:

User
 ↓
Disconnect Provider
 ↓
Stop new provider operations
 ↓
Revoke provider authorization where supported
 ↓
Delete local credential
 ↓
Mark connection disconnected

Existing provider infrastructure is not automatically deleted.

This is critical.

«Disconnecting Keres from a provider must not mean deleting the user's cloud servers.»

---

27. Provider Account Removal

Keres should distinguish:

Disconnect Provider

from:

Delete Provider Infrastructure

These are separate actions.

Example:

Disconnect

Keres will stop managing this provider connection.
Your provider servers will remain untouched.

---

28. Credential Revocation

When a credential is revoked by the provider:

Provider
 ↓
Credential invalid
 ↓
Keres detects authorization failure
 ↓
Connection → REAUTH_REQUIRED

The user should see:

Reconnect required

Your provider authorization is no longer valid.
Reconnect to continue managing this server.

---

29. Invalid Credentials

Provider authorization failures should not cause endless retries.

Example:

401 / Unauthorized
        ↓
Mark credential invalid
        ↓
Stop retry loop
        ↓
Request reauthorization

Repeatedly retrying an invalid credential can create provider rate limits or account-security problems.

---

30. Credential Rotation

Keres should support credential rotation where the provider supports it.

Preferred flow:

Create replacement credential
        ↓
Validate replacement
        ↓
Switch active credential
        ↓
Confirm provider access
        ↓
Revoke old credential

Never revoke the old credential before validating the replacement unless the provider requires that sequence.

---

31. Credential Rotation Failure

If the replacement credential fails validation:

Old credential
      ↓
Remain active
      ↓
Replacement rejected

This prevents unnecessary outages.

---

32. Multiple Provider Accounts

A user may connect multiple accounts from the same provider.

Example:

User
 ├── Provider A — Personal
 ├── Provider A — Business
 └── Provider B — Production

Each connection must have a unique internal identity.

provider_connection_id

must not be derived only from:

provider_id

---

33. Resource-to-Credential Binding

A Keres cloud resource should reference the provider connection that owns it.

Cloud Resource
 ├── provider_id
 ├── provider_connection_id
 └── provider_resource_id

This prevents accidental operations against the wrong provider account.

---

34. Credential Boundary

A credential belonging to one provider connection must never be usable by another provider connection.

Example:

Connection A
   ↓
Credential A
   ↓
Provider A

Connection B
   ↓
Credential B
   ↓
Provider B

No credential sharing should occur implicitly.

---

35. Cloud Sync

Cloud synchronization should not transfer provider credentials as ordinary synchronized state.

The following may synchronize:

Desired State
Profile Metadata
Agent Configuration
Task Configuration
Deployment Configuration
Provider Resource Metadata

The following should not be copied through ordinary sync:

Provider API Tokens
OAuth Refresh Tokens
Private Keys
Passwords
Provider Secrets

Instead, the destination environment must establish its own secure credential reference.

---

36. Desktop → Cloud

When a user pushes a Keres deployment from desktop:

Desktop
 ↓
Select Provider Connection
 ↓
Validate Credential
 ↓
Create Deployment Intent
 ↓
Provider API
 ↓
Server
 ↓
Keres Bootstrap
 ↓
Cloud Runtime

The cloud server does not need to receive the desktop's provider credential.

---

37. Credential Handoff

Keres should avoid transferring long-lived provider credentials between machines.

Preferred:

Desktop
 ↓
Provider API
 ↓
Cloud Server

Not:

Desktop
 ↓
Copy provider API key
 ↓
Cloud Server
 ↓
Cloud Server uses API key

The second model unnecessarily increases credential exposure.

---

38. Cloud Runtime Credentials

The cloud runtime may require credentials for:

- AI providers
- Connectors
- Notification services
- Browser services
- External APIs

These should be managed separately from infrastructure-provider credentials.

Example:

Infrastructure Credentials
        ≠
AI Credentials
        ≠
Connector Credentials
        ≠
User Credentials

---

39. Credential Namespaces

Keres should maintain logical namespaces.

credentials/
 ├── providers/
 ├── ai/
 ├── connectors/
 ├── browser/
 └── application/

A credential must belong to exactly one intended security domain.

---

40. Credential Metadata

Safe metadata may include:

credential_id
provider_id
account_id
credential_type
scopes
created_at
updated_at
expires_at
last_validated_at
status

Never store the secret itself in ordinary metadata.

---

41. Last Validation

Keres may record:

last_validated_at

This allows the UI to show:

Provider connected
Last checked 5 minutes ago

The timestamp is safe to expose.

The credential is not.

---

42. Credential Health

Provider connections may have:

HEALTHY
EXPIRING
EXPIRED
INVALID
REVOKED
REAUTH_REQUIRED
UNKNOWN

The UI should translate these into actionable language.

---

43. Credential Errors

Errors should be categorized.

AUTH_REQUIRED
AUTH_EXPIRED
AUTH_REVOKED
INSUFFICIENT_SCOPE
PROVIDER_UNAVAILABLE
RATE_LIMITED
INVALID_CREDENTIAL
ACCOUNT_RESTRICTED

Example:

Insufficient provider permissions.

This connection can view your servers but cannot create new ones.

Reconnect with infrastructure-management permissions.

---

44. Rate Limiting

Provider credentials must not be used to bypass provider rate limits.

Keres should respect:

Provider rate limits
Retry-After
API quotas
Concurrency limits

Provider operations should use controlled retry policies.

---

45. Credential Security and Caching

Credential values should not be placed in general-purpose caches.

Avoid:

Redis
SQLite
Browser localStorage
Frontend state
Task database
Agent memory

unless a specific security architecture explicitly protects them.

---

46. Frontend Boundary

The React frontend should never receive provider secrets unless absolutely unavoidable.

Preferred:

React
 ↓
Keres Backend
 ↓
Credential Store
 ↓
Provider Adapter

The frontend receives:

Connected
Expired
Requires Reauthentication
Insufficient Permissions

not the secret.

---

47. IPC Boundary

Desktop IPC commands must use credential references rather than raw credentials wherever possible.

Example:

deploy_cloud_resource(
    provider_connection_id,
    desired_state
)

not:

deploy_cloud_resource(
    api_key,
    secret,
    desired_state
)

---

48. API Boundary

Server APIs should similarly use authenticated identities and credential references.

Bad:

{
  "api_key": "..."
}

Preferred:

{
  "provider_connection_id": "pc_123"
}

The backend resolves the credential.

---

49. Backup

Provider credentials should not be included in ordinary Keres backups unless the backup system explicitly supports encrypted secret backup.

A profile backup should never unexpectedly contain infrastructure credentials.

---

50. Profile Portability

When a profile moves between machines:

Profile
 ↓
Portable Profile Package

provider credentials should not automatically move with it.

The destination environment must establish its own secure connection.

---

51. Disaster Recovery

Keres should distinguish between:

Recovering application state

and:

Recovering provider credentials

Application backups can restore:

Provider connection metadata

without restoring:

Provider secret

The user can then reauthorize the provider.

---

52. Cloud Deployment Recovery

If deployment fails after the provider server is created:

Provider Server
      ↓
Keres Deployment Failed

Keres must not assume that deleting the server is always safe.

The system should determine:

Was the resource created?
Was deployment started?
Is the server usable?
Is the desired state recoverable?

Then present an appropriate recovery action.

---

53. Payment Failure

Infrastructure payment failures remain provider-owned.

Flow:

Keres
 ↓
Provider API
 ↓
Create Server
 ↓
Provider
 ↓
Payment Check
 ↓
FAIL

Keres records:

deployment.status = BLOCKED
reason = PROVIDER_PAYMENT_REQUIRED

The credential remains intact if it is still valid.

The user can resolve payment with the provider and retry.

---

54. Authentication vs Payment

These must never be conflated.

Authentication failure:

Keres cannot access the provider account.

Payment failure:

Keres can access the provider account,
but the provider will not provision the requested resource.

These produce different recovery flows.

---

55. Permission Failure

Similarly:

Credential valid
        ↓
Requested scope missing
        ↓
INSUFFICIENT_SCOPE

The user should be told to reconnect or update permissions.

Do not tell them their credentials are invalid when they are simply insufficiently scoped.

---

56. Provider Account Suspension

If the provider account is suspended:

ACCOUNT_RESTRICTED

Keres should stop provisioning attempts and show:

Your provider account is restricted.

Resolve the issue with your provider before trying again.

Keres should not attempt to circumvent provider restrictions.

---

57. Security Events

Credential-related security events should be auditable.

Examples:

credential.created
credential.connected
credential.validated
credential.expired
credential.revoked
credential.rotated
credential.disconnected
credential.access_denied

Secrets must never be included in the events.

---

58. Audit Example

{
  "event": "credential.validated",
  "provider": "example",
  "provider_connection_id": "pc_123",
  "user_id": "user_456",
  "timestamp": "2026-08-24T10:00:00Z",
  "result": "success"
}

No credential value is recorded.

---

59. Provider Adapter Contract

The provider adapter should expose operations conceptually like:

authenticate()
validate_credentials()
get_account()
get_capabilities()
list_regions()
list_plans()
list_servers()
create_server()
get_server()
delete_server()
deploy()

The adapter obtains credentials through Keres's credential resolver.

It must not implement its own unrelated secret-storage system.

---

60. Credential Resolver

The credential resolver is the central boundary between Keres and secrets.

Provider Adapter
      ↓
Credential Resolver
      ↓
Secure Credential Store

The provider adapter should receive credentials only for the duration required to perform the provider operation.

---

61. No Credential Leakage Across Layers

Credentials must not cross unnecessary architectural boundaries.

Preferred:

Agent
  ✗ credential

Task
  ✗ credential

Scheduler
  ✗ credential

Output
  ✗ credential

Provider Adapter
  ✓ temporary credential access

---

62. Credential Access by Environment

Desktop

Use OS secure storage.

CLI

Use secure local credential storage or explicitly configured secret providers.

Server

Use a server-side secret manager.

Cloud

Prefer managed secret infrastructure where available.

The application contract remains the same.

---

63. Environment Independence

The credential architecture should not assume:

Windows

or:

Linux

or:

Cloud Provider X

The abstraction is:

Credential Store

with environment-specific implementations.

---

64. Testing

Credential handling must be tested for:

Functional

- OAuth
- API tokens
- expiration
- refresh
- revocation
- rotation
- disconnect
- reconnect

Security

- no plaintext persistence
- no log leakage
- no frontend leakage
- no agent leakage
- no backup leakage
- no cross-account leakage
- no cross-provider leakage

Failure

- invalid credential
- expired credential
- revoked credential
- insufficient scope
- provider unavailable
- rate limit
- account restriction

---

65. Test Secrets

Production credentials must never be used in automated tests.

Use:

Mock credentials
Provider sandbox accounts
Ephemeral credentials
Test provider adapters

Secrets in test environments must be isolated from production credentials.

---

66. Development Environment

Developers should not be required to place real provider credentials in source code.

Never commit:

.env
credentials.json
provider_keys.json
private_keys
OAuth secrets

Repository scanning should detect accidental secret commits.

---

67. Secret Detection

CI should scan for likely credential leaks.

Examples:

API key patterns
Bearer tokens
Private keys
Cloud credentials
OAuth secrets
Passwords

A detected secret should fail the relevant security check.

---

68. Credential Deletion

When a credential is deleted:

Credential reference
      ↓
Revoke where supported
      ↓
Delete secret
      ↓
Mark connection removed
      ↓
Audit event

Deletion must not remove provider resources unless the user explicitly requests that separate operation.

---

69. User Experience

The default experience should be extremely simple.

Example:

Cloud

No provider connected.

[ Connect a Provider ]

After connection:

Cloud

✓ Provider connected

Account
user@example.com

[ Deploy Keres ]

The user should not see API keys, tokens, scopes, or secret-store terminology during normal use.

---

70. Advanced Provider View

Advanced users may inspect:

Provider
Account
Authentication Method
Permissions
Credential Status
Last Validation
Expiration
Capabilities

Sensitive values remain hidden.

Example:

API Token
••••••••••••••91a2

Status
Connected

Permissions
Server management

Expires
Never

---

71. Reauthentication UX

When credentials expire:

Cloud

⚠ Reconnection required

Your provider authorization has expired.

[ Reconnect ]

The user should not be forced to manually remove and recreate the entire cloud configuration.

---

72. Deployment UX

The intended deployment experience is:

1. Choose provider
2. Connect account
3. Choose region
4. Choose server size
5. Review
6. Deploy

After deployment:

✓ Keres is running

Provider:
Example Provider

Server:
Balanced

Region:
Europe

Status:
Running

No SSH step should appear in the normal workflow.

---

73. Credential Security Principle

Keres should follow:

«Never expose a credential merely because an operation requires authentication.»

Authentication should happen behind the capability and provider boundaries.

---

74. Final Architecture

                    USER
                      │
                      ▼
                Keres UI / API
                      │
                      ▼
              Permission Engine
                      │
                      ▼
             Provider Connection
                      │
                      ▼
              Credential Resolver
                      │
                      ▼
              Secure Credential Store
                      │
                      ▼
               Provider Adapter
                      │
                      ▼
                Provider API
                      │
                      ▼
              User Infrastructure
                      │
                      ▼
                 Keres Runtime

Agents follow the same path:

Agent
 ↓
Task
 ↓
Permission Engine
 ↓
Provider Capability
 ↓
Credential Resolver
 ↓
Provider Adapter
 ↓
Provider

The agent never receives the credential.

---

75. Final Rules

Rule 1 — Provider Owns Credentials

Provider-issued credentials remain under provider authority.

Rule 2 — Keres Stores Secrets Securely

Never store provider credentials in ordinary application data.

Rule 3 — Least Privilege

Request only the permissions required.

Rule 4 — Agents Never See Provider Secrets

Agents operate through capabilities.

Rule 5 — Frontend Never Needs Raw Credentials

Keep secrets behind the backend/security boundary.

Rule 6 — Disconnect Is Not Delete

Disconnecting Keres must not delete provider infrastructure.

Rule 7 — Payment Belongs to Provider

Keres does not manage infrastructure billing.

Rule 8 — Credentials Are Not Portable State

Do not casually synchronize credentials between desktop, server, and cloud.

Rule 9 — Provider Credentials Are Not Profile Data

Profile portability must not leak infrastructure credentials.

Rule 10 — Authentication, Authorization, and Payment Are Different

Do not collapse these failure modes.

Rule 11 — No SSH Requirement

Normal users should never need SSH to deploy or operate Keres.

Rule 12 — Centralize Credential Resolution

Provider adapters should obtain secrets through the Keres credential boundary.

Rule 13 — Audit Without Secrets

Credential operations are auditable, but credential values never are.

Rule 14 — Fail Clearly

Users should understand whether the problem is:

Authentication
Permission
Payment
Capacity
Provider availability
Deployment

Rule 15 — Simple UX, Strong Security

The user should experience:

«Connect → Choose → Deploy»

while Keres handles the credential complexity securely underneath.