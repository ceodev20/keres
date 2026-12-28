//! Auth provider boundary (Stage 26).
//!
//! ```text
//! AuthManager
//!     ↓ (identifiers + short-lived handshakes only, never key material)
//! AuthProvider trait
//!     ├── MockAuthProvider      (Stage 26: deterministic, hermetic)
//!     └── SupabaseAuthProvider  (Stage 27 stub → BACKEND_NOT_CONFIGURED)
//! ```
//!
//! The trait shapes in this file ARE the Stage 27 endpoint contract
//! (`api/AUTH_API.md`): Workers + Supabase must implement these operations,
//! not invent parallel ones.

use std::sync::Mutex;

use super::model::{ClaimOutcome, Entitlement, KeresAccount, Plan};
use crate::errors::KeresError;

/// Trust standing of one device (ADR-040). The server is authoritative;
/// the desktop records and enforces it locally but never invents it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStatus {
    Active,
    Pending,
    Revoked,
}

impl DeviceStatus {
    pub fn parse(value: &str) -> Self {
        match value {
            "pending" => DeviceStatus::Pending,
            "revoked" => DeviceStatus::Revoked,
            _ => DeviceStatus::Active,
        }
    }
}

/// Device descriptors sent at sign-in for trust registration. Plain labels
/// only — never secrets, never identifiers beyond the device id itself.
#[derive(Debug, Clone, Default)]
pub struct DeviceInfo {
    pub name: String,
    pub platform: String,
    pub client: String,
    /// Build version (`CARGO_PKG_VERSION`). Lets the operator console
    /// measure upgrade adoption per machine.
    pub app_version: String,
    /// Anonymous install id (`install_<hex>`, ADR-042). Lets the backend
    /// claim the install row to this account at registration, which is
    /// what makes paid restore (ADR-041 D2f) possible. Empty when the
    /// install doc is unavailable — the server treats that as unclaimed.
    pub install_id: String,
}

impl DeviceInfo {
    /// Descriptors for this machine + interface. One constructor so CLI and
    /// desktop report identically (the version is compiled in, never config).
    pub fn local(client: &str) -> Self {
        Self {
            name: format!("{} ({})", crate::platform::os(), crate::platform::arch()),
            platform: format!("{}/{}", crate::platform::os(), crate::platform::arch()),
            client: client.to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            install_id: String::new(),
        }
    }
}

/// One row of the account's server-side device registry (authoritative for
/// standing; the local registry contributes `clients_seen` + this-device).
#[derive(Debug, Clone)]
pub struct RemoteDevice {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    pub status: DeviceStatus,
    pub client: String,
    pub last_country: String,
    pub last_seen_ms: u64,
}

/// Result of one successful sign-in handshake. The refresh token travels to
/// the OS keyring immediately; it is never logged, returned over IPC, or
/// handed to agents.
pub struct SignInComplete {
    pub account: KeresAccount,
    pub device_id: String,
    /// Opaque refresh handle for the keyring. The mock uses a test value;
    /// the real provider issues a Supabase refresh token (Stage 27).
    pub refresh_token: String,
    pub entitlement: Entitlement,
    /// Short-lived access token for backend calls. `None` for the mock
    /// (local-only); the real provider caches it session-scoped and rotates
    /// it via `/v1/auth/refresh`. Never logged, never IPC-visible.
    pub access_token: Option<String>,
    pub access_expires_at_ms: u64,
    /// Trust standing from the server (ADR-040). Pending devices receive a
    /// Free-shaped entitlement until an active device approves them.
    pub device_status: DeviceStatus,
    /// Operator suspension (ADR-041). The lease is Free-shaped and the
    /// manager downgrades the cache immediately.
    pub suspended: bool,
    /// Operator-authored notice for suspended machines (ADR-041 extension).
    pub suspended_message: String,
}

// Manual Debug: tokens must never appear in logs or test output
// (AGENTS.md §20, §22). Account ids are safe to show.
impl std::fmt::Debug for SignInComplete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SignInComplete")
            .field("account", &self.account)
            .field("device_id", &self.device_id)
            .field("refresh_token", &"[redacted]")
            .field("access_token", &"[redacted]")
            .field("access_expires_at_ms", &self.access_expires_at_ms)
            .field("entitlement", &self.entitlement)
            .finish()
    }
}

/// The backend seam. Object-safe so the manager holds `Arc<dyn AuthProvider>`.
pub trait AuthProvider: Send + Sync {
    fn name(&self) -> &'static str;
    /// Creates a magic-link sign-in. The UI collects the email, opens the
    /// returned portal URL, and polls. `None` email = anonymous link (the
    /// backend may reject it — email is how the user proves who they are).
    /// `info` carries plain device descriptors for trust registration.
    fn begin_sign_in(
        &self,
        device_id: &str,
        email: Option<&str>,
        now_ms: u64,
        info: &DeviceInfo,
    ) -> Result<PendingLink, KeresError>;
    /// Polls a pending link. `Ok(None)` = still waiting (not an error).
    fn poll_link(&self, link_id: &str, now_ms: u64) -> Result<Option<SignInComplete>, KeresError>;
    /// Refreshes the entitlement snapshot for a signed-in account.
    fn fetch_entitlements(
        &self,
        account_id: &str,
        device_id: &str,
        now_ms: u64,
    ) -> Result<Entitlement, KeresError>;
    /// Revokes the server-side session. Local keyring cleanup is the
    /// manager's job and happens regardless of this outcome.
    fn revoke(&self, account_id: &str, device_id: &str) -> Result<(), KeresError>;

    /// Hands freshly completed session tokens to the provider's
    /// session-scoped cache (Bearer auth + rotation). Default no-op so the
    /// mock stays local-only; the manager calls it unconditionally.
    fn note_sign_in(&self, _access: Option<&str>, _refresh: &str, _access_expires_at_ms: u64) {}

    /// Tells the provider which account+device it speaks for, so token
    /// rotation binds to the device (ADR-040). Default no-op (mock).
    fn set_device_context(&self, _account_id: &str, _device_id: &str) {}

    /// Server-side device registry for the approval UI (authoritative for
    /// standing). Default fails closed — providers without a registry say
    /// so instead of returning a comforting empty list.
    fn fetch_devices(
        &self,
        _account_id: &str,
        _caller_device_id: &str,
    ) -> Result<Vec<RemoteDevice>, KeresError> {
        Err(KeresError::backend_not_configured())
    }

    /// Owner approval (ADR-040): `approved=true` activates a pending
    /// device, `false` denies it (revoked). The caller must be an active
    /// device — enforced server-side; the error is structured.
    fn approve_device(
        &self,
        _account_id: &str,
        _caller_device_id: &str,
        _target_device_id: &str,
        _approved: bool,
    ) -> Result<DeviceStatus, KeresError> {
        Err(KeresError::backend_not_configured())
    }

    /// Reports this machine to the server registry (descriptors + heartbeat).
    /// Backfills accounts created before trust enforcement and keeps
    /// `last_seen` fresh. Best-effort by contract: the manager calls it
    /// after sign-in and revalidation and ignores failure (standing still
    /// syncs through leases and explicit refreshes). Returns current
    /// standing so the caller can record it.
    fn register_device(
        &self,
        _account_id: &str,
        _device_id: &str,
        _info: &DeviceInfo,
    ) -> Result<DeviceStatus, KeresError> {
        Err(KeresError::backend_not_configured())
    }

    /// Fresh access token for session-authenticated reads that carry no
    /// other privilege (the personal announcement feed). Default `None`
    /// (mock, signed-out, unconfigured) — callers degrade to the public
    /// feed, never to an error. The token itself never leaves the
    /// Authorization header (AGENTS.md §22).
    fn session_token(&self, _now_ms: u64) -> Option<String> {
        None
    }

    /// The provider's current refresh handle after any rotation. The manager
    /// persists it back to the OS keyring; it is never logged or sent over
    /// IPC. Default `None` keeps mock/local providers stateless.
    fn rotated_refresh_token(&self) -> Option<String> {
        None
    }

