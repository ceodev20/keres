//! Shared JavaScript expressions for the CDP and BiDi automation adapters
//! (Stage 10).
//!
//! Both protocols can evaluate the same JavaScript to resolve locators, drive
//! element-level DOM work, and collect snapshots. Keeping the expressions here
//! guarantees the two adapters behave identically and makes the behavior
//! testable in isolation. The expressions are plain ES5-compatible code that
//! runs inside the page — never in Keres' process, and never near Keres
//! secrets.

use serde_json::json;

use crate::automation::model::{Locator, SnapshotLimits, StorageType};

/// Builds a JS expression that resolves the given [`Locator`] to a DOM element
/// (or `null`). The expression is an IIFE so it can be embedded into
/// `Runtime.evaluate`/`script.evaluate` with arguments inlined. Each strategy
/// provides exactly the fields the finder consumes (`value`/`exact`, `role`/
/// `name`, ...) so no strategy can read a missing field.
pub fn locator_find_expression(locator: &Locator) -> String {
    match locator {
        // A chain resolves through the all-matches matcher (see
        // [`locator_matches_expression`]); the single best match is the
        // first element it returns.
        Locator::Chained { .. } => {
            let matches = locator_matches_expression(locator);
            format!("{matches}[0] || null")
        }
        other => {
            let arg = locator_arg(other);
            format!("({})", locator_finder(arg.to_string()))
        }
    }
}

/// Maps a locator onto the argument object the injected finders consume.
fn locator_arg(locator: &Locator) -> serde_json::Value {
    match locator {
        Locator::Css { selector } => json!({ "strategy": "css", "value": selector }),
        Locator::XPath { expression } => json!({ "strategy": "xpath", "value": expression }),
        Locator::Text { text, exact } => {
            json!({ "strategy": "text", "value": text, "exact": exact })
        }
        Locator::Role { role, name } => json!({ "strategy": "role", "role": role, "name": name }),
        Locator::Label { text } => json!({ "strategy": "label", "value": text, "exact": false }),
        Locator::Placeholder { text } => json!({ "strategy": "placeholder", "value": text }),
        Locator::TestId { id } => json!({ "strategy": "testid", "value": id }),
        Locator::Chained { parts } => json!({
            "chain": parts.iter().map(locator_arg).collect::<Vec<_>>(),
        }),
    }
}

/// Builds a JS expression that resolves a locator to **every** matching
/// element, as an array.
///
/// This is the matcher the Playwright protocol needs: Playwright resolves
/// selectors server-side and enforces *strict mode* — an ambiguous selector
/// is an error, not a silent "first match wins". Counting matches requires
/// the full set, and resolving a `>>` chain requires resolving each part
/// inside the previous part's match.
///
/// The single-part strategies intentionally differ from
/// [`locator_finder`]: that finder RANKS candidates (visible beats hidden,
/// exact beats substring) and returns the best one, which is right for the
/// Keres-native client. This matcher returns every candidate so the caller
/// can decide what ambiguity means.
pub fn locator_matches_expression(locator: &Locator) -> String {
    format!("({})", matches_finder(locator_arg(locator).to_string()))
}

/// Builds a JS expression that counts the elements matching a locator.
pub fn locator_count_expression(locator: &Locator) -> String {
    let matches = locator_matches_expression(locator);
    format!("({matches} || []).length")
}

