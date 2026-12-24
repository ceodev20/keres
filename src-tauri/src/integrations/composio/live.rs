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

/// Live key-connect round-trip for a credential-scheme service (Apify):
/// discover sign-in → connect with a real provider key → verify the
/// account → delete it (net-zero clutter). The provider key arrives via
/// `KERES_TEST_APIFY_KEY` (never committed, never printed — not even
/// partially: only field NAMES and the account status reach the log).
/// Exercises exactly the user-facing key form path (custom auth config
/// reuse/creation + one-call account creation) against reality.
#[test]
fn live_composio_apify_key_roundtrip() {
    if std::env::var_os("KERES_TEST_COMPOSIO_LIVE").is_none() {
        eprintln!("skipping: set KERES_TEST_COMPOSIO_LIVE=1");
        return;
    }
    let provider_key = std::env::var("KERES_TEST_APIFY_KEY").unwrap_or_default();
    if provider_key.trim().is_empty() {
        eprintln!("skipping: set KERES_TEST_APIFY_KEY to a test Apify token");
        return;
    }
    let manager = live_manager();
    assert!(
        manager.has_api_key(),
        "no Composio API key in the OS keyring"
    );

    // 1. Discovery must name the API-key method with its real fields.
    let auth = manager
        .toolkit_auth("apify")
        .expect("describe apify sign-in");
    eprintln!(
        "[live] apify auth: managed_oauth={} methods={}",
        auth.managed_oauth,
        auth.methods
            .iter()
            .map(|method| method.mode.clone())
            .collect::<Vec<_>>()
            .join(",")
    );
    assert!(!auth.managed_oauth, "apify grew managed OAuth?");
    let method = auth
        .credential_methods()
        .find(|method| method.mode == "API_KEY")
        .expect("apify offers no API_KEY method");
    let field_names: Vec<&str> = method
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    eprintln!("[live] apify API_KEY fields: {}", field_names.join(","));
    assert!(
        !method.fields.is_empty(),
        "API_KEY method without fields — nothing to fill"
    );

    // 2. Fill key-shaped required fields with the test token. Any OTHER
    // required field is a shape the test cannot invent — fail naming it.
    let mut values: Vec<(String, String)> = Vec::new();
    for field in method.fields.iter().filter(|field| field.required) {
        let lower = field.name.to_ascii_lowercase();
        if ["key", "token", "secret", "password", "passwd", "pwd"]
            .iter()
            .any(|marker| lower.contains(marker))
        {
            values.push((field.name.clone(), provider_key.clone()));
        } else {
            panic!(
                "apify requires non-key field '{}' — extend the live test",
                field.name
            );
        }
    }
    assert!(!values.is_empty(), "no key-shaped required field found");

    // 3. Connect for real, then verify the account exists and is usable.
    let before = manager.list_accounts().expect("list accounts before");
    let account = manager
        .connect_with_key("apify", "API_KEY", &values)
        .expect("connect apify with the test key");
    eprintln!(
        "[live] apify account {} status={:?}",
        short(&account.id),
        account.status
    );
    assert_eq!(account.toolkit, "apify");
    assert!(
        account.status == AccountStatus::Active,
        "apify account not ACTIVE: {account:?} — key rejected or shape wrong"
    );
    let during = manager.list_accounts().expect("list accounts during");
    assert!(
        during.iter().any(|listed| listed.id == account.id),
        "created account missing from the list"
    );

    // 4. Net zero: revoke + delete the test account. The reusable custom
    // auth config ("Keres Apify") intentionally stays — repeat connects
    // reuse it instead of stacking rows.
    manager
        .disconnect(&account.id)
        .expect("delete the test account again");
    let after = manager.list_accounts().expect("list accounts after");
    assert!(
        after.len() == before.len(),
        "round-trip leaked an account — remove {} in the dashboard",
        short(&account.id)
    );
    eprintln!("[live] APIFY KEY ROUND-TRIP OK — discover → connect → verify → delete, net zero");
}