    /// Base URL for the anonymous telemetry heartbeat, if this provider
    /// speaks to a real backend. Default None (mock and local-only stay
    /// silent — no network, no reports).
    fn telemetry_base_url(&self) -> Option<String> {
        None
    }

    /// Starts a Pro checkout for the signed-in account. Returns the hosted
    /// payment URL. `device_id`/`install_id` bind the buying machine so the
    /// payment webhook can activate exactly it (paid restore) — a buyer
    /// never lands on the owner-approval dead end. Default fails closed
    /// (mock has no billing).
    fn checkout_url(
        &self,
        _account_id: &str,
        _device_id: &str,
        _install_id: &str,
        _now_ms: u64,
    ) -> Result<String, KeresError> {
        Err(KeresError::backend_not_configured())
    }

    /// Links a dead-end purchase (paid restore): asks the server to activate
    /// this pending device when the account is Pro and no active device
    /// exists to approve it. Returns true when the device is (now) active;
    /// false with the server's reason otherwise (not-pro, needs-approval).
    /// Default fails closed (providers without billing say so).
    fn claim_purchase(
        &self,
        _account_id: &str,
        _device_id: &str,
    ) -> Result<ClaimOutcome, KeresError> {
        Err(KeresError::backend_not_configured())
    }
}

#[derive(Debug, Clone)]
pub struct PendingLink {
    pub link_id: String,
    pub url: String,
    pub expires_at_ms: u64,
}

/// Deterministic mock provider for Stage 26 + hermetic tests. Completes the
/// sign-in immediately on first poll; plan is fixed at construction via
/// `with_plan` (Free default, Pro for entitlement coverage).
///
/// Account identity is stable per email (sanitized), so two managers sharing
/// one mock instance sign into the SAME account — the shape multi-device
/// tests need. `None` email keeps the old per-link account.
///
/// Trust registration mirrors the Worker (ADR-040 D8): every device is
/// active on email proof — no approval queue. Deny still records Revoked
/// so revoke-then-propagate flows stay consistent.
pub struct MockAuthProvider {
    pending: Mutex<std::collections::HashMap<String, (PendingLink, String, String)>>,
    plan: Mutex<Plan>,
    devices:
        Mutex<std::collections::HashMap<String, std::collections::HashMap<String, DeviceStatus>>>,
    counter: std::sync::atomic::AtomicU64,
    /// Last descriptors delivered via register_device (test introspection).
    last_report: Mutex<Option<DeviceInfo>>,
}

impl MockAuthProvider {
    pub fn new() -> Self {
        Self::with_plan(Plan::Free)
    }

    pub fn with_plan(plan: Plan) -> Self {
        Self {
            pending: Mutex::new(std::collections::HashMap::new()),
            plan: Mutex::new(plan),
            devices: Mutex::new(std::collections::HashMap::new()),
            counter: std::sync::atomic::AtomicU64::new(0),
            last_report: Mutex::new(None),
        }
    }

    /// Last descriptors delivered via register_device (test introspection).
    #[cfg(test)]
    pub fn last_report(&self) -> Option<DeviceInfo> {
        self.last_report
            .lock()
            .expect("mock report lock poisoned")
            .clone()
    }

    fn next_id(&self, prefix: &str) -> String {
        let n = self
            .counter
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        format!("{prefix}_mock_{n}")
    }

    /// Stable account per email; per-link fallback preserves anonymous flows.
    fn account_for(email: Option<&str>, link_id: &str) -> String {
        match email.map(str::trim).filter(|e| !e.is_empty()) {
            Some(email) => {
                let slug: String = email
                    .to_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect();
                format!("acct_mock_{slug}")
            }
            None => format!("acct_mock_{link_id}"),
        }
    }

    fn device_status(&self, account_id: &str, device_id: &str) -> DeviceStatus {
        self.devices
            .lock()
            .expect("mock devices lock poisoned")
            .get(account_id)
            .and_then(|rows| rows.get(device_id))
            .copied()
            .unwrap_or(DeviceStatus::Active)
    }

    fn entitlement_for(&self, status: DeviceStatus, now_ms: u64) -> Entitlement {
        // A pending device gets a Free-shaped lease even on a Pro account —
        // the server decides the value, the client only records standing.
        if status != DeviceStatus::Active {
            return Entitlement::free(now_ms);
        }
        let plan = *self.plan.lock().expect("mock plan lock poisoned");
        match plan {
            Plan::Free => Entitlement::free(now_ms),
            Plan::Plus => plus_entitlement(now_ms),
            Plan::Pro => pro_entitlement(now_ms),
        }
    }
}

impl Default for MockAuthProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthProvider for MockAuthProvider {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn begin_sign_in(
        &self,
        device_id: &str,
        email: Option<&str>,
        now_ms: u64,
        _info: &DeviceInfo,
    ) -> Result<PendingLink, KeresError> {
        if device_id.trim().is_empty() {
            return Err(KeresError::invalid_argument("device id must not be empty"));
        }
        let link_id = self.next_id("link");
        let account_id = Self::account_for(email, &link_id);
        // Trust registration mirrors the Worker: every email-proofed device
        // is active immediately.
        {
            let mut devices = self.devices.lock().expect("mock devices lock poisoned");
            let rows = devices.entry(account_id.clone()).or_default();
            rows.entry(device_id.to_string())
                .or_insert(DeviceStatus::Active);
        }
        let link = PendingLink {
            url: format!("https://account.keres.local/sign-in?id={link_id}"),
            expires_at_ms: now_ms.saturating_add(10 * 60 * 1000),
            link_id: link_id.clone(),
        };
        self.pending
            .lock()
            .expect("mock pending lock poisoned")
            .insert(link_id, (link.clone(), account_id, device_id.to_string()));
        Ok(link)
    }

    fn poll_link(&self, link_id: &str, now_ms: u64) -> Result<Option<SignInComplete>, KeresError> {
        let (link, account_id, device_id) = self
            .pending
            .lock()
            .expect("mock pending lock poisoned")
            .get(link_id)
            .cloned()
            .ok_or_else(|| KeresError::invalid_argument("unknown or expired sign-in request"))?;
        if now_ms > link.expires_at_ms {
            return Err(KeresError::auth_session_invalid());
        }
        // Exact per-device standing: the link remembers who asked.
        let status = self.device_status(&account_id, &device_id);
        let account = KeresAccount {
            id: account_id,
            display_label: "Mock User".to_string(),
            created_at_ms: now_ms,
        };
        let entitlement = self.entitlement_for(status, now_ms);
        Ok(Some(SignInComplete {
            account,
            device_id: String::new(),
            refresh_token: format!("refresh_mock_{}", link.link_id),
            entitlement,
            access_token: None,
            access_expires_at_ms: 0,
            device_status: status,
            suspended: false,
            suspended_message: String::new(),
        }))
    }

    fn fetch_entitlements(
        &self,
        account_id: &str,
        device_id: &str,
        now_ms: u64,
    ) -> Result<Entitlement, KeresError> {
        if account_id.trim().is_empty() {
            return Err(KeresError::auth_required());
        }
        let status = self.device_status(account_id, device_id);
        if status == DeviceStatus::Revoked {
            return Err(KeresError::auth_device_revoked());
        }
        if status == DeviceStatus::Pending {
            return Err(KeresError::auth_device_approval());
        }
        let plan = *self.plan.lock().expect("mock plan lock poisoned");
        Ok(match plan {
            Plan::Free => Entitlement::free(now_ms),
            Plan::Plus => plus_entitlement(now_ms),
            Plan::Pro => pro_entitlement(now_ms),
        })
    }

