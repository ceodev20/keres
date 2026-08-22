Stage 14 — Desktop & Agent UX

Keres Browser

---

1. Purpose

Stage 14 builds the production user experience for Keres.

The objective is not to expose the complexity created by Stages 1–13.

The objective is to hide that complexity behind a simple, polished, choices-first interface.

Keres should feel like a professional application rather than a collection of browser-engine controls.

The user should not need to understand:

- Chromium
- Gecko
- CDP
- BiDi
- MCP
- browser fingerprints
- runtime processes
- proxy protocols
- agent orchestration
- schedulers
- sessions
- tool permissions

unless they deliberately enter an advanced area.

The primary UX principle is:

«Choices over configurations.»

And the second principle is:

«Simple by default, powerful when needed.»

---

2. Product Experience Goal

Keres should feel like:

Install Keres
      ↓
Create a Profile
      ↓
Choose what you want to do
      ↓
Launch / Automate
      ↓
See the result

Not:

Configure Engine
Configure Runtime
Configure Fingerprint
Configure CDP
Configure Proxy
Configure Session
Configure MCP
Configure Agent
Configure Permissions
...

The architecture may be complex.

The product should not feel complex.

---

3. UX Architecture

                         KERES
                           │
             ┌─────────────┼─────────────┐
             │             │             │
          Profiles       Tasks          Agents
             │             │             │
             └─────────────┼─────────────┘
                           │
                         Home
                           │
              ┌────────────┼────────────┐
              │            │            │
           Browser       Automate     Activity

Advanced functionality remains accessible without becoming the default experience.

---

4. Primary Navigation

The desktop application should keep the main navigation intentionally small.

Recommended primary areas:

Home
Profiles
Tasks
Agents
Activity
Settings

Avoid creating navigation items for every backend subsystem.

For example, users should not see:

Runtime
Engine
MCP
CDP
BiDi
Scheduler
Fingerprint
Sessions
Network

as top-level navigation.

Those are implementation concepts.

---

5. Home

The Home screen should answer three questions immediately:

What is happening?
What can I do?
Does anything need my attention?

Example:

┌─────────────────────────────────────────────┐
│ Keres                                       │
│                                             │
│ Good morning                               │
│                                             │
│ ┌──────────────┐ ┌──────────────┐          │
│ │ 12 Profiles  │ │ 3 Tasks      │          │
│ └──────────────┘ └──────────────┘          │
│                                             │
│ Quick actions                               │
│                                             │
│ [ New Profile ] [ Run a Task ] [ Ask Agent ]│
│                                             │
│ Recent activity                             │
│                                             │
│ ✓ Task completed                            │
│ ✓ Profile launched                          │
│ ! Agent needs approval                      │
└─────────────────────────────────────────────┘

The dashboard should prioritize actions over statistics.

---

6. Profiles

Profiles are one of the central objects in Keres.

The profile interface should make creating one feel simple.

Instead of exposing dozens of settings immediately:

New Profile

What do you want this profile for?

[ Work ]
[ Personal ]
[ Client ]
[ Automation ]
[ Custom ]

The selected choice can determine sensible defaults.

---

7. Profile Creation

Recommended flow:

Create Profile
      ↓
Choose purpose
      ↓
Choose browser
      ↓
Choose network
      ↓
Review
      ↓
Create

The user should not be required to understand the underlying architecture.

---

8. Browser Choice

Instead of:

Engine Provider
Runtime Version
Binary Path
Launch Arguments
CDP Endpoint

show:

Browser

○ Chromium
  Fast and widely compatible

○ Firefox
  Gecko-based browser environment

Advanced engine controls can remain hidden.

---

9. Network Choice

The default interface should be simple.

Example:

Connection

○ Direct
○ Proxy
○ Custom

Selecting Proxy reveals only the fields needed to configure it.

Advanced network controls remain behind:

Advanced network settings

---

10. Profile Overview

Each profile should have a clear visual identity.

Example:

┌─────────────────────────────────────┐
│ Client A                            │
│                                     │
│ ● Ready                             │
│ Chromium                            │
│ Proxy connected                     │
│                                     │
│ [ Launch ]   [ Automate ]           │
│                                     │
│ Last used: Today                    │
└─────────────────────────────────────┘