/// Shape probe: prints the RAW `auth_config_details` for a toolkit (exact
/// upstream mode/field strings, no normalization) and tries custom-config
/// body variants until one returns 201. Successful probes are deleted
/// immediately (net zero). Probe bodies carry shape keys only — no secret
/// values anywhere in this test.
#[test]
fn live_composio_probe_auth_shapes() {
    if std::env::var_os("KERES_TEST_COMPOSIO_LIVE").is_none() {
        eprintln!("skipping: set KERES_TEST_COMPOSIO_LIVE=1");
        return;
    }
    let manager = live_manager();
    assert!(
        manager.has_api_key(),
        "no Composio API key in the OS keyring"
    );

    for slug in ["apify", "apify_mcp"] {
        match manager.debug_raw("GET", &format!("/toolkits/{slug}"), None) {
            Ok(body) => {
                let managed = body.get("composio_managed_auth_schemes").cloned();
                let details = body.get("auth_config_details").cloned();
                eprintln!(
                    "[live] raw {slug}: type={} managed={} details={}",
                    body.get("type").and_then(|v| v.as_str()).unwrap_or("?"),
                    serde_json::to_string(&managed).unwrap_or_default(),
                    serde_json::to_string(&details).unwrap_or_default(),
                );
            }
            Err(error) => eprintln!(
                "[live] raw {slug}: code={} message={}",
                error.code, error.message
            ),
        }
    }

    let variants: &[(&str, serde_json::Value)] = &[
        (
            "snake UPPER + creds{}",
            serde_json::json!({"toolkit": {"slug": "apify"}, "auth_config": {"type": "use_custom_auth", "auth_scheme": "API_KEY", "name": "Probe", "credentials": {}}}),
        ),
        (
            "camel UPPER + creds{}",
            serde_json::json!({"toolkit": {"slug": "apify"}, "auth_config": {"type": "use_custom_auth", "authScheme": "API_KEY", "name": "Probe", "credentials": {}}}),
        ),
        (
            "snake lower + creds{}",
            serde_json::json!({"toolkit": {"slug": "apify"}, "auth_config": {"type": "use_custom_auth", "auth_scheme": "api_key", "name": "Probe", "credentials": {}}}),
        ),
        (
            "snake UPPER, no creds key",
            serde_json::json!({"toolkit": {"slug": "apify"}, "auth_config": {"type": "use_custom_auth", "auth_scheme": "API_KEY", "name": "Probe"}}),
        ),
        (
            "snake UPPER, no name",
            serde_json::json!({"toolkit": {"slug": "apify"}, "auth_config": {"type": "use_custom_auth", "auth_scheme": "API_KEY", "credentials": {}}}),
        ),
        (
            "APIFY slug UPPER",
            serde_json::json!({"toolkit": {"slug": "APIFY"}, "auth_config": {"type": "use_custom_auth", "auth_scheme": "API_KEY", "name": "Probe", "credentials": {}}}),
        ),
    ];
    for (label, body) in variants {
        match manager.debug_raw("POST", "/auth_configs", Some(body.clone())) {
            Ok(created) => {
                let id = created
                    .get("auth_config")
                    .and_then(|c| c.get("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("?")
                    .to_string();
                eprintln!(
                    "[live] variant '{label}': 201 id-prefix={}",
                    &id[..id.len().min(6)]
                );
                // Net zero: remove the probe config immediately.
                match manager.debug_raw("DELETE", &format!("/auth_configs/{id}"), None) {
                    Ok(_) => eprintln!("[live] variant '{label}': probe config deleted"),
                    Err(error) => eprintln!(
                        "[live] variant '{label}': created but DELETE failed ({} {}) — remove {} in the dashboard",
                        error.code, error.message, &id[..id.len().min(6)]
                    ),
                }
            }
            Err(error) => eprintln!(
                "[live] variant '{label}': code={} message={}",
                error.code, error.message
            ),
        }
    }

    // DCR probe for the custom-OAuth toolkit: an empty-credentials custom
    // config must be creatable for the one-click link path to work.
    let dcr = serde_json::json!({"toolkit": {"slug": "apify_mcp"}, "auth_config": {"type": "use_custom_auth", "authScheme": "DCR_OAUTH", "name": "Probe", "credentials": {}}});
    match manager.debug_raw("POST", "/auth_configs", Some(dcr)) {
        Ok(created) => {
            let id = created
                .get("auth_config")
                .and_then(|c| c.get("id"))
                .and_then(|v| v.as_str())
                .unwrap_or("?")
                .to_string();
            eprintln!(
                "[live] DCR variant: 201 id-prefix={}",
                &id[..id.len().min(6)]
            );
            match manager.debug_raw("DELETE", &format!("/auth_configs/{id}"), None) {
                Ok(_) => eprintln!("[live] DCR variant: probe config deleted"),
                Err(error) => eprintln!(
                    "[live] DCR variant: created but DELETE failed ({} {})",
                    error.code, error.message
                ),
            }
        }
        Err(error) => eprintln!(
            "[live] DCR variant: code={} message={}",
            error.code, error.message
        ),
    }
}

/// Live link round-trip for the custom-OAuth toolkit (net-zero clutter):
/// `connect_service("apify_mcp")` must provision a custom DCR config and
/// return a hosted link with no dashboard visit — then the pending row is
/// deleted. Proves the one-click path for unmanaged-OAuth services.
#[test]
fn live_composio_mcp_link_roundtrip() {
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
        .connect_service("apify_mcp")
        .expect("connect_service provisions DCR config + link");
    eprintln!(
        "[live] apify_mcp link via {} ({}), pending account {}",
        config.name,
        short(&config.id),
        short(&session.id)
    );
    assert!(
        session.redirect_url.starts_with("https://"),
        "link redirect is not a hosted https URL"
    );
    manager
        .disconnect(&session.id)
        .expect("delete the pending account again");
    let after = manager.list_accounts().expect("list accounts after");
    assert!(
        after.len() == before.len(),
        "round-trip leaked an account — remove {} in the dashboard",
        short(&session.id)
    );
    eprintln!("[live] MCP LINK ROUND-TRIP OK — custom DCR config → link → delete, net zero");
}

/// Describe-only probe for a custom (MCP-registered) toolkit slug: prints
/// how it signs in without creating anything. Answers "does apify_mcp
/// exist and how does it connect" factually.
#[test]
fn live_composio_custom_toolkit_describe() {
    if std::env::var_os("KERES_TEST_COMPOSIO_LIVE").is_none() {
        eprintln!("skipping: set KERES_TEST_COMPOSIO_LIVE=1");
        return;
    }
    let manager = live_manager();
    assert!(
        manager.has_api_key(),
        "no Composio API key in the OS keyring"
    );
    match manager.toolkit_auth("apify_mcp") {
        Ok(auth) => {
            eprintln!(
                "[live] apify_mcp EXISTS: name={} managed_oauth={} methods={}",
                auth.name,
                auth.managed_oauth,
                auth.methods
                    .iter()
                    .map(|method| format!(
                        "{}[{}]",
                        method.mode,
                        method
                            .fields
                            .iter()
                            .map(|field| field.name.clone())
                            .collect::<Vec<_>>()
                            .join("+")
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
        Err(error) => {
            eprintln!(
                "[live] apify_mcp describe failed: code={} message={}",
                error.code, error.message
            );
        }
    }
}

/// task8 live smoke: the exact mechanical path a recorder "AI decides" step
/// walks for scrape-then-save work, against the REAL Composio backend and the
/// user's connected Apify account. Zero spend, zero artifacts by
/// construction: discovery (list) and schema reads are free, the single
/// execute probes a no-required-args READ action (never a scraper run, never
/// a sheet write), and everything runs through the production
/// [`crate::human::playback::ConnectorCallMemo`] (memo + duration receipt +
/// success cap). Fails loudly on backend errors — a red smoke means the
/// path task8 needs is broken, not the test.
#[test]
fn live_task8_apify_smoke() {
    if std::env::var_os("KERES_TEST_COMPOSIO_LIVE").is_none() {
        eprintln!("skipping: set KERES_TEST_COMPOSIO_LIVE=1 to run the task8 live smoke");
        return;
    }
    let manager = live_manager();
    assert!(
        manager.has_api_key(),
        "no Composio API key in the OS keyring — save one in Settings → Integrations first"
    );

    // 1. Discovery depth: the 200-list must surface a scrape-capable action.
    //    (The original task8 failure: a 50-cut hid these, so the model
    //    concluded "no scraping action exists".)
    let tools = manager
        .list_tools(Some("apify"), 200)
        .expect("live apify list_tools(200)");
    eprintln!("[live] apify tools discovered: {}", tools.len());
    let scrape = tools
        .iter()
        .find(|tool| {
            let slug = tool.slug.to_uppercase();
            slug.contains("SCRAPE") || (slug.contains("RUN_ACTOR") && slug.contains("SYNC"))
        })
        .expect("no scrape-capable Apify action in the live 200-list")
        .slug
        .clone();
    eprintln!("[live] scrape-capable action: {scrape}");

    // 2. Schema intelligence: the scrape action's inputs must be readable,
    //    with its required set parseable (one call, full scope, never
    //    invented inputs).
    let schema = manager.get_tool(&scrape).expect("live get_tool(scrape)");
    assert!(
        !schema.description.trim().is_empty(),
        "scrape action has no description"
    );
    let required: Vec<String> = schema
        .input_schema
        .get("required")
        .and_then(|value| value.as_array())
        .map(|names| {
            names
                .iter()
                .filter_map(|name| name.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    eprintln!("[live] {scrape} requires: {}", required.join(","));

    // 3. Zero-cost execute through the production recorder path: first
    //    arg-less READ action found (bounded probes — the smoke must stay
    //    fast). Proves execute + duration receipt + memo against live.
    let mut probe_slug: Option<String> = None;
    for tool in tools.iter().take(60) {
        let slug = tool.slug.to_uppercase();
        if !(slug.contains("STORE_GET") || slug.contains("ACTS_GET") || slug.contains("GET_ACTOR"))
        {
            continue;
        }
        match manager.get_tool(&tool.slug) {
            Ok(info) => {
                let needs: usize = info
                    .input_schema
                    .get("required")
                    .and_then(|value| value.as_array())
                    .map(|names| names.len())
                    .unwrap_or(0);
                if needs == 0 {
                    probe_slug = Some(tool.slug.clone());
                    break;
                }
            }
            Err(error) => {
                eprintln!(
                    "[live] get_tool({}) failed, skipping: {}",
                    tool.slug, error.message
                );
            }
        }
    }
    let probe = probe_slug.expect("no arg-less Apify read action to probe (checked 60 tools)");
    eprintln!("[live] zero-cost probe action: {probe}");
    let mut memo = crate::human::playback::ConnectorCallMemo::default();
    let call = || crate::agent::provider::NormalizedToolCall {
        id: "live_smoke_1".to_string(),
        name: crate::human::playback::RECORDER_EXECUTE_TOOL.to_string(),
        arguments: serde_json::json!({"tool_slug": probe, "arguments": {}}),
        thought_signature: None,
    };
    let first = memo.execute(Some(&manager), &call(), false);
    assert!(
        first.starts_with("done: ["),
        "live probe did not succeed, got: {}",
        first.chars().take(300).collect::<String>()
    );
    assert!(first.contains("s] "), "live receipt carries no duration");
    let second = memo.execute(Some(&manager), &call(), false);
    assert!(
        second.contains(crate::human::playback::CONNECTOR_REUSE_MARKER.trim()),
        "live memo did not serve the repeat from cache"
    );
    eprintln!("[live] probe execute OK (duration receipt + memo reuse live)");

    // 4. Sheets schemas readable (NO execution — nothing is created in Drive).
    let sheets = manager
        .list_tools(Some("googlesheets"), 100)
        .expect("live googlesheets list_tools(100)");
    for want in ["CREATE_GOOGLE_SHEET", "VALUES_UPDATE"] {
        // Prefer the spreadsheet-scoped action (a bare "CREATE" substring
        // matches CREATE_CHART first — readable but not what task8 needs).
        let slug = sheets
            .iter()
            .find(|tool| tool.slug.to_uppercase().contains(want))
            .or_else(|| {
                sheets.iter().find(|tool| {
                    tool.slug
                        .to_uppercase()
                        .contains(want.split('_').next().unwrap_or(want))
                })
            })
            .unwrap_or_else(|| panic!("no {want} action in the live sheets list"))
            .slug
            .clone();
        let info = manager.get_tool(&slug).expect("live get_tool(sheets)");
        let needs: usize = info
            .input_schema
            .get("required")
            .and_then(|value| value.as_array())
            .map(|names| names.len())
            .unwrap_or(0);
        eprintln!("[live] {slug} readable, {needs} required inputs (not executed)");
    }
    eprintln!(
        "[live] TASK8 SMOKE OK — discovery, schemas, zero-cost execute, memo, receipts all live"
    );
}
