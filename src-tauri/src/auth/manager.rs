//! Auth manager (Stage 26).
//!
//! ```text
//! UI / IPC
//!     ↓
//! AuthManager ──→ AuthProvider trait (mock now, Supabase in Stage 27)
//!     ├── AuthStore (account.json / devices.json / entitlement_cache.json)
//!     ├── OS keyring (refresh token + seal key — never on disk)
//!     └── enterprise audit (IDs only, never tokens/labels beyond display)
//! ```
//!
//! Local-first: every read path works with no account and no network. The
//! manager never phones home on its own — revalidation happens on explicit
//! user action (`refresh_entitlements`) or sign-in.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::entitlements::{self, REFRESH_TOKEN_CREDENTIAL_ID};
use super::model::{
    AuthSession, AuthStatusDto, Device, DeviceDto, Entitlement, Feature, Plan, SignInLink,
    FREE_PROFILE_CAP, GRACE_PERIOD_MS, MAX_DEVICES,
};
use super::provider::{
    AuthProvider, BackendMode, MockAuthProvider, PendingLink, SupabaseAuthProvider,
    SwitchableAuthProvider, BACKEND_URL_ENV, DEFAULT_BACKEND_URL,
};
use super::store::AuthStore;
use crate::errors::KeresError;
use crate::network::credential_store::CredentialStore;

const ACCESS_TTL_MS: u64 = 60 * 60 * 1000;
const REFRESH_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const LINK_TTL_MS: u64 = 10 * 60 * 1000;

fn now_system_ms() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct AuthManager {
    store: AuthStore,
    credentials: Arc<dyn CredentialStore>,
    provider: Arc<SwitchableAuthProvider>,
    /// Effective `KERES_BACKEND_URL` when the environment overrides Settings.
    /// While set, runtime URL changes are stored but not applied.
    env_override: Option<String>,
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    pending: Mutex<std::collections::HashMap<String, PendingLink>>,
    id_counter: std::sync::atomic::AtomicU64,
}

/// Account-server info for Settings (serializes camelCase, no secrets).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendInfo {
    pub mode: String,
    pub url: Option<String>,
    pub default_url: String,
    pub env_override: bool,
}