/// The all-matches finder. Mirrors [`locator_finder`]'s strategies but returns
/// the full candidate set, and can resolve a chain part by part.
fn matches_finder(spec_json: String) -> String {
    format!(
        r#"(function() {{
  const spec = {spec_json};
  const normalize = (value) => (value === null || value === undefined)
    ? ""
    : String(value).replace(/\s+/g, " ").trim().toLowerCase();
  const textOf = (el) => (el.innerText || el.textContent || "").trim();
  const defaultRole = (el) => {{
    const t = el.tagName.toLowerCase();
    if (t === "button") return "button";
    if (t === "a") return "link";
    if (t === "input") {{
      const ty = (el.type || "").toLowerCase();
      if (ty === "checkbox") return "checkbox";
      if (ty === "radio") return "radio";
      if (ty === "submit" || ty === "button" || ty === "image" || ty === "reset") return "button";
      return "textbox";
    }}
    if (t === "textarea") return "textbox";
    if (t === "select") return "combobox";
    if (t === "label") return "label";
    if (t === "h1" || t === "h2" || t === "h3" || t === "h4" || t === "h5" || t === "h6") return "heading";
    return null;
  }};
  const roleOf = (el) => el.getAttribute("role") || defaultRole(el);
  const nameOf = (el) => {{
    const tag = el.tagName.toLowerCase();
    const ty = (el.getAttribute("type") || "").toLowerCase();
    const buttonish = (tag === "input" && (ty === "submit" || ty === "button" || ty === "reset"))
      || (tag === "button" && !textOf(el));
    return el.getAttribute("aria-label") || textOf(el) || el.getAttribute("name")
      || el.getAttribute("placeholder") || el.getAttribute("alt")
      || el.getAttribute("title") || (buttonish ? (el.value || "") : "") || "";
  }};
  const inScope = (scope, selector) => {{
    try {{
      return Array.from(scope.querySelectorAll(selector));
    }} catch (_) {{
      return [];
    }}
  }};
  const matches = (part, scope) => {{
    switch (part.strategy) {{
      case "css":
        return inScope(scope, part.value);
      case "xpath": {{
        try {{
          const result = document.evaluate(
            part.value,
            scope === document ? document : scope,
            null,
            XPathResult.ORDERED_NODE_SNAPSHOT_TYPE,
            null);
          return Array.from(result.snapshotNodes);
        }} catch (_) {{
          return [];
        }}
      }}
      case "text": {{
        const needle = normalize(part.value);
        const raw = inScope(scope, "a,button,span,p,div,label,h1,h2,h3,h4,h5,h6,input,textarea,select,[role],td,li");
        const hits = raw.filter((el) => {{
          const text = normalize(textOf(el));
          return part.exact ? text === needle : text.indexOf(needle) !== -1;
        }});
        // Playwright matches the SMALLEST element containing the text: an
        // ancestor that merely wraps a hit is not itself a match.
        return hits.filter((el) => !hits.some((other) => other !== el && el.contains(other)));
      }}
      case "role": {{
        const raw = inScope(scope, "[role],a,button,input,textarea,select,label,h1,h2,h3,h4,h5,h6");
        return raw.filter((el) => roleOf(el) === part.role).filter((el) => {{
          if (!part.name) return true;
          const name = nameOf(el);
          return name === part.name || name.indexOf(part.name) !== -1;
        }});
      }}
      case "label": {{
        const needle = normalize(part.value);
        const out = [];
        for (const label of inScope(scope, "label")) {{
          const text = normalize(textOf(label));
          if (part.exact ? text === needle : text.indexOf(needle) !== -1) {{
            const forId = label.getAttribute("for");
            if (forId) {{
              const control = document.getElementById(forId);
              if (control) {{ out.push(control); continue; }}
            }}
            const embedded = label.querySelector("input,textarea,select,button");
            out.push(embedded || label);
          }}
        }}
        return out;
      }}
      case "placeholder":
        return inScope(scope, "input,textarea").filter(
          (el) => (el.getAttribute("placeholder") || "") === part.value);
      case "testid":
        return inScope(scope, "[data-testid],[data-test-id]").filter(
          (el) => el.getAttribute("data-testid") === part.value
            || el.getAttribute("data-test-id") === part.value);
    }}
    return [];
  }};
  const resolve = (node) => {{
    if (node.chain) {{
      let scopes = [document];
      for (const part of node.chain) {{
        const next = [];
        for (const scope of scopes) {{
          for (const el of matches(part, scope)) next.push(el);
        }}
        scopes = next;
      }}
      return scopes;
    }}
    return matches(node, document);
  }};
  return resolve(spec);
}})()"#,
        spec_json = spec_json
    )
}