    fn fetch_devices(
        &self,
        account_id: &str,
        _caller_device_id: &str,
    ) -> Result<Vec<RemoteDevice>, KeresError> {
        let rows = self
            .devices
            .lock()
            .expect("mock devices lock poisoned")
            .get(account_id)
            .map(|map| {
                map.iter()
                    .map(|(device_id, status)| RemoteDevice {
                        device_id: device_id.clone(),
                        name: "Mock device".to_string(),
                        platform: "test".to_string(),
                        status: *status,
                        client: "desktop".to_string(),
                        last_country: String::new(),
                        last_seen_ms: 0,
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(rows)
    }

    fn approve_device(
        &self,
        account_id: &str,
        _caller_device_id: &str,
        target_device_id: &str,
        approved: bool,
    ) -> Result<DeviceStatus, KeresError> {
        // No approval queue: every device is already active, so approving
        // records Active and denying records Revoked (owner control). This
        // keeps local revoke-then-propagate flows consistent.
        let status = if approved {
            DeviceStatus::Active
        } else {
            DeviceStatus::Revoked
        };
        self.devices
            .lock()
            .expect("mock devices lock poisoned")
            .entry(account_id.to_string())
            .or_default()
            .insert(target_device_id.to_string(), status);
        Ok(status)
    }

    fn register_device(
        &self,
        account_id: &str,
        device_id: &str,
        info: &DeviceInfo,
    ) -> Result<DeviceStatus, KeresError> {
        if device_id.trim().is_empty() {
            return Err(KeresError::invalid_argument("device id must not be empty"));
        }
        *self.last_report.lock().expect("mock report lock poisoned") = Some(info.clone());
        // Every device records Active (no approval queue); a recorded
        // Revoked standing is never resurrected by re-reporting.
        let mut devices = self.devices.lock().expect("mock devices lock poisoned");
        let rows = devices.entry(account_id.to_string()).or_default();
        if let Some(status) = rows.get(device_id).copied() {
            return Ok(status);
        }
        rows.insert(device_id.to_string(), DeviceStatus::Active);
        Ok(DeviceStatus::Active)
    }

    fn revoke(&self, _account_id: &str, _device_id: &str) -> Result<(), KeresError> {
        Ok(())
    }
}

fn plus_entitlement(now_ms: u64) -> Entitlement {
    Entitlement {
        plan: Plan::Plus,
        plan_version: super::model::PLAN_VERSION,
        profile_cap: None,
        sync_enabled: true,
        cli_enabled: true,
        cloud_enabled: true,
        cached_at_ms: now_ms,
        valid_until_ms: now_ms.saturating_add(super::model::GRACE_PERIOD_MS),
        stale: false,
    }
}

fn pro_entitlement(now_ms: u64) -> Entitlement {
    Entitlement {
        plan: Plan::Pro,
        plan_version: super::model::PLAN_VERSION,
        profile_cap: None,
        sync_enabled: true,
        cli_enabled: true,
        cloud_enabled: true,
        cached_at_ms: now_ms,
        valid_until_ms: now_ms.saturating_add(super::model::GRACE_PERIOD_MS),
        stale: false,
    }
}

/// Stage 27 stub. Every operation returns BACKEND_NOT_CONFIGURED so no
/// caller can mistake it for a working backend (AGENTS.md §48: no fake
/// implementations presented as production-ready).
///
/// Stage 27 backend wiring (ADR-032). HTTPS client for the Keres Backend
/// Platform (`server/`, Cloudflare Worker + Supabase). Local-first is
/// preserved: without `KERES_BACKEND_URL` every operation still returns
/// `BACKEND_NOT_CONFIGURED` and the manager keeps its cached entitlement.
///
/// Token handling: the Worker issues short-lived access tokens + a refresh
/// token at poll time. The manager persists the refresh token in the OS
/// keyring; the provider keeps a session-scoped token cache (interior
/// mutability — the manager holds `Arc<dyn AuthProvider>`) for Bearer
/// auth + rotation. Cached tokens are never logged (Debug redacts them).
pub struct SupabaseAuthProvider {
    base_url: String,
    timeout: std::time::Duration,
    tokens: Mutex<SessionTokens>,
    /// Who this provider speaks for (ADR-040 device binding). Set by the
    /// manager after sign-in and on session rehydrate; rotation sends both
    /// so a refresh token is only useful on its own machine.
    device_context: Mutex<(String, String)>,
}

/// Env var that opts the desktop into the real backend. Unset/blank means
/// local-only (mock provider path in `AuthManager::production`).
pub const BACKEND_URL_ENV: &str = "KERES_BACKEND_URL";

/// The account server most users should use. Shown as the default in
/// Settings → Keres account → Advanced; the user can change it without
/// reinstalling, and `KERES_BACKEND_URL` overrides it for testing.
pub const DEFAULT_BACKEND_URL: &str = "https://api.keresruntime.com";

/// Where account traffic goes. `Remote` carries the normalized URL and
/// whether it came from the environment override.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendMode {
    Local,
    Remote { url: String, via_env: bool },
}

/// Validates a user-supplied backend URL. Empty means local-only. Anything
/// else must be an https URL of sane length — the desktop only ever talks
/// to the account server over TLS, never cleartext.
pub fn validate_backend_url(raw: &str) -> Result<Option<String>, KeresError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 256 {
        return Err(KeresError::invalid_argument(
            "account server address is too long",
        ));
    }
    if !trimmed.starts_with("https://") {
        return Err(KeresError::invalid_argument(
            "account server address must start with https://",
        ));
    }
    Ok(Some(trimmed.trim_end_matches('/').to_string()))
}

/// Picks the backend: a valid `KERES_BACKEND_URL` wins (testing/enterprise),
/// otherwise the stored Settings value, otherwise local-only. An invalid env
/// value is ignored (logged by the caller), never trusted.
pub fn resolve_backend(env_url: Option<String>, configured_url: &str) -> BackendMode {
    if let Some(raw) = env_url {
        if let Ok(Some(url)) = validate_backend_url(&raw) {
            return BackendMode::Remote { url, via_env: true };
        }
    }
    match validate_backend_url(configured_url) {
        Ok(Some(url)) => BackendMode::Remote {
            url,
            via_env: false,
        },
        _ => BackendMode::Local,
    }
}

/// Delegating provider so the account server can change at runtime (Settings)
/// without rebuilding the manager. Holds the mock by default; swapping in
/// the real backend never touches sign-in state, the keyring, or the cache.
pub struct SwitchableAuthProvider {
    inner: Mutex<std::sync::Arc<dyn AuthProvider>>,
    mode: Mutex<BackendMode>,
}

impl SwitchableAuthProvider {
    pub fn new(initial: std::sync::Arc<dyn AuthProvider>, mode: BackendMode) -> Self {
        Self {
            inner: Mutex::new(initial),
            mode: Mutex::new(mode),
        }
    }

    /// Local-only switchable (mock inside). Used by tests; production goes
    /// through `AuthManager::production`, which resolves the configured URL.
    #[allow(dead_code)]
    pub fn local() -> Self {
        Self::new(
            std::sync::Arc::new(MockAuthProvider::new()),
            BackendMode::Local,
        )
    }

    /// Switches the backend. `None` (or blank) means local-only.
    pub fn set_backend(&self, url: Option<String>) {
        let (provider, mode) = match url {
            Some(url) => (
                std::sync::Arc::new(SupabaseAuthProvider::new(url.clone()))
                    as std::sync::Arc<dyn AuthProvider>,
                BackendMode::Remote {
                    url,
                    via_env: false,
                },
            ),
            None => (
                std::sync::Arc::new(MockAuthProvider::new()) as std::sync::Arc<dyn AuthProvider>,
                BackendMode::Local,
            ),
        };
        *self.inner.lock().expect("backend lock poisoned") = provider;
        *self.mode.lock().expect("backend mode lock poisoned") = mode;
    }

    pub fn mode(&self) -> BackendMode {
        self.mode
            .lock()
            .expect("backend mode lock poisoned")
            .clone()
    }

    /// Effective inner provider name for diagnostics (the UI speaks plans,
    /// not providers). Reports "mock"/"supabase", never "switchable".
    /// The name is `'static`, so it stays valid after the lock is released.
    pub fn inner_name(&self) -> &'static str {
        self.inner.lock().expect("backend lock poisoned").name()
    }
}

impl AuthProvider for SwitchableAuthProvider {
    fn name(&self) -> &'static str {
        "switchable"
    }

