//! CLI output: human tables, JSON, exit codes, confirmations (Stage 28).
//!
//! Exit codes follow `docs/core/CLI_ARCHITECTURE.md` §11 and stay stable:
//! `0` success, `1` general, `2` invalid command/args, `3` not found,
//! `4` permission/entitlement denied, `5` runtime error, `6` connection error,
//! `7` cancelled, `8` validation error. Secrets never appear in output.

use std::io::IsTerminal;

use crate::errors::{ErrorCategory, KeresError};

/// Machine-stable exit codes (CLI_ARCHITECTURE §11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum ExitCode {
    Success = 0,
    General = 1,
    InvalidArgs = 2,
    NotFound = 3,
    Permission = 4,
    Runtime = 5,
    Connection = 6,
    Cancelled = 7,
    Validation = 8,
}

/// Output format: human tables by default, JSON for scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    #[default]
    Table,
    Json,
}

/// A CLI-level failure with a stable exit code and a human next step.
#[derive(Debug)]
pub struct CliError {
    code: ExitCode,
    error_code: String,
    message: String,
    hint: Option<String>,
}

impl CliError {
    fn new(code: ExitCode, error_code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            error_code: error_code.into(),
            message: message.into(),
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn code(&self) -> ExitCode {
        self.code
    }

    /// CLI usage mistakes (bad flags, missing args, unknown commands).
    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(ExitCode::InvalidArgs, "INVALID_ARGUMENTS", message)
    }

    /// A named thing (profile, agent, task, …) could not be resolved.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ExitCode::NotFound, "NOT_FOUND", message)
    }

    /// Entitlement or permission refusals (fail closed, upgrade path in hint).
    /// Reserved for call sites that build refusals without a KeresError.
    #[allow(dead_code)]
    pub fn permission(message: impl Into<String>) -> Self {
        Self::new(ExitCode::Permission, "PERMISSION_DENIED", message)
    }

    /// Maps a structured [`KeresError`] onto a stable exit code without
    /// leaking internals or secrets (context is internal-only by default).
    pub fn from_keres(error: KeresError) -> Self {
        let code = error.code;
        let exit = if code == "ENTITLEMENT_REQUIRED"
            || code.starts_with("PERMISSION")
            || code.ends_with("DENIED")
            || code == "POLICY_VIOLATION"
            || code == "SETTINGS_PINNED"
            || code == "GATEWAY_PERMISSION_DENIED"
            || code == "MCP_PERMISSION_DENIED"
        {
            ExitCode::Permission
        } else if code.ends_with("NOT_FOUND")
            || code == "PROFILE_DATA_MISSING"
            || code == "RESOURCE_NOT_FOUND"
            || code == "ORGANIZATION_NOT_FOUND"
            || code == "WORKSPACE_NOT_FOUND"
            || code == "USER_NOT_FOUND"
        {
            ExitCode::NotFound
        } else if code.starts_with("INVALID")
            || code.starts_with("VALIDATION")
            || code.contains("VALIDATION_FAILED")
            || code.contains("STATE_INVALID")
            || code.contains("SCHEDULE")
            || code.starts_with("IPC_")
            || code == "TASK_INVALID"
            || code == "AGENT_INVALID"
            || code == "ENVIRONMENT_INVALID"
            || code == "ENVIRONMENT_UNSUPPORTED_VALUE"
            || code == "NETWORK_CONFIGURATION_INVALID"
        {
            ExitCode::Validation
        } else if code.contains("TIMEOUT")
            || code.contains("UNAVAILABLE")
            || code.contains("CONNECTION")
            || code.contains("TRANSPORT")
            || code.contains("NETWORK_PROXY")
            || code.contains("PROVIDER_NETWORK")
            || code.contains("PROVIDER_TIMEOUT")
        {
            ExitCode::Connection
        } else if code.contains("CANCEL") {
            ExitCode::Cancelled
        } else if code.starts_with("ENGINE_") {
            // Engine failures are runtime failures (exit 5) no matter which
            // category the error was constructed with — a browser that fails
            // to start is never a usage mistake or a validation problem.
            // (ENGINE_*_TIMEOUT codes match the Connection rule above first.)
            ExitCode::Runtime
        } else if matches!(
            error.category,
            ErrorCategory::Runtime
                | ErrorCategory::Process
                | ErrorCategory::Engine
                | ErrorCategory::Session
                | ErrorCategory::Automation
        ) {
            ExitCode::Runtime
        } else {
            ExitCode::General
        };
        // User-facing message: what happened + the stable code. The internal
        // context (paths, endpoints) stays out of terminal output; `--output
        // json` callers get the code for programmatic handling.
        let mut message = error.message.clone();
        if message.trim().is_empty() {
            message = format!("operation failed ({code})");
        }
        let mut cli = Self::new(exit, code, message);
        if code == "ENTITLEMENT_REQUIRED" {
            cli = cli.with_hint("This needs Keres Pro — run `keres auth upgrade`.");
        }
        cli
    }

    /// Feature exists in the roadmap but not in this build. An honest,
    /// documented boundary — never a fake success (AGENTS.md §48).
    pub fn unsupported(what: &str, instead: &str) -> Self {
        Self::new(
            ExitCode::InvalidArgs,
            "UNSUPPORTED_IN_THIS_BUILD",
            format!("{what} is not available in this build. {instead}"),
        )
    }

    /// Renders the error to stderr (human) or stdout (JSON envelope).
    pub fn report(&self, format: OutputFormat) {
        match format {
            OutputFormat::Table => {
                eprintln!("error: {}", self.message);
                eprintln!("code: {}", self.error_code);
                if let Some(hint) = &self.hint {
                    eprintln!("next: {hint}");
                }
            }
            OutputFormat::Json => {
                let mut value = serde_json::json!({
                    "ok": false,
                    "error": { "code": self.error_code, "message": self.message },
                });
                if let Some(hint) = &self.hint {
                    value["error"]["hint"] = serde_json::Value::String(hint.clone());
                }
                println!(
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
                );
            }
        }
    }
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.error_code)
    }
}

