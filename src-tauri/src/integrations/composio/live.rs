//! Live Composio smoke (Stage 25).
//!
//! Env-gated like the agent/task live suites: set
//! `KERES_TEST_COMPOSIO_LIVE=1` to run the REAL read-only boundary against
//! Composio with the key already saved in the app (OS keyring — the exact
//! credential the production path resolves, never pasted anywhere here).
//!
//! ```text
//! keyring → ComposioManager → HttpComposioClient → backend.composio.dev
//! ```
//!
//! Mostly read-only: status probe, account list, toolkit catalog, tool
//! search, auth-config discovery. A separate `connect_roundtrip` test
//! exercises link creation + deletion (net-zero clutter) because the
//! connect path is exactly what users hit. Write execution is NEVER smoked
//! live — it would act in the user's real external services; the single
//! exception is `gmail_read_executes`, a side-effect-free inbox READ the
//! user explicitly asked to verify end-to-end (it exercises the exact
//! manager path the recorder's "AI decides" step calls). Output is
//! redacted to counts, slugs, truncated ids, and statuses; message content
//! and key material never print.

/// Truncates identifiers for logs: enough to correlate, useless to replay.
fn short(id: &str) -> String {
    let head: String = id.chars().take(6).collect();
    format!("{head}…")
}

/// Read-only execution proof: runs GMAIL_FETCH_EMAILS (no required args,
/// no side effects — a pure inbox read) through the exact manager path the
/// recorder's "AI decides" step uses. Asserts success; prints only the
/// outcome and the response's top-level shape (key names, byte size) —
/// never message content, which is the user's private mail.
#[test]
fn live_composio_gmail_read_executes() {
    if std::env::var_os("KERES_TEST_COMPOSIO_LIVE").is_none() {
        eprintln!("skipping: set KERES_TEST_COMPOSIO_LIVE=1");
        return;
    }
    let manager = live_manager();
    assert!(
        manager.has_api_key(),
        "no Composio API key in the OS keyring — save one in Settings → Integrations first"
    );
    let usable_gmail = manager
        .list_accounts()
        .expect("list connected accounts")
        .into_iter()
        .any(|account| account.toolkit == "gmail" && account.is_usable());
    assert!(
        usable_gmail,
        "no usable Gmail account — reconnect Gmail in Settings → Integrations, then re-run"
    );
    let request = super::model::ExecuteRequest {
        tool_slug: "GMAIL_FETCH_EMAILS".to_string(),
        arguments: serde_json::json!({}),
        connected_account_id: None,
    };
    let result = manager.execute(&request).expect("execute gmail fetch");
    assert!(
        result.successful,
        "gmail fetch failed: {}",
        result.error.unwrap_or_else(|| "unknown error".to_string())
    );
    let raw = serde_json::to_string(&result.data).unwrap_or_default();
    let keys = result
        .data
        .as_object()
        .map(|obj| obj.keys().take(10).cloned().collect::<Vec<_>>().join(","))
        .unwrap_or_else(|| "-".to_string());
    eprintln!(
        "[live] gmail fetch ok: bytes={} top_keys={}",
        raw.len(),
        keys
    );
}

use std::sync::Arc;

use super::client::HttpComposioClient;
use super::manager::ComposioManager;
use super::model::AccountStatus;
use crate::network::credential_store::{CredentialStore, KeyringCredentialStore};

fn live_manager() -> ComposioManager {
    ComposioManager::new(
        Arc::new(KeyringCredentialStore) as Arc<dyn CredentialStore>,
        Arc::new(HttpComposioClient::new(super::client::DEFAULT_BASE_URL)),
    )
}

