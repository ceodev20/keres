//! Ephemeral loopback port reservation, shared by engine launchers.

use std::net::TcpListener;

use crate::errors::KeresError;

/// Reserves an ephemeral loopback port. The listener is released immediately;
/// a race is possible but vanishingly unlikely and fails loudly at spawn.
pub fn pick_free_port() -> Result<u16, KeresError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_free_port_returns_a_loopback_port() {
        let port = pick_free_port().unwrap();
        assert!(port > 0);
    }
}
