AI_PROVIDER_ARCHITECTURE.md

Project: Keres Browser
Scope: AI model provider abstraction and agent intelligence
Status: Planning
Version: 1.0

---

1. Purpose

"AI_PROVIDER_ARCHITECTURE.md" defines how Keres connects autonomous agents to AI models.

Keres must not be tightly coupled to a single AI provider.

The agent system should be able to use:

- Cloud AI providers
- OpenAI-compatible APIs
- Local models
- Self-hosted inference servers
- Organization-managed AI endpoints
- Future providers

The agent runtime should interact with a Keres AI Provider Interface, rather than directly depending on a provider SDK.

---

2. Core Principle

The agent should care about:

"Give me intelligence that can perform this task."

It should not care whether that intelligence comes from:

OpenAI
Anthropic
Google
OpenRouter
Ollama
vLLM
LM Studio
Local Keres Runtime
Custom API

Architecture:

                    Keres Agent
                         │
                         ↓
               AI Provider Interface
                         │
        ┌────────────────┼────────────────┐
        │                │                │
      Cloud            Local          Custom
        │                │                │
     Provider        Provider         Provider

---

3. Provider Abstraction

The agent runtime should communicate through a normalized interface.

Agent
  ↓
AI Provider Manager
  ↓
Provider Adapter
  ↓
Provider API

The provider adapter translates Keres requests into provider-specific requests.

---

4. Provider Architecture

┌──────────────────────────────────────────┐
│              Keres Agent                 │
└────────────────────┬─────────────────────┘
                     │
                     ↓
┌──────────────────────────────────────────┐
│          AI Provider Manager              │
│                                          │
│ Model Selection                          │
│ Routing                                  │
│ Fallback                                │
│ Limits                                  │
│ Credentials                             │
│ Capability Detection                    │
└────────────────────┬─────────────────────┘
                     │
          ┌──────────┼───────────┐
          │          │           │
          ↓          ↓           ↓
      OpenAI      Anthropic    Local API
      Adapter      Adapter      Adapter
          │          │           │
          ↓          ↓           ↓
      Provider     Provider    Runtime

---

5. Provider Adapter

Every provider is represented internally by an adapter.

Conceptually:

ProviderAdapter
├── authenticate()
├── list_models()
├── get_capabilities()
├── generate()
├── stream()
├── count_tokens()
└── health_check()

Provider-specific implementation details remain inside the adapter.

---

6. Why Adapters Matter

Without an abstraction:

Agent
 ├── OpenAI code
 ├── Anthropic code
 ├── Google code
 ├── Ollama code
 └── custom provider code

This becomes difficult to maintain.

With adapters:

Agent
 ↓
Provider Interface
 ↓
Adapter
 ↓
Provider

The agent remains provider-independent.

---

7. Provider Types

Keres should conceptually support:

CLOUD
LOCAL
SELF_HOSTED
OPENAI_COMPATIBLE
CUSTOM

---

8. Cloud Providers

Cloud providers communicate with remote APIs.

Examples may include:

OpenAI
Anthropic
Google

The provider list should remain extensible.

Keres should not hard-code the product architecture around any one provider.

---

9. OpenAI-Compatible Providers

Many inference servers expose OpenAI-compatible APIs.

Keres should support them through a generic adapter.

Example:

Base URL
API Key
Model

This allows Keres to connect to:

Self-hosted inference server
Enterprise inference gateway
Local inference server
Third-party compatible provider

without requiring a dedicated integration for every service.

---

10. Local AI

Keres should support local AI where practical.

Architecture:

Keres Agent
    ↓
AI Provider Interface
    ↓
Local Provider
    ↓
Local Inference Runtime

A local provider could point to:

Keres Runtime
Ollama
LM Studio
vLLM
Other local API

---

11. Keres + Local AI

Keres can eventually use its own local AI runtime.

Keres
├── Browser Runtime
├── Agent Runtime
└── AI Runtime
       │
       └── Local Model

This is particularly useful for:

