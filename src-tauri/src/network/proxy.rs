//! Proxy URL construction and parsing (Stage 8).
//!
//! Keres builds engine-ready proxy URLs from the product-level proxy model and
//! parses them back at the Gecko boundary. Credentials may be embedded in a URL
//! only for Chromium (`--proxy-server=user:pass@host:port`); the Gecko adapter
//! rejects any userinfo because stock Gecko has no reliable pref-based
//! credential path.

use std::net::Ipv6Addr;

use crate::errors::KeresError;
use crate::network::model::ProxyTarget;
use crate::profile::model::ProxyProtocol;

/// Renders a credential-free proxy URL: `scheme://host:port`.
pub fn build_proxy_url(protocol: ProxyProtocol, host: &str, port: u16) -> String {
    format!("{}://{}:{}", protocol, bracket_if_v6(host), port)
}

/// Renders a proxy URL with embedded credentials (Chromium only).
/// The returned value is transient: it must never be logged, persisted, or
/// exposed over IPC.
pub fn with_credentials(url: &str, username: &str, password: &str) -> String {
    let (scheme, rest) = match url.split_once("://") {
        Some((scheme, rest)) => (scheme, rest),
        None => return url.to_string(),
    };
    format!(
        "{scheme}://{}:{}@{rest}",
        escape_userinfo(username),
        escape_userinfo(password)
    )
}

/// Parses a proxy URL back into its parts. Userinfo is preserved in the result
/// so the Gecko boundary can reject it explicitly rather than silently
/// dropping credentials.
pub fn parse_proxy_url(url: &str) -> Result<ProxyTarget, KeresError> {
    let (scheme, rest) = url.split_once("://").ok_or_else(|| {
        KeresError::network_configuration_invalid("proxy URL is missing a scheme")
    })?;
    let protocol = match scheme.to_ascii_lowercase().as_str() {
        "http" => ProxyProtocol::Http,
        "https" => ProxyProtocol::Https,
        "socks5" => ProxyProtocol::Socks5,
        "socks" => ProxyProtocol::Socks5,
        other => {
            return Err(KeresError::network_configuration_invalid(format!(
                "unsupported proxy scheme {other:?}"
            )));
        }
    };

    let (authority, userinfo) = match rest.rsplit_once('@') {
        Some((userinfo, authority)) => (authority, Some(userinfo)),
        None => (rest, None),
    };

    let (host, port) = split_host_port(authority)?;
    if port == 0 {
        return Err(KeresError::network_configuration_invalid(
            "proxy port must not be zero",
        ));
    }

    let userinfo = userinfo.map(|part| {
        let (user, pass) = match part.split_once(':') {
            Some((user, pass)) => (user.to_string(), pass.to_string()),
            None => (part.to_string(), String::new()),
        };
        (user, pass)
    });

    Ok(ProxyTarget {
        protocol,
        host,
        port,
        userinfo,
    })
}

fn split_host_port(authority: &str) -> Result<(String, u16), KeresError> {
    // IPv6 literals are wrapped in brackets: `[::1]:1080`.
    if let Some(rest) = authority.strip_prefix('[') {
        let close = rest.find(']').ok_or_else(|| {
            KeresError::network_configuration_invalid("proxy host has an unbalanced bracket")
        })?;
        let host = &rest[..close];
        host.parse::<Ipv6Addr>().map_err(|_| {
            KeresError::network_configuration_invalid("proxy host is not a valid IPv6 address")
        })?;
        let after = &rest[close + 1..];
        let port = if let Some(port) = after.strip_prefix(':') {
            parse_port(port)?
        } else {
            0
        };
        return Ok((host.to_string(), port));
    }

    match authority.rsplit_once(':') {
        Some((host, port)) => Ok((host.to_string(), parse_port(port)?)),
        None => Ok((authority.to_string(), 0)),
    }
}

fn parse_port(port: &str) -> Result<u16, KeresError> {
    let port: u16 = port.parse().map_err(|_| {
        KeresError::network_configuration_invalid(format!("invalid proxy port {port:?}"))
    })?;
    if port == 0 {
        return Err(KeresError::network_configuration_invalid(
            "proxy port must not be zero",
        ));
    }
    Ok(port)
}

fn bracket_if_v6(host: &str) -> String {
    if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    }
}

fn escape_userinfo(value: &str) -> String {
    // Chrome's proxy URL accepts percent-encoded userinfo; escape characters
    // that would corrupt the URL structure.
    value
        .chars()
        .map(|c| match c {
            '@' | ':' | '/' | '\\' | '%' => format!("%{:02X}", c as u32),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_plain_proxy_urls() {
        assert_eq!(
            build_proxy_url(ProxyProtocol::Http, "proxy.example.com", 8080),
            "http://proxy.example.com:8080"
        );
        assert_eq!(
            build_proxy_url(ProxyProtocol::Https, "proxy.example.com", 8443),
            "https://proxy.example.com:8443"
        );
        assert_eq!(
            build_proxy_url(ProxyProtocol::Socks5, "127.0.0.1", 1080),
            "socks5://127.0.0.1:1080"
        );
    }

    #[test]
    fn brackets_ipv6_hosts() {
        assert_eq!(
            build_proxy_url(ProxyProtocol::Socks5, "::1", 1080),
            "socks5://[::1]:1080"
        );
    }

    #[test]
    fn embeds_credentials_for_chromium() {
        let url = build_proxy_url(ProxyProtocol::Http, "proxy.example.com", 8080);
        assert_eq!(
            with_credentials(&url, "user", "pa:ss"),
            "http://user:pa%3Ass@proxy.example.com:8080"
        );
    }

    #[test]
    fn parses_credential_free_urls() {
        let target = parse_proxy_url("socks5://proxy.example.com:1080").unwrap();
        assert_eq!(target.protocol, ProxyProtocol::Socks5);
        assert_eq!(target.host, "proxy.example.com");
        assert_eq!(target.port, 1080);
        assert!(target.userinfo.is_none());
    }

    #[test]
    fn parses_ipv6_urls() {
        let target = parse_proxy_url("http://[::1]:8080").unwrap();
        assert_eq!(target.host, "::1");
        assert_eq!(target.port, 8080);
    }

    #[test]
    fn parses_and_retains_userinfo() {
        let target = parse_proxy_url("http://user:secret@proxy.example.com:8080").unwrap();
        assert_eq!(target.host, "proxy.example.com");
        assert_eq!(
            target.userinfo,
            Some(("user".to_string(), "secret".to_string()))
        );
    }

    #[test]
    fn rejects_bad_urls() {
        assert!(parse_proxy_url("no-scheme").is_err());
        assert!(parse_proxy_url("ftp://host:21").is_err());
        assert!(parse_proxy_url("http://host:0").is_err());
        assert!(parse_proxy_url("http://host:notaport").is_err());
        assert!(parse_proxy_url("http://[::1:8080").is_err());
    }

    #[test]
    fn round_trips_built_urls() {
        let url = build_proxy_url(ProxyProtocol::Http, "proxy.example.com", 8080);
        let target = parse_proxy_url(&url).unwrap();
        assert_eq!(target.protocol, ProxyProtocol::Http);
        assert_eq!(target.host, "proxy.example.com");
        assert_eq!(target.port, 8080);
    }
}