The profile card should emphasize:

Identity
Status
Purpose
Actions

not technical internals.

---

11. Profile Details

Profile details should use progressive disclosure.

Basic

Name
Browser
Network
Status

Behavior

Language
Timezone
Permissions

Advanced

Fingerprint configuration
Engine configuration
Runtime configuration
Developer controls

Advanced sections should not clutter the primary experience.

---

12. Agent UX

Agents should be treated as first-class Keres objects.

The user should not need to understand MCP or tool orchestration.

Instead of:

Create MCP Client
Configure Tools
Configure Transport
Configure Model
Configure Context
Configure Permissions

the user sees:

Create Agent

What should this agent help you with?

[ Describe the job... ]

Examples:

• Research websites
• Monitor a website
• Collect information
• Handle repetitive browser tasks

---

13. Agent Creation

The ideal flow:

Create Agent
      ↓
Describe goal
      ↓
Choose profile(s)
      ↓
Choose permissions
      ↓
Choose AI provider
      ↓
Review
      ↓
Enable

The agent system handles the underlying runtime automatically.

---

14. Agent Definition

An agent should conceptually contain:

Agent
├── Name
├── Goal
├── Profiles
├── AI Provider
├── Permissions
├── Tasks
├── Schedule
└── Notifications

The UI should represent these as understandable choices.

---

15. Agent Home

Example:

┌───────────────────────────────────────────┐
│ Lead Researcher                           │
│                                           │
│ ● Active                                  │
│                                           │
│ Goal                                      │
│ Find new prospects from approved sources  │
│                                           │
│ Profile                                   │
│ Client A                                  │
│                                           │
│ Next run                                  │
│ Today, 9:00 AM                            │
│                                           │
│ [ Run now ] [ Pause ] [ Edit ]            │
└───────────────────────────────────────────┘

---

16. Agent Status

Agents should have simple states:

Ready
Running
Waiting
Needs approval
Paused
Completed
Failed

Avoid exposing internal state-machine terminology.

---

17. Agent Activity

When an agent is working, users should see understandable progress.

Example:

Lead Researcher

● Working

✓ Opened target website
✓ Found search results
✓ Collected 18 records
● Checking remaining pages
○ Preparing report

This gives users confidence without overwhelming them.

---

18. Agent Reasoning

Keres should not expose raw chain-of-thought.

Instead, show concise action summaries:

Agent action

Opened the search page
Found 18 matching results
Checking the next page

The UI should communicate what the agent is doing, not private internal reasoning.

---

19. Agent Approval

Sensitive actions should trigger a clear approval interface.

Example:

Agent needs your approval

The agent wants to send this message:

"Hi John, thanks for your interest..."

[ Review ]   [ Approve ]   [ Reject ]

The user should not need to understand which MCP tool is requesting the action.

---

20. Permission UX

Permissions should be expressed as user-level choices.

Example:

What can this agent do?

☑ Browse websites
☑ Read pages
☑ Download files
☐ Send messages
☐ Submit forms
☐ Make purchases

Dangerous capabilities should require explicit opt-in.

---

21. Permission Levels

A simple permission model can expose:

Read
Interact
Communicate
Download
Sensitive actions

The underlying permission architecture can remain much more granular.

---

22. Task UX

Tasks are the primary unit of work.

Users should be able to create them without knowing agent architecture.

Example:

New Task

What should Keres do?

"Check this website every morning and tell me
when the price changes."

[ Continue ]

Keres then asks only the necessary choices.

---

23. Task Configuration

After describing the goal:

Profile
[ Product Monitor ▼ ]

When
[ Every day at 9:00 AM ▼ ]

AI
[ Keres Agent ▼ ]

Notifications
[ Keres ▼ ]

[ Save Task ]

This follows the choices-first model.

---

24. Natural Language + Choices

Keres should combine natural language with structured choices.

Do not force users to choose between:

Natural language

and:

Traditional forms

Use both.

Example:

What should Keres do?

