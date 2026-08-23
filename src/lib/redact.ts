// Keep in exact sync with SENSITIVE_KEYS in src-tauri/src/logging/mod.rs.
// Both sides assert the full list in their tests (`sensitive keys match the
// Rust contract` below; `sensitive_keys_match_frontend_contract` in Rust) so
// an edit to one side without the other fails a gate.
const SENSITIVE_KEYS = [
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
] as const;

export { SENSITIVE_KEYS };

const REDACTED = "[REDACTED]";

const VALUE_DELIMITERS = new Set([" ", ",", ";", '"', "'", "&", "\n", "\r", ")", "]", "}"]);

function matchesAt(lower: string, start: number): { key: string; consumed: number } | null {
  for (const key of SENSITIVE_KEYS) {
    if (!lower.startsWith(key, start)) {
      continue;
    }

    let idx = start + key.length;
    while (idx < lower.length && lower[idx] === " ") {
      idx += 1;
    }
    if (idx >= lower.length || !["=", ":", '"', "'"].includes(lower[idx])) {
      continue;
    }
    while (idx < lower.length && ["=", ":", " "].includes(lower[idx])) {
      idx += 1;
    }

    let quoted = false;
    if (idx < lower.length && (lower[idx] === '"' || lower[idx] === "'")) {
      quoted = true;
      idx += 1;
    }

    if (quoted) {
      while (idx < lower.length && lower[idx] !== '"' && lower[idx] !== "'") {
        idx += 1;
      }
      if (idx < lower.length) {
        idx += 1;
      }
    } else {
      while (idx < lower.length && !VALUE_DELIMITERS.has(lower[idx])) {
        idx += 1;
      }
    }

    return { key, consumed: idx - start };
  }
  return null;
}

export function redact(input: string): string {
  const lower = input.toLowerCase();
  let out = "";
  let i = 0;
  while (i < input.length) {
    const match = matchesAt(lower, i);
    if (match) {
      out += match.key;
      out += REDACTED;
      i += match.consumed;
    } else {
      out += input[i];
      i += 1;
    }
  }
  return out;
}
