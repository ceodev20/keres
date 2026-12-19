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
    AuthSession, AuthStatusDto, ClaimOutcome, Device, DeviceDto, Entitlement, Feature, Plan,
    SignInLink, AUTH_SCHEMA_VERSION, FREE_DEVICE_CAP, FREE_PROFILE_CAP, GRACE_PERIOD_MS,
    GUEST_PROFILE_CAP,
};
use super::provider::{
    AuthProvider, BackendMode, DeviceInfo, DeviceStatus, MockAuthProvider, PendingLink,
    SupabaseAuthProvider, SwitchableAuthProvider, BACKEND_URL_ENV, DEFAULT_BACKEND_URL,
};
use super::store::{AuthStore, TrialDoc};
use crate::errors::KeresError;
use crate::network::credential_store::CredentialStore;

const ACCESS_TTL_MS: u64 = 60 * 60 * 1000;
const REFRESH_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const LINK_TTL_MS: u64 = 10 * 60 * 1000;
/// Anonymous heartbeat cadence (ADR-042): presence + standing roughly every
/// 10 minutes while the app runs, plus one shot per CLI invocation. Coarse
/// enough to stay telemetry, prompt enough that operator action lands.
const HEARTBEAT_EVERY_MS: u64 = 10 * 60 * 1000;

/// Safe, fixed messages for managed-route failures. The body and provider
/// details stay server-side so a managed route cannot leak what backs it.
fn managed_status_message(status: u16) -> &'static str {
    match status {
        400 => "Managed AI could not accept that request.",
        402 => "Managed AI credits are exhausted for this workspace.",
        408 | 429 => "Managed AI is busy right now. Try again shortly.",
        503 => "Managed AI is not configured on this server yet.",
        504 | 520 | 522 | 523 | 524 => "Managed AI took too long on this step. Try again.",
        _ => "Managed AI is temporarily unavailable.",
    }
}

/// Free-trial integration runs per calendar month (ADR-039). Sized as a
/// taste — roughly two to three real workflows — not an allowance.
pub const INTEGRATIONS_TRIAL_RUNS_PER_MONTH: u32 = 10;

/// Calendar-month bucket for the trial meter (`YYYY-MM`, local wall clock).
/// Wall-clock by definition, never the mockable ms clock; tests that need
/// determinism craft the trial doc directly.
fn current_month() -> String {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    format!("{:04}-{:02}", now.year(), now.month() as u8)
}

/// Trial state for the Settings meter (IPC-safe, counts only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialState {
    Pro,
    Grandfathered,
    Trial,
    Unenrolled,
}