#[test]
fn live_composio_read_boundary() {
    if std::env::var_os("KERES_TEST_COMPOSIO_LIVE").is_none() {
        eprintln!(
            "skipping: set KERES_TEST_COMPOSIO_LIVE=1 to smoke the real Composio \
             read boundary with the keyring-saved key (read-only: no links, no executions)"
        );
        return;
    }
    let manager = live_manager();

    assert!(
        manager.has_api_key(),
        "no Composio API key in the OS keyring — save one in Settings → Integrations first"
    );

    // 1. Status probe (one lightweight list_accounts call).
    let status = manager.status();
    eprintln!(
        "[live] status: configured={} health={:?} accounts={}",
        status.configured, status.health, status.account_count
    );
    assert!(
        status.configured,
        "key vanished between has_api_key and status"
    );
    assert!(
        !matches!(
            status.health,
            super::model::ConnectorHealth::AuthRequired
                | super::model::ConnectorHealth::Disconnected
        ),
        "Composio rejected the saved key or the probe failed: {status:?}"
    );

    // 2. Full account list (unfiltered: website-created accounts included).
    let accounts = manager.list_accounts().expect("list connected accounts");
    eprintln!("[live] accounts: {}", accounts.len());
    for account in &accounts {
        let usable = if account.is_usable() {
            "usable"
        } else {
            "not-usable"
        };
        eprintln!(
            "[live]   {} toolkit={} status={:?} disabled={} auth_config={} [{usable}]",
            short(&account.id),
            account.toolkit,
            account.status,
            account.is_disabled,
            account
                .auth_config_id
                .as_deref()
                .map(short)
                .unwrap_or("-".to_string()),
        );
    }
    if !accounts
        .iter()
        .any(|account| account.status == AccountStatus::Active)
    {
        eprintln!("[live] NOTE: no ACTIVE account — reconnect the service, then re-run");
    }

    // 3. Toolkit catalog distillation.
    let toolkits = manager.list_toolkits().expect("list toolkits");
    eprintln!("[live] toolkits: {}", toolkits.len());
    assert!(!toolkits.is_empty(), "empty toolkit catalog");
    assert!(
        toolkits.iter().any(|toolkit| toolkit.slug == "gmail"),
        "gmail missing from the toolkit catalog"
    );

    // 4. Tool search shape (v3.1 nesting: toolkit object, input_parameters).
    let tools = manager
        .list_tools(Some("gmail"), 5)
        .expect("list gmail tools");
    eprintln!("[live] gmail tools (first page): {}", tools.len());
    assert!(!tools.is_empty(), "no gmail tools returned");
    let first = &tools[0];
    assert!(!first.slug.trim().is_empty(), "tool without a slug");
    assert_eq!(first.toolkit, "gmail", "toolkit mismatch: {first:?}");
    eprintln!(
        "[live]   e.g. {} [{}] schema_present={}",
        first.slug,
        first.action_class.as_str(),
        !first.input_schema.is_null()
    );

    // 5. Auth-config discovery (OAuth-first connect path).
    let configs = manager
        .list_auth_configs(Some("gmail"))
        .expect("list gmail auth configs");
    eprintln!("[live] gmail auth configs: {}", configs.len());
    for config in &configs {
        eprintln!(
            "[live]   {} scheme={} managed={} enabled={}",
            config.id,
            config.auth_scheme,
            config.is_composio_managed,
            config.is_enabled()
        );
    }
    let default = manager
        .default_auth_config_for("gmail")
        .expect("resolve default auth config");
    assert!(
        default.is_some(),
        "no usable auth config for gmail — add one in the Composio dashboard"
    );
    eprintln!(
        "[live] default gmail auth config: {}",
        short(&default.unwrap().id)
    );
    eprintln!("[live] READ BOUNDARY OK — key, accounts, catalog, tools, auth configs");
}

/// Live connect round-trip (net-zero clutter): creates a real hosted link
/// for Gmail, verifies the redirect URL shape, then revokes + deletes the
/// pending account it created. Exercises exactly the user-facing
/// `connect_service` path (provision → link → delete) against reality.
#[test]
fn live_composio_connect_roundtrip() {
    if std::env::var_os("KERES_TEST_COMPOSIO_LIVE").is_none() {
        eprintln!("skipping: set KERES_TEST_COMPOSIO_LIVE=1 (creates + deletes one pending link)");
        return;
    }
    let manager = live_manager();
    assert!(
        manager.has_api_key(),
        "no Composio API key in the OS keyring"
    );

    let before = manager.list_accounts().expect("list accounts before");
    let (config, session) = manager
        .connect_service("gmail")
        .expect("connect_service creates a hosted link");
    eprintln!(
        "[live] link opened via {} ({}), pending account {}",
        config.name,
        short(&config.id),
        short(&session.id)
    );
    assert!(
        session.redirect_url.starts_with("https://"),
        "link redirect is not a hosted https URL: {}",
        session.redirect_url
    );

    let during = manager.list_accounts().expect("list accounts during");
    assert!(
        during.len() == before.len() + 1,
        "expected exactly one new pending account (before={}, during={})",
        before.len(),
        during.len()
    );

    manager
        .disconnect(&session.id)
        .expect("delete the pending account again");
    let after = manager.list_accounts().expect("list accounts after");
    assert!(
        after.len() == before.len(),
        "round-trip leaked an account (before={}, after={}) — remove {} in the dashboard",
        before.len(),
        after.len(),
        short(&session.id)
    );
    eprintln!("[live] CONNECT ROUND-TRIP OK — provision → link → delete, net zero");
}
