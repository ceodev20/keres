//! Human capture — injected JS that observes real user interactions in the page.

/// The script injected via `AutomationOperation::Evaluate`.
pub fn capture_script() -> String {
    r##"
(() => {
  if (window.__keresHumanCaptureInstalled) return "already installed";
  window.__keresHumanCaptureInstalled = true;
  window.__keresHumanEvents = window.__keresHumanEvents || [];

  // Events live in memory AND in sessionStorage. Clicks that navigate destroy
  // this JS context before the next drain poll, so the queue is mirrored to
  // sessionStorage and restored when capture re-installs on the new document
  // (same-origin navigation). This keeps clicks + any pending events from being
  // lost when a click triggers a page navigation.
  const QUEUE_KEY = "__keres_hrec_queue__";
  function persistQueue() {
    try { sessionStorage.setItem(QUEUE_KEY, JSON.stringify(window.__keresHumanEvents.slice(-400))); } catch (_) {}
  }
  function restoreQueue() {
    try {
      const raw = sessionStorage.getItem(QUEUE_KEY);
      if (raw) {
        const arr = JSON.parse(raw);
        if (Array.isArray(arr) && arr.length) {
          window.__keresHumanEvents = window.__keresHumanEvents.concat(arr).slice(-400);
        }
        sessionStorage.removeItem(QUEUE_KEY);
      }
    } catch (_) {}
  }
  restoreQueue();

  // Engine-neutral CSS escaping: BiDi/Gecko and CDP/Chromium both support CSS.escape,
  // but provide a tiny fallback so Camoufox-hardened or older contexts never throw.
  function kerasCssEscape(s) {
    try {
      if (window.CSS && typeof CSS.escape === "function") return CSS.escape(s);
    } catch (_) {}
    return String(s).replace(/[^a-zA-Z0-9_\-]/g, function(ch) { return "\\" + ch; });
  }
  function cssPath(el) {
    if (!el || el === document.documentElement) return "html";
    const parts = [];
    let cur = el;
    let depth = 0;
    while (cur && cur !== document.documentElement && depth < 6) {
      let sel = cur.tagName.toLowerCase();
      if (cur.id) { sel += "#" + kerasCssEscape(cur.id); parts.unshift(sel); break; }
      if (cur.classList && cur.classList.length > 0) {
        const cls = Array.from(cur.classList).slice(0,2).map(c => "."+kerasCssEscape(c)).join("");
        sel += cls;
      }
      const parent = cur.parentElement;
      if (parent) {
        const siblings = Array.from(parent.children).filter(c => c.tagName === cur.tagName);
        if (siblings.length > 1) {
          const idx = siblings.indexOf(cur) + 1;
          sel += ":nth-of-type(" + idx + ")";
        }
      }
      parts.unshift(sel);
      cur = cur.parentElement;
      depth++;
    }
    return parts.join(" > ");
  }

  // Implicit ARIA role from the tag itself. Most real-world elements
  // (plain <button>, <a href>, <input placeholder=...>) carry no explicit
  // role attribute, so without this the recorder could only ever emit
  // brittle CSS paths for them. Mirrors defaultRole() in the replay
  // finder (engines/protocol/js.rs) — keep the two in sync.
  function implicitRole(el) {
    if (!el || !el.tagName) return null;
    const tag = el.tagName.toLowerCase();
    if (tag === "button") return "button";
    if (tag === "a") return "link";
    if (tag === "textarea") return "textbox";
    if (tag === "select") return "combobox";
    if (tag === "img") return "img";
    if (tag === "label") return "label";
    if (tag === "h1" || tag === "h2" || tag === "h3" ||
        tag === "h4" || tag === "h5" || tag === "h6") return "heading";
    if (tag === "input") {
      const ty = ((el.getAttribute && el.getAttribute("type")) || "").toLowerCase();
      if (ty === "checkbox") return "checkbox";
      if (ty === "radio") return "radio";
      if (ty === "submit" || ty === "button" || ty === "image" || ty === "reset") return "button";
      return "textbox";
    }
    return null;
  }
  // Best-effort accessible name: aria-label wins, then the associated
  // <label>, then author-provided names (name/placeholder/alt), then the
  // visible value of button-type inputs, then title. The replay finder
  // matches names against this same set — keep the two in sync.
  function accessibleName(el) {
    if (!el || !el.getAttribute) return null;
    const aria = el.getAttribute("aria-label");
    if (aria && aria.trim()) return aria.trim().slice(0, 80);
    try {
      if (el.id && document.querySelector) {
        const lab = document.querySelector('label[for="' + String(el.id).replace(/"/g, "") + '"]');
        if (lab) {
          const lt = ((lab.innerText || lab.textContent) || "").trim();
          if (lt) return lt.slice(0, 80);
        }
      }
    } catch (_) {}
    const named = el.getAttribute("name");
    if (named && named.trim()) return named.trim().slice(0, 80);
    const ph = el.getAttribute("placeholder");
    if (ph && ph.trim()) return ph.trim().slice(0, 80);
    const alt = el.getAttribute("alt");
    if (alt && alt.trim()) return alt.trim().slice(0, 80);
    const tag = (el.tagName || "").toLowerCase();
    const ty = (el.getAttribute("type") || "").toLowerCase();
    if ((tag === "input" && (ty === "submit" || ty === "button" || ty === "reset")) ||
        (tag === "button" && !((el.innerText || el.textContent) || "").trim())) {
      const val = (el.value || "").trim();
      if (val) return val.slice(0, 80);
    }
    const title = el.getAttribute("title");
    if (title && title.trim()) return title.trim().slice(0, 80);
    return null;
  }
  function push(kind, el, extra) {
    try {
      // Suppressed while the recorder mirrors an Add-tool step live OR while the
      // If-builder is open (user only wants manually-picked then-do actions).
      // Paused too: the recorder stops draining while paused, so without this
      // the pause-era clicks would queue up and land as steps on resume.
      if (window.__keresHumanPaused) return;
      if (window.__keresSuppressCapture || window.__keresIfBuilding) return;
      const entry = {
        kind,
        selector: el ? cssPath(el) : null,
        tag: el ? el.tagName.toLowerCase() : null,
        role: el ? (el.getAttribute("role") || implicitRole(el)) : null,
        name: el ? accessibleName(el) : null,
        testId: el && el.getAttribute ? (el.getAttribute("data-testid") || el.getAttribute("data-test-id") || null) : null,
        placeholder: el && el.getAttribute ? (el.getAttribute("placeholder") || null) : null,
        text: el ? ((el.innerText || el.textContent || "").trim().slice(0, 200) || null) : null,
        pageUrl: location.href,
        ts: Date.now(),
        ...extra
      };
      window.__keresHumanEvents.push(entry);
      if (window.__keresHumanEvents.length > 400) window.__keresHumanEvents.shift();
      persistQueue();
    } catch(_) {}
  }

  document.addEventListener("click", (e) => {
    const raw = e.target;
    const el = (raw && raw.closest) ? raw.closest('a, button, [role="button"], input, [onclick]') : null;
    const target = el || raw;
    const href = target && target.tagName === "A" ? (target.href || target.getAttribute("href") || null) : null;
    // Also capture href from closest anchor even if click was on child
    const anchor = raw && raw.closest ? raw.closest('a[href]') : null;
    const finalHref = href || (anchor ? (anchor.href || anchor.getAttribute("href") || null) : null);
    push("click", target, { href: finalHref });
  }, true);

  document.addEventListener("dblclick", (e) => {
    push("doubleClick", e.target, {});
  }, true);

  document.addEventListener("input", (e) => {
    const el = e.target;
    if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable)) {
      push("fill", el, { value: el.value !== undefined ? el.value : (el.innerText || "") });
    }
  }, true);

  document.addEventListener("change", (e) => {
    const el = e.target;
    if (el && el.tagName === "SELECT") {
      push("select", el, { value: el.value });
    }
  }, true);

  document.addEventListener("keydown", (e) => {
    const keys = ["Enter","Tab","Escape","Backspace","Delete","ArrowUp","ArrowDown","ArrowLeft","ArrowRight"];
    if (keys.includes(e.key) || (e.ctrlKey || e.metaKey)) {
      let combo = "";
      if (e.ctrlKey) combo += "Ctrl+";
      if (e.metaKey) combo += "Meta+";
      if (e.shiftKey) combo += "Shift+";
      if (e.altKey) combo += "Alt+";
      combo += e.key;
      push("press", e.target, { key: combo });
    }
  }, true);

  let scrollTimer = null;
  document.addEventListener("scroll", () => {
    if (scrollTimer) return;
    scrollTimer = setTimeout(() => {
      scrollTimer = null;
      push("scroll", document.documentElement, { value: String(window.scrollY) });
    }, 400);
  }, true);

  // Click-only navigation (no "navigate" events): the click that causes a
  // navigation — full page load or SPA pushState — already replays into the
  // same navigation, so a separate navigate step only adds friction. Worse,
  // for dynamic links (signed URLs, session tokens, expiring hrefs) a frozen
  // navigate URL replays STALE while the click's locator still resolves —
  // recording both made link flows fail for no reason. History wrappers and
  // popstate listeners used to emit "navigate" here; they are gone on
  // purpose. Users who want an explicit goto still add Navigate manually
  // (Add-step picker, "navigate" tool) — capture just never invents one.

  return "installed";
})();
"##
    .to_string()
}

