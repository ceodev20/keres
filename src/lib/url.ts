const NON_WEB_SCHEME = /^(mailto|javascript|data|file|about|chrome|edge|view-source|ftp):/i;
const SCHEME_WITH_SLASHES = /^[a-z][a-z0-9+.-]*:\/\//i;

/**
 * Turns the address a person naturally types into a watchable URL.
 *
 * A bare host such as `nairaland.com` (or `localhost:3000`) becomes HTTPS.
 * Existing HTTP/HTTPS addresses are preserved. Unsupported schemes are left
 * untouched so the backend can return its honest validation error instead of
 * silently changing the request into something else.
 */
export function normalizeWatchUrl(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return "";
  if (trimmed.startsWith("//")) return `https:${trimmed}`;
  if (trimmed.startsWith("/")) return trimmed;
  if (SCHEME_WITH_SLASHES.test(trimmed)) {
    if (/^https?:\/\//i.test(trimmed)) {
      return trimmed.replace(
        /^(https?):\/\//i,
        (_, scheme: string) => `${scheme.toLowerCase()}://`,
      );
    }
    return trimmed;
  }
  if (NON_WEB_SCHEME.test(trimmed)) return trimmed;
  return `https://${trimmed}`;
}
