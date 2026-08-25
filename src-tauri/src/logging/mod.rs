use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

// Keep in exact sync with SENSITIVE_KEYS in src/lib/redact.ts. Both sides
// assert the full list in their tests (`sensitive_keys_match_frontend_
// contract` here; `sensitive keys match the Rust contract` there) so an edit
// to one side without the other fails a gate. The audit store reuses the same
// list as a metadata-key filter, so it must stay crate-visible.
pub(crate) const SENSITIVE_KEYS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "cookie",
    "token",
    "secret",
    "authorization",
    "api_key",
    "apikey",
    "access_key",
    "credential",
    "proxy_password",
    "proxy_url",
    "proxy-server",
    "proxy_username",
    // Camoufox identity payload delivered via env var (defensive: identity
    // data is sensitive-adjacent and must never reach logs).
    "camou_config",
];

const REDACTED: &str = "[REDACTED]";

/// Defensively replaces sensitive values (`key=value`, `key: value`) with a
/// placeholder. Applied to every log message written by the Keres logging
/// pipeline. Keeping secrets out of logs is a hard requirement; log statements
/// must also avoid logging sensitive data in the first place.
pub fn redact(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let lower: Vec<char> = chars.iter().map(|c| c.to_ascii_lowercase()).collect();
    let n = chars.len();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < n {
        if let Some((key, consumed)) = match_sensitive(&lower, &chars, i) {
            out.push_str(key);
            out.push_str(REDACTED);
            i += consumed;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn match_sensitive(lower: &[char], _chars: &[char], start: usize) -> Option<(&'static str, usize)> {
    for key in SENSITIVE_KEYS {
        let key_chars: Vec<char> = key.chars().collect();
        if start + key_chars.len() > lower.len() {
            continue;
        }
        if lower[start..start + key_chars.len()] != key_chars[..] {
            continue;
        }

        let after = start + key_chars.len();
        let mut idx = after;
        while idx < lower.len() && lower[idx] == ' ' {
            idx += 1;
        }
        if idx >= lower.len() || !matches!(lower[idx], '=' | ':' | '"' | '\'') {
            continue;
        }
        while idx < lower.len() && matches!(lower[idx], '=' | ':' | ' ') {
            idx += 1;
        }

        let mut quoted = false;
        if idx < lower.len() && matches!(lower[idx], '"' | '\'') {
            quoted = true;
            idx += 1;
        }

        if quoted {
            while idx < lower.len() && !matches!(lower[idx], '"' | '\'') {
                idx += 1;
            }
            if idx < lower.len() {
                idx += 1;
            }
        } else {
            while idx < lower.len()
                && !matches!(
                    lower[idx],
                    ' ' | ',' | ';' | '"' | '\'' | '&' | '\n' | '\r' | ')' | ']' | '}'
                )
            {
                idx += 1;
            }
        }

        return Some((key, idx - start));
    }
    None
}

/// Builds the Tauri log plugin with rotating file output, stdout, and webview
/// forwarding. Every message is redacted before it reaches any target.
///
/// The effective verbosity is applied at runtime from the loaded application
/// configuration via [`log::set_max_level`].
pub fn build_logger(max_file_size_bytes: u64, max_files: usize) -> tauri_plugin_log::Builder {
    let format = time::macros::format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]");
    tauri_plugin_log::Builder::new()
        .max_file_size(max_file_size_bytes as u128)
        .rotation_strategy(RotationStrategy::KeepSome(max_files))
        .file_open_strategy(tauri_plugin_log::FileOpenStrategy::Rotate)
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .targets([
            Target::new(TargetKind::Stdout),
            Target::new(TargetKind::LogDir {
                file_name: Some("keres.log".to_string()),
            }),
            Target::new(TargetKind::Webview),
        ])
        .format(move |out, message, record| {
            let now = time::OffsetDateTime::now_local()
                .unwrap_or_else(|_| time::OffsetDateTime::now_utc());
            let timestamp = now
                .format(&format)
                .unwrap_or_else(|_| "????-??-??T??:??:??".to_string());
            let redacted = redact(&message.to_string());
            out.finish(format_args!(
                "[{timestamp}][{}][{}] {redacted}",
                record.level(),
                record.target()
            ));
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_key_value_pairs() {
        assert_eq!(redact("password=supersecret"), "password[REDACTED]");
        assert_eq!(redact("token: abc123"), "token[REDACTED]");
        assert_eq!(redact("cookie=\"sessionid=abc\""), "cookie[REDACTED]");
    }

    #[test]
    fn redacts_within_surrounding_text() {
        let input = "login failed, password=wrong and user=alice";
        assert_eq!(
            redact(input),
            "login failed, password[REDACTED] and user=alice"
        );
    }

    #[test]
    fn does_not_redact_ordinary_words() {
        assert_eq!(
            redact("passwords are not logged here"),
            "passwords are not logged here"
        );
        assert_eq!(redact("the secret sauce recipe"), "the secret sauce recipe");
    }

    #[test]
    fn redacts_multiple_occurrences() {
        assert_eq!(
            redact("password=a, password=b"),
            "password[REDACTED], password[REDACTED]"
        );
    }

    #[test]
    fn empty_input_stays_empty() {
        assert_eq!(redact(""), "");
    }

    #[test]
    fn non_ascii_text_is_preserved() {
        let input = "café = 42, token = abc";
        assert_eq!(redact(input), "café = 42, token[REDACTED]");
    }

    #[test]
    fn redacts_camoufox_identity_payload() {
        assert_eq!(
            redact("CAMOU_CONFIG=identity-payload"),
            "camou_config[REDACTED]"
        );
        // The scanner stops at value delimiters, so brace payloads are only
        // partially covered — the primary defense is that launch material is
        // never logged at all (asserted in the launcher tests).
        let output = redact("CAMOU_CONFIG={\"screen\":1}");
        assert!(output.starts_with("camou_config[REDACTED]"));
    }

    /// Stage 16 parity contract: the Rust redaction list and the frontend
    /// list in `src/lib/redact.ts` must stay identical. This test fails when
    /// one side is edited without the other.
    #[test]
    fn sensitive_keys_match_frontend_contract() {
        let expected: &[&str] = &[
            "password",
            "passwd",
            "pwd",
            "cookie",
            "token",
            "secret",
            "authorization",
            "api_key",
            "apikey",
            "access_key",
            "credential",
            "proxy_password",
            "proxy_url",
            "proxy-server",
            "proxy_username",
            "camou_config",
        ];
        assert_eq!(SENSITIVE_KEYS, expected);
    }
}