┌────────────────────────────────────────┐
│ Check the website and notify me when  │
│ the price changes.                    │
└────────────────────────────────────────┘

Profile:
[ Product Monitor ▼ ]

Schedule:
[ Every day ▼ ]

Notifications:
[ Keres ▼ ]

---

25. Scheduling UX

Scheduling should feel like creating a calendar event.

Simple options:

Run once
Every day
Every week
Every month
Custom

Advanced cron expressions should not be exposed by default.

---

26. Notification UX

Notifications should be configured as a simple choice:

Notify me through:

☑ Keres
☐ Email
☐ Browser notification
☐ Other connected channels

The underlying Output and Connector Architecture handles delivery.

---

27. Activity Center

Activity should become the central operational history.

Example:

Activity

Today

✓ Lead Researcher completed
  18 prospects found

! Website Monitor needs approval
  Price changed from $49 to $39

✓ Client A task completed
  3 messages processed

Users should be able to filter by:

All
Agents
Tasks
Profiles
Approvals
Errors

---

28. Notifications

Notifications should be concise.

Good:

«Lead Researcher finished

Found 18 new prospects.»

Not:

«AgentExecutionContext completed with MCP tool invocation sequence...»

Technical details belong in diagnostics.

---

29. Notification Priority

Use clear levels:

Information
Success
Needs attention
Critical

The UI should not bombard users with low-value notifications.

---

30. Human-in-the-Loop UX

Human intervention should feel like an inbox.

Example:

Needs your attention

3 items

┌─────────────────────────────────┐
│ Agent needs approval            │
│ Send message to John            │
│                                 │
│ [ Review ]                      │
└─────────────────────────────────┘

This is much simpler than asking the user to monitor agent logs.

---

31. Remote Agent Activity

If the user later runs Keres on a cloud server:

Desktop Keres
      │
      │
      ▼
Cloud Keres
      │
      ▼
Agent

the same Activity and Approval concepts should remain available.

The desktop application should not need to know how the remote runtime works internally.

---

32. Desktop + CLI Consistency

The desktop application and CLI should use the same underlying concepts.

Desktop UI
     │
     ▼
Keres API
     ▲
     │
CLI

Neither interface should implement a separate agent architecture.

---

33. Advanced Mode

Technical users should still have access to deeper controls.

A global concept such as:

Advanced

can expose:

Runtime
Engine
MCP
Automation
Network
Diagnostics
Logs
Developer Tools

But these should not be part of the normal workflow.

---

34. Developer Experience

Developers may need:

Runtime status
Engine version
CDP endpoint
BiDi endpoint
MCP server
Session ID
Profile path
Logs
Events

These belong in developer-oriented views.

---

35. Enterprise UX

The enterprise interface should emphasize:

Organizations
Teams
Users
Roles
Profiles
Agents
Tasks
Activity
Policies

rather than technical infrastructure.

Example:

Organization
    ↓
Teams
    ↓
Members
    ↓
Profiles
    ↓
Agents
    ↓
Tasks

---

36. Enterprise Dashboard

Example:

Organization Overview

Active profiles       84
Active agents         21
Running tasks         37
Needs attention        4

System health        Healthy

The dashboard should prioritize operational visibility.

---

37. Design System

Keres should establish a unified design system.

It should define:

- Typography
- Spacing
- Colors
- Buttons
- Inputs
- Cards
- Tables
- Modals
- Drawers
- Toasts
- Status indicators
- Empty states
- Loading states
- Error states

The goal is a consistent enterprise-grade product.

---

38. Visual Language

Keres should feel:

Professional
Calm
Modern
Reliable
Focused
Technical without being intimidating

Avoid making the interface look like:

Developer console
Cybersecurity dashboard
Terminal application
Browser settings panel

---

39. Progressive Disclosure

The default experience should expose the smallest number of decisions necessary.

Example:

Basic
  ↓
More options
  ↓
Advanced
  ↓
Developer

Users should never have to navigate advanced configuration simply to complete a basic task.

---

40. Empty States

Empty states should teach users what to do next.

Example:

No agents yet

Create an agent to handle repetitive browser tasks
for you.