- Privacy-sensitive automation
- Offline environments
- Enterprise deployments
- Local development
- Reduced API costs

---

12. Provider Configuration

A provider configuration should contain only the information necessary to establish the connection.

Conceptually:

Provider
├── provider_id
├── name
├── type
├── endpoint
├── authentication
├── default_model
├── capabilities
├── limits
└── status

---

13. Credentials

Provider credentials must be handled separately from ordinary configuration.

Examples:

API keys
OAuth tokens
Service credentials
Organization credentials

Credentials must be stored using the platform's secure secret storage.

They must not be stored as plaintext inside:

Agent configuration
Task definitions
Logs
Browser profiles
Prompt history

---

14. Credential Architecture

Agent
 ↓
Provider ID
 ↓
Credential Manager
 ↓
Secure Secret Store
 ↓
Provider Adapter

The agent should not receive the raw API key as part of its normal context.

---

15. Environment Variables

The CLI/server deployment may support environment-based configuration.

Example:

KERES_AI_PROVIDER
KERES_AI_MODEL
KERES_AI_BASE_URL

Secret values may be provided through:

Environment variables
Secret managers
Container secrets
Operating-system secret storage

---

16. Desktop Credential Storage

On desktop installations, provider credentials should use the operating system's secure credential mechanism where available.

The architecture should prefer:

Windows Credential Manager
macOS Keychain
Linux Secret Service

rather than storing credentials directly in configuration files.

---

17. Provider Selection

An agent may specify:

Primary Provider
Fallback Provider
Model

Example:

Agent:
Sales Assistant

Primary:
Provider A / Model X

Fallback:
Provider B / Model Y

---

18. Model Selection

Keres should separate:

Provider

from:

Model

For example:

Provider:
OpenAI

Model:
specific-model

This allows models to change without redesigning the provider layer.

---

19. Model Capability Registry

Keres should maintain model capabilities.

Conceptually:

Model
├── context_window
├── vision
├── tool_calling
├── structured_output
├── streaming
├── reasoning
└── embeddings

The exact capability set should evolve with provider support.

---

20. Capability-Based Routing

Agents should select models based on required capabilities.

Example:

Task requires:
Vision
Tool calling
Long context

Provider Manager:

Find compatible model
        ↓
Select provider
        ↓
Execute

This is preferable to blindly selecting a model by name.

---

21. Agent Model Policy

An agent may define:

Preferred Model
Minimum Capabilities
Maximum Cost
Fallback Policy

Example:

Preferred:
Fast model

Required:
Tool calling

Fallback:
Any compatible model

Maximum:
$X per task

---

22. Task-Level Model Selection

A task may override the agent's default model.

Workspace
   ↓
Agent
   ↓
Task
   ↓
Model Policy

Example:

Normal browsing:
Fast model

Complex research:
Advanced model

---

23. Provider Routing

Keres may eventually support routing policies.

Example:

Simple task
 ↓
Cheap model

Complex task
 ↓
Advanced model

Private task
 ↓
Local model

---

24. Privacy-Aware Routing

Tasks may define data sensitivity.

Example:

PUBLIC
INTERNAL
CONFIDENTIAL
HIGHLY_SENSITIVE

A policy can prevent sensitive tasks from being sent to unauthorized cloud providers.

Example:

CONFIDENTIAL
      ↓
Local models only

---

25. Organization Policy

Enterprise administrators may define provider restrictions.

Example:

Allowed:
Provider A
Provider B

Blocked:
Unknown external providers

Agents must follow organization-level policy.

---

26. Provider Health

The provider manager should monitor:

Availability
Latency
Error rate
Rate limits
Authentication status

Example:

Provider A
● Healthy

Provider B
● Rate limited

Local Model
● Offline

---

27. Health Checks

Health checks should be lightweight.

They should not unnecessarily consume model tokens.

Possible checks:

Credential validity
Endpoint availability
Model availability
Basic connectivity

---

28. Provider Failure

If a provider fails:

