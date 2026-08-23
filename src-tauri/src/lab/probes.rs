//! The JS probe library (vision §15/§60).
//!
//! Every probe is an engine-neutral JavaScript expression that returns a JSON
//! string, executed through the Automation API's `evaluate` — the same channel
//! on CDP (Chromium) and BiDi (Gecko/Camoufox). Probes only *measure*; all
//! judgment happens in Rust (`identity`, `suites`) so expectations stay
//! unit-testable without a browser.

/// Navigator identity surface.
pub const NAVIGATOR: &str = r#"(() => {
  const n = navigator;
  return JSON.stringify({
    userAgent: n.userAgent,
    platform: n.platform,
    language: n.language,
    languages: Array.from(n.languages || []),
    hardwareConcurrency: n.hardwareConcurrency ?? null,
    deviceMemory: n.deviceMemory ?? null,
    maxTouchPoints: n.maxTouchPoints ?? null,
    webdriver: n.webdriver ?? null
  });
})()"#;

/// Screen/display surface (window metrics included for Partial comparisons).
pub const SCREEN: &str = r#"(() => {
  const s = screen;
  return JSON.stringify({
    width: s.width,
    height: s.height,
    availWidth: s.availWidth,
    availHeight: s.availHeight,
    colorDepth: s.colorDepth,
    devicePixelRatio: window.devicePixelRatio ?? s.devicePixelRatio ?? null,
    innerWidth: window.innerWidth,
    innerHeight: window.innerHeight
  });
})()"#;

/// Intl surface: resolved locale and timezone.
pub const INTL: &str = r#"(() => {
  const resolved = Intl.DateTimeFormat().resolvedOptions();
  return JSON.stringify({ locale: resolved.locale, timeZone: resolved.timeZone });
})()"#;

/// WebGL adapter identity (unmasked strings via the debug extension).
pub const WEBGL: &str = r#"(() => {
  try {
    const canvas = document.createElement('canvas');
    const gl = canvas.getContext('webgl') || canvas.getContext('experimental-webgl');
    if (!gl) { return JSON.stringify({ supported: false }); }
    const ext = gl.getExtension('WEBGL_debug_renderer_info');
    return JSON.stringify({
      supported: true,
      vendor: gl.getParameter(gl.VENDOR),
      renderer: gl.getParameter(gl.RENDERER),
      unmaskedVendor: ext ? gl.getParameter(ext.UNMASKED_VENDOR_WEBGL) : null,
      unmaskedRenderer: ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : null
    });
  } catch (error) {
    return JSON.stringify({ supported: false, error: String(error) });
  }
})()"#;

/// Canvas rendering determinism: a fixed drawing is hashed (djb2 over the
/// data URL) instead of shipping pixels. Same-page double-read measures
/// stability; cross-launch comparison is baseline work.
pub const CANVAS: &str = r#"(() => {
  try {
    const draw = () => {
      const canvas = document.createElement('canvas');
      canvas.width = 200; canvas.height = 50;
      const ctx = canvas.getContext('2d');
      ctx.textBaseline = 'top';
      ctx.font = "16px 'Arial'";
      ctx.fillStyle = '#f60';
      ctx.fillRect(0, 0, 100, 30);
      ctx.fillStyle = '#069';
      ctx.fillText('Keres \u{1F40D} lab', 2, 2);
      ctx.strokeStyle = 'rgba(102, 204, 0, 0.7)';
      ctx.arc(50, 25, 20, 0, Math.PI * 2, true);
      ctx.stroke();
      return canvas.toDataURL();
    };
    let hash = 5381;
    const data = draw();
    for (let i = 0; i < data.length; i++) { hash = ((hash << 5) + hash + data.charCodeAt(i)) >>> 0; }
    const second = draw();
    let secondHash = 5381;
    for (let i = 0; i < second.length; i++) { secondHash = ((secondHash << 5) + secondHash + second.charCodeAt(i)) >>> 0; }
    return JSON.stringify({ supported: true, hash: hash.toString(16), stable: secondHash === hash, length: data.length });
  } catch (error) {
    return JSON.stringify({ supported: false, error: String(error) });
  }
})()"#;

/// Font availability by width-probing families against fallback metrics.
pub const FONTS: &str = r#"(() => {
  const families = ['Arial', 'Times New Roman', 'Courier New', 'Georgia', 'Verdana', 'Tahoma'];
  const fallbacks = ['monospace', 'serif', 'sans-serif'];
  const sample = 'mmmmmmmmmmlli W@#';
  const span = document.createElement('span');
  span.style.cssText = 'position:absolute;left:-9999px;font-size:72px;';
  span.textContent = sample;
  document.body.appendChild(span);
  const widthOf = (family) => {
    span.style.fontFamily = family;
    return span.offsetWidth;
  };
  const fallbackWidths = fallbacks.map(widthOf);
  const available = families.filter((family) => {
    const width = widthOf(family);
    return !fallbackWidths.includes(width);
  });
  span.remove();
  return JSON.stringify({ available });
})()"#;

