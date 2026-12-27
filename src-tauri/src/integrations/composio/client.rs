//! Composio REST client (Stage 25).
//!
//! Speaks Composio REST API v3.1 over HTTPS with the project API key in the
//! `x-api-key` header. The key is resolved from the OS keyring per call by
//! the manager and passed in as `&str` — this client never persists, logs,
//! or returns key material. Transport is `ureq` (already a dependency; no
//! new crates for one integration).
//!
//! Response parsing is deliberately lenient: Composio paginates list
//! endpoints (`{items: [...]}`) and versions fields across releases. Keres
//! normalizes into its own model and surfaces normalized error codes, never
//! raw provider payloads.

use std::time::Duration;

use super::model::{
    AccountStatus, AuthConfig, AuthField, AuthMethod, ConnectedAccount, ExecuteRequest,
    ExecuteResult, LinkSession, ToolActionClass, ToolInfo, ToolkitAuth, ToolkitInfo, UploadedFile,
};
use crate::errors::KeresError;

/// Default Composio API base. Overridable in the manager for tests.
pub const DEFAULT_BASE_URL: &str = "https://backend.composio.dev/api/v3.1";
/// Defensive cap on toolkit-catalog pagination (1000 entries per page).
const MAX_TOOLKIT_PAGES: usize = 5;
/// Per-call ceiling: a connector must never block the agent loop or the
/// task dispatcher indefinitely (CONNECTOR_ARCHITECTURE §24).
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// Catalog fetch ceiling: discovery may page.
pub const CATALOG_TIMEOUT: Duration = Duration::from_secs(45);
/// Large attachments get more room than a normal tool call, but still a
/// hard ceiling.
pub const UPLOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// Gmail caps a message near 25 MB after encoding; 20 MB keeps a local
/// attachment safely under it and bounds everything else too.
pub const MAX_UPLOAD_BYTES: usize = 20 * 1024 * 1024;

/// Transport boundary for all Composio calls. The trait keeps the manager
/// testable without network access and lets tests inject scripted responses.
pub trait ComposioClient: Send + Sync {
    /// Switch between direct calls (BYO key) and the Keres backend proxy
    /// (managed mode, ADR-072). No-op for in-memory test clients.
    fn set_remote(&self, _remote: Option<RemoteConfig>) {}
    fn list_toolkits(&self, api_key: &str) -> Result<Vec<ToolkitInfo>, KeresError>;
    fn list_tools(
        &self,
        api_key: &str,
        toolkit: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ToolInfo>, KeresError>;
    fn get_tool(&self, api_key: &str, tool_slug: &str) -> Result<ToolInfo, KeresError>;
    /// Executes one tool. `user_id` resolves the caller's default account
    /// and is required when no account is pinned; when `request` pins a
    /// `connected_account_id` (e.g. a website-created account owned by
    /// another user id), the caller passes `None` so Composio resolves
    /// identity from the account instead of mismatching on the user.
    fn execute(
        &self,
        api_key: &str,
        user_id: Option<&str>,
        request: &ExecuteRequest,
    ) -> Result<ExecuteResult, KeresError>;
    /// Stages a local file for a `FileUploadable` tool input and returns the
    /// opaque reference. Default: unsupported, so test doubles need no new
    /// ceremony; the HTTP client implements the real two-step presigned flow.
    fn upload_file(
        &self,
        _api_key: &str,
        _toolkit_slug: &str,
        _tool_slug: &str,
        _filename: &str,
        _mimetype: &str,
        _bytes: &[u8],
    ) -> Result<UploadedFile, KeresError> {
        Err(KeresError::connector_provider_error(
            "file uploads are not available in this client",
        ))
    }
    fn list_accounts(
        &self,
        api_key: &str,
        user_id: Option<&str>,
    ) -> Result<Vec<ConnectedAccount>, KeresError>;
    fn list_auth_configs(
        &self,
        api_key: &str,
        toolkit: Option<&str>,
    ) -> Result<Vec<AuthConfig>, KeresError>;
    /// Creates a Composio-managed OAuth auth config for a toolkit
    /// (`use_composio_managed_auth`: no user OAuth credentials needed).
    /// Managed auth covers most OAuth toolkits; anything else fails
    /// honestly and the caller falls back to dashboard guidance.
    fn create_managed_auth_config(
        &self,
        api_key: &str,
        toolkit: &str,
    ) -> Result<AuthConfig, KeresError>;
    /// Describes how a toolkit authenticates (`GET /toolkits/{slug}`):
    /// whether Composio manages browser sign-in for it, and which
    /// credential methods (API key, bearer, Basic) it offers with which
    /// fields. Powers the key-connect form; field names come from upstream.
    fn get_toolkit_auth(&self, api_key: &str, slug: &str) -> Result<ToolkitAuth, KeresError>;
    /// Creates a custom (`use_custom_auth`) auth config for a non-OAuth
    /// scheme with empty credentials — the user supplies the key at connect
    /// time, per Composio's documented pattern for API-key toolkits.
    fn create_custom_auth_config(
        &self,
        api_key: &str,
        toolkit: &str,
        auth_scheme: &str,
        display_name: &str,
    ) -> Result<AuthConfig, KeresError>;
    /// Creates a connected account by sending provider credentials directly
    /// (`POST /connected_accounts`, supported for custom configs and
    /// non-OAuth schemes). Composio stores the credentials on the account;
    /// the values are never read back, logged, or returned. Composio checks
    /// the credentials against the provider where supported — a rejected
    /// key fails here with an honest, value-free error.
    fn create_account_with_key(
        &self,
        api_key: &str,
        user_id: &str,
        toolkit: &str,
        auth_config_id: &str,
        auth_scheme: &str,
        fields: &[(String, String)],
    ) -> Result<ConnectedAccount, KeresError>;
    fn create_link(
        &self,
        api_key: &str,
        user_id: &str,
        auth_config_id: &str,
    ) -> Result<LinkSession, KeresError>;
    fn delete_account(&self, api_key: &str, account_id: &str) -> Result<(), KeresError>;
    fn set_account_status(
        &self,
        api_key: &str,
        account_id: &str,
        enabled: bool,
    ) -> Result<(), KeresError>;
    fn revoke_account(&self, api_key: &str, account_id: &str) -> Result<(), KeresError>;
    /// Test-only raw passthrough (live shape probing): performs one
    /// GET/POST/DELETE and returns the parsed body or the normalized
    /// error untouched. Never wired to production paths.
    #[cfg(test)]
    fn debug_raw(
        &self,
        api_key: &str,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, KeresError>;
}

/// Production transport over `ureq`.
pub struct HttpComposioClient {
    base_url: String,
    /// When set, every call is proxied through the Keres backend (ADR-072)
    /// and the platform key never reaches this machine. The `api_key`
    /// argument is ignored in that mode.
    remote: std::sync::RwLock<Option<RemoteConfig>>,
}

/// Backend-managed integration transport. `token` is a Keres session access
/// token (desktop) or a machine token plus job headers (cloud runner).
#[derive(Debug, Clone)]
pub struct RemoteConfig {
    pub base_url: String,
    pub token: String,
    pub extra_headers: Vec<(String, String)>,
}

/// Either an upstream HTTP response (direct Composio) or an already-parsed
/// JSON body (backend proxy). Both paths share the existing parsers.
#[allow(clippy::large_enum_variant)]
enum TransportResponse {
    Http(ureq::Response),
    Json(serde_json::Value),
}

impl HttpComposioClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            remote: std::sync::RwLock::new(None),
        }
    }

    fn remote(&self) -> Option<RemoteConfig> {
        self.remote.read().ok().and_then(|guard| guard.clone())
    }

    fn agent(&self, timeout: Duration) -> ureq::Agent {
        ureq::AgentBuilder::new().timeout(timeout).build()
    }

    fn call_remote(
        &self,
        remote: &RemoteConfig,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
        timeout: Duration,
    ) -> Result<TransportResponse, KeresError> {
        let url = format!(
            "{}/v1/integrations/call",
            remote.base_url.trim_end_matches('/')
        );
        let payload = serde_json::json!({
            "method": method,
            "path": path,
            "body": body,
        });
        let mut request = self
            .agent(timeout)
            .post(&url)
            .set("authorization", &format!("Bearer {}", remote.token))
            .set("content-type", "application/json");
        for (name, value) in &remote.extra_headers {
            request = request.set(name, value);
        }
        match request.send_json(payload) {
            Ok(response) => Ok(TransportResponse::Json(read_json_http(response)?)),
            Err(ureq::Error::Status(402, response)) => {
                let _ = response.into_string();
                // The managed monthly allowance is an entitlement moment, not
                // a provider failure: the UI opens the single upgrade modal.
                Err(KeresError::entitlement_required("App integrations"))
            }
            Err(error) => Err(map_transport_error(error, "using app integrations")),
        }
    }

    fn get(
        &self,
        api_key: &str,
        path: &str,
        timeout: Duration,
    ) -> Result<TransportResponse, KeresError> {
        if let Some(remote) = self.remote() {
            return self.call_remote(&remote, "GET", path, None, timeout);
        }
        let url = format!("{}{}", self.base_url, path);
        self.agent(timeout)
            .get(&url)
            .set("x-api-key", api_key)
            .set("Accept", "application/json")
            .call()
            .map(TransportResponse::Http)
            .map_err(|error| map_transport_error(error, "listing data from Composio"))
    }

    fn post(
        &self,
        api_key: &str,
        path: &str,
        body: serde_json::Value,
        timeout: Duration,
    ) -> Result<TransportResponse, KeresError> {
        if let Some(remote) = self.remote() {
            return self.call_remote(&remote, "POST", path, Some(body), timeout);
        }
        let url = format!("{}{}", self.base_url, path);
        self.agent(timeout)
            .post(&url)
            .set("x-api-key", api_key)
            .set("Accept", "application/json")
            .send_json(body)
            .map(TransportResponse::Http)
            .map_err(|error| map_transport_error(error, "sending data to Composio"))
    }

    fn delete(&self, api_key: &str, path: &str) -> Result<TransportResponse, KeresError> {
        if let Some(remote) = self.remote() {
            return self.call_remote(&remote, "DELETE", path, None, CALL_TIMEOUT);
        }
        let url = format!("{}{}", self.base_url, path);
        self.agent(CALL_TIMEOUT)
            .delete(&url)
            .set("x-api-key", api_key)
            .set("Accept", "application/json")
            .call()
            .map(TransportResponse::Http)
            .map_err(|error| map_transport_error(error, "deleting Composio data"))
    }

    fn patch(
        &self,
        api_key: &str,
        path: &str,
        body: serde_json::Value,
    ) -> Result<TransportResponse, KeresError> {
        if let Some(remote) = self.remote() {
            return self.call_remote(&remote, "PATCH", path, Some(body), CALL_TIMEOUT);
        }
        let url = format!("{}{}", self.base_url, path);
        self.agent(CALL_TIMEOUT)
            .request("PATCH", &url)
            .set("x-api-key", api_key)
            .set("Accept", "application/json")
            .send_json(body)
            .map(TransportResponse::Http)
            .map_err(|error| map_transport_error(error, "updating Composio data"))
    }
}