Agent
 ↓
Provider
 ↓
Failure
 ↓
Retry policy
 ↓
Fallback

The fallback must respect:

Permissions
Privacy policy
Model capabilities
Budget limits
Organization policy

---

29. Retry Policy

Retries should be limited.

Example:

Attempt 1
 ↓
Transient failure
 ↓
Backoff
 ↓
Attempt 2
 ↓
Failure
 ↓
Fallback

Authentication errors should generally not be retried repeatedly.

---

30. Rate Limits

Providers may impose limits.

Keres should detect and represent:

RATE_LIMITED

rather than treating it as a generic failure.

The runtime may:

Wait
Retry
Switch provider
Pause task

depending on policy.

---

31. Cost Controls

Keres should support optional usage controls.

Conceptually:

Daily limit
Monthly limit
Per-agent limit
Per-task limit

When a limit is reached:

Stop
Pause
Fallback
Request approval

---

32. Usage Accounting

Provider usage should be recorded separately from agent memory.

Conceptually:

AI Usage
├── provider
├── model
├── request_id
├── task_id
├── agent_id
├── input_units
├── output_units
├── duration
├── estimated_cost
└── timestamp

---

33. Streaming

Providers that support streaming should be exposed through the normalized interface.

Agent
 ↓
Provider
 ↓
Token Stream
 ↓
Agent Runtime

The agent does not need to know the provider's streaming protocol.

---

34. Tool Calling

Tool calling is central to Keres autonomous agents.

The architecture should normalize provider-specific tool-call formats into a Keres representation.

Model
 ↓
Tool Call
 ↓
Keres Tool Interface
 ↓
Browser / Connector / File / Task

---

35. Tool Execution Boundary

The model must not directly execute operating-system operations.

Instead:

AI Model
 ↓
Tool Request
 ↓
Agent Runtime
 ↓
Permission Check
 ↓
Tool

This keeps AI output separate from execution authority.

---

36. MCP Integration

Keres may expose browser capabilities through MCP-compatible interfaces.

Conceptually:

AI Provider
 ↓
Agent Runtime
 ↓
MCP Tool Layer
 ↓
Keres Browser

The AI provider does not receive unrestricted browser access.

---

37. Provider-Neutral Tool Model

Different providers may express tool calls differently.

Keres normalizes them:

Provider-specific tool call
             ↓
       Normalization
             ↓
      Keres Tool Call
             ↓
       Permission Check
             ↓
          Execute

---

38. Structured Output

When supported, Keres should use structured output for machine-controlled operations.

Example:

{
  "action": "send_message",
  "target": "conversation",
  "content": "..."
}

The runtime validates the structure before execution.

---

39. Validation

Model output must never automatically become an executable operation.

Model Output
 ↓
Schema Validation
 ↓
Policy Validation
 ↓
Permission Validation
 ↓
Execution

---

40. Context Management

The provider layer should not own agent memory.

Instead:

Agent Memory
 ↓
Context Builder
 ↓
Provider Request

This allows the same memory system to work across providers.

---

41. Prompt Architecture

Provider adapters should not contain business prompts.

Prompts belong to:

Agent Runtime
Task Runtime
Context Builder

The provider adapter is responsible for translating the request into provider-specific API syntax.

---

42. System Instructions

Keres may construct system instructions from:

Agent identity
Task policy
Permissions
Browser capabilities
Safety policy
User preferences
Runtime state

The resulting request is then passed to the provider.

---

43. Provider Context Limits

Different models have different context limits.

Keres should detect context constraints.

Context Builder
 ↓
Token estimation
 ↓
Model context limit
 ↓
Trim / summarize / retrieve
 ↓
Provider

The provider adapter should expose the model's context capabilities.

---

44. Model Fallback

Fallback should be capability-aware.

Bad:

Model A fails
 ↓
Random Model B

Good:

Model A fails
 ↓
Required capabilities
 ↓
Find compatible fallback
 ↓
Model B

---