/// The locator-finder function body. Takes a `{strategy,value,name,exact}`
/// object and returns the first matching element or `null`.
fn locator_finder(arg_json: String) -> String {
    format!(
        r#"(function() {{
  const arg = {arg_json};
  const all = (sel) => Array.from(document.querySelectorAll(sel));
  const textOf = (el) => (el.innerText || el.textContent || "").trim();
  // A match on the WRONG element is worse than no match: the action
  // "succeeds" on a hidden ancestor or decoy and replay silently does
  // nothing (or clicks a stranger link). So every fuzzy strategy below
  // ranks candidates instead of returning the first DOM-order hit:
  // visible beats hidden, exact beats substring, interactive tags beat
  // containers, tighter text beats longer text, DOM order only breaks ties.
  const isVisible = (el) => {{
    try {{
      if (!el.getClientRects || el.getClientRects().length === 0) return false;
      const st = getComputedStyle(el);
      if (st.display === "none" || st.visibility === "hidden") return false;
      return true;
    }} catch (_) {{ return true; }}
  }};
  const interactive = (el) => {{
    const t = el.tagName.toLowerCase();
    return (t === "a" || t === "button" || t === "input" || t === "textarea" || t === "select") ? 0 : 1;
  }};
  // Lowest score wins. Exact text always outranks substring matches.
  const rankText = (value, exact, candidates) => {{
    const scored = [];
    for (const el of candidates) {{
      const text = textOf(el);
      const isExact = text === value;
      if (exact ? !isExact : text.indexOf(value) === -1) continue;
      scored.push([isVisible(el) ? 0 : 1, isExact ? 0 : 1, interactive(el), text.length, el]);
    }}
    if (scored.length === 0) return null;
    scored.sort((a, b) => (a[0]-b[0]) || (a[1]-b[1]) || (a[2]-b[2]) || (a[3]-b[3]));
    return scored[0][4];
  }};
  const defaultRole = (el) => {{
    const t = el.tagName.toLowerCase();
    if (t === "button") return "button";
    if (t === "a") return "link";
    if (t === "input") {{
      const ty = (el.type || "").toLowerCase();
      if (ty === "checkbox") return "checkbox";
      if (ty === "radio") return "radio";
      if (ty === "submit" || ty === "button" || ty === "image" || ty === "reset") return "button";
      return "textbox";
    }}
    if (t === "textarea") return "textbox";
    if (t === "select") return "combobox";
    if (t === "label") return "label";
    if (t === "h1" || t === "h2" || t === "h3" || t === "h4" || t === "h5" || t === "h6") return "heading";
    return null;
  }};
  switch (arg.strategy) {{
    case "css":
      return document.querySelector(arg.value);
    case "xpath": {{
      const result = document.evaluate(arg.value, document, null, XPathResult.FIRST_ORDERED_NODE_TYPE, null);
      return result.singleNodeValue;
    }}
    case "text": {{
      return rankText(arg.value, arg.exact === true, all("a,button,span,p,div,label,h1,h2,h3,h4,h5,h6,input,textarea,select,[role],td,li"));
    }}
    case "role": {{
      const cands = [];
      // The candidate list must cover every role `defaultRole` can produce.
      // Headings were missing: `getByRole("heading", {{ name }})` — one of
      // the most common Playwright locators — could never match, because
      // no h1–h6 element was ever considered.
      for (const el of all("[role],a,button,input,textarea,select,label,h1,h2,h3,h4,h5,h6")) {{
        if ((el.getAttribute("role") || defaultRole(el)) === arg.role) cands.push(el);
      }}
      if (cands.length === 0) return null;
      if (!arg.name) {{
        // No name: first VISIBLE element with the role, never a hidden one
        // when a visible one exists.
        cands.sort((a, b) => (isVisible(a) ? 0 : 1) - (isVisible(b) ? 0 : 1));
        return cands[0];
      }}
      // Rank by the same accessible-name set the recorder captures
      // (aria-label, text, name, placeholder, alt, title). The live `value`
      // is a name ONLY for button-type inputs (submit/button/reset, or a
      // textless <button>) — for text fields the value is user data that
      // changes on every fill, and treating it as identity poisons the
      // locator the moment the field is filled (re-runs and restarts stop
      // matching their own field).
      const scored = [];
      for (const el of cands) {{
        const tagL = el.tagName.toLowerCase();
        const ty = (el.getAttribute("type") || "").toLowerCase();
        const buttonish = (tagL === "input" && (ty === "submit" || ty === "button" || ty === "reset"))
          || (tagL === "button" && !textOf(el));
        const name = el.getAttribute("aria-label") || textOf(el) || el.getAttribute("name")
          || el.getAttribute("placeholder") || el.getAttribute("alt")
          || el.getAttribute("title") || (buttonish ? (el.value || "") : "") || "";
        const isExact = name === arg.name;
        if (!isExact && name.indexOf(arg.name) === -1) continue;
        scored.push([isVisible(el) ? 0 : 1, isExact ? 0 : 1, name.length, el]);
      }}
      if (scored.length === 0) return null;
      scored.sort((a, b) => (a[0]-b[0]) || (a[1]-b[1]) || (a[2]-b[2]));
      return scored[0][3];
    }}
    case "label": {{
      const labels = all("label");
      for (const label of labels) {{
        const text = textOf(label);
        if (arg.exact ? text === arg.value : text.indexOf(arg.value) !== -1) {{
          const forId = label.getAttribute("for");
          if (forId) {{
            const control = document.getElementById(forId);
            if (control) return control;
          }}
          const embedded = label.querySelector("input,textarea,select,button");
          if (embedded) return embedded;
          return label;
        }}
      }}
      return null;
    }}
    case "placeholder": {{
      const candidates = all("input,textarea");
      for (const el of candidates) {{
        if ((el.getAttribute("placeholder") || "") === arg.value) return el;
      }}
      return null;
    }}
    case "testid": {{
      const candidates = all("[data-testid],[data-test-id]");
      for (const el of candidates) {{
        if (el.getAttribute("data-testid") === arg.value || el.getAttribute("data-test-id") === arg.value) return el;
      }}
      return null;
    }}
  }}
  return null;
}})()"#,
        arg_json = arg_json
    )
}

