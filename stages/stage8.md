Stage 8 — Network Architecture

Keres Browser

---

1. Purpose

Stage 8 establishes the network architecture for Keres profiles.

The goal is to allow each browser profile to have an independent, predictable network environment while keeping networking implementation details behind Keres-owned abstractions.

This stage should support:

- Direct connections
- HTTP proxies
- HTTPS proxies
- SOCKS5 proxies
- Proxy authentication
- Per-profile network configuration
- Network testing
- DNS configuration
- Network state
- Network health
- Engine-specific network adapters
- Network isolation

The network layer must work consistently across Chromium and Gecko.

---

2. Core Principle

«The Profile owns the network configuration. The Runtime owns network execution. The Engine Adapter translates that configuration into engine-specific behavior.»

The rest of Keres should not need to know how Chromium or Gecko configures a proxy.

Profile
   │
   │ Network Configuration
   ▼
Network Manager
   │
   ▼
Runtime
   │
   ▼
Engine Adapter
   ├── Chromium
   └── Gecko

---

3. What Network Architecture Does NOT Own

Stage 8 should not become responsible for unrelated infrastructure.

It does not own:

- Cloud networking
- Server deployment
- Multi-user networking
- Remote API networking
- Connector networking
- Agent networking
- Notification delivery
- Cloud load balancing
- Infrastructure orchestration

Those belong to later stages.

Stage 8 is specifically about:

«The network environment of a browser profile.»

---

4. Network Model

Each profile should have a network configuration.

Conceptually:

Profile
│
├── Identity
├── Engine
├── Storage
├── Network
│   ├── Connection
│   ├── Proxy
│   ├── DNS
│   └── Network Policies
│
└── Runtime Settings

The network configuration should be persistent with the profile.

---

5. Network Configuration

A profile should support a simple configuration model.

Network

Connection

○ Direct
○ HTTP Proxy
○ HTTPS Proxy
○ SOCKS5 Proxy

The UI should not immediately expose technical fields.

For example, selecting:

HTTP Proxy

can reveal:

Host       [________________]
Port       [________________]
Username   [________________]
Password   [________________]

[ Test Connection ]

Advanced settings can be revealed progressively.

---

6. Network Configuration Schema

Conceptually:

NetworkConfig

connection_mode
proxy
dns
routing
timeouts
health_check

Example:

{
  "connection_mode": "proxy",
  "proxy": {
    "type": "http",
    "host": "proxy.example.com",
    "port": 8080,
    "authentication": {
      "type": "credentials"
    }
  }
}

The exact internal schema should remain implementation-owned rather than leaking into the UI.

---

7. Connection Modes

Keres should initially support:

Direct

Browser
   ↓
Internet

HTTP Proxy

Browser
   ↓
HTTP Proxy
   ↓
Internet

HTTPS Proxy

Browser
   ↓
HTTPS Proxy
   ↓
Internet

SOCKS5

Browser
   ↓
SOCKS5 Proxy
   ↓
Internet

The architecture should allow additional network providers later without changing the Profile API.

---

8. Proxy Abstraction

Keres should define a generic proxy abstraction.

Proxy
├── type
├── host
├── port
├── authentication
└── metadata

Supported proxy types should initially include:

HTTP
HTTPS
SOCKS5

The implementation must not assume that every engine supports these identically.

Engine adapters are responsible for translation.

---

9. Engine Adapter Boundary

The Network Manager should never contain Chromium-specific or Gecko-specific launch logic.

Instead:

Network Manager
       │
       ▼
Network Configuration
       │
       ▼
Engine Adapter
   ┌───┴────┐
   ▼        ▼
Chromium  Gecko

For example:

ChromiumNetworkAdapter
GeckoNetworkAdapter

Each adapter translates the common network model into the appropriate engine configuration.

---

10. Runtime Integration

Network configuration must be applied before the browser runtime becomes active.

Profile Selected
       ↓
Load Profile
       ↓
Load Network Configuration
       ↓
Validate Configuration
       ↓
