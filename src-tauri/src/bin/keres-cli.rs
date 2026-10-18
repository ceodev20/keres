//! `keres-cli`: the Stage 28 headless command line for Keres Browser.
//!
//! The binary presents itself as `keres` (see the help text) and is built
//! alongside the Desktop from the same Core: `cargo build --bin keres-cli`.
//! It shares storage, keyring, and licensing with the Desktop app, so
//! profiles created in one surface appear in the other.

fn main() {
    let code = keres_lib::cli::run(std::env::args().collect());
    std::process::exit(code);
}
