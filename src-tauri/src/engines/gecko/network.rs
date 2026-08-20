//! Gecko network translation (Stage 8).
//!
//! Stock Gecko has no launch-time proxy flag: proxy configuration is pref
//! driven via `network.proxy.*` in `user.js`. This adapter parses the
//! credential-free proxy URL that the network layer produced and emits the
//! matching prefs.
//!
//! Gecko has **no reliable pref-based credential path** (HTTP proxy auth needs
//! an interactive dialog; `socks_username`/`socks_password` are undocumented
//! and unstable). Credentialed SOCKS5 is handled before prefs are written by
//! the provider's `SocksBridgeMap` (the browser only ever sees the credential-
//! free local endpoint), so this adapter is defense-in-depth: any proxy URL
//! that still carries credentials is rejected with `NETWORK_PROXY_UNSUPPORTED`
//! — never silently dropped, and never passed to Firefox in a way that would
//! make it behave differently than requested.

use crate::errors::KeresError;
use crate::network::model::ProxyTarget;
use crate::network::proxy;
use crate::profile::model::ProxyProtocol;

/// (pref name, raw JavaScript literal value), matching the `user.js` format.
pub type GeckoPref = (&'static str, String);

/// Translates a credential-free proxy URL into Gecko `network.proxy.*` prefs.
pub fn network_prefs(proxy_url: &str) -> Result<Vec<GeckoPref>, KeresError> {
    let target = proxy::parse_proxy_url(proxy_url)?;
    if target.userinfo.is_some() {
        return Err(KeresError::network_proxy_unsupported(
            "gecko",
            "credentialed proxy URLs cannot be written as prefs; SOCKS5 auth must go through the local bridge",
        ));
    }
    Ok(target_to_prefs(&target))
}

/// Prefs for a parsed, credential-free proxy target.
pub fn target_to_prefs(target: &ProxyTarget) -> Vec<GeckoPref> {
    let mut prefs: Vec<GeckoPref> = Vec::new();
    prefs.push(("network.proxy.type", "1".to_string()));
    // Local bypass is disabled explicitly so every connection uses the proxy:
    // a stray no_proxies_on default could silently leak traffic.
    prefs.push(("network.proxy.no_proxies_on", "\"\"".to_string()));
    match target.protocol {
        ProxyProtocol::Http => {
            prefs.push(("network.proxy.http", format!("\"{}\"", target.host)));
            prefs.push(("network.proxy.http_port", target.port.to_string()));
            prefs.push(("network.proxy.ssl", format!("\"{}\"", target.host)));
            prefs.push(("network.proxy.ssl_port", target.port.to_string()));
        }
        ProxyProtocol::Https => {
            // An HTTPS proxy is still a CONNECT-style proxy for Gecko; route
            // both HTTP and HTTPS traffic through it.
            prefs.push(("network.proxy.http", format!("\"{}\"", target.host)));
            prefs.push(("network.proxy.http_port", target.port.to_string()));
            prefs.push(("network.proxy.ssl", format!("\"{}\"", target.host)));
            prefs.push(("network.proxy.ssl_port", target.port.to_string()));
        }
        ProxyProtocol::Socks5 => {
            prefs.push(("network.proxy.socks", format!("\"{}\"", target.host)));
            prefs.push(("network.proxy.socks_port", target.port.to_string()));
            prefs.push(("network.proxy.socks_version", "5".to_string()));
            prefs.push(("network.proxy.socks_remote_dns", "true".to_string()));
        }
    }
    prefs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_proxy_maps_to_http_and_ssl_prefs() {
        let prefs = network_prefs("http://proxy.example.com:8080").unwrap();
        let map: std::collections::HashMap<&str, &str> = prefs
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        assert_eq!(map["network.proxy.type"], "1");
        assert_eq!(map["network.proxy.http"], "\"proxy.example.com\"");
        assert_eq!(map["network.proxy.http_port"], "8080");
        assert_eq!(map["network.proxy.ssl"], "\"proxy.example.com\"");
        assert_eq!(map["network.proxy.ssl_port"], "8080");
        assert_eq!(map["network.proxy.no_proxies_on"], "\"\"");
    }

    #[test]
    fn socks5_proxy_maps_to_socks_prefs() {
        let prefs = network_prefs("socks5://127.0.0.1:1080").unwrap();
        let map: std::collections::HashMap<&str, &str> = prefs
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
            .collect();
        assert_eq!(map["network.proxy.socks"], "\"127.0.0.1\"");
        assert_eq!(map["network.proxy.socks_port"], "1080");
        assert_eq!(map["network.proxy.socks_version"], "5");
        assert_eq!(map["network.proxy.socks_remote_dns"], "true");
        assert!(!map.contains_key("network.proxy.http"));
    }

    #[test]
    fn userinfo_in_proxy_url_is_rejected() {
        let error = network_prefs("http://user:secret@proxy.example.com:8080").unwrap_err();
        assert_eq!(error.code, "NETWORK_PROXY_UNSUPPORTED");
    }

    #[test]
    fn malformed_proxy_url_is_rejected() {
        let error = network_prefs("not-a-url").unwrap_err();
        assert_eq!(error.code, "NETWORK_CONFIGURATION_INVALID");
    }
}