[ Create Agent ]

Avoid:

No records found.

---

41. Onboarding

Initial onboarding should be short.

Recommended:

Welcome
   ↓
Create your first profile
   ↓
Launch browser
   ↓
Optional:
Create your first task

Do not force users to configure agents during initial installation.

---

42. First Agent Experience

The first agent should be guided.

Example:

What would you like Keres to automate?

[ Describe a task... ]

Examples:

"Check this website every morning."

"Collect prices from these products."

"Monitor this page and notify me if it changes."

Then Keres converts the description into a structured task.

---

43. Agent Templates

Keres may provide templates.

Examples:

Website Monitor
Research Assistant
Data Collector
Content Assistant
Inbox Assistant
Price Monitor

Templates reduce the cognitive load of creating an agent.

---

44. Choices-First Rule

Whenever there are multiple technical possibilities, present the user with meaningful choices.

Bad:

Configure:
temperature
context window
MCP transport
tool schema
runtime
execution strategy

Better:

Agent style

○ Fast
○ Balanced
○ Deep research

Keres handles the underlying configuration.

---

45. AI Provider UX

Users should not need to understand model APIs.

Example:

AI Provider

[ Keres Cloud ▼ ]

or

[ Use my own provider ]

Only when the user selects custom provider should advanced configuration appear.

---

46. Provider Selection

Possible options:

Keres
OpenAI
Anthropic
Local model
Custom provider

The exact provider list is determined by the AI Provider Architecture and available integrations.

---

47. Agent Cost Awareness

Where applicable, the UI should show:

Estimated usage
Current usage
Provider

without forcing users to understand token accounting.

Example:

Estimated usage
~$0.18 per task

---

48. Agent Reliability

Users should see meaningful reliability indicators.

Example:

Agent health

● Healthy

Last 20 tasks:
18 completed
1 waiting for approval
1 failed

Avoid exposing raw infrastructure metrics unless requested.

---

49. Failure UX

When an agent fails:

Task couldn't be completed

Keres couldn't access the requested page.

[ Retry ]
[ Review details ]

Advanced details can explain:

HTTP error
Timeout
Browser error
Permission denied
AI provider error

---

50. Recovery UX

Where possible, Keres should offer:

Retry
Resume
Restart
Change profile
Change provider
Review task

instead of forcing the user to diagnose the underlying system.

---

51. Long-Running Agents

Long-running agents should show:

Running
Last activity
Next action
Next scheduled run

The user should be able to:

Pause
Resume
Stop
Edit

at any time.

---

52. Agent-to-Profile Relationship

The UX should make the relationship obvious.

Agent
  ↓
Uses
  ↓
Profile

A profile can be used by multiple tasks where permissions allow.

An agent may also be allowed to use multiple profiles.

The UI should clearly show which profiles are authorized.

---

53. Profile Protection

Profiles actively being used by an agent should display:

● In use by Lead Researcher

This prevents confusing manual interaction with autonomous execution.

---

54. Manual + Agent Interaction

A user should still be able to manually open a profile.

Example:

Client A

[ Launch Browser ]
[ Run Agent ]

If the profile is currently locked by an agent:

This profile is currently being used by Lead Researcher.

[ View Agent ]
[ Wait ]

The underlying session/profile locking system handles enforcement.

---

55. Activity Timeline

Each profile should have an activity timeline.

Example:

Client A

10:02  Profile launched
10:03  Agent started
10:04  Website opened
10:05  Task completed
10:05  Profile closed

This makes autonomous activity understandable.

---

56. Search

As the application grows, global search should support:

Profiles
Agents
Tasks
Activity
Approvals

Example:

Search Keres...

"Client A"

returns:

Profile: Client A
Agent: Client A Monitor
Tasks: 4
Activity: 28 events

---

57. Global Command Bar

Power users can have a command bar.

Example:

⌘ / Ctrl + K

Actions:

Create profile
Launch profile
Create task
Create agent
Open activity
Open settings

This speeds up advanced workflows without cluttering the normal interface.

---

58. Responsive Desktop Layout

The desktop UI should support:

Small laptop
Standard desktop
Large monitor

The interface should not depend on enormous screen real estate.

---

59. PWA Compatibility

The same design language should extend to the Keres PWA.

The PWA should prioritize:

Activity
Approvals
Notifications
Agent status
Task status
Profile status

It does not need to reproduce every desktop feature.

---

60. Mobile Philosophy

The PWA is primarily a control and monitoring interface.

Desktop remains the primary environment for:

Browser interaction
Profile creation
Advanced configuration
Development
Heavy automation

Mobile should focus on:

Monitor
Approve
Pause
Resume
Review
Notify

---

61. Accessibility

The UI must support:

- Keyboard navigation
- Screen readers
- Clear focus states
- Sufficient contrast
- Reduced motion
- Semantic controls
- Accessible status indicators
- Accessible error messages

---

62. Security UX

Sensitive actions should always communicate what will happen.

Example:

Send message?

This will send the following message to John:

"..."

[ Cancel ]
[ Send ]

Never hide consequential actions behind ambiguous buttons.

---

63. Confirmation Strategy

Do not ask for confirmation for everything.

Use confirmation when:

Action is irreversible
Action affects external parties
Action exposes sensitive information
Action has financial consequences
Action changes security settings

Routine safe actions should remain frictionless.

---

64. Audit Visibility

Users should be able to understand:

Who
did what
when
using which profile
through which agent

Example:

Today, 10:42 AM

Lead Researcher
used Client A
to complete "Daily prospect check".

The underlying Audit Architecture stores the detailed event.

---

65. Agent UX Architecture

                    Agent UI
                       │
          ┌────────────┼────────────┐
          ▼            ▼            ▼
        Goal       Permissions    Schedule
          │            │            │
          └────────────┼────────────┘
                       ▼
                  Agent Runtime
                       │
                 Task Execution
                       │
                 Keres Browser

The UI should never need to understand the internal execution graph.

---

66. Desktop Architecture

React UI
   │
   ▼
Frontend Application State
   │
   ▼
Tauri Commands / API
   │
   ▼
Keres Core
   │
   ├── Profiles
   ├── Runtime
   ├── Sessions
   ├── Automation
   ├── Agents
   ├── Tasks
   ├── Scheduler
   ├── Notifications
   └── Connectors

---

67. UX Boundary

The UI should communicate with Keres through stable application APIs.

It should not directly manipulate:

Browser processes
Engine internals
MCP transports
Profile files
Runtime processes

Those responsibilities belong to the backend architecture.

---

68. State Management

The frontend should have a predictable state model for:

Profiles
Agents
Tasks
Sessions
Activity
Approvals
Notifications
Settings

Live states should update through application events rather than constant polling where practical.

---

69. Real-Time Events

The UI should receive events such as:

profile.started
profile.stopped
agent.started
agent.progress
agent.waiting
agent.completed
agent.failed
task.started
task.completed
approval.required
notification.created

These should map cleanly to user-facing states.

---

70. Loading States

Every major operation should have an intentional loading state.

Examples:

Creating profile...
Launching browser...
Starting agent...
Checking connection...
Loading activity...

Avoid blank screens or frozen controls.

---

71. Offline Behavior

Because Keres may operate locally, the desktop UI should remain useful when disconnected from external services.

Local functionality should continue where possible.

The UI should clearly distinguish:

Local
Connected
Offline
Unavailable

---

72. Error Boundary

The application should gracefully handle frontend failures.

A fatal UI error should provide:

Something went wrong.

Keres is still running, but this screen could not be loaded.

[ Reload ]
[ Open diagnostics ]

---

73. Settings

Settings should be organized by user intent.

Recommended:

General
Appearance
Browser
Profiles
Automation
Agents
AI Providers
Notifications
Security
Advanced
Developer

Do not mirror the backend architecture one-to-one.

---

74. Advanced Settings

Advanced settings may expose:

Engine versions
Runtime directories
Developer endpoints
Debug logging
MCP configuration
Automation diagnostics
Experimental features

These should be clearly labeled as advanced.

---

75. Experimental Features

Experimental functionality should be visually separated.

Example:

