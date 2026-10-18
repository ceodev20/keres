//! Backup password source (Stage 30 / ADR-036).
//!
//! Mirrors the vault convention exactly: passwords arrive via stdin prompt or
//! `KERES_BACKUP_PASSWORD` (headless VPS, CI) — never a CLI flag, never logs,
//! never error context. There is intentionally no `--password` option.

use zeroize::Zeroizing;

use crate::errors::KeresError;

/// Reads a password from the terminal without echo. The secret is the return
/// value only; the prompt goes to stderr so stdout stays script-parseable.
pub fn read_password_stdin(prompt: &str) -> Result<Zeroizing<String>, KeresError> {
    use std::io::Write as _;
    let mut stderr = std::io::stderr();
    let _ = write!(stderr, "{prompt}");
    let _ = stderr.flush();
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).map_err(|error| {
        KeresError::backup_password_unavailable().with_context(error.to_string())
    })?;
    while line.ends_with('\n') || line.ends_with('\r') {
        line.pop();
    }
    if line.is_empty() {
        return Err(KeresError::backup_password_unavailable());
    }
    Ok(Zeroizing::new(line))
}

/// `KERES_BACKUP_PASSWORD` when set and non-empty, otherwise an interactive
/// stdin prompt. An exported-but-empty variable falls through to stdin so it
/// can never silently blank the password.
pub fn password_from_env_or_stdin(prompt: &str) -> Result<Zeroizing<String>, KeresError> {
    if let Ok(from_env) = std::env::var("KERES_BACKUP_PASSWORD") {
        if !from_env.is_empty() {
            return Ok(Zeroizing::new(from_env));
        }
    }
    read_password_stdin(prompt)
}