Create Runtime Configuration
       ↓
Apply Network Settings
       ↓
Launch Engine
       ↓
Create Session

The browser should not briefly launch using the wrong network configuration.

---

11. Network State

Keres should maintain network state separately from network configuration.

Configuration answers:

«"What should this profile use?"»

State answers:

«"What is happening right now?"»

Example:

Network State

Status: Connected
Connection: SOCKS5
Proxy: proxy.example.com
Latency: 82 ms
Last Checked: 10:42 AM

Possible states:

Unknown
Checking
Connected
Degraded
Disconnected
Error

---

12. Network Testing

Profiles should provide a simple:

[ Test Network ]

action.

The test should verify the actual runtime/network path rather than merely checking whether the configuration fields are syntactically valid.

Conceptually:

Configuration
      ↓
Test Runtime
      ↓
Network Request
      ↓
Result

The result should be understandable to normal users.

For example:

✓ Connection working

Connection:
SOCKS5

Response:
82 ms

Instead of exposing raw socket errors by default.

---

13. Network Health

Keres should be able to determine whether the configured network environment is functioning.

Network health may include:

- Connection availability
- Proxy availability
- DNS resolution
- Request success
- Latency
- Timeout
- Authentication failure
- Connection failure

The system should distinguish between:

Configuration Error

and:

Network Failure

and:

Remote Website Failure

These are different problems and should produce different diagnostics.

---

14. DNS Architecture

DNS should be treated as part of the network abstraction rather than scattered across engine implementations.

The architecture should allow:

Default
Custom DNS
Engine-managed DNS
Proxy-managed DNS

However, Keres should avoid exposing DNS configuration to ordinary users unless there is a clear reason.

Default UX:

DNS

[ Automatic ▼ ]

Advanced users may access additional options.

---

15. Network Isolation

Each profile must maintain an explicit network boundary.

Conceptually:

Profile A
 └── Network A

Profile B
 └── Network B

Profile C
 └── Network C

One profile's network configuration must not accidentally affect another profile.

This includes:

- Proxy settings
- Authentication
- DNS settings
- Runtime environment
- Network state
- Connection lifecycle

---

16. Profile Switching

Switching profiles must never implicitly reuse the previous profile's network configuration.

Example:

Profile A
Proxy A
   ↓
Close

Profile B
Proxy B
   ↓
Launch

Not:

Profile A
Proxy A
   ↓
Profile B
   ↓
Accidentally inherits Proxy A

Network configuration must be explicitly associated with the profile.

---

17. Network Secrets

Proxy credentials must never be stored as ordinary plaintext profile configuration.

Conceptually:

Profile
   │
   ├── Network Configuration
   │
   └── Credential Reference
            ↓
       Secure Secret Store

The profile may contain:

credential_id

rather than:

username
password

Secrets should be retrieved only when required.

---

18. Credential Lifecycle

The network architecture should support:

Create Credential
       ↓
Secure Storage
       ↓
Profile Reference
       ↓
Runtime Launch
       ↓
Credential Retrieval
       ↓
Engine Configuration

When a credential is removed:

Credential Deleted
       ↓
Profile Reference Invalid
       ↓
Network Validation Fails

Keres should not silently fall back to another credential.

---

19. Proxy Authentication

The architecture should support authenticated proxies.

Possible authentication models:

None
Username / Password
Credential Reference

Future proxy authentication mechanisms should be introduced through the proxy abstraction rather than hard-coded into the Profile system.

---

20. Network Validation

Before launching a profile, Keres should validate the configuration.

Example:

Profile
   ↓
Network Validation
   ├── Valid → Continue
   └── Invalid → Explain

Validation should detect obvious problems such as:

- Invalid proxy address
- Invalid port
- Missing credentials
- Unsupported proxy type
- Missing required configuration
- Engine incompatibility

---

21. Fail-Safe Launch Behavior

If a profile explicitly requires a proxy and the proxy cannot be initialized, Keres should not silently launch the profile using a direct connection.

Preferred behavior:

Required Proxy
      ↓
