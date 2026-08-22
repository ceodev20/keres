Stage 13 — Compatibility & Detection Lab

Keres Browser

---

1. Purpose

Stage 13 creates the testing and validation layer for Keres browser behavior across:

- Chromium
- Gecko
- Engine variants
- Browser profiles
- Fingerprint configuration
- Web APIs
- Automation
- Network behavior
- Browser identity consistency

The purpose is not to build a system that promises to make Keres "undetectable."

The purpose is to make Keres measurable, consistent, regression-tested, and technically honest.

The core principle is:

«If Keres changes browser behavior, we should be able to measure the change before shipping it.»

---

2. Why This Stage Exists

Stages 4–12 establish the browser platform:

Chromium
Gecko
Profiles
Fingerprint Architecture
Network
Sessions
Automation
MCP
Playwright

At this point, Keres has many interacting components.

A change to one component can unintentionally affect another.

For example:

Engine Update
      ↓
WebGL Behavior Changes
      ↓
Fingerprint Changes
      ↓
Profile Consistency Changes
      ↓
Automation Behavior Changes

Stage 13 provides the laboratory needed to detect these regressions.

---

3. Architectural Position

                     Keres
                       │
        ┌──────────────┼──────────────┐
        │              │              │
      Engine         Profile       Automation
        │              │              │
        └──────────────┼──────────────┘
                       │
                       ▼
             Compatibility Lab
                       │
        ┌──────────────┼──────────────┐
        ▼              ▼              ▼
   Browser Tests   Identity Tests   Automation Tests
        │              │              │
        └──────────────┼──────────────┘
                       ▼
                 Test Results
                       │
                       ▼
                 Regression Data

The Compatibility Lab should remain separate from the production runtime.

---

4. What Stage 13 Owns

Stage 13 owns:

- Browser compatibility tests
- Engine compatibility tests
- Fingerprint consistency tests
- Web API tests
- Rendering tests
- WebGL tests
- Canvas tests
- Font tests
- Media capability tests
- WebRTC tests
- Locale/timezone tests
- Screen characteristics
- Hardware characteristics
- Automation behavior tests
- MCP compatibility regression tests
- Playwright compatibility regression tests
- Version regression tests
- Cross-engine comparisons
- Test fixtures
- Test baselines
- Compatibility reports
- Regression detection

---

5. What Stage 13 Does Not Own

Stage 13 does not own:

- Production browser engines
- Profile management
- Runtime lifecycle
- Agent reasoning
- MCP implementation
- Playwright implementation
- Network architecture
- Production fingerprint generation

It tests those systems.

It does not replace them.

---

6. Detection Philosophy

Keres should never define success as:

«"No website can detect Keres."»

That is technically unrealistic.

Instead, Keres measures:

Consistency
Compatibility
Stability
Predictability
Regression

The goal is to make each profile behave according to its declared configuration without unintended contradictions.

---

7. Compatibility vs Detection

These are related but distinct.

Compatibility

Does the browser behave correctly?

JavaScript
CSS
Web APIs
Media
Storage
Navigation
Automation

Identity Consistency

Do the browser characteristics make sense together?

OS
Browser
Locale
Timezone
Fonts
Screen
WebGL
Hardware
Media

Detection Research

How do real-world detection mechanisms react to the browser?

This is useful for measuring changes, but Keres should not promise universal bypass.

---

8. Laboratory Architecture

┌──────────────────────────────────────┐
│          Compatibility Lab           │
│                                      │
│ Test Runner                          │
│ Test Profiles                        │
│ Test Engines                         │
│ Test Pages                           │
│ Measurement Collectors               │
│ Baseline Store                       │
│ Regression Analyzer                  │
│ Report Generator                     │
└──────────────────┬───────────────────┘
                   │
          ┌────────┴────────┐
          ▼                 ▼
      Chromium            Gecko
          │                 │
          └────────┬────────┘
                   ▼
             Measurements
                   │
                   ▼
             Test Results

---

