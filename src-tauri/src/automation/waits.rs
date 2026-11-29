//! Waiting, URL safety, and condition helpers (Stage 10).
//!
//! Keres prefers condition-based waiting over arbitrary delays. These helpers
//! back the `WaitFor*` operations and are also used by the Automation Manager's
//! action pipeline for cancellation/timeout enforcement.

use crate::automation::model::UrlPattern;
use crate::errors::KeresError;

/// Validates a navigation URL against the Keres scheme policy. Only http/https
/// (and the harmless `about:blank` used by page creation) are allowed by
/// default; `javascript:`, `file:`, and `data:` never receive the same trust.
pub fn validate_navigation_url(url: &str) -> Result<(), KeresError> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(KeresError::invalid_url("the URL is empty"));
    }
    let allowed = trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed == "about:blank";
    if !allowed {
        return Err(KeresError::invalid_url(trimmed));
    }
    Ok(())
}

/// Accepts a bare public host (`nairaland.com`) as HTTPS, while preserving
/// explicit schemes and treating common local development hosts as HTTP.
/// Anything that is not a plausible schemeless web address is returned unchanged
/// so the normal URL validation remains the fail-closed boundary.
pub fn normalize_navigation_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let host = trimmed
        .split(['/', ':'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let local = is_local_navigation_host(&host);
    if trimmed.is_empty()
        || trimmed.contains(char::is_whitespace)
        || trimmed.contains("://")
        || trimmed.starts_with('/')
        || trimmed.starts_with('#')
        || (trimmed.contains(':') && !local)
    {
        return trimmed.to_string();
    }
    if trimmed.starts_with("//") {
        return format!("https:{trimmed}");
    }
    let scheme = if local { "http" } else { "https" };
    format!("{scheme}://{trimmed}")
}

fn is_local_navigation_host(host: &str) -> bool {
    host == "localhost"
        || host == "[::1]"
        || host == "::1"
        || host.starts_with("127.")
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host.starts_with("172.16.")
        || host.starts_with("172.17.")
        || host.starts_with("172.18.")
        || host.starts_with("172.19.")
        || host.starts_with("172.20.")
        || host.starts_with("172.21.")
        || host.starts_with("172.22.")
        || host.starts_with("172.23.")
        || host.starts_with("172.24.")
        || host.starts_with("172.25.")
        || host.starts_with("172.26.")
        || host.starts_with("172.27.")
        || host.starts_with("172.28.")
        || host.starts_with("172.29.")
        || host.starts_with("172.30.")
        || host.starts_with("172.31.")
        || host.ends_with(".local")
}

/// Matches a current URL against a wait-for-url pattern.
pub fn url_matches(pattern: &UrlPattern, url: &str) -> bool {
    match pattern {
        UrlPattern::Exact { value } => url == value,
        UrlPattern::Contains { value } => url.contains(value.as_str()),
        UrlPattern::Glob { value } => glob_match(value, url),
    }
}

/// Minimal glob matching supporting `*` (any run of characters). Kept small and
/// deterministic; richer patterns can be added without changing the contract.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = t;
            p += 1;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            mark += 1;
            t = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

/// Condition polling: runs `check` repeatedly until it returns `Ok(true)`,
/// `Ok(false)` for a terminal "not present" outcome is not used here — `check`
/// returns `Ok(true)` when satisfied and `Err` when the condition can never
/// succeed. `interrupt` is consulted between polls so cancellation stops the
/// wait at the next safe point.
pub fn poll_until<F>(
    mut check: F,
    mut interrupt: impl FnMut() -> Result<(), KeresError>,
    timeout_ms: u64,
    interval_ms: u64,
) -> Result<(), KeresError>
where
    F: FnMut() -> Result<bool, KeresError>,
{
    let deadline = now_ms().saturating_add(timeout_ms);
    loop {
        interrupt()?;
        if check()? {
            return Ok(());
        }
        if now_ms() >= deadline {
            return Err(KeresError::action_timeout("the wait condition"));
        }
        std::thread::sleep(std::time::Duration::from_millis(interval_ms));
    }
}

/// Blocks for a fixed duration, honoring cancellation at the next safe point.
pub fn sleep_cancellable(
    ms: u64,
    mut interrupt: impl FnMut() -> Result<(), KeresError>,
) -> Result<(), KeresError> {
    let deadline = now_ms().saturating_add(ms);
    loop {
        interrupt()?;
        if now_ms() >= deadline {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

fn now_ms() -> u64 {
    crate::runtime::model::now_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_urls_are_validated() {
        assert!(validate_navigation_url("https://example.com").is_ok());
        assert!(validate_navigation_url("http://example.com").is_ok());
        assert!(validate_navigation_url("about:blank").is_ok());
        assert!(validate_navigation_url("").is_err());
        assert_eq!(
            validate_navigation_url("javascript:alert(1)")
                .unwrap_err()
                .code,
            "INVALID_URL"
        );
        assert_eq!(
            validate_navigation_url("file:///etc/passwd")
                .unwrap_err()
                .code,
            "INVALID_URL"
        );
        assert_eq!(
            validate_navigation_url("data:text/html,x")
                .unwrap_err()
                .code,
            "INVALID_URL"
        );
    }

    #[test]
    fn url_pattern_matching_works() {
        assert!(url_matches(
            &UrlPattern::Exact {
                value: "https://x".to_string()
            },
            "https://x"
        ));
        assert!(!url_matches(
            &UrlPattern::Exact {
                value: "https://x".to_string()
            },
            "https://y"
        ));
        assert!(url_matches(
            &UrlPattern::Contains {
                value: "pricing".to_string()
            },
            "https://x/pricing/now"
        ));
        assert!(url_matches(
            &UrlPattern::Glob {
                value: "https://x/*/pricing".to_string()
            },
            "https://x/a/b/pricing"
        ));
        assert!(!url_matches(
            &UrlPattern::Glob {
                value: "https://x/*/pricing".to_string()
            },
            "https://x/a/b/other"
        ));
    }

    #[test]
    fn glob_match_handles_star_and_question() {
        assert!(glob_match("a*c", "abc"));
        assert!(glob_match("a?c", "abc"));
        assert!(glob_match("a*c", "ac"));
        assert!(!glob_match("a?c", "abdc"));
        assert!(glob_match("*", "anything"));
        assert!(glob_match("exact", "exact"));
    }

    #[test]
    fn poll_until_satisfies_within_deadline() {
        let mut count = 0;
        let result = poll_until(
            || {
                count += 1;
                Ok(count >= 3)
            },
            || Ok(()),
            1000,
            1,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn poll_until_times_out() {
        let error = poll_until(|| Ok(false), || Ok(()), 50, 5).unwrap_err();
        assert_eq!(error.code, "ACTION_TIMEOUT");
    }

    #[test]
    fn poll_until_propagates_interruption() {
        let error = poll_until(
            || Ok(false),
            || Err(KeresError::action_cancelled("the wait")),
            1000,
            5,
        )
        .unwrap_err();
        assert_eq!(error.code, "ACTION_CANCELLED");
    }

    #[test]
    fn navigation_urls_normalize_bare_public_hosts() {
        assert_eq!(
            normalize_navigation_url(" nairaland.com "),
            "https://nairaland.com"
        );
        assert_eq!(
            normalize_navigation_url("example.com/path"),
            "https://example.com/path"
        );
        assert_eq!(
            normalize_navigation_url("localhost:3000/app"),
            "http://localhost:3000/app"
        );
        assert_eq!(
            normalize_navigation_url("127.0.0.1:9222"),
            "http://127.0.0.1:9222"
        );
        assert_eq!(
            normalize_navigation_url("https://example.com"),
            "https://example.com"
        );
        assert_eq!(normalize_navigation_url("about:blank"), "about:blank");
        assert_eq!(normalize_navigation_url("not a url"), "not a url");
        assert_eq!(normalize_navigation_url("/path"), "/path");
    }
}
