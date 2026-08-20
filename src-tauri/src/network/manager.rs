//! NetworkManager (Stage 8).
//!
//! Owns network *behavior* for Keres: validation, proxy resolution for engine
//! launch, credential handling, probing, and per-profile network state. The
//! persistent configuration itself lives in the profile (one authoritative
//! representation, AGENTS.md §10); this manager never invents a second model.
//!
//! Fail-safe rule (AGENTS.md §51): a profile that requires a proxy can never
//! silently launch direct. Resolution returns an error, and callers refuse to
//! create a runtime.

use std::sync::Arc;
use std::time::Duration;

use crate::errors::KeresError;
use crate::network::credential_store::CredentialStore;
use crate::network::events::{NetworkEvent, NetworkEventBus};
use crate::network::health;
use crate::network::model::{NetworkState, NetworkStatus, NetworkTestResult};
use crate::network::proxy;
use crate::network::state::NetworkStateMap;
use crate::network::validation;
use crate::profile::model::{NetworkMode, ProfileNetwork, ProxyAuth, ProxyProtocol};
use crate::runtime::id;
use crate::runtime::model::{now_millis, Engine};

/// Default probe timeout for user-initiated network tests.
pub const TEST_TIMEOUT: Duration = Duration::from_secs(10);

pub struct NetworkManager {
    credentials: Arc<dyn CredentialStore>,
    states: Arc<NetworkStateMap>,
    events: Arc<NetworkEventBus>,
}

impl NetworkManager {
    pub fn new(credentials: Arc<dyn CredentialStore>, events: Arc<NetworkEventBus>) -> Self {
        Self {
            credentials,
            states: Arc::new(NetworkStateMap::new()),
            events,
        }
    }

    #[cfg(test)]
    pub fn events(&self) -> Arc<NetworkEventBus> {
        Arc::clone(&self.events)
    }

    /// Validates the profile's network configuration.
    pub fn validate(&self, network: &ProfileNetwork) -> Result<(), KeresError> {
        validation::validate_network(network)
    }

    /// Live status for a profile (unknown until a test or launch records one).
    pub fn status(&self, profile_id: &str) -> NetworkStatus {
        self.states.get(profile_id)
    }

    /// Stores proxy credentials under `credential_id` (overwrite) or a fresh
    /// id (when `None`), returning the id to reference from the profile.
    /// The secret never leaves the store.
    pub fn store_credentials(
        &self,
        credential_id: Option<&str>,
        username: &str,
        password: &str,
    ) -> Result<String, KeresError> {
        if username.is_empty() || password.is_empty() {
            return Err(KeresError::network_configuration_invalid(
                "proxy credentials must include a username and password",
            ));
        }
        let id = match credential_id {
            Some(existing) => existing.to_string(),
            None => id::next_credential_id(),
        };
        self.credentials.set(&id, username, password)?;
        Ok(id)
    }

    /// Removes the referenced credential from the store.
    pub fn clear_credentials(&self, credential_id: &str) -> Result<(), KeresError> {
        self.credentials.delete(credential_id)
    }