    fn begin_sign_in(
        &self,
        device_id: &str,
        email: Option<&str>,
        now_ms: u64,
        info: &DeviceInfo,
    ) -> Result<PendingLink, KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .begin_sign_in(device_id, email, now_ms, info)
    }

    fn poll_link(&self, link_id: &str, now_ms: u64) -> Result<Option<SignInComplete>, KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .poll_link(link_id, now_ms)
    }

    fn fetch_entitlements(
        &self,
        account_id: &str,
        device_id: &str,
        now_ms: u64,
    ) -> Result<Entitlement, KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .fetch_entitlements(account_id, device_id, now_ms)
    }

    fn revoke(&self, account_id: &str, device_id: &str) -> Result<(), KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .revoke(account_id, device_id)
    }

    fn session_token(&self, now_ms: u64) -> Option<String> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .session_token(now_ms)
    }

    fn rotated_refresh_token(&self) -> Option<String> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .rotated_refresh_token()
    }

    fn note_sign_in(&self, access: Option<&str>, refresh: &str, access_expires_at_ms: u64) {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .note_sign_in(access, refresh, access_expires_at_ms);
    }

    fn set_device_context(&self, account_id: &str, device_id: &str) {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .set_device_context(account_id, device_id);
    }

    fn telemetry_base_url(&self) -> Option<String> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .telemetry_base_url()
    }

    fn fetch_devices(
        &self,
        account_id: &str,
        caller_device_id: &str,
    ) -> Result<Vec<RemoteDevice>, KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .fetch_devices(account_id, caller_device_id)
    }

    fn approve_device(
        &self,
        account_id: &str,
        caller_device_id: &str,
        target_device_id: &str,
        approved: bool,
    ) -> Result<DeviceStatus, KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .approve_device(account_id, caller_device_id, target_device_id, approved)
    }

    fn register_device(
        &self,
        account_id: &str,
        device_id: &str,
        info: &DeviceInfo,
    ) -> Result<DeviceStatus, KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .register_device(account_id, device_id, info)
    }

    fn checkout_url(
        &self,
        account_id: &str,
        device_id: &str,
        install_id: &str,
        now_ms: u64,
    ) -> Result<String, KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .checkout_url(account_id, device_id, install_id, now_ms)
    }

    fn claim_purchase(
        &self,
        account_id: &str,
        device_id: &str,
    ) -> Result<ClaimOutcome, KeresError> {
        self.inner
            .lock()
            .expect("backend lock poisoned")
            .claim_purchase(account_id, device_id)
    }
}

#[derive(Default)]
struct SessionTokens {
    access_token: String,
    access_expires_at_ms: u64,
    refresh_token: String,
}

// Manual Debug: tokens must never appear in logs (AGENTS.md §20, §22).
impl std::fmt::Debug for SessionTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionTokens")
            .field("access_token", &"[redacted]")
            .field("access_expires_at_ms", &self.access_expires_at_ms)
            .field("refresh_token", &"[redacted]")
            .finish()
    }
}

impl SupabaseAuthProvider {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: normalize_base_url(&base_url.into()),
            timeout: std::time::Duration::from_secs(15),
            tokens: Mutex::new(SessionTokens::default()),
            device_context: Mutex::new((String::new(), String::new())),
        }
    }

    /// Worker base URL for diagnostics (Stage 28 CLI). No secrets inside.
    #[allow(dead_code)]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Opt-in wiring: `Some` when `KERES_BACKEND_URL` holds an http(s) URL.
    /// Kept as a constructor seam for the Stage 28 CLI and tests;
    /// `AuthManager::production` resolves env-vs-Settings precedence itself.
    #[allow(dead_code)]
    pub fn from_env() -> Option<Self> {
        let url = std::env::var(BACKEND_URL_ENV).ok()?;
        let normalized = normalize_base_url(&url);
        if normalized.is_empty() {
            return None;
        }
        Some(Self::new(normalized))
    }

    pub fn is_configured(&self) -> bool {
        !self.base_url.is_empty()
    }

    fn agent(&self) -> ureq::Agent {
        ureq::AgentBuilder::new().timeout(self.timeout).build()
    }

    fn endpoint(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    /// Bearer token for an authorized call: cached access token when fresh,
    /// otherwise rotation via the Worker refresh endpoint.
    fn bearer_token(&self, now_ms: u64) -> Result<String, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        // 30s skew so a token expiring mid-request still validates server-side.
        {
            let tokens = self.tokens.lock().expect("auth token lock poisoned");
            if !tokens.access_token.is_empty() && now_ms + 30_000 < tokens.access_expires_at_ms {
                return Ok(tokens.access_token.clone());
            }
        }
        let refresh = self
            .tokens
            .lock()
            .expect("auth token lock poisoned")
            .refresh_token
            .clone();
        if refresh.is_empty() {
            return Err(KeresError::auth_session_invalid());
        }
        // Device binding (ADR-040): the rotation request carries who it
        // speaks for. A refresh token lifted onto another machine is denied
        // at the gate even though the token itself is valid.
        let (account_id, device_id) = self
            .device_context
            .lock()
            .expect("auth device lock poisoned")
            .clone();
        let body = self
            .agent()
            .post(&self.endpoint("/v1/auth/refresh"))
            .send_json(serde_json::json!({
                "refreshToken": refresh,
                "accountId": account_id,
                "deviceId": device_id,
            }))
            .map_err(map_transport_error)?
            .into_json::<serde_json::Value>()
            .map_err(|_| KeresError::auth_session_invalid())?;
        let access = body
            .get("accessToken")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        let expires = body
            .get("accessExpiresAtMs")
            .and_then(|v| v.as_u64())
            .unwrap_or_default();
        if access.is_empty() || expires == 0 {
            return Err(KeresError::auth_session_invalid());
        }
        let mut tokens = self.tokens.lock().expect("auth token lock poisoned");
        tokens.access_token = access.to_string();
        tokens.access_expires_at_ms = expires;
        if let Some(rotated) = body.get("refreshToken").and_then(|v| v.as_str()) {
            if !rotated.is_empty() {
                tokens.refresh_token = rotated.to_string();
            }
        }
        Ok(tokens.access_token.clone())
    }
}

/// Trims + validates a Worker base URL. Returns `""` when unusable so the
/// provider fails closed with `BACKEND_NOT_CONFIGURED`.
fn normalize_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        String::new()
    }
}

/// Transport failures carry no URL/body detail (AGENTS.md 22: no secrets or
/// identifiers in errors beyond what the taxonomy allows). Backend structured
/// codes are honored for every status; otherwise fall back to the status map.
fn map_transport_error(error: ureq::Error) -> KeresError {
    match error {
        ureq::Error::Status(code, response) => {
            let body = response.into_string().unwrap_or_default();
            let parsed = serde_json::from_str::<serde_json::Value>(&body).ok();
            let code_text = parsed
                .as_ref()
                .and_then(|value| value.get("code"))
                .and_then(|value| value.as_str())
                .unwrap_or("");
            let message = parsed
                .as_ref()
                .and_then(|value| value.get("message"))
                .and_then(|value| value.as_str())
                .unwrap_or("");
            map_backend_error(code, code_text, message)
        }
        ureq::Error::Transport(_) => KeresError::internal(
            "could not reach the Keres backend; check your connection and try again",
        ),
    }
}