/// Trial meter snapshot: used/quota are meaningful for `Trial`; the other
/// states carry zeros-vs-quota so the UI hides the meter without branching
/// on strings.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrialStatus {
    pub state: TrialState,
    pub used: u32,
    pub quota: u32,
}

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
    /// Which interface built this manager (`"desktop"` or `"cli"`). Recorded
    /// on the device entry at sign-in so the device list shows where each
    /// machine was used — CLI and desktop share one store per machine.
    client_tag: String,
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
            client_tag: "desktop".to_string(),
        }
    }

    /// Tags this manager with the calling interface (`"desktop"` or `"cli"`)
    /// for device attribution. Consumed at construction sites only.
    pub fn with_client_tag(mut self, tag: &str) -> Self {
        let tag = tag.trim();
        if !tag.is_empty() {
            self.client_tag = tag.to_string();
        }
        self
    }

    /// Production wiring (Stage 27 — ADR-032/033): the account server comes
    /// from Settings (`backend_url`, defaulting to production), unless a
    /// valid `KERES_BACKEND_URL` overrides it. Local-first is preserved:
    /// nothing phones home until the user signs in.
    pub fn production(
        data_dir: PathBuf,
        credentials: Arc<dyn CredentialStore>,
        backend_url: &str,
        client: &str,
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
        )
        .with_client_tag(client);
        manager.provider = Arc::new(switchable);
        manager.env_override = env_override;
        manager.hydrate_session();
        manager
    }

    /// Rehydrates the provider's live session from the OS keyring after a
    /// restart. Disk reports signed in for 30 days but provider memory starts
    /// empty — without this, the first backend call after every restart fails
    /// with "session no longer valid" and the user must magic-link again.
    /// Access is marked expired (0) so that first call silently rotates via
    /// the stored refresh token instead of failing.
    fn hydrate_session(&self) {
        let stored = self.store.load_account().ok().flatten();
        let has_account = stored.is_some();
        if !has_account {
            return;
        }
        // Device binding (ADR-040): rotation after a restart must speak for
        // this machine, or the gate cannot tell owner from reseller.
        if let Some((account, _)) = &stored {
            if let Ok(device_id) = self.local_device_id() {
                self.provider.set_device_context(&account.id, &device_id);
            }
        }
        match self.credentials.get(REFRESH_TOKEN_CREDENTIAL_ID) {
            Ok(Some((_, refresh))) if !refresh.trim().is_empty() => {
                self.provider.note_sign_in(None, &refresh, 0);
                log::info!("auth session rehydrated from keyring");
            }
            Ok(_) => log::info!("auth stored account has no keyring refresh token"),
            Err(error) => log::info!("auth keyring refresh lookup failed: {error}"),
        }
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

    /// Fresh session token for low-privilege session reads (the personal
    /// announcement feed). `None` when signed out, unconfigured, or
    /// offline — callers degrade to the public feed, never to an error.
    pub fn personal_feed_token(&self) -> Option<String> {
        let token = self.provider.session_token(self.now());
        if token.is_some() {
            // Supabase rotates refresh handles. Persist the new handle or the
            // next app restart will present an already-consumed token and all
            // backend calls will fail until the user signs in again.
            if let Some(refresh) = self.provider.rotated_refresh_token() {
                if let Ok(Some((account, _))) = self.store.load_account() {
                    let current = self
                        .credentials
                        .get(REFRESH_TOKEN_CREDENTIAL_ID)
                        .ok()
                        .flatten()
                        .map(|(_, value)| value);
                    if current.as_deref() != Some(refresh.as_str()) {
                        if let Err(error) =
                            self.credentials
                                .set(REFRESH_TOKEN_CREDENTIAL_ID, &account.id, &refresh)
                        {
                            log::info!("auth rotated refresh token persist failed: {error}");
                        }
                    }
                }
            }
        }
        token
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

    /// Device descriptors for sign-in + registration (ADR-040/042). Carries
    /// the anonymous install id so the backend can claim this install to
    /// the account — the link paid restore (ADR-041 D2f) depends on.
    /// Missing install doc degrades to unclaimed, never to a failure.
    fn device_info(&self) -> DeviceInfo {
        let mut info = DeviceInfo::local(&self.client_tag);
        info.install_id = self
            .store
            .load_install()
            .map(|doc| doc.install_id)
            .unwrap_or_default();
        info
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
        let email = email
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty());
        let info = self.device_info();
        let link = self
            .provider
            .begin_sign_in(&device_id, email.as_deref(), now, &info)?;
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
            // The LINK expired, not the session — say so, without telling
            // the user to sign in again (they never signed out).
            return Err(KeresError::auth_link_expired());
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
        // Device binding (ADR-040): rotation speaks for this account+machine.
        self.provider
            .set_device_context(&complete.account.id, &device_id);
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
        self.upsert_device(&device_id, now, complete.entitlement.plan)?;
        // Trust standing from the server (ADR-040): a pending machine keeps
        // the Free-shaped lease it was given until the owner approves it.
        self.mark_device_standing(&device_id, complete.device_status)?;
        // Operator suspension (ADR-041) travels the same way; a fresh
        // sign-in on a clear account always clears a stale local flag.
        let _ =
            self.store
                .save_suspended(complete.suspended, &complete.suspended_message, "account");
        // Report this machine (descriptors + heartbeat) so the registry —
        // and the operator console — sees it even if this account predates
        // trust enforcement. Best-effort: never fails sign-in.
        self.sync_device();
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

    fn upsert_device(&self, device_id: &str, now: u64, plan: Plan) -> Result<(), KeresError> {
        let (local, mut devices) = self
            .store
            .load_devices()?
            .unwrap_or_else(|| (device_id.to_string(), Vec::new()));
        let local = if local.trim().is_empty() {
            device_id.to_string()
        } else {
            local
        };
        // Device-limit enforcement counts active (non-revoked) devices and is
        // plan-aware: Free covers a personal pair of machines, Pro is
        // unlimited. Only *new* registrations are denied, so accounts that
        // already hold more Free devices keep them — they just cannot add
        // another until they revoke down below the cap.
        let active_others = devices
            .iter()
            .filter(|d| !d.revoked && d.device_id != device_id)
            .count();
        if plan == Plan::Free
            && !devices.iter().any(|d| d.device_id == device_id)
            && active_others >= FREE_DEVICE_CAP
        {
            return Err(KeresError::auth_device_issue(format!(
                "Free covers {FREE_DEVICE_CAP} devices — revoke one to add this device, or upgrade to Pro for unlimited devices"
            )));
        }
        match devices.iter_mut().find(|d| d.device_id == device_id) {
            Some(device) => {
                device.last_seen_ms = now;
                device.revoked = false;
                if !device.clients_seen.iter().any(|c| c == &self.client_tag) {
                    device.clients_seen.push(self.client_tag.clone());
                }
            }
            None => devices.push(Device {
                device_id: device_id.to_string(),
                name: Self::this_device_name(),
                platform: format!("{}/{}", crate::platform::os(), crate::platform::arch()),
                registered_at_ms: now,
                last_seen_ms: now,
                revoked: false,
                clients_seen: vec![self.client_tag.clone()],
                pending: false,
                last_country: String::new(),
            }),
        }
        self.store.save_devices(&local, &devices)
    }

    /// Records server-reported trust standing on one device (ADR-040).
    /// Pending clears only via approval; revoked is sticky until a fresh
    /// sign-in re-registers the machine.
    fn mark_device_standing(
        &self,
        device_id: &str,
        status: DeviceStatus,
    ) -> Result<(), KeresError> {
        let (local, mut devices) = self
            .store
            .load_devices()?
            .unwrap_or_else(|| (device_id.to_string(), Vec::new()));
        if let Some(device) = devices.iter_mut().find(|d| d.device_id == device_id) {
            match status {
                DeviceStatus::Active => {
                    device.pending = false;
                    device.revoked = false;
                }
                DeviceStatus::Pending => {
                    device.pending = true;
                    device.revoked = false;
                }
                DeviceStatus::Revoked => {
                    device.pending = false;
                    device.revoked = true;
                }
            }
            self.store.save_devices(&local, &devices)?;
        }
        Ok(())
    }

    /// Reports this machine to the server registry (descriptors +
    /// heartbeat). Best-effort and silent: backfills accounts created before
    /// trust enforcement and keeps `last_seen` fresh, but a failure here
    /// must never break sign-in or refresh — standing still syncs through
    /// leases and explicit device refreshes.
    pub fn sync_device(&self) {
        let Some((account, _)) = self.store.load_account().ok().flatten() else {
            return;
        };
        let Ok(device_id) = self.local_device_id() else {
            return;
        };
        let info = self.device_info();
        match self
            .provider
            .register_device(&account.id, &device_id, &info)
        {
            Ok(status) => {
                let _ = self.mark_device_standing(&device_id, status);
            }
            Err(error) => {
                log::info!("auth device sync best-effort failed: {error}");
            }
        }
    }

    /// Anonymous install heartbeat (ADR-042): a lightweight presence +
    /// standing report — random id, app version, OS/arch, interface. No
    /// account, no identity, no content. Skipped entirely when no backend
    /// is configured, or when the last beat is fresher than the interval.
    /// Best-effort: failures never surface, but every outcome (beat,
    /// skip, failure) is logged at info so the local log always answers
    /// "did this machine check in?" — silent skips caused real confusion
    /// during enforcement testing and are gone on purpose.
    ///
    /// Reporting is always on (owner decision): a suspended free install
    /// must hear about it promptly, and an off switch would blind the
    /// console to exactly the machines it needs to see.
    ///
    /// Suspension returned here applies with origin `"install"`; a clear
    /// heartbeat only lifts install-origin flags (account suspensions are
    /// owned by the account flows, never by anonymous telemetry).
    pub fn report_install_heartbeat(&self) {
        self.beat(false);
    }

    /// Fresh-launch beat: same report, gate bypassed. A user who restarts
    /// expects enforcement state to be current — making them wait out the
    /// interval after every launch would read as "suspension doesn't work".
    /// Restarts are user-initiated and infrequent; CLI bursts and the loop
    /// stay gated.
    pub fn report_install_heartbeat_forced(&self) {
        self.beat(true);
    }

    fn beat(&self, force: bool) {
        let now = self.now();
        let doc = match self.store.load_install() {
            Ok(doc) => doc,
            Err(error) => {
                log::info!("install heartbeat skipped (install record unreadable): {error}");
                return;
            }
        };
        let Some(base) = self.provider.telemetry_base_url() else {
            log::info!("install heartbeat skipped (no account server configured)");
            return;
        };
        if !Self::should_beat(doc.last_beat_ms, now, force) {
            log::info!("install heartbeat skipped (last beat within the interval)");
            return;
        }
        let body = serde_json::json!({
            "installId": doc.install_id,
            "appVersion": env!("CARGO_PKG_VERSION"),
            "platform": format!("{}/{}", crate::platform::os(), crate::platform::arch()),
            "client": self.client_tag,
        });
        let result = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .post(&format!("{base}/v1/telemetry/heartbeat"))
            .send_json(body)
            .map(|response| response.into_json::<serde_json::Value>());
        let Ok(Ok(payload)) = result else {
            log::info!("install heartbeat failed; will retry on the next cycle");
            return;
        };
        // Gate stamps on attempt outcome, not success: a dead backend must
        // not turn one report into a retry loop.
        let mut doc = doc;
        doc.last_beat_ms = now;
        let _ = self.store.save_install(&doc);
        let suspended = payload
            .get("suspended")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let message = payload
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        log::info!("install heartbeat ok (suspended: {suspended})");
        self.apply_telemetry_standing(suspended, &message);
    }

    /// Records heartbeat standing. Split out for tests: the HTTP layer
    /// above is best-effort by contract, but the state transition must be
    /// exact — suspended installs block, clear beats lift install-origin
    /// flags only, account-origin flags are never touched here.
    fn apply_telemetry_standing(&self, suspended: bool, message: &str) {
        if suspended {
            let _ = self.store.save_suspended(true, message, "install");
        } else if self.suspension().2 == "install" {
            let _ = self.store.save_suspended(false, "", "");
        }
    }

    /// Re-beat gate: at most one report per interval, so restarts and CLI
    /// bursts collapse instead of storming. Pure for tests.
    fn heartbeat_due(last_beat_ms: u64, now_ms: u64) -> bool {
        now_ms.saturating_sub(last_beat_ms) >= HEARTBEAT_EVERY_MS
    }

    /// Beat decision: fresh launches bypass the gate (a restart must pick
    /// up enforcement state immediately); everything else obeys it.
    fn should_beat(last_beat_ms: u64, now_ms: u64, force: bool) -> bool {
        force || Self::heartbeat_due(last_beat_ms, now_ms)
    }

    /// Foreground loop for long-lived processes (desktop): beat now, then
    /// roughly every interval, forever. Suspension therefore lands within
    /// minutes on a running app — no restart required. The thread dies with
    /// the process; each cycle is independently best-effort.
    pub fn install_heartbeat_loop(&self) {
        self.report_install_heartbeat_forced();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(HEARTBEAT_EVERY_MS));
            self.beat(false);
        }
    }

    /// Install identity for Settings (ADR-042): the anonymous id plus the
    /// last successful beat, so the owner can match this machine to its
    /// console row when suspending it. Random and content-free by design.
    pub fn install_telemetry(&self) -> (String, u64) {
        self.store
            .load_install()
            .map(|doc| (doc.install_id, doc.last_beat_ms))
            .unwrap_or_default()
    }

    /// Pulls the authoritative device registry and merges standing locally
    /// (ADR-040). Remote wins on status/name/platform/recency; local-only
    /// knowledge (`clients_seen`, this-machine marker) is preserved. Rows
    /// unknown locally (a second machine's entry) are added so the approval
    /// UI can act on them. Offline/provider failure keeps the local view
    /// honestly instead of failing the read.
    pub fn refresh_devices(&self) -> Result<Vec<DeviceDto>, KeresError> {
        let now = self.now();
        let Some((account, _)) = self.store.load_account()? else {
            return Err(KeresError::auth_required());
        };
        let caller = self.local_device_id()?;
        let remote = self.provider.fetch_devices(&account.id, &caller)?;
        let (local, mut devices) = self
            .store
            .load_devices()?
            .unwrap_or_else(|| (caller.clone(), Vec::new()));
        for entry in remote {
            // The registry's client label joins local observation: one row
            // per machine, every interface ever seen on it. Cloned up front
            // so the merge below can move the row's owned strings freely.
            let remote_client = entry.client.clone();
            let remote_country = entry.last_country.clone();
            let note_client = |device: &mut Device| {
                if !remote_client.is_empty()
                    && !device.clients_seen.iter().any(|c| c == &remote_client)
                {
                    device.clients_seen.push(remote_client.clone());
                }
                if !remote_country.is_empty() {
                    device.last_country = remote_country.clone();
                }
            };
            match devices.iter_mut().find(|d| d.device_id == entry.device_id) {
                Some(device) => {
                    device.name = entry.name;
                    device.platform = entry.platform;
                    device.last_seen_ms = entry.last_seen_ms.max(device.last_seen_ms).max(now);
                    note_client(device);
                    match entry.status {
                        DeviceStatus::Active => {
                            device.pending = false;
                            device.revoked = false;
                        }
                        DeviceStatus::Pending => {
                            device.pending = true;
                            device.revoked = false;
                        }
                        DeviceStatus::Revoked => {
                            device.pending = false;
                            device.revoked = true;
                        }
                    }
                }
                None => {
                    let mut device = Device {
                        device_id: entry.device_id,
                        name: entry.name,
                        platform: entry.platform,
                        registered_at_ms: now,
                        last_seen_ms: entry.last_seen_ms.max(now),
                        revoked: entry.status == DeviceStatus::Revoked,
                        clients_seen: Vec::new(),
                        pending: entry.status == DeviceStatus::Pending,
                        last_country: String::new(),
                    };
                    note_client(&mut device);
                    devices.push(device);
                }
            }
        }
        self.store.save_devices(&local, &devices)?;
        self.devices()
    }

    /// Owner approval from this machine (ADR-040): `approved=true` activates
    /// a pending device, `false` denies it. The caller must itself be active
    /// — enforced server-side. Local standing updates on success; offline
    /// failure propagates (the owner retries — approval must never be
    /// recorded locally without the server agreeing).
    pub fn approve_device(&self, target_device_id: &str, approved: bool) -> Result<(), KeresError> {
        let target = target_device_id.trim();
        if target.is_empty() {
            return Err(KeresError::invalid_argument("device id must not be empty"));
        }
        let Some((account, _)) = self.store.load_account()? else {
            return Err(KeresError::auth_required());
        };
        let caller = self.local_device_id()?;
        if target == caller {
            return Err(KeresError::invalid_argument(
                "a device cannot approve itself; approve from a different approved device",
            ));
        }
        let status = self
            .provider
            .approve_device(&account.id, &caller, target, approved)?;
        self.mark_device_standing(target, status)?;
        log::info!("auth device approval recorded");
        Ok(())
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
        // A signed-out machine carries no standing of any kind.
        let _ = self.store.save_suspended(false, "", "");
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

    /// Stable local install id, used to gate the monthly Free AI allowance.
    pub fn install_id(&self) -> String {
        self.device_info().install_id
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

    /// Rolls the local session window forward.
    ///
    /// The refresh window used to be a fixed 30 days from the ORIGINAL
    /// sign-in, so a user who kept using Keres for a month was suddenly
    /// "signed out" and had to magic-link again — the app punished them
    /// for being a regular. A session that is still alive should stay
    /// alive: every successful exchange with the account server proves the
    /// refresh token works, so the window moves forward by another 30
    /// days. A machine that genuinely has not been used for 30 days still
    /// expires — that is the point of the window.
    ///
    /// Only ever EXTENDS: a revoked session is never resurrected.
    fn extend_session(&self, now: u64) {
        let Some((account, mut session)) = self.store.load_account().ok().flatten() else {
            return;
        };
        if session.revoked || !session.is_refresh_valid(now) {
            return;
        }
        let extended = now.saturating_add(REFRESH_TTL_MS);
        if extended <= session.refresh_expires_at_ms {
            return;
        }
        session.refresh_expires_at_ms = extended;
        session.last_activity_ms = now;
        if let Err(error) = self.store.save_account(&account, &session) {
            log::info!("auth could not roll the session window forward: {error}");
            return;
        }
        log::info!("auth session window rolled forward");
    }

    /// Account id for the signed-in session, if any. Service-data only.
    pub fn account_id(&self) -> Option<String> {
        self.store
            .load_account()
            .ok()
            .flatten()
            .map(|(account, _)| account.id)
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
                Some(GUEST_PROFILE_CAP)
            },
            sync_available: signed_in && entitlement.sync_enabled,
            // ADR-038 D1: the CLI is free, signed in or not (local-first:
            // signed-out machines evaluate as Free, and Free includes CLI).
            cli_available: entitlement.cli_enabled,
            // ADR-040: this machine waits for owner approval.
            approval_required: signed_in
                && self
                    .store
                    .load_devices()
                    .ok()
                    .flatten()
                    .map(|(local, devices)| {
                        devices
                            .iter()
                            .any(|d| d.device_id == local && d.pending && !d.revoked)
                    })
                    .unwrap_or(false),
            // ADR-041 D2e: suspension binds the MACHINE, not the session.
            // An install-origin ban (abuse/resale) must surface — and the
            // overlay/gates key off this status — while signed out;
            // otherwise the flag sits in a file and the app looks untouched.
            // The message is the operator's words for either origin.
            suspended: self.suspension().0,
            suspended_message: {
                let message = self.suspension().1;
                if message.trim().is_empty() {
                    None
                } else {
                    Some(message)
                }
            },
        }
    }

    /// Local suspension state: (suspended, operator message). Corrupt-file
    /// reads fail safe to clear here (status must never hard-fail); writes
    /// are the enforcement paths' job.
    fn suspension(&self) -> (bool, String, String) {
        self.store
            .load_suspended()
            .unwrap_or((false, String::new(), String::new()))
    }

    /// Test-only tripwire: files an install-origin ban through the real
    /// store so floor-manager tests exercise the real read path (no mocks,
    /// no fakes — the same file production heartbeats write).
    #[cfg(test)]
    pub fn suspend_for_tests(&self, message: &str) {
        let _ = self.store.save_suspended(true, message, "install");
    }

    /// Test-only harness: a suspended Free manager on a temp dir. The dir
    /// MUST be bound by the caller (`let (_dir, auth) = ...`) — dropping
    /// it deletes the suspension file the gate reads.
    #[cfg(test)]
    pub fn suspended_harness_for_tests() -> (tempfile::TempDir, Self) {
        use super::model::Plan;
        use super::provider::MockAuthProvider;
        use crate::network::credential_store::InMemoryCredentialStore;
        let dir = tempfile::tempdir().expect("auth test dir");
        let auth = Self::with_clock(
            dir.path().to_path_buf(),
            std::sync::Arc::new(InMemoryCredentialStore::new()),
            std::sync::Arc::new(MockAuthProvider::with_plan(Plan::Free)),
            std::sync::Arc::new(|| 1_000_000u64),
        );
        auth.suspend_for_tests("Nope.");
        (dir, auth)
    }

    /// Plain-language suspension notice for denials: the operator's own
    /// words when present, otherwise the default way-back copy.
    fn suspension_notice(&self) -> String {
        let message = self.suspension().1;
        if message.trim().is_empty() {
            "this account has been suspended; Pro is disabled on all of its devices — contact support if this is a mistake".to_string()
        } else {
            message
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
        device.pending = false;
        self.store.save_devices(&local, &devices)?;
        // Propagate to the server best-effort (ADR-040): a locally revoked
        // machine must lose refreshes too, or resale keeps working. Denial
        // here never blocks the local mark — the machine is cut off locally
        // regardless, and the next online refresh re-syncs standing.
        if let Some((account, _)) = self.store.load_account()? {
            if let Err(error) = self
                .provider
                .approve_device(&account.id, &local, device_id, false)
            {
                log::info!("auth remote revoke best-effort failed: {error}");
            }
        }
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
    /// applies) rather than failing the whole status read — EXCEPT device
    /// denials (ADR-040) and operator suspension (ADR-041): those mark local
    /// state AND propagate, so a cut-off machine learns it immediately.
    /// Suspension additionally downgrades the cache to Free on the spot
    /// (a suspended Pro snapshot must not survive offline).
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
                self.mark_device_standing(&device_id, DeviceStatus::Active)?;
                let _ = self.store.save_suspended(false, "", "");
                // The account server just accepted this session: keep the
                // local window rolling so an active user is never asked to
                // sign in again just because time passed.
                self.extend_session(now);
                // Heartbeat side-effect: the registry sees this machine on
                // every revalidation (backfill + freshness, best-effort).
                self.sync_device();
                Ok(entitlement)
            }
            Err(error) if error.code == "AUTH_APPROVAL_REQUIRED" => {
                let _ = self.mark_device_standing(&device_id, DeviceStatus::Pending);
                Err(error)
            }
            Err(error) if error.code == "AUTH_DEVICE_REVOKED" => {
                let _ = self.mark_device_standing(&device_id, DeviceStatus::Revoked);
                Err(error)
            }
            Err(error) if error.code == "ACCOUNT_SUSPENDED" => {
                // The operator's notice travels in the denial itself, so it
                // survives even when the denial came from a gate that had no
                // message context (refresh carries it; poll carries it too).
                let _ = self.store.save_suspended(true, &error.message, "account");
                let free = Entitlement::free(now);
                if entitlements::seal(&free, self.credentials.as_ref())
                    .and_then(|sealed| self.store.save_sealed_entitlement(&sealed))
                    .is_ok()
                {
                    log::info!("auth account suspended; entitlement downgraded to Free");
                }
                Err(error)
            }
            Err(error) => {
                log::info!("auth entitlement refresh failed, keeping cache: {error}");
                Ok(self.current_entitlement())
            }
        }
    }

    // --- gating ---------------------------------------------------------------

    /// Suspension enforcement seam (ADR-041 D2e): a machine whose local
    /// suspension flag is set — account-origin or install-origin, signed
    /// in or not — refuses to start new activity with the operator's
    /// notice. Every browser-spawning and feature path funnels through
    /// here (feature gates, launch gates, runtime commands, CLI), so a
    /// block cannot be walked around via a different entry point.
    /// Sign-out and data export stay available — they never call this —
    /// so the machine is stopped, never held hostage.
    pub fn deny_if_suspended(&self) -> Result<(), KeresError> {
        if self.suspension().0 {
            return Err(KeresError::new(
                "ACCOUNT_SUSPENDED",
                crate::errors::ErrorCategory::Security,
                self.suspension_notice(),
            ));
        }
        Ok(())
    }

    /// The single premium-gate seam (ADR-031 D4). Free users get `Ok` for
    /// local features; premium features return `ENTITLEMENT_REQUIRED` with
    /// plain-language upgrade copy. Signed-out machines evaluate as Free.
    /// Suspended machines (ADR-041) get NOTHING: every feature denies with
    /// the operator's notice, so a blocked account cannot act in-app.
    pub fn require_feature(&self, feature: Feature) -> Result<(), KeresError> {
        self.deny_if_suspended()?;
        let entitlement = self.current_entitlement();
        let allowed = match feature {
            Feature::UnlimitedProfiles => entitlement.is_pro(),
            Feature::Sync => entitlement.sync_enabled,
            Feature::Cli => entitlement.cli_enabled,
            Feature::Cloud => entitlement.cloud_enabled,
            // ADR-038 D1: Pro-only, no free tier. Grandfathering for
            // pre-existing usage is evaluated by the caller (which can see
            // live state: saved keys, linked accounts, installed runtimes),
            // not here — this seam only reads the entitlement.
            Feature::Integrations => entitlement.is_pro(),
            Feature::Camoufox => entitlement.is_pro(),
        };
        if allowed {
            return Ok(());
        }
        Err(KeresError::entitlement_required(feature.display_name()))
    }

    /// Grandfather-aware gate (ADR-038 D2): Pro passes; otherwise the
    /// caller's live-state check decides. `already_in_use` must come from
    /// LOCAL state only (saved key, linked account, installed runtime) —
    /// never a network probe, so airplane-mode operation keeps working for
    /// pre-existing setups. Callers establishing something NEW pass false.
    pub fn require_feature_or_grandfathered(
        &self,
        feature: Feature,
        already_in_use: bool,
    ) -> Result<(), KeresError> {
        if already_in_use {
            return Ok(());
        }
        self.require_feature(feature)
    }

    /// Free-trial enrollment at connect time (ADR-039): Pro passes through
    /// untouched; everyone else gets a trial doc (created once — connects
    /// never reset it). Connecting is always allowed; RUNS are the metered
    /// unit, enforced at execute time. Pre-existing setups (key saved before
    /// the trial existed) never enroll here — they stay grandfathered
    /// because no doc is ever created for them.
    pub fn integrations_trial_enroll(&self) -> Result<(), KeresError> {
        // Suspended machines connect nothing new (ADR-041 D2g).
        self.deny_if_suspended()?;
        if self.current_entitlement().is_pro() {
            return Ok(());
        }
        if self.store.load_trial()?.is_none() {
            self.store.save_trial(&TrialDoc {
                schema_version: AUTH_SCHEMA_VERSION,
                month: current_month(),
                used: 0,
            })?;
        }
        Ok(())
    }

    /// Run gate for Composio execute (ADR-039). Pro: unlimited, uncounted.
    /// No trial doc + saved key: grandfathered pre-existing setup, unlimited.
    /// No trial doc + no key: pass through — the key lookup speaks next
    /// ("not connected" beats "needs Pro", and a failed call must never
    /// burn a trial run). Otherwise the monthly meter: 10 runs, then
    /// ENTITLEMENT_REQUIRED naming the quota.
    pub fn integrations_run_allowed(&self, has_key: bool) -> Result<(), KeresError> {
        // Suspended machines run nothing — external calls and trial burn
        // included (ADR-041 D2g). Grandfathering never overrides a ban.
        self.deny_if_suspended()?;
        if self.current_entitlement().is_pro() {
            return Ok(());
        }
        let Some(mut doc) = self.store.load_trial()? else {
            // No doc: grandfathered (has_key) or keyless (key error speaks
            // next). Either way the meter does not apply.
            let _ = has_key;
            return Ok(());
        };
        let month = current_month();
        if doc.month != month {
            doc.month = month;
            doc.used = 0;
        }
        if doc.used >= INTEGRATIONS_TRIAL_RUNS_PER_MONTH {
            return Err(KeresError::entitlement_required(
                "App integrations (free trial runs used up)",
            ));
        }
        doc.used += 1;
        self.store.save_trial(&doc)?;
        Ok(())
    }

    /// Trial state for the Settings meter. Local reads only, never a
    /// network probe: pro → unlimited; doc → metered trial; key without doc
    /// → grandfathered unlimited; neither → unenrolled (meter appears on
    /// first connect).
    pub fn integrations_trial_status(&self, has_key: bool) -> TrialStatus {
        if self.current_entitlement().is_pro() {
            return TrialStatus {
                state: TrialState::Pro,
                used: 0,
                quota: INTEGRATIONS_TRIAL_RUNS_PER_MONTH,
            };
        }
        match self.store.load_trial() {
            Ok(Some(doc)) => {
                let used = if doc.month == current_month() {
                    doc.used
                } else {
                    0
                };
                TrialStatus {
                    state: TrialState::Trial,
                    used,
                    quota: INTEGRATIONS_TRIAL_RUNS_PER_MONTH,
                }
            }
            Ok(None) if has_key => TrialStatus {
                state: TrialState::Grandfathered,
                used: 0,
                quota: INTEGRATIONS_TRIAL_RUNS_PER_MONTH,
            },
            _ => TrialStatus {
                state: TrialState::Unenrolled,
                used: 0,
                quota: INTEGRATIONS_TRIAL_RUNS_PER_MONTH,
            },
        }
    }

    /// Profile-creation gate: under the free cap (or Pro) → `Ok`;
    /// at/over cap on Free → `ENTITLEMENT_REQUIRED`.
    pub fn check_profile_create(&self, existing_count: usize) -> Result<(), KeresError> {
        let entitlement = self.current_entitlement();
        if entitlement.is_pro() {
            return Ok(());
        }
        let (cap, label) = if self.is_signed_in() {
            (entitlement.profile_cap.unwrap_or(FREE_PROFILE_CAP), "Free")
        } else {
            (GUEST_PROFILE_CAP, "Guest")
        };
        if existing_count < cap {
            return Ok(());
        }
        Err(KeresError::entitlement_required(format!(
            "profile limit reached: {label} includes {cap} profiles — delete one or sign in or upgrade to Plus for unlimited"
        )))
    }

    /// Starts a Pro checkout for the signed-in account. Returns the hosted
    /// payment URL for the UI to open. The buying device + install travel
    /// with the checkout so the payment webhook can activate exactly this
    /// machine (paid restore) — the buyer never lands on the owner-approval
    /// dead end. The webhook flips the entitlement; the app learns about it
    /// on the next explicit Refresh (which also runs the dead-end claim).
    pub fn checkout(&self) -> Result<String, KeresError> {
        let now = self.now();
        let Some((account, _)) = self.store.load_account()? else {
            return Err(KeresError::auth_required());
        };
        let device_id = self.local_device_id()?;
        let install_id = self.device_info().install_id;
        self.provider
            .checkout_url(&account.id, &device_id, &install_id, now)
    }

    /// Links a dead-end purchase (paid restore): asks the server to activate
    /// this pending device when the account is Pro and no active device
    /// exists to approve it. Best-effort by contract — callers (Refresh
    /// flows) treat transport failures as "try again", while explicit
    /// outcomes (`NOT_PRO` → show the upgrade funnel) drive the UI.
    pub fn claim_purchase(&self) -> Result<ClaimOutcome, KeresError> {
        let Some((account, _)) = self.store.load_account()? else {
            return Err(KeresError::auth_required());
        };
        let device_id = self.local_device_id()?;
        self.provider.claim_purchase(&account.id, &device_id)
    }

    /// Provider name for diagnostics (`auth_require_feature` never exposes
    /// it; the UI speaks plans, not providers). Public for the Stage 28 CLI.
    #[allow(dead_code)]
    pub fn provider_name(&self) -> &'static str {
        self.provider.inner_name()
    }

    /// Authenticated Keres-managed AI request. The server owns provider keys,
    /// routing, and metering; the desktop receives only the OpenAI-compatible
    /// result body. No provider/model metadata is returned or logged.
    pub fn managed_chat(
        &self,
        workspace_id: &str,
        body: serde_json::Value,
        timeout_secs: u64,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(workspace_id) {
            return Err(KeresError::invalid_argument(
                "workspace reference is invalid",
            ));
        }
        let base = self
            .backend_info()
            .url
            .ok_or_else(KeresError::backend_not_configured)?;
        let token = self
            .personal_feed_token()
            .ok_or_else(KeresError::auth_required)?;
        let url = format!("{}/v1/llm/chat", base.trim_end_matches('/'));
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(timeout_secs.clamp(20, 300)))
            .build();
        let response = agent
            .post(&url)
            .set("authorization", &format!("Bearer {token}"))
            .set("content-type", "application/json")
            .send_json(body);
        match response {
            Ok(response) => response
                .into_json::<serde_json::Value>()
                .map_err(|_| KeresError::internal("Managed AI returned an invalid reply")),
            Err(ureq::Error::Status(401 | 403, _)) => Err(KeresError::auth_required()),
            Err(ureq::Error::Status(402, _)) => Err(KeresError::entitlement_required(
                "Managed AI credits are used up — upgrade to Plus or use your own key.",
            )),
            Err(ureq::Error::Status(status, _)) => {
                // Never relay upstream details: a managed route must not leak
                // the concrete provider or model behind it.
                Err(KeresError::new(
                    "MANAGED_AI_UNAVAILABLE",
                    crate::errors::ErrorCategory::Agent,
                    managed_status_message(status).to_string(),
                )
                .with_context(format!("status {status}")))
            }
            Err(_) => Err(KeresError::new(
                "MANAGED_AI_UNAVAILABLE",
                crate::errors::ErrorCategory::Agent,
                "Managed AI is temporarily unavailable",
            )),
        }
    }

    /// Authenticated tenancy request against the account server. Returns only
    /// JSON service metadata; never tokens, cookies, or workspace contents.
    /// Unauthenticated request for public endpoints (pricing catalog). Uses
    /// the configured backend URL, falling back to the default public backend
    /// so signed-out/local installs can still show plans.
    fn public_call(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, KeresError> {
        let info = self.backend_info();
        let base = info.url.unwrap_or(info.default_url);
        let url = format!("{}{}", base.trim_end_matches('/'), path);
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(20))
            .build();
        let request = match method {
            "POST" => agent.post(&url),
            "PUT" => agent.put(&url),
            "PATCH" => agent.patch(&url),
            "DELETE" => agent.delete(&url),
            _ => agent.get(&url),
        }
        .set("content-type", "application/json");
        let response = match body {
            Some(value) => request.send_json(value),
            None => request.call(),
        };
        match response {
            Ok(response) => response
                .into_json::<serde_json::Value>()
                .map_err(|_| KeresError::internal("the account server returned an invalid reply")),
            Err(ureq::Error::Status(status, _)) => Err(KeresError::internal(format!(
                "public request failed ({status})"
            ))),
            Err(_) => Err(KeresError::internal(
                "the account server is unavailable right now",
            )),
        }
    }

    fn tenancy_call(
        &self,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, KeresError> {
        let base = self
            .backend_info()
            .url
            .ok_or_else(KeresError::backend_not_configured)?;
        let token = self
            .personal_feed_token()
            .ok_or_else(KeresError::auth_required)?;
        let url = format!("{}{}", base.trim_end_matches('/'), path);
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_secs(20))
            .build();
        let request = match method {
            "POST" => agent.post(&url),
            "PUT" => agent.put(&url),
            "PATCH" => agent.patch(&url),
            "DELETE" => agent.delete(&url),
            _ => agent.get(&url),
        }
        .set("authorization", &format!("Bearer {token}"))
        .set("content-type", "application/json");
        let response = match body {
            Some(value) => request.send_json(value),
            None => request.call(),
        };
        match response {
            Ok(response) => response
                .into_json::<serde_json::Value>()
                .map_err(|_| KeresError::internal("the account server returned an invalid reply")),
            Err(ureq::Error::Status(401 | 403, _)) => Err(KeresError::auth_required()),
            Err(ureq::Error::Status(status, _)) => Err(KeresError::internal(format!(
                "workspace request failed ({status})"
            ))),
            Err(_) => Err(KeresError::internal(
                "the account server is unavailable right now",
            )),
        }
    }

    /// Organizations and workspaces the signed-in account can see.
    pub fn tenancy_list(&self) -> Result<serde_json::Value, KeresError> {
        self.tenancy_call("GET", "/v1/orgs", None)
    }

    /// Updates workspace settings (e.g. routing mode, credit budget).
    pub fn tenancy_update_workspace(
        &self,
        org_id: &str,
        workspace_id: &str,
        settings: serde_json::Value,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) || !is_safe_id(workspace_id) {
            return Err(KeresError::invalid_argument(
                "workspace reference is invalid",
            ));
        }
        self.tenancy_call(
            "PATCH",
            &format!(
                "/v1/orgs/{}/workspaces/{}",
                encode(org_id),
                encode(workspace_id)
            ),
            Some(serde_json::json!({ "settings": settings })),
        )
    }

    /// Sets or clears workspace availability (client/execution pause).
    pub fn tenancy_set_availability(
        &self,
        org_id: &str,
        workspace_id: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) || !is_safe_id(workspace_id) {
            return Err(KeresError::invalid_argument(
                "workspace reference is invalid",
            ));
        }
        self.tenancy_call(
            "PUT",
            &format!(
                "/v1/orgs/{}/workspaces/{}/availability",
                encode(org_id),
                encode(workspace_id)
            ),
            Some(body),
        )
    }

    /// Creates a workspace under an organization, subject to its plan limit.
    pub fn tenancy_create_workspace(
        &self,
        org_id: &str,
        name: &str,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) {
            return Err(KeresError::invalid_argument(
                "organization reference is invalid",
            ));
        }
        self.tenancy_call(
            "POST",
            &format!("/v1/orgs/{}/workspaces", encode(org_id)),
            Some(serde_json::json!({ "name": name })),
        )
    }

    /// Renames or archives a workspace.
    pub fn tenancy_update_workspace_info(
        &self,
        org_id: &str,
        workspace_id: &str,
        name: Option<&str>,
        status: Option<&str>,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) || !is_safe_id(workspace_id) {
            return Err(KeresError::invalid_argument(
                "workspace reference is invalid",
            ));
        }
        if let Some(status) = status {
            if status != "active" && status != "paused" && status != "archived" {
                return Err(KeresError::invalid_argument("workspace status is invalid"));
            }
        }
        self.tenancy_call(
            "PATCH",
            &format!(
                "/v1/orgs/{}/workspaces/{}",
                encode(org_id),
                encode(workspace_id)
            ),
            Some(serde_json::json!({ "name": name, "status": status })),
        )
    }

    /// One-time client access keys for a workspace (Agency only server-side).
    pub fn tenancy_client_keys_list(
        &self,
        org_id: &str,
        workspace_id: &str,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) || !is_safe_id(workspace_id) {
            return Err(KeresError::invalid_argument(
                "workspace reference is invalid",
            ));
        }
        self.tenancy_call(
            "GET",
            &format!(
                "/v1/orgs/{}/workspaces/{}/access-keys",
                encode(org_id),
                encode(workspace_id)
            ),
            None,
        )
    }

    pub fn tenancy_client_key_create(
        &self,
        org_id: &str,
        workspace_id: &str,
        label: &str,
        role: &str,
        expires_in_days: u64,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) || !is_safe_id(workspace_id) {
            return Err(KeresError::invalid_argument(
                "workspace reference is invalid",
            ));
        }
        if role != "viewer" && role != "operator" {
            return Err(KeresError::invalid_argument("client role is invalid"));
        }
        self.tenancy_call(
            "POST",
            &format!(
                "/v1/orgs/{}/workspaces/{}/access-keys",
                encode(org_id),
                encode(workspace_id)
            ),
            Some(serde_json::json!({
                "label": label,
                "role": role,
                "expiresInDays": expires_in_days,
            })),
        )
    }

    pub fn tenancy_client_key_revoke(
        &self,
        org_id: &str,
        workspace_id: &str,
        key_id: &str,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) || !is_safe_id(workspace_id) || !is_safe_id(key_id) {
            return Err(KeresError::invalid_argument(
                "client access reference is invalid",
            ));
        }
        self.tenancy_call(
            "DELETE",
            &format!(
                "/v1/orgs/{}/workspaces/{}/access-keys/{}",
                encode(org_id),
                encode(workspace_id),
                encode(key_id)
            ),
            None,
        )
    }

    pub fn tenancy_client_seats_list(
        &self,
        org_id: &str,
        workspace_id: &str,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) || !is_safe_id(workspace_id) {
            return Err(KeresError::invalid_argument(
                "workspace reference is invalid",
            ));
        }
        self.tenancy_call(
            "GET",
            &format!(
                "/v1/orgs/{}/workspaces/{}/seats",
                encode(org_id),
                encode(workspace_id)
            ),
            None,
        )
    }

    pub fn tenancy_client_seat_revoke(
        &self,
        org_id: &str,
        workspace_id: &str,
        seat_id: &str,
    ) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) || !is_safe_id(workspace_id) || !is_safe_id(seat_id) {
            return Err(KeresError::invalid_argument(
                "client seat reference is invalid",
            ));
        }
        self.tenancy_call(
            "DELETE",
            &format!(
                "/v1/orgs/{}/workspaces/{}/seats/{}",
                encode(org_id),
                encode(workspace_id),
                encode(seat_id)
            ),
            None,
        )
    }

    /// Organization credit wallet and recent ledger.
    pub fn tenancy_credits(&self, org_id: &str) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) {
            return Err(KeresError::invalid_argument(
                "organization reference is invalid",
            ));
        }
        self.tenancy_call("GET", &format!("/v1/orgs/{}/credits", encode(org_id)), None)
    }

    /// Public billing catalog (plans + credit top-up + add-on). This is
    /// readable before sign-in or with no backend configured so the pricing
    /// table always renders; checkout and summary remain auth-gated.
    pub fn billing_catalog(&self) -> Result<serde_json::Value, KeresError> {
        self.public_call("GET", "/v1/billing/catalog", None)
    }

    /// Current plan and credit balance for an organization the caller owns.
    pub fn billing_summary(&self, org_id: &str) -> Result<serde_json::Value, KeresError> {
        if !is_safe_id(org_id) {
            return Err(KeresError::invalid_argument(
                "organization reference is invalid",
            ));
        }
        self.tenancy_call("GET", &format!("/v1/orgs/{}/billing", encode(org_id)), None)
    }

    /// Starts a provider checkout for an internal SKU and returns the URL.
    pub fn billing_checkout(
        &self,
        sku: &str,
        quantity: u64,
        org_id: Option<&str>,
    ) -> Result<String, KeresError> {
        if !is_safe_id(sku) {
            return Err(KeresError::invalid_argument("billing SKU is invalid"));
        }
        if let Some(org_id) = org_id {
            if !is_safe_id(org_id) {
                return Err(KeresError::invalid_argument(
                    "organization reference is invalid",
                ));
            }
        }
        let mut body = serde_json::json!({
            "sku": sku,
            "quantity": quantity.clamp(1, 10),
            "origin": "https://app.keresruntime.com",
        });
        if let Some(org_id) = org_id {
            body["orgId"] = serde_json::json!(org_id);
        }
        let response = self.tenancy_call("POST", "/v1/billing/checkout", Some(body))?;
        response
            .get("url")
            .and_then(|value| value.as_str())
            .filter(|url| url.starts_with("https://"))
            .map(str::to_string)
            .ok_or_else(|| KeresError::internal("the billing service returned an invalid checkout"))
    }
}