/// Builds the snapshot collector expression. Returns a JSON-serializable object
/// with `url`, `title`, `elements`, and `truncated`.
pub fn snapshot_expression(limits: &SnapshotLimits) -> String {
    let limits_json = json!({
        "maxElements": limits.max_elements,
        "maxTextLength": limits.max_text_length,
        "interactiveOnly": limits.interactive_only,
        "visibleOnly": limits.visible_only,
    });
    format!(
        r#"(function() {{
  const limits = {limits_json};
  const out = [];
  const maxElements = limits.maxElements;
  const maxText = limits.maxTextLength;
  const interactiveOnly = limits.interactiveOnly;
  const visibleOnly = limits.visibleOnly;
  const interactive = (el) =>
    ["A","BUTTON","INPUT","TEXTAREA","SELECT","OPTION","LABEL"].indexOf(el.tagName) !== -1 || el.getAttribute("role");
  const roleOf = (el) => {{
    if (el.getAttribute("role")) return el.getAttribute("role");
    const t = el.tagName.toLowerCase();
    if (t === "button") return "button";
    if (t === "a") return "link";
    if (t === "input") {{
      const ty = (el.type || "").toLowerCase();
      if (ty === "checkbox") return "checkbox";
      if (ty === "radio") return "radio";
      // Activator inputs are buttons, NOT textboxes: reporting them as
      // textbox hides them from the model (no visible text) and poisons
      // empty/filled-field accounting (a value="Submit" button looks like a
      // filled text field). Observed live on a registration submit input.
      if (ty === "submit" || ty === "button" || ty === "image" || ty === "reset") return "button";
      return "textbox";
    }}
    if (t === "textarea") return "textbox";
    if (t === "select") return "combobox";
    if (t === "label") return "label";
    if (t === "img") return "image";
    if (["h1","h2","h3","h4","h5","h6"].indexOf(t) !== -1) return "heading";
    return null;
  }};
  const visible = (el) => {{
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && el.offsetParent !== null;
  }};
  const cssPath = (el) => {{
    // Blueprint IR v2 (ADR-027): semantic selectors first, positional chains
    // last. A stable hook survives list/ad insertions; `nth-of-type` does not.
    const esc = (v) => v.replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    const id = el.getAttribute && el.getAttribute("id");
    // An unescaped '#' + id throws on framework ids containing ':' (ad-heavy
    // pages rotate them in), which would abort the ENTIRE snapshot. Escape
    // properly and never let selector probing throw (observed live: instant
    // BROWSER_ACTION_FAILED snapshots on emailnator).
    if (id && /^[A-Za-z][A-Za-z0-9_:.-]*$/.test(id)) {{
      try {{
        const escId = (typeof CSS !== "undefined" && CSS.escape) ? CSS.escape(id) : id;
        if (document.querySelectorAll('#' + escId).length === 1) return '#' + escId;
      }} catch (e) {{}}
    }}
    for (const a of ["data-testid", "aria-label", "name"]) {{
      const v = el.getAttribute && el.getAttribute(a);
      if (v) {{
        const sel = el.tagName.toLowerCase() + "[" + a + "=\"" + esc(v) + "\"]";
        try {{ if (document.querySelectorAll(sel).length === 1) return sel; }} catch (e) {{}}
      }}
    }}
    const parts = [];
    let node = el;
    while (node && node.nodeType === 1 && node.tagName !== "BODY") {{
      let index = 1;
      let sibling = node.previousElementSibling;
      while (sibling) {{
        if (sibling.tagName === node.tagName) index++;
        sibling = sibling.previousElementSibling;
      }}
      parts.unshift(node.tagName.toLowerCase() + ":nth-of-type(" + index + ")");
      node = node.parentElement;
    }}
    if (parts.length === 0) return "body";
    return "body > " + parts.join(" > ");
  }};
  const visit = (el, depth) => {{
    if (out.length >= maxElements) return true;
    if (depth > 64) return false;
    if (["SCRIPT","STYLE","NOSCRIPT","TEMPLATE","HEAD"].indexOf(el.tagName) !== -1) return false;
    const vis = visible(el);
    if (visibleOnly && !vis) return false;
    const isInteractive = !!interactive(el);
    if (interactiveOnly && !isInteractive) {{
      for (const child of el.children) if (visit(child, depth + 1)) return true;
      return false;
    }}
    let text = null;
    if (el.childElementCount === 0 || textOf(el) !== "") {{
      text = textOf(el).slice(0, maxText);
      if (text === "") text = null;
    }}
    const attributes = {{}};
    for (const a of ["href","src","alt","type","aria-label","placeholder","title","data-testid","name"]) {{
      const v = el.getAttribute(a);
      if (v !== null) attributes[a] = v;
    }}
    const inputTy = (el.tagName === "INPUT") ? ((el.type || "").toLowerCase()) : "";
    const nonTextualInput = ["submit","button","image","reset","checkbox","radio","hidden","file"].indexOf(inputTy) !== -1;
    const node = {{
      tag: el.tagName.toLowerCase(),
      role: roleOf(el),
      name: el.getAttribute("aria-label") || (el.getAttribute("name") || null),
      text: text,
      value: (el.tagName === "INPUT" || el.tagName === "TEXTAREA") ? (el.value || null) : null,
      states: {{
        visible: vis,
        enabled: !el.disabled,
        checked: !!el.checked,
        editable: !el.disabled && !el.readOnly && el.tagName !== "SELECT" && el.tagName !== "A" && !nonTextualInput
      }},
      attributes: attributes,
      selector: cssPath(el),
      children: []
    }};
    out.push(node);
    for (const child of el.children) {{
      if (visit(child, depth + 1)) return true;
    }}
    return false;
  }};
  function textOf(el) {{ return (el.innerText || el.textContent || "").trim(); }}
  const root = document.body || document.documentElement;
  if (root) visit(root, 0);
  return {{ url: location.href, title: document.title, elements: out, truncated: out.length >= maxElements }};
}})()"#,
        limits_json = limits_json
    )
}