impl AuthManager {
    pub fn with_clock(
        data_dir: PathBuf,
        credentials: Arc<dyn CredentialStore>,
        provider: Arc<dyn AuthProvider>,
        clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    ) -> Self {
        Self {
            store: AuthStore::new(data_dir.join("auth")),
            credentials,
            provider: Arc::new(SwitchableAuthProvider::new(provider, BackendMode::Local)),
            env_override: None,
            clock,
            pending: Mutex::new(std::collections::HashMap::new()),
            id_counter: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Production wiring (Stage 27 — ADR-032/033): the account server comes
    /// from Settings (`backend_url`, defaulting to production), unless a
    /// valid `KERES_BACKEND_URL` overrides it. Local-first is preserved:
    /// nothing phones home until the user signs in.
    pub fn production(
        data_dir: PathBuf,
        credentials: Arc<dyn CredentialStore>,
        backend_url: &str,
    ) -> Self {
        let env_url = std::env::var(BACKEND_URL_ENV).ok();
        let env_valid = env_url
            .as_deref()
            .map(super::provider::validate_backend_url)
            .and_then(|result| result.ok())
            .flatten();
        if env_valid.is_none() && env_url.as_deref().is_some_and(|v| !v.trim().is_empty()) {
            log::info!("ignoring invalid KERES_BACKEND_URL; using the Settings account server");
        }
        let mode = super::provider::resolve_backend(env_url, backend_url);
        let env_override = match &mode {
            BackendMode::Remote { url, via_env: true } => Some(url.clone()),
            _ => None,
        };
        let switchable = SwitchableAuthProvider::new(
            match &mode {
                BackendMode::Local => Arc::new(MockAuthProvider::new()) as Arc<dyn AuthProvider>,
                BackendMode::Remote { url, .. } => {
                    Arc::new(SupabaseAuthProvider::new(url.clone())) as Arc<dyn AuthProvider>
                }
            },
            mode,
        );
        let mut manager = Self::with_clock(
            data_dir,
            credentials,
            Arc::new(MockAuthProvider::new()),
            Arc::new(now_system_ms),
        );
        manager.provider = Arc::new(switchable);
        manager.env_override = env_override;
        manager
    }

    /// Current account-server state for Settings. Never contains key material.
    pub fn backend_info(&self) -> BackendInfo {
        match self.provider.mode() {
            BackendMode::Local => BackendInfo {
                mode: "local".to_string(),
                url: None,
                default_url: DEFAULT_BACKEND_URL.to_string(),
                env_override: self.env_override.is_some(),
            },
            BackendMode::Remote { url, .. } => BackendInfo {
                mode: "connected".to_string(),
                url: Some(url),
                default_url: DEFAULT_BACKEND_URL.to_string(),
                env_override: self.env_override.is_some(),
            },
        }
    }

    /// Switches the account server at runtime (Settings). `None`/blank means
    /// local-only; anything else must be an https URL (validated here, so
    /// every caller shares one seam). Pending sign-in links are dropped —
    /// they belong to the previous server and would only produce confusing
    /// errors. While an environment override is active the call is accepted
    /// but not applied (reported via `backend_info`); the stored setting
    /// still takes effect once the override is gone.
    pub fn set_backend_url(&self, url: Option<String>) -> Result<BackendInfo, KeresError> {
        let normalized = match url {
            None => None,
            Some(raw) => super::provider::validate_backend_url(&raw)?,
        };
        if self.env_override.is_some() {
            return Ok(self.backend_info());
        }
        self.provider.set_backend(normalized);
        self.pending
            .lock()
            .expect("auth pending lock poisoned")
            .clear();
        log::info!("account server changed");
        Ok(self.backend_info())
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }

    fn next_id(&self, prefix: &str) -> String {
        let n = self
            .id_counter
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("{prefix}_{n}_{}", crate::mcp::auth::generate_token())
    }

    // --- identity -----------------------------------------------------------

    fn local_device_id(&self) -> Result<String, KeresError> {
        if let Some((local, _)) = self.store.load_devices()? {
            if !local.trim().is_empty() {
                return Ok(local);
            }
        }
        let id = format!("dev_{}", crate::mcp::auth::generate_token());
        self.store.save_devices(&id, &[])?;
        Ok(id)
    }

    fn this_device_name() -> String {
        format!("{} ({})", crate::platform::os(), crate::platform::arch())
    }

    // --- sign-in ------------------------------------------------------------

    /// Starts sign-in: emails a magic link and returns the portal URL. The
    /// UI opens it and polls `poll_sign_in`. No account state changes until
    /// the poll completes.
    pub fn begin_sign_in(&self, email: Option<String>) -> Result<SignInLink, KeresError> {
        let now = self.now();
        let device_id = self.local_device_id()?;
        let email = email.map(|e| e.trim().to_string()).filter(|e| !e.is_empty());
        let link = self.provider.begin_sign_in(&device_id, email.as_deref(), now)?;
        let dto = SignInLink {
            link_id: link.link_id.clone(),
            url: link.url.clone(),
            expires_at_ms: link.expires_at_ms.min(now.saturating_add(LINK_TTL_MS)),
        };
        self.pending
            .lock()
            .expect("auth pending lock poisoned")
            .insert(link.link_id.clone(), link);
        Ok(dto)
    }

    /// Polls a pending sign-in. `Ok(None)`-shaped outcome is expressed as
    /// `Ok(false)` + unchanged status (still waiting); completion persists
    /// the account, session, device, and sealed entitlement.
    pub fn poll_sign_in(&self, link_id: &str) -> Result<bool, KeresError> {
        let now = self.now();
        let link = self
            .pending
            .lock()
            .expect("auth pending lock poisoned")
            .get(link_id)
            .cloned()
            .ok_or_else(|| KeresError::invalid_argument("unknown or expired sign-in request"))?;
        if now > link.expires_at_ms {
            self.pending
                .lock()
                .expect("auth pending lock poisoned")
                .remove(link_id);
            return Err(KeresError::auth_session_invalid());
        }
        let Some(mut complete) = self.provider.poll_link(link_id, now)? else {
            return Ok(false);
        };
        let device_id = self.local_device_id()?;
        complete.device_id = device_id.clone();
        self.credentials.set(
            REFRESH_TOKEN_CREDENTIAL_ID,
            &complete.account.id,
            &complete.refresh_token,
        )?;
        // Session-scoped token cache for backend calls (mock: no-op).
        self.provider.note_sign_in(
            complete.access_token.as_deref(),
            &complete.refresh_token,
            complete.access_expires_at_ms,
        );
        let session = AuthSession {
            session_id: self.next_id("sess"),
            account_id: complete.account.id.clone(),
            device_id: device_id.clone(),
            created_at_ms: now,
            access_expires_at_ms: now.saturating_add(ACCESS_TTL_MS),
            refresh_expires_at_ms: now.saturating_add(REFRESH_TTL_MS),
            last_activity_ms: now,
            revoked: false,
        };
        self.store.save_account(&complete.account, &session)?;
        self.upsert_device(&device_id, now)?;
        let mut entitlement = complete.entitlement;
        entitlement.cached_at_ms = now;
        if entitlement.valid_until_ms < now.saturating_add(GRACE_PERIOD_MS) {
            entitlement.valid_until_ms = now.saturating_add(GRACE_PERIOD_MS);
        }
        entitlement.stale = false;
        let sealed = entitlements::seal(&entitlement, self.credentials.as_ref())?;
        self.store.save_sealed_entitlement(&sealed)?;
        self.pending
            .lock()
            .expect("auth pending lock poisoned")
            .remove(link_id);
        log::info!("auth sign-in completed for account {}", complete.account.id);
        Ok(true)
    }

    fn upsert_device(&self, device_id: &str, now: u64) -> Result<(), KeresError> {
        let (local, mut devices) = self
            .store
            .load_devices()?
            .unwrap_or_else(|| (device_id.to_string(), Vec::new()));
        let local = if local.trim().is_empty() {
            device_id.to_string()
        } else {
            local
        };
        // Device-limit enforcement counts active (non-revoked) devices.
        let active_others = devices
            .iter()
            .filter(|d| !d.revoked && d.device_id != device_id)
            .count();
        if !devices.iter().any(|d| d.device_id == device_id) && active_others >= MAX_DEVICES {
            return Err(KeresError::auth_device_issue(format!(
                "this account already has {MAX_DEVICES} registered devices; revoke one to add this device"
            )));
        }
        match devices.iter_mut().find(|d| d.device_id == device_id) {
            Some(device) => {
                device.last_seen_ms = now;
                device.revoked = false;
            }
            None => devices.push(Device {
                device_id: device_id.to_string(),
                name: Self::this_device_name(),
                platform: format!("{}/{}", crate::platform::os(), crate::platform::arch()),
                registered_at_ms: now,
                last_seen_ms: now,
                revoked: false,
            }),
        }
        self.store.save_devices(&local, &devices)
    }

    // --- sign-out -----------------------------------------------------------

    /// Signs out: revokes server-side (best-effort), clears the keyring
    /// refresh token, drops the account/session. Profile website sessions
    /// are never touched (ADR-031 D3). Device registry entry stays (marked
    /// by session absence) so the limit still applies until revoked.
    pub fn sign_out(&self) -> Result<(), KeresError> {
        let now = self.now();
        let stored = self.store.load_account()?;
        let device_id = self
            .local_device_id()
            .unwrap_or_else(|_| "unknown".to_string());
        if let Some((account, _)) = &stored {
            // Best-effort: local cleanup happens regardless.
            if let Err(error) = self.provider.revoke(&account.id, &device_id) {
                log::info!("auth server revoke best-effort failed: {error}");
            }
        }
        let _ = self.credentials.delete(REFRESH_TOKEN_CREDENTIAL_ID);
        self.store.clear_account()?;
        // Drop the cached Pro snapshot too — a signed-out machine is Free.
        // Seal-key stays (it is per-install, not per-account).
        let entitlement = Entitlement::free(now);
        let sealed = entitlements::seal(&entitlement, self.credentials.as_ref())?;
        self.store.save_sealed_entitlement(&sealed)?;
        log::info!("auth sign-out completed");
        Ok(())
    }

    // --- status / devices / entitlements ------------------------------------

    /// Cheap signed-in check for future gates (Stage 28 CLI). The status
    /// command carries the full picture; this stays for call-site reuse.
    #[allow(dead_code)]
    pub fn is_signed_in(&self) -> bool {
        self.store
            .load_account()
            .map(|stored| stored.is_some_and(|(_, session)| session.is_refresh_valid(self.now())))
            .unwrap_or(false)
    }

    fn current_entitlement(&self) -> Entitlement {
        let now = self.now();
        let cached = self
            .store
            .load_sealed_entitlement()
            .ok()
            .flatten()
            .and_then(|sealed| entitlements::verify(&sealed, self.credentials.as_ref()).ok())
            .flatten();
        match cached {
            Some(entitlement) => entitlements::apply_offline_policy(entitlement, now)
                .unwrap_or_else(|_| Entitlement::free(now)),
            None => Entitlement::free(now),
        }
    }

    pub fn status(&self) -> AuthStatusDto {
        let now = self.now();
        let stored = self.store.load_account().ok().flatten();
        let signed_in = stored
            .as_ref()
            .is_some_and(|(_, session)| session.is_refresh_valid(now));
        let entitlement = if signed_in {
            self.current_entitlement()
        } else {
            Entitlement::free(now)
        };
        let device_count = self
            .store
            .load_devices()
            .ok()
            .flatten()
            .map(|(_, devices)| devices.iter().filter(|d| !d.revoked).count())
            .unwrap_or(0);
        AuthStatusDto {
            signed_in,
            display_label: stored.map(|(account, _)| account.display_label),
            plan: if signed_in {
                entitlement.plan.as_str().to_string()
            } else {
                Plan::Free.as_str().to_string()
            },
            stale: signed_in && entitlement.stale,
            device_count,
            profile_cap: if signed_in {
                entitlement.profile_cap
            } else {
                Some(FREE_PROFILE_CAP)
            },
            sync_available: signed_in && entitlement.sync_enabled,
            cli_available: signed_in && entitlement.cli_enabled,
        }
    }

    pub fn devices(&self) -> Result<Vec<DeviceDto>, KeresError> {
        let (local, devices) = self
            .store
            .load_devices()?
            .unwrap_or_else(|| (String::new(), Vec::new()));
        Ok(devices
            .into_iter()
            .map(|device| {
                let is_this = !local.is_empty() && device.device_id == local;
                let mut dto = DeviceDto::from(device);
                dto.is_this_device = is_this;
                dto
            })
            .collect())
    }

    pub fn revoke_device(&self, device_id: &str) -> Result<(), KeresError> {
        let device_id = device_id.trim();
        if device_id.is_empty() {
            return Err(KeresError::invalid_argument("device id must not be empty"));
        }
        let (local, mut devices) = self
            .store
            .load_devices()?
            .ok_or_else(KeresError::auth_required)?;
        let Some(device) = devices.iter_mut().find(|d| d.device_id == device_id) else {
            return Err(KeresError::invalid_argument("unknown device"));
        };
        device.revoked = true;
        self.store.save_devices(&local, &devices)?;
        // Revoking THIS device signs out locally too.
        if device_id == local {
            let _ = self.credentials.delete(REFRESH_TOKEN_CREDENTIAL_ID);
            self.store.clear_account()?;
        }
        log::info!("auth device revoked");
        Ok(())
    }

    /// Revalidates entitlements against the provider (explicit user action).
    /// Offline/provider failure keeps the cached value honestly (stale flag
    /// applies) rather than failing the whole status read.
    pub fn refresh_entitlements(&self) -> Result<Entitlement, KeresError> {
        let now = self.now();
        let Some((account, _)) = self.store.load_account()? else {
            return Err(KeresError::auth_required());
        };
        let device_id = self.local_device_id()?;
        match self
            .provider
            .fetch_entitlements(&account.id, &device_id, now)
        {
            Ok(mut entitlement) => {
                entitlement.cached_at_ms = now;
                entitlement.valid_until_ms = now.saturating_add(GRACE_PERIOD_MS);
                entitlement.stale = false;
                let sealed = entitlements::seal(&entitlement, self.credentials.as_ref())?;
                self.store.save_sealed_entitlement(&sealed)?;
                Ok(entitlement)
            }
            Err(error) => {
                log::info!("auth entitlement refresh failed, keeping cache: {error}");
                Ok(self.current_entitlement())
            }
        }
    }

    // --- gating ---------------------------------------------------------------

    /// The single premium-gate seam (ADR-031 D4). Free users get `Ok` for
    /// local features; premium features return `ENTITLEMENT_REQUIRED` with
    /// plain-language upgrade copy. Signed-out machines evaluate as Free.
    pub fn require_feature(&self, feature: Feature) -> Result<(), KeresError> {
        let entitlement = self.current_entitlement();
        let allowed = match feature {
            Feature::UnlimitedProfiles => entitlement.is_pro(),
            Feature::Sync => entitlement.sync_enabled,
            Feature::Cli => entitlement.cli_enabled,
            Feature::Cloud => entitlement.cloud_enabled,
        };
        if allowed {
            return Ok(());
        }
        Err(KeresError::entitlement_required(feature.display_name()))
    }

    /// Profile-creation gate: under the free cap (or Pro) → `Ok`;
    /// at/over cap on Free → `ENTITLEMENT_REQUIRED`.
    pub fn check_profile_create(&self, existing_count: usize) -> Result<(), KeresError> {
        let entitlement = self.current_entitlement();
        if entitlement.is_pro() {
            return Ok(());
        }
        let cap = entitlement.profile_cap.unwrap_or(FREE_PROFILE_CAP);
        if existing_count < cap {
            return Ok(());
        }
        Err(KeresError::entitlement_required(format!(
            "more than {cap} profiles"
        )))
    }

    /// Starts a Pro checkout for the signed-in account. Returns the hosted
    /// payment URL for the UI to open. The webhook flips the entitlement;
    /// the app learns about it on the next explicit Refresh.
    pub fn checkout(&self) -> Result<String, KeresError> {
        let now = self.now();
        let Some((account, _)) = self.store.load_account()? else {
            return Err(KeresError::auth_required());
        };
        self.provider.checkout_url(&account.id, now)
    }

    /// Provider name for diagnostics (`auth_require_feature` never exposes
    /// it; the UI speaks plans, not providers). Public for the Stage 28 CLI.
    #[allow(dead_code)]
    pub fn provider_name(&self) -> &'static str {
        self.provider.inner_name()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::credential_store::InMemoryCredentialStore;

    fn manager_with_plan(plan: Plan) -> (tempfile::TempDir, AuthManager) {
        let dir = tempfile::tempdir().unwrap();
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let provider = Arc::new(MockAuthProvider::with_plan(plan));
        let now = Arc::new(|| 1_000_000u64);
        let manager = AuthManager::with_clock(dir.path().to_path_buf(), credentials, provider, now);
        (dir, manager)
    }

    fn sign_in(manager: &AuthManager) {
        let link = manager.begin_sign_in(Some("user@example.test".to_string())).unwrap();
        assert!(manager.poll_sign_in(&link.link_id).unwrap());
    }

    #[test]
    fn signed_out_machine_is_free_with_cap() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        let status = manager.status();
        assert!(!status.signed_in);
        assert_eq!(status.plan, "free");
        assert_eq!(status.profile_cap, Some(FREE_PROFILE_CAP));
        assert!(manager.check_profile_create(4).is_ok());
        assert_eq!(
            manager.check_profile_create(5).unwrap_err().code,
            "ENTITLEMENT_REQUIRED"
        );
    }

    #[test]
    fn sign_in_and_out_round_trip() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        sign_in(&manager);
        assert!(manager.is_signed_in());
        assert_eq!(manager.status().display_label.as_deref(), Some("Mock User"));
        manager.sign_out().unwrap();
        assert!(!manager.is_signed_in());
        // Signed out → free cap again.
        assert!(manager.check_profile_create(0).is_ok());
        assert!(manager.check_profile_create(5).is_err());
    }

