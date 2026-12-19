//! AI provider manager (Stage 19).
//!
//! Owns the adapter registry, credential resolution (OS keyring under
//! `ai::<provider>`), and non-secret connection settings. Adapters never see
//! the keyring; the manager hands each call its resolved
//! [`ProviderConnection`]. Secrets never enter logs, events, execution
//! records, or agent definitions.

use std::collections::HashMap;
use std::sync::Arc;

use crate::agent::model::{ProviderKind, AGENT_SCHEMA_VERSION};
use crate::agent::provider::{
    anthropic::AnthropicAdapter, google::GoogleAdapter, openai_compat::OpenAiCompatAdapter,
    AdapterStatus, ModelInfo, ProviderAdapter, ProviderConnection,
};
use crate::errors::KeresError;
use crate::network::credential_store::CredentialStore;

pub fn credential_id(kind: ProviderKind) -> String {
    format!("ai::{}", kind.as_str())
}

/// Builds the production adapter registry. Every OpenAI-compatible catalog
/// kind gets its own instance carrying its built-in default base URL, so a
/// user pastes only an API key (opencode-style key-only setup). The mock
/// provider is deliberately absent: it is injected by tests only (ADR-019 D2).
pub fn production_adapters() -> HashMap<ProviderKind, Arc<dyn ProviderAdapter>> {
    let mut adapters: HashMap<ProviderKind, Arc<dyn ProviderAdapter>> = HashMap::new();
    for kind in ProviderKind::OPENAI_COMPAT_KINDS {
        adapters.insert(kind, Arc::new(OpenAiCompatAdapter::for_kind(kind)));
    }
    adapters.insert(ProviderKind::Anthropic, Arc::new(AnthropicAdapter::new()));
    adapters.insert(ProviderKind::Google, Arc::new(GoogleAdapter::new()));
    adapters
}

/// Placeholder credential for keyless LOCAL runtimes. It rides the normal
/// keyring plumbing so preflight/rotation stay uniform; endpoints on this
/// machine ignore the bearer value.
const LOCAL_KEY_PLACEHOLDER: &str = "keres-local";

pub struct AiProviderManager {
    adapters: HashMap<ProviderKind, Arc<dyn ProviderAdapter>>,
    credentials: Arc<dyn CredentialStore>,
    store: super::store::AgentStore,
    /// The built-in local-model sidecar (ADR-023). Attached once at startup;
    /// `None` in hermetic tests that never touch keres_local.
    sidecar: std::sync::Mutex<Option<std::sync::Arc<crate::sidecar::SidecarManager>>>,
}

impl AiProviderManager {
    pub fn new(
        adapters: HashMap<ProviderKind, Arc<dyn ProviderAdapter>>,
        credentials: Arc<dyn CredentialStore>,
        store: super::store::AgentStore,
    ) -> Self {
        Self {
            adapters,
            credentials,
            store,
            sidecar: std::sync::Mutex::new(None),
        }
    }

    /// Wires the sidecar handle (production only; ADR-023 D5).
    pub fn attach_sidecar(&self, sidecar: std::sync::Arc<crate::sidecar::SidecarManager>) {
        *self.sidecar.lock().expect("sidecar attach lock") = Some(sidecar);
    }

    fn sidecar_handle(&self) -> Result<std::sync::Arc<crate::sidecar::SidecarManager>, KeresError> {
        self.sidecar
            .lock()
            .expect("sidecar attach lock")
            .clone()
            .ok_or_else(|| {
                KeresError::new(
                    "PROVIDER_UNAVAILABLE",
                    crate::errors::ErrorCategory::Agent,
                    "the built-in AI runtime is not available in this session",
                )
            })
    }

    pub fn adapter(&self, kind: ProviderKind) -> Result<Arc<dyn ProviderAdapter>, KeresError> {
        self.adapters.get(&kind).cloned().ok_or_else(|| {
            KeresError::new(
                "PROVIDER_UNAVAILABLE",
                crate::errors::ErrorCategory::Agent,
                format!("the AI provider {} is not available", kind.display_name()),
            )
        })
    }