/// Expression computing a stable, unique CSS path for an element (Blueprint
/// IR v2: semantic hooks first — `#id`, `[data-testid]`, `[aria-label]` —
/// positional `nth-of-type` chains last). Used to turn a located
/// element into a selector that can be re-resolved later.
pub fn css_path_expression() -> &'static str {
    r#"(function(el) {
  if (el.getAttribute) {
    var id = el.getAttribute("id");
    if (id && /^[A-Za-z][A-Za-z0-9_:.-]*$/.test(id)) {
      try {
        var escId = (typeof CSS !== "undefined" && CSS.escape) ? CSS.escape(id) : id;
        if (document.querySelectorAll('#' + escId).length === 1) return '#' + escId;
      } catch (e) {}
    }
    var hooks = ["data-testid", "aria-label", "name"];
    for (var i = 0; i < hooks.length; i++) {
      var v = el.getAttribute(hooks[i]);
      if (v) {
        var sel = el.tagName.toLowerCase() + '[' + hooks[i] + '="' + v.replace(/\\/g, "\\\\").replace(/"/g, '\\"') + '"]';
        try { if (document.querySelectorAll(sel).length === 1) return sel; } catch (e) {}
      }
    }
  }
  const parts = [];
  let node = el;
  while (node && node.nodeType === 1 && node.tagName !== "BODY") {
    let index = 1;
    let sibling = node.previousElementSibling;
    while (sibling) {
      if (sibling.tagName === node.tagName) index++;
      sibling = sibling.previousElementSibling;
    }
    parts.unshift(node.tagName.toLowerCase() + ":nth-of-type(" + index + ")");
    node = node.parentElement;
  }
  if (parts.length === 0) return "body";
  return "body > " + parts.join(" > ");
})"#
}