Proxy Failure
      ↓
STOP
      ↓
Show Problem

Not:

Required Proxy
      ↓
Proxy Failure
      ↓
Fallback to Direct
      ↓
Continue

This is important for network isolation and user expectations.

---

22. Network Policies

Profiles should eventually support network policies.

Example:

Network Policy

If connection fails:

○ Stop browser
○ Ask me
○ Retry

These policies should be represented explicitly rather than hidden inside the network implementation.

---

23. Network Lifecycle

The network lifecycle should follow the runtime lifecycle.

Profile Created
       ↓
Network Configured
       ↓
Network Validated
       ↓
Runtime Starting
       ↓
Network Applied
       ↓
Runtime Ready
       ↓
Session Active
       ↓
Runtime Stopped
       ↓
Network State Closed

---

24. Network Events

The Network Manager should emit structured events.

Examples:

network.configured
network.validation.started
network.validation.completed
network.connected
network.disconnected
network.error
network.proxy.changed
network.health.changed

These events can later be consumed by:

- Desktop UX
- Agent Runtime
- Scheduler
- Monitoring
- Audit system
- PWA
- CLI

The Network Manager itself should not know about these consumers.

---

25. Network API

Keres should expose a stable network API.

Conceptually:

GET    /profiles/:id/network
PUT    /profiles/:id/network
POST   /profiles/:id/network/test
GET    /profiles/:id/network/status

The actual transport may differ between desktop, CLI, and server.

The underlying contract should remain consistent.

---

26. CLI Compatibility

The CLI should eventually expose network management using the same API.

Example:

keres profile network show <profile>

keres profile network test <profile>

keres profile network set <profile>

The CLI should not implement a second network system.

It should call the same Keres runtime contracts.

---

27. Agent Compatibility

Agents should not directly modify network configuration unless explicitly permitted.

An agent may eventually request:

Use this profile.

But it should not automatically be allowed to:

Change proxy
Change DNS
Change network identity
Access proxy credentials

Those are controlled capabilities.

Example:

Agent
 ↓
Request Network Change
 ↓
Permission Engine
 ├── Allow
 ├── Deny
 └── Ask Human

This will connect to the later Agent Permission architecture.

---

28. Network and Fingerprint Consistency

Network configuration must remain conceptually separate from fingerprint configuration.

However, Keres should recognize that these systems can interact.

For example:

Profile
├── Network
│   ├── Proxy
│   └── DNS
│
└── Browser Identity
    ├── Locale
    ├── Timezone
    └── Browser characteristics

Keres should provide consistency checks where appropriate.

It should not randomly modify unrelated profile properties simply because a network setting changed.

---

29. Network Diagnostics

Diagnostics should be understandable at two levels.

Normal User

Network unavailable

Your profile could not connect through its configured proxy.

[ Test Again ]
[ Edit Network ]

Advanced User

Proxy connection failed
Host: proxy.example.com
Port: 8080
Error: CONNECTION_TIMEOUT
Latency: 5000ms

Developer

Raw diagnostics may additionally expose:

Runtime ID
Engine
Adapter
Request ID
Error code
Transport details
Logs

Progressive disclosure applies to networking too.

---

30. Security Requirements

The implementation must ensure:

- Proxy passwords are never logged.
- Authentication tokens are never logged.
- Network secrets are not exposed to frontend code unnecessarily.
- Network configuration is validated.
- Profile boundaries are enforced.
- Failed proxy initialization cannot silently become direct connectivity where policy forbids it.
- Network credentials are stored through secure secret handling.
- Remote APIs require authorization.
- Network changes are auditable when audit infrastructure becomes available.

---

31. Testing Strategy

Stage 8 requires tests at several levels.

Unit Tests

Test:

- Proxy parsing
- Configuration validation
- Port validation
- Credential references
- Network state transitions
- Policy evaluation

Integration Tests

Test:

- Chromium + proxy
- Gecko + proxy
- Authentication
- DNS behavior
- Runtime startup
- Runtime shutdown
- Profile isolation

