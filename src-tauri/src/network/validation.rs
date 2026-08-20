//! Network configuration validation (Stage 8).
//!
//! Validation is the single enforcement point for profile network data. It is
//! intentionally strict about proxy shape (host/port/missing details) and
//! credential references. A profile that requires a proxy must never silently
//! become direct: if the proxy cannot be validated here, the profile is
//! refused at create/update time and again at launch resolution.

use crate::errors::KeresError;
use crate::profile::model::{NetworkMode, ProfileNetwork, ProxyAuth, ProxyConfig};

pub const MIN_PORT: u16 = 1;
pub const MAX_HOST_LEN: usize = 255;

/// Validates the profile's network configuration. Direct mode is always valid;
/// proxy mode requires a complete, well-formed proxy and a valid credential
/// reference when authentication is configured.
pub fn validate_network(network: &ProfileNetwork) -> Result<(), KeresError> {
    match network.mode {
        NetworkMode::Direct => Ok(()),
        NetworkMode::Proxy => {
            let proxy = network.proxy.as_ref().ok_or_else(|| {
                KeresError::network_configuration_invalid(
                    "the profile requires a proxy, but no proxy details are configured",
                )
            })?;
            validate_proxy(proxy)
        }
    }
}

/// Validates a proxy endpoint: non-empty well-formed host, in-range port, and
/// a credential reference when authentication is requested.
pub fn validate_proxy(proxy: &ProxyConfig) -> Result<(), KeresError> {
    validate_host(&proxy.host)?;
    // `port` is a u16, so the upper bound is enforced by the type system.
    if proxy.port < MIN_PORT {
        return Err(KeresError::network_configuration_invalid(format!(
            "proxy port must be at least {MIN_PORT}"
        )));
    }
    if let ProxyAuth::Credentials { credential_id } = &proxy.auth {
        if credential_id.trim().is_empty() {
            return Err(KeresError::network_configuration_invalid(
                "proxy authentication requires a credential",
            ));
        }
    }
    Ok(())
}

/// Validates a proxy hostname: non-empty, within length bounds, no whitespace,
/// control characters, scheme, or embedded userinfo/port.
pub fn validate_host(host: &str) -> Result<(), KeresError> {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return Err(KeresError::network_configuration_invalid(
            "proxy host must not be empty",
        ));
    }
    if trimmed.chars().count() > MAX_HOST_LEN {
        return Err(KeresError::network_configuration_invalid(format!(
            "proxy host must be at most {MAX_HOST_LEN} characters"
        )));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(KeresError::network_configuration_invalid(
            "proxy host must not contain whitespace or control characters",
        ));
    }
    if trimmed.contains("://") {
        return Err(KeresError::network_configuration_invalid(
            "proxy host must be a bare hostname or IP address, without a scheme",
        ));
    }
    if trimmed.contains('@') {
        return Err(KeresError::network_configuration_invalid(
            "proxy host must not embed credentials",
        ));
    }
    if trimmed.contains(':') {
        // A colon is only legal for an unbracketed IPv6 literal; reject
        // anything that is not a valid IPv6 address.
        if trimmed.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(KeresError::network_configuration_invalid(
                "proxy host must not embed a port; use the port field",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::model::{DnsMode, ProxyProtocol};

    fn proxy_config(host: &str, port: u16, auth: ProxyAuth) -> ProxyConfig {
        ProxyConfig {
            protocol: ProxyProtocol::Http,
            host: host.to_string(),
            port,
            auth,
        }
    }

    fn network(mode: NetworkMode, proxy: Option<ProxyConfig>) -> ProfileNetwork {
        ProfileNetwork {
            mode,
            proxy,
            dns_mode: DnsMode::Automatic,
        }
    }

    #[test]
    fn direct_network_is_always_valid() {
        assert!(validate_network(&network(NetworkMode::Direct, None)).is_ok());
    }

    #[test]
    fn proxy_mode_requires_details() {
        let error = validate_network(&network(NetworkMode::Proxy, None)).unwrap_err();
        assert_eq!(error.code, "NETWORK_CONFIGURATION_INVALID");
    }

    #[test]
    fn valid_proxies_pass() {
        for host in [
            "proxy.example.com".to_string(),
            "127.0.0.1".to_string(),
            "::1".to_string(),
        ] {
            assert!(validate_proxy(&proxy_config(&host, 8080, ProxyAuth::None)).is_ok());
        }
    }

    #[test]
    fn empty_or_invalid_hosts_are_rejected() {
        for host in [
            "",
            "   ",
            "http://proxy.example.com",
            "user@host",
            "host:8080",
        ] {
            let error = validate_proxy(&proxy_config(host, 8080, ProxyAuth::None)).unwrap_err();
            assert_eq!(error.code, "NETWORK_CONFIGURATION_INVALID", "host {host:?}");
        }
    }

    #[test]
    fn ports_outside_range_are_rejected() {
        assert!(validate_proxy(&proxy_config("host", 0, ProxyAuth::None)).is_err());
        assert!(validate_proxy(&proxy_config("host", 1, ProxyAuth::None)).is_ok());
        assert!(validate_proxy(&proxy_config("host", 65_535, ProxyAuth::None)).is_ok());
    }

    #[test]
    fn credential_reference_is_required_for_auth() {
        let error = validate_proxy(&proxy_config(
            "host",
            8080,
            ProxyAuth::Credentials {
                credential_id: "  ".to_string(),
            },
        ))
        .unwrap_err();
        assert_eq!(error.code, "NETWORK_CONFIGURATION_INVALID");
        assert!(validate_proxy(&proxy_config(
            "host",
            8080,
            ProxyAuth::Credentials {
                credential_id: "cred_1".to_string(),
            },
        ))
        .is_ok());
    }
}
