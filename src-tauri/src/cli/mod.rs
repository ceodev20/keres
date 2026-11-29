//! Keres CLI (Stage 28).
//!
//! A headless, scriptable interface to the same Keres Core the Desktop uses.
//! The CLI builds the identical manager stack through the shared `build_*`
//! constructors in the crate root (passing `None` for the Tauri app handle),
//! so there is exactly one runtime, one task system, one permission system.
//!
//! Design notes (see `docs/core/CLI_ARCHITECTURE.md` and `api/CLI_API.md`):
//!
//! - Zero new dependencies: the argument parser below is hand-rolled and
//!   fully unit-tested, keeping the binary small (AGENTS.md Â§26).
//! - `keres <resource> <action> [options]` is canonical; short DWIM verbs
//!   (`open`, `run`, `stop`) are thin aliases over the same executors.
//! - Human-readable tables by default, `--output json` for scripts.
//! - Destructive operations require a TTY confirmation or `--yes`.
//! - The STAGES.md examples are illustrative; this CLI covers every Core
//!   domain (profiles, sessions, runtimes, engines, environments, networks,
//!   agents, tasks, schedules, providers, MCP, gateway, connectors, backups).

pub(crate) mod core;
mod exec;
mod exec_agent_task;
mod exec_cloud;
mod exec_system;
mod exec_vault;
mod exec_workspace;
mod logging;
mod output;
mod parser;
mod resolve;

#[cfg(test)]
mod tests;

pub use output::{ExitCode, OutputFormat};
pub use parser::{parse, Command, GlobalFlags, Parsed};

/// CLI entry point used by the `keres-cli` binary. Returns a process exit
/// code from [`ExitCode`]; never panics on user errors.
pub fn run(argv: Vec<String>) -> i32 {
    let parsed = match parse(argv) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("error: {error}");
            eprintln!("Run `keres help` for usage.");
            return ExitCode::InvalidArgs as i32;
        }
    };
    if matches!(parsed.command, Command::Help { .. }) {
        print_help_topic(parsed.command);
        return ExitCode::Success as i32;
    }
    if matches!(parsed.command, Command::Version) {
        println!("keres {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::Success as i32;
    }
    let format = parsed.global.output;
    match exec::execute(parsed) {
        Ok(()) => ExitCode::Success as i32,
        Err(error) => {
            error.report(format);
            error.code() as i32
        }
    }
}

fn print_help_topic(command: Command) {
    if let Command::Help { topic } = command {
        print!("{}", parser::help_text(topic.as_deref()));
    }
}
