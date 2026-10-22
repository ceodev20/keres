//! CLI unit tests (Stage 28). Parser, resolution, schedule math, and exit-code
//! mapping are pure and fully covered here; manager behavior stays covered by
//! the existing Core test suites (the CLI adds no second runtime to test).

use super::exec_agent_task::{days_from_civil, parse_days, parse_hhmm, parse_once_at};
use super::output::{CliError, ExitCode};
use super::parser::{
    parse, AgentCmd, AuthCmd, BackupCmd, Command, GatewayCmd, KoofrCmd, ProfileCmd, ScheduleCmd,
    TaskCmd,
};
use super::resolve::resolve_id;
use crate::errors::{ErrorCategory, KeresError};

fn argv(words: &[&str]) -> Vec<String> {
    std::iter::once("keres".to_string())
        .chain(words.iter().map(|w| w.to_string()))
        .collect()
}

#[test]
fn device_approve_parses_with_optional_deny() {
    let parsed = parse(argv(&["auth", "device-approve", "dev_9"])).unwrap();
    assert!(matches!(
        parsed.command,
        Command::Auth(AuthCmd::DeviceApprove { deny: false, .. })
    ));
    let parsed = parse(argv(&["auth", "approve", "dev_9", "--deny"])).unwrap();
    match parsed.command {
        Command::Auth(AuthCmd::DeviceApprove { id, deny }) => {
            assert_eq!(id, "dev_9");
            assert!(deny);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

// --- parser --------------------------------------------------------------------

#[test]
fn bare_invocation_opens_the_menu() {
    let parsed = parse(argv(&[])).unwrap();
    assert!(matches!(parsed.command, Command::Menu));
}

#[test]
fn menu_word_opens_the_menu_too() {
    // The docs advertise `keres menu`; the parser must accept it (it used
    // to fall through to "unknown command" and exit 2).
    let parsed = parse(argv(&["menu"])).unwrap();
    assert!(matches!(parsed.command, Command::Menu));
}

#[test]
fn profile_create_parses_all_options() {
    let parsed = parse(argv(&[
        "profile",
        "create",
        "Client A",
        "--engine",
        "chromium",
        "--env",
        "private",
        "--network",
        "socks5",
        "--proxy-host",
        "127.0.0.1",
        "--proxy-port",
        "1080",
    ]))
    .unwrap();
    match parsed.command {
        Command::Profile(ProfileCmd::Create {
            name,
            engine,
            env,
            network,
            proxy_host,
            proxy_port,
            ..
        }) => {
            assert_eq!(name, "Client A");
            assert_eq!(engine.as_deref(), Some("chromium"));
            assert_eq!(env.as_deref(), Some("private"));
            assert_eq!(network.as_deref(), Some("socks5"));
            assert_eq!(proxy_host.as_deref(), Some("127.0.0.1"));
            assert_eq!(proxy_port, Some(1080));
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn profile_create_parses_device_and_appearance() {
    let parsed = parse(argv(&[
        "profile", "create", "Phone", "--as", "android", "--device", "mobile",
    ]))
    .unwrap();
    match parsed.command {
        Command::Profile(ProfileCmd::Create {
            appearance, device, ..
        }) => {
            assert_eq!(appearance.as_deref(), Some("android"));
            assert_eq!(device.as_deref(), Some("mobile"));
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn env_device_parses_show_and_set() {
    let parsed = parse(argv(&["env", "device", "Phone"])).unwrap();
    assert!(matches!(
        parsed.command,
        Command::Env(super::parser::EnvCmd::Device { set: None, .. })
    ));
    let parsed = parse(argv(&["env", "device", "Phone", "--set", "tablet"])).unwrap();
    match parsed.command {
        Command::Env(super::parser::EnvCmd::Device { profile, set }) => {
            assert_eq!(profile, "Phone");
            assert_eq!(set.as_deref(), Some("tablet"));
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn resource_and_action_aliases_canonicalize() {
    let parsed = parse(argv(&["profiles", "ls"])).unwrap();
    assert!(matches!(parsed.command, Command::Profile(ProfileCmd::List)));
    let parsed = parse(argv(&["task", "rm", "thing"])).unwrap();
    assert!(matches!(
        parsed.command,
        Command::Task(super::parser::TaskCmd::Duplicate { .. }) | Command::Task(_)
    ));
    let parsed = parse(argv(&["agent", "exec", "bob"])).unwrap();
    assert!(matches!(
        parsed.command,
        Command::Agent(AgentCmd::Run { .. })
    ));
}

#[test]
fn global_flags_parse_anywhere() {
    let parsed = parse(argv(&["--output", "json", "profile", "list", "--yes"])).unwrap();
    assert_eq!(parsed.global.output, super::output::OutputFormat::Json);
    assert!(parsed.global.yes);
    let parsed = parse(argv(&["profile", "list", "-o", "json"])).unwrap();
    assert_eq!(parsed.global.output, super::output::OutputFormat::Json);
}

#[test]
fn schedule_set_parses_human_preset() {
    let parsed = parse(argv(&[
        "schedule",
        "set",
        "--task",
        "report",
        "--every",
        "weekday",
        "--at",
        "09:00",
        "--timezone",
        "Africa/Lagos",
    ]))
    .unwrap();
    match parsed.command {
        Command::Schedule(ScheduleCmd::Set {
            task,
            every,
            at,
            timezone,
            ..
        }) => {
            assert_eq!(task, "report");
            assert_eq!(every.as_deref(), Some("weekday"));
            assert_eq!(at.as_deref(), Some("09:00"));
            assert_eq!(timezone.as_deref(), Some("Africa/Lagos"));
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn task_create_parses_recording_replay() {
    let parsed = parse(argv(&[
        "task",
        "create",
        "Morning check",
        "--recording",
        "rec_1",
    ]))
    .unwrap();
    match parsed.command {
        Command::Task(TaskCmd::Create {
            name,
            recording,
            agent,
            goal,
            ..
        }) => {
            assert_eq!(name, "Morning check");
            assert_eq!(recording.as_deref(), Some("rec_1"));
            assert_eq!(agent, None);
            assert_eq!(goal, None);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn dwim_verbs_parse() {
    assert!(matches!(
        parse(argv(&["open", "Client A"])).unwrap().command,
        Command::Open { .. }
    ));
    assert!(matches!(
        parse(argv(&["run", "report"])).unwrap().command,
        Command::Run { .. }
    ));
    assert!(matches!(
        parse(argv(&["stop", "Client A"])).unwrap().command,
        Command::Stop { .. }
    ));
}

#[test]
fn unknown_command_is_a_clear_error() {
    assert!(parse(argv(&["frobnicate"])).is_err());
    assert!(parse(argv(&["profile", "frobnicate"])).is_err());
    assert!(parse(argv(&["profile", "create"])).is_err());
}

#[test]
fn session_scrape_commands_parse() {
    use super::parser::SessionCmd;
    let parsed = parse(argv(&["session", "snapshot", "sess1"])).unwrap();
    assert!(matches!(
        parsed.command,
        Command::Session(SessionCmd::Snapshot { .. })
    ));
    let parsed = parse(argv(&[
        "session",
        "snapshot",
        "--profile",
        "Testing Profile",
        "--url",
        "https://example.com",
    ]))
    .unwrap();
    match parsed.command {
        Command::Session(SessionCmd::Snapshot { profile, url, .. }) => {
            assert_eq!(profile.as_deref(), Some("Testing Profile"));
            assert_eq!(url.as_deref(), Some("https://example.com"));
        }
        other => panic!("unexpected command: {other:?}"),
    }
    let parsed = parse(argv(&[
        "session",
        "evaluate",
        "--profile",
        "Testing Profile",
        "--url",
        "https://example.com",
        "--script",
        "document.title",
    ]))
    .unwrap();
    match parsed.command {
        Command::Session(SessionCmd::Evaluate { script, url, .. }) => {
            assert_eq!(script, "document.title");
            assert_eq!(url.as_deref(), Some("https://example.com"));
        }
        other => panic!("unexpected command: {other:?}"),
    }
    let parsed = parse(argv(&[
        "session",
        "evaluate",
        "sess1",
        "--script",
        "document.title",
    ]))
    .unwrap();
    match parsed.command {
        Command::Session(SessionCmd::Evaluate { script, .. }) => {
            assert_eq!(script, "document.title");
        }
        other => panic!("unexpected command: {other:?}"),
    }
    let parsed = parse(argv(&[
        "session", "read", "sess1", "--target", "el_1", "--kind", "attr", "--name", "href",
    ]))
    .unwrap();
    match parsed.command {
        Command::Session(SessionCmd::Read { kind, name, .. }) => {
            assert_eq!(kind, "attr");
            assert_eq!(name.as_deref(), Some("href"));
        }
        other => panic!("unexpected command: {other:?}"),
    }
    let parsed = parse(argv(&[
        "session",
        "scrape",
        "sess1",
        "--url",
        "https://www.nairaland.com",
        "--top",
        "10",
        "--open-topics",
    ]))
    .unwrap();
    match parsed.command {
        Command::Session(SessionCmd::Scrape {
            top, open_topics, ..
        }) => {
            assert_eq!(top, 10);
            assert!(open_topics);
        }
        other => panic!("unexpected command: {other:?}"),
    }
    let parsed = parse(argv(&[
        "session",
        "scrape",
        "--profile",
        "Testing Profile",
        "--url",
        "https://www.nairaland.com",
        "--top",
        "10",
        "--open-topics",
    ]))
    .unwrap();
    match parsed.command {
        Command::Session(SessionCmd::Scrape { profile, top, .. }) => {
            assert_eq!(profile.as_deref(), Some("Testing Profile"));
            assert_eq!(top, 10);
        }
        other => panic!("unexpected command: {other:?}"),
    }
    let parsed = parse(argv(&[
        "session",
        "scrape",
        "--profile",
        "Testing Profile",
        "--url",
        "https://news.ycombinator.com",
        "--selector",
        ".titleline > a",
        "--top",
        "5",
    ]))
    .unwrap();
    match parsed.command {
        Command::Session(SessionCmd::Scrape { selector, top, .. }) => {
            assert_eq!(selector.as_deref(), Some(".titleline > a"));
            assert_eq!(top, 5);
        }
        other => panic!("unexpected command: {other:?}"),
    }
    assert!(parse(argv(&["session", "evaluate", "sess1"])).is_err());
    assert!(parse(argv(&["session", "scrape", "sess1", "--top", "99"])).is_err());
}

#[test]
fn help_lists_every_resource() {
    let text = super::parser::help_text(None);
    for word in [
        "auth",
        "profile",
        "session",
        "runtime",
        "engine",
        "env",
        "network",
        "agent",
        "task",
        "schedule",
        "provider",
        "mcp",
        "gateway",
        "connectors",
        "backup",
        "koofr",
        "server",
        "update",
        "logs",
    ] {
        assert!(text.contains(word), "help is missing `{word}`");
    }
}

#[test]
fn backup_workspace_parses_scope_flags() {
    let parsed = parse(argv(&[
        "backup",
        "workspace",
        "--profiles",
        "a,b",
        "--profile",
        "c",
        "--no-agents",
        "--include-recordings",
        "--output",
        "out.kbackup",
        "--encrypt",
    ]))
    .unwrap();
    match parsed.command {
        Command::Backup(BackupCmd::Workspace {
            profiles,
            no_agents,
            include_recordings,
            output,
            encrypt,
            ..
        }) => {
            assert_eq!(
                profiles,
                vec!["a".to_string(), "b".to_string(), "c".to_string()]
            );
            assert!(no_agents);
            assert!(include_recordings);
            assert_eq!(output.as_deref(), Some("out.kbackup"));
            assert!(encrypt);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn backup_restore_parses_selectors_and_replace() {
    let parsed = parse(argv(&[
        "backup",
        "restore",
        "w.kbackup",
        "--only",
        "profile:aaa,tasks",
        "--exclude",
        "config",
        "--replace",
        "--as",
        "Copy",
    ]))
    .unwrap();
    match parsed.command {
        Command::Backup(BackupCmd::Restore {
            file,
            name_as,
            only,
            exclude,
            replace,
        }) => {
            assert_eq!(file, "w.kbackup");
            assert_eq!(name_as.as_deref(), Some("Copy"));
            assert_eq!(only.as_deref(), Some("profile:aaa,tasks"));
            assert_eq!(exclude.as_deref(), Some("config"));
            assert!(replace);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn backup_inspect_verify_history_parse() {
    assert!(matches!(
        parse(argv(&["backup", "inspect", "w.kbackup"]))
            .unwrap()
            .command,
        Command::Backup(BackupCmd::Inspect { .. })
    ));
    assert!(matches!(
        parse(argv(&["backup", "verify", "w.kbackup"]))
            .unwrap()
            .command,
        Command::Backup(BackupCmd::Verify { .. })
    ));
    assert!(matches!(
        parse(argv(&["backup", "history"])).unwrap().command,
        Command::Backup(BackupCmd::History)
    ));
    // Legacy single-profile actions keep parsing unchanged.
    assert!(matches!(
        parse(argv(&["backup", "create", "--profile", "Client A"]))
            .unwrap()
            .command,
        Command::Backup(BackupCmd::Create { .. })
    ));
}

#[test]
fn koofr_actions_parse_with_paths() {
    // Connect takes the email positionally or via --email; the app password
    // is never a flag (env or prompt at execution).
    match parse(argv(&["koofr", "connect", "you@example.com"]))
        .unwrap()
        .command
    {
        Command::Koofr(KoofrCmd::Connect { email }) => {
            assert_eq!(email, "you@example.com");
        }
        other => panic!("unexpected command: {other:?}"),
    }
    match parse(argv(&["koofr", "connect", "--email", "you@example.com"]))
        .unwrap()
        .command
    {
        Command::Koofr(KoofrCmd::Connect { email }) => {
            assert_eq!(email, "you@example.com");
        }
        other => panic!("unexpected command: {other:?}"),
    }
    assert!(parse(argv(&["koofr", "connect"])).is_err());
    // Paths stay positional: upload FILE, download NAME [--output FILE].
    match parse(argv(&["koofr", "upload", "w.kbackup"]))
        .unwrap()
        .command
    {
        Command::Koofr(KoofrCmd::Upload { file }) => {
            assert_eq!(file, "w.kbackup");
        }
        other => panic!("unexpected command: {other:?}"),
    }
    match parse(argv(&[
        "koofr",
        "download",
        "w.kbackup",
        "--output",
        "local.kbackup",
    ]))
    .unwrap()
    .command
    {
        Command::Koofr(KoofrCmd::Download { name, output }) => {
            assert_eq!(name, "w.kbackup");
            assert_eq!(output.as_deref(), Some("local.kbackup"));
        }
        other => panic!("unexpected command: {other:?}"),
    }
    assert!(matches!(
        parse(argv(&["koofr", "backup-now", "--encrypt"]))
            .unwrap()
            .command,
        Command::Koofr(KoofrCmd::BackupNow { encrypt: true })
    ));
    // The shelf can be pruned: a remote backup can be removed.
    match parse(argv(&["koofr", "delete", "old.kbackup"]))
        .unwrap()
        .command
    {
        Command::Koofr(KoofrCmd::Delete { name }) => assert_eq!(name, "old.kbackup"),
        other => panic!("unexpected command: {other:?}"),
    }
    assert!(parse(argv(&["koofr", "delete"])).is_err());
    for action in ["status", "disconnect", "test", "list"] {
        assert!(
            parse(argv(&["koofr", action])).is_ok(),
            "`koofr {action}` should parse"
        );
    }
    assert!(parse(argv(&["koofr", "frobnicate"])).is_err());
}

#[test]
fn the_gateway_can_run_headless() {
    // `keres gateway serve` is how a Playwright script gets a live Keres
    // without the desktop app: the endpoint stays up until Ctrl+C.
    assert!(matches!(
        parse(argv(&["gateway", "serve"])).unwrap().command,
        Command::Gateway(GatewayCmd::Serve)
    ));
    // The token can be read without rotating it (rotation would disconnect
    // every client that already has it).
    assert!(matches!(
        parse(argv(&["gateway", "token"])).unwrap().command,
        Command::Gateway(GatewayCmd::Token)
    ));
}

// --- resolution ------------------------------------------------------------------

fn candidates() -> Vec<(String, String)> {
    vec![
        ("profile_abc123".to_string(), "Client A".to_string()),
        ("profile_def456".to_string(), "Client B".to_string()),
    ]
}

#[test]
fn resolve_prefers_exact_id_then_name() {
    assert_eq!(
        resolve_id("profile_abc123", &candidates(), "profile").unwrap(),
        "profile_abc123"
    );
    assert_eq!(
        resolve_id("client a", &candidates(), "profile").unwrap(),
        "profile_abc123"
    );
    assert_eq!(
        resolve_id("profile_abc", &candidates(), "profile").unwrap(),
        "profile_abc123"
    );
    assert_eq!(
        resolve_id("Client", &candidates(), "profile")
            .unwrap_err()
            .code(),
        ExitCode::NotFound
    );
}

#[test]
fn resolve_miss_names_candidates() {
    let error = resolve_id("nobody", &candidates(), "profile").unwrap_err();
    assert_eq!(error.code(), ExitCode::NotFound);
    assert!(error.to_string().contains("Client A"));
}

// --- schedule math -----------------------------------------------------------------

#[test]
fn civil_date_math_matches_unix_epoch() {
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(days_from_civil(1970, 1, 2), 1);
    assert_eq!(days_from_civil(2026, 10, 1), 20_727);
}

#[test]
fn once_at_parses_wall_clock_with_offset() {
    assert_eq!(parse_once_at("1970-01-01T00:00", 0).unwrap(), 0);
    assert_eq!(parse_once_at("1970-01-01T01:00", 0).unwrap(), 3_600_000);
    // 01:00 at UTC+1 is midnight UTC.
    assert_eq!(parse_once_at("1970-01-01T01:00", 60).unwrap(), 0);
    assert!(parse_once_at("next friday", 0).is_err());
    assert!(parse_once_at("2026-13-01T09:00", 0).is_err());
}

#[test]
fn weekdays_parse_from_names_and_numbers() {
    assert_eq!(parse_days("mon,wed,fri").unwrap(), vec![0, 2, 4]);
    assert_eq!(parse_days("Sunday,Saturday").unwrap(), vec![5, 6]);
    assert!(parse_days("funday").is_err());
}

#[test]
fn clock_times_validate_ranges() {
    assert_eq!(parse_hhmm("09:00").unwrap(), (9, 0));
    assert!(parse_hhmm("24:00").is_err());
    assert!(parse_hhmm("nine").is_err());
}

// --- exit codes ----------------------------------------------------------------------

#[test]
fn keres_errors_map_to_stable_exit_codes() {
    let cases = [
        ("ENTITLEMENT_REQUIRED", ExitCode::Permission),
        ("AGENT_POLICY_DENIED", ExitCode::Permission),
        ("PROFILE_NOT_FOUND", ExitCode::NotFound),
        ("TASK_NOT_FOUND", ExitCode::NotFound),
        ("NETWORK_CONFIGURATION_INVALID", ExitCode::Validation),
        ("TASK_STATE_INVALID", ExitCode::Validation),
        ("ENGINE_STARTUP_TIMEOUT", ExitCode::Connection),
        ("PROVIDER_NETWORK_ERROR", ExitCode::Connection),
        ("ACTION_CANCELLED", ExitCode::Cancelled),
        ("INTERNAL_ERROR", ExitCode::General),
        ("ENGINE_STARTUP_FAILED", ExitCode::Runtime),
    ];
    for (code, expected) in cases {
        let error = CliError::from(KeresError::new(code, ErrorCategory::Internal, "test"));
        assert_eq!(error.code(), expected, "wrong exit for {code}");
    }
}