45. Fallback Boundaries

Fallback must not bypass policy.

For example:

Task:
Sensitive company data

Primary:
Cloud Provider A

Fallback:
Cloud Provider B

If Provider B is not approved:

Fallback denied

---

46. Local-First Policy

Organizations may configure:

Prefer local model
Fallback to approved cloud model

Architecture:

Task
 ↓
Local Model
 ↓
Unavailable
 ↓
Policy Check
 ↓
Approved Cloud Provider

---

47. Cloud-First Policy

Other deployments may prefer:

Cloud model
 ↓
Fallback
 ↓
Local model

The policy remains configurable.

---

48. Offline Mode

In offline mode:

Internet unavailable
        ↓
Cloud Providers unavailable
        ↓
Local Provider
        ↓
Agent continues

If no compatible local model exists:

Task paused

rather than silently failing.

---

49. Provider Availability Matrix

The UI may show:

Provider| Status| Tool Calling| Vision| Local
Provider A| Healthy| ✓| ✓| —
Provider B| Healthy| ✓| ✓| —
Local Model| Ready| ✓| Depends| ✓

This is informational; actual capability detection should remain authoritative.

---

50. Provider Configuration UX

The user should not need to understand API internals.

Preferred:

┌─────────────────────────────────────┐
│ AI PROVIDER                         │
│                                     │
│ Provider: [ OpenAI             ▼ ]  │
│ Model:    [ Recommended        ▼ ]  │
│                                     │
│ API Key:  [••••••••••••••••]        │
│                                     │
│ ● Connection ready                  │
│                                     │
│ [Save]                              │
└─────────────────────────────────────┘

Advanced users may expose:

Base URL
Headers
Organization
Model parameters

under an advanced section.

---

51. Choices Over Configurations

Keres should prefer:

Choose Provider
Choose Model
Choose Policy

over forcing users to understand:

temperature
top_p
token budgets
retry internals
provider-specific parameters

Advanced configuration may exist, but it should not be required.

---

52. Provider Presets

Keres may provide presets.

Example:

Fast
Balanced
Advanced
Private
Local

The preset maps to an appropriate provider/model configuration.

---

53. Agent Setup

The agent creation flow can be:

Create Agent
     ↓
Choose Goal
     ↓
Choose AI
     ↓
Choose Browser Profile
     ↓
Choose Permissions
     ↓
Save

The user does not need to manually configure an agent framework.

---

54. Agent Provider Override

Advanced users may override provider selection.

Example:

Agent Settings

AI:
[Default Workspace AI]

Advanced:
[Specific Provider]
[Specific Model]

---

55. Workspace-Level AI

A workspace may define a default provider.

Workspace
 ↓
Default AI Provider
 ↓
Agents

Agents inherit the default unless explicitly overridden.

---

56. Organization-Level AI

Enterprise deployments may define:

Organization
 ↓
AI Policy
 ↓
Workspaces
 ↓
Agents

This prevents individual users from bypassing enterprise provider rules.

---

57. Provider Hierarchy

The effective provider configuration can be resolved as:

Organization Policy
        ↓
Workspace Default
        ↓
Agent Configuration
        ↓
Task Override

The most specific allowed configuration wins.

---

58. Policy Enforcement

Every provider request should pass through policy evaluation.

Agent Request
 ↓
Provider Selection
 ↓
Policy Engine
 ↓
Allowed?
 ├── Yes → Provider
 └── No  → Reject / Fallback

---

59. Data Minimization

Keres should send only the context required for the task.

Avoid sending:

Entire browser history
Entire profile database
Unrelated conversations
Unused credentials
Unnecessary personal information

---

60. Secret Redaction

Before sending context to an external provider, Keres should identify secrets where possible.

Examples:

API keys
Access tokens
Passwords
Session secrets
Private credentials

Secrets should never be intentionally included in model context.

---

61. Browser Credential Boundary

Authenticated browser state remains inside the browser profile.

The AI receives only the browser information necessary to perform the task.