    /// Stores (or replaces) an API key. The key is accepted over IPC once and
    /// immediately lands in the keyring; nothing retains it. Local runtimes
    /// accept an empty key (a placeholder is stored — they need no auth).
    pub fn set_credentials(&self, kind: ProviderKind, api_key: &str) -> Result<(), KeresError> {
        if kind == ProviderKind::Mock {
            return Err(KeresError::invalid_argument(
                "the mock provider does not take credentials",
            ));
        }
        let key = api_key.trim();
        let key = if key.is_empty() && kind.is_local() {
            LOCAL_KEY_PLACEHOLDER
        } else {
            key
        };
        if key.is_empty() || key.len() > 4096 {
            return Err(KeresError::invalid_argument(
                "API key must be 1\u{2013}4096 characters",
            ));
        }
        self.credentials.set(&credential_id(kind), "", key)
    }

    pub fn clear_credentials(&self, kind: ProviderKind) -> Result<(), KeresError> {
        self.credentials.delete(&credential_id(kind))
    }

    pub fn has_credentials(&self, kind: ProviderKind) -> bool {
        matches!(self.credentials.get(&credential_id(kind)), Ok(Some(_)))
    }

    fn resolve_connection(&self, kind: ProviderKind) -> Result<ProviderConnection, KeresError> {
        let api_key = match self.credentials.get(&credential_id(kind))? {
            Some((_, password)) => password,
            None => return Err(KeresError::provider_not_configured(kind.display_name())),
        };
        let base_url = self.base_url(kind)?;
        Ok(ProviderConnection { api_key, base_url })
    }

    /// Run-time connection resolution with model context. For the built-in
    /// sidecar this lazily starts (or re-points) llama-server for the bound
    /// model and returns its dynamic loopback endpoint (ADR-023 D4/D5).
    pub fn connection_for_run(
        &self,
        kind: ProviderKind,
        model: &str,
    ) -> Result<ProviderConnection, KeresError> {
        if kind == ProviderKind::Managed {
            return Ok(ProviderConnection {
                api_key: String::new(),
                base_url: None,
            });
        }
        if kind != ProviderKind::KeresLocal {
            return self.resolve_connection(kind);
        }
        let endpoint = self.sidecar_endpoint_for(kind, model)?;
        Ok(ProviderConnection {
            api_key: LOCAL_KEY_PLACEHOLDER.to_string(),
            base_url: Some(endpoint),
        })
    }

    /// Preflight authorization for one provider/model pair: credentials for
    /// every cloud/external runtime; installed artifacts for the built-in
    /// sidecar (a placeholder key alone never counts as ready).
    pub fn ready_for_run(&self, kind: ProviderKind, model: &str) -> Result<(), KeresError> {
        if kind == ProviderKind::Managed {
            return Ok(());
        }
        if kind != ProviderKind::KeresLocal {
            if self.has_credentials(kind) {
                return Ok(());
            }
            return Err(KeresError::provider_not_configured(kind.display_name()));
        }
        let sidecar = self.sidecar_handle()?;
        if sidecar.has_model(model) {
            return Ok(());
        }
        match sidecar.usable_model() {
            Some(_) => Ok(()), // installed fallback exists (logged at start)
            None => Err(KeresError::new(
                "LOCAL_MODEL_NOT_INSTALLED",
                crate::errors::ErrorCategory::Agent,
                "no built-in models are installed yet — download one from the Agents page",
            )),
        }
    }

    fn provider_from_setting(value: &str) -> Option<ProviderKind> {
        ProviderKind::USER_SELECTABLE
            .iter()
            .copied()
            .find(|kind| kind.as_str() == value)
    }

