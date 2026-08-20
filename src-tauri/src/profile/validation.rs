use crate::errors::KeresError;
use crate::profile::model::ProfileNetwork;

pub const MAX_NAME_LEN: usize = 64;

/// Validates a profile display name. Names are user-facing labels: duplicates
/// are allowed, but they must be non-empty, short, and free of control chars.
pub fn validate_name(name: &str) -> Result<(), KeresError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(KeresError::invalid_profile(
            "profile name must not be empty",
        ));
    }
    if trimmed.chars().count() > MAX_NAME_LEN {
        return Err(KeresError::invalid_profile(format!(
            "profile name must be at most {MAX_NAME_LEN} characters"
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(KeresError::invalid_profile(
            "profile name must not contain control characters",
        ));
    }
    Ok(())
}

/// Validates a startup page. Only http/https URLs are accepted so a profile can
/// never be pointed at an arbitrary local scheme or command handler.
pub fn validate_startup_url(url: &str) -> Result<(), KeresError> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(KeresError::invalid_profile("startup_url must not be empty"));
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(KeresError::invalid_profile(
            "startup_url must start with http:// or https://",
        ));
    }
    Ok(())
}

/// Validates profile network configuration. Both `direct` and `proxy` modes are
/// valid profile data; applying a proxy belongs to the network layer (Stage 8).
/// Delegates to the network validator so there is a single enforcement point.
pub fn validate_network(network: &ProfileNetwork) -> Result<(), KeresError> {
    crate::network::validation::validate_network(network)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::model::{DnsMode, NetworkMode, ProfileNetwork, ProxyConfig, ProxyProtocol};

    fn network(mode: NetworkMode) -> ProfileNetwork {
        ProfileNetwork {
            mode,
            proxy: None,
            dns_mode: DnsMode::Automatic,
        }
    }

    #[test]
    fn valid_names_pass() {
        assert!(validate_name("Marketing").is_ok());
        assert!(validate_name("  Client A  ").is_ok());
        assert!(validate_name(&"a".repeat(64)).is_ok());
    }

    #[test]
    fn empty_names_are_rejected() {
        assert_eq!(validate_name("").unwrap_err().code, "INVALID_PROFILE");
        assert_eq!(validate_name("   ").unwrap_err().code, "INVALID_PROFILE");
    }

    #[test]
    fn overlong_names_are_rejected() {
        assert!(validate_name(&"a".repeat(65)).is_err());
    }

    #[test]
    fn control_characters_are_rejected() {
        assert!(validate_name("bad\nname").is_err());
    }

    #[test]
    fn valid_startup_urls_pass() {
        assert!(validate_startup_url("https://example.com").is_ok());
        assert!(validate_startup_url("http://localhost:8080").is_ok());
    }

    #[test]
    fn non_http_startup_urls_are_rejected() {
        assert!(validate_startup_url("file:///etc/passwd").is_err());
        assert!(validate_startup_url("javascript:alert(1)").is_err());
        assert!(validate_startup_url("").is_err());
    }

    #[test]
    fn direct_is_valid_and_proxy_without_details_is_invalid() {
        assert!(validate_network(&network(NetworkMode::Direct)).is_ok());
        let error = validate_network(&network(NetworkMode::Proxy)).unwrap_err();
        assert_eq!(error.code, "NETWORK_CONFIGURATION_INVALID");
    }

    #[test]
    fn complete_proxy_config_passes_validation() {
        let config = ProfileNetwork {
            mode: NetworkMode::Proxy,
            proxy: Some(ProxyConfig {
                protocol: ProxyProtocol::Socks5,
                host: "proxy.example.com".to_string(),
                port: 1080,
                auth: crate::profile::model::ProxyAuth::None,
            }),
            dns_mode: DnsMode::Automatic,
        };
        assert!(validate_network(&config).is_ok());
    }

    #[test]
    fn proxy_without_details_is_rejected() {
        let config = ProfileNetwork {
            mode: NetworkMode::Proxy,
            proxy: None,
            dns_mode: DnsMode::Automatic,
        };
        assert_eq!(
            validate_network(&config).unwrap_err().code,
            "NETWORK_CONFIGURATION_INVALID"
        );
    }
}