fn map_backend_error(status: u16, code: &str, message: &str) -> KeresError {
    match code {
        "DEVICE_APPROVAL_REQUIRED" => return KeresError::auth_device_approval(),
        "DEVICE_REVOKED" => return KeresError::auth_device_revoked(),
        "ACCOUNT_SUSPENDED" => return KeresError::auth_account_suspended(),
        "AUTH_SESSION_INVALID" => return KeresError::auth_session_invalid(),
        "AUTH_RATE_LIMITED" => {
            return KeresError::new(
                "AUTH_RATE_LIMITED",
                crate::errors::ErrorCategory::Cloud,
                "Too many sign-in attempts. Wait a minute and try again.",
            )
        }
        "AUTH_EMAIL_FAILED" => return KeresError::new(
            "AUTH_EMAIL_FAILED",
            crate::errors::ErrorCategory::Cloud,
            "Could not send the sign-in email. Wait a minute, check the address, and try again.",
        ),
        "AUTH_UNREACHABLE" => {
            return KeresError::new(
                "AUTH_UNREACHABLE",
                crate::errors::ErrorCategory::Cloud,
                "Could not reach the sign-in service. Check your connection and try again.",
            )
        }
        "AUTH_INVALID_REQUEST" => {
            let detail = message.trim();
            let detail = if detail.is_empty() || detail.len() > 180 {
                "check the email address and try again"
            } else {
                detail
            };
            return KeresError::invalid_argument(detail);
        }
        "BACKEND_NOT_CONFIGURED" => return KeresError::new(
            "BACKEND_NOT_CONFIGURED",
            crate::errors::ErrorCategory::Configuration,
            "Keres sign-in is not configured on this server. Check the account server in Settings.",
        ),
        _ => {}
    }
    map_status(status)
}

fn map_status(code: u16) -> KeresError {
    match code {
        400 => KeresError::invalid_argument("check the request and try again"),
        401 => KeresError::auth_required(),
        403 => KeresError::auth_required(),
        404 | 410 => KeresError::auth_session_invalid(),
        429 => KeresError::new(
            "AUTH_RATE_LIMITED",
            crate::errors::ErrorCategory::Cloud,
            "Too many sign-in attempts. Wait a minute and try again.",
        ),
        502 | 503 | 504 => KeresError::new(
            "AUTH_SERVICE_UNAVAILABLE",
            crate::errors::ErrorCategory::Cloud,
            "The Keres sign-in service is temporarily unavailable. Try again shortly.",
        ),
        _ => KeresError::internal("the Keres backend request failed; try again shortly"),
    }
}

/// Parses `POST /v1/auth/sign-in` responses (camelCase per `openapi.yaml`).
fn parse_sign_in_response(body: &serde_json::Value) -> Result<PendingLink, KeresError> {
    let link_id = body
        .get("linkId")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let url = body.get("url").and_then(|v| v.as_str()).unwrap_or_default();
    let expires_at_ms = body
        .get("expiresAtMs")
        .and_then(|v| v.as_u64())
        .unwrap_or_default();
    if link_id.trim().is_empty() || !url.starts_with("https://") || expires_at_ms == 0 {
        return Err(KeresError::internal(
            "the Keres backend returned an invalid sign-in response",
        ));
    }
    Ok(PendingLink {
        link_id: link_id.to_string(),
        url: url.to_string(),
        expires_at_ms,
    })
}

/// Parses `GET /v1/devices` responses. Unknown rows are skipped, never
/// trusted: standing comes only from well-formed entries.
fn parse_devices_response(body: &serde_json::Value) -> Result<Vec<RemoteDevice>, KeresError> {
    let rows = body
        .get("devices")
        .and_then(|v| v.as_array())
        .ok_or_else(|| KeresError::internal("the Keres backend returned an invalid device list"))?;
    let mut out = Vec::new();
    for row in rows {
        let Some(device_id) = row.get("deviceId").and_then(|v| v.as_str()) else {
            continue;
        };
        if device_id.trim().is_empty() {
            continue;
        }
        out.push(RemoteDevice {
            device_id: device_id.to_string(),
            name: row
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            platform: row
                .get("platform")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            status: DeviceStatus::parse(
                row.get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("active"),
            ),
            client: row
                .get("client")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            last_country: row
                .get("lastCountry")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            last_seen_ms: row.get("lastSeenMs").and_then(|v| v.as_u64()).unwrap_or(0),
        });
    }
    Ok(out)
}