/// Expression resolving a [`Locator`] to a stable CSS selector string (or
/// `null` if no element matches). Resolving elements to selectors avoids the
/// protocol object-id/shared-id lifetime issues across engines.
pub fn resolve_selector_expression(locator: &Locator) -> String {
    let find = locator_find_expression(locator);
    format!(
        "(function() {{ const el = {find}; if (!el) return null; return ({})(el); }})()",
        css_path_expression()
    )
}

/// Expression returning the element's bounding-rect center and size.
pub fn element_rect_expression() -> &'static str {
    r#"(function(sel) {
  const el = document.querySelector(sel);
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return { x: r.x + r.width / 2, y: r.y + r.height / 2, width: r.width, height: r.height };
})"#
}

/// Expression setting an input's value and dispatching input/change events
/// (the standard fill semantics). Uses the native `value` setter so framework
/// controlled inputs (React/Angular track the descriptor) actually see the
/// change; plain property assignment is invisible to them and silent-fills
/// with a stale empty value.
pub fn fill_expression() -> &'static str {
    r#"(function(sel, value) {
  const el = document.querySelector(sel);
  if (!el) return null;
  const t = el.tagName;
  if (t !== "INPUT" && t !== "TEXTAREA" && t !== "SELECT") return false;
  el.focus();
  const proto = el instanceof HTMLTextAreaElement
    ? HTMLTextAreaElement.prototype
    : el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
  const setter = Object.getOwnPropertyDescriptor(proto, "value");
  if (setter && setter.set) setter.set.call(el, value); else el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
  return true;
})"#
}

/// Expression focusing an element (the basis for `type_text`/`press`).
pub fn focus_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; el.focus(); return true; })"#
}

pub fn blur_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; el.blur(); return true; })"#
}

/// Expression checking or unchecking a checkbox/radio.
pub fn check_expression(checked: bool) -> &'static str {
    if checked {
        r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; if (!el.checked) el.click(); return true; })"#
    } else {
        r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; if (el.checked) el.click(); return true; })"#
    }
}

/// Expression clicking an element via the DOM (the reliable click path for
/// engines whose BiDi pointer synthesis does not emit click events).
pub fn click_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; el.click(); return true; })"#
}

/// Expression double-clicking an element (two DOM clicks + a dblclick event).
pub fn double_click_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; el.click(); el.click(); el.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); return true; })"#
}

/// Expression selecting options by value or text.
pub fn select_option_expression() -> &'static str {
    r#"(function(sel, values) {
  const el = document.querySelector(sel);
  if (!el) return null;
  if (el.tagName !== "SELECT") return false;
  const wanted = Array.isArray(values) ? values : [values];
  for (const opt of Array.from(el.options)) {
    if (wanted.indexOf(opt.value) !== -1 || wanted.indexOf(opt.text) !== -1) opt.selected = true;
  }
  el.dispatchEvent(new Event("change", { bubbles: true }));
  return true;
})"#
}

/// Expression scrolling an element into view.
pub fn scroll_into_view_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; el.scrollIntoView({ behavior: "instant", block: "center" }); return true; })"#
}