fn is_safe_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '.' | '_' | '-'))
}

fn encode(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, ':' | '.' | '_' | '-') {
                ch.to_string()
            } else {
                format!("%{:02X}", ch as u32)
            }
        })
        .collect()
}

/// Launch-policy wrapper adding the Camoufox entitlement (ADR-038 D1/D2) in
/// front of the enterprise gate. Installed once per runtime (desktop + CLI)
/// so IPC, CLI, and MCP launches all pass through it: Camoufox needs Pro,
/// unless its runtime is already installed on this machine (grandfathered —
/// local registry state, no network). Every other engine delegates
/// untouched.
pub struct EntitlementLaunchGate {
    inner: crate::enterprise::EnterpriseLaunchGate,
    auth: Arc<AuthManager>,
    engines_usable: Arc<dyn Fn(crate::runtime::model::Engine) -> bool + Send + Sync>,
}

impl EntitlementLaunchGate {
    pub fn wrapping(
        inner: crate::enterprise::EnterpriseLaunchGate,
        auth: Arc<AuthManager>,
        engines_usable: Arc<dyn Fn(crate::runtime::model::Engine) -> bool + Send + Sync>,
    ) -> Self {
        Self {
            inner,
            auth,
            engines_usable,
        }
    }
}

impl crate::enterprise::LaunchPolicy for EntitlementLaunchGate {
    fn check_launch(
        &self,
        profile_id: &str,
        engine: crate::runtime::model::Engine,
    ) -> Result<(), KeresError> {
        // Suspended accounts cannot launch browsers at all (ADR-041): the
        // block covers Free and Pro alike, with the operator's notice.
        // Sign-out and data export stay available — the machine is stopped,
        // never held hostage.
        self.auth.deny_if_suspended()?;
        if engine == crate::runtime::model::Engine::Camoufox {
            self.auth.require_feature_or_grandfathered(
                Feature::Camoufox,
                (self.engines_usable)(engine),
            )?;
        }
        self.inner.check_launch(profile_id, engine)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::provider::SignInComplete;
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
        let link = manager
            .begin_sign_in(Some("user@example.test".to_string()))
            .unwrap();
        assert!(manager.poll_sign_in(&link.link_id).unwrap());
    }