9. Test Runner

The lab needs a unified test runner capable of executing the same test suite against different configurations.

Conceptually:

Test
 │
 ├── Chromium
 │
 ├── Gecko
 │
 ├── Profile A
 │
 └── Profile B

This allows meaningful comparisons.

---

10. Test Matrix

The test matrix should eventually include dimensions such as:

Engine
Engine Version
OS
Profile Configuration
Locale
Timezone
Network Configuration
Display Configuration
Automation Mode

Example:

Chromium
+
Windows profile
+
en-US
+
America/New_York

versus:

Gecko
+
Windows profile
+
en-US
+
America/New_York

---

11. Test Profiles

Testing should use deterministic profiles.

Each test profile should have:

Profile ID
Engine
OS Identity
Locale
Timezone
Screen Configuration
Hardware Configuration
Network Configuration
Fingerprint Seed

The exact schema should reuse the production Profile Architecture.

---

12. Deterministic Test Seeds

Fingerprint and identity tests require reproducibility.

Therefore test profiles should support deterministic seeds.

Example:

Test Profile A
Seed = 12345

Running the same test again should produce the same expected identity unless the underlying engine intentionally changes.

---

13. Baseline System

The lab needs a baseline system.

Conceptually:

Known Good Version
        ↓
Baseline
        ↓
Current Version
        ↓
Comparison

A baseline should record expected behavior rather than merely storing screenshots.

---

14. Baseline Categories

Baselines may cover:

API behavior
Rendering behavior
WebGL output
Canvas behavior
Font availability
Media capabilities
Navigator values
Screen values
Timezone
Locale
Storage behavior
Automation behavior

---

15. Fingerprint Snapshot

A test should be able to produce a structured fingerprint snapshot.

Conceptually:

{
  "browser": {},
  "screen": {},
  "webgl": {},
  "canvas": {},
  "fonts": {},
  "media": {},
  "locale": {},
  "timezone": {},
  "hardware": {}
}

The exact schema should be owned by the Fingerprint Architecture.

The lab consumes it for testing.

---

16. Browser Identity Consistency

The lab should test whether related properties make sense together.

Example:

OS
 ↓
Browser
 ↓
Fonts
 ↓
WebGL
 ↓
Screen
 ↓
Locale
 ↓
Hardware

The test should identify contradictions rather than simply count how many properties are different.

---

17. Example Consistency Test

Suppose a profile declares:

OS = Windows

but exposes characteristics strongly associated with another platform.

The lab should report:

IDENTITY_INCONSISTENCY

rather than silently accepting the profile.

---

18. WebGL Testing

WebGL behavior should be measured.

Tests may collect:

Vendor
Renderer
Version
Extensions
Supported capabilities
Limits
Rendering behavior

The purpose is to ensure that Keres' configuration produces a coherent result.

---

19. WebGL Regression Testing

Example:

Baseline
Renderer = X
Extensions = Y
Limits = Z

After an engine update:

Renderer = X
Extensions = Y
Limits = W

The lab identifies:

WEBGL_REGRESSION

for investigation.

---

20. Canvas Testing

Canvas behavior should be tested across:

2D canvas
Text rendering
Image rendering
Pixel output
WebGL canvas

The lab should detect unexpected changes.

Canvas tests must account for legitimate platform differences.

A pixel-level difference does not automatically mean a failure.

---

21. Fonts

Font tests should measure:

Expected fonts
Available fonts
Font fallback
Rendering behavior
Platform-specific differences

The goal is consistency with the profile's declared environment.

---

22. Media Capabilities

Media behavior should be tested.

Examples:

Audio codecs
Video codecs
MediaDevices
Camera availability
Microphone availability
Media capabilities

The lab should distinguish:

Expected unavailable
Unexpected unavailable
Unexpected available

---

23. WebRTC

WebRTC testing should verify:

RTCPeerConnection
ICE behavior
Media device exposure
Network behavior
Permission behavior

Tests should focus on correctness and consistency.