    fn model_for_candidate(
        &self,
        kind: ProviderKind,
        preferred: ProviderKind,
        preferred_model: &str,
    ) -> Option<String> {
        if kind == preferred && !preferred_model.trim().is_empty() {
            return Some(preferred_model.trim().to_string());
        }
        if let Ok(Some(model)) = self.model_for(kind) {
            return Some(model);
        }
        if kind == preferred && !preferred_model.trim().is_empty() {
            return Some(preferred_model.trim().to_string());
        }
        // Native adapters declare concrete catalogs; OpenAI-compatible
        // providers declare only `*` until the user picks a model.
        self.adapter(kind).ok().and_then(|adapter| {
            adapter
                .known_models()
                .into_iter()
                .find(|model| !model.id.is_empty() && model.id != "*")
                .map(|model| model.id)
        })
    }

    /// Resolves the provider actually used for a run. An explicit default is
    /// the user's strongest signal, so it runs first; the agent's bound
    /// provider follows. Then the configured fallback order, then every
    /// remaining configured provider. This is what makes an old Google-bound
    /// runner use the user's working Custom/DeepSeek default instead of
    /// looping on Google rate limits.
    pub fn resolve_for_run(
        &self,
        preferred: ProviderKind,
        preferred_model: &str,
    ) -> Result<(ProviderKind, String), KeresError> {
        if matches!(preferred, ProviderKind::Mock | ProviderKind::Managed) {
            return Ok((preferred, preferred_model.to_string()));
        }
        let settings = self.store.load_provider_settings()?;
        // The cloud runner image has no loopback sidecar/LM Studio/vLLM, so a
        // local provider can never answer there. Skip it rather than failing
        // a run that a configured remote provider could serve.
        let cloud_runner = std::env::var_os("KERES_CLOUD_RUNNER").is_some();
        let default = settings
            .default_provider
            .as_deref()
            .and_then(Self::provider_from_setting);
        let mut candidates: Vec<ProviderKind> = Vec::new();
        let mut push = |kind: ProviderKind| {
            if !candidates.contains(&kind) {
                candidates.push(kind);
            }
        };
        if let Some(default) = default {
            push(default);
        }
        push(preferred);
        for value in &settings.fallback_order {
            if let Some(kind) = Self::provider_from_setting(value) {
                push(kind);
            }
        }
        for kind in ProviderKind::USER_SELECTABLE {
            push(kind);
        }

        let configured: Vec<&str> = candidates
            .iter()
            .filter(|kind| self.has_credentials(**kind))
            .map(|kind| kind.as_str())
            .collect();
        for kind in candidates {
            if kind == ProviderKind::Mock || kind.is_retired() {
                continue;
            }
            if cloud_runner && kind.is_local() {
                continue;
            }
            if !self.has_credentials(kind) {
                continue;
            }
            let Some(model) = self.model_for_candidate(kind, preferred, preferred_model) else {
                continue;
            };
            if kind != preferred {
                log::info!(
                    "provider fallback: {} ({}) is not configured; using {} with model {}",
                    preferred.as_str(),
                    preferred.display_name(),
                    kind.as_str(),
                    model
                );
            }
            return Ok((kind, model));
        }
        Err(KeresError::new(
            "PROVIDER_NOT_CONFIGURED",
            crate::errors::ErrorCategory::Agent,
            if configured.is_empty() {
                "no AI provider is configured — connect one in Agents, then run again".to_string()
            } else {
                format!(
                    "the AI provider {} is not configured and no fallback provider has a selected model (configured: {})",
                    preferred.display_name(),
                    configured.join(", ")
                )
            },
        ))
    }

    pub fn default_provider(&self) -> Result<Option<ProviderKind>, KeresError> {
        let settings = self.store.load_provider_settings()?;
        Ok(settings
            .default_provider
            .as_deref()
            .and_then(Self::provider_from_setting))
    }