    #[test]
    fn pro_account_passes_profile_gate() {
        let (_tmp, manager) = manager_with_plan(Plan::Pro);
        sign_in(&manager);
        assert_eq!(manager.status().plan, "pro");
        assert!(manager.check_profile_create(500).is_ok());
        assert!(manager.require_feature(Feature::Sync).is_ok());
    }

    #[test]
    fn free_account_denies_premium_features_with_upgrade_copy() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        sign_in(&manager);
        let error = manager.require_feature(Feature::Sync).unwrap_err();
        assert_eq!(error.code, "ENTITLEMENT_REQUIRED");
        assert!(error.message.contains("Keres Pro"));
        assert!(!error.message.contains("refresh"));
    }

    #[test]
    fn device_limit_enforced() {
        let (tmp, _) = manager_with_plan(Plan::Free);
        // Simulate 5 active foreign devices + local sign-in attempt.
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let provider = Arc::new(MockAuthProvider::new());
        let now = Arc::new(|| 1_000_000u64);
        let manager = AuthManager::with_clock(tmp.path().to_path_buf(), credentials, provider, now);
        let local = manager.local_device_id().unwrap();
        let mut devices = Vec::new();
        for i in 0..MAX_DEVICES {
            devices.push(Device {
                device_id: format!("foreign_{i}"),
                name: "other".to_string(),
                platform: "x".to_string(),
                registered_at_ms: 1,
                last_seen_ms: 1,
                revoked: false,
            });
        }
        manager.store.save_devices(&local, &devices).unwrap();
        let link = manager.begin_sign_in(Some("user@example.test".to_string())).unwrap();
        let error = manager.poll_sign_in(&link.link_id).unwrap_err();
        assert_eq!(error.code, "AUTH_DEVICE_ISSUE");
    }

    #[test]
    fn revoke_this_device_signs_out() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        sign_in(&manager);
        let devices = manager.devices().unwrap();
        assert_eq!(devices.len(), 1);
        assert!(devices[0].is_this_device);
        manager.revoke_device(&devices[0].device_id).unwrap();
        assert!(!manager.is_signed_in());
    }

    #[test]
    fn stale_cache_still_allows_but_flags() {
        let (tmp, _) = manager_with_plan(Plan::Pro);
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let provider = Arc::new(MockAuthProvider::with_plan(Plan::Pro));
        // Clock starts fresh, then jumps 8 days (past stale, within grace).
        let now_ms = Arc::new(Mutex::new(1_000_000u64));
        let clock_now = Arc::clone(&now_ms);
        let clock: Arc<dyn Fn() -> u64 + Send + Sync> =
            Arc::new(move || *clock_now.lock().unwrap());
        let manager =
            AuthManager::with_clock(tmp.path().to_path_buf(), credentials, provider, clock);
        sign_in_via(&manager);
        *now_ms.lock().unwrap() += 8 * 24 * 60 * 60 * 1000;
        let status = manager.status();
        assert!(status.signed_in);
        assert!(status.stale);
        // Still Pro within grace.
        assert!(manager.check_profile_create(500).is_ok());
    }

    fn sign_in_via(manager: &AuthManager) {
        let link = manager.begin_sign_in(Some("user@example.test".to_string())).unwrap();
        assert!(manager.poll_sign_in(&link.link_id).unwrap());
    }

    #[test]
    fn backend_defaults_to_local_in_tests_and_switches_at_runtime() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        let info = manager.backend_info();
        assert_eq!(info.mode, "local");
        assert_eq!(info.url, None);
        assert!(!info.env_override);

        let info = manager
            .set_backend_url(Some("https://backend.example.test/".to_string()))
            .unwrap();
        assert_eq!(info.mode, "connected");
        assert_eq!(info.url.as_deref(), Some("https://backend.example.test"));

        let info = manager.set_backend_url(None).unwrap();
        assert_eq!(info.mode, "local");
        assert_eq!(info.url, None);
    }

    #[test]
    fn backend_rejects_non_https_without_changing_mode() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        let error = manager
            .set_backend_url(Some("http://local.example.test".to_string()))
            .unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
        assert_eq!(manager.backend_info().mode, "local");
    }

    #[test]
    fn backend_switch_drops_pending_sign_in_links() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        let link = manager.begin_sign_in(Some("user@example.test".to_string())).unwrap();
        manager
            .set_backend_url(Some("https://backend.example.test".to_string()))
            .unwrap();
        // The old mock link belongs to the previous server: unknown now.
        let error = manager.poll_sign_in(&link.link_id).unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
    }
}