Failure Tests

Test:

- Invalid proxy
- Unreachable proxy
- Authentication failure
- Timeout
- DNS failure
- Runtime crash
- Network interruption
- Credential removal

Isolation Tests

Verify:

Profile A → Network A

Profile B → Network B

and that neither profile accidentally inherits the other's configuration.

---

32. Observability

Network operations should produce structured logs.

Example:

INFO network validation started
INFO network validation completed
INFO runtime network initialized
WARN network latency degraded
ERROR network proxy authentication failed

Never log:

password=...
proxy_password=...
token=...
secret=...

Sensitive values must be redacted.

---

33. UI Architecture

The first version of the network UI should remain simple.

Profile Creation

Network

How should this profile connect?

○ Direct
○ Use a proxy

                    [Continue]

If proxy is selected:

Proxy Type

○ HTTP
○ HTTPS
○ SOCKS5

                    [Continue]

Then:

Proxy Details

Host
[________________]

Port
[________________]

Authentication
[ None ▼ ]

          [Test Connection]

                    [Save]

Advanced options remain hidden until requested.

---

34. Profile Overview

The profile dashboard should communicate network state without overwhelming the user.

┌──────────────────────────────────┐
│ Client B                         │
│                                  │
│ ● Connected                      │
│                                  │
│ Network                          │
│ SOCKS5                           │
│                                  │
│ [Open Profile]                   │
└──────────────────────────────────┘

Advanced users can expand:

Network Details

---

35. Network Architecture

The final architecture should resemble:

                 Profile
                    │
                    ▼
             Network Manager
                    │
          ┌─────────┴─────────┐
          │                   │
   Network Config        Network State
          │                   │
          ▼                   ▼
     Validation            Health
          │
          ▼
        Runtime
          │
          ▼
    Engine Adapter
       ┌──┴──┐
       ▼     ▼
   Chromium Gecko

---

36. Ownership Boundaries

Keres owns:

Network Configuration
Network Policies
Network State
Network Validation
Network Health
Profile Association
Credential References
Network API
Network Events

Engine adapters own:

Chromium Network Translation
Gecko Network Translation
Engine-specific Launch Configuration
Engine-specific Compatibility

The operating system owns:

Physical Network Interface
System Routing
System Firewall
System Network Stack

External proxy providers own:

Proxy Infrastructure
Proxy Availability
Proxy Authentication Infrastructure

Keres should not pretend to control infrastructure it does not own.

---

37. Future Compatibility

The architecture should leave room for:

VPN
SOCKS variants
Custom network adapters
Network namespaces
Container networking
Remote network gateways
Cloud egress
Enterprise proxies
Managed network policies

These should be added through adapters and capabilities rather than rewriting the Profile architecture.

---

38. Stage 8 Exit Criteria

Stage 8 is complete when:

- A profile can select a network mode.
- Direct connections work.
- HTTP proxies work.
- HTTPS proxies work.
- SOCKS5 proxies work.
- Proxy authentication works.
- Network configuration is persisted with the profile.
- Network credentials are securely referenced.
- Chromium receives the correct network configuration.
- Gecko receives the correct network configuration.
- Network state is observable.
- Network testing works.
- Network failures are distinguishable.
- Required proxies cannot silently fall back to direct connections.
- Profiles cannot accidentally inherit another profile's network configuration.
- Network events are available to higher layers.
- CLI/API contracts can consume the network system.
- Automated tests cover normal and failure paths.
- The UI exposes simple choices rather than raw networking complexity.

---

39. What Stage 8 Enables

After Stage 8, Keres has a stable foundation for:

Profiles
   +
Engines
   +
Network
   +
Sessions
   +
Automation

This becomes the foundation for the next stages:

Stage 9
Sessions
   ↓
Stage 10
Automation API
   ↓
Stage 11
Native MCP
   ↓
Stage 14
Keres Experience System
   ↓
Agent Platform

The important architectural property is that networking remains a capability of the browser runtime rather than becoming embedded inside the agent system.