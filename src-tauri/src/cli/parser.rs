//! Hand-rolled CLI parser (Stage 28). Zero dependencies by design.
//!
//! Canonical form is `keres <resource> <action> [options]`; singular/plural
//! resource names and common action aliases (`ls`, `rm`, `new`, `show`) are
//! accepted. A few DWIM verbs (`open`, `run`, `stop`) sit at the top level so
//! the most common flows need no taxonomy knowledge.

use std::collections::HashMap;

use super::output::OutputFormat;

/// Global flags accepted anywhere on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalFlags {
    pub output: OutputFormat,
    pub yes: bool,
    pub dry_run: bool,
}

impl Default for GlobalFlags {
    fn default() -> Self {
        Self {
            output: OutputFormat::Table,
            yes: false,
            dry_run: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub global: GlobalFlags,
    pub command: Command,
}

// --- command model -----------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help {
        topic: Option<String>,
    },
    Version,
    Menu,
    Status,
    Doctor,
    Logs {
        profile: Option<String>,
        agent: Option<String>,
        task: Option<String>,
        lines: usize,
    },
    Auth(AuthCmd),
    Profile(ProfileCmd),
    Session(SessionCmd),
    Runtime(RuntimeCmd),
    Engine(EngineCmd),
    Env(EnvCmd),
    Network(NetworkCmd),
    Agent(AgentCmd),
    Task(TaskCmd),
    Schedule(ScheduleCmd),
    Provider(ProviderCmd),
    Mcp(McpCmd),
    Gateway(GatewayCmd),
    Connectors(ConnectorsCmd),
    Cloud(CloudCmd),
    Backup(BackupCmd),
    Server(ServerCmd),
    Update(UpdateCmd),
    /// DWIM: launch a profile (creating it with defaults if missing).
    Open {
        target: String,
    },
    /// DWIM: run a task (or agent) by name or id.
    Run {
        target: String,
        goal: Option<String>,
    },
    /// DWIM: stop a profile / runtime / session / execution by name or id.
    Stop {
        target: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthCmd {
    Login {
        email: Option<String>,
    },
    Logout,
    Status,
    Devices,
    DeviceRevoke {
        id: String,
    },
    DeviceApprove {
        id: String,
        deny: bool,
    },
    Upgrade,
    Backend {
        set: Option<String>,
        default: bool,
        local_only: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileCmd {
    List,
    Create {
        name: String,
        engine: Option<String>,
        env: Option<String>,
        appearance: Option<String>,
        device: Option<String>,
        network: Option<String>,
        proxy_host: Option<String>,
        proxy_port: Option<u16>,
        proxy_proto: Option<String>,
        proxy_user: Option<String>,
        startup_url: Option<String>,
        headless: bool,
    },
    Open {
        name: String,
    },
    Get {
        name: String,
    },
    Start {
        name: String,
    },
    Stop {
        name: String,
        force: bool,
    },
    Update {
        name: String,
        rename: Option<String>,
        engine: Option<String>,
        env: Option<String>,
    },
    Delete {
        name: String,
        force: bool,
    },
    Export {
        name: String,
        output: Option<String>,
        include_logins: bool,
        from_state: Option<String>,
    },
    Import {
        file: String,
        name_as: Option<String>,
    },
    /// Capture the running profile's login state into an encrypted vault
    /// (`profiles/<id>/state/session.vault`). Needs a live session: launch
    /// the profile and log in first. Password via stdin / KERES_VAULT_PASSWORD.
    CaptureLogins {
        name: String,
    },
    /// Inject the stored vault into the running profile's live session.
    /// Password via stdin / KERES_VAULT_PASSWORD.
    InjectLogins {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionCmd {
    List,
    Open {
        profile: Option<String>,
        runtime: Option<String>,
    },
    Close {
        id: String,
    },
    Pages {
        id: String,
    },
    PageOpen {
        id: String,
        url: Option<String>,
    },
    PageClose {
        id: String,
        page: String,
    },
    PageFocus {
        id: String,
        page: String,
    },
    Snapshot {
        id: String,
        page: Option<String>,
        profile: Option<String>,
        runtime: Option<String>,
        url: Option<String>,
    },
    Evaluate {
        id: String,
        page: Option<String>,
        script: String,
        profile: Option<String>,
        runtime: Option<String>,
        url: Option<String>,
    },
    Read {
        id: String,
        page: Option<String>,
        target: String,
        kind: String,
        name: Option<String>,
        profile: Option<String>,
        runtime: Option<String>,
        url: Option<String>,
    },
    Scrape {
        id: String,
        page: Option<String>,
        url: Option<String>,
        top: usize,
        open_topics: bool,
        profile: Option<String>,
        runtime: Option<String>,
        selector: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeCmd {
    List,
    Health { id: Option<String> },
    Start { id: String },
    Stop { id: String },
    Restart { id: String },
    Recover { id: String },
    Endpoint { id: String, bidi: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineCmd {
    Status { engine: Option<String> },
    Discover,
    Install { engine: String },
    Diagnostics { engine: String },
    UpdateCheck { engine: String },
    Rollback { engine: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvCmd {
    Get {
        profile: String,
    },
    Validate {
        profile: String,
    },
    Audit {
        profile: String,
    },
    Regenerate {
        profile: String,
    },
    /// Show (`keres env appearance PROFILE`) or pin (`--set windows|linux|
    /// macos|android|ios|host`) the profile's browser OS signals. Refused
    /// while running; refused when the pin contradicts the device class.
    Appearance {
        profile: String,
        set: Option<String>,
    },
    /// Show (`keres env device PROFILE`) or change (`--set desktop|laptop|
    /// tablet|mobile`) the profile's device class. Refused while running;
    /// refused when the device contradicts the pinned OS.
    Device {
        profile: String,
        set: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkCmd {
    Get { profile: String },
    Validate { profile: String },
    Test { profile: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentCmd {
    List,
    Create {
        name: String,
        helper: bool,
        observer: bool,
        profile: Option<String>,
        goal: Option<String>,
        provider: Option<String>,
        model: Option<String>,
        instructions: Option<String>,
    },
    Get {
        name: String,
    },
    Delete {
        name: String,
    },
    Run {
        name: String,
        goal: Option<String>,
        prompt: Option<String>,
        wait: bool,
        timeout_ms: Option<u64>,
    },
    Cancel {
        exec: String,
    },
    Pause {
        exec: String,
    },
    Resume {
        exec: String,
    },
    Approvals,
    Approve {
        id: String,
        allow: bool,
    },
    Executions {
        name: String,
    },
    Memory {
        name: String,
        add: Option<String>,
        clear: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskCmd {
    List {
        status: Option<String>,
    },
    Create {
        name: String,
        agent: Option<String>,
        goal: Option<String>,
        instructions: Option<String>,
        priority: Option<String>,
        timeout_ms: Option<u64>,
        /// Human recording (id or name) this task replays. Sets a
        /// recording-backed task; goal defaults to replaying the recording.
        recording: Option<String>,
    },
    Get {
        id: String,
    },
    Validate {
        id: String,
    },
    Run {
        id: String,
    },
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
    Cancel {
        id: String,
    },
    Delete {
        id: String,
    },
    Rearm {
        id: String,
    },
    Duplicate {
        id: String,
    },
    Attempts {
        id: String,
    },
    Deliveries {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleCmd {
    List,
    Set {
        task: String,
        every: Option<String>,
        at: Option<String>,
        days: Option<String>,
        date: Option<u8>,
        once_at: Option<String>,
        interval_ms: Option<u64>,
        timezone: Option<String>,
        cron: Option<String>,
    },
    Preview {
        task: String,
        count: usize,
    },
    Pause {
        task: String,
    },
    Resume {
        task: String,
    },
    Disable {
        task: String,
    },
    Enable {
        task: String,
    },
    Clear {
        task: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderCmd {
    Status,
    Setup {
        id: String,
        key: Option<String>,
        base_url: Option<String>,
    },
    Test {
        id: String,
    },
    Disconnect {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpCmd {
    Status,
    RotateToken { reveal: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayCmd {
    Status,
    RotateToken {
        reveal: bool,
    },
    /// Reveals the CURRENT token without rotating it. Rotating to read the
    /// token would disconnect every client that already has it.
    Token,
    /// Runs the gateway headless until the process is stopped. This is the
    /// "Keres as a backend for a Playwright script" mode: no window, the
    /// automation endpoint stays up, Ctrl+C stops it.
    Serve,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectorsCmd {
    Status,
    Connect {
        service: String,
        account: Option<String>,
    },
    Tools {
        toolkit: Option<String>,
    },
    Run {
        tool: String,
        params: Option<String>,
    },
    Disconnect {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupCmd {
    Create {
        profile: String,
        output: Option<String>,
    },
    /// Full-workspace backup (Stage 30): profiles + agents + tasks +
    /// configuration + enterprise policy documents into one `.kbackup` file.
    Workspace {
        profiles: Vec<String>,
        no_agents: bool,
        no_tasks: bool,
        no_config: bool,
        no_enterprise: bool,
        include_recordings: bool,
        output: Option<String>,
        encrypt: bool,
    },
    Restore {
        file: String,
        name_as: Option<String>,
        only: Option<String>,
        exclude: Option<String>,
        replace: bool,
    },
    Inspect {
        file: String,
    },
    Verify {
        file: String,
    },
    History,
    List {
        dir: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloudCmd {
    Status,
    Api {
        method: String,
        path: String,
        body: Option<String>,
    },
    Enable {
        profile: Option<String>,
        pack: String,
    },
    Disable,
    Remove,
    Sync {
        profile: Option<String>,
    },
    Run {
        task: String,
        profile: Option<String>,
    },
    Schedules,
    Jobs,
    Clear,
    FilesList {
        path: Option<String>,
    },
    FilesUpload {
        local: String,
        path: Option<String>,
    },
    FilesDownload {
        path: String,
        output: Option<String>,
    },
    FilesMkdir {
        path: String,
    },
    FilesDelete {
        path: String,
    },
    FilesCopy {
        from: String,
        to: String,
    },
    FilesMove {
        from: String,
        to: String,
    },
    Browser {
        profile: Option<String>,
    },
    Enroll {
        profile: Option<String>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerCmd {
    Status,
    Start,
    Stop,
    Restart,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCmd {
    Status,
    Check,
    Install,
}

// --- low-level token handling -------------------------------------------------

/// Split raw argv (after argv[0]) into positionals and `--key [value]` options.
/// Supports `--key=value`, `--key value`, and bare `--flag` forms.
#[derive(Debug, Default)]
struct Lexed {
    positionals: Vec<String>,
    options: HashMap<String, Vec<String>>,
    flags: Vec<String>,
}

impl Lexed {
    fn get(&self, key: &str) -> Option<&str> {
        self.options.get(key)?.last().map(String::as_str)
    }

    /// Every value passed for a repeatable option (`--profile A --profile B`).
    fn get_all(&self, key: &str) -> Vec<&str> {
        self.options
            .get(key)
            .map(|values| values.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    fn has(&self, key: &str) -> bool {
        self.flags.iter().any(|f| f == key) || self.options.contains_key(key)
    }

    fn profile_selector(&self) -> Option<String> {
        self.get("profile")
            .or_else(|| self.get("for"))
            .map(str::to_string)
    }
}

fn lex(args: &[String], global: &mut GlobalFlags) -> Result<Lexed, String> {
    let mut out = Lexed::default();
    let mut i = 0;
    while i < args.len() {
        let token = args[i].as_str();
        if let Some(rest) = token.strip_prefix("--") {
            let (key, inline) = match rest.split_once('=') {
                Some((k, v)) => (k.to_string(), Some(v.to_string())),
                None => (rest.to_string(), None),
            };
            match key.as_str() {
                "output" | "o" => {
                    let value = inline.or_else(|| {
                        i += 1;
                        args.get(i).cloned()
                    });
                    match value.as_deref() {
                        Some("json") => global.output = OutputFormat::Json,
                        Some("table") => global.output = OutputFormat::Table,
                        // Anything else is a per-command file destination
                        // (`profile export --output f.kprofile`,
                        // `backup workspace --output w.kbackup`): pass it
                        // through as a regular option instead of erroring.
                        Some(other) => out
                            .options
                            .entry("output".to_string())
                            .or_default()
                            .push(other.to_string()),
                        None => {
                            return Err(
                                "missing --output value (expected json|table or a file path)"
                                    .to_string(),
                            );
                        }
                    }
                }
                "yes" | "y" => global.yes = true,
                "dry-run" => global.dry_run = true,
                "help" | "h" => {
                    return Err("__help__".to_string());
                }
                "version" | "V" => {
                    return Err("__version__".to_string());
                }
                _ => {
                    if let Some(value) = inline {
                        out.options.entry(key).or_default().push(value);
                    } else if i + 1 < args.len() && !args[i + 1].starts_with("--") {
                        i += 1;
                        out.options.entry(key).or_default().push(args[i].clone());
                    } else {
                        out.flags.push(key);
                    }
                }
            }
        } else if token == "-h" || token == "-help" {
            return Err("__help__".to_string());
        } else if token == "-y" {
            global.yes = true;
        } else if token == "-V" {
            return Err("__version__".to_string());
        } else if token == "-o" {
            i += 1;
            match args.get(i).map(String::as_str) {
                Some("json") => global.output = OutputFormat::Json,
                Some("table") => global.output = OutputFormat::Table,
                // Same pass-through as long `--output` (file destinations).
                Some(other) => out
                    .options
                    .entry("output".to_string())
                    .or_default()
                    .push(other.to_string()),
                None => {
                    return Err("missing -o value (expected json|table or a file path)".to_string());
                }
            }
        } else {
            out.positionals.push(args[i].clone());
        }
        i += 1;
    }
    Ok(out)
}

fn required_positional(lexed: &Lexed, index: usize, what: &str) -> Result<String, String> {
    lexed
        .positionals
        .get(index)
        .cloned()
        .ok_or_else(|| format!("missing {what} — see `keres help` for usage"))
}

fn parse_u16(value: Option<&str>, flag: &str) -> Result<Option<u16>, String> {
    match value {
        None => Ok(None),
        Some(raw) => raw
            .parse::<u16>()
            .map(Some)
            .map_err(|_| format!("invalid --{flag} value (expected a port number)")),
    }
}

fn parse_u64(value: Option<&str>, flag: &str) -> Result<Option<u64>, String> {
    match value {
        None => Ok(None),
        Some(raw) => raw
            .parse::<u64>()
            .map(Some)
            .map_err(|_| format!("invalid --{flag} value (expected a number)")),
    }
}

fn canonical_resource(word: &str) -> &str {
    let lowered = word.to_lowercase();
    match lowered.as_str() {
        "profiles" => "profile",
        "agents" => "agent",
        "tasks" => "task",
        "schedules" | "schedule" => "schedule",
        "sessions" => "session",
        "runtimes" => "runtime",
        "engines" => "engine",
        "environment" => "env",
        "net" => "network",
        "connector" | "connect" | "integrations" => "connectors",
        "auth" | "account" => "auth",
        "backups" => "backup",
        "providers" | "ai" => "provider",
        "servers" => "server",
        "updates" => "update",
        _ => word,
    }
}

fn canonical_action(word: &str) -> &str {
    let lowered = word.to_lowercase();
    match lowered.as_str() {
        "ls" => "list",
        "rm" | "del" | "remove" => "delete",
        "new" | "add" => "create",
        "launch" => "start",
        "show" | "inspect" | "describe" | "info" => "get",
        "exec" | "execute" => "run",
        "re-arm" => "rearm",
        "page" | "pages" => "pages",
        _ => word,
    }
}

// --- top-level parse ----------------------------------------------------------

/// Parses full argv **including** argv[0].
pub fn parse(argv: Vec<String>) -> Result<Parsed, String> {
    let mut global = GlobalFlags::default();
    let tokens: Vec<String> = argv.into_iter().skip(1).collect();
    let lexed = match lex(&tokens, &mut global) {
        Ok(lexed) => lexed,
        Err(marker) if marker == "__help__" => {
            return Ok(Parsed {
                global,
                command: Command::Help { topic: None },
            });
        }
        Err(marker) if marker == "__version__" => {
            return Ok(Parsed {
                global,
                command: Command::Version,
            });
        }
        Err(message) => return Err(message),
    };

    if lexed.positionals.is_empty() {
        return Ok(Parsed {
            global,
            command: Command::Menu,
        });
    }

    let first = canonical_resource(&lexed.positionals[0]).to_string();
    // Bare DWIM verbs and shortcuts.
    let command = match first.as_str() {
        "help" => Command::Help {
            topic: lexed.positionals.get(1).cloned(),
        },
        "menu" => Command::Menu,
        "version" | "--version" => Command::Version,
        "status" => Command::Status,
        "doctor" => Command::Doctor,
        "logs" => Command::Logs {
            profile: lexed.profile_selector(),
            agent: lexed.get("agent").map(str::to_string),
            task: lexed.get("task").map(str::to_string),
            lines: lexed
                .get("lines")
                .and_then(|raw| raw.parse::<usize>().ok())
                .unwrap_or(80),
        },
        "open" => Command::Open {
            target: required_positional(&lexed, 1, "profile name")?,
        },
        "run" => Command::Run {
            target: required_positional(&lexed, 1, "task or agent name")?,
            goal: lexed.get("goal").map(str::to_string),
        },
        "stop" => Command::Stop {
            target: required_positional(&lexed, 1, "profile, session, or execution name")?,
        },
        "login" => Command::Auth(AuthCmd::Login {
            email: lexed.get("email").map(str::to_string),
        }),
        "logout" => Command::Auth(AuthCmd::Logout),
        "auth" => parse_auth(&lexed)?,
        "profile" => parse_profile(&lexed)?,
        "session" => parse_session(&lexed)?,
        "runtime" => parse_runtime(&lexed)?,
        "engine" => parse_engine(&lexed)?,
        "env" => parse_env(&lexed)?,
        "network" => parse_network(&lexed)?,
        "agent" => parse_agent(&lexed)?,
        "task" => parse_task(&lexed)?,
        "schedule" => parse_schedule(&lexed)?,
        "provider" => parse_provider(&lexed)?,
        "mcp" => parse_mcp(&lexed)?,
        "gateway" => parse_gateway(&lexed)?,
        "connectors" => parse_connectors(&lexed)?,
        "cloud" => parse_cloud(&lexed)?,
        "backup" => parse_backup(&lexed)?,
        "server" => parse_server(&lexed)?,
        "update" => parse_update(&lexed)?,
        other => {
            return Err(format!(
                "unknown command `{other}` — run `keres help` to see everything Keres can do"
            ));
        }
    };
    Ok(Parsed { global, command })
}

fn action_at(lexed: &Lexed, resource: &str) -> Result<String, String> {
    lexed
        .positionals
        .get(1)
        .map(|a| canonical_action(a).to_string())
        .ok_or_else(|| {
            format!("missing action for `{resource}` — run `keres help {resource}` for usage")
        })
}

fn parse_auth(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "auth")?;
    Ok(Command::Auth(match action.as_str() {
        "login" => AuthCmd::Login {
            email: lexed.get("email").map(str::to_string),
        },
        "logout" => AuthCmd::Logout,
        "status" => AuthCmd::Status,
        "devices" | "device-list" => AuthCmd::Devices,
        "device-revoke" | "revoke" => AuthCmd::DeviceRevoke {
            id: required_positional(lexed, 2, "device id")?,
        },
        "device-approve" | "approve" => AuthCmd::DeviceApprove {
            id: required_positional(lexed, 2, "device id")?,
            deny: lexed.has("deny"),
        },
        "upgrade" => AuthCmd::Upgrade,
        "backend" => AuthCmd::Backend {
            set: lexed.get("set").map(str::to_string),
            default: lexed.has("default"),
            local_only: lexed.has("local-only"),
        },
        other => return Err(format!("unknown `auth` action `{other}`")),
    }))
}

fn parse_profile(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "profile")?;
    Ok(Command::Profile(match action.as_str() {
        "list" => ProfileCmd::List,
        "create" => ProfileCmd::Create {
            name: required_positional(lexed, 2, "profile name")?,
            engine: lexed.get("engine").map(str::to_string),
            env: lexed
                .get("env")
                .or_else(|| lexed.get("environment"))
                .map(str::to_string),
            appearance: lexed.get("as").map(str::to_string),
            device: lexed.get("device").map(str::to_string),
            network: lexed.get("network").map(str::to_string),
            proxy_host: lexed.get("proxy-host").map(str::to_string),
            proxy_port: parse_u16(lexed.get("proxy-port"), "proxy-port")?,
            proxy_proto: lexed.get("proxy-proto").map(str::to_string),
            proxy_user: lexed.get("proxy-user").map(str::to_string),
            startup_url: lexed.get("url").map(str::to_string),
            headless: lexed.has("headless"),
        },
        "open" => ProfileCmd::Open {
            name: required_positional(lexed, 2, "profile name")?,
        },
        "get" => ProfileCmd::Get {
            name: required_positional(lexed, 2, "profile name")?,
        },
        "start" => ProfileCmd::Start {
            name: required_positional(lexed, 2, "profile name")?,
        },
        "stop" => ProfileCmd::Stop {
            name: required_positional(lexed, 2, "profile name")?,
            force: lexed.has("force"),
        },
        "update" => ProfileCmd::Update {
            name: required_positional(lexed, 2, "profile name")?,
            rename: lexed.get("rename").map(str::to_string),
            engine: lexed.get("engine").map(str::to_string),
            env: lexed
                .get("env")
                .or_else(|| lexed.get("environment"))
                .map(str::to_string),
        },
        "delete" => ProfileCmd::Delete {
            name: required_positional(lexed, 2, "profile name")?,
            force: lexed.has("force"),
        },
        "export" => ProfileCmd::Export {
            name: required_positional(lexed, 2, "profile name")?,
            output: lexed.get("output").map(str::to_string),
            include_logins: lexed.has("include-logins"),
            from_state: lexed.get("from-state").map(str::to_string),
        },
        "import" => ProfileCmd::Import {
            file: required_positional(lexed, 2, "backup file")?,
            name_as: lexed.get("as").map(str::to_string),
        },
        "capture-logins" => ProfileCmd::CaptureLogins {
            name: required_positional(lexed, 2, "profile name")?,
        },
        "inject-logins" => ProfileCmd::InjectLogins {
            name: required_positional(lexed, 2, "profile name")?,
        },
        other => return Err(format!("unknown `profile` action `{other}`")),
    }))
}

fn parse_session(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "session")?;
    Ok(Command::Session(match action.as_str() {
        "list" => SessionCmd::List,
        "open" => SessionCmd::Open {
            profile: lexed.profile_selector(),
            runtime: lexed.get("runtime").map(str::to_string),
        },
        "close" => SessionCmd::Close {
            id: required_positional(lexed, 2, "session id")?,
        },
        "pages" => SessionCmd::Pages {
            id: required_positional(lexed, 2, "session id")?,
        },
        "page-open" => SessionCmd::PageOpen {
            id: required_positional(lexed, 2, "session id")?,
            url: lexed.get("url").map(str::to_string),
        },
        "page-close" => SessionCmd::PageClose {
            id: required_positional(lexed, 2, "session id")?,
            page: required_positional(lexed, 3, "page id")?,
        },
        "page-focus" => SessionCmd::PageFocus {
            id: required_positional(lexed, 2, "session id")?,
            page: required_positional(lexed, 3, "page id")?,
        },
        "snapshot" => {
            let profile = lexed.profile_selector();
            let runtime = lexed.get("runtime").map(str::to_string);
            let id = lexed
                .positionals
                .get(2)
                .cloned()
                .unwrap_or_else(|| profile.clone().unwrap_or_default());
            if id.trim().is_empty() && profile.is_none() && runtime.is_none() {
                return Err(
                    "session snapshot needs a session id or --profile NAME/--runtime ID"
                        .to_string(),
                );
            }
            SessionCmd::Snapshot {
                id,
                page: lexed
                    .get("page")
                    .map(str::to_string)
                    .or_else(|| lexed.positionals.get(3).cloned()),
                profile,
                runtime,
                url: lexed.get("url").map(str::to_string),
            }
        }
        "evaluate" => {
            let profile = lexed.profile_selector();
            let runtime = lexed.get("runtime").map(str::to_string);
            let id = lexed
                .positionals
                .get(2)
                .cloned()
                .unwrap_or_else(|| profile.clone().unwrap_or_default());
            if id.trim().is_empty() && profile.is_none() && runtime.is_none() {
                return Err(
                    "session evaluate needs a session id or --profile NAME/--runtime ID"
                        .to_string(),
                );
            }
            SessionCmd::Evaluate {
                id,
                page: lexed.get("page").map(str::to_string),
                script: lexed
                    .get("script")
                    .map(str::to_string)
                    .ok_or_else(|| "session evaluate needs --script JS (quote it)".to_string())?,
                profile,
                runtime,
                url: lexed.get("url").map(str::to_string),
            }
        }
        "read" => {
            let profile = lexed.profile_selector();
            let runtime = lexed.get("runtime").map(str::to_string);
            let id = lexed
                .positionals
                .get(2)
                .cloned()
                .unwrap_or_else(|| profile.clone().unwrap_or_default());
            if id.trim().is_empty() && profile.is_none() && runtime.is_none() {
                return Err(
                    "session read needs a session id or --profile NAME/--runtime ID".to_string(),
                );
            }
            SessionCmd::Read {
                id,
                page: lexed.get("page").map(str::to_string),
                target: lexed
                    .get("target")
                    .map(str::to_string)
                    .ok_or_else(|| "session read needs --target REF_OR_SELECTOR".to_string())?,
                kind: lexed
                    .get("kind")
                    .map(str::to_lowercase)
                    .unwrap_or_else(|| "text".to_string()),
                name: lexed.get("name").map(str::to_string),
                profile,
                runtime,
                url: lexed.get("url").map(str::to_string),
            }
        }
        "scrape" => {
            let top = lexed
                .get("top")
                .map(str::parse::<usize>)
                .transpose()
                .map_err(|_| "session scrape --top must be a number 1-50".to_string())?
                .unwrap_or(10);
            if !(1..=50).contains(&top) {
                return Err("session scrape --top must be 1-50".to_string());
            }
            // Single-invocation mode: `session scrape --profile NAME` opens
            // (launching if needed) and scrapes in one process, because CLI
            // sessions are process-local. `session scrape ID` reuses a live
            // session id when one is passed explicitly.
            let profile = lexed.profile_selector();
            let runtime = lexed.get("runtime").map(str::to_string);
            let id = lexed
                .positionals
                .get(2)
                .cloned()
                .unwrap_or_else(|| profile.clone().unwrap_or_default());
            if id.trim().is_empty() && profile.is_none() && runtime.is_none() {
                return Err(
                    "session scrape needs a session id or --profile NAME/--runtime ID".to_string(),
                );
            }
            SessionCmd::Scrape {
                id,
                page: lexed.get("page").map(str::to_string),
                url: lexed.get("url").map(str::to_string),
                top,
                open_topics: lexed.has("open-topics"),
                profile,
                runtime,
                selector: lexed.get("selector").map(str::to_string),
            }
        }
        other => return Err(format!("unknown `session` action `{other}`")),
    }))
}

fn parse_runtime(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "runtime")?;
    Ok(Command::Runtime(match action.as_str() {
        "list" => RuntimeCmd::List,
        "health" => RuntimeCmd::Health {
            id: lexed.positionals.get(2).cloned(),
        },
        "start" => RuntimeCmd::Start {
            id: required_positional(lexed, 2, "runtime id")?,
        },
        "stop" => RuntimeCmd::Stop {
            id: required_positional(lexed, 2, "runtime id")?,
        },
        "restart" => RuntimeCmd::Restart {
            id: required_positional(lexed, 2, "runtime id")?,
        },
        "recover" => RuntimeCmd::Recover {
            id: required_positional(lexed, 2, "runtime id")?,
        },
        "endpoint" => RuntimeCmd::Endpoint {
            id: required_positional(lexed, 2, "runtime id")?,
            bidi: lexed.has("bidi"),
        },
        other => return Err(format!("unknown `runtime` action `{other}`")),
    }))
}

fn parse_engine(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "engine")?;
    Ok(Command::Engine(match action.as_str() {
        "status" => EngineCmd::Status {
            engine: lexed.positionals.get(2).cloned(),
        },
        "discover" => EngineCmd::Discover,
        "install" => EngineCmd::Install {
            engine: required_positional(lexed, 2, "engine (chromium|gecko|camoufox)")?,
        },
        "diagnostics" => EngineCmd::Diagnostics {
            engine: required_positional(lexed, 2, "engine (chromium|gecko|camoufox)")?,
        },
        "update-check" => EngineCmd::UpdateCheck {
            engine: required_positional(lexed, 2, "engine (chromium|gecko|camoufox)")?,
        },
        "rollback" => EngineCmd::Rollback {
            engine: required_positional(lexed, 2, "engine (chromium|gecko|camoufox)")?,
        },
        other => return Err(format!("unknown `engine` action `{other}`")),
    }))
}

fn parse_env(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "env")?;
    let profile = || {
        lexed
            .profile_selector()
            .or_else(|| lexed.positionals.get(2).cloned())
            .ok_or_else(|| "missing profile — pass a profile name or --profile NAME".to_string())
    };
    Ok(Command::Env(match action.as_str() {
        "get" => EnvCmd::Get {
            profile: profile()?,
        },
        "validate" => EnvCmd::Validate {
            profile: profile()?,
        },
        "audit" => EnvCmd::Audit {
            profile: profile()?,
        },
        "regenerate" => EnvCmd::Regenerate {
            profile: profile()?,
        },
        "appearance" => EnvCmd::Appearance {
            profile: profile()?,
            set: lexed.get("set").map(str::to_string),
        },
        "device" => EnvCmd::Device {
            profile: profile()?,
            set: lexed.get("set").map(str::to_string),
        },
        other => return Err(format!("unknown `env` action `{other}`")),
    }))
}

fn parse_network(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "network")?;
    let profile = || {
        lexed
            .profile_selector()
            .or_else(|| lexed.positionals.get(2).cloned())
            .ok_or_else(|| "missing profile — pass a profile name or --profile NAME".to_string())
    };
    Ok(Command::Network(match action.as_str() {
        "get" => NetworkCmd::Get {
            profile: profile()?,
        },
        "validate" => NetworkCmd::Validate {
            profile: profile()?,
        },
        "test" => NetworkCmd::Test {
            profile: profile()?,
        },
        other => return Err(format!("unknown `network` action `{other}`")),
    }))
}

fn parse_agent(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "agent")?;
    Ok(Command::Agent(match action.as_str() {
        "list" => AgentCmd::List,
        "create" => AgentCmd::Create {
            name: required_positional(lexed, 2, "agent name")?,
            helper: lexed.has("helper"),
            observer: lexed.has("observer"),
            profile: lexed.profile_selector(),
            goal: lexed.get("goal").map(str::to_string),
            provider: lexed.get("provider").map(str::to_string),
            model: lexed.get("model").map(str::to_string),
            instructions: lexed.get("instructions").map(str::to_string),
        },
        "get" => AgentCmd::Get {
            name: required_positional(lexed, 2, "agent name")?,
        },
        "delete" => AgentCmd::Delete {
            name: required_positional(lexed, 2, "agent name")?,
        },
        "run" => AgentCmd::Run {
            name: required_positional(lexed, 2, "agent name")?,
            goal: lexed.get("goal").map(str::to_string),
            prompt: lexed.get("prompt").map(str::to_string),
            wait: lexed.has("wait"),
            timeout_ms: parse_u64(lexed.get("timeout"), "timeout")?,
        },
        "cancel" => AgentCmd::Cancel {
            exec: required_positional(lexed, 2, "execution id")?,
        },
        "pause" => AgentCmd::Pause {
            exec: required_positional(lexed, 2, "execution id")?,
        },
        "resume" => AgentCmd::Resume {
            exec: required_positional(lexed, 2, "execution id")?,
        },
        "approvals" => AgentCmd::Approvals,
        "approve" => AgentCmd::Approve {
            id: required_positional(lexed, 2, "approval id")?,
            allow: !lexed.has("deny"),
        },
        "executions" => AgentCmd::Executions {
            name: required_positional(lexed, 2, "agent name")?,
        },
        "memory" => AgentCmd::Memory {
            name: required_positional(lexed, 2, "agent name")?,
            add: lexed.get("add").map(str::to_string),
            clear: lexed.has("clear"),
        },
        other => return Err(format!("unknown `agent` action `{other}`")),
    }))
}

fn parse_task(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "task")?;
    Ok(Command::Task(match action.as_str() {
        "list" => TaskCmd::List {
            status: lexed.get("status").map(str::to_string),
        },
        "create" => TaskCmd::Create {
            name: required_positional(lexed, 2, "task name")?,
            agent: lexed.get("agent").map(str::to_string),
            goal: lexed.get("goal").map(str::to_string),
            instructions: lexed.get("instructions").map(str::to_string),
            priority: lexed.get("priority").map(str::to_string),
            timeout_ms: parse_u64(lexed.get("timeout"), "timeout")?,
            recording: lexed.get("recording").map(str::to_string),
        },
        "get" => TaskCmd::Get {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "validate" => TaskCmd::Validate {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "run" => TaskCmd::Run {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "pause" => TaskCmd::Pause {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "resume" => TaskCmd::Resume {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "cancel" => TaskCmd::Cancel {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "delete" => TaskCmd::Delete {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "rearm" => TaskCmd::Rearm {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "duplicate" => TaskCmd::Duplicate {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "attempts" => TaskCmd::Attempts {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        "deliveries" => TaskCmd::Deliveries {
            id: required_positional(lexed, 2, "task name or id")?,
        },
        other => return Err(format!("unknown `task` action `{other}`")),
    }))
}

fn parse_schedule(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "schedule")?;
    let task_of = |index: usize| {
        lexed
            .get("task")
            .map(str::to_string)
            .or_else(|| lexed.positionals.get(index).cloned())
            .ok_or_else(|| "missing task — pass a task name/id or --task ID".to_string())
    };
    Ok(Command::Schedule(match action.as_str() {
        "list" => ScheduleCmd::List,
        "set" => ScheduleCmd::Set {
            task: task_of(2)?,
            every: lexed.get("every").map(str::to_string),
            at: lexed.get("at").map(str::to_string),
            days: lexed.get("days").map(str::to_string),
            date: match lexed.get("date") {
                None => None,
                Some(raw) => Some(
                    raw.parse::<u8>()
                        .map_err(|_| "invalid --date value (expected a day of month, 1-31)")?,
                ),
            },
            once_at: lexed.get("once-at").map(str::to_string),
            interval_ms: parse_u64(lexed.get("interval-ms"), "interval-ms")?,
            timezone: lexed.get("timezone").map(str::to_string),
            cron: lexed.get("cron").map(str::to_string),
        },
        "preview" => ScheduleCmd::Preview {
            task: task_of(2)?,
            count: lexed
                .get("count")
                .and_then(|raw| raw.parse::<usize>().ok())
                .unwrap_or(5),
        },
        "pause" => ScheduleCmd::Pause { task: task_of(2)? },
        "resume" => ScheduleCmd::Resume { task: task_of(2)? },
        "disable" => ScheduleCmd::Disable { task: task_of(2)? },
        "enable" => ScheduleCmd::Enable { task: task_of(2)? },
        "clear" => ScheduleCmd::Clear { task: task_of(2)? },
        other => return Err(format!("unknown `schedule` action `{other}`")),
    }))
}

fn parse_provider(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "provider")?;
    Ok(Command::Provider(match action.as_str() {
        "status" => ProviderCmd::Status,
        "setup" => ProviderCmd::Setup {
            id: required_positional(lexed, 2, "provider (openai|anthropic|google|deepseek|…)")?,
            key: lexed
                .get("api-key")
                .or_else(|| lexed.get("key"))
                .map(str::to_string),
            base_url: lexed.get("base-url").map(str::to_string),
        },
        "test" => ProviderCmd::Test {
            id: required_positional(lexed, 2, "provider")?,
        },
        "disconnect" => ProviderCmd::Disconnect {
            id: required_positional(lexed, 2, "provider")?,
        },
        other => return Err(format!("unknown `provider` action `{other}`")),
    }))
}

fn parse_mcp(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "mcp")?;
    Ok(Command::Mcp(match action.as_str() {
        "status" => McpCmd::Status,
        "rotate-token" => McpCmd::RotateToken {
            reveal: lexed.has("reveal"),
        },
        other => return Err(format!("unknown `mcp` action `{other}`")),
    }))
}

fn parse_gateway(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "gateway")?;
    Ok(Command::Gateway(match action.as_str() {
        "status" => GatewayCmd::Status,
        "rotate-token" => GatewayCmd::RotateToken {
            reveal: lexed.has("reveal"),
        },
        "token" => GatewayCmd::Token,
        "serve" => GatewayCmd::Serve,
        other => return Err(format!("unknown `gateway` action `{other}`")),
    }))
}

fn parse_connectors(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "connectors")?;
    Ok(Command::Connectors(match action.as_str() {
        "status" => ConnectorsCmd::Status,
        "connect" => ConnectorsCmd::Connect {
            service: required_positional(lexed, 2, "service (slack|gmail|…)")?,
            account: lexed.get("account").map(str::to_string),
        },
        "tools" => ConnectorsCmd::Tools {
            toolkit: lexed.get("toolkit").map(str::to_string),
        },
        "run" => ConnectorsCmd::Run {
            tool: required_positional(lexed, 2, "tool name")?,
            params: lexed.get("params").map(str::to_string),
        },
        "disconnect" => ConnectorsCmd::Disconnect {
            id: required_positional(lexed, 2, "connection id")?,
        },
        other => return Err(format!("unknown `connectors` action `{other}`")),
    }))
}

fn parse_cloud(lexed: &Lexed) -> Result<Command, String> {
    let raw = lexed
        .positionals
        .get(1)
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let action = action_at(lexed, "cloud")?;
    let profile = || lexed.profile_selector();
    Ok(Command::Cloud(match action.as_str() {
        "status" => CloudCmd::Status,
        "api" => CloudCmd::Api {
            method: required_positional(lexed, 2, "HTTP method")?,
            path: required_positional(lexed, 3, "cloud API path (/v1/cloud/...)")?,
            body: lexed.get("body").map(str::to_string),
        },
        "enable" => CloudCmd::Enable {
            profile: profile(),
            pack: lexed
                .get("pack")
                .map(str::to_string)
                .unwrap_or_else(|| "balanced".to_string()),
        },
        "disable" => CloudCmd::Disable,
        "remove" | "delete" => CloudCmd::Remove,
        "sync" => CloudCmd::Sync { profile: profile() },
        "run" => CloudCmd::Run {
            task: required_positional(lexed, 2, "task name or id")?,
            profile: profile(),
        },
        "schedules" => CloudCmd::Schedules,
        "jobs" => CloudCmd::Jobs,
        "clear" => CloudCmd::Clear,
        "files" => {
            let sub = lexed
                .positionals
                .get(2)
                .map(|s| s.to_lowercase())
                .unwrap_or_else(|| "list".to_string());
            match sub.as_str() {
                "list" | "ls" => CloudCmd::FilesList {
                    path: lexed.positionals.get(3).cloned(),
                },
                "upload" | "put" => CloudCmd::FilesUpload {
                    local: required_positional(lexed, 3, "local file")?,
                    path: lexed.get("path").map(str::to_string),
                },
                "download" | "get" => CloudCmd::FilesDownload {
                    path: required_positional(lexed, 3, "cloud path")?,
                    output: lexed.get("output").map(str::to_string),
                },
                "mkdir" | "folder" => CloudCmd::FilesMkdir {
                    path: required_positional(lexed, 3, "folder path")?,
                },
                "delete" | "rm" => CloudCmd::FilesDelete {
                    path: required_positional(lexed, 3, "cloud path")?,
                },
                "copy" | "cp" => CloudCmd::FilesCopy {
                    from: required_positional(lexed, 3, "source path")?,
                    to: required_positional(lexed, 4, "destination path")?,
                },
                "move" | "mv" => CloudCmd::FilesMove {
                    from: required_positional(lexed, 3, "source path")?,
                    to: required_positional(lexed, 4, "destination path")?,
                },
                other => return Err(format!("unknown `cloud files` action `{other}`")),
            }
        }
        "browser" => CloudCmd::Browser { profile: profile() },
        "enroll" => CloudCmd::Enroll { profile: profile() },
        _ => return Err(format!("unknown `cloud` action `{raw}`")),
    }))
}
fn parse_backup(lexed: &Lexed) -> Result<Command, String> {
    // Backup verbs collide with global action aliases (`inspect` → `get`),
    // so the raw word wins here; canonical matching covers the rest
    // (`ls` → `list`, …).
    let raw = lexed
        .positionals
        .get(1)
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if raw == "inspect" {
        return Ok(Command::Backup(BackupCmd::Inspect {
            file: required_positional(lexed, 2, "backup file")?,
        }));
    }
    let action = action_at(lexed, "backup")?;
    Ok(Command::Backup(match action.as_str() {
        "create" => BackupCmd::Create {
            profile: lexed
                .profile_selector()
                .or_else(|| lexed.positionals.get(2).cloned())
                .ok_or_else(|| {
                    "missing profile — pass a profile name or --profile NAME".to_string()
                })?,
            output: lexed.get("output").map(str::to_string),
        },
        "workspace" => BackupCmd::Workspace {
            profiles: workspace_profiles(lexed),
            no_agents: lexed.has("no-agents"),
            no_tasks: lexed.has("no-tasks"),
            no_config: lexed.has("no-config"),
            no_enterprise: lexed.has("no-enterprise"),
            include_recordings: lexed.has("include-recordings"),
            output: lexed.get("output").map(str::to_string),
            encrypt: lexed.has("encrypt"),
        },
        "restore" => BackupCmd::Restore {
            file: required_positional(lexed, 2, "backup file")?,
            name_as: lexed.get("as").map(str::to_string),
            only: lexed.get("only").map(str::to_string),
            exclude: lexed.get("exclude").map(str::to_string),
            replace: lexed.has("replace"),
        },
        "inspect" => BackupCmd::Inspect {
            file: required_positional(lexed, 2, "backup file")?,
        },
        "verify" => BackupCmd::Verify {
            file: required_positional(lexed, 2, "backup file")?,
        },
        "history" => BackupCmd::History,
        "list" => BackupCmd::List {
            dir: lexed.get("dir").map(str::to_string),
        },
        other => return Err(format!("unknown `backup` action `{other}`")),
    }))
}

/// Collects `--profiles a,b` plus repeatable `--profile NAME` selectors for
/// `backup workspace`. Empty means every profile on this machine.
fn workspace_profiles(lexed: &Lexed) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(raw) = lexed.get("profiles") {
        out.extend(
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        );
    }
    out.extend(lexed.get_all("profile").iter().map(|s| (*s).to_string()));
    out.sort();
    out.dedup();
    out
}

fn parse_server(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "server")?;
    Ok(Command::Server(match action.as_str() {
        "status" => ServerCmd::Status,
        "start" => ServerCmd::Start,
        "stop" => ServerCmd::Stop,
        "restart" => ServerCmd::Restart,
        other => return Err(format!("unknown `server` action `{other}`")),
    }))
}

fn parse_update(lexed: &Lexed) -> Result<Command, String> {
    let action = action_at(lexed, "update")?;
    Ok(Command::Update(match action.as_str() {
        "status" => UpdateCmd::Status,
        "check" => UpdateCmd::Check,
        "install" => UpdateCmd::Install,
        other => return Err(format!("unknown `update` action `{other}`")),
    }))
}

// --- help --------------------------------------------------------------------

/// One-page help, plus per-resource topics (`keres help profile`).
pub fn help_text(topic: Option<&str>) -> String {
    match topic.map(canonical_resource) {
        Some("profile") => "keres profile — browser workspaces\n\n  list                              List all profiles\n  create NAME [--engine chromium|gecko|camoufox] [--env standard|private|automation|developer] [--as host|windows|linux|macos|android|ios] [--device desktop|laptop|tablet|mobile]\n           [--network direct|socks5|http] [--proxy-host H --proxy-port P] [--url URL] [--headless]\n  open NAME                         Launch the profile (start browsing)\n  get NAME                            Show profile details\n  start NAME / stop NAME [--force]   Start or stop the profile browser\n  update NAME [--rename NEW] [--engine E] [--env V]\n  delete NAME [--force]               Delete a profile (asks first unless --yes)\n  export NAME [--output FILE] [--include-logins --from-state STATE.json]\n                                    Save a portable backup file (v2 when logins included)\n  import FILE [--as NAME]             Restore a profile from a backup file\n  capture-logins NAME                 Save running profile logins to an encrypted vault\n  inject-logins NAME                  Restore the vault into the running profile\n".to_string(),
        Some("agent") => "keres agent — AI browser operators\n\n  list                                        List all agents\n  create NAME [--helper|--observer] [--profile P] [--goal G]\n           [--provider openai|anthropic|google|deepseek|…] [--model M]\n  get NAME / delete NAME                      Inspect or delete an agent\n  run NAME [--goal \"…\"|--prompt \"…\"] [--wait]  Run the agent\n  cancel|pause|resume EXEC                    Control a running execution\n  approvals / approve ID [--deny]             Human-in-the-loop decisions\n  executions NAME                             Finished-run history\n  memory NAME [--add \"note\"|--clear]           Inspect agent memory\n".to_string(),
        Some("task") => "keres task — durable work that agents perform\n\n  list [--status draft|ready|running|…]   List tasks\n  create NAME --agent A --goal \"…\" [--priority low|normal|high|urgent]\n  create NAME --recording REC [--agent A] Replay a recording (ready to run)\n  get|validate|run|pause|resume|cancel|rearm|duplicate NAME\n  attempts NAME / deliveries NAME         Run history and external deliveries\n".to_string(),
        Some("schedule") => "keres schedule — when tasks run (human presets, no cron needed)\n\n  list                                        All scheduled tasks + next run\n  set --task T --every daily|weekday|weekend|weekly|monthly|once|interval\n      --at 09:00 [--days mon,wed,fri] [--date 15] [--once-at 2026-10-01T09:00]\n      [--interval-ms 3600000] [--timezone \"Africa/Lagos\"|profile] [--cron \"0 9 * * *\"]\n  preview --task T [--count 5]              Show upcoming run times\n  pause|resume|disable|enable|clear --task T\n".to_string(),
        Some("auth") => "keres auth — Keres account and Pro entitlement\n\n  login [--email you@example.com]   Sign in (link opens in your browser)\n  logout / status / devices / device-revoke ID / device-approve ID [--deny] / upgrade\n  backend [--set URL|--default|--local-only]\n".to_string(),
        Some("session") => "keres session — live browser connections\n\n  list / open --profile NAME|open --runtime ID / close ID\n  pages ID / page-open ID [--url URL] / page-close ID PAGE / page-focus ID PAGE\n  snapshot ID|--profile NAME [--url URL] [--page PAGE]\n  evaluate ID|--profile NAME [--url URL] --script JS [--page PAGE]\n  read ID|--profile NAME [--url URL] --target CSS [--kind text|attr|html] [--name ATTR] [--page PAGE]\n  scrape ID|--profile NAME [--url URL] [--top N] [--page PAGE] [--open-topics] [--selector CSS]\n".to_string(),
        Some("runtime") => "keres runtime — browser processes\n\n  list / health [ID] / start|stop|restart|recover ID / endpoint ID [--bidi]\n".to_string(),
        Some("engine") => "keres engine — browser engine runtimes\n\n  status [chromium|gecko|camoufox] / discover\n  install|diagnostics|update-check|rollback ENGINE\n".to_string(),
        Some("env") => "keres env — browser environment presets (user word for fingerprint config)\n\n  get|validate|audit|regenerate --profile NAME\n  appearance --profile NAME [--set host|windows|linux|macos|android|ios]\n  device --profile NAME [--set desktop|laptop|tablet|mobile]\n".to_string(),
        Some("network") => "keres network — per-profile connectivity\n\n  get|validate|test --profile NAME\n".to_string(),
        Some("provider") => "keres provider — AI provider keys (stored in the OS keyring, never shown)\n\n  status / setup ID [--api-key KEY] [--base-url URL] / test ID / disconnect ID\n".to_string(),
        Some("mcp") => "keres mcp — AI access to Keres\n\n  status / rotate-token [--reveal]\n".to_string(),
        Some("gateway") => "keres gateway — developer (Playwright-compatible) access\n\n  status / rotate-token [--reveal] / token\n  token                           Show the current token (no rotation, no client is disconnected)\n  serve                           Run the gateway headless (no window) until Ctrl+C\n".to_string(),
        Some("connectors") => "keres connectors — external apps via Composio (Slack, Gmail, …)\n\n  status / connect SERVICE [--account A] / tools [--toolkit K]\n  run TOOL --params '{\"to\":\"…\"}' / disconnect ID\n".to_string(),
        Some("backup") => "keres backup — your workspace, in files you own\n\n  create --profile NAME [--output FILE]            Single profile (.kprofile)\n  workspace [--profiles A,B] [--no-agents] [--no-tasks] [--no-config] [--no-enterprise]\n            [--include-recordings] [--output FILE] [--encrypt]\n                                                 Full workspace (.kbackup)\n  restore FILE [--as NAME] [--only kind:id,…] [--exclude kind:id,…] [--replace]\n  inspect FILE / verify FILE                     Look before restoring\n  history                                        Local backup log\n  list [--dir DIR]                               .kprofile + .kbackup files\n".to_string(),
        Some("server") => "keres server — headless Keres health\n\n  status   (start/stop are managed by the Desktop app in this build)\n".to_string(),
        Some("cloud") => "keres cloud - Keres Cloud machines, schedules, jobs, and files\n\n  status / enable [--pack efficient|balanced|power] / disable / remove\n  sync [--profile NAME] / run TASK [--profile NAME]\n  schedules / jobs / clear / browser / enroll\n  files list|upload|download|mkdir|delete|copy|move\n  api METHOD /v1/cloud/PATH [--body JSON]\n".to_string(),
        Some("update") => "keres update — application updates\n\n  status / check / install\n".to_string(),
        _ => "keres — the command line for Keres Browser\n\nMost useful first:\n  keres open \"Client A\"          Launch a profile (creates it if missing)\n  keres run my-task               Run a task by name\n  keres status                    Health + counts\n  keres doctor                    Diagnose problems\n\nEverything Keres can do:\n  auth        Sign in, devices, Pro entitlement      profile     Browser workspaces\n  session     Live browser connections              runtime     Browser processes\n  engine      Browser engine runtimes               env         Browser environment\n  network     Per-profile connectivity              agent       AI browser operators\n  task        Durable work for agents               schedule    When tasks run\n  provider    AI provider keys                      mcp         AI access\n  gateway     Developer access                      connectors  External apps\n  backup      Portable profile backups              server      Headless health\n  update      Application updates\n  logs        Recent logs\n  menu        Interactive menu (same as running keres with no arguments)\n\nGlobal flags: --output json|table   --yes (skip confirmations)   --dry-run\n\nRun `keres help <topic>` for details, e.g. `keres help schedule`.\n"
            .to_string(),
    }
}