Profile
 ├── Cookies
 ├── Tokens
 └── Browser DB
       │
       X
       │
       AI Provider

Browser state → controlled browser tools → Agent

---

62. Provider Logging

Provider logs must not contain:

API keys
Authorization headers
Cookies
Passwords
Session tokens

Prompt and response logging should also be configurable because they may contain sensitive business information.

---

63. Privacy Modes

Keres may support:

Standard
Private
Strict Private
Offline

Example:

Strict Private
 ↓
Local providers only
 ↓
No external AI request

---

64. Provider Isolation

Each provider adapter should be isolated from unrelated runtime components.

Provider Adapter
      │
      ├── Network
      ├── Authentication
      └── Model API

It should not have unrestricted access to:

Profiles
Filesystem
Browser processes
Credentials
Agent memory

---

65. Network Policy

Organizations may restrict outbound AI traffic.

Example:

Allowed domains:
provider-a.com
provider-b.com

Unknown endpoints should be rejected.

---

66. Custom Provider

Advanced users may define:

Provider Name
Base URL
Authentication
Model
Capabilities

Keres then uses the OpenAI-compatible adapter where applicable.

---

67. Custom Provider Security

Custom providers should be considered untrusted until explicitly approved.

The UI should communicate:

This provider receives data from your agent.

---

68. Provider Testing

When adding a provider:

Configure
 ↓
Test Connection
 ↓
Authenticate
 ↓
Detect Models
 ↓
Detect Capabilities
 ↓
Ready

---

69. Provider Diagnostics

A provider diagnostic should answer:

Can Keres reach it?
Is authentication valid?
Is the model available?
Does tool calling work?
Is streaming supported?
Is the provider currently rate limited?

---

70. Error Normalization

Provider-specific errors should be normalized.

Examples:

AUTHENTICATION_ERROR
RATE_LIMITED
MODEL_NOT_FOUND
INVALID_REQUEST
CONTEXT_TOO_LARGE
NETWORK_ERROR
PROVIDER_UNAVAILABLE
CONTENT_POLICY_ERROR
UNKNOWN_ERROR

The UI should not need to understand every provider's proprietary error format.

---

71. Provider Request Lifecycle

Agent
 ↓
Build Context
 ↓
Select Model
 ↓
Select Provider
 ↓
Policy Check
 ↓
Credential Resolution
 ↓
Request
 ↓
Provider Adapter
 ↓
Provider
 ↓
Response
 ↓
Normalize
 ↓
Agent

---

72. Provider Response Lifecycle

Provider Response
 ↓
Adapter
 ↓
Normalize
 ↓
Validate
 ↓
Agent Runtime
 ↓
Tool Call?
 ├── Yes → Tool Execution
 └── No  → Continue

---

73. Autonomous Agent Loop

The provider architecture supports the agent loop:

Goal
 ↓
Context
 ↓
AI Provider
 ↓
Model Decision
 ↓
Tool Call
 ↓
Browser Action
 ↓
Observation
 ↓
AI Provider
 ↓
Next Decision
 ↓
...
 ↓
Goal Completed

The AI provider is therefore an intelligence component, not the agent itself.

---

74. Important Separation

Keres must maintain this distinction:

AI Provider
    =
Intelligence

Agent Runtime
    =
Decision + orchestration

Browser Runtime
    =
Execution environment

Tool Layer
    =
Controlled capabilities

This separation is fundamental to Keres.

---

75. Provider Independence

The system should remain functional if a provider is replaced.

For example:

Provider A
    ↓
Provider B

should not require rewriting:

Agent Runtime
Scheduler
Browser Runtime
Profile Runtime
PWA
CLI

Only the provider integration layer should change.

---

76. Future Provider Marketplace

The architecture may eventually support installable provider integrations.

Keres
 ↓
Provider Registry
 ├── Built-in Providers
 ├── OpenAI-Compatible
 └── Provider Plugins

Provider plugins must run inside an appropriate security boundary.

---