/// Parses `GET /v1/entitlements` responses into the cached snapshot shape.
/// `now_ms` stamps the offline-grace window (manager re-stamps on save too).
fn parse_entitlement_response(
    body: &serde_json::Value,
    now_ms: u64,
) -> Result<super::model::Entitlement, KeresError> {
    let plan = match body.get("plan").and_then(|v| v.as_str()) {
        Some("pro") => super::model::Plan::Pro,
        Some("plus") => super::model::Plan::Plus,
        Some("free") => super::model::Plan::Free,
        _ => {
            return Err(KeresError::internal(
                "the Keres backend returned an invalid entitlement",
            ))
        }
    };
    Ok(super::model::Entitlement {
        plan,
        plan_version: body
            .get("planVersion")
            .and_then(|v| v.as_u64())
            .unwrap_or(super::model::PLAN_VERSION as u64) as u32,
        profile_cap: body.get("profileCap").and_then(|v| {
            if v.is_null() {
                None
            } else {
                v.as_u64().map(|n| n as usize)
            }
        }),
        sync_enabled: body
            .get("syncEnabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        cli_enabled: body
            .get("cliEnabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        cloud_enabled: body
            .get("cloudEnabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        cached_at_ms: now_ms,
        valid_until_ms: now_ms.saturating_add(super::model::GRACE_PERIOD_MS),
        stale: false,
    })
}

/// Parses `GET /v1/auth/poll` responses. `Ok(None)` = still waiting.
/// Requires token material on completion — a "complete" response without
/// credentials is treated as invalid rather than signed in.
fn parse_poll_response(
    body: &serde_json::Value,
    now_ms: u64,
) -> Result<Option<SignInComplete>, KeresError> {
    match body.get("status").and_then(|v| v.as_str()) {
        Some("pending") => Ok(None),
        Some("complete") => {
            let account_id = body
                .get("accountId")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let refresh_token = body
                .get("refreshToken")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if account_id.trim().is_empty() || refresh_token.is_empty() {
                return Err(KeresError::auth_session_invalid());
            }
            Ok(Some(SignInComplete {
                account: super::model::KeresAccount {
                    id: account_id.to_string(),
                    display_label: body
                        .get("displayLabel")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Keres User")
                        .to_string(),
                    created_at_ms: now_ms,
                },
                device_id: body
                    .get("deviceId")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                refresh_token: refresh_token.to_string(),
                access_token: body
                    .get("accessToken")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                access_expires_at_ms: body
                    .get("accessExpiresAtMs")
                    .and_then(|v| v.as_u64())
                    .unwrap_or_default(),
                // Absent on older backends: an established session implies
                // an approved machine (fail-open to active only here; the
                // value gates still consult the cached entitlement).
                device_status: DeviceStatus::parse(
                    body.get("deviceStatus")
                        .and_then(|v| v.as_str())
                        .unwrap_or("active"),
                ),
                suspended: body
                    .get("suspended")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                suspended_message: body
                    .get("suspendedMessage")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                entitlement: parse_entitlement_response(
                    body.get("entitlement").unwrap_or(&serde_json::Value::Null),
                    now_ms,
                )?,
            }))
        }
        _ => Err(KeresError::internal(
            "the Keres backend returned an invalid sign-in response",
        )),
    }
}

impl AuthProvider for SupabaseAuthProvider {
    fn name(&self) -> &'static str {
        "supabase"
    }

    fn note_sign_in(&self, access: Option<&str>, refresh: &str, access_expires_at_ms: u64) {
        let mut tokens = self.tokens.lock().expect("auth token lock poisoned");
        tokens.access_token = access.unwrap_or_default().to_string();
        tokens.access_expires_at_ms = access_expires_at_ms;
        tokens.refresh_token = refresh.to_string();
    }

    fn set_device_context(&self, account_id: &str, device_id: &str) {
        *self
            .device_context
            .lock()
            .expect("auth device lock poisoned") = (account_id.to_string(), device_id.to_string());
    }

    fn telemetry_base_url(&self) -> Option<String> {
        // Unconfigured builds report nothing: the heartbeat is strictly
        // opt-in-backend (Settings server set), never local chatter.
        if !self.is_configured() {
            return None;
        }
        Some(self.base_url.clone())
    }

    fn fetch_devices(
        &self,
        account_id: &str,
        caller_device_id: &str,
    ) -> Result<Vec<RemoteDevice>, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        if account_id.trim().is_empty() {
            return Err(KeresError::auth_required());
        }
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let token = self.bearer_token(now_ms)?;
        let url = format!(
            "{}/v1/devices?account_id={}&this_device_id={}",
            self.base_url,
            url_encode(account_id),
            url_encode(caller_device_id),
        );
        let body = self
            .agent()
            .get(&url)
            .set("Authorization", &format!("Bearer {token}"))
            .call()
            .map_err(map_transport_error)?
            .into_json::<serde_json::Value>()
            .map_err(|_| {
                KeresError::internal("the Keres backend returned an invalid device list")
            })?;
        parse_devices_response(&body)
    }

    fn approve_device(
        &self,
        account_id: &str,
        caller_device_id: &str,
        target_device_id: &str,
        approved: bool,
    ) -> Result<DeviceStatus, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        if account_id.trim().is_empty() {
            return Err(KeresError::auth_required());
        }
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let token = self.bearer_token(now_ms)?;
        let body = self
            .agent()
            .post(&self.endpoint("/v1/devices/approve"))
            .set("Authorization", &format!("Bearer {token}"))
            .send_json(serde_json::json!({
                "accountId": account_id,
                "callerDeviceId": caller_device_id,
                "targetDeviceId": target_device_id,
                "approved": approved,
            }))
            .map_err(map_transport_error)?
            .into_json::<serde_json::Value>()
            .map_err(|_| {
                KeresError::internal("the Keres backend returned an invalid approval response")
            })?;
        Ok(DeviceStatus::parse(
            body.get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("active"),
        ))
    }

    fn register_device(
        &self,
        account_id: &str,
        device_id: &str,
        info: &DeviceInfo,
    ) -> Result<DeviceStatus, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        if account_id.trim().is_empty() {
            return Err(KeresError::auth_required());
        }
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let token = self.bearer_token(now_ms)?;
        let body = self
            .agent()
            .post(&self.endpoint("/v1/devices"))
            .set("Authorization", &format!("Bearer {token}"))
            .send_json(serde_json::json!({
                "deviceId": device_id,
                "name": info.name,
                "platform": info.platform,
                "client": info.client,
                "appVersion": info.app_version,
                "installId": info.install_id,
            }))
            .map_err(map_transport_error)?
            .into_json::<serde_json::Value>()
            .map_err(|_| {
                KeresError::internal("the Keres backend returned an invalid device response")
            })?;
        Ok(DeviceStatus::parse(
            body.get("deviceStatus")
                .and_then(|v| v.as_str())
                .unwrap_or("active"),
        ))
    }

    fn session_token(&self, now_ms: u64) -> Option<String> {
        self.bearer_token(now_ms).ok()
    }

    fn rotated_refresh_token(&self) -> Option<String> {
        let tokens = self.tokens.lock().expect("auth token lock poisoned");
        if tokens.refresh_token.is_empty() {
            None
        } else {
            Some(tokens.refresh_token.clone())
        }
    }

    fn begin_sign_in(
        &self,
        device_id: &str,
        email: Option<&str>,
        _now_ms: u64,
        info: &DeviceInfo,
    ) -> Result<PendingLink, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        if device_id.trim().is_empty() {
            return Err(KeresError::invalid_argument("device id must not be empty"));
        }
        // Email is the identity proof (magic link). The backend enforces
        // format; the desktop rejects blanks early with upgrade-style copy.
        let email = email
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .ok_or_else(|| {
                KeresError::invalid_argument("enter the email address you want to sign in with")
            })?;
        if email.len() > 256 {
            return Err(KeresError::invalid_argument(
                "that email address is too long",
            ));
        }
        let body = self
            .agent()
            .post(&self.endpoint("/v1/auth/sign-in"))
            .send_json(serde_json::json!({
                "deviceId": device_id,
                "email": email,
                "name": info.name,
                "platform": info.platform,
                "client": info.client,
                "appVersion": info.app_version,
                "installId": info.install_id,
            }))
            .map_err(map_transport_error)?
            .into_json::<serde_json::Value>()
            .map_err(|_| {
                KeresError::internal("the Keres backend returned an invalid sign-in response")
            })?;
        parse_sign_in_response(&body)
    }

    fn poll_link(&self, link_id: &str, now_ms: u64) -> Result<Option<SignInComplete>, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        if link_id.trim().is_empty() {
            return Err(KeresError::invalid_argument(
                "unknown or expired sign-in request",
            ));
        }
        let url = format!(
            "{}/v1/auth/poll?link_id={}",
            self.base_url,
            url_encode(link_id)
        );
        let body = self
            .agent()
            .get(&url)
            .call()
            .map_err(map_transport_error)?
            .into_json::<serde_json::Value>()
            .map_err(|_| {
                KeresError::internal("the Keres backend returned an invalid sign-in response")
            })?;
        let complete = parse_poll_response(&body, now_ms)?;
        if let Some(ref done) = complete {
            self.note_sign_in(
                done.access_token.as_deref(),
                &done.refresh_token,
                done.access_expires_at_ms,
            );
        }
        Ok(complete)
    }

    fn fetch_entitlements(
        &self,
        account_id: &str,
        device_id: &str,
        now_ms: u64,
    ) -> Result<Entitlement, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        if account_id.trim().is_empty() {
            return Err(KeresError::auth_required());
        }
        // Device binding (ADR-040): the lease is per-machine, not per
        // account. Pending/revoked machines get structured denials here.
        if device_id.trim().is_empty() {
            return Err(KeresError::auth_required());
        }
        let token = self.bearer_token(now_ms)?;
        let url = format!(
            "{}/v1/entitlements?account_id={}&device_id={}",
            self.base_url,
            url_encode(account_id),
            url_encode(device_id),
        );
        let body = self
            .agent()
            .get(&url)
            .set("Authorization", &format!("Bearer {token}"))
            .call()
            .map_err(map_transport_error)?
            .into_json::<serde_json::Value>()
            .map_err(|_| {
                KeresError::internal("the Keres backend returned an invalid entitlement")
            })?;
        parse_entitlement_response(&body, now_ms)
    }

    fn revoke(&self, account_id: &str, device_id: &str) -> Result<(), KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        // Best-effort by contract (manager cleans up locally regardless), but
        // an unconfigured/unauthenticated call still reports honestly.
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let token = self.bearer_token(now_ms)?;
        let _ = self
            .agent()
            .post(&self.endpoint("/v1/auth/revoke"))
            .set("Authorization", &format!("Bearer {token}"))
            .send_json(serde_json::json!({ "accountId": account_id, "deviceId": device_id }))
            .map_err(map_transport_error)?;
        // Session cache is dead after revoke either way.
        *self.tokens.lock().expect("auth token lock poisoned") = SessionTokens::default();
        Ok(())
    }

    fn checkout_url(
        &self,
        account_id: &str,
        device_id: &str,
        install_id: &str,
        now_ms: u64,
    ) -> Result<String, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        if account_id.trim().is_empty() {
            return Err(KeresError::auth_required());
        }
        let token = self.bearer_token(now_ms)?;
        let body = self
            .agent()
            .post(&self.endpoint("/v1/billing/checkout"))
            .set("Authorization", &format!("Bearer {token}"))
            .send_json(serde_json::json!({
                "accountId": account_id,
                "sku": "plan_plus",
                "deviceId": device_id,
                "installId": install_id,
            }))
            .map_err(map_transport_error)?
            .into_json::<serde_json::Value>()
            .map_err(|_| {
                KeresError::internal("the Keres backend returned an invalid checkout response")
            })?;
        match body.get("url").and_then(|v| v.as_str()) {
            Some(url) if url.starts_with("https://") => Ok(url.to_string()),
            _ => Err(KeresError::internal(
                "the Keres backend returned an invalid checkout response",
            )),
        }
    }

    /// Dead-end purchase claim (paid restore). Server decides by code; the
    /// client maps codes to outcomes the UI can act on without another
    /// round-trip (`NOT_PRO` → show the upgrade funnel). Transport/auth
    /// failures stay errors — only explicit server verdicts become outcomes.
    /// Note: ureq reports non-2xx as `Err(Status)`, so the 403 verdicts are
    /// read from the denial body (the `map_device_denial` pattern).
    fn claim_purchase(
        &self,
        account_id: &str,
        device_id: &str,
    ) -> Result<ClaimOutcome, KeresError> {
        if !self.is_configured() {
            return Err(KeresError::backend_not_configured());
        }
        if account_id.trim().is_empty() {
            return Err(KeresError::auth_required());
        }
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let token = self.bearer_token(now_ms)?;
        let result = self
            .agent()
            .post(&self.endpoint("/v1/billing/claim-purchase"))
            .set("Authorization", &format!("Bearer {token}"))
            .send_json(serde_json::json!({ "deviceId": device_id }));
        match result {
            Ok(response) => {
                let body = response.into_json::<serde_json::Value>().map_err(|_| {
                    KeresError::internal("the Keres backend returned an invalid claim response")
                })?;
                if body
                    .get("activated")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    Ok(ClaimOutcome::activated())
                } else {
                    Ok(ClaimOutcome::inactive("ALREADY_ACTIVE"))
                }
            }
            Err(ureq::Error::Status(403, response)) => {
                let body = response.into_string().unwrap_or_default();
                let code = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|value| value.get("code")?.as_str().map(str::to_string))
                    .unwrap_or_default();
                match code.as_str() {
                    "UPGRADE_REQUIRED" => Ok(ClaimOutcome::inactive("NOT_PRO")),
                    "NEEDS_APPROVAL" => Ok(ClaimOutcome::inactive("NEEDS_APPROVAL")),
                    "DEVICE_REVOKED" => Err(KeresError::auth_device_revoked()),
                    _ => Err(map_status(403)),
                }
            }
            Err(error) => Err(map_transport_error(error)),
        }
    }
}