    pub fn set_default_provider(&self, kind: Option<ProviderKind>) -> Result<(), KeresError> {
        if kind == Some(ProviderKind::Mock) {
            return Err(KeresError::invalid_argument(
                "the mock provider cannot be the default",
            ));
        }
        let mut settings = self.store.load_provider_settings()?;
        settings.schema_version = AGENT_SCHEMA_VERSION;
        settings.default_provider = kind.map(|kind| kind.as_str().to_string());
        self.store.save_provider_settings(&settings)
    }

    /// Resolves (and lazily starts) the loopback endpoint for the built-in
    /// sidecar. Exact model preferred; any installed model as fallback.
    fn sidecar_endpoint_for(&self, kind: ProviderKind, model: &str) -> Result<String, KeresError> {
        debug_assert_eq!(kind, ProviderKind::KeresLocal);
        let sidecar = self.sidecar_handle()?;
        let target = if !model.is_empty() && sidecar.has_model(model) {
            model.to_string()
        } else {
            sidecar.usable_model().map(str::to_string).ok_or_else(|| {
                KeresError::new(
                    "LOCAL_MODEL_NOT_INSTALLED",
                    crate::errors::ErrorCategory::Agent,
                    "no built-in models are installed yet — download one from the Agents page",
                )
            })?
        };
        sidecar.ensure_started(&target)
    }

    fn base_url(&self, kind: ProviderKind) -> Result<Option<String>, KeresError> {
        let settings = self.store.load_provider_settings()?;
        let url = settings
            .base_urls
            .get(kind.as_str())
            .filter(|url| !url.trim().is_empty())
            .cloned();
        // Older OpenCode BYOK setups used the Zen pay-as-you-go inference
        // path. A Go subscription key is only valid on /zen/go/v1.
        if kind == ProviderKind::OpenAiCompatible {
            if let Some(url) = url.as_deref() {
                if url.contains("opencode.ai/inference/openai") {
                    log::info!(
                        "normalizing legacy OpenCode endpoint to the Go subscription base URL"
                    );
                    return Ok(Some("https://opencode.ai/zen/go/v1".to_string()));
                }
            }
        }
        Ok(url)
    }

    /// Persists a non-secret base URL override (local/self-hosted endpoints).
    pub fn set_base_url(
        &self,
        kind: ProviderKind,
        base_url: Option<String>,
    ) -> Result<(), KeresError> {
        if let Some(url) = &base_url {
            let trimmed = url.trim();
            let looks_http = trimmed.starts_with("http://") || trimmed.starts_with("https://");
            if !looks_http || trimmed.len() > 2048 {
                return Err(KeresError::invalid_argument(
                    "base URL must be an http(s) URL of at most 2048 characters",
                ));
            }
        }
        let mut settings = self.store.load_provider_settings()?;
        settings.schema_version = AGENT_SCHEMA_VERSION;
        match base_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
        {
            Some(url) => {
                settings
                    .base_urls
                    .insert(kind.as_str().to_string(), url.to_string());
            }
            None => {
                settings.base_urls.remove(kind.as_str());
            }
        }
        self.store.save_provider_settings(&settings)
    }

    /// The model the user chose for this provider, if any. Authoritative for
    /// every run: the live catalog is a discovery list, not a preference.
    pub fn model_for(&self, kind: ProviderKind) -> Result<Option<String>, KeresError> {
        let settings = self.store.load_provider_settings()?;
        Ok(settings
            .models
            .get(kind.as_str())
            .map(|model| model.trim())
            .filter(|model| !model.is_empty())
            .map(str::to_string))
    }