77. Provider Versioning

Adapters should be versioned independently from the main agent runtime where practical.

Provider Adapter
Version:
1.2

This allows provider API changes to be handled without destabilizing the agent architecture.

---

78. Backward Compatibility

Provider changes should not invalidate existing agents.

An agent should reference stable identifiers:

provider_id
model_id

rather than depending directly on provider SDK implementation details.

---

79. Testing Strategy

Each provider adapter should have:

Unit tests
Integration tests
Authentication tests
Capability tests
Tool-call tests
Streaming tests
Error tests
Fallback tests

---

80. Mock Provider

Keres should provide a mock provider for testing.

Agent
 ↓
Mock AI Provider
 ↓
Deterministic Response

This allows agent-runtime tests without external API costs.

---

81. Deterministic Testing

Agent tests should be able to provide predictable model responses.

Example:

Input:
"Check unread messages"

Mock response:
tool_call(check_messages)

This makes the agent execution layer testable independently of real AI providers.

---

82. Provider Metrics

Keres should track:

Requests
Successes
Failures
Latency
Tokens / usage units
Estimated cost
Rate-limit events
Fallback events

These metrics feed monitoring and diagnostics.

---

83. Provider Dashboard

The UI may show:

AI Providers

Provider A
● Healthy
1,240 requests
98.9% success

Provider B
● Rate limited
320 requests

Local Model
● Ready

---

84. Provider Fallback Dashboard

Users should be able to understand why a fallback occurred.

Example:

Task used fallback model.

Primary:
Provider A

Reason:
Rate limit exceeded

Fallback:
Provider B

This is important for trust.

---

85. AI Provider and Billing

Provider costs should remain separate from Keres subscription billing.

Keres Subscription
        ≠
AI Provider Usage

Depending on the product model, users may either:

Bring their own API key

or:

Use Keres-managed AI

---

86. Bring Your Own Key

BYOK should be supported.

User
 ↓
Add Provider Key
 ↓
Secure Storage
 ↓
Agent

The key belongs to the user's provider account.

---

87. Keres-Managed AI

Keres may eventually offer managed AI.

User
 ↓
Keres
 ↓
Keres AI Gateway
 ↓
Provider

The provider credentials remain server-side.

---

88. AI Gateway

If Keres provides managed AI, it should use a gateway.

Keres Agent
 ↓
Keres AI Gateway
 ↓
Provider Router
 ├── Provider A
 ├── Provider B
 └── Provider C

The gateway can provide:

Routing
Usage accounting
Provider fallback
Policy enforcement
Cost controls

---

89. Managed AI Security

The Keres AI gateway must not become an unrestricted data collection layer.

It should maintain:

Data minimization
Tenant isolation
Encryption
Access control
Auditability
Retention controls

---

90. Multi-Tenant Isolation

For cloud Keres:

Tenant A
 ↓
AI Request
 ↓
Tenant A Context

Tenant B
 ↓
AI Request
 ↓
Tenant B Context

No provider request should accidentally mix tenant contexts.

---

91. Tenant-Level Provider Policies

Organizations may configure:

Allowed Providers
Allowed Models
Maximum Usage
Data Classification
Fallback Rules

---

92. AI Provider and Agent Memory

Provider selection should not determine memory storage.

Agent Memory
      │
      ├── Provider A
      ├── Provider B
      └── Local Model

An agent can switch providers while retaining its Keres-managed memory.

---

93. AI Provider and Scheduler

Scheduled tasks use the same provider abstraction.

Scheduler
 ↓
Task
 ↓
Agent
 ↓
AI Provider

The scheduler does not need provider-specific logic.

---

94. AI Provider and Human-in-the-Loop

If the model requests a high-risk action:

AI Provider
 ↓
Agent
 ↓
Permission Check
 ↓
HITL
 ↓
User Approval
 ↓
Tool Execution

The provider itself never grants permission.

---

95. AI Provider and Remote Control

Remote control can manage AI configuration:

PWA
 ↓