---

24. Navigator APIs

Important browser APIs include:

navigator.userAgent
navigator.platform
navigator.language
navigator.languages
navigator.hardwareConcurrency
navigator.deviceMemory
navigator.maxTouchPoints
navigator.webdriver

The lab should verify that these values agree with the selected profile and engine.

---

25. Screen APIs

Test:

screen.width
screen.height
screen.availWidth
screen.availHeight
devicePixelRatio
colorDepth
pixelDepth

The values should form a coherent configuration.

---

26. Locale and Timezone

Tests should verify consistency between:

Browser locale
Language
Timezone
Date formatting
Number formatting
Intl APIs

Example:

Locale = en-US
Timezone = America/New_York

should produce coherent JavaScript internationalization behavior.

---

27. Hardware Characteristics

Where exposed by the browser, test:

CPU concurrency
Memory information
Touch capability
GPU information
Device characteristics

These should be treated as a coherent group.

---

28. Permissions

Test browser permission behavior for:

Camera
Microphone
Location
Notifications
Clipboard
Storage

The expected behavior must be determined by profile and user policy.

---

29. Storage

Test:

Cookies
LocalStorage
SessionStorage
IndexedDB
Cache
Service Workers

The test must verify profile isolation.

---

30. Profile Isolation Test

Example:

Profile A
  ↓
Set cookie X

Profile B
  ↓
Check cookie X

Expected:

Cookie X does not exist in Profile B.

This is one of the most important regression tests in Keres.

---

31. Network Tests

The lab should verify:

Direct connection
HTTP proxy
HTTPS proxy
SOCKS5
Proxy authentication
DNS behavior

The goal is to ensure the selected network configuration is actually being used.

---

32. Network Identity Consistency

Where applicable, the lab should compare:

Configured timezone
Locale
Network region
Browser identity

and report obvious inconsistencies for investigation.

The system should not claim that these values can always be perfectly aligned.

---

33. Automation Tests

The lab must verify that automation works without unexpectedly changing browser behavior.

Tests should cover:

Navigation
Click
Fill
Type
Keyboard
Mouse
Snapshot
Screenshot
Evaluation

---

34. Automation Signal Tests

Some automation environments expose browser signals.

The lab may measure known automation-related behavior such as:

webdriver-related APIs
automation configuration
browser launch characteristics

The purpose is regression detection.

It is not a promise that all automation detection mechanisms can be bypassed.

---

35. MCP Regression Tests

Stage 11 MCP behavior should be tested here.

Example:

Agent
 ↓
MCP
 ↓
browser.navigate
 ↓
Automation API
 ↓
Browser

The lab verifies that MCP still behaves correctly after engine/runtime changes.

---

36. Playwright Regression Tests

Stage 12 compatibility should also be tested.

Example:

Playwright
 ↓
Keres Adapter
 ↓
Automation API
 ↓
Browser

The same automation workflow should be tested against supported engines.

---

37. Cross-Engine Testing

A central purpose of Stage 13 is comparing:

Chromium

and:

Gecko

under equivalent profile configurations.

The lab should identify meaningful differences.

It should not assume the engines must be byte-for-byte identical.

---

38. Engine Capability Matrix

The lab should generate a capability matrix.

Example:

| Capability      | Chromium | Gecko |
|-----------------|----------|-------|
| Navigation      | Pass     | Pass  |
| WebGL           | Pass     | Pass  |
| Screenshot      | Pass     | Pass  |
| PDF             | Pass     | N/A   |
| Network Control | Pass     | Pass  |

This matrix should be generated from actual tests where possible.

---

39. Compatibility Categories

Each test should have a clear status:

PASS
FAIL
WARNING
UNSUPPORTED
EXPECTED_DIFFERENCE

This prevents legitimate engine differences from being treated as bugs.

---

40. Regression Detection

A regression occurs when a previously accepted behavior unexpectedly changes.

Example:

Version 1
WebGL = PASS

Version 2
WebGL = FAIL

The lab should automatically flag the change.

---

41. Severity

Regression severity may be classified as:

INFO
LOW
MEDIUM
HIGH
CRITICAL

Examples:

Changed browser title behavior
→ LOW

Profile isolation failure
→ CRITICAL

Unexpected permission exposure
→ CRITICAL

---

42. Regression Reports

A report should explain:

Test
Expected
Actual
Difference
Engine
Version
Profile
Severity
Reproduction

Example:

WEBGL_RENDERER_CHANGED

Engine: Chromium
Version: 141
Profile: windows-default

Expected:
Renderer A

Actual:
Renderer B

Severity:
Medium

---

43. No Black-Box Scoring

Avoid creating a simplistic score such as:

Keres Detection Score = 94%

Such a score can be misleading.

Instead, provide concrete measurements.

Users and developers can understand:

What changed?
Why?
Where?

---

44. Test Fixtures

Tests should use controlled pages.

Examples:

about:blank
Local test server
Static HTML fixtures
Web API fixtures
Rendering fixtures
Storage fixtures
Network fixtures

The lab should avoid depending entirely on third-party websites.

---

45. Local Test Server

Keres should maintain a dedicated local test server for browser tests.

Conceptually:

Keres Test Runner
      ↓
Local Test Server
      ↓
Browser

This makes tests deterministic and reduces dependency on internet availability.

---

46. External Compatibility Tests

External websites may still be useful for supplementary testing.

However:

«External websites must never be the only source of truth for Keres compatibility.»

Their behavior can change without notice.

---

47. Detection Research Harness

Keres may maintain an isolated research harness for studying browser behavior under real-world detection techniques.

The harness should record:

Test
Environment
Configuration
Observed result
Date
Engine
Version

It should be used for research and regression analysis.

---

48. Detection Claims

Keres documentation should avoid statements such as:

"Undetectable"
"Impossible to fingerprint"
"Guaranteed to bypass detection"

Instead:

"Tested against..."
"Observed behavior..."
"Compatible with..."
"Known limitation..."

This keeps the product technically credible.

---

49. Privacy

The Compatibility Lab may collect sensitive browser data during tests.

Test results should therefore be treated carefully.

Avoid storing:

Real user cookies
Real authentication tokens
Private browsing data
Production profile contents

Use dedicated test profiles.

---

50. Production Separation

The lab must never mutate production profiles.

Production
    │
    X
    │
Compatibility Lab

Instead:

Production Profile
       ↓
Safe Test Clone
       ↓
Compatibility Lab

where needed.

---

51. Test Profile Factory

Keres should eventually provide:

Test Profile Factory

that creates deterministic profiles for testing.

Example:

create_test_profile(
    engine = chromium,
    platform = windows,
    locale = en-US,
    timezone = America/New_York
)

The factory should use the production profile schema.

---

52. Snapshot Storage

The lab should store structured test snapshots.

Conceptually:

tests/
├── chromium/
│   ├── version-140/
│   └── version-141/
│
├── gecko/
│   ├── version-141/
│   └── version-142/
│
└── profiles/
    ├── windows/
    └── macos/

The exact repository structure may differ.

---

53. Test Data Versioning

Baselines should be versioned.

A baseline should identify:

Keres version
Engine version
Test suite version
Operating system
Test profile version

This makes regressions reproducible.

---

54. CI Integration

Stage 13 should integrate with CI.

Every important engine/runtime change should trigger relevant compatibility tests.

Conceptually:

Code Change
     ↓
Build
     ↓
Unit Tests
     ↓
Compatibility Lab
     ↓
Regression Analysis
     ↓
Release Decision

---

55. Engine Update Pipeline

Engine updates should automatically run:

Compatibility Tests
Fingerprint Tests
Automation Tests
MCP Tests
Playwright Tests

before being accepted.

---

56. Release Gate

Critical failures should block release.

Example:

Profile Isolation
FAIL
       ↓
Release BLOCKED

while:

Minor Rendering Difference
WARNING
       ↓
Review Required

---

57. Automated Regression Comparison

The system should compare:

Previous accepted baseline

against:

Current candidate

and produce a diff.

Conceptually:

Baseline
   │
   ├── Navigator: unchanged
   ├── WebGL: changed
   ├── Canvas: unchanged
   └── Fonts: unchanged

---

58. Rendering Tests

Rendering tests should measure important browser rendering behavior.

Potential areas:

Canvas
WebGL
CSS
Fonts
SVG
Images
Video

Visual regression tests should allow for expected platform-specific variation.

---

59. Visual Baselines

Where screenshots are used, the system should support tolerance thresholds.

A tiny antialiasing difference should not automatically fail a test.

The system should distinguish:

Expected rendering variance

from:

Unexpected rendering regression

---

60. Browser API Coverage

The lab should maintain a growing list of important browser APIs.

Examples:

Navigator
Screen
Intl
WebGL
Canvas
MediaDevices
WebRTC
Storage
Permissions
Clipboard
Notifications
WebSockets
Service Workers

New APIs can be added as Keres evolves.

---

61. Test Metadata

Every test should identify:

Test ID
Category
Engine
Version
Platform
Profile
Required Capability
Expected Result
Actual Result
Severity

This makes results machine-readable.

---

62. Machine-Readable Results

Results should be exportable as structured data.

Conceptually:

{
  "test_id": "webgl.renderer",
  "engine": "chromium",
  "status": "pass",
  "severity": "info"
}

This allows CI and release tooling to consume results automatically.

---

63. Human-Readable Reports

Developers should also receive readable reports.

Example:

Keres Compatibility Report

Engine: Chromium 141
Platform: Windows
Profile: Test-Windows-01

Passed:       182
Failed:         2
Warnings:       5
Unsupported:    7

Critical:
0

High:
1

---

64. Developer UX

The lab should make debugging easy.

A developer should be able to answer:

What changed?
Which engine?
Which version?
Which profile?
Which test?
Can I reproduce it?

without manually inspecting dozens of logs.

---

65. CLI

Technical users should eventually be able to run commands such as:

keres test compatibility

keres test fingerprint

keres test engine chromium

keres test engine gecko

keres test regression

The exact command structure can be finalized during implementation.

---

66. Desktop UX

The desktop application should eventually provide a simple diagnostics interface.

Instead of exposing hundreds of tests:

Diagnostics
├── Browser Health
├── Profile Health
├── Compatibility
├── Automation
└── Network

Advanced users can expand the detailed results.

This follows Keres' choices-first philosophy.

---

67. Choices-First Diagnostics

Normal users should see:

Browser Health

✓ Browser engine healthy
✓ Profile healthy
✓ Network healthy
✓ Storage healthy
✓ Automation healthy

rather than:

WebGL Vendor
Canvas Hash
Navigator Property
CDP Target
BiDi Context

Technical information remains available under advanced diagnostics.

---

68. Enterprise Diagnostics

Enterprise administrators may eventually see:

Organization
 ↓
Machine
 ↓
Keres Version
 ↓
Engine Version
 ↓
Profile Health
 ↓
Compatibility Health

without exposing private browsing contents.

---

69. Security Testing

Stage 13 should include security-oriented browser tests.

Examples:

Profile isolation
Filesystem isolation
Permission enforcement
MCP authorization
Remote authentication
Session ownership
Secret protection

These should be release-blocking where appropriate.

---

70. Agent Safety Testing

Because Keres will eventually support autonomous agents, the lab should test:

Agent
 ↓
MCP
 ↓
Sensitive Tool
 ↓
Permission
 ↓
Approval

and verify that an agent cannot bypass approval through another interface.

---

71. Cross-Interface Testing

The same action should produce consistent security behavior regardless of origin.

For example:

Keres UI
MCP
Playwright
Agent Runtime
CLI

must all respect the same underlying authorization rules.

The Automation API and permission architecture remain the enforcement point.

---

72. Test Architecture

                Test Runner
                    │
          ┌─────────┼─────────┐
          │         │         │
       Engine    Profile   Interface
        Tests     Tests      Tests
          │         │         │
          └─────────┼─────────┘
                    ▼
              Measurements
                    │
                    ▼
               Comparison
                    │
             ┌──────┴──────┐
             ▼             ▼
          Baseline       Current
             │             │
             └──────┬──────┘
                    ▼
              Regression
                    │
                    ▼
                 Report

---

73. Stage 13 Deliverables

The stage should produce:

Compatibility

- Browser API test suite
- Engine compatibility suite
- Rendering tests
- Storage tests
- Permission tests
- Network tests

Identity

- Fingerprint snapshot tests
- WebGL tests
- Canvas tests
- Font tests
- Media tests
- Hardware tests
- Locale/timezone tests
- Identity consistency tests

Automation

- Automation regression suite
- MCP regression suite
- Playwright regression suite

Infrastructure

- Test profile factory
- Test runner
- Baseline system
- Regression analyzer
- Machine-readable reports
- Human-readable reports
- CI integration

---

74. What Stage 13 Should Enable

After Stage 13, Keres development should be able to follow this loop:

Implement
   ↓
Test
   ↓
Measure
   ↓
Compare
   ↓
Investigate
   ↓
Fix
   ↓
Baseline

rather than:

Implement
   ↓
Hope
   ↓
Release

---

75. Exit Criteria

Stage 13 is complete when:

- A unified compatibility test runner exists.
- Chromium and Gecko can be tested through the same framework.
- Deterministic test profiles can be created.
- Browser API compatibility is measurable.
- WebGL behavior is measurable.
- Canvas behavior is measurable.
- Font behavior is measurable.
- Media capabilities are measurable.
- WebRTC behavior is measurable.
- Locale and timezone behavior is measurable.
- Hardware characteristics are measurable.
- Storage isolation is tested.
- Network behavior is tested.
- Automation behavior is tested.
- MCP behavior is regression-tested.
- Playwright behavior is regression-tested.
- Cross-engine differences are measurable.
- Baselines can be created and versioned.
- Regressions can be detected automatically.
- Results can be consumed by CI.
- Human-readable diagnostic reports exist.
- Critical security regressions can block releases.
- Production profiles are isolated from test environments.
- The lab does not make "undetectable" claims.
- Detection research is treated as measurement rather than a guarantee.
- Engine updates can be validated before release.

---

76. Final Architecture After Stage 13

                         KERES
                           │
        ┌──────────────────┼──────────────────┐
        │                  │                  │
     Chromium             Gecko           Interfaces
        │                  │                  │
        └──────────────────┼──────────────────┘
                           │
                    Keres Runtime
                           │
                    Automation API
                           │
          ┌────────────────┼────────────────┐
          │                │                │
         MCP          Playwright           UI
          │                │                │
          └────────────────┼────────────────┘
                           │
                           ▼
                 Compatibility Lab
                           │
        ┌──────────────────┼──────────────────┐
        ▼                  ▼                  ▼
    API Tests        Identity Tests     Automation Tests
        │                  │                  │
        └──────────────────┼──────────────────┘
                           ▼
                    Baseline System
                           │
                           ▼
                  Regression Analyzer
                           │
                           ▼
                    Release Gate

---

77. Architectural Rule

«Stage 13 does not make Keres invisible. It makes Keres measurable.»

That distinction is important.

Keres should know exactly what its engines, profiles, automation interfaces, and browser identities are doing.

When an engine changes, Keres should be able to tell us what changed.

When a fingerprint configuration changes, Keres should be able to tell us whether the resulting browser identity remains coherent.

When MCP or Playwright changes, Keres should be able to tell us whether browser automation still works.

That gives Keres the engineering foundation required for the later Desktop + Agent UX and Autonomous Agent Runtime stages without relying on assumptions about how the browser behaves.