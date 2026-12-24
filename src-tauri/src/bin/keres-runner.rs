//! `keres-runner`: headless cloud execution binary (Stage 31B).
//!
//! Started as PID 1 inside the pre-baked Linux image. Reads the machine token
//! from the environment, claims jobs from the Keres control plane, executes
//! through the shared Core, reports the result, and exits. Exiting is the
//! provider's sleep signal.

use std::io::Write;

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(
            stderr,
            "[{}] {}: {}",
            record.level(),
            record.target(),
            record.args()
        );
    }

    fn flush(&self) {
        let _ = std::io::stderr().flush();
    }
}

static LOGGER: StderrLogger = StderrLogger;

fn main() {
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(log::LevelFilter::Info);
    std::process::exit(keres_lib::cloud::runner::run_from_env());
}