Experimental

These features may change or be removed.

[ Enable experimental agent tools ]

This protects the primary product experience.

---

76. Design Consistency

Desktop, PWA, and future remote interfaces should share:

Design tokens
Component semantics
Status language
Agent terminology
Profile terminology
Task terminology
Permission terminology

A user should not have to learn a different Keres on every device.

---

77. Terminology

Use simple terms consistently.

Prefer:

Profile
Agent
Task
Schedule
Approval
Activity
Connection
Browser

Avoid exposing:

Runtime Instance
Execution Context
MCP Invocation
Engine Provider
Fingerprint Vector
Transport Layer

unless in advanced/developer views.

---

78. Product Language

Keres should speak in outcomes.

Instead of:

«"MCP tool invocation succeeded."»

say:

«"Agent opened the website."»

Instead of:

«"Profile runtime terminated successfully."»

say:

«"Profile closed."»

Instead of:

«"Permission policy blocked tool execution."»

say:

«"The agent needs your approval before continuing."»

---

79. Enterprise-Grade Does Not Mean Complex

Enterprise-grade should mean:

Reliable
Predictable
Secure
Auditable
Consistent
Professional

It should not mean:

More menus
More settings
More dashboards
More technical terminology

---

80. Core UX Rule

Every screen should answer:

What am I looking at?
What can I do?
What happens next?

If the user cannot answer those questions quickly, the interface should be simplified.

---

81. Stage 14 Deliverables

Stage 14 should produce:

Core UX

- Design system
- Application shell
- Navigation
- Home dashboard
- Profile UX
- Profile creation
- Profile details
- Activity center
- Settings

Agent UX

- Agent creation
- Agent dashboard
- Agent status
- Agent activity
- Agent permissions
- Agent approval flow
- Agent scheduling
- Agent task management
- Agent templates

Task UX

- Natural-language task creation
- Structured task configuration
- Scheduling interface
- Task status
- Task history
- Retry/resume controls

Notifications

- Notification center
- In-app notifications
- Browser/PWA notifications
- Approval notifications
- Error notifications

Enterprise

- Organization dashboard
- Teams
- Users
- Roles
- Audit visibility
- Policy visibility

Developer

- Advanced mode
- Diagnostics
- Runtime information
- Engine information
- Logs
- Developer controls

---

82. Exit Criteria

Stage 14 is complete when:

- Keres has a polished desktop application shell.
- Users can create profiles without understanding browser internals.
- Users can launch profiles easily.
- Users can create agents through natural language.
- Users can configure agents through simple choices.
- Users can create scheduled tasks without writing code.
- Users can see agent progress.
- Users can approve sensitive agent actions.
- Users can pause and resume agents.
- Users can understand task failures.
- Users can view activity history.
- Users can configure notifications.
- The PWA can provide monitoring and approval experiences.
- Advanced technical controls remain available.
- Normal users are not exposed to unnecessary technical complexity.
- Desktop and PWA terminology remain consistent.
- Enterprise functionality feels professional rather than overwhelming.
- The UI communicates consequential actions clearly.
- The design system is consistent across the application.
- Agent functionality feels like a native part of Keres rather than an external tool bolted onto the browser.

---

83. Final Experience

The intended Keres experience should ultimately look like:

                         KERES
                           │
          ┌────────────────┼────────────────┐
          │                │                │
       Profiles          Agents           Tasks
          │                │                │
          │                │                │
          └────────────────┼────────────────┘
                           │
                       Activity
                           │
                    Notifications
                           │
                       Approvals

The user does not need to know that underneath this simple interface exists:

Chromium
Gecko
Runtime Manager
Profiles
Sessions
Automation API
MCP
Playwright
Scheduler
Agent Runtime
Permissions
Connectors
Audit System

That complexity belongs to the architecture.

The product experience should remain simple.

---

84. Architectural Rule

«Keres should expose capabilities, not implementation complexity.»

A user should think:

«"I want this profile to do this task."»

not:

«"Which runtime, engine, MCP transport, automation protocol, scheduler, and execution context do I need to configure?"»

Keres should make the second question unnecessary.