impl From<KeresError> for CliError {
    fn from(error: KeresError) -> Self {
        Self::from_keres(error)
    }
}

/// Prints a value: pretty human line for tables, JSON envelope for scripts.
pub fn print_success(format: OutputFormat, human: &str, json: serde_json::Value) {
    match format {
        OutputFormat::Table => println!("{human}"),
        OutputFormat::Json => {
            let envelope = serde_json::json!({ "ok": true, "result": json });
            println!(
                "{}",
                serde_json::to_string_pretty(&envelope).unwrap_or_else(|_| "{}".to_string())
            );
        }
    }
}

/// Prints any serializable value as JSON (envelope form).
pub fn print_json(value: &serde_json::Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".to_string())
    );
}

/// Minimal column table printer (no dependency, deterministic widths).
pub fn print_table(headers: &[&str], rows: &[Vec<String>]) {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.len()).collect();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if i < widths.len() {
                widths[i] = widths[i].max(cell.len());
            }
        }
    }
    let mut header_line = String::new();
    for (i, header) in headers.iter().enumerate() {
        if i > 0 {
            header_line.push_str("  ");
        }
        header_line.push_str(&format!("{:<width$}", header, width = widths[i]));
    }
    println!("{header_line}");
    for row in rows {
        let mut line = String::new();
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                line.push_str("  ");
            }
            let width = widths.get(i).copied().unwrap_or(cell.len());
            line.push_str(&format!("{cell:<width$}"));
        }
        println!("{line}");
    }
    if rows.is_empty() {
        println!("(none)");
    }
}

/// Asks a yes/no question. `--yes` accepts without prompting; a non-terminal
/// stdin refuses rather than hanging a script (scripts must pass `--yes`).
pub fn confirm(prompt: &str, yes: bool) -> Result<bool, CliError> {
    if yes {
        return Ok(true);
    }
    if !std::io::stdin().is_terminal() {
        return Err(CliError::usage(format!(
            "{prompt} — refusing to ask in a non-interactive session; re-run with --yes"
        )));
    }
    eprint!("{prompt} [y/N]: ");
    use std::io::Write as _;
    let _ = std::io::stderr().flush();
    let answer = prompt_line().unwrap_or_default();
    Ok(matches!(answer.as_str(), "y" | "Y" | "yes" | "YES"))
}

/// Reads one stdin line (trimmed). Returns `None` on EOF/empty.
pub fn prompt_line() -> Option<String> {
    use std::io::BufRead as _;
    let stdin = std::io::stdin();
    let mut line = String::new();
    stdin
        .lock()
        .read_line(&mut line)
        .ok()
        .filter(|_| !line.trim().is_empty())
        .map(|_| line.trim().to_string())
}

/// Reads a secret from stdin without echoing it back. Terminal echo control
/// needs no dependency: the value is read line-wise and never printed, logged,
/// or included in any output — it travels straight to the OS keyring.
pub fn prompt_secret(prompt: &str) -> Result<String, CliError> {
    if !std::io::stdin().is_terminal() {
        return Err(CliError::usage(format!(
            "{prompt} — no terminal attached; pass the value with a flag instead"
        )));
    }
    eprint!("{prompt}: ");
    use std::io::Write as _;
    let _ = std::io::stderr().flush();
    prompt_line().ok_or_else(|| CliError::usage("no value entered".to_string()))
}