/// Sets the in-page pause flag (`window.__keresHumanPaused`) so `push()`
/// drops interactions while the recorder is paused, and clears whatever the
/// page queued before the flag landed. Pausing only stops the drain poll —
/// without this, pause-era clicks queue up and land as steps on resume.
pub fn pause_script() -> String {
    r##"
(() => {
  window.__keresHumanPaused = true;
  window.__keresHumanEvents = [];
  try { sessionStorage.removeItem("__keres_hrec_queue__"); } catch (_) {}
  return "paused";
})();
"##
    .to_string()
}

/// Clears the pause flag AND any gap-era queue so resume never replays stale
/// interactions (belt-and-braces alongside the recorder's timestamp filter).
pub fn resume_script() -> String {
    r##"
(() => {
  window.__keresHumanPaused = false;
  window.__keresHumanEvents = [];
  try { sessionStorage.removeItem("__keres_hrec_queue__"); } catch (_) {}
  return "resumed";
})();
"##
    .to_string()
}

/// Full capture reset for record-start and record-stop: empty queue, drop the
/// persisted queue mirror, and release every suppression flag. Stopping
/// without this leaks the last queue into `sessionStorage`, where the next
/// recording's re-install restores it as ghost steps.
pub fn clear_capture_script() -> String {
    r##"
(() => {
  window.__keresHumanEvents = [];
  window.__keresHumanPaused = false;
  window.__keresSuppressCapture = false;
  window.__keresIfBuilding = false;
  try { sessionStorage.removeItem("__keres_hrec_queue__"); } catch (_) {}
  return "cleared";
})();
"##
    .to_string()
}