/// Minimal percent-encoding for query values (ids only — no full URL parser
/// needed, no new dependency).
fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if matches!(byte, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_sign_in_round_trips() {
        let provider = MockAuthProvider::new();
        let link = provider
            .begin_sign_in("dev_1", None, 1_000, &DeviceInfo::default())
            .unwrap();
        assert!(link.url.contains(&link.link_id));
        let complete = provider.poll_link(&link.link_id, 1_001).unwrap().unwrap();
        assert_eq!(complete.entitlement.plan, Plan::Free);
        assert!(complete.refresh_token.contains(&link.link_id));
    }

    #[test]
    fn mock_empty_device_rejected() {
        let provider = MockAuthProvider::new();
        let error = provider
            .begin_sign_in("  ", None, 1_000, &DeviceInfo::default())
            .unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
    }

    #[test]
    fn mock_unknown_link_rejected() {
        let provider = MockAuthProvider::new();
        let error = provider.poll_link("link_mock_999", 1_000).unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
    }

    #[test]
    fn mock_expired_link_invalid() {
        let provider = MockAuthProvider::new();
        let link = provider
            .begin_sign_in("dev_1", None, 1_000, &DeviceInfo::default())
            .unwrap();
        let error = provider
            .poll_link(&link.link_id, link.expires_at_ms + 1)
            .unwrap_err();
        assert_eq!(error.code, "AUTH_SESSION_INVALID");
    }

    #[test]
    fn mock_pro_plan_flows_through() {
        let provider = MockAuthProvider::with_plan(Plan::Pro);
        let entitlement = provider
            .fetch_entitlements("acct_x", "dev_1", 5_000)
            .unwrap();
        assert_eq!(entitlement.plan, Plan::Pro);
        assert_eq!(entitlement.profile_cap, None);
    }

    #[test]
    fn device_info_reports_compiled_version() {
        let info = DeviceInfo::local("cli");
        assert_eq!(info.client, "cli");
        assert_eq!(info.app_version, env!("CARGO_PKG_VERSION"));
        assert!(!info.app_version.is_empty());
        assert!(!info.name.is_empty());
    }

    #[test]
    fn mock_register_backfills_unknown_machines_as_active() {
        let provider = MockAuthProvider::with_plan(Plan::Pro);
        let info = DeviceInfo::default();
        // Every reporting machine is active on email proof — no queue.
        assert_eq!(
            provider
                .register_device("acct_a", "dev_owner", &info)
                .unwrap(),
            DeviceStatus::Active
        );
        assert_eq!(
            provider
                .register_device("acct_a", "dev_stranger", &info)
                .unwrap(),
            DeviceStatus::Active
        );
        // Re-reporting a revoked machine never resurrects it.
        provider
            .approve_device("acct_a", "dev_owner", "dev_stranger", false)
            .unwrap();
        assert_eq!(
            provider
                .register_device("acct_a", "dev_stranger", &info)
                .unwrap(),
            DeviceStatus::Revoked
        );
    }

    #[test]
    fn supabase_unconfigured_fails_closed() {
        // No scheme → unconfigured → BACKEND_NOT_CONFIGURED, never a network
        // call, never fake success (AGENTS.md §48).
        let provider = SupabaseAuthProvider::new("not-a-url");
        assert!(!provider.is_configured());
        assert_eq!(
            provider
                .begin_sign_in("dev_1", None, 1_000, &DeviceInfo::default())
                .unwrap_err()
                .code,
            "BACKEND_NOT_CONFIGURED"
        );
        assert_eq!(
            provider
                .fetch_entitlements("a", "d", 1_000)
                .unwrap_err()
                .code,
            "BACKEND_NOT_CONFIGURED"
        );
        // Opt-in env gate: without KERES_BACKEND_URL there is no backend.
        // (Skipped when a developer shell exports the var.)
        if std::env::var(BACKEND_URL_ENV).is_err() {
            assert!(SupabaseAuthProvider::from_env().is_none());
        }
    }

    #[test]
    fn supabase_validates_inputs_before_network() {
        let provider = SupabaseAuthProvider::new("https://backend.example.test");
        assert!(provider.is_configured());
        assert_eq!(
            provider
                .begin_sign_in("  ", None, 1_000, &DeviceInfo::default())
                .unwrap_err()
                .code,
            "IPC_INVALID_ARGUMENT"
        );
        // Email is the identity proof: blanks never reach the network.
        assert_eq!(
            provider
                .begin_sign_in("dev_1", None, 1_000, &DeviceInfo::default())
                .unwrap_err()
                .code,
            "IPC_INVALID_ARGUMENT"
        );
        assert_eq!(
            provider
                .begin_sign_in("dev_1", Some("  "), 1_000, &DeviceInfo::default())
                .unwrap_err()
                .code,
            "IPC_INVALID_ARGUMENT"
        );
        assert_eq!(
            provider.poll_link("  ", 1_000).unwrap_err().code,
            "IPC_INVALID_ARGUMENT"
        );
        assert_eq!(
            provider
                .fetch_entitlements("  ", "d", 1_000)
                .unwrap_err()
                .code,
            "AUTH_REQUIRED"
        );
    }

    #[test]
    fn checkout_fails_closed_without_a_signed_in_backend() {
        let mock = MockAuthProvider::new();
        assert_eq!(
            mock.checkout_url("acct_1", "dev_1", "install_1", 1_000)
                .unwrap_err()
                .code,
            "BACKEND_NOT_CONFIGURED"
        );
        let unconfigured = SupabaseAuthProvider::new("not-a-url");
        assert_eq!(
            unconfigured
                .checkout_url("acct_1", "dev_1", "install_1", 1_000)
                .unwrap_err()
                .code,
            "BACKEND_NOT_CONFIGURED"
        );
        let configured = SupabaseAuthProvider::new("https://backend.example.test");
        assert_eq!(
            configured
                .checkout_url("  ", "dev_1", "install_1", 1_000)
                .unwrap_err()
                .code,
            "AUTH_REQUIRED"
        );
    }

    #[test]
    fn claim_purchase_fails_closed_without_a_signed_in_backend() {
        let mock = MockAuthProvider::new();
        assert_eq!(
            mock.claim_purchase("acct_1", "dev_1").unwrap_err().code,
            "BACKEND_NOT_CONFIGURED"
        );
        let unconfigured = SupabaseAuthProvider::new("not-a-url");
        assert_eq!(
            unconfigured
                .claim_purchase("acct_1", "dev_1")
                .unwrap_err()
                .code,
            "BACKEND_NOT_CONFIGURED"
        );
        let configured = SupabaseAuthProvider::new("https://backend.example.test");
        assert_eq!(
            configured.claim_purchase("  ", "dev_1").unwrap_err().code,
            "AUTH_REQUIRED"
        );
    }

    #[test]
    fn sign_in_response_parses_camel_case_contract() {
        let body = serde_json::json!({
            "linkId": "link_abc",
            "url": "https://account.keres.io/sign-in?id=link_abc",
            "expiresAtMs": 9_999_999,
        });
        let link = parse_sign_in_response(&body).unwrap();
        assert_eq!(link.link_id, "link_abc");
        assert_eq!(link.expires_at_ms, 9_999_999);
        // Non-https URLs and empty ids are rejected, never trusted.
        assert!(parse_sign_in_response(&serde_json::json!({
            "linkId": "x", "url": "http://evil.invalid/", "expiresAtMs": 5,
        }))
        .is_err());
    }

    #[test]
    fn poll_pending_yields_none_complete_requires_tokens() {
        assert!(
            parse_poll_response(&serde_json::json!({ "status": "pending" }), 1_000)
                .unwrap()
                .is_none()
        );
        let complete = parse_poll_response(
            &serde_json::json!({
                "status": "complete",
                "accountId": "acct_1",
                "displayLabel": "A. User",
                "deviceId": "dev_1",
                "accessToken": "at_1",
                "accessExpiresAtMs": 9_999_999,
                "refreshToken": "rt_1",
                "entitlement": {
                    "plan": "pro", "planVersion": 1, "profileCap": null,
                    "syncEnabled": true, "cliEnabled": true, "cloudEnabled": true,
                },
            }),
            1_000,
        )
        .unwrap()
        .unwrap();
        assert_eq!(complete.entitlement.plan, Plan::Pro);
        assert_eq!(complete.entitlement.profile_cap, None);
        assert_eq!(complete.access_token.as_deref(), Some("at_1"));
        // Complete-without-credentials is invalid, never signed in.
        assert!(parse_poll_response(
            &serde_json::json!({ "status": "complete", "accountId": "a" }),
            1_000,
        )
        .is_err());
    }

    #[test]
    fn entitlement_response_rejects_unknown_plans() {
        let free = parse_entitlement_response(
            &serde_json::json!({
                "plan": "free", "planVersion": 1, "profileCap": 5,
                "syncEnabled": false, "cliEnabled": false, "cloudEnabled": false,
            }),
            2_000,
        )
        .unwrap();
        assert_eq!(free.plan, Plan::Free);
        assert_eq!(free.profile_cap, Some(5));
        assert_eq!(free.cached_at_ms, 2_000);
        assert!(
            parse_entitlement_response(&serde_json::json!({ "plan": "team" }), 2_000,).is_err()
        );
    }

    #[test]
    fn backend_url_normalizes_and_gates() {
        assert_eq!(
            normalize_base_url("  https://b.example.test/ "),
            "https://b.example.test"
        );
        assert_eq!(normalize_base_url("not-a-url"), "");
        assert_eq!(normalize_base_url(""), "");
    }

    #[test]
    fn backend_url_validation_requires_https_or_empty() {
        assert_eq!(validate_backend_url("  ").unwrap(), None);
        assert_eq!(
            validate_backend_url("https://b.example.test/").unwrap(),
            Some("https://b.example.test".to_string())
        );
        assert!(validate_backend_url("http://b.example.test").is_err());
        assert!(validate_backend_url("not-a-url").is_err());
        let long = format!("https://x.test/{}", "a".repeat(300));
        assert!(validate_backend_url(&long).is_err());
    }

    #[test]
    fn backend_resolution_prefers_env_then_setting_then_local() {
        // Env wins when valid.
        assert_eq!(
            resolve_backend(
                Some("https://env.example.test".to_string()),
                "https://set.example.test"
            ),
            BackendMode::Remote {
                url: "https://env.example.test".to_string(),
                via_env: true,
            }
        );
        // Invalid env falls through to the stored setting.
        assert_eq!(
            resolve_backend(
                Some("http://evil.example.test".to_string()),
                "https://set.example.test"
            ),
            BackendMode::Remote {
                url: "https://set.example.test".to_string(),
                via_env: false,
            }
        );
        // Blank setting means local-only.
        assert_eq!(resolve_backend(None, "  "), BackendMode::Local);
        assert_eq!(
            resolve_backend(None, DEFAULT_BACKEND_URL),
            BackendMode::Remote {
                url: DEFAULT_BACKEND_URL.to_string(),
                via_env: false,
            }
        );
    }

    #[test]
    fn switchable_delegates_and_swaps_modes() {
        use std::sync::Arc;
        let switchable = SwitchableAuthProvider::local();
        assert_eq!(switchable.mode(), BackendMode::Local);
        // Local behavior delegates to the mock.
        let link = switchable
            .begin_sign_in("dev_1", None, 1_000, &DeviceInfo::default())
            .unwrap();
        assert!(switchable
            .poll_link(&link.link_id, 1_001)
            .unwrap()
            .is_some());
        // Swap to a backend URL (no network on validation paths).
        switchable.set_backend(Some("https://b.example.test".to_string()));
        assert_eq!(
            switchable.mode(),
            BackendMode::Remote {
                url: "https://b.example.test".to_string(),
                via_env: false,
            }
        );
        assert_eq!(
            switchable
                .begin_sign_in("  ", None, 1_000, &DeviceInfo::default())
                .unwrap_err()
                .code,
            "IPC_INVALID_ARGUMENT"
        );
        // Back to local.
        switchable.set_backend(None);
        assert_eq!(switchable.mode(), BackendMode::Local);
        let _ = Arc::new(switchable);
    }

    #[test]
    fn backend_errors_are_actionable_for_every_status() {
        let email = map_backend_error(502, "AUTH_EMAIL_FAILED", "");
        assert_eq!(email.code, "AUTH_EMAIL_FAILED");
        assert!(email.message.contains("sign-in email"));
        let rate = map_backend_error(429, "AUTH_RATE_LIMITED", "");
        assert_eq!(rate.code, "AUTH_RATE_LIMITED");
        assert!(rate.message.contains("Wait a minute"));
        let invalid = map_backend_error(
            400,
            "AUTH_INVALID_REQUEST",
            "A valid email address is required.",
        );
        assert!(invalid.message.contains("valid email"));
        let unavailable = map_backend_error(503, "", "");
        assert_eq!(unavailable.code, "AUTH_SERVICE_UNAVAILABLE");
        assert!(unavailable.message.contains("temporarily unavailable"));
        assert_eq!(
            map_backend_error(403, "DEVICE_REVOKED", "").code,
            "AUTH_DEVICE_REVOKED"
        );
    }
}
