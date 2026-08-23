//! Ephemeral loopback port reservation, shared by engine launchers.

use std::net::TcpListener;

use crate::errors::KeresError;

/// How many times a port bind is retried before failing. Retries cover
/// transient bind failures (e.g. ephemeral-range pressure). A port stolen
/// between release and browser bind still fails loudly at spawn — that race
/// is documented rather than hidden.
const BIND_ATTEMPTS: usize = 3;

/// Reserves an ephemeral loopback port, retrying transient bind failures.
pub fn pick_free_port() -> Result<u16, KeresError> {
    pick_free_port_with_attempts(BIND_ATTEMPTS)
}

pub fn pick_free_port_with_attempts(attempts: usize) -> Result<u16, KeresError> {
    let mut last_error: Option<KeresError> = None;
    for attempt in 0..attempts.max(1) {
        match try_pick_free_port() {
            Ok(port) => return Ok(port),
            Err(error) => {
                if attempt + 1 < attempts.max(1) {
                    log::warn!("port reservation failed (attempt {attempt}): {error}");
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                last_error = Some(error);
            }
        }
    }
    Err(last_error
        .unwrap_or_else(|| KeresError::engine_startup_failed("unable to reserve a debug port")))
}

fn try_pick_free_port() -> Result<u16, KeresError> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|error| {
        KeresError::engine_startup_failed(format!("unable to reserve a debug port: {error}"))
    })?;
    let port = listener
        .local_addr()
        .map_err(|error| {
            KeresError::engine_startup_failed(format!("unable to read reserved port: {error}"))
        })?
        .port();
    drop(listener);
    Ok(port)
}

/// Binds a specific loopback port and immediately releases it. Used by tests
/// to prove the structured failure path when a port cannot be reserved.
#[cfg(test)]
pub fn reserve_fixed_port(port: u16) -> Result<(), KeresError> {
    TcpListener::bind(("127.0.0.1", port))
        .map(drop)
        .map_err(|error| {
            KeresError::engine_startup_failed(format!("unable to reserve port {port}: {error}"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_free_port_returns_a_loopback_port() {
        let port = pick_free_port().unwrap();
        assert!(port > 0);
    }

    #[test]
    fn repeated_picks_succeed_under_retry_budget() {
        for _ in 0..8 {
            pick_free_port().unwrap();
        }
    }

    #[test]
    fn zero_attempts_still_tries_once() {
        pick_free_port_with_attempts(0).unwrap();
    }

    #[test]
    fn occupied_fixed_port_fails_structured() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let error = reserve_fixed_port(port).unwrap_err();
        assert_eq!(error.code, "ENGINE_STARTUP_FAILED");
        drop(listener);
    }
}
