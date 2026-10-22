//! File logging for the headless CLI.
//!
//! The Desktop app logs through the Tauri log plugin. The CLI has no Tauri
//! app, so its `log::` calls used to go nowhere: a warning from the runtime
//! ("click target covered by overlay") was invisible, which made every
//! runtime bug harder to diagnose than it needed to be.
//!
//! This writes the same redacted lines to `<data>/logs/cli.log`, so
//! `keres logs` and a bug report can see what a headless run actually did.
//! Verbosity: INFO by default, DEBUG with `KERES_LOG=debug`.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::Mutex;

use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::logging::redact;

/// A tiny append-only file logger. One file, no rotation: a CLI run is
/// short, and the file is truncated by size in [`flush_and_trim`].
struct CliFileLogger {
    file: Mutex<File>,
}

impl Log for CliFileLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now =
            time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        let timestamp = now
            .format(&time::macros::format_description!(
                "[year]-[month]-[day]T[hour]:[minute]:[second]"
            ))
            .unwrap_or_else(|_| "????-??-??T??:??:??".to_string());
        let line = format!(
            "[{timestamp}][{}][{}] {}\n",
            record.level(),
            record.target(),
            redact(&record.args().to_string())
        );
        if let Ok(mut file) = self.file.lock() {
            let _ = file.write_all(line.as_bytes());
            let _ = file.flush();
        }
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

/// Starts CLI logging into `<log_dir>/cli.log`.
///
/// Best-effort: a CLI command must never fail because logging could not
/// start. `KERES_LOG=debug` turns on the debug level (the recipe/automation
/// internals live there).
pub fn init(log_dir: &std::path::Path) {
    let level = match std::env::var("KERES_LOG")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "debug" | "trace" => LevelFilter::Debug,
        "warn" => LevelFilter::Warn,
        "error" => LevelFilter::Error,
        _ => LevelFilter::Info,
    };
    if std::fs::create_dir_all(log_dir).is_err() {
        return;
    }
    let path = log_dir.join("cli.log");
    let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    let logger = CliFileLogger {
        file: Mutex::new(file),
    };
    // `set_logger` fails when a logger is already installed (the desktop
    // app, or a second CLI call in the same process). That is fine: the
    // first one wins.
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(level);
        log::info!("cli logging started at {}", path.display());
    }
}

/// The effective level, for diagnostics.
#[allow(dead_code)]
pub fn level() -> Level {
    log::max_level().to_level().unwrap_or(Level::Info)
}