/// Media devices posture plus codec claims.
pub const MEDIA: &str = r#"(async () => {
  const result = { audioinput: null, videoinput: null, audiooutput: null, devicesError: null };
  try {
    if (navigator.mediaDevices && navigator.mediaDevices.enumerateDevices) {
      const devices = await navigator.mediaDevices.enumerateDevices();
      result.audioinput = devices.filter((d) => d.kind === 'audioinput').length;
      result.videoinput = devices.filter((d) => d.kind === 'videoinput').length;
      result.audiooutput = devices.filter((d) => d.kind === 'audiooutput').length;
    }
  } catch (error) { result.devicesError = String(error); }
  const codecs = {};
  try {
    const video = document.createElement('video');
    const audio = document.createElement('audio');
    codecs.h264 = video.canPlayType('video/mp4; codecs="avc1.42E01E"');
    codecs.vp9 = video.canPlayType('video/webm; codecs="vp9"');
    codecs.aac = audio.canPlayType('audio/mp4; codecs="mp4a.40.2"');
    codecs.opus = audio.canPlayType('audio/webm; codecs="opus"');
  } catch (error) { /* codec probing is best-effort */ }
  result.canPlayType = codecs;
  return JSON.stringify(result);
})()"#;

/// Web platform presence basics for the API suite.
pub const API_BASICS: &str = r#"(() => {
  const has = (value) => typeof value !== 'undefined' && value !== null;
  let jsonOk = false;
  try { jsonOk = JSON.parse('{"ok":true}').ok === true; } catch (error) { /* */ }
  let storageLocal = false;
  let storageSession = false;
  try {
    window.localStorage.setItem('__keres_lab', '1');
    storageLocal = window.localStorage.getItem('__keres_lab') === '1';
    window.localStorage.removeItem('__keres_lab');
  } catch (error) { /* */ }
  try {
    window.sessionStorage.setItem('__keres_lab', '1');
    storageSession = window.sessionStorage.getItem('__keres_lab') === '1';
    window.sessionStorage.removeItem('__keres_lab');
  } catch (error) { /* */ }
  let permissionsOk = false;
  return JSON.stringify({
    userAgentPresent: has(navigator.userAgent),
    platformPresent: has(navigator.platform),
    promise: typeof Promise !== 'undefined',
    mutationObserver: typeof MutationObserver !== 'undefined',
    json: jsonOk,
    storageLocal,
    storageSession,
    rtc: typeof RTCPeerConnection !== 'undefined',
    permissionsQuery: typeof navigator.permissions !== 'undefined' && has(navigator.permissions.query)
  });
})()"#;

/// Permissions query behavior (does not require granted states).
pub const PERMISSIONS: &str = r#"navigator.permissions.query({ name: 'notifications' })
  .then((state) => JSON.stringify({ ok: true, state: state.state }))
  .catch((error) => JSON.stringify({ ok: false, error: String(error) }))"#;

/// Reads document.cookie (used by the isolation suite on the fixture origin).
pub const COOKIE_READ: &str = r#"JSON.stringify({ cookie: document.cookie })"#;

/// Same-origin fetch reachability of the fixture server.
pub fn network_fetch(url: &str) -> String {
    format!(
        r#"fetch({url}, {{ cache: 'no-store' }})
  .then((response) => response.text().then((body) => JSON.stringify({{ ok: response.ok, status: response.status, bytes: body.length }})))
  .catch((error) => JSON.stringify({{ ok: false, error: String(error) }}))"#,
        url = serde_json::to_string(url).unwrap_or_else(|_| "\"\"".to_string())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_probe_is_an_expression_returning_json() {
        for (name, script) in [
            ("navigator", NAVIGATOR),
            ("screen", SCREEN),
            ("intl", INTL),
            ("webgl", WEBGL),
            ("canvas", CANVAS),
            ("fonts", FONTS),
            ("media", MEDIA),
            ("api", API_BASICS),
        ] {
            assert!(
                script.trim_end().ends_with('"') || script.contains("return JSON.stringify"),
                "{name} probe should stringify its payload"
            );
            // Balanced parens: cheap structural guard for hand-written JS.
            assert_eq!(
                script.matches('(').count(),
                script.matches(')').count(),
                "{name} probe has unbalanced parentheses"
            );
            assert_eq!(
                script.matches('{').count(),
                script.matches('}').count(),
                "{name} probe has unbalanced braces"
            );
        }
    }

    #[test]
    fn permission_and_cookie_probes_are_promise_or_expression_safe() {
        assert!(PERMISSIONS.contains("permissions.query"));
        assert_eq!(
            COOKIE_READ.matches('(').count(),
            COOKIE_READ.matches(')').count()
        );
    }

    #[test]
    fn network_fetch_embeds_url_as_json_string() {
        let script = network_fetch("http://127.0.0.1:9/lab/blank");
        assert!(script.contains("\"http://127.0.0.1:9/lab/blank\""));
        assert!(script.starts_with("fetch("));
        assert_eq!(script.matches('(').count(), script.matches(')').count());
    }
}
