//! Typed HTTP request spec used by workflow `http` steps.

use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

fn default_method() -> String {
    "GET".to_string()
}
fn default_timeout() -> u64 {
    15_000
}
fn default_max_bytes() -> usize {
    256_000
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpRequestSpec {
    #[serde(default = "default_method")]
    pub method: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
    #[serde(default = "default_max_bytes")]
    pub max_bytes: usize,
    #[serde(default)]
    pub allow_private: bool,
}

impl HttpRequestSpec {
    pub fn validate(&self) -> Result<(), String> {
        let method = self.method.trim().to_ascii_uppercase();
        if !["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"].contains(&method.as_str()) {
            return Err(format!("HTTP method '{}' is not allowed", self.method));
        }
        if self.url.trim().is_empty() {
            return Err("http step needs a url".to_string());
        }
        let lower = self.url.trim().to_ascii_lowercase();
        if !lower.starts_with("{{")
            && !(lower.starts_with("http://") || lower.starts_with("https://"))
        {
            return Err("http url must be http(s) or a {{variable}} template".to_string());
        }
        if self.headers.len() > 40 {
            return Err("at most 40 HTTP headers are allowed".to_string());
        }
        for (key, value) in &self.headers {
            if key.is_empty()
                || key.len() > 200
                || key.chars().any(char::is_control)
                || key.contains(':')
            {
                return Err("invalid HTTP header name".to_string());
            }
            if value.contains('\r') || value.contains('\n') {
                return Err("HTTP header values cannot contain CR/LF".to_string());
            }
        }
        if self.body.as_ref().is_some_and(|b| b.len() > 1_000_000) {
            return Err("HTTP body exceeds 1 MB".to_string());
        }
        if self.timeout_ms > 60_000 {
            return Err("HTTP timeout exceeds 60s".to_string());
        }
        if self.max_bytes == 0 || self.max_bytes > 1_048_576 {
            return Err("HTTP maxBytes must be 1..1048576".to_string());
        }
        if (method == "GET" || method == "HEAD")
            && self.body.as_deref().is_some_and(|b| !b.trim().is_empty())
        {
            return Err("GET/HEAD http steps cannot carry a body".to_string());
        }
        Ok(())
    }
}

pub fn private_host(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let host = lower
        .split("://")
        .nth(1)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    let host = host.trim_matches(['[', ']']);
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "127.0.0.1"
        || host == "::1"
        || host == "0.0.0.0"
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
        || host.split('.').next() == Some("172")
            && host
                .split('.')
                .nth(1)
                .and_then(|o| o.parse::<u8>().ok())
                .is_some_and(|o| (16..=31).contains(&o))
}

/// Executes one bounded HTTP request and returns the response envelope used by
/// both the MCP tool and HTTP workflow steps.
pub fn execute(spec: &HttpRequestSpec) -> Result<Value, String> {
    let method = spec.method.trim().to_ascii_uppercase();
    let url = spec.url.trim();
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("http url must be http(s)".to_string());
    }
    if !spec.allow_private && private_host(url) {
        return Err("refusing private/loopback URL unless allowPrivate=true".to_string());
    }
    let timeout = Duration::from_millis(spec.timeout_ms.clamp(1_000, 60_000));
    let max_bytes = spec.max_bytes.clamp(1, 1_048_576);
    let agent = ureq::AgentBuilder::new().timeout(timeout).build();
    let mut request = agent.request(&method, url);
    for (key, value) in &spec.headers {
        request = request.set(key, value);
    }
    let has_type = spec
        .headers
        .keys()
        .any(|k| k.eq_ignore_ascii_case("content-type"));
    let body = spec
        .body
        .as_deref()
        .filter(|b| !b.is_empty() && method != "GET" && method != "HEAD");
    let response = if let Some(body) = body {
        if !has_type {
            request = request.set("Content-Type", "application/json");
        }
        request.send_string(body)
    } else {
        request.call()
    };
    let (status, response) = match response {
        Ok(resp) => (resp.status(), resp),
        Err(ureq::Error::Status(code, resp)) => (code, resp),
        Err(ureq::Error::Transport(transport)) => {
            return Err(format!("HTTP transport failed: {transport}"))
        }
    };
    let mut headers = serde_json::Map::new();
    for name in response.headers_names().into_iter().take(40) {
        if let Some(value) = response.header(&name) {
            headers.insert(name, json!(value.chars().take(500).collect::<String>()));
        }
    }
    let mut buf = Vec::new();
    let _ = response
        .into_reader()
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut buf);
    let truncated = buf.len() > max_bytes;
    if truncated {
        buf.truncate(max_bytes);
    }
    Ok(json!({
        "status": status,
        "headers": headers,
        "body": String::from_utf8_lossy(&buf),
        "truncated": truncated,
        "url": url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_methods_and_private_hosts() {
        let mut spec = HttpRequestSpec {
            method: "GET".into(),
            url: "https://example.com".into(),
            headers: BTreeMap::new(),
            body: None,
            timeout_ms: 15_000,
            max_bytes: 256_000,
            allow_private: false,
        };
        assert!(spec.validate().is_ok());
        assert!(private_host("http://127.0.0.1:8080/x"));
        assert!(private_host("http://172.20.1.1/x"));
        spec.method = "TRACE".into();
        assert!(spec.validate().is_err());
    }
}