pub fn drain_script() -> String {
    r##"
(() => {
  const events = window.__keresHumanEvents || [];
  const out = events.slice();
  window.__keresHumanEvents = [];
  try { sessionStorage.removeItem("__keres_hrec_queue__"); } catch (_) {}
  // BiDi evaluate serializes plain values; keep the envelope as a JSON string
  // so both CDP (Runtime.evaluate) and BiDi (script.evaluate) deliver the same
  // shape. Visibility fallback: if document is unavailable, treat as visible
  // so the recorder never starves on about:blank / privileged pages.
  let visible = true;
  try { visible = (document.visibilityState === "visible") || document.visibilityState === undefined; } catch (_) {}
  let url = "";
  let title = "";
  try { url = location.href; } catch (_) {}
  try { title = document.title; } catch (_) {}
  return JSON.stringify({ events: out, visible: visible, url: url, title: title });
})();
"##
    .to_string()
}

pub fn extract_preview_script(selector: &str, attribute: &str) -> String {
    format!(
        r##"
(() => {{
  const el = document.querySelector({:?});
  if (!el) return JSON.stringify({{ ok: false, error: "not found" }});
  let value = "";
  const attr = {:?};
  const tag = (el.tagName || "").toUpperCase();
  const isField = tag === "TEXTAREA" || tag === "INPUT" || tag === "SELECT";
  if (attr === "value" || (attr === "text" && isField)) value = el.value !== undefined ? el.value : "";
  else if (attr === "text") value = (el.innerText || el.textContent || "").trim();
  else if (attr === "href") value = el.href || el.getAttribute("href") || "";
  else value = el.getAttribute(attr) || "";
  return JSON.stringify({{ ok: true, value: String(value).slice(0, 4000), tag: el.tagName.toLowerCase(), text: (el.innerText || "").trim().slice(0,200) }});
}})();
"##,
        selector, attribute
    )
}