/// Expression reading visible text. When the matched element is itself a
/// frame, its same-origin document's body text is what a reader sees — an
/// `<iframe>` element has no text of its own, so without this branch
/// extracting "the email body" from an embedded viewer is impossible.
/// Form fields report their live `value`: `innerText` only holds a
/// textarea's *default* text, so copying a filled field returned stale or
/// empty content (observed live: email bodies in viewer textareas).
/// Cross-origin frames (and empty ones) yield null: an honest miss that the
/// fallback chain can continue from, never fabricated text.
pub fn get_text_expression() -> &'static str {
    r#"(function(sel) {
  const el = document.querySelector(sel);
  if (!el) return null;
  const tag = el.tagName;
  if (tag === "IFRAME" || tag === "FRAME") {
    try {
      const doc = el.contentDocument;
      if (!doc || !doc.body) return null;
      const text = ((doc.body.innerText || doc.body.textContent) || "").trim();
      return text === "" ? null : text;
    } catch (_) { return null; }
  }
  if (tag === "TEXTAREA" || tag === "SELECT") {
    const v = (el.value || "").trim();
    return v === "" ? null : v;
  }
  if (tag === "INPUT") {
    const ty = (el.getAttribute("type") || "").toLowerCase();
    if (ty === "checkbox" || ty === "radio") return el.checked ? "checked" : null;
    if (ty === "submit" || ty === "button" || ty === "image" || ty === "reset" || ty === "file" || ty === "hidden") {
      const v = (el.value || "").trim();
      return v === "" ? null : v;
    }
    const v = (el.value || "").trim();
    return v === "" ? null : v;
  }
  return (el.innerText || el.textContent || "").trim();
})"#
}

/// Arms a one-shot probe that records whether the element received a click.
///
/// A synthesised mouse event can be swallowed by the browser (a background
/// window, a busy compositor) while the automation still reports success.
/// The probe turns "the click was delivered" into something the runtime can
/// CHECK instead of assume.
pub fn arm_click_probe_expression() -> &'static str {
    r#"(function(sel) {
  const el = document.querySelector(sel);
  if (!el) return false;
  el.__keresClickSeen = false;
  el.addEventListener('click', function () { el.__keresClickSeen = true; }, { once: true, capture: true });
  return true;
})"#
}

/// Reads the probe armed by [`arm_click_probe_expression`].
///
/// - `"landed"` — the element received the click.
/// - `"gone"` — the element is no longer in the document: the click
///   navigated away, which is the strongest possible proof it landed.
/// - `"missed"` — the element is still there and never saw a click: the
///   input was swallowed and the caller should fall back.
pub fn click_probe_landed_expression() -> &'static str {
    r#"(function(sel) {
  const el = document.querySelector(sel);
  if (!el) return 'gone';
  return el.__keresClickSeen ? 'landed' : 'missed';
})"#
}

pub fn get_attribute_expression() -> &'static str {
    r#"(function(sel, name) { const el = document.querySelector(sel); if (!el) return null; const v = el.getAttribute(name); return v === null ? null : v; })"#
}

pub fn get_property_expression() -> &'static str {
    r#"(function(sel, name) { const el = document.querySelector(sel); if (!el) return null; const v = el[name]; if (typeof v === "object") return JSON.stringify(v); return v; })"#
}

pub fn get_html_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; return el.outerHTML; })"#
}

pub fn is_visible_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0 && el.offsetParent !== null; })"#
}

/// Expression reporting whether an overlay/ad intercepts a coordinate click at
/// a viewport point: `{ covered, reason }` where `covered` is true when the
/// topmost painted element at (x, y) is neither the target nor one of its
/// descendants. `reason` names the covering element for diagnostics.
pub fn is_covered_expression() -> &'static str {
    r##"(function(sel, x, y) {
  const el = document.querySelector(sel);
  if (!el) return { covered: false, reason: 'missing' };
  const top = document.elementFromPoint(x, y);
  if (!top) return { covered: true, reason: 'no element at point' };
  if (top === el || el.contains(top)) return { covered: false, reason: 'ok' };
  let info = top.tagName.toLowerCase();
  if (top.id) info += '#' + top.id;
  const cls = typeof top.className === 'string' ? top.className.trim().split(/\s+/).slice(0, 2).join('.') : '';
  if (cls) info += '.' + cls;
  const txt = (top.innerText || top.textContent || '').trim().slice(0, 40);
  return { covered: true, reason: info + (txt ? ' ' + JSON.stringify(txt) : '') };
})"##
}

pub fn is_enabled_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; return !el.disabled; })"#
}

pub fn is_checked_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; return !!el.checked; })"#
}

pub fn is_editable_expression() -> &'static str {
    r#"(function(sel) { const el = document.querySelector(sel); if (!el) return null; return !el.disabled && !el.readOnly && el.tagName !== "SELECT" && el.tagName !== "A"; })"#
}