    /// Resolves a profile's network configuration into a launch-ready proxy
    /// URL for the given engine, or `None` for direct connections.
    ///
    /// Credentials are embedded in the URL only for Chromium
    /// (`--proxy-server=user:pass@host:port`). The Gecko engines bridge
    /// credentialed SOCKS5 through a local credential-free endpoint
    /// (`SocksBridgeMap`), so authenticated SOCKS5 resolves; authenticated
    /// HTTP/HTTPS proxies have no headless Firefox path and are refused with
    /// `NETWORK_PROXY_UNSUPPORTED` — never silently applied without auth.
    pub fn resolve_proxy_url(
        &self,
        network: &ProfileNetwork,
        engine: Engine,
    ) -> Result<Option<String>, KeresError> {
        self.validate(network)?;
        // `mode` is the authority: a direct profile never resolves a proxy,
        // even if a stray `proxy` field is present.
        if network.mode == NetworkMode::Direct {
            return Ok(None);
        }
        match &network.proxy {
            None => Ok(None),
            Some(proxy_config) => {
                let base = proxy::build_proxy_url(
                    proxy_config.protocol,
                    &proxy_config.host,
                    proxy_config.port,
                );
                match &proxy_config.auth {
                    ProxyAuth::None => Ok(Some(base)),
                    ProxyAuth::Credentials { credential_id } => {
                        let (username, password) =
                            self.credentials.get(credential_id)?.ok_or_else(|| {
                                KeresError::network_credential_not_found(credential_id)
                            })?;
                        match engine {
                            Engine::Chromium => {
                                Ok(Some(proxy::with_credentials(&base, &username, &password)))
                            }
                            Engine::Gecko | Engine::Camoufox => match proxy_config.protocol {
                                // SOCKS5 auth is bridged locally (credential-free
                                // listener, RFC 1929 upstream), so the browser
                                // receives a plain URL.
                                ProxyProtocol::Socks5 => {
                                    Ok(Some(proxy::with_credentials(&base, &username, &password)))
                                }
                                // HTTP/HTTPS auth needs Firefox's interactive
                                // dialog; there is no headless path.
                                ProxyProtocol::Http | ProxyProtocol::Https => {
                                    Err(KeresError::network_proxy_unsupported(
                                        engine,
                                        "authenticated HTTP/HTTPS proxies need Firefox's interactive dialog; use an authenticated SOCKS5 proxy instead",
                                    ))
                                }
                            },
                        }
                    }
                }
            }
        }
    }

    /// Runs a user-initiated network test. Probes through the resolved proxy
    /// (or reports an honest "nothing to test" for direct profiles), updates
    /// the profile's state, emits events, and returns a plain-language result.
    pub fn test(
        &self,
        profile_id: &str,
        network: &ProfileNetwork,
        engine: Engine,
    ) -> NetworkTestResult {
        let checked_at_ms = now_millis();
        self.states.begin_test(profile_id);
        self.events.publish(NetworkEvent::TestStarted {
            profile_id: profile_id.to_string(),
        });

        let result = match self.resolve_proxy_url(network, engine) {
            Err(error) => {
                let code = error.code.to_string();
                self.states.record_error(profile_id, &code);
                NetworkTestResult {
                    profile_id: profile_id.to_string(),
                    ok: false,
                    state: NetworkState::Error,
                    latency_ms: 0,
                    checked_at_ms,
                    detail: error.message.clone(),
                    error_code: Some(code),
                }
            }
            Ok(None) => {
                self.states.record_connected(profile_id, "Direct", 0);
                NetworkTestResult {
                    profile_id: profile_id.to_string(),
                    ok: true,
                    state: NetworkState::Connected,
                    latency_ms: 0,
                    checked_at_ms,
                    detail: "The profile uses a direct connection; there is no proxy to test."
                        .to_string(),
                    error_code: None,
                }
            }
            Ok(Some(proxy_url)) => {
                let connection = self.connection_label(network);
                match health::probe(&proxy_url, TEST_TIMEOUT) {
                    Ok(latency) => {
                        self.states
                            .record_connected(profile_id, &connection, latency);
                        NetworkTestResult {
                            profile_id: profile_id.to_string(),
                            ok: true,
                            state: NetworkState::Connected,
                            latency_ms: latency,
                            checked_at_ms,
                            detail: format!(
                                "Connection through the proxy is working ({}).",
                                connection
                            ),
                            error_code: None,
                        }
                    }
                    Err(error) => {
                        let code = error.code.to_string();
                        let state = match error.code {
                            "NETWORK_PROXY_TIMEOUT" => NetworkState::Degraded,
                            _ => NetworkState::Disconnected,
                        };
                        self.states.record_failure(profile_id, &code);
                        NetworkTestResult {
                            profile_id: profile_id.to_string(),
                            ok: false,
                            state,
                            latency_ms: 0,
                            checked_at_ms,
                            detail: error.message.clone(),
                            error_code: Some(code),
                        }
                    }
                }
            }
        };

        self.events.publish(NetworkEvent::TestCompleted {
            profile_id: profile_id.to_string(),
            state: result.state,
            latency_ms: if result.ok {
                Some(result.latency_ms)
            } else {
                None
            },
        });
        self.events.publish(NetworkEvent::StateChanged {
            profile_id: profile_id.to_string(),
            state: result.state,
        });
        result
    }