pub fn highlight_script(selector: &str) -> String {
    format!(
        r##"
(() => {{
  const prev = document.querySelector("[data-keres-highlight]");
  if (prev) {{ prev.removeAttribute("data-keres-highlight"); prev.style.outline=""; }}
  const el = document.querySelector({:?});
  if (!el) return "not found";
  el.setAttribute("data-keres-highlight","1");
  el.style.outline="2px solid #7c3aed";
  el.scrollIntoView({{ block:"center", behavior:"smooth" }});
  setTimeout(()=>{{ el.style.outline=""; el.removeAttribute("data-keres-highlight"); }}, 1800);
  return "highlighted";
}})();
"##,
        selector
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_drops_events_while_paused() {
        // Pausing only stops the drain poll — without the in-page guard,
        // pause-era clicks queue up and land as steps on resume.
        assert!(capture_script().contains("window.__keresHumanPaused"));
    }

    #[test]
    fn capture_never_emits_navigate_clicks_drive_navigation() {
        // Click-only navigation: a recorded click replays into the same
        // navigation, while a frozen navigate URL goes stale on dynamic
        // links. The script must not wrap history or listen for popstate.
        let script = capture_script();
        assert!(!script.contains("wrapNav"));
        assert!(!script.contains("addEventListener(\"popstate\""));
        assert!(!script.contains("addEventListener('popstate'"));
        assert!(!script.contains("push(\"navigate\""));        // Clicks (the only navigation driver) still capture.
        assert!(script.contains("\"click\""));
    }

    #[test]
    fn pause_resume_clear_scripts_manage_the_flag_and_queue() {
        let pause = pause_script();
        assert!(pause.contains("__keresHumanPaused = true"));
        assert!(pause.contains("__keresHumanEvents = []"));
        let resume = resume_script();
        assert!(resume.contains("__keresHumanPaused = false"));
        assert!(resume.contains("__keresHumanEvents = []"));
        let clear = clear_capture_script();
        assert!(clear.contains("__keresHumanEvents = []"));
        assert!(clear.contains("__keresHumanPaused = false"));
        assert!(clear.contains("__keresSuppressCapture = false"));
        assert!(clear.contains("__keres_hrec_queue__"));
    }
}

pub fn selection_text_script() -> String {
    r##"
(() => {
  const sel = window.getSelection();
  if (sel && sel.toString().trim().length > 0) return JSON.stringify({ ok: true, text: sel.toString().slice(0, 8000) });
  const active = document.activeElement;
  if (active && (active.tagName === "INPUT" || active.tagName === "TEXTAREA")) {
    const v = (active.value || "").slice(active.selectionStart || 0, active.selectionEnd || active.value.length);
    if (v.trim()) return JSON.stringify({ ok: true, text: v.slice(0,8000) });
  }
  return JSON.stringify({ ok: false });
})();
"##.to_string()
}