/// Expression reading a storage area (local or session) into an array of
/// `{key, value}` objects.
pub fn storage_get_expression(storage_type: StorageType) -> String {
    let area = match storage_type {
        StorageType::Local => "localStorage",
        StorageType::Session => "sessionStorage",
    };
    format!(
        r#"(function() {{
  const s = {area};
  const out = [];
  for (let i = 0; i < s.length; i++) {{
    const k = s.key(i);
    out.push({{ key: k, value: s.getItem(k) }});
  }}
  return out;
}})()"#
    )
}

pub fn storage_set_expression(storage_type: StorageType) -> String {
    let area = match storage_type {
        StorageType::Local => "localStorage",
        StorageType::Session => "sessionStorage",
    };
    format!(r#"(function(key, value) {{ {area}.setItem(key, value); return true; }})"#)
}

pub fn storage_remove_expression(storage_type: StorageType) -> String {
    let area = match storage_type {
        StorageType::Local => "localStorage",
        StorageType::Session => "sessionStorage",
    };
    format!(r#"(function(key) {{ {area}.removeItem(key); return true; }})"#)
}

pub fn storage_clear_expression(storage_type: StorageType) -> String {
    let area = match storage_type {
        StorageType::Local => "localStorage",
        StorageType::Session => "sessionStorage",
    };
    format!(r#"(function() {{ {area}.clear(); return true; }})"#)
}

/// Expression returning the current URL and ready state (used by waits).
pub fn page_state_expression() -> &'static str {
    r#"(function() { return { url: location.href, readyState: document.readyState, resourceCount: performance.getEntriesByType("resource").length }; })()"#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locator_expression_embeds_strategy_and_value() {
        let expression = locator_find_expression(&Locator::Css {
            selector: "#submit".to_string(),
        });
        assert!(expression.contains("css"));
        assert!(expression.contains("#submit"));
        assert!(expression.contains("document.querySelector"));
    }

    #[test]
    fn fill_expression_uses_the_native_value_setter() {
        // Framework-controlled inputs (React/Angular) ignore plain `el.value`
        // assignment; the fill path must go through the native setter so the
        // value actually lands and the model sees a real change.
        let expression = fill_expression();
        assert!(
            expression.contains("getOwnPropertyDescriptor"),
            "{expression}"
        );
        assert!(
            expression.contains("HTMLInputElement.prototype"),
            "{expression}"
        );
        assert!(expression.contains("HTMLTextAreaElement"), "{expression}");
        assert!(expression.contains(".set.call(el, value)"), "{expression}");
        assert!(expression.contains(r#"new Event("input""#), "{expression}");
    }

    #[test]
    fn locator_expression_quotes_values_as_json() {
        // The value is embedded via JSON, so a quote inside the value is
        // escaped rather than breaking out of the JS string literal.
        let expression = locator_find_expression(&Locator::Css {
            selector: "\"; alert(1); //".to_string(),
        });
        assert!(expression.contains(r#"\"; alert(1); //"#));
    }

    #[test]
    fn snapshot_expression_embeds_limits() {
        let expression = snapshot_expression(&SnapshotLimits::default());
        assert!(expression.contains("maxElements"));
        assert!(expression.contains("200"));
    }

    #[test]
    fn storage_expressions_target_the_right_area() {
        assert!(storage_get_expression(StorageType::Local).contains("localStorage"));
        assert!(storage_get_expression(StorageType::Session).contains("sessionStorage"));
        assert!(storage_set_expression(StorageType::Session).contains("sessionStorage"));
    }

    #[test]
    fn check_expression_reflects_target_state() {
        assert!(check_expression(true).contains("if (!el.checked)"));
        assert!(check_expression(false).contains("if (el.checked)"));
    }

    #[test]
    fn covered_expression_tests_hit_testing_semantics() {
        let expression = is_covered_expression();
        // Must consider a descendant of the target a clean hit.
        assert!(expression.contains("el.contains(top)"), "{expression}");
        // Must treat a sibling/overlay covering the point as covered.
        assert!(expression.contains("top === el"), "{expression}");
        assert!(expression.contains("elementFromPoint"), "{expression}");
        // The reason string names the overlay for diagnostics.
        assert!(expression.contains("reason"), "{expression}");
    }
}
