//! `keres-runner`: headless cloud execution binary (Stage 31B).
//!
//! Started as PID 1 inside the pre-baked Linux image. Reads the machine token
//! from the environment, claims jobs from the Keres control plane, executes
//! through the shared Core, reports the result, and exits. Exiting is the
//! provider's sleep signal.

fn main() {
    std::process::exit(keres_lib::cloud::runner::run_from_env());
}