    /// Records a configured-state event after a profile's network is saved.
    pub fn on_configured(&self, profile_id: &str) {
        self.events.publish(NetworkEvent::Configured {
            profile_id: profile_id.to_string(),
        });
    }

    /// Drops all per-profile network state when a profile is deleted.
    /// (Best-effort credential cleanup is future work: a shared credential may
    /// be referenced by several profiles.)
    pub fn delete_profile(&self, profile_id: &str) {
        self.states.clear(profile_id);
    }

    /// A credential-free, user-presentable connection label for the profile's
    /// proxy, e.g. `SOCKS5 proxy.example.com:1080`.
    fn connection_label(&self, network: &ProfileNetwork) -> String {
        match &network.proxy {
            Some(proxy_config) => {
                let protocol = match proxy_config.protocol {
                    crate::profile::model::ProxyProtocol::Http => "HTTP",
                    crate::profile::model::ProxyProtocol::Https => "HTTPS",
                    crate::profile::model::ProxyProtocol::Socks5 => "SOCKS5",
                };
                format!("{} {}:{}", protocol, proxy_config.host, proxy_config.port)
            }
            None => "Direct".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::credential_store::InMemoryCredentialStore;
    use crate::network::events::NetworkEvent;
    use crate::profile::model::{DnsMode, ProxyConfig, ProxyProtocol};

    fn manager() -> (NetworkManager, Arc<InMemoryCredentialStore>) {
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let manager = NetworkManager::new(
            Arc::clone(&credentials) as Arc<dyn CredentialStore>,
            Arc::new(NetworkEventBus::new()),
        );
        (manager, credentials)
    }

    fn proxy_config(protocol: ProxyProtocol, host: &str, port: u16) -> ProxyConfig {
        ProxyConfig {
            protocol,
            host: host.to_string(),
            port,
            auth: ProxyAuth::None,
        }
    }

    fn network(proxy: Option<ProxyConfig>) -> ProfileNetwork {
        ProfileNetwork {
            mode: match &proxy {
                Some(_) => NetworkMode::Proxy,
                None => NetworkMode::Direct,
            },
            proxy,
            dns_mode: DnsMode::Automatic,
        }
    }

    #[test]
    fn direct_resolves_to_none() {
        let (manager, _store) = manager();
        assert_eq!(
            manager
                .resolve_proxy_url(&network(None), Engine::Chromium)
                .unwrap(),
            None
        );
    }

    #[test]
    fn proxy_resolves_to_plain_url() {
        let (manager, _store) = manager();
        let url = manager
            .resolve_proxy_url(
                &network(Some(proxy_config(
                    ProxyProtocol::Socks5,
                    "proxy.example.com",
                    1080,
                ))),
                Engine::Gecko,
            )
            .unwrap()
            .unwrap();
        assert_eq!(url, "socks5://proxy.example.com:1080");
    }

    #[test]
    fn authenticated_proxy_embeds_credentials_for_chromium() {
        let (manager, store) = manager();
        let id = manager.store_credentials(None, "user", "secret").unwrap();
        let mut config = proxy_config(ProxyProtocol::Http, "proxy.example.com", 8080);
        config.auth = ProxyAuth::Credentials {
            credential_id: id.clone(),
        };
        let url = manager
            .resolve_proxy_url(&network(Some(config)), Engine::Chromium)
            .unwrap()
            .unwrap();
        assert_eq!(url, format!("http://user:secret@proxy.example.com:8080"));
        let _ = store;
    }

    #[test]
    fn authenticated_proxy_is_refused_for_gecko() {
        let (manager, _store) = manager();
        let id = manager.store_credentials(None, "user", "secret").unwrap();
        let mut config = proxy_config(ProxyProtocol::Http, "proxy.example.com", 8080);
        config.auth = ProxyAuth::Credentials { credential_id: id };
        let error = manager
            .resolve_proxy_url(&network(Some(config)), Engine::Gecko)
            .unwrap_err();
        assert_eq!(error.code, "NETWORK_PROXY_UNSUPPORTED");
    }

    #[test]
    fn authenticated_https_proxy_is_refused_for_gecko_engines() {
        let (manager, _store) = manager();
        let id = manager.store_credentials(None, "user", "secret").unwrap();
        let mut config = proxy_config(ProxyProtocol::Https, "proxy.example.com", 443);
        config.auth = ProxyAuth::Credentials { credential_id: id };
        for engine in [Engine::Gecko, Engine::Camoufox] {
            let error = manager
                .resolve_proxy_url(&network(Some(config.clone())), engine)
                .unwrap_err();
            assert_eq!(error.code, "NETWORK_PROXY_UNSUPPORTED");
        }
    }

    #[test]
    fn authenticated_socks5_resolves_for_gecko_engines() {
        let (manager, _store) = manager();
        let id = manager.store_credentials(None, "user", "secret").unwrap();
        let mut config = proxy_config(ProxyProtocol::Socks5, "proxy.example.com", 1080);
        config.auth = ProxyAuth::Credentials { credential_id: id };
        for engine in [Engine::Gecko, Engine::Camoufox] {
            let url = manager
                .resolve_proxy_url(&network(Some(config.clone())), engine)
                .unwrap()
                .unwrap();
            assert_eq!(url, "socks5://user:secret@proxy.example.com:1080");
        }
    }

    #[test]
    fn missing_credential_is_not_found() {
        let (manager, _store) = manager();
        let mut config = proxy_config(ProxyProtocol::Http, "proxy.example.com", 8080);
        config.auth = ProxyAuth::Credentials {
            credential_id: "cred_missing".to_string(),
        };
        let error = manager
            .resolve_proxy_url(&network(Some(config)), Engine::Chromium)
            .unwrap_err();
        assert_eq!(error.code, "NETWORK_CREDENTIAL_NOT_FOUND");
    }

    #[test]
    fn invalid_proxy_config_is_rejected() {
        let (manager, _store) = manager();
        let bad = ProxyConfig {
            protocol: ProxyProtocol::Http,
            host: "http://bad".to_string(),
            port: 8080,
            auth: ProxyAuth::None,
        };
        let error = manager
            .resolve_proxy_url(&network(Some(bad)), Engine::Chromium)
            .unwrap_err();
        assert_eq!(error.code, "NETWORK_CONFIGURATION_INVALID");
    }

    #[test]
    fn test_direct_profile_reports_nothing_to_test() {
        let (manager, _store) = manager();
        let result = manager.test("profile_1", &network(None), Engine::Chromium);
        assert!(result.ok);
        assert_eq!(result.state, NetworkState::Connected);
        assert_eq!(result.error_code, None);
        assert!(result.detail.contains("direct connection"));
    }

    #[test]
    fn test_invalid_profile_reports_error_state() {
        let (manager, _store) = manager();
        let bad = ProfileNetwork {
            mode: NetworkMode::Proxy,
            proxy: None,
            dns_mode: DnsMode::Automatic,
        };
        let result = manager.test("profile_1", &bad, Engine::Chromium);
        assert!(!result.ok);
        assert_eq!(result.state, NetworkState::Error);
        assert_eq!(
            result.error_code.as_deref(),
            Some("NETWORK_CONFIGURATION_INVALID")
        );
    }

    #[test]
    fn test_emits_events_and_updates_status() {
        let (manager, _store) = manager();
        let received = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = std::sync::Arc::clone(&received);
        manager.events().subscribe(Box::new(move |event| {
            captured.lock().unwrap().push(event.clone());
        }));
        manager.test("profile_1", &network(None), Engine::Chromium);
        let events = received.lock().unwrap();
        assert!(events
            .iter()
            .any(|e| matches!(e, NetworkEvent::TestStarted { .. })));
        assert!(events
            .iter()
            .any(|e| matches!(e, NetworkEvent::TestCompleted { .. })));
        assert!(events
            .iter()
            .any(|e| matches!(e, NetworkEvent::StateChanged { .. })));
        drop(events);
        assert_eq!(manager.status("profile_1").state, NetworkState::Connected);
    }

    #[test]
    fn delete_profile_clears_status() {
        let (manager, _store) = manager();
        manager.test("profile_1", &network(None), Engine::Chromium);
        assert_eq!(manager.status("profile_1").state, NetworkState::Connected);
        manager.delete_profile("profile_1");
        assert_eq!(manager.status("profile_1").state, NetworkState::Unknown);
    }
}