impl ComposioClient for HttpComposioClient {
    fn set_remote(&self, remote: Option<RemoteConfig>) {
        if let Ok(mut guard) = self.remote.write() {
            *guard = remote;
        }
    }

    fn list_toolkits(&self, api_key: &str) -> Result<Vec<ToolkitInfo>, KeresError> {
        // Dedicated endpoint (`GET /toolkits`, limit 1000/page) — distilling
        // from one `/tools` page silently drops toolkits past the page
        // edge (live-found: gmail missing from 16 distilled entries).
        // Cursor loop is defensively capped; one full page covers the
        // catalog in practice.
        let mut toolkits = Vec::new();
        let mut cursor: Option<String> = None;
        for _ in 0..MAX_TOOLKIT_PAGES {
            let mut path = "/toolkits?limit=1000".to_string();
            if let Some(cursor) = cursor.filter(|value| !value.is_empty()) {
                path.push_str(&format!("&cursor={}", url_encode(&cursor)));
            }
            let response = self.get(api_key, &path, CATALOG_TIMEOUT)?;
            let body = read_json(response)?;
            toolkits.extend(parse_toolkit_list(&body));
            cursor = body
                .get("next_cursor")
                .and_then(|value| value.as_str())
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Ok(toolkits)
    }

    fn list_tools(
        &self,
        api_key: &str,
        toolkit: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ToolInfo>, KeresError> {
        let limit = limit.clamp(1, 500);
        let mut path = format!("/tools?limit={limit}");
        if let Some(toolkit) = toolkit.filter(|name| !name.trim().is_empty()) {
            path.push_str(&format!("&toolkit_slug={}", url_encode(toolkit)));
        }
        let response = self.get(api_key, &path, CATALOG_TIMEOUT)?;
        let body = read_json(response)?;
        Ok(parse_tool_list(&body))
    }

    fn get_tool(&self, api_key: &str, tool_slug: &str) -> Result<ToolInfo, KeresError> {
        validate_slug(tool_slug)?;
        let response = self.get(
            api_key,
            &format!("/tools/{}", url_encode(tool_slug)),
            CATALOG_TIMEOUT,
        )?;
        let body = read_json(response)?;
        parse_tool(&body)
            .ok_or_else(|| KeresError::connector_not_found(format!("tool {tool_slug}")))
    }

    fn execute(
        &self,
        api_key: &str,
        user_id: Option<&str>,
        request: &ExecuteRequest,
    ) -> Result<ExecuteResult, KeresError> {
        request.validate()?;
        validate_slug(&request.tool_slug)?;
        let mut body = serde_json::json!({
            "arguments": request.arguments,
        });
        if let Some(user) = user_id.filter(|id| !id.trim().is_empty()) {
            body["user_id"] = serde_json::Value::String(user.to_string());
        }
        if let Some(account) = request
            .connected_account_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
        {
            body["connected_account_id"] = serde_json::Value::String(account.to_string());
        }
        let path = format!("/tools/execute/{}", url_encode(&request.tool_slug));
        let response = self.post(api_key, &path, body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        Ok(parse_execute_result(&body))
    }

    fn upload_file(
        &self,
        api_key: &str,
        toolkit_slug: &str,
        tool_slug: &str,
        filename: &str,
        mimetype: &str,
        bytes: &[u8],
    ) -> Result<UploadedFile, KeresError> {
        validate_slug(toolkit_slug)?;
        validate_slug(tool_slug)?;
        let filename = filename.trim();
        let mimetype = mimetype.trim();
        if filename.is_empty() || filename.len() > 255 {
            return Err(KeresError::connector_invalid_request(
                "the attachment name is invalid",
            ));
        }
        if mimetype.is_empty() || !mimetype.contains('/') {
            return Err(KeresError::connector_invalid_request(
                "the attachment type is not a valid MIME type",
            ));
        }
        if bytes.is_empty() {
            return Err(KeresError::connector_invalid_request(
                "the attachment is empty",
            ));
        }
        if bytes.len() > MAX_UPLOAD_BYTES {
            return Err(KeresError::connector_invalid_request(format!(
                "the attachment is too large (max {} MB)",
                MAX_UPLOAD_BYTES / (1024 * 1024)
            )));
        }
        use md5::{Digest, Md5};
        let md5 = format!("{:x}", Md5::digest(bytes));
        let body = serde_json::json!({
            "toolkit_slug": toolkit_slug,
            "tool_slug": tool_slug,
            "filename": filename,
            "mimetype": mimetype,
            "md5": md5,
        });
        let response = self.post(api_key, "/files/upload/request", body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        let key = string_field(&body, &["key"]).ok_or_else(|| {
            KeresError::connector_provider_error("Composio did not return a file key")
        })?;
        let url =
            string_field(&body, &["new_presigned_url", "newPresignedUrl"]).ok_or_else(|| {
                KeresError::connector_provider_error("Composio did not return an upload URL")
            })?;
        let azure = body
            .get("metadata")
            .and_then(|metadata| metadata.get("storage_backend"))
            .and_then(|value| value.as_str())
            .is_some_and(|backend| backend == "azure_blob_storage");
        let mut upload = self
            .agent(UPLOAD_TIMEOUT)
            .put(&url)
            .set("Content-Type", mimetype);
        if azure {
            upload = upload.set("x-ms-blob-type", "BlockBlob");
        }
        // Presigned URLs contain signatures: never put the transport error's
        // URL in the returned text.
        upload
            .send_bytes(bytes)
            .map_err(|_| KeresError::connector_provider_error("the attachment upload failed"))?;
        Ok(UploadedFile {
            name: filename.to_string(),
            mimetype: mimetype.to_string(),
            s3key: key,
        })
    }

    fn list_accounts(
        &self,
        api_key: &str,
        user_id: Option<&str>,
    ) -> Result<Vec<ConnectedAccount>, KeresError> {
        let response = self.get(api_key, &accounts_path(user_id), CALL_TIMEOUT)?;
        let body = read_json(response)?;
        Ok(parse_account_list(&body))
    }

    fn list_auth_configs(
        &self,
        api_key: &str,
        toolkit: Option<&str>,
    ) -> Result<Vec<AuthConfig>, KeresError> {
        let mut path = "/auth_configs?limit=50".to_string();
        if let Some(toolkit) = toolkit.filter(|name| !name.trim().is_empty()) {
            path.push_str(&format!("&toolkit_slug={}", url_encode(toolkit)));
        }
        let response = self.get(api_key, &path, CATALOG_TIMEOUT)?;
        let body = read_json(response)?;
        Ok(parse_auth_config_list(&body))
    }

    fn create_managed_auth_config(
        &self,
        api_key: &str,
        toolkit: &str,
    ) -> Result<AuthConfig, KeresError> {
        let toolkit = toolkit.trim().to_ascii_lowercase();
        if toolkit.is_empty() || toolkit.len() > 80 {
            return Err(KeresError::connector_invalid_request(
                "choose a service to connect",
            ));
        }
        let body = serde_json::json!({
            "toolkit": {"slug": toolkit},
            "auth_config": {
                "type": "use_composio_managed_auth",
                "credentials": {},
            },
        });
        let response = self.post(api_key, "/auth_configs", body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        parse_created_auth_config(&body, &toolkit).ok_or_else(|| {
            KeresError::connector_provider_error("Composio did not return a usable sign-in method")
        })
    }

    fn get_toolkit_auth(&self, api_key: &str, slug: &str) -> Result<ToolkitAuth, KeresError> {
        let slug = slug.trim().to_ascii_lowercase();
        if slug.is_empty() || slug.len() > 80 {
            return Err(KeresError::connector_invalid_request(
                "choose a service to connect",
            ));
        }
        let response = self.get(
            api_key,
            &format!("/toolkits/{}", url_encode(&slug)),
            CATALOG_TIMEOUT,
        )?;
        let body = read_json(response)?;
        parse_toolkit_auth(&body, &slug).ok_or_else(|| {
            KeresError::connector_provider_error(
                "Composio did not describe how that service signs in",
            )
        })
    }

    fn create_custom_auth_config(
        &self,
        api_key: &str,
        toolkit: &str,
        auth_scheme: &str,
        display_name: &str,
    ) -> Result<AuthConfig, KeresError> {
        let toolkit = toolkit.trim().to_ascii_lowercase();
        let auth_scheme = auth_scheme.trim().to_ascii_uppercase();
        if toolkit.is_empty()
            || toolkit.len() > 80
            || auth_scheme.is_empty()
            || auth_scheme.len() > super::model::MAX_AUTH_MODE_LEN
        {
            return Err(KeresError::connector_invalid_request(
                "choose a service to connect",
            ));
        }
        // Live-probed (Sept 2026): the `auth_config` object speaks the
        // SDK's camelCase (`authScheme`) — snake_case `auth_scheme` 400s
        // with "Validation error while processing request". The envelope
        // around it stays snake_case.
        let body = serde_json::json!({
            "toolkit": {"slug": toolkit},
            "auth_config": {
                "type": "use_custom_auth",
                "authScheme": auth_scheme,
                "name": truncate_detail(display_name),
                // Empty credentials: the user supplies the key at connect
                // time (Composio's documented pattern for key-based
                // toolkits), so no provider secret is baked into the config.
                "credentials": {},
            },
        });
        let response = self.post(api_key, "/auth_configs", body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        parse_created_auth_config(&body, &toolkit).ok_or_else(|| {
            KeresError::connector_provider_error("Composio did not return a usable sign-in method")
        })
    }

    fn create_account_with_key(
        &self,
        api_key: &str,
        user_id: &str,
        toolkit: &str,
        auth_config_id: &str,
        auth_scheme: &str,
        fields: &[(String, String)],
    ) -> Result<ConnectedAccount, KeresError> {
        if user_id.trim().is_empty() || auth_config_id.trim().is_empty() {
            return Err(KeresError::connector_invalid_request(
                "a user reference and an auth configuration are required to connect",
            ));
        }
        // The values are provider secrets: they are serialized into this
        // request body and never read back. Nothing below inspects, logs,
        // or returns them; `map_transport_error` screens response text for
        // secret shapes before it can reach an error message.
        let mut val = serde_json::Map::with_capacity(fields.len());
        for (name, value) in fields {
            val.insert(name.clone(), serde_json::Value::String(value.clone()));
        }
        // The v3.1 schema nests `user_id` INSIDE `connection` (alongside
        // `state`), not at the top level — a top-level user_id is not part
        // of the documented create-account shape and risks a 422 that would
        // otherwise masquerade as a credential rejection.
        let body = serde_json::json!({
            "auth_config": {"id": auth_config_id.trim()},
            "connection": {
                "state": {
                    "authScheme": auth_scheme.trim().to_ascii_uppercase(),
                    "val": val,
                },
                "user_id": user_id,
            },
        });
        let response = self.post(api_key, "/connected_accounts", body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        parse_created_account(&body, toolkit).ok_or_else(|| {
            KeresError::connector_provider_error("Composio did not return a usable connection")
        })
    }

    fn create_link(
        &self,
        api_key: &str,
        user_id: &str,
        auth_config_id: &str,
    ) -> Result<LinkSession, KeresError> {
        if user_id.trim().is_empty() || auth_config_id.trim().is_empty() {
            return Err(KeresError::connector_invalid_request(
                "a user reference and an auth configuration are required to connect",
            ));
        }
        let body = serde_json::json!({
            "user_id": user_id,
            "auth_config_id": auth_config_id,
        });
        let response = self.post(api_key, "/connected_accounts/link", body, CALL_TIMEOUT)?;
        let body = read_json(response)?;
        parse_link_session(&body).ok_or_else(|| {
            KeresError::connector_provider_error("Composio did not return a connection link")
        })
    }

    fn delete_account(&self, api_key: &str, account_id: &str) -> Result<(), KeresError> {
        validate_account_id(account_id)?;
        let response = self.delete(
            api_key,
            &format!("/connected_accounts/{}", url_encode(account_id)),
        )?;
        drain(response);
        Ok(())
    }

    fn set_account_status(
        &self,
        api_key: &str,
        account_id: &str,
        enabled: bool,
    ) -> Result<(), KeresError> {
        validate_account_id(account_id)?;
        let body = serde_json::json!({ "enabled": enabled });
        let response = self.patch(
            api_key,
            &format!("/connected_accounts/{}/status", url_encode(account_id)),
            body,
        )?;
        drain(response);
        Ok(())
    }

    fn revoke_account(&self, api_key: &str, account_id: &str) -> Result<(), KeresError> {
        validate_account_id(account_id)?;
        let response = self.post(
            api_key,
            &format!("/connected_accounts/{}/revoke", url_encode(account_id)),
            serde_json::json!({}),
            CALL_TIMEOUT,
        )?;
        drain(response);
        Ok(())
    }

    #[cfg(test)]
    fn debug_raw(
        &self,
        api_key: &str,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, KeresError> {
        let response = match method.trim().to_ascii_uppercase().as_str() {
            "GET" => self.get(api_key, path, CALL_TIMEOUT)?,
            "DELETE" => self.delete(api_key, path)?,
            _ => self.post(
                api_key,
                path,
                body.unwrap_or(serde_json::Value::Null),
                CALL_TIMEOUT,
            )?,
        };
        read_json(response)
    }
}

/// Account-listing path. v3.1 filters are plural arrays (`user_ids`,
/// `toolkit_slugs`, `statuses`); the singular `user_id` is rejected, and an
/// unfiltered list returns the whole project (what single-user desktop
/// wants — website-created accounts included).
fn accounts_path(user_id: Option<&str>) -> String {
    match user_id.filter(|id| !id.trim().is_empty()) {
        Some(user) => format!("/connected_accounts?user_ids={}", url_encode(user)),
        None => "/connected_accounts".to_string(),
    }
}

// --- parsing (lenient: multiple upstream shapes) ------------------------------

fn read_json(response: TransportResponse) -> Result<serde_json::Value, KeresError> {
    match response {
        TransportResponse::Http(response) => read_json_http(response),
        TransportResponse::Json(value) => Ok(value),
    }
}

fn read_json_http(response: ureq::Response) -> Result<serde_json::Value, KeresError> {
    response.into_json::<serde_json::Value>().map_err(|error| {
        KeresError::connector_provider_error(format!("unreadable response from Composio ({error})"))
    })
}

fn drain(response: TransportResponse) {
    if let TransportResponse::Http(response) = response {
        let _ = response.into_string();
    }
}

/// Accepts `{items: [...]}`, `{data: [...]}`, or a bare array.
fn array_items(body: &serde_json::Value) -> Vec<&serde_json::Value> {
    if let Some(items) = body.get("items").and_then(|value| value.as_array()) {
        return items.iter().collect();
    }
    if let Some(items) = body.get("data").and_then(|value| value.as_array()) {
        return items.iter().collect();
    }
    if let Some(items) = body.as_array() {
        return items.iter().collect();
    }
    Vec::new()
}

fn string_field(item: &serde_json::Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = item.get(*key).and_then(|value| value.as_str()) {
            if !value.trim().is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn parse_tool_list(body: &serde_json::Value) -> Vec<ToolInfo> {
    array_items(body)
        .iter()
        .filter_map(|item| parse_tool(item))
        .collect()
}

fn parse_toolkit_list(body: &serde_json::Value) -> Vec<ToolkitInfo> {
    array_items(body)
        .into_iter()
        .filter_map(|item| {
            let slug = string_field(item, &["slug"])?;
            Some(ToolkitInfo {
                slug,
                name: string_field(item, &["name"]).unwrap_or_default(),
            })
        })
        .collect()
}

fn parse_tool(item: &serde_json::Value) -> Option<ToolInfo> {
    // v3.1 shape: {slug, name (display), description, toolkit: {slug, name},
    // input_parameters}. Older shapes are tolerated where unambiguous.
    let slug = string_field(item, &["slug", "tool_slug"])?;
    let toolkit = item
        .get("toolkit")
        .and_then(|toolkit| {
            toolkit
                .as_str()
                .map(str::to_string)
                .or_else(|| string_field(toolkit, &["slug"]))
        })
        .or_else(|| string_field(item, &["toolkit_slug", "appName", "app_name"]))
        .unwrap_or_else(|| toolkit_from_slug(&slug));
    let description = string_field(item, &["description", "human_description"]).unwrap_or_default();
    let input_schema = item
        .get("input_parameters")
        .or_else(|| item.get("input_schema"))
        .or_else(|| item.get("parameters"))
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let action_class = ToolActionClass::classify_slug(&slug);
    Some(ToolInfo {
        slug,
        toolkit,
        name: string_field(item, &["name", "display_name"]).unwrap_or_default(),
        description,
        input_schema,
        action_class,
    })
}

fn toolkit_from_slug(slug: &str) -> String {
    // GMAIL_GET_PROFILE → gmail. Best-effort label only.
    slug.split('_')
        .next()
        .unwrap_or("unknown")
        .to_ascii_lowercase()
}

fn parse_account_list(body: &serde_json::Value) -> Vec<ConnectedAccount> {
    array_items(body)
        .into_iter()
        .filter_map(parse_account)
        .collect()
}

fn parse_account(item: &serde_json::Value) -> Option<ConnectedAccount> {
    // v3.1 shape: {id, toolkit: {slug}, auth_config: {id}, status}. The
    // `toolkit` object form is authoritative; flat strings are tolerated.
    let id = string_field(item, &["id", "nanoid"])?;
    let toolkit = item
        .get("toolkit")
        .and_then(|toolkit| {
            toolkit
                .as_str()
                .map(str::to_string)
                .or_else(|| string_field(toolkit, &["slug"]))
        })
        .or_else(|| string_field(item, &["toolkit_slug", "appName", "app_name"]))
        .unwrap_or_else(|| "unknown".to_string());
    let status_raw = string_field(item, &["status", "state"]).unwrap_or_default();
    let auth_config_id = item
        .get("auth_config")
        .and_then(|config| string_field(config, &["id"]))
        .or_else(|| string_field(item, &["auth_config_id", "authConfigId"]));
    Some(ConnectedAccount {
        id,
        toolkit,
        status: AccountStatus::from_wire(&status_raw),
        auth_config_id,
        is_disabled: item
            .get("is_disabled")
            .and_then(|value| value.as_bool())
            .unwrap_or(false),
    })
}

fn parse_auth_config_list(body: &serde_json::Value) -> Vec<AuthConfig> {
    array_items(body)
        .into_iter()
        .filter_map(parse_auth_config)
        .collect()
}

fn parse_auth_config(item: &serde_json::Value) -> Option<AuthConfig> {
    let id = string_field(item, &["id", "uuid"])?;
    let toolkit = item
        .get("toolkit")
        .and_then(|toolkit| {
            toolkit
                .as_str()
                .map(str::to_string)
                .or_else(|| string_field(toolkit, &["slug"]))
        })
        .or_else(|| string_field(item, &["toolkit_slug"]))
        .unwrap_or_else(|| "unknown".to_string());
    Some(AuthConfig {
        id,
        toolkit,
        name: string_field(item, &["name"]).unwrap_or_default(),
        auth_scheme: string_field(item, &["auth_scheme", "authScheme"]).unwrap_or_default(),
        is_composio_managed: item
            .get("is_composio_managed")
            .and_then(|value| value.as_bool())
            .unwrap_or(false),
        status: string_field(item, &["status"]).unwrap_or_default(),
    })
}

/// Parses the 201 create-auth-config shape:
/// `{toolkit: {slug}, auth_config: {id, auth_scheme, is_composio_managed}}`.
/// The response carries no name/status; the config is freshly created by us,
/// so it is recorded ENABLED — and the immediately following link call
/// fails honestly if Composio disagrees.
fn parse_created_auth_config(body: &serde_json::Value, toolkit: &str) -> Option<AuthConfig> {
    let config = body.get("auth_config")?;
    let id = string_field(config, &["id"])?;
    Some(AuthConfig {
        id,
        toolkit: body
            .get("toolkit")
            .and_then(|toolkit| string_field(toolkit, &["slug"]))
            .unwrap_or_else(|| toolkit.to_string()),
        name: string_field(config, &["name"]).unwrap_or_default(),
        auth_scheme: string_field(config, &["auth_scheme", "authScheme"]).unwrap_or_default(),
        is_composio_managed: config
            .get("is_composio_managed")
            .and_then(|value| value.as_bool())
            .unwrap_or(true),
        status: "ENABLED".to_string(),
    })
}

/// Parses `GET /toolkits/{slug}` into sign-in options. Lenient by design:
/// Composio versions field names across releases, so every lookup tolerates
/// aliases; unknown auth modes are kept (surfaced as guidance upstream),
/// and a toolkit with no usable detail still reports its managed flag.
fn parse_toolkit_auth(body: &serde_json::Value, slug: &str) -> Option<ToolkitAuth> {
    use super::model::normalize_auth_mode;
    let slug = string_field(body, &["slug"]).unwrap_or_else(|| slug.to_string());
    let name = string_field(body, &["name"]).unwrap_or_else(|| slug.clone());
    let managed_oauth = body
        .get("composio_managed_auth_schemes")
        .and_then(|value| value.as_array())
        .map(|schemes| {
            schemes.iter().any(|scheme| {
                matches!(
                    normalize_auth_mode(scheme.as_str().unwrap_or_default()).as_str(),
                    "OAUTH2" | "OAUTH1"
                )
            })
        })
        .unwrap_or(false);
    let mut methods = Vec::new();
    if let Some(details) = body
        .get("auth_config_details")
        .and_then(|value| value.as_array())
    {
        for detail in details {
            let mode = normalize_auth_mode(
                &string_field(detail, &["mode", "auth_scheme", "authScheme"]).unwrap_or_default(),
            );
            if mode.is_empty() || mode.len() > super::model::MAX_AUTH_MODE_LEN {
                continue;
            }
            let fields_node = detail.get("fields");
            let initiation =
                fields_node.and_then(|fields| fields.get("connected_account_initiation"));
            let mut fields = Vec::new();
            if let Some(initiation) = initiation {
                for (required, key) in [(true, "required"), (false, "optional")] {
                    if let Some(list) = initiation.get(key).and_then(|value| value.as_array()) {
                        for item in list {
                            if let Some(field) = parse_auth_field(item, required) {
                                if !fields
                                    .iter()
                                    .any(|seen: &AuthField| seen.name == field.name)
                                {
                                    fields.push(field);
                                }
                            }
                        }
                    }
                }
            }
            // Config-creation requirements decide whether an unmanaged
            // OAuth method is one-clickable (empty = yes) or needs the
            // user's own app credentials first (dashboard trip).
            let mut creation_required = Vec::new();
            if let Some(required) = fields_node
                .and_then(|fields| fields.get("auth_config_creation"))
                .and_then(|creation| creation.get("required"))
                .and_then(|value| value.as_array())
            {
                for item in required {
                    if let Some(name) =
                        string_field(item, &["name", "key", "field_name", "fieldName", "id"])
                    {
                        if !creation_required.iter().any(|seen: &String| seen == &name) {
                            creation_required.push(name);
                        }
                    }
                }
            }
            methods.push(AuthMethod {
                mode,
                name: string_field(detail, &["name", "display_name", "displayName"])
                    .unwrap_or_default(),
                hint_url: string_field(detail, &["auth_hint_url", "authHintUrl"]),
                fields,
                creation_required,
            });
        }
    }
    Some(ToolkitAuth {
        slug,
        name,
        managed_oauth,
        methods,
        guide_url: string_field(body, &["auth_guide_url", "authGuideUrl"]),
    })
}

/// One field descriptor from `connected_account_initiation.required[]` /
/// `.optional[]`. Shapes vary (`{name, display_name, required, is_secret}`
/// and older variants); unrecognized items are skipped rather than guessed.
fn parse_auth_field(item: &serde_json::Value, required: bool) -> Option<AuthField> {
    use super::model::field_looks_secret;
    let name = string_field(item, &["name", "key", "field_name", "fieldName", "id"])?;
    if name.len() > super::model::MAX_CREDENTIAL_FIELD_NAME_LEN {
        return None;
    }
    let label = string_field(
        item,
        &[
            "display_name",
            "displayName",
            "label",
            "title",
            "description",
            "helper_text",
        ],
    )
    .unwrap_or_else(|| name.clone());
    let flagged = item
        .get("is_secret")
        .or_else(|| item.get("secret"))
        .or_else(|| item.get("is_sensitive"))
        .or_else(|| item.get("sensitive"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let item_required = item
        .get("required")
        .or_else(|| item.get("is_required"))
        .and_then(|value| value.as_bool())
        .unwrap_or(required);
    Some(AuthField {
        secret: field_looks_secret(&name, flagged),
        label,
        name,
        required: item_required,
    })
}

/// Parses the 201 create-account shape: `{id, status}` plus the
/// `connectionData.val.status` variant. The response carries no toolkit, so
/// the requested slug labels the account; credential values in `val` are
/// never read — only identifiers and status cross this boundary.
fn parse_created_account(body: &serde_json::Value, toolkit: &str) -> Option<ConnectedAccount> {
    let id = string_field(body, &["id", "connected_account_id", "nanoid"])?;
    let status_raw = string_field(body, &["status", "state"]).unwrap_or_else(|| {
        body.get("connectionData")
            .and_then(|data| data.get("val"))
            .and_then(|val| string_field(val, &["status"]))
            .or_else(|| {
                body.get("connectionData")
                    .and_then(|data| string_field(data, &["status"]))
            })
            .unwrap_or_default()
    });
    Some(ConnectedAccount {
        id,
        toolkit: toolkit.to_string(),
        status: AccountStatus::from_wire(&status_raw),
        auth_config_id: None,
        is_disabled: false,
    })
}

fn parse_link_session(body: &serde_json::Value) -> Option<LinkSession> {
    // v3.1 responds 201 with {link_token, redirect_url, expires_at,
    // connected_account_id} — there is no separate session id. The
    // connected account id doubles as the poll key (it transitions
    // INITIALIZING → ACTIVE once the user authorizes).
    let id = string_field(
        body,
        &["connected_account_id", "id", "session_id", "link_token"],
    )?;
    let redirect_url = string_field(body, &["redirect_url", "redirectUrl", "url"])?;
    Some(LinkSession { id, redirect_url })
}

fn parse_execute_result(body: &serde_json::Value) -> ExecuteResult {
    if let Some(result) = body.get("result") {
        return ExecuteResult {
            successful: body
                .get("successful")
                .and_then(|value| value.as_bool())
                .unwrap_or(true),
            data: result.clone(),
            error: string_field(body, &["error", "error_message"]),
            error_code: string_field(body, &["error_code"]),
        };
    }
    // Error envelope without a result.
    if string_field(body, &["error", "error_message", "message"]).is_some() {
        return ExecuteResult {
            successful: false,
            data: serde_json::Value::Null,
            error: string_field(body, &["error", "error_message", "message"]),
            error_code: string_field(body, &["error_code", "code"]),
        };
    }
    ExecuteResult {
        successful: true,
        data: body.clone(),
        error: None,
        error_code: None,
    }
}

// --- validation + error mapping ------------------------------------------------

fn validate_slug(slug: &str) -> Result<(), KeresError> {
    if slug.trim().is_empty() || slug.len() > super::model::MAX_TOOL_SLUG_LEN {
        return Err(KeresError::connector_invalid_request(
            "the tool reference is invalid",
        ));
    }
    Ok(())
}

fn validate_account_id(account_id: &str) -> Result<(), KeresError> {
    if account_id.trim().is_empty() || account_id.len() > super::model::MAX_ACCOUNT_ID_LEN {
        return Err(KeresError::connector_invalid_request(
            "the connected account reference is invalid",
        ));
    }
    Ok(())
}

/// Minimal percent-encoding for path/query segments (no new dependencies).
fn url_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Normalizes transport failures. Status errors become Keres connector codes;
/// transport errors become timeout vs network by message sniffing (ureq does
/// not surface timeout as a distinct variant in v2).
fn map_transport_error(error: ureq::Error, operation: &str) -> KeresError {
    match error {
        ureq::Error::Status(status, response) => {
            // v3.1 error envelope is nested: {error: {message, code, slug}}.
            let detail = response
                .into_string()
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|body| {
                    body.get("error")
                        .and_then(|error| error.get("message").or_else(|| error.get("slug")))
                        .or_else(|| body.get("message"))
                        .and_then(|value| value.as_str())
                        .map(str::to_string)
                })
                .filter(|text| !text.trim().is_empty() && !looks_like_secret(text))
                .map(|text| truncate_detail(&text))
                .unwrap_or_else(|| format!("HTTP {status}"));
            // The response body may carry key-adjacent text; never echo it.
            match super::model::ConnectorCode::from_http_status(status) {
                super::model::ConnectorCode::AuthRequired => {
                    KeresError::connector_auth_required(auth_detail(&detail, status))
                }
                super::model::ConnectorCode::RateLimited => {
                    KeresError::connector_rate_limited(None)
                }
                super::model::ConnectorCode::InvalidRequest => {
                    KeresError::connector_invalid_request(detail)
                }
                super::model::ConnectorCode::NotFound => KeresError::connector_not_found(detail),
                _ => KeresError::connector_provider_error(format!("{operation} failed ({detail})")),
            }
        }
        ureq::Error::Transport(transport) => {
            let text = transport.to_string().to_ascii_lowercase();
            if text.contains("timed out") || text.contains("timeout") {
                KeresError::connector_timeout(operation)
            } else {
                KeresError::connector_network_error(truncate_detail(&transport.to_string()))
            }
        }
    }
}

/// Human-actionable auth failure text. Composio's own reason (e.g.
/// "Invalid API key") is classified, never echoed: provider messages may
/// embed redacted key fragments, so only the recognized signal travels on,
/// plus the exact next step. Anything unrecognized stays generic rather
/// than leaking an unexpected payload.
pub(crate) fn auth_detail(detail: &str, status: u16) -> String {
    let lower = detail.to_ascii_lowercase();
    if lower.contains("invalid api key")
        || lower.contains("invalid_api_key")
        || lower.contains("apikey_invalid")
    {
        "Composio rejected the saved project key as invalid — use the Platform project key (dashboard: Platform → your project → Settings → API Keys), not the personal “For you” key. Re-copy the FULL value and save it again; partial pastes are the other usual cause.".to_string()
    } else if status == 403 {
        "access was refused for the configured key or account".to_string()
    } else {
        "the configured key was rejected; reconnect in Settings → Integrations".to_string()
    }
}

/// Refuses to propagate anything shaped like credential material.
fn looks_like_secret(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "api_key",
        "apikey",
        "x-api-key",
        "bearer ",
        "secret",
        "token=",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn truncate_detail(text: &str) -> String {
    const LIMIT: usize = 240;
    let mut out: String = text.chars().take(LIMIT).collect();
    if text.chars().count() > LIMIT {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_parsing_accepts_multiple_shapes() {
        let body = serde_json::json!({
            "items": [
                {"slug": "SLACK_SEND_MESSAGE", "toolkit_slug": "slack", "description": "Send"},
                {"tool_slug": "GMAIL_GET_PROFILE", "appName": "gmail"},
            ]
        });
        let tools = parse_tool_list(&body);
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].toolkit, "slack");
        assert_eq!(tools[0].action_class, ToolActionClass::Write);
        assert_eq!(tools[1].toolkit, "gmail");
        assert_eq!(tools[1].action_class, ToolActionClass::Read);
    }

    #[test]
    fn bare_array_shape_parses() {
        let body = serde_json::json!([{"slug": "X_LIST_Y"}]);
        assert_eq!(parse_tool_list(&body).len(), 1);
    }

    #[test]
    fn toolkit_parsing_reads_slug_and_name() {
        let body = serde_json::json!({
            "items": [
                {"slug": "gmail", "name": "Gmail"},
                {"slug": "slack", "name": "Slack"},
            ],
            "next_cursor": None::<String>,
        });
        let toolkits = parse_toolkit_list(&body);
        assert_eq!(toolkits.len(), 2);
        assert_eq!(toolkits[0].name, "Gmail");
    }

    #[test]
    fn toolkit_auth_parsing_reads_sign_in_options() {
        // Apify-shaped detail: no managed OAuth, one API-key method with
        // initiation fields. This is the shape that used to dead-end.
        let body = serde_json::json!({
            "slug": "apify",
            "name": "Apify",
            "composio_managed_auth_schemes": [],
            "auth_config_details": [
                {
                    "mode": "api_key",
                    "name": "API Key",
                    "auth_hint_url": "https://console.apify.com/account/integrations",
                    "fields": {
                        "auth_config_creation": {"required": [], "optional": []},
                        "connected_account_initiation": {
                            "required": [
                                {"name": "api_key", "display_name": "API token", "is_secret": true}
                            ],
                            "optional": [
                                {"name": "base_url", "display_name": "Base URL"}
                            ],
                        },
                    },
                },
                {
                    "mode": "oauth2",
                    "name": "OAuth2",
                    "fields": {
                        "connected_account_initiation": {"required": [], "optional": []},
                    },
                },
            ],
        });
        let auth = parse_toolkit_auth(&body, "apify").unwrap();
        assert!(!auth.managed_oauth);
        let credential: Vec<&AuthMethod> = auth.credential_methods().collect();
        assert_eq!(credential.len(), 1);
        assert_eq!(credential[0].mode, "API_KEY");
        assert_eq!(
            credential[0].hint_url.as_deref(),
            Some("https://console.apify.com/account/integrations")
        );
        assert_eq!(credential[0].fields.len(), 2);
        assert_eq!(credential[0].fields[0].name, "api_key");
        assert_eq!(credential[0].fields[0].label, "API token");
        assert!(credential[0].fields[0].secret);
        assert!(credential[0].fields[0].required);
        assert!(!credential[0].fields[1].required);
        assert!(credential[0].creation_required.is_empty());
        // Managed schemes flag an OAuth service.
        let managed = serde_json::json!({
            "slug": "slack",
            "name": "Slack",
            "composio_managed_auth_schemes": ["OAUTH2"],
        });
        let slack = parse_toolkit_auth(&managed, "slack").unwrap();
        assert!(slack.managed_oauth);
        assert_eq!(slack.credential_methods().count(), 0);
    }

    #[test]
    fn created_account_parsing_reads_id_and_status() {
        let flat = serde_json::json!({"id": "ca_9", "status": "ACTIVE"});
        let account = parse_created_account(&flat, "apify").unwrap();
        assert_eq!(account.id, "ca_9");
        assert_eq!(account.toolkit, "apify");
        assert_eq!(account.status, AccountStatus::Active);
        // Nested connectionData variant; credential values are never read.
        let nested = serde_json::json!({
            "connected_account_id": "ca_10",
            "connectionData": {"authScheme": "API_KEY", "val": {"status": "ACTIVE", "api_key": "sk-live-should-never-be-read"}},
        });
        let account = parse_created_account(&nested, "apify").unwrap();
        assert_eq!(account.id, "ca_10");
        assert_eq!(account.status, AccountStatus::Active);
        assert!(parse_created_account(&serde_json::json!({}), "apify").is_none());
    }

    #[test]
    fn account_parsing_normalizes_status() {
        let body = serde_json::json!({
            "items": [
                {"id": "ca_1", "toolkit_slug": "slack", "status": "ACTIVE"},
                {"id": "ca_2", "toolkit": "gmail", "status": "EXPIRED"},
            ]
        });
        let accounts = parse_account_list(&body);
        assert_eq!(accounts.len(), 2);
        assert!(accounts[0].is_usable());
        assert!(!accounts[1].is_usable());
    }

    #[test]
    fn account_parsing_reads_v31_nested_shapes() {
        // Exact v3.1 shape: toolkit/auth_config are objects, status may be
        // transitional while the user is on the hosted OAuth page.
        let body = serde_json::json!({
            "items": [
                {
                    "id": "ca_1",
                    "toolkit": {"slug": "slack"},
                    "auth_config": {"id": "ac_1", "auth_scheme": "OAUTH2"},
                    "status": "ACTIVE",
                },
                {
                    "id": "ca_2",
                    "toolkit": {"slug": "gmail"},
                    "auth_config": {"id": "ac_2", "auth_scheme": "OAUTH2"},
                    "status": "INITIALIZING",
                },
            ]
        });
        let accounts = parse_account_list(&body);
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].toolkit, "slack");
        assert_eq!(accounts[0].auth_config_id.as_deref(), Some("ac_1"));
        assert!(accounts[0].is_usable());
        // Transitional: not usable yet, not an error either.
        assert_eq!(accounts[1].status, AccountStatus::Connecting);
        assert!(!accounts[1].is_usable());
    }

    #[test]
    fn tool_parsing_reads_v31_nested_shapes() {
        let body = serde_json::json!({
            "items": [
                {
                    "slug": "SLACK_SEND_MESSAGE",
                    "name": "Send a message",
                    "description": "Sends a message",
                    "toolkit": {"slug": "slack", "name": "Slack"},
                    "input_parameters": {"type": "object"},
                },
            ]
        });
        let tools = parse_tool_list(&body);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].toolkit, "slack");
        assert_eq!(tools[0].name, "Send a message");
        assert_eq!(tools[0].input_schema["type"], "object");
    }

    #[test]
    fn link_parsing_accepts_the_v31_201_shape() {
        // v3.1 has no session id: the connected account id is the poll key.
        let body = serde_json::json!({
            "link_token": "lt_1",
            "redirect_url": "https://connect.example/abc",
            "expires_at": "2026-01-01T00:00:00Z",
            "connected_account_id": "ca_9",
        });
        let session = parse_link_session(&body).expect("link parses");
        assert_eq!(session.id, "ca_9");
        assert_eq!(session.redirect_url, "https://connect.example/abc");
    }

    #[test]
    fn created_auth_config_parsing_reads_the_201_shape() {
        let body = serde_json::json!({
            "toolkit": {"slug": "slack"},
            "auth_config": {
                "id": "ac_new",
                "auth_scheme": "OAUTH2",
                "is_composio_managed": true,
            },
        });
        let config = parse_created_auth_config(&body, "slack").expect("create parses");
        assert_eq!(config.id, "ac_new");
        assert_eq!(config.toolkit, "slack");
        assert!(config.is_oauth() && config.is_enabled());
        assert!(parse_created_auth_config(&serde_json::json!({}), "slack").is_none());
    }

    #[test]
    fn auth_config_parsing_reads_v31_shapes() {
        let body = serde_json::json!({
            "items": [
                {
                    "id": "ac_1",
                    "toolkit": {"slug": "slack"},
                    "name": "Slack OAuth",
                    "auth_scheme": "OAUTH2",
                    "is_composio_managed": true,
                    "status": "ENABLED",
                },
                {
                    "id": "ac_2",
                    "toolkit": {"slug": "slack"},
                    "name": "Slack API key",
                    "auth_scheme": "API_KEY",
                    "is_composio_managed": false,
                    "status": "DISABLED",
                },
            ]
        });
        let configs = parse_auth_config_list(&body);
        assert_eq!(configs.len(), 2);
        assert!(configs[0].is_enabled() && configs[0].is_oauth());
        assert!(!configs[1].is_enabled() && !configs[1].is_oauth());
    }

    #[test]
    fn execute_result_parses_success_and_error_envelopes() {
        let ok = parse_execute_result(&serde_json::json!({"result": {"id": "1"}}));
        assert!(ok.successful);
        let err = parse_execute_result(&serde_json::json!({"error": "boom"}));
        assert!(!err.successful);
        assert_eq!(err.error.as_deref(), Some("boom"));
    }

    #[test]
    fn secret_shaped_details_are_suppressed() {
        assert!(looks_like_secret("invalid x-api-key header value"));
        assert!(!looks_like_secret("HTTP 400"));
    }

    #[test]
    fn auth_failures_name_the_cause_without_echoing_key_fragments() {
        // Exact live shape (key fragment already redacted upstream).
        let message = auth_detail("Invalid API key: ck_**t2Om", 401);
        assert!(message.contains("invalid"));
        assert!(message.contains("Platform project key"));
        assert!(message.contains("FULL value"));
        assert!(!message.contains("ck_"));
        assert!(!message.contains("t2Om"));
        // Unrecognized auth failures stay generic, never echoing payloads.
        let generic = auth_detail("HTTP 401", 401);
        assert!(generic.contains("rejected"));
        assert!(!generic.contains("HTTP"));
        let forbidden = auth_detail("anything", 403);
        assert!(forbidden.contains("refused"));
    }

    #[test]
    fn account_listing_is_unfiltered_by_default() {
        assert_eq!(accounts_path(None), "/connected_accounts");
        assert_eq!(accounts_path(Some("  ")), "/connected_accounts");
        assert_eq!(
            accounts_path(Some("keres-local-user")),
            "/connected_accounts?user_ids=keres-local-user"
        );
    }

    #[test]
    fn account_parsing_reads_the_disabled_flag() {
        let body = serde_json::json!({
            "items": [
                {"id": "ca_1", "toolkit": {"slug": "gmail"}, "status": "ACTIVE"},
                {"id": "ca_2", "toolkit": {"slug": "gmail"}, "status": "ACTIVE", "is_disabled": true},
            ]
        });
        let accounts = parse_account_list(&body);
        assert!(accounts[0].is_usable());
        // ACTIVE but disabled: not usable, distinctly so.
        assert!(!accounts[1].is_usable());
        assert!(accounts[1].is_disabled);
    }

    #[test]
    fn url_encoding_leaves_slugs_intact() {
        assert_eq!(url_encode("SLACK_SEND_MESSAGE"), "SLACK_SEND_MESSAGE");
        assert_eq!(url_encode("a b"), "a%20b");
    }
}