    #[test]
    fn an_active_session_never_expires_under_the_user() {
        // The friction this fixes: a long-time user came back to a "sign in
        // again" wall 30 days after their FIRST sign-in, even though they
        // had used Keres every day. A successful revalidation must roll the
        // window forward.
        let dir = tempfile::tempdir().unwrap();
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let provider = Arc::new(MockAuthProvider::with_plan(Plan::Pro));
        let clock = Arc::new(std::sync::atomic::AtomicU64::new(1_000_000));
        let now = {
            let clock = Arc::clone(&clock);
            move || clock.load(std::sync::atomic::Ordering::SeqCst)
        };
        let manager = AuthManager::with_clock(
            dir.path().to_path_buf(),
            credentials,
            provider,
            Arc::new(now),
        );
        sign_in(&manager);
        let first = manager
            .store
            .load_account()
            .unwrap()
            .unwrap()
            .1
            .refresh_expires_at_ms;

        // Ten days later the user comes back and the app revalidates.
        clock.store(
            1_000_000 + 10 * 24 * 60 * 60 * 1000,
            std::sync::atomic::Ordering::SeqCst,
        );
        manager
            .refresh_entitlements()
            .expect("entitlements refresh");
        let rolled = manager
            .store
            .load_account()
            .unwrap()
            .unwrap()
            .1
            .refresh_expires_at_ms;
        assert!(
            rolled > first,
            "the session window must move forward (was {first}, now {rolled})"
        );
    }

