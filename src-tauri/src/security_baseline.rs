//! Stage 16 security-baseline regression tests.
//!
//! These tests guard configuration-level security properties that live
//! outside Rust source: the Tauri webview CSP and the IPC capability file.
//! They fail loudly if a future edit silently weakens either surface.
//!
//! The CSP contract:
//!
//! - `default-src 'self'` and `script-src 'self'` — no remote or eval'd code;
//!   Tauri injects nonces/hashes for its own bootstrap scripts when a CSP is
//!   configured (asset CSP modification stays enabled).
//! - `img-src` carries `data:`/`blob:` because page screenshots render as
//!   data URLs in the automation console.
//! - `connect-src` carries the Tauri IPC transports (`ipc:` on Linux/macOS,
//!   `http://ipc.localhost` on Windows); the dev variant additionally allows
//!   the Vite HMR websocket, which must never leak into the production CSP.
//! - `object-src 'none'`, `base-uri 'self'` — plugin/embed hardening.

#[cfg(test)]
mod tests {
    const TAURI_CONF: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json"));
    const CAPABILITIES_DEFAULT: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/capabilities/default.json"
    ));

    #[test]
    fn production_csp_is_present_and_strict() {
        let config: serde_json::Value = serde_json::from_str(TAURI_CONF).unwrap();
        let csp = config["app"]["security"]["csp"]
            .as_str()
            .expect("production csp must be set (Stage 16); null is not acceptable");

        for directive in [
            "default-src 'self'",
            "script-src 'self'",
            "style-src 'self' 'unsafe-inline'",
            "img-src 'self' data: blob:",
            "connect-src 'self' ipc: http://ipc.localhost",
            "object-src 'none'",
            "base-uri 'self'",
        ] {
            assert!(
                csp.contains(directive),
                "CSP must contain {directive:?} — found: {csp}"
            );
        }
        // No wildcard or remote origins anywhere in the policy.
        for forbidden in ["http://*", "https://*", "*."] {
            assert!(
                !csp.contains(forbidden),
                "CSP must not contain {forbidden:?}"
            );
        }
    }

    #[test]
    fn dev_csp_differs_only_by_the_hmr_socket() {
        let config: serde_json::Value = serde_json::from_str(TAURI_CONF).unwrap();
        let dev = config["app"]["security"]["devCsp"]
            .as_str()
            .expect("devCsp must be set so development does not run without a policy");
        assert!(
            dev.contains("ws://localhost:1420"),
            "devCsp exists to allow the Vite HMR socket"
        );
        // The production policy must not have picked up dev-only grants.
        let prod = config["app"]["security"]["csp"].as_str().unwrap();
        assert!(!prod.contains("ws://"));
    }

    #[test]
    fn ipc_capabilities_stay_minimal() {
        let capabilities: serde_json::Value = serde_json::from_str(CAPABILITIES_DEFAULT).unwrap();
        let permissions = capabilities["permissions"].as_array().unwrap();
        // Reviewed capability surface: core + log defaults, plus the dialog
        // plugin needed by the Human Recorder's real OS file browser for
        // Read/Write file tools, plus the single opener:allow-open-url grant
        // (Stage 25: Tauri blocks new windows, so Composio sign-in links
        // need the system browser; the frontend only opens https, and the
        // scope below mirrors that — least privilege, NOT the opener
        // default set, so no reveal-in-explorer).
        // Anything beyond this requires an explicit security review
        // (AGENTS §20).
        let names: Vec<&str> = permissions
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .or_else(|| value.get("identifier").and_then(|id| id.as_str()))
                    .unwrap()
            })
            .collect();
        assert_eq!(
            names,
            vec![
                "core:default",
                "log:default",
                "dialog:default",
                "opener:allow-open-url"
            ]
        );
        // The opener grant must stay scoped to https URLs only.
        let opener = permissions
            .iter()
            .find(|value| {
                value.get("identifier").and_then(|id| id.as_str()) == Some("opener:allow-open-url")
            })
            .expect("opener grant must exist");
        let allows = opener["allow"]
            .as_array()
            .expect("opener grant must carry a URL scope");
        assert!(
            allows
                .iter()
                .any(|entry| entry.get("url").and_then(|u| u.as_str()) == Some("https://**")),
            "opener scope must allow https URLs (sign-in portal, checkout)"
        );
        assert!(
            allows.iter().all(|entry| entry
                .get("url")
                .and_then(|u| u.as_str())
                .is_some_and(|u| u.starts_with("https://"))),
            "opener scope must never include non-https schemes"
        );
    }
}
