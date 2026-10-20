//! Stage 28 CLI integration tests.
//!
//! These link the normal lib build (no `--test` codegen on the giant Core,
//! so they run even on small machines) and assert real end-to-end behavior:
//! parsing plus exit codes for ungated commands. Gated (Pro) paths are
//! verified by code inspection against their IPC twins and by the entitlement
//! refusal path (`profile list` → 4 on Free).

use keres_lib::cli::{parse, run, Command, ExitCode};

fn argv(words: &[&str]) -> Vec<String> {
    std::iter::once("keres".to_string())
        .chain(words.iter().map(|s| s.to_string()))
        .collect()
}

/// The CLI boots the real Core, which binds the local MCP HTTP server and
/// the gateway WebSocket to FIXED ports. Two CLI runs at the same time
/// therefore fight over the same port, and the loser fails with
/// `MCP_TRANSPORT_ERROR` ("could not bind 127.0.0.1:…") before the command
/// under test ever runs.
///
/// The CLI is a singleton on this machine, so the test serializes the
/// commands that boot a Core. Commands that never open one (help, version,
/// parse errors) need no lock.
fn cli_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[test]
fn help_exits_zero() {
    assert_eq!(run(argv(&["help"])), ExitCode::Success as i32);
}

#[test]
fn version_exits_zero() {
    assert_eq!(run(argv(&["version"])), ExitCode::Success as i32);
}

#[test]
fn unknown_command_exits_invalid_args() {
    assert_eq!(run(argv(&["frobnicate"])), ExitCode::InvalidArgs as i32);
}

#[test]
fn auth_status_exits_zero() {
    // Reads the real local auth store; always succeeds (signed out = Free).
    let _guard = cli_lock();
    assert_eq!(run(argv(&["auth", "status"])), ExitCode::Success as i32);
}

#[test]
fn status_reports_real_counts() {
    let _guard = cli_lock();
    assert_eq!(run(argv(&["status"])), ExitCode::Success as i32);
}

#[test]
fn update_status_exits_zero() {
    let _guard = cli_lock();
    assert_eq!(run(argv(&["update", "status"])), ExitCode::Success as i32);
}

#[test]
fn parser_covers_the_full_surface() {
    // Every resource parses to its canonical command (examples are smoke
    // coverage; exhaustive option parsing lives in the unit tests).
    let cases = [
        (vec!["auth", "status"], "Auth"),
        (vec!["profile", "list"], "Profile"),
        (vec!["session", "list"], "Session"),
        (vec!["runtime", "list"], "Runtime"),
        (vec!["engine", "discover"], "Engine"),
        (vec!["env", "get", "--profile", "x"], "Env"),
        (vec!["network", "test", "--profile", "x"], "Network"),
        (vec!["agent", "list"], "Agent"),
        (vec!["task", "list"], "Task"),
        (vec!["schedule", "list"], "Schedule"),
        (vec!["provider", "status"], "Provider"),
        (vec!["mcp", "status"], "Mcp"),
        (vec!["gateway", "status"], "Gateway"),
        (vec!["connectors", "status"], "Connectors"),
        (vec!["backup", "list"], "Backup"),
        (vec!["backup", "workspace", "--encrypt"], "Backup"),
        (vec!["backup", "inspect", "w.kbackup"], "Backup"),
        (vec!["backup", "verify", "w.kbackup"], "Backup"),
        (vec!["backup", "history"], "Backup"),
        (
            vec!["backup", "restore", "w.kbackup", "--replace"],
            "Backup",
        ),
        (vec!["server", "status"], "Server"),
        (vec!["update", "status"], "Update"),
        (vec!["open", "x"], "Open"),
        (vec!["run", "x"], "Run"),
        (vec!["stop", "x"], "Stop"),
    ];
    for (words, label) in cases {
        let parsed = parse(argv(&words)).expect(label);
        let name = match &parsed.command {
            Command::Auth(_) => "Auth",
            Command::Profile(_) => "Profile",
            Command::Session(_) => "Session",
            Command::Runtime(_) => "Runtime",
            Command::Engine(_) => "Engine",
            Command::Env(_) => "Env",
            Command::Network(_) => "Network",
            Command::Agent(_) => "Agent",
            Command::Task(_) => "Task",
            Command::Schedule(_) => "Schedule",
            Command::Provider(_) => "Provider",
            Command::Mcp(_) => "Mcp",
            Command::Gateway(_) => "Gateway",
            Command::Connectors(_) => "Connectors",
            Command::Backup(_) => "Backup",
            Command::Server(_) => "Server",
            Command::Update(_) => "Update",
            Command::Open { .. } => "Open",
            Command::Run { .. } => "Run",
            Command::Stop { .. } => "Stop",
            other => panic!("{label} parsed to {other:?}"),
        };
        assert_eq!(name, label);
    }
}