    #[test]
    fn an_expired_session_is_never_resurrected() {
        let dir = tempfile::tempdir().unwrap();
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let provider = Arc::new(MockAuthProvider::with_plan(Plan::Pro));
        let clock = Arc::new(std::sync::atomic::AtomicU64::new(1_000_000));
        let now = {
            let clock = Arc::clone(&clock);
            move || clock.load(std::sync::atomic::Ordering::SeqCst)
        };
        let manager = AuthManager::with_clock(
            dir.path().to_path_buf(),
            credentials,
            provider,
            Arc::new(now),
        );
        sign_in(&manager);
        // Forty days later: the window is gone.
        let much_later = 1_000_000 + 40 * 24 * 60 * 60 * 1000;
        clock.store(much_later, std::sync::atomic::Ordering::SeqCst);
        manager.extend_session(much_later);
        let session = manager.store.load_account().unwrap().unwrap().1;
        assert!(
            !session.is_refresh_valid(much_later),
            "an expired session must stay expired"
        );
    }

    /// Spy provider: behaves like the mock but records session handoffs.
    struct NotingProvider {
        inner: MockAuthProvider,
        noted: Mutex<Option<(Option<String>, String, u64)>>,
    }

    impl AuthProvider for NotingProvider {
        fn name(&self) -> &'static str {
            "noting-mock"
        }
        fn begin_sign_in(
            &self,
            device_id: &str,
            email: Option<&str>,
            now_ms: u64,
            info: &DeviceInfo,
        ) -> Result<PendingLink, KeresError> {
            self.inner.begin_sign_in(device_id, email, now_ms, info)
        }
        fn poll_link(
            &self,
            link_id: &str,
            now_ms: u64,
        ) -> Result<Option<SignInComplete>, KeresError> {
            self.inner.poll_link(link_id, now_ms)
        }
        fn fetch_entitlements(
            &self,
            account_id: &str,
            device_id: &str,
            now_ms: u64,
        ) -> Result<Entitlement, KeresError> {
            self.inner.fetch_entitlements(account_id, device_id, now_ms)
        }
        fn revoke(&self, account_id: &str, device_id: &str) -> Result<(), KeresError> {
            self.inner.revoke(account_id, device_id)
        }
        fn note_sign_in(&self, access: Option<&str>, refresh: &str, access_expires_at_ms: u64) {
            *self.noted.lock().unwrap() = Some((
                access.map(str::to_string),
                refresh.to_string(),
                access_expires_at_ms,
            ));
            self.inner
                .note_sign_in(access, refresh, access_expires_at_ms);
        }
    }

    #[test]
    fn restart_rehydrates_session_from_keyring() {
        let dir = tempfile::tempdir().unwrap();
        let credentials: Arc<dyn CredentialStore> = Arc::new(InMemoryCredentialStore::new());
        let now: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(|| 1_000_000u64);
        // First boot: sign in (account on disk, refresh token in keyring).
        let first = AuthManager::with_clock(
            dir.path().to_path_buf(),
            Arc::clone(&credentials),
            Arc::new(MockAuthProvider::new()),
            Arc::clone(&now),
        );
        sign_in(&first);
        assert!(first.is_signed_in());
        // Second boot (restart): provider memory is empty; disk still says
        // signed in, and hydration must restore the live session.
        let spy = Arc::new(NotingProvider {
            inner: MockAuthProvider::new(),
            noted: Mutex::new(None),
        });
        let second = AuthManager::with_clock(
            dir.path().to_path_buf(),
            Arc::clone(&credentials),
            spy.clone(),
            Arc::clone(&now),
        );
        assert!(second.is_signed_in());
        second.hydrate_session();
        let (access, refresh, expires) = spy
            .noted
            .lock()
            .unwrap()
            .clone()
            .expect("rehydration must hand the keyring token to the provider");
        assert!(access.is_none());
        assert!(!refresh.is_empty());
        assert_eq!(expires, 0);
    }

    #[test]
    fn no_stored_account_means_no_hydration() {
        let dir = tempfile::tempdir().unwrap();
        let credentials: Arc<dyn CredentialStore> = Arc::new(InMemoryCredentialStore::new());
        let now: Arc<dyn Fn() -> u64 + Send + Sync> = Arc::new(|| 1_000_000u64);
        let spy = Arc::new(NotingProvider {
            inner: MockAuthProvider::new(),
            noted: Mutex::new(None),
        });
        let manager =
            AuthManager::with_clock(dir.path().to_path_buf(), credentials, spy.clone(), now);
        manager.hydrate_session();
        assert!(spy.noted.lock().unwrap().is_none());
    }

    /// Spy provider: records checkout binding + replays a canned claim.
    struct CheckoutSpy {
        inner: MockAuthProvider,
        checkout_seen: Mutex<Option<(String, String, String)>>,
        claim_result: ClaimOutcome,
    }

    impl AuthProvider for CheckoutSpy {
        fn name(&self) -> &'static str {
            "checkout-spy"
        }
        fn begin_sign_in(
            &self,
            device_id: &str,
            email: Option<&str>,
            now_ms: u64,
            info: &DeviceInfo,
        ) -> Result<PendingLink, KeresError> {
            self.inner.begin_sign_in(device_id, email, now_ms, info)
        }
        fn poll_link(
            &self,
            link_id: &str,
            now_ms: u64,
        ) -> Result<Option<SignInComplete>, KeresError> {
            self.inner.poll_link(link_id, now_ms)
        }
        fn fetch_entitlements(
            &self,
            account_id: &str,
            device_id: &str,
            now_ms: u64,
        ) -> Result<Entitlement, KeresError> {
            self.inner.fetch_entitlements(account_id, device_id, now_ms)
        }
        fn revoke(&self, account_id: &str, device_id: &str) -> Result<(), KeresError> {
            self.inner.revoke(account_id, device_id)
        }
        fn checkout_url(
            &self,
            account_id: &str,
            device_id: &str,
            install_id: &str,
            _now_ms: u64,
        ) -> Result<String, KeresError> {
            *self.checkout_seen.lock().unwrap() = Some((
                account_id.to_string(),
                device_id.to_string(),
                install_id.to_string(),
            ));
            Ok("https://checkout.test/buy".to_string())
        }
        fn claim_purchase(
            &self,
            _account_id: &str,
            _device_id: &str,
        ) -> Result<ClaimOutcome, KeresError> {
            Ok(self.claim_result.clone())
        }
    }

    fn checkout_manager(claim: ClaimOutcome) -> (tempfile::TempDir, AuthManager, Arc<CheckoutSpy>) {
        let dir = tempfile::tempdir().unwrap();
        let credentials: Arc<dyn CredentialStore> = Arc::new(InMemoryCredentialStore::new());
        let spy = Arc::new(CheckoutSpy {
            inner: MockAuthProvider::new(),
            checkout_seen: Mutex::new(None),
            claim_result: claim,
        });
        let now = Arc::new(|| 1_000_000u64);
        let manager =
            AuthManager::with_clock(dir.path().to_path_buf(), credentials, spy.clone(), now);
        (dir, manager, spy)
    }

    #[test]
    fn checkout_binds_buying_device_and_install() {
        let (_tmp, manager, spy) = checkout_manager(ClaimOutcome::inactive("NOT_PRO"));
        sign_in(&manager);
        let url = manager.checkout().unwrap();
        assert_eq!(url, "https://checkout.test/buy");
        let (account, device, install) = spy
            .checkout_seen
            .lock()
            .unwrap()
            .clone()
            .expect("checkout must carry the buying machine");
        assert!(!account.is_empty());
        assert!(device.starts_with("dev_"), "unexpected device {device}");
        assert!(
            install.starts_with("install_"),
            "unexpected install {install}"
        );
    }

    #[test]
    fn claim_purchase_returns_the_server_verdict() {
        let (_tmp, manager, _spy) = checkout_manager(ClaimOutcome::activated());
        sign_in(&manager);
        let outcome = manager.claim_purchase().unwrap();
        assert!(outcome.activated);
        assert_eq!(outcome.code, "ACTIVATED");
    }

    #[test]
    fn claim_purchase_requires_sign_in() {
        let (_tmp, manager, _spy) = checkout_manager(ClaimOutcome::activated());
        assert_eq!(manager.claim_purchase().unwrap_err().code, "AUTH_REQUIRED");
        assert_eq!(manager.checkout().unwrap_err().code, "AUTH_REQUIRED");
    }

    #[test]
    fn signed_out_machine_is_free_with_cap() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        let status = manager.status();
        assert!(!status.signed_in);
        assert_eq!(status.plan, "free");
        assert_eq!(status.profile_cap, Some(GUEST_PROFILE_CAP));
        // Guest is 2 profiles / 1 install; Free accounts get 3 / 2.
        assert_eq!(GUEST_PROFILE_CAP, 2);
        assert_eq!(FREE_PROFILE_CAP, 3);
        assert!(manager.check_profile_create(1).is_ok());
        assert!(manager.check_profile_create(2).is_err());
        assert_eq!(
            manager.check_profile_create(3).unwrap_err().code,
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

    /// ADR-038 D1: the CLI is free — signed in or not. The gate stays
    /// structurally in place and now passes for Free.
    #[test]
    fn free_cli_passes_and_reports_available() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        assert!(manager.require_feature(Feature::Cli).is_ok());
        assert!(manager.status().cli_available);
        sign_in(&manager);
        assert!(manager.require_feature(Feature::Cli).is_ok());
        assert!(manager.status().cli_available);
    }

    /// ADR-038 D1: app integrations and Camoufox are Pro-only.
    #[test]
    fn new_pro_features_require_pro() {
        assert_eq!(
            Feature::from_key("integrations"),
            Some(Feature::Integrations)
        );
        assert_eq!(Feature::from_key("camoufox"), Some(Feature::Camoufox));
        assert_eq!(Feature::Integrations.display_name(), "app integrations");
        assert_eq!(
            Feature::Camoufox.display_name(),
            "the Camoufox hardened browser"
        );

        let (_tmp, free) = manager_with_plan(Plan::Free);
        sign_in(&free);
        for feature in [Feature::Integrations, Feature::Camoufox] {
            let error = free.require_feature(feature).unwrap_err();
            assert_eq!(error.code, "ENTITLEMENT_REQUIRED");
            assert!(error.message.contains("Keres Pro"));
        }

        let (_tmp, pro) = manager_with_plan(Plan::Pro);
        sign_in(&pro);
        assert!(pro.require_feature(Feature::Integrations).is_ok());
        assert!(pro.require_feature(Feature::Camoufox).is_ok());
    }

    /// ADR-038 D2: pre-existing usage keeps working without Pro; everything
    /// new requires it.
    #[test]
    fn grandfathered_use_passes_without_pro() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        sign_in(&manager);
        assert!(manager
            .require_feature_or_grandfathered(Feature::Integrations, true)
            .is_ok());
        assert!(manager
            .require_feature_or_grandfathered(Feature::Sync, true)
            .is_ok());
        let error = manager
            .require_feature_or_grandfathered(Feature::Integrations, false)
            .unwrap_err();
        assert_eq!(error.code, "ENTITLEMENT_REQUIRED");
    }

    /// ADR-039: the free trial meters RUNS (10/month), then refuses with
    /// quota copy. Enrollment happens at connect; running consumes.
    #[test]
    fn trial_meter_allows_ten_runs_then_refuses() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        sign_in(&manager);
        manager.integrations_trial_enroll().unwrap();
        for _ in 0..INTEGRATIONS_TRIAL_RUNS_PER_MONTH {
            assert!(manager.integrations_run_allowed(true).is_ok());
        }
        let error = manager.integrations_run_allowed(true).unwrap_err();
        assert_eq!(error.code, "ENTITLEMENT_REQUIRED");
        assert!(error.message.contains("trial"), "{}", error.message);
        assert!(error.message.contains("Keres Pro"), "{}", error.message);
        let status = manager.integrations_trial_status(true);
        assert!(matches!(status.state, TrialState::Trial));
        assert_eq!(status.used, INTEGRATIONS_TRIAL_RUNS_PER_MONTH);
        assert_eq!(status.quota, INTEGRATIONS_TRIAL_RUNS_PER_MONTH);
    }

    /// ADR-039: a new calendar month resets the meter, not the enrollment.
    #[test]
    fn trial_resets_each_calendar_month() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        sign_in(&manager);
        manager
            .store
            .save_trial(&TrialDoc {
                schema_version: AUTH_SCHEMA_VERSION,
                month: "2000-01".to_string(),
                used: INTEGRATIONS_TRIAL_RUNS_PER_MONTH,
            })
            .unwrap();
        assert!(manager.integrations_run_allowed(true).is_ok());
        let status = manager.integrations_trial_status(true);
        assert!(matches!(status.state, TrialState::Trial));
        assert_eq!(status.used, 1);
    }

    /// ADR-039: pre-existing setups (key saved, never enrolled) never count
    /// and never enroll — running must not create a trial doc.
    #[test]
    fn grandfathered_setups_never_enroll_or_count() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        sign_in(&manager);
        for _ in 0..INTEGRATIONS_TRIAL_RUNS_PER_MONTH + 2 {
            assert!(manager.integrations_run_allowed(true).is_ok());
        }
        assert!(manager.store.load_trial().unwrap().is_none());
        assert!(matches!(
            manager.integrations_trial_status(true).state,
            TrialState::Grandfathered
        ));
    }

    /// ADR-039: Pro never counts and never enrolls.
    #[test]
    fn pro_never_counts() {
        let (_tmp, manager) = manager_with_plan(Plan::Pro);
        sign_in(&manager);
        for _ in 0..INTEGRATIONS_TRIAL_RUNS_PER_MONTH + 1 {
            assert!(manager.integrations_run_allowed(true).is_ok());
        }
        assert!(manager.store.load_trial().unwrap().is_none());
        assert!(matches!(
            manager.integrations_trial_status(true).state,
            TrialState::Pro
        ));
    }

    /// ADR-039: keyless calls pass through to the key error ("not
    /// connected" beats "needs Pro") and burn nothing.
    #[test]
    fn keyless_calls_pass_through_unmetered() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        sign_in(&manager);
        assert!(manager.integrations_run_allowed(false).is_ok());
        assert!(manager.store.load_trial().unwrap().is_none());
        assert!(matches!(
            manager.integrations_trial_status(false).state,
            TrialState::Unenrolled
        ));
    }

    /// ADR-038 D2: the launch wrapper gates Camoufox only — every other
    /// engine delegates untouched, and an installed runtime grandfathers.
    #[test]
    fn launch_gate_adds_only_the_camoufox_entitlement() {
        use crate::enterprise::model::{EnterpriseState, ResourceRegistry};
        use crate::enterprise::policy::PolicyDocument;
        use crate::enterprise::store::EnterpriseStore;
        use crate::enterprise::EnterpriseManager;
        use crate::runtime::model::Engine;

        let dir = tempfile::tempdir().unwrap();
        let enterprise = Arc::new(EnterpriseManager::in_memory(
            {
                let mut state = EnterpriseState::default();
                state.ensure_personal_bootstrap(1);
                state
            },
            ResourceRegistry::default(),
            PolicyDocument::current(),
            EnterpriseStore::new(dir.path()),
        ));
        let (_tmp, auth) = manager_with_plan(Plan::Free);
        let gate = EntitlementLaunchGate::wrapping(
            crate::enterprise::EnterpriseLaunchGate {
                enterprise: Arc::clone(&enterprise),
                active_runtimes: Arc::new(|| 0),
            },
            Arc::new(auth),
            Arc::new(|_| false),
        );
        use crate::enterprise::LaunchPolicy;
        // Untouched engines pass straight through.
        assert!(gate.check_launch("p", Engine::Chromium).is_ok());
        assert!(gate.check_launch("p", Engine::Gecko).is_ok());
        // Camoufox without Pro and nothing installed: entitlement denial.
        let error = gate.check_launch("p", Engine::Camoufox).unwrap_err();
        assert_eq!(error.code, "ENTITLEMENT_REQUIRED");
        assert!(error.message.contains("Keres Pro"));
        // Same machine with the runtime installed: the wrapper passes and
        // the enterprise gate decides (personal default allows).
        let (_tmp2, free_auth) = manager_with_plan(Plan::Free);
        let gate = EntitlementLaunchGate::wrapping(
            crate::enterprise::EnterpriseLaunchGate {
                enterprise: Arc::clone(&enterprise),
                active_runtimes: Arc::new(|| 0),
            },
            Arc::new(free_auth),
            Arc::new(|engine| engine == Engine::Camoufox),
        );
        assert!(gate.check_launch("p", Engine::Camoufox).is_ok());
    }

    #[test]
    fn free_device_limit_enforced_at_two() {
        let (tmp, _) = manager_with_plan(Plan::Free);
        // Simulate 2 active foreign devices + local sign-in attempt.
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let provider = Arc::new(MockAuthProvider::new());
        let now = Arc::new(|| 1_000_000u64);
        let manager = AuthManager::with_clock(tmp.path().to_path_buf(), credentials, provider, now);
        let local = manager.local_device_id().unwrap();
        let mut devices = Vec::new();
        for i in 0..FREE_DEVICE_CAP {
            devices.push(Device {
                device_id: format!("foreign_{i}"),
                name: "other".to_string(),
                platform: "x".to_string(),
                registered_at_ms: 1,
                last_seen_ms: 1,
                revoked: false,
                clients_seen: vec!["desktop".to_string()],
                pending: false,
                last_country: String::new(),
            });
        }
        manager.store.save_devices(&local, &devices).unwrap();
        let link = manager
            .begin_sign_in(Some("user@example.test".to_string()))
            .unwrap();
        let error = manager.poll_sign_in(&link.link_id).unwrap_err();
        assert_eq!(error.code, "AUTH_DEVICE_ISSUE");
        assert!(error.message.contains("Free covers 2 devices"));
    }

    #[test]
    fn pro_has_no_device_cap() {
        let (tmp, _) = manager_with_plan(Plan::Pro);
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let provider = Arc::new(MockAuthProvider::with_plan(Plan::Pro));
        let now = Arc::new(|| 1_000_000u64);
        let manager = AuthManager::with_clock(tmp.path().to_path_buf(), credentials, provider, now);
        let local = manager.local_device_id().unwrap();
        // Far past any Free allowance: Pro still registers.
        let devices: Vec<Device> = (0..10)
            .map(|i| Device {
                device_id: format!("foreign_{i}"),
                name: "other".to_string(),
                platform: "x".to_string(),
                registered_at_ms: 1,
                last_seen_ms: 1,
                revoked: false,
                clients_seen: vec!["desktop".to_string()],
                pending: false,
                last_country: String::new(),
            })
            .collect();
        manager.store.save_devices(&local, &devices).unwrap();
        let link = manager
            .begin_sign_in(Some("user@example.test".to_string()))
            .unwrap();
        assert!(manager.poll_sign_in(&link.link_id).unwrap());
    }

    #[test]
    fn cli_sign_in_is_attributed_to_the_device() {
        let (tmp, _) = manager_with_plan(Plan::Free);
        let credentials = Arc::new(InMemoryCredentialStore::new());
        let provider = Arc::new(MockAuthProvider::new());
        let now = Arc::new(|| 1_000_000u64);
        let manager = AuthManager::with_clock(tmp.path().to_path_buf(), credentials, provider, now)
            .with_client_tag("cli");
        sign_in_via(&manager);
        let devices = manager.devices().unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].clients_seen, vec!["cli".to_string()]);
        // A later desktop sign-in on the same machine accumulates, and the
        // machine still counts as one device.
        let second = AuthManager::with_clock(
            tmp.path().to_path_buf(),
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(MockAuthProvider::new()),
            Arc::new(|| 1_000_001u64),
        );
        sign_in_via(&second);
        let devices = second.devices().unwrap();
        assert_eq!(devices.len(), 1);
        assert_eq!(
            devices[0].clients_seen,
            vec!["cli".to_string(), "desktop".to_string()]
        );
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
    fn second_device_is_active_immediately_on_email_proof() {
        // One shared backend, two machines, one account email. Email proof
        // is the trust root (ADR-040 D8): the second machine gets full Pro
        // value with no approval step, and no banner ever appears.
        let mock = Arc::new(MockAuthProvider::with_plan(Plan::Pro));
        let now = Arc::new(|| 1_000_000u64);
        let tmp_owner = tempfile::tempdir().unwrap();
        let owner = AuthManager::with_clock(
            tmp_owner.path().to_path_buf(),
            Arc::new(InMemoryCredentialStore::new()),
            mock.clone(),
            now.clone(),
        );
        sign_in_via(&owner);
        assert!(owner.status().signed_in);
        assert!(!owner.status().approval_required);

        let tmp_second = tempfile::tempdir().unwrap();
        let second = AuthManager::with_clock(
            tmp_second.path().to_path_buf(),
            Arc::new(InMemoryCredentialStore::new()),
            mock.clone(),
            now.clone(),
        );
        sign_in_via(&second);
        assert!(second.status().signed_in);
        assert!(!second.status().approval_required);
        // Full Pro lease immediately: Pro gates pass on the second machine.
        assert!(second.require_feature(Feature::Camoufox).is_ok());

        // Both machines see each other, both active.
        let rows = owner.refresh_devices().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|d| !d.pending));
    }

    /// Stub provider: healthy mock underneath, suspended account on top.
    struct SuspendedProvider {
        inner: MockAuthProvider,
    }

    impl AuthProvider for SuspendedProvider {
        fn name(&self) -> &'static str {
            "suspended-mock"
        }
        fn begin_sign_in(
            &self,
            device_id: &str,
            email: Option<&str>,
            now_ms: u64,
            info: &DeviceInfo,
        ) -> Result<PendingLink, KeresError> {
            self.inner.begin_sign_in(device_id, email, now_ms, info)
        }
        fn poll_link(
            &self,
            link_id: &str,
            now_ms: u64,
        ) -> Result<Option<SignInComplete>, KeresError> {
            self.inner.poll_link(link_id, now_ms)
        }
        fn fetch_entitlements(
            &self,
            _account_id: &str,
            _device_id: &str,
            _now_ms: u64,
        ) -> Result<Entitlement, KeresError> {
            Err(KeresError::auth_account_suspended())
        }
        fn revoke(&self, account_id: &str, device_id: &str) -> Result<(), KeresError> {
            self.inner.revoke(account_id, device_id)
        }
    }

    #[test]
    fn suspended_account_downgrades_cache_and_flags_status() {
        let tmp = tempfile::tempdir().unwrap();
        let now = Arc::new(|| 1_000_000u64);
        let manager = AuthManager::with_clock(
            tmp.path().to_path_buf(),
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(SuspendedProvider {
                inner: MockAuthProvider::with_plan(Plan::Pro),
            }),
            now,
        );
        // Sign-in succeeds (identity works); the lease is already Free.
        sign_in_via(&manager);
        assert!(manager.status().signed_in);
        // A refresh hits the suspension: structured error out, Free cache
        // in (a suspended Pro snapshot must not survive offline), flag set.
        let error = manager.refresh_entitlements().unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        let status = manager.status();
        assert!(status.suspended);
        assert_eq!(status.plan, "free");
        assert!(manager.require_feature(Feature::Camoufox).is_err());
    }

    #[test]
    fn install_suspension_blocks_signed_out_machine_and_surfaces_status() {
        // ADR-041 D2e: the resale/abuse case is an install-origin ban on a
        // machine with NO signed-in account. Status must still surface it
        // (the overlay and banner key off status — otherwise the app looks
        // untouched) and every seam must deny, including free features.
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        assert!(!manager.status().signed_in);
        assert!(!manager.status().suspended);
        manager
            .store
            .save_suspended(true, "Nope.", "install")
            .unwrap();
        let status = manager.status();
        assert!(status.suspended);
        assert_eq!(status.suspended_message.as_deref(), Some("Nope."));
        let error = manager.deny_if_suspended().unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        assert!(error.message.contains("Nope."));
        // Even a free-tier feature denies: suspension binds the machine.
        let error = manager.require_feature(Feature::Cli).unwrap_err();
        assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        // Clearing lifts everything without sign-in.
        manager.store.save_suspended(false, "", "").unwrap();
        assert!(!manager.status().suspended);
        assert!(manager.deny_if_suspended().is_ok());
        assert!(manager.require_feature(Feature::Cli).is_ok());
    }

    #[test]
    fn device_descriptors_carry_the_install_id_for_claim() {
        // ADR-041 D2f: registration and sign-in report the anonymous
        // install id so the backend can claim the install row to the
        // account — the link paid restore depends on. Stable per machine.
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        let info = manager.device_info();
        assert!(info.install_id.starts_with("install_"));
        assert_eq!(manager.device_info().install_id, info.install_id);
    }

    #[test]
    fn sign_in_reports_descriptors_including_app_version() {
        // The operator console measures upgrade adoption per machine: every
        // sign-in delivers the compiled build version alongside descriptors.
        let mock = Arc::new(MockAuthProvider::with_plan(Plan::Free));
        let tmp = tempfile::tempdir().unwrap();
        let manager = AuthManager::with_clock(
            tmp.path().to_path_buf(),
            Arc::new(InMemoryCredentialStore::new()),
            mock.clone(),
            Arc::new(|| 1_000_000u64),
        )
        .with_client_tag("cli");
        sign_in_via(&manager);
        let report = mock.last_report().expect("sync_device reports on sign-in");
        assert_eq!(report.client, "cli");
        assert_eq!(report.app_version, env!("CARGO_PKG_VERSION"));
        assert!(!report.name.is_empty());
    }

    #[test]
    fn install_id_is_stable_and_always_reported() {
        let (tmp, manager) = manager_with_plan(Plan::Free);
        // Generated once...
        let first = manager.store.load_install().unwrap();
        assert!(first.install_id.starts_with("install_"));
        // ...stable across loads; reporting is always on (owner decision —
        // there is no opt-out flag anywhere in this file anymore).
        let second = manager.store.load_install().unwrap();
        assert_eq!(first.install_id, second.install_id);
        let _ = tmp;
    }

    #[test]
    fn heartbeat_is_a_silent_noop_without_a_backend() {
        // Mock provider exposes no telemetry endpoint: nothing to call,
        // nothing fails, no beat stamped.
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        manager.report_install_heartbeat();
        assert_eq!(manager.store.load_install().unwrap().last_beat_ms, 0);
    }

    #[test]
    fn heartbeat_gate_collapses_bursts() {
        // Never reported: due as soon as a full interval could have passed.
        assert!(AuthManager::heartbeat_due(0, HEARTBEAT_EVERY_MS));
        assert!(AuthManager::heartbeat_due(
            1_000,
            1_000 + HEARTBEAT_EVERY_MS
        ));
        // Fresh beats and clock skew never storm.
        assert!(!AuthManager::heartbeat_due(
            1_000,
            1_000 + HEARTBEAT_EVERY_MS - 1
        ));
        assert!(!AuthManager::heartbeat_due(9_999_999, 1_000));
        // Fresh launches bypass the gate (restart must pick up enforcement
        // state immediately); everything else obeys it.
        assert!(AuthManager::should_beat(9_999_999, 1_000, true));
        assert!(!AuthManager::should_beat(9_999_999, 1_000, false));
        assert!(AuthManager::should_beat(0, HEARTBEAT_EVERY_MS, false));
    }

    #[test]
    fn telemetry_standing_applies_exactly() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        // Suspended installs block with the operator's message...
        manager.apply_telemetry_standing(true, "Upgrade to Pro.");
        assert_eq!(
            manager.suspension(),
            (true, "Upgrade to Pro.".to_string(), "install".to_string())
        );
        assert!(manager.require_feature(Feature::Cli).is_err());
        // ...a clear beat lifts install-origin flags...
        manager.apply_telemetry_standing(false, "");
        assert!(!manager.suspension().0);
        // ...but never touches account-origin flags.
        manager
            .store
            .save_suspended(true, "operator", "account")
            .unwrap();
        manager.apply_telemetry_standing(false, "");
        assert!(manager.suspension().0);
    }

    #[test]
    fn install_telemetry_exposes_matchable_identity() {
        let (_tmp, manager) = manager_with_plan(Plan::Free);
        let (id, beat) = manager.install_telemetry();
        assert!(id.starts_with("install_"));
        assert_eq!(beat, 0);
    }

    #[test]
    fn suspended_mode_denies_everything_with_the_notice() {
        use crate::enterprise::model::{EnterpriseState, ResourceRegistry};
        use crate::enterprise::policy::PolicyDocument;
        use crate::enterprise::store::EnterpriseStore;
        use crate::enterprise::EnterpriseManager;
        use crate::enterprise::LaunchPolicy;
        use crate::runtime::model::Engine;

        let tmp = tempfile::tempdir().unwrap();
        let now = Arc::new(|| 1_000_000u64);
        let auth = Arc::new(AuthManager::with_clock(
            tmp.path().to_path_buf(),
            Arc::new(InMemoryCredentialStore::new()),
            Arc::new(SuspendedProvider {
                inner: MockAuthProvider::with_plan(Plan::Pro),
            }),
            now,
        ));
        sign_in_via(&auth);
        // Suspension lands on refresh: cache downgrades, flag sets.
        assert_eq!(
            auth.refresh_entitlements().unwrap_err().code,
            "ACCOUNT_SUSPENDED"
        );
        // Even free features deny — a blocked account cannot act in-app.
        let denied = auth.require_feature(Feature::Cli).unwrap_err();
        assert_eq!(denied.code, "ACCOUNT_SUSPENDED");
        // Browser launch denies on every engine, not just Camoufox.
        let dir = tempfile::tempdir().unwrap();
        let enterprise = Arc::new(EnterpriseManager::in_memory(
            {
                let mut state = EnterpriseState::default();
                state.ensure_personal_bootstrap(1);
                state
            },
            ResourceRegistry::default(),
            PolicyDocument::current(),
            EnterpriseStore::new(dir.path()),
        ));
        let gate = EntitlementLaunchGate::wrapping(
            crate::enterprise::EnterpriseLaunchGate {
                enterprise: Arc::clone(&enterprise),
                active_runtimes: Arc::new(|| 0),
            },
            Arc::clone(&auth),
            Arc::new(|_| true),
        );
        for engine in [Engine::Chromium, Engine::Gecko, Engine::Camoufox] {
            let error = gate.check_launch("p", engine).unwrap_err();
            assert_eq!(error.code, "ACCOUNT_SUSPENDED");
        }
    }

    #[test]
    fn denied_device_is_cut_off_locally() {
        let mock = Arc::new(MockAuthProvider::with_plan(Plan::Pro));
        let now = Arc::new(|| 1_000_000u64);
        let tmp_owner = tempfile::tempdir().unwrap();
        let owner = AuthManager::with_clock(
            tmp_owner.path().to_path_buf(),
            Arc::new(InMemoryCredentialStore::new()),
            mock.clone(),
            now.clone(),
        );
        sign_in_via(&owner);
        let tmp_buyer = tempfile::tempdir().unwrap();
        let buyer = AuthManager::with_clock(
            tmp_buyer.path().to_path_buf(),
            Arc::new(InMemoryCredentialStore::new()),
            mock.clone(),
            now.clone(),
        );
        sign_in_via(&buyer);
        let stranger = owner.refresh_devices().unwrap();
        let target = stranger
            .iter()
            .find(|d| !d.is_this_device)
            .unwrap()
            .device_id
            .clone();
        owner.approve_device(&target, false).unwrap();
        // Deny propagates as revocation on next sync; refresh surfaces the
        // structured denial instead of a generic failure.
        buyer.refresh_devices().unwrap();
        let row = buyer.devices().unwrap()[0].clone();
        assert!(row.revoked);
        let error = buyer.refresh_entitlements().unwrap_err();
        assert_eq!(error.code, "AUTH_DEVICE_REVOKED");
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
        let link = manager
            .begin_sign_in(Some("user@example.test".to_string()))
            .unwrap();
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
        let link = manager
            .begin_sign_in(Some("user@example.test".to_string()))
            .unwrap();
        manager
            .set_backend_url(Some("https://backend.example.test".to_string()))
            .unwrap();
        // The old mock link belongs to the previous server: unknown now.
        let error = manager.poll_sign_in(&link.link_id).unwrap_err();
        assert_eq!(error.code, "IPC_INVALID_ARGUMENT");
    }
}

#[cfg(test)]
mod managed_status_tests {
    use super::managed_status_message;

    #[test]
    fn managed_status_messages_are_safe_and_actionable() {
        assert_eq!(
            managed_status_message(503),
            "Managed AI is not configured on this server yet."
        );
        assert_eq!(
            managed_status_message(402),
            "Managed AI credits are exhausted for this workspace."
        );
        assert_eq!(
            managed_status_message(429),
            "Managed AI is busy right now. Try again shortly."
        );
        assert!(!managed_status_message(500).contains("deepseek"));
        assert!(!managed_status_message(500).contains("openrouter"));
    }
}
