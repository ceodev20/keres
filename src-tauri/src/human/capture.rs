//! Human capture — injected JS that observes real user interactions in the page.

/// The script injected via `AutomationOperation::Evaluate`.
pub fn capture_script() -> String {
    r##"
(() => {
  if (window.__keresHumanCaptureInstalled) return "already installed";
  window.__keresHumanCaptureInstalled = true;
  window.__keresHumanEvents = window.__keresHumanEvents || [];

  function cssPath(el) {
    if (!el || el === document.documentElement) return "html";
    const parts = [];
    let cur = el;
    let depth = 0;
    while (cur && cur !== document.documentElement && depth < 6) {
      let sel = cur.tagName.toLowerCase();
      if (cur.id) { sel += "#" + CSS.escape(cur.id); parts.unshift(sel); break; }
      if (cur.classList && cur.classList.length > 0) {
        const cls = Array.from(cur.classList).slice(0,2).map(c => "."+CSS.escape(c)).join("");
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

  function push(kind, el, extra) {
    try {
      const entry = {
        kind,
        selector: el ? cssPath(el) : null,
        tag: el ? el.tagName.toLowerCase() : null,
        role: el ? (el.getAttribute("role") || null) : null,
        name: el ? (el.getAttribute("aria-label") || el.getAttribute("name") || null) : null,
        text: el ? ((el.innerText || el.textContent || "").trim().slice(0, 200) || null) : null,
        pageUrl: location.href,
        ts: Date.now(),
        ...extra
      };
      window.__keresHumanEvents.push(entry);
      if (window.__keresHumanEvents.length > 400) window.__keresHumanEvents.shift();
    } catch(_) {}
  }

  document.addEventListener("click", (e) => {
    const el = e.target.closest('a, button, [role="button"], input, [onclick]');
    push("click", el || e.target, {});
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

  const origPush = history.pushState;
  const origReplace = history.replaceState;
  function wrapNav(fn, kind) {
    return function(...args) {
      const ret = fn.apply(this, args);
      push(kind, null, { url: location.href });
      return ret;
    };
  }
  history.pushState = wrapNav(origPush, "navigate");
  history.replaceState = wrapNav(origReplace, "navigate");
  window.addEventListener("popstate", () => push("navigate", null, { url: location.href }));

  return "installed";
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
  return JSON.stringify(out);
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
  if (attr === "text") value = (el.innerText || el.textContent || "").trim();
  else if (attr === "value") value = el.value !== undefined ? el.value : "";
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