    /// Persists the user's model choice for a provider kind.
    pub fn set_model(&self, kind: ProviderKind, model: Option<String>) -> Result<(), KeresError> {
        if let Some(id) = &model {
            let trimmed = id.trim();
            // Model ids are opaque strings (namespaced, colon-suffixed), so
            // only shape is checked: no whitespace, no control characters, and
            // a sane length. A path or shell metacharacter never reaches a URL
            // builder this way, but rejecting it keeps stored settings honest.
            if trimmed.is_empty()
                || trimmed.len() > 256
                || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                return Err(KeresError::invalid_argument(
                    "model must be a single id of at most 256 characters",
                ));
            }
        }
        let mut settings = self.store.load_provider_settings()?;
        settings.schema_version = AGENT_SCHEMA_VERSION;
        match model.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
            Some(id) => {
                settings
                    .models
                    .insert(kind.as_str().to_string(), id.to_string());
            }
            None => {
                settings.models.remove(kind.as_str());
            }
        }
        self.store.save_provider_settings(&settings)
    }

    /// Status for every user-selectable provider (mock excluded): whether a
    /// key exists plus live model discovery where credentials allow it.
    /// Errors are reported per provider instead of failing the whole listing.
    pub fn status(&self) -> Vec<AdapterStatus> {
        let mut statuses = Vec::new();
        let default = self.default_provider().unwrap_or(None);
        for kind in ProviderKind::USER_SELECTABLE {
            let Ok(adapter) = self.adapter(kind) else {
                continue;
            };
            // The built-in sidecar is "configured" when at least one model
            // is actually downloaded — a stored placeholder key alone means
            // nothing until artifacts exist.
            let sidecar_ready = if kind == ProviderKind::KeresLocal {
                self.sidecar
                    .lock()
                    .expect("sidecar attach lock")
                    .as_ref()
                    .map(|sidecar| sidecar.usable_model().is_some())
                    .unwrap_or(false)
            } else {
                false
            };
            let configured = self.has_credentials(kind) || sidecar_ready;
            let (models, error) = if !configured {
                // No key yet: show the declared table so the user can still
                // pick a model while setting up.
                (adapter.known_models(), None)
            } else if kind == ProviderKind::KeresLocal {
                // Installed models only — the honest dropdown content. Live
                // listing would require starting the server; declared facts
                // are sufficient and free (§27).
                match self.sidecar.lock().expect("sidecar attach lock").as_ref() {
                    Some(sidecar) => (
                        adapter
                            .known_models()
                            .into_iter()
                            .filter(|model| sidecar.has_model(&model.id))
                            .collect(),
                        None,
                    ),
                    None => (adapter.known_models(), None),
                }
            } else {
                match self
                    .resolve_connection(kind)
                    .and_then(|connection| adapter.list_models(&connection))
                {
                    Ok(models) => (models, None),
                    Err(error) => (Vec::new(), Some(error.message)),
                }
            };
            statuses.push(AdapterStatus {
                provider_id: adapter.kind(),
                display_name: kind.display_name(),
                streaming: false,
                configured,
                models,
                selected_model: self.model_for(kind).unwrap_or(None),
                is_default: default == Some(kind),
                error,
            });
        }
        statuses
    }

    /// Lists models for one configured provider.
    pub fn list_models(&self, kind: ProviderKind) -> Result<Vec<ModelInfo>, KeresError> {
        let connection = match kind {
            ProviderKind::KeresLocal => self.connection_for_run(kind, "")?,
            _ => self.resolve_connection(kind)?,
        };
        let adapter = self.adapter(kind)?;
        adapter.list_models(&connection)
    }

    /// Lightweight connectivity + authentication check (§27: no tokens spent).
    pub fn test(&self, kind: ProviderKind) -> Result<Vec<String>, KeresError> {
        let models = self.list_models(kind)?;
        Ok(models.into_iter().map(|model| model.id).collect())
    }

    /// Resolved model capability declaration for preflight checks.
    pub fn capabilities_for(
        &self,
        kind: ProviderKind,
        model: &str,
    ) -> Result<ModelInfo, KeresError> {
        let adapter = self.adapter(kind)?;
        let known = adapter.known_models();
        let wildcard = known.iter().find(|entry| entry.id == "*").cloned();
        let exact = known.iter().find(|entry| entry.id == model).cloned();
        // Exact declarations win; otherwise the conservative fallback row.
        Ok(exact.or(wildcard).unwrap_or(ModelInfo {
            id: model.to_string(),
            supports_tools: true,
            context_window: None,
            vision: false,
        }))
    }

    #[cfg(test)]
    pub fn with_mock(
        adapters: HashMap<ProviderKind, Arc<dyn ProviderAdapter>>,
        credentials: Arc<dyn CredentialStore>,
        store: super::store::AgentStore,
    ) -> Self {
        Self {
            adapters,
            credentials,
            store,
            sidecar: std::sync::Mutex::new(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::model::ProviderSettingsDocument;
    use crate::network::credential_store::CredentialStore;
    use std::sync::Mutex;

    struct InMemoryCredentials(Mutex<HashMap<String, (String, String)>>);

    impl CredentialStore for InMemoryCredentials {
        fn set(&self, id: &str, username: &str, password: &str) -> Result<(), KeresError> {
            self.0
                .lock()
                .unwrap()
                .insert(id.to_string(), (username.to_string(), password.to_string()));
            Ok(())
        }
        fn get(&self, id: &str) -> Result<Option<(String, String)>, KeresError> {
            Ok(self.0.lock().unwrap().get(id).cloned())
        }
        fn delete(&self, id: &str) -> Result<(), KeresError> {
            self.0.lock().unwrap().remove(id);
            Ok(())
        }
    }

    fn manager_with_mock() -> (tempfile::TempDir, AiProviderManager) {
        let dir = tempfile::tempdir().unwrap();
        let store = super::super::store::AgentStore::new(dir.path().join("agents"));
        let mut adapters = production_adapters();
        adapters.insert(
            ProviderKind::Mock,
            Arc::new(crate::agent::provider::mock::MockAdapter::scripted(
                Vec::new(),
            )),
        );
        let manager = AiProviderManager::with_mock(
            adapters,
            Arc::new(InMemoryCredentials(Mutex::new(HashMap::new()))),
            store,
        );
        (dir, manager)
    }

    #[test]
    fn credentials_round_trip_through_keyring_ids() {
        let (_dir, manager) = manager_with_mock();
        assert!(!manager.has_credentials(ProviderKind::OpenAiCompatible));
        assert!(manager
            .set_credentials(ProviderKind::OpenAiCompatible, " sk-test-123 ")
            .is_ok());
        assert!(manager.has_credentials(ProviderKind::OpenAiCompatible));
        assert!(!manager.has_credentials(ProviderKind::Anthropic));
        assert_eq!(
            manager
                .resolve_connection(ProviderKind::OpenAiCompatible)
                .unwrap()
                .api_key,
            "sk-test-123"
        );
        manager
            .clear_credentials(ProviderKind::OpenAiCompatible)
            .unwrap();
        assert!(!manager.has_credentials(ProviderKind::OpenAiCompatible));
    }

    #[test]
    fn unconfigured_provider_is_reported_not_panicked() {
        let (_dir, manager) = manager_with_mock();
        let error = manager
            .resolve_connection(ProviderKind::Anthropic)
            .unwrap_err();
        assert_eq!(error.code, "PROVIDER_NOT_CONFIGURED");
    }

    #[test]
    fn mock_takes_no_credentials_in_production_paths() {
        let (_dir, manager) = manager_with_mock();
        assert!(manager.set_credentials(ProviderKind::Mock, "x").is_err());
    }

    #[test]
    fn base_urls_persist_and_validate() {
        let (_dir, manager) = manager_with_mock();
        assert!(manager
            .base_url(ProviderKind::OpenAiCompatible)
            .unwrap()
            .is_none());
        manager
            .set_base_url(
                ProviderKind::OpenAiCompatible,
                Some("http://127.0.0.1:11434/v1".into()),
            )
            .unwrap();
        assert_eq!(
            manager
                .base_url(ProviderKind::OpenAiCompatible)
                .unwrap()
                .as_deref(),
            Some("http://127.0.0.1:11434/v1")
        );
        assert!(manager
            .set_base_url(ProviderKind::OpenAiCompatible, Some("ftp://bad".into()))
            .is_err());
        manager
            .set_base_url(ProviderKind::OpenAiCompatible, None)
            .unwrap();
        assert!(manager
            .base_url(ProviderKind::OpenAiCompatible)
            .unwrap()
            .is_none());
    }

    #[test]
    fn capability_lookup_prefers_exact_then_wildcard() {
        let (_dir, manager) = manager_with_mock();
        let exact = manager
            .capabilities_for(ProviderKind::Anthropic, "claude-sonnet-4-5")
            .unwrap();
        assert!(exact.supports_tools && exact.vision);
        let unknown = manager
            .capabilities_for(ProviderKind::Google, "totally-custom-model")
            .unwrap();
        // Unknown Gemini models keep tools declared but vision off.
        assert!(unknown.supports_tools && !unknown.vision);
    }

    #[test]
    fn provider_settings_survive_manager_restart() {
        let dir = tempfile::tempdir().unwrap();
        let agents_dir = dir.path().join("agents");
        let make_store = || super::super::store::AgentStore::new(agents_dir.clone());
        {
            let store = make_store();
            let mut settings = ProviderSettingsDocument::default();
            settings
                .base_urls
                .insert("google".to_string(), "http://127.0.0.1:9/v1".to_string());
            store.save_provider_settings(&settings).unwrap();
        }
        let reloaded = make_store().load_provider_settings().unwrap();
        assert_eq!(reloaded.base_urls["google"], "http://127.0.0.1:9/v1");
    }

    /// The chosen model round-trips through settings and is reported back by
    /// `status`, so every run uses it instead of the catalog's first entry.
    #[test]
    fn chosen_model_persists_and_surfaces_in_status() {
        let dir = tempfile::tempdir().unwrap();
        let store = super::super::store::AgentStore::new(dir.path().join("agents"));
        let mut adapters = production_adapters();
        adapters.insert(
            ProviderKind::Mock,
            std::sync::Arc::new(crate::agent::provider::mock::MockAdapter::scripted(
                Vec::new(),
            )),
        );
        let manager = AiProviderManager::new(
            adapters,
            std::sync::Arc::new(InMemoryCredentials(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            ))),
            store,
        );

        manager
            .set_model(
                ProviderKind::Openrouter,
                Some("openai/gpt-4o-mini".to_string()),
            )
            .unwrap();
        assert_eq!(
            manager
                .model_for(ProviderKind::Openrouter)
                .unwrap()
                .as_deref(),
            Some("openai/gpt-4o-mini")
        );
        let openrouter = manager
            .status()
            .into_iter()
            .find(|status| status.provider_id == ProviderKind::Openrouter)
            .expect("status lists every selectable provider");
        assert_eq!(
            openrouter.selected_model.as_deref(),
            Some("openai/gpt-4o-mini")
        );

        // Clearing the choice returns to catalog-driven selection.
        manager.set_model(ProviderKind::Openrouter, None).unwrap();
        assert_eq!(manager.model_for(ProviderKind::Openrouter).unwrap(), None);
    }

    /// Model ids are opaque, but a stored choice must never be able to smuggle
    /// whitespace/control characters (they end up in URLs and log lines).
    #[test]
    fn blank_or_whitespace_model_choices_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = super::super::store::AgentStore::new(dir.path().join("agents"));
        let manager = AiProviderManager::new(
            production_adapters(),
            std::sync::Arc::new(InMemoryCredentials(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            ))),
            store,
        );
        for bad in ["", "   ", "a b", "line\nbreak", "tab\there"] {
            assert!(
                manager
                    .set_model(ProviderKind::Openai, Some(bad.to_string()))
                    .is_err(),
                "{bad:?} must not be storable as a model choice"
            );
        }
        // Namespaced and colon-suffixed ids are the norm, not an attack.
        manager
            .set_model(
                ProviderKind::OllamaCloud,
                Some("nemotron-3-nano:30b".to_string()),
            )
            .unwrap();
    }

    // --- Stage 22 UX round: opencode-style provider catalog -----------------

    #[test]
    fn every_selectable_kind_has_a_production_adapter() {
        let adapters = production_adapters();
        for kind in ProviderKind::USER_SELECTABLE {
            assert!(
                adapters.contains_key(&kind),
                "{} selectable but has no adapter",
                kind.as_str()
            );
            assert_eq!(
                adapters[&kind].kind(),
                kind,
                "adapter instance must report its own kind"
            );
        }
        assert!(!adapters.contains_key(&ProviderKind::Mock));
    }

    #[test]
    fn openai_compat_kinds_carry_builtin_default_endpoints() {
        for kind in ProviderKind::OPENAI_COMPAT_KINDS {
            // The built-in sidecar binds a dynamic loopback port: its
            // endpoint comes from SidecarManager at run time, never a static
            // default (ADR-023 D5).
            if kind == ProviderKind::KeresLocal {
                assert_eq!(kind.default_base_url(), None);
                continue;
            }
            let url = kind
                .default_base_url()
                .unwrap_or_else(|| panic!("{} needs a default base URL", kind.as_str()));
            assert!(url.starts_with("https://") || url.starts_with("http://localhost"));
        }
        // Custom keeps the legacy OpenAI default so old agents keep running.
        assert_eq!(
            ProviderKind::OpenAiCompatible.default_base_url(),
            Some("https://api.openai.com/v1")
        );
    }

    #[test]
    fn adapter_instances_use_their_own_default_base_url() {
        let adapter = OpenAiCompatAdapter::for_kind(ProviderKind::Groq);
        let connection = ProviderConnection {
            api_key: "k".into(),
            base_url: None,
        };
        assert_eq!(
            adapter.endpoint(&connection, "/chat/completions"),
            "https://api.groq.com/openai/v1/chat/completions"
        );
        // A per-kind override still wins over the built-in default.
        let overridden = ProviderConnection {
            api_key: "k".into(),
            base_url: Some("http://127.0.0.1:9/v1".into()),
        };
        assert_eq!(
            adapter.endpoint(&overridden, "/models"),
            "http://127.0.0.1:9/v1/models"
        );
    }

    #[test]
    fn local_runtimes_accept_an_empty_key_via_placeholder() {
        let (_dir, manager) = manager_with_mock();
        manager
            .set_credentials(ProviderKind::OllamaLocal, "")
            .expect("local runtimes need no key");
        assert!(manager.has_credentials(ProviderKind::OllamaLocal));
        // Cloud providers still refuse blank keys.
        assert!(manager
            .set_credentials(ProviderKind::Openai, "   ")
            .is_err());
    }

    #[test]
    fn wire_ids_are_stable_for_the_whole_catalog() {
        let expected: &[(&str, &str)] = &[
            ("openai", "OpenAI"),
            ("openrouter", "OpenRouter"),
            ("xai", "xAI Grok"),
            ("groq", "Groq"),
            ("deepseek", "DeepSeek"),
            ("mistral", "Mistral AI"),
            ("together", "Together AI"),
            ("fireworks", "Fireworks AI"),
            ("ollama_cloud", "Ollama Cloud"),
            ("ollama_local", "Ollama (this machine)"),
            ("lm_studio", "LM Studio (this machine)"),
            ("vllm", "vLLM (this machine)"),
        ];
        for (id, label) in expected {
            let parsed: ProviderKind = serde_json::from_value(serde_json::json!(id)).unwrap();
            assert_eq!(parsed.as_str(), *id);
            assert_eq!(parsed.display_name(), *label);
            // Round-trip through serde (snake_case names).
            let back = serde_json::to_value(parsed).unwrap();
            assert_eq!(back.as_str(), Some(*id));
        }
    }
}