AI Provider Settings
 ↓
API
 ↓
Provider Manager

However, sensitive credentials should use secure credential workflows rather than ordinary remote configuration payloads.

---

96. Provider Configuration Portability

A Keres profile or workspace export should not automatically export provider secrets.

Portable configuration may contain:

Provider ID
Model ID
Provider type
Non-secret configuration

but not:

API keys
OAuth refresh tokens
Secrets

---

97. Provider Migration

Users should be able to change providers without recreating agents.

Agent
 ↓
Provider:
A
 ↓
Change
 ↓
Provider:
B

The agent configuration remains intact.

---

98. Provider Locking

Enterprise environments may lock provider selection.

Admin policy:
Provider A only

Users should not be able to override it.

---

99. Final Architecture

                         KERES AGENT
                              │
                              ↓
                     ┌────────────────┐
                     │ Context Builder│
                     └───────┬────────┘
                             │
                             ↓
                   ┌────────────────────┐
                   │ AI Provider Manager│
                   └─────────┬──────────┘
                             │
                ┌────────────┼────────────┐
                │            │            │
                ↓            ↓            ↓
             Routing       Policy      Credentials
                │            │            │
                └────────────┼────────────┘
                             │
                       Provider Adapter
                             │
          ┌──────────────────┼──────────────────┐
          │                  │                  │
          ↓                  ↓                  ↓
       Cloud              Local          OpenAI-Compatible
      Provider            Runtime              API
          │                  │                  │
          └──────────────────┼──────────────────┘
                             │
                          Response
                             │
                             ↓
                     Keres Agent Runtime
                             │
                    ┌────────┴────────┐
                    │                 │
                 Decision           Tool Call
                                      │
                                      ↓
                              Permission Engine
                                      │
                         ┌────────────┼────────────┐
                         │            │            │
                      Browser      Connector      Task

---

100. Architectural Invariants

The following rules are mandatory:

1. Agents must not directly depend on provider SDKs.
2. Every provider must implement the normalized provider interface.
3. Provider credentials must use secure secret storage.
4. API keys must never appear in logs.
5. Provider selection must respect policy.
6. Model capability must be detected or explicitly declared.
7. Fallback must be capability-aware.
8. Fallback must never bypass privacy or organization policy.
9. AI output must never directly execute privileged operations.
10. Tool calls must pass through the Keres permission system.
11. Agent memory must remain independent from provider implementations.
12. Browser credentials must remain inside the profile security boundary.
13. Provider-specific errors must be normalized.
14. Provider failures must be observable.
15. Long-running AI requests must support asynchronous execution.
16. Local AI must be a first-class provider type.
17. OpenAI-compatible endpoints must be supported without requiring dedicated integrations.
18. Provider configuration must favor simple choices over technical configuration.
19. Enterprise deployments must be able to restrict providers and models.
20. Provider configuration exports must exclude secrets.
21. Managed AI and BYOK must be architecturally separable.
22. Provider replacement must not require rewriting the agent runtime.
23. Provider adapters must be independently testable.
24. Keres must be able to operate without cloud AI when a compatible local model is available.
25. The AI provider supplies intelligence; Keres remains responsible for orchestration, permissions, browser control, execution, and safety.

---

101. Relationship to Other Architecture Documents

This document integrates with:

AGENT_ARCHITECTURE.md
AGENT_RUNTIME.md
AGENT_EXECUTION.md
AGENT_MEMORY.md
AGENT_PERMISSIONS.md
TASK_ARCHITECTURE.md
HUMAN_IN_THE_LOOP.md
CONNECTOR_ARCHITECTURE.md
NOTIFICATION_ARCHITECTURE.md
PROFILE_ARCHITECTURE.md
REMOTE_CONTROL_ARCHITECTURE.md
AUTHENTICATION_ARCHITECTURE.md
MULTI_USER_ARCHITECTURE.md

The AI provider layer is intentionally kept as an infrastructure boundary so the rest of Keres can remain provider-independent.