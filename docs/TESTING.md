````markdown
# Keres Browser — Testing

**Version:** 1.0  
**Status:** Planning  
**Date:** August 2026

---

## 1. Testing Principles

Keres must be tested at multiple levels.

```text
Unit
  ↓
Integration
  ↓
Runtime
  ↓
End-to-End
```
````

A feature is not complete because it compiles.

---

## 2. Unit Tests

Test individual components in isolation.

Examples:

- Profile validation
- Configuration
- Storage operations
- Runtime state
- Network configuration
- Error handling
- Permission checks

---

## 3. Integration Tests

Test interactions between Keres components.

Examples:

- Profile Manager + Storage
- Runtime + Profile Manager
- Runtime + Engine Manager
- Automation + Browser Engine
- MCP + Automation API
- Tauri API + Rust Runtime

---

## 4. Runtime Tests

Verify real browser lifecycle behavior.

Test:

- Browser launch
- Browser shutdown
- Profile loading
- Profile isolation
- Process monitoring
- Crash handling
- Session management
- Engine selection

---

## 5. Browser Tests

Both engines must be tested independently.

### Chromium

Test:

- Startup
- Profile persistence
- Automation
- Network configuration
- Browser functionality

### Gecko

Test:

- Startup
- Profile persistence
- Automation
- Network configuration
- Browser functionality

---

## 6. Profile Isolation Tests

Verify that profiles cannot accidentally share:

- Cookies
- Local storage
- Sessions
- Preferences
- Extensions
- Authentication state

Isolation tests are mandatory for profile-system changes.

---

## 7. Automation Tests

Test supported operations such as:

```text
Navigate
Click
Type
Fill
Scroll
Snapshot
Screenshot
Wait
Session management
```

Test both supported engine protocols where applicable.

---

## 8. MCP Tests

Test:

- MCP startup
- Tool discovery
- Tool schemas
- Permission enforcement
- Profile access
- Browser operations
- Invalid requests
- Unauthorized requests
- Session lifecycle

---

## 9. Security Tests

Test:

- IPC validation
- Profile isolation
- Permission boundaries
- Credential protection
- Sensitive-data handling
- Local endpoint exposure
- Process ownership validation

Security tests must be included whenever security-sensitive functionality changes.

---

## 10. UI Tests

Test critical user workflows:

```text
Create Profile
    ↓
Configure
    ↓
Launch
    ↓
Browse
    ↓
Stop
```

Also test:

- Profile deletion
- Error states
- Settings
- AI access
- Multiple active profiles

---

## 11. Cross-Platform Testing

Critical workflows should be tested on:

- Windows
- macOS
- Linux

Platform-specific failures must be isolated rather than worked around with platform-specific hacks.

---

## 12. Regression Testing

Existing functionality must be tested after changes to:

- Browser engines
- Runtime
- Profiles
- Automation
- MCP
- Storage
- Networking

---

## 13. Performance Testing

Measure where relevant:

- Application startup
- Profile launch time
- Browser launch time
- Memory usage
- CPU usage
- Automation latency
- Concurrent profile performance

---

## 14. Failure Testing

Test expected failures such as:

- Missing browser binary
- Browser crash
- Invalid profile
- Invalid configuration
- Network failure
- Port conflict
- Storage failure
- MCP permission denial

Keres must fail safely and leave the system in a valid state.

---

## 15. Definition of Test Completion

A feature is test-complete when:

- Relevant unit tests pass.
- Relevant integration tests pass.
- Critical workflows pass.
- Security implications are tested.
- Existing functionality remains intact.
- Acceptance criteria are satisfied.

> **Tests must verify real behavior, not simply confirm that code executes without errors.**
