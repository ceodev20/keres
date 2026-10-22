use serde::{Deserialize, Serialize};

pub fn os() -> &'static str {
    std::env::consts::OS
}

pub fn arch() -> &'static str {
    std::env::consts::ARCH
}

pub fn family() -> &'static str {
    std::env::consts::FAMILY
}

/// True when something is accepting connections on `port` right now.
///
/// The MCP and gateway surfaces report on the MACHINE, not on the current
/// process: a short-lived CLI command does not own those listeners (the
/// desktop app or a headless server does), so "is it running?" has to be
/// answered by looking at the port, not at this process's own listener.
pub fn port_is_live(port: u16) -> bool {
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
    use std::time::Duration;
    let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    TcpStream::connect_timeout(&address, Duration::from_millis(400)).is_ok()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfoDto {
    pub os: String,
    pub arch: String,
    pub family: String,
    pub runtime_dir: String,
}

impl PlatformInfoDto {
    pub fn new(runtime_dir: impl Into<String>) -> Self {
        Self {
            os: os().to_string(),
            arch: arch().to_string(),
            family: family().to_string(),
            runtime_dir: runtime_dir.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_constants_are_non_empty() {
        assert!(!os().is_empty());
        assert!(!arch().is_empty());
        assert!(!family().is_empty());
    }

    #[test]
    fn platform_info_dto_round_trips() {
        let dto = PlatformInfoDto::new("C:\\data\\runtimes");
        let json = serde_json::to_string(&dto).unwrap();
        let decoded: PlatformInfoDto = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, dto);
        assert_eq!(decoded.os, os());
        assert_eq!(decoded.runtime_dir, "C:\\data\\runtimes");
    }

    #[test]
    fn a_closed_port_is_not_live() {
        // Port 1 is reserved and never listening in practice.
        assert!(!port_is_live(1));
    }

    #[test]
    fn a_bound_port_is_live() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        assert!(port_is_live(port));
    }
}
