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

/// Shared in-page helpers injected by the adapters' selector-based evaluation
/// path, and by the locator finders below.
///
/// `>>>` is the shadow-piercing separator: `host >>> inner` resolves `host` in
/// the current root, then `inner` inside host's **open** shadow root. Chains
/// nest (`outer >>> inner-host >>> field`). A plain selector keeps its normal
/// `document.querySelector` meaning, so existing recordings never change
/// behavior.
///
/// The helpers are plain in-page code with no Keres dependencies. They never
/// touch Keres secrets and never escape the inspected document.
pub fn shadow_query_helpers() -> &'static str {
    r###"
  const __keresResolveAll = function(scope, selector) {
    let nodes = [scope || document];
    const parts = String(selector == null ? "" : selector).split(">>>");
    for (let i = 0; i < parts.length; i++) {
      const part = parts[i].trim();
      if (!part) continue;
      const next = [];
      for (const node of nodes) {
        if (!node) continue;
        const host = (i === 0) ? node : node.shadowRoot;
        if (!host) continue;
        try { next.push.apply(next, Array.from(host.querySelectorAll(part))); } catch (_) {}
      }
      nodes = next;
      if (nodes.length === 0) return [];
    }
    return nodes;
  };
  const __keresResolve = function(scope, selector) {
    return __keresResolveAll(scope, selector)[0] || null;
  };
  const __keresResolveEl = function(selector) { return __keresResolve(document, selector); };
  const __keresDeepAll = function(root, selector) {
    const out = [];
    const walk = function(node) {
      if (!node) return;
      try { out.push.apply(out, Array.from(node.querySelectorAll(selector))); } catch (_) {}
      let hosts = [];
      try { hosts = Array.from(node.querySelectorAll("*")); } catch (_) {}
      for (const host of hosts) {
        if (host.shadowRoot) walk(host.shadowRoot);
      }
    };
    walk(root || document);
    return out;
  };
  // Visibility is part of target choice, not an afterthought: custom
  // elements frequently keep a hidden light-DOM <input name="q"> for form
  // submission next to the visible control inside their shadow tree.
  // Filling the hidden decoy makes the step "succeed" with no user-visible
  // effect (observed live on reddit-search-large).
  const __keresVisible = function(el) {
    if (!el) return false;
    try {
      const r = el.getBoundingClientRect();
      // Sub-pixel/1px stubs are hidden form plumbing, not user controls.
      if (!(r.width > 1 && r.height > 1)) return false;
      // Entirely off the left/top/right edge (e.g. left:-9999px decoys).
      if (r.right <= 0 || r.bottom <= 0) return false;
      if (r.left >= (window.innerWidth || document.documentElement.clientWidth || 0)) return false;
      const st = getComputedStyle(el);
      if (st.display === "none" || st.visibility === "hidden") return false;
      if (st.opacity === "0") return false;
      if (el.hidden || el.getAttribute("aria-hidden") === "true") return false;
      return true;
    } catch (_) { return true; }
  };
  // The field a custom element actually renders. A recorded/picked host
  // (event retargeting hands us the custom element, not its inner control)
  // must still fill/type into the real input inside the open shadow tree.
  // BFS visits light and shadow children together and returns the first
  // VISIBLE field; hidden fields are only a last-resort fallback.
  const __keresEditable = function(el) {
    if (!el) return null;
    const isField = (node) => {
      const t = (node.tagName || "").toLowerCase();
      return t === "input" || t === "textarea" || t === "select" || !!node.isContentEditable;
    };
    if (isField(el) && __keresVisible(el)) return el;
    const collect = function(starts) {
      const queue = [];
      const push = (node) => {
        if (!node) return;
        try { for (const child of Array.from(node.children || [])) queue.push(child); } catch (_) {}
        if (node.shadowRoot) {
          try { for (const child of Array.from(node.shadowRoot.children || [])) queue.push(child); } catch (_) {}
        }
      };
      for (const start of starts) push(start);
      let fallback = null;
      while (queue.length) {
        const node = queue.shift();
        if (!node) continue;
        if (isField(node)) {
          if (!fallback) fallback = node;
          if (__keresVisible(node)) return node;
        }
        push(node);
      }
      return fallback;
    };
    // The component's real control lives in its shadow tree. A light-DOM
    // input with the same name is often a transient/hidden form fallback
    // (reddit-search-large renders one before hydration); shadow wins.
    if (el.shadowRoot) {
      const inShadow = collect(Array.from(el.shadowRoot.children || []));
      if (inShadow) return inShadow;
    }
    return collect(Array.from(el.children || []));
  };
  // Shadow-tree-only field search for a custom-element host. Deliberately
  // does NOT fall back to the host's light DOM: pre-upgrade light inputs are
  // discarded when the component hydrates.
  const __keresShadowField = function(host) {
    if (!host || !host.shadowRoot) return null;
    const queue = [];
    const push = (node) => {
      if (!node) return;
      try { for (const child of Array.from(node.children || [])) queue.push(child); } catch (_) {}
      if (node.shadowRoot) {
        try { for (const child of Array.from(node.shadowRoot.children || [])) queue.push(child); } catch (_) {}
      }
    };
    for (const child of Array.from(host.shadowRoot.children || [])) push(child);
    let fallback = null;
    while (queue.length) {
      const node = queue.shift();
      if (!node) continue;
      const t = (node.tagName || "").toLowerCase();
      const field = t === "input" || t === "textarea" || t === "select" || !!node.isContentEditable;
      if (field) {
        if (!fallback) fallback = node;
        if (__keresVisible(node)) return node;
      }
      push(node);
    }
    return fallback;
  };
  const __keresIsNativeInteractive = function(el) {
    if (!el) return false;
    const tag = (el.tagName || "").toLowerCase();
    return tag === "a" || tag === "button" || tag === "input" || tag === "textarea" ||
      tag === "select" || tag === "label" || tag === "summary";
  };
  const __keresIsAriaInteractive = function(el) {
    return !!(el && el.getAttribute && (el.getAttribute("onclick") ||
      el.getAttribute("role") || el.getAttribute("tabindex")));
  };
  const __keresFindInteractive = function(el) {
    if (!el) return null;
    const queue = [];
    const push = (node) => {
      if (!node) return;
      try { for (const child of Array.from(node.children || [])) queue.push(child); } catch (_) {}
      if (node.shadowRoot) {
        try { for (const child of Array.from(node.shadowRoot.children || [])) queue.push(child); } catch (_) {}
      }
    };
    push(el);
    let ariaFallback = null;
    while (queue.length) {
      const node = queue.shift();
      if (!node) continue;
      if (__keresIsNativeInteractive(node) && __keresVisible(node)) return node;
      if (!ariaFallback && __keresIsAriaInteractive(node) && __keresVisible(node)) {
        ariaFallback = node;
      }
      push(node);
    }
    return ariaFallback;
  };
  // A DOM click on a custom-element host would fire on the host, not on the
  // control the user actually sees. Descend to the first VISIBLE interactive
  // node inside its shadow tree; otherwise keep the resolved element.
  const __keresClickable = function(el) {
    if (!el) return null;
    if ((__keresIsNativeInteractive(el) || __keresIsAriaInteractive(el)) && __keresVisible(el)) {
      return el;
    }
    return __keresFindInteractive(el) || el;
  };
  // Stable path for re-resolving an element later. Shadow boundaries are
  // expressed with the same `>>>` separator the resolver consumes.
  const __keresCssPath = function(el) {
    if (!el) return null;
    const escape = (v) => String(v).replace(/\\/g, "\\\\").replace(/"/g, '\\"');
    const cssEscape = (v) => (typeof CSS !== "undefined" && CSS.escape) ? CSS.escape(v) : escape(v);
    const rootOf = (node) => {
      try { return node.getRootNode ? node.getRootNode() : document; } catch (_) { return document; }
    };
    const hookPath = (node, root) => {
      const id = node.getAttribute && node.getAttribute("id");
      if (id && /^[A-Za-z][A-Za-z0-9_:.-]*$/.test(id)) {
        try {
          const escId = cssEscape(id);
          if (root.querySelectorAll("#" + escId).length === 1) return "#" + escId;
        } catch (_) {}
      }
      const hooks = ["data-testid", "aria-label", "name"];
      for (const hook of hooks) {
        const value = node.getAttribute && node.getAttribute(hook);
        if (!value) continue;
        const sel = node.tagName.toLowerCase() + "[" + hook + '="' + escape(value) + '"]';
        try { if (root.querySelectorAll(sel).length === 1) return sel; } catch (_) {}
      }
      return null;
    };
    const pathInRoot = (node) => {
      const root = rootOf(node);
      const stop = root.nodeType === 9 ? root.documentElement : root;
      const parts = [];
      let current = node;
      let depth = 0;
      while (current && current.nodeType === 1 && current !== stop && depth < 10) {
        const hook = hookPath(current, root);
        if (hook) { parts.unshift(hook); break; }
        let index = 1;
        let sibling = current.previousElementSibling;
        while (sibling) {
          if (sibling.tagName === current.tagName) index++;
          sibling = sibling.previousElementSibling;
        }
        parts.unshift(current.tagName.toLowerCase() + ":nth-of-type(" + index + ")");
        current = current.parentElement;
        depth++;
      }
      if (parts.length === 0) return root.nodeType === 9 ? "html" : "";
      return parts.join(" > ");
    };
    const path = (node) => {
      const inner = pathInRoot(node);
      const root = rootOf(node);
      if (root && root.host) {
        const outer = path(root.host);
        return (outer ? outer + " >>> " : "") + inner;
      }
      return inner || "html";
    };
    return path(el);
  };
  "###
}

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
  {helpers}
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
  // Semantic strategies see open shadow roots; CSS honours the `>>>`
  // piercing separator and otherwise keeps plain querySelectorAll semantics.
  const inScope = (scope, selector) => __keresDeepAll(scope, selector);
  const cssInScope = (scope, selector) => __keresResolveAll(scope, selector);
  const matches = (part, scope) => {{
    switch (part.strategy) {{
      case "css":
        return cssInScope(scope, part.value);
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
              const labelRoot = (label.getRootNode && label.getRootNode()) || document;
              let control = null;
              try {{ control = labelRoot.getElementById ? labelRoot.getElementById(forId) : null; }} catch (_) {{}}
              if (!control) {{ try {{ control = document.getElementById(forId); }} catch (_) {{}} }}
              if (control) {{ out.push(control); continue; }}
            }}
            if (label.control) {{ out.push(label.control); continue; }}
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
        spec_json = spec_json,
        helpers = shadow_query_helpers()
    )
}

/// The locator-finder function body. Takes a `{strategy,value,name,exact}`
/// object and returns the first matching element or `null`.
fn locator_finder(arg_json: String) -> String {
    format!(
        r#"(function() {{
  const arg = {arg_json};
  {helpers}
  // Open shadow roots are part of the page a user can see and click, so
  // semantic strategies (role/text/label/placeholder/testid) search them too.
  const all = (sel) => __keresDeepAll(document, sel);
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
      return __keresResolve(document, arg.value);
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
            // A label and its control can live in the same shadow root; the
            // document-level id lookup misses that pair.
            const labelRoot = (label.getRootNode && label.getRootNode()) || document;
            let control = null;
            try {{ control = labelRoot.getElementById ? labelRoot.getElementById(forId) : null; }} catch (_) {{}}
            if (!control) {{ try {{ control = document.getElementById(forId); }} catch (_) {{}} }}
            if (control) return control;
          }}
          if (label.control) return label.control;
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
        arg_json = arg_json,
        helpers = shadow_query_helpers()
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
  {helpers}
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
    if (!(r.width > 0 && r.height > 0)) return false;
    try {{
      const st = getComputedStyle(el);
      if (st.display === "none" || st.visibility === "hidden") return false;
    }} catch (_) {{}}
    return true;
  }};
  // Blueprint IR v2 (ADR-027): semantic selectors first, positional chains
  // last. Shadow boundaries are chained with `>>>` so the snapshot can
  // address controls rendered inside custom elements.
  const cssPath = (el) => __keresCssPath(el);
  const childrenOf = (el) => {{
    const kids = Array.from(el.children || []);
    if (el.shadowRoot) {{
      try {{ kids.push.apply(kids, Array.from(el.shadowRoot.children || [])); }} catch (_) {{}}
    }}
    return kids;
  }};
  const visit = (el, depth) => {{
    if (out.length >= maxElements) return true;
    if (depth > 64) return false;
    if (["SCRIPT","STYLE","NOSCRIPT","TEMPLATE","HEAD"].indexOf(el.tagName) !== -1) return false;
    const vis = visible(el);
    if (visibleOnly && !vis) return false;
    const isInteractive = !!interactive(el);
    if (interactiveOnly && !isInteractive) {{
      for (const child of childrenOf(el)) if (visit(child, depth + 1)) return true;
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
    for (const child of childrenOf(el)) {{
      if (visit(child, depth + 1)) return true;
    }}
    return false;
  }};
  function textOf(el) {{ return (el.innerText || el.textContent || "").trim(); }}
  const root = document.body || document.documentElement;
  if (root) visit(root, 0);
  return {{ url: location.href, title: document.title, elements: out, truncated: out.length >= maxElements }};
}})()"#,
        limits_json = limits_json,
        helpers = shadow_query_helpers()
    )
}

/// Expression computing a stable, unique CSS path for an element (Blueprint
/// IR v2: semantic hooks first — `#id`, `[data-testid]`, `[aria-label]` —
/// positional `nth-of-type` chains last). Used to turn a located
/// element into a selector that can be re-resolved later.
pub fn css_path_expression() -> String {
    format!(
        r#"(function(el) {{
  {helpers}
  return __keresCssPath(el);
}})"#,
        helpers = shadow_query_helpers()
    )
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
    r#"(function(el) {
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
///
/// The argument is the resolved element. When a recording/pick points at a
/// custom-element host (event retargeting and older recordings both do), the
/// host's open shadow tree is searched for the real field, so the value lands
/// where the user would type it. Events are `composed` so listeners on the
/// host (outside the shadow root) still observe the input.
pub fn fill_expression() -> &'static str {
    r#"(function(el, value) {
  if (!el) return null;
  // A stale/repaired selector can land on a HIDDEN light-DOM twin (Reddit
  // keeps <input name="q" placeholder="Search Reddit"> hidden while the real
  // textarea lives in a shadow tree). If the resolved field is not visible,
  // prefer a visible field with the same identity anywhere on the page. The
  // lookup runs on every attempt: the real control appears only after
  // hydration, so a one-shot search would still miss it.
  const inShadowTree = function(node) {
    try {
      const root = node && node.getRootNode ? node.getRootNode() : null;
      return !!(root && root.host);
    } catch (_) { return false; }
  };
  const styleOf = function(node) {
    try {
      const st = getComputedStyle(node);
      const r = node.getBoundingClientRect();
      return {
        opacity: st.opacity, display: st.display, visibility: st.visibility,
        position: st.position, pointerEvents: st.pointerEvents,
        clip: st.clip, clipPath: st.clipPath,
        rect: { x: r.x, y: r.y, w: r.width, h: r.height },
        tabindex: node.getAttribute("tabindex"), ariaHidden: node.getAttribute("aria-hidden"),
        type: node.getAttribute("type"), hidden: !!node.hidden
      };
    } catch (_) { return null; }
  };
  const tagOf = (el.tagName || "").toLowerCase();
  const seedIsField = tagOf === "input" || tagOf === "textarea" || tagOf === "select" || !!el.isContentEditable;
  const identities = ["name", "placeholder", "aria-label"]
    .map(function(a) { return { attr: a, value: el.getAttribute ? el.getAttribute(a) : null }; })
    .filter(function(v) { return v.value && String(v.value).trim(); });
  const matchesIdentity = function(node) {
    return !identities.length || identities.some(function(v) {
      const other = node.getAttribute ? node.getAttribute(v.attr) : null;
      return other && other === v.value;
    });
  };
  // Wait the full fill window for a custom element's shadow control. A cold
  // Reddit profile can take >10 s to upgrade its header; filling the
  // pre-upgrade light input before then loses the value on replacement.
  const hostDeadline = Date.now() + 25000;
  const nearestHost = function(node) {
    let cur = node;
    while (cur && cur.nodeType === 1) {
      const tag = (cur.tagName || "").toLowerCase();
      if (tag.indexOf("-") !== -1 || cur.shadowRoot) return cur;
      cur = cur.parentElement;
    }
    return null;
  };
  const findSeed = function() {
    // The resolved element is itself a custom-element host: the host's tag is
    // stable while its shadow control hydrates later. Wait for the shadow
    // field; never use the host's pre-upgrade light-DOM input.
    const seedTag = (el.tagName || "").toLowerCase();
    const seedIsCustomHost = !seedIsField && seedTag.indexOf("-") !== -1;
    if (seedIsCustomHost) {
      const control = el.shadowRoot ? __keresShadowField(el) : null;
      if (control && __keresVisible(control)) {
        try { window.__keresSeedInfo = { chosen: "hostControl", host: seedTag, control: control.tagName.toLowerCase() }; } catch (_) {}
        return { node: control, shadow: true, waiting: false };
      }
      if (Date.now() < hostDeadline) {
        try { window.__keresSeedInfo = { chosen: "waitingHost", host: seedTag, hostShadow: !!el.shadowRoot, control: control ? control.tagName.toLowerCase() : null }; } catch (_) {}
        return { node: el, shadow: false, waiting: true };
      }
      if (control) return { node: control, shadow: true, waiting: false };
      return { node: el, shadow: false, waiting: false };
    }
    if (!seedIsField || !identities.length) return { node: el, shadow: inShadowTree(el), waiting: false };
    // Already the component's own control: keep it.
    if (__keresVisible(el) && inShadowTree(el)) return { node: el, shadow: true, waiting: false };
    // A light-DOM field inside a custom element can be the PRE-UPGRADE
    // fallback (Reddit renders a real-looking input, then replaces it with
    // the shadow control during hydration). Prefer the host's shadow control
    // and wait for it before typing into the soon-to-be-discarded input.
    const host = nearestHost(el);
    if (host) {
      const hostControl = host.shadowRoot ? __keresShadowField(host) : null;
      if (hostControl && (__keresVisible(hostControl) || matchesIdentity(hostControl))) {
        try { window.__keresSeedInfo = { chosen: "hostControl", host: host.tagName.toLowerCase(), hostShadow: !!host.shadowRoot, control: hostControl.tagName.toLowerCase() }; } catch (_) {}
        return { node: hostControl, shadow: true, waiting: false };
      }
      if (Date.now() < hostDeadline) {
        try { window.__keresSeedInfo = { chosen: "waiting", host: host.tagName.toLowerCase(), hostShadow: !!host.shadowRoot, control: hostControl ? hostControl.tagName.toLowerCase() : null, el: el.tagName.toLowerCase(), elPath: __keresCssPath(el) }; } catch (_) {}
        return { node: el, shadow: false, waiting: true };
      }
      if (hostControl) return { node: hostControl, shadow: true, waiting: false };
    }
    const candidates = __keresDeepAll(document, "input,textarea,select,[contenteditable]");
    let lightVisible = null;
    let shadowTwin = null;
    for (const cand of candidates) {
      if (cand === el) continue;
      if (!matchesIdentity(cand)) continue;
      if (inShadowTree(cand)) {
        if (__keresVisible(cand)) return { node: cand, shadow: true, waiting: false };
        if (!shadowTwin) shadowTwin = cand;
      } else if (__keresVisible(cand) && !lightVisible) {
        lightVisible = cand;
      }
    }
    // A shadow-tree twin is the real control even when it is momentarily
    // hidden during hydration: return it so fill waits for visibility
    // instead of typing into the light-DOM decoy.
    if (shadowTwin) return { node: shadowTwin, shadow: true, waiting: false };
    if (!__keresVisible(el) && lightVisible) return { node: lightVisible, shadow: false, waiting: false };
    return { node: el, shadow: false, waiting: false };
  };
  const apply = function(field) {
    const t = field.tagName;
    const contentEditable = field.isContentEditable && t !== "INPUT" && t !== "TEXTAREA" && t !== "SELECT";
    field.focus();
    if (contentEditable) {
      field.textContent = value;
      field.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
      field.dispatchEvent(new Event("change", { bubbles: true, composed: true }));
      return true;
    }
    if (t !== "INPUT" && t !== "TEXTAREA" && t !== "SELECT") return false;
    const proto = field instanceof HTMLTextAreaElement
      ? HTMLTextAreaElement.prototype
      : field instanceof HTMLSelectElement ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(proto, "value");
    if (setter && setter.set) setter.set.call(field, value); else field.value = value;
    field.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    field.dispatchEvent(new Event("change", { bubbles: true, composed: true }));
    return true;
  };
  // Slow client-rendered pages (Reddit) hydrate their control AFTER load.
  // The shadow-hosted control can take many seconds on a cold profile; wait
  // for it rather than filling a light-DOM placeholder that reports a false
  // success. The command ceiling is 60 s, so 25 s is safe.
  const deadline = Date.now() + 25000;
  const inShadow = function(host, node) {
    if (!host || !host.shadowRoot || !node) return false;
    let root = null;
    try { root = node.getRootNode ? node.getRootNode() : null; } catch (_) {}
    // Walk nested shadow roots: the control may live several levels down
    // (reddit-search-large >>> #search-input >>> textarea).
    while (root) {
      if (root === host.shadowRoot) return true;
      if (!root.host) return false;
      try { root = root.host.getRootNode ? root.host.getRootNode() : null; } catch (_) { return false; }
    }
    return false;
  };
  const wait = function() {
    return new Promise(function(resolve) {
      setTimeout(function() { resolve(attempt()); }, 150);
    });
  };
  const attempt = function() {
    const info = findSeed();
    if (info.waiting && Date.now() < deadline) return wait();
    const seed = info.node;
    const field = __keresEditable(seed);
    const fromShadow = info.shadow || !!(seed && seed.shadowRoot && inShadow(seed, field));
    // A host with a shadow root must only be filled through its shadow
    // control; a light-DOM input is a pre-hydration decoy on Reddit.
    const ready = field && __keresVisible(field) && (!seed.shadowRoot || fromShadow);
    if (!ready) {
      if (Date.now() < deadline) return wait();
      if (seed && seed.shadowRoot) {
        // Never fall back to a light-DOM decoy. If the component's own
        // control exists but stayed hidden, fill it anyway (old behavior for
        // genuinely hidden fields); otherwise fail honestly.
        const shadowFallback = __keresEditable(seed);
        if (shadowFallback && inShadow(seed, shadowFallback)) {
          try { window.__keresLastFill = { tag: shadowFallback.tagName.toLowerCase(), path: __keresCssPath(shadowFallback), visible: __keresVisible(shadowFallback), fallback: true, shadow: true }; } catch (_) {}
          return apply(shadowFallback);
        }
        return false;
      }
      const fallback = __keresEditable(seed);
      if (!fallback) return false;
      try { window.__keresLastFill = { tag: fallback.tagName.toLowerCase(), path: __keresCssPath(fallback), visible: __keresVisible(fallback), fallback: true }; } catch (_) {}
      return apply(fallback);
    }
    try { window.__keresLastFill = { tag: field.tagName.toLowerCase(), path: __keresCssPath(field), visible: true, fallback: false, shadow: fromShadow, seedInfo: window.__keresSeedInfo || null, style: styleOf(field) }; } catch (_) {}
    const ok = apply(field);
    if (!ok) return ok;
    // Hydration can replace the control immediately after the value lands
    // (Reddit re-renders its search island). Check that the value survived;
    // if the node was swapped or cleared, retry against the fresh control.
    return new Promise(function(resolve) {
      setTimeout(function() {
        const current = __keresEditable(seed);
        if (current && current.tagName === "SELECT") { resolve(true); return; }
        const currentValue = current
          ? (current.isContentEditable && current.tagName !== "INPUT" && current.tagName !== "TEXTAREA"
              ? (current.textContent || "")
              : current.value)
          : null;
        if (current && currentValue === value) { resolve(true); return; }
        if (Date.now() < deadline) { resolve(attempt()); return; }
        resolve(false);
      }, 400);
    });
  };
  return attempt();
})"#
}

/// Expression focusing an element (the basis for `type_text`/`press`).
pub fn focus_expression() -> &'static str {
    r#"(function(el) {
  if (!el) return null;
  const deadline = Date.now() + 10000;
  const attempt = function() {
    const target = __keresEditable(el) || el;
    if (__keresVisible(target)) { target.focus(); return true; }
    if (Date.now() < deadline) {
      return new Promise(function(resolve) {
        setTimeout(function() { resolve(attempt()); }, 150);
      });
    }
    try { target.focus(); } catch (_) {}
    return true;
  };
  return attempt();
})"#
}

pub fn blur_expression() -> &'static str {
    r#"(function(el) { if (!el) return null; el.blur(); return true; })"#
}

/// Expression checking or unchecking a checkbox/radio.
pub fn check_expression(checked: bool) -> &'static str {
    if checked {
        r#"(function(el) { if (!el) return null; el = __keresEditable(el) || el; if (!el.checked) el.click(); return true; })"#
    } else {
        r#"(function(el) { if (!el) return null; el = __keresEditable(el) || el; if (el.checked) el.click(); return true; })"#
    }
}

/// Expression clicking an element via the DOM (the reliable click path for
/// engines whose BiDi pointer synthesis does not emit click events).
pub fn click_expression() -> &'static str {
    r#"(function(el) { if (!el) return null; el = __keresClickable(el) || el; el.click(); return true; })"#
}

/// Expression double-clicking an element (two DOM clicks + a dblclick event).
pub fn double_click_expression() -> &'static str {
    r#"(function(el) { if (!el) return null; el = __keresClickable(el) || el; el.click(); el.click(); el.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, composed: true })); return true; })"#
}

/// Expression selecting options by value or text.
pub fn select_option_expression() -> &'static str {
    r#"(function(el, values) {
  if (!el) return null;
  const apply = function(target) {
    if (target.tagName !== "SELECT") return false;
    const wanted = Array.isArray(values) ? values : [values];
    for (const opt of Array.from(target.options)) {
      if (wanted.indexOf(opt.value) !== -1 || wanted.indexOf(opt.text) !== -1) opt.selected = true;
    }
    target.dispatchEvent(new Event("change", { bubbles: true, composed: true }));
    return true;
  };
  const deadline = Date.now() + 10000;
  const attempt = function() {
    const target = __keresEditable(el);
    if (target && __keresVisible(target)) return apply(target);
    if (Date.now() < deadline) {
      return new Promise(function(resolve) {
        setTimeout(function() { resolve(attempt()); }, 150);
      });
    }
    return target ? apply(target) : false;
  };
  return attempt();
})"#
}

/// Expression scrolling an element into view.
pub fn scroll_into_view_expression() -> &'static str {
    r#"(function(el) { if (!el) return null; el.scrollIntoView({ behavior: "instant", block: "center" }); return true; })"#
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
    r#"(function(el) {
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
  let text = (el.innerText || el.textContent || "").trim();
  if (text === "" && el.shadowRoot) {
    text = ((el.shadowRoot.textContent || "") || "").trim();
  }
  return text;
})"#
}

/// Arms a one-shot probe that records whether the element received a click.
///
/// A synthesised mouse event can be swallowed by the browser (a background
/// window, a busy compositor) while the automation still reports success.
/// The probe turns "the click was delivered" into something the runtime can
/// CHECK instead of assume.
pub fn arm_click_probe_expression() -> &'static str {
    r#"(function(el) {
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
    r#"(function(el) {
  if (!el) return 'gone';
  return el.__keresClickSeen ? 'landed' : 'missed';
})"#
}

pub fn get_attribute_expression() -> &'static str {
    r#"(function(el, name) { if (!el) return null; const v = el.getAttribute(name); return v === null ? null : v; })"#
}

pub fn get_property_expression() -> &'static str {
    r#"(function(el, name) { if (!el) return null; const v = el[name]; if (typeof v === "object") return JSON.stringify(v); return v; })"#
}

pub fn get_html_expression() -> &'static str {
    r#"(function(el) { if (!el) return null; return el.outerHTML; })"#
}

pub fn is_visible_expression() -> &'static str {
    r#"(function(el) {
  if (!el) return null;
  const r = el.getBoundingClientRect();
  if (!(r.width > 0 && r.height > 0)) return false;
  try {
    const st = getComputedStyle(el);
    if (st.display === "none" || st.visibility === "hidden") return false;
  } catch (_) {}
  return true;
})"#
}

/// Expression reporting whether an overlay/ad intercepts a coordinate click at
/// a viewport point: `{ covered, reason }` where `covered` is true when the
/// topmost painted element at (x, y) is neither the target nor one of its
/// descendants. `reason` names the covering element for diagnostics.
pub fn is_covered_expression() -> &'static str {
    r##"(function(el, x, y) {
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
    r#"(function(el) { if (!el) return null; return !el.disabled; })"#
}

pub fn is_checked_expression() -> &'static str {
    r#"(function(el) { if (!el) return null; return !!el.checked; })"#
}

pub fn is_editable_expression() -> &'static str {
    r#"(function(el) { if (!el) return null; el = __keresEditable(el) || el; return !el.disabled && !el.readOnly && el.tagName !== "SELECT" && el.tagName !== "A"; })"#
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
        // CSS goes through the shadow-piercing resolver, not a raw query.
        assert!(expression.contains("__keresResolve"));
    }

    #[test]
    fn css_locator_expression_pierces_shadow_dom() {
        let expression = locator_find_expression(&Locator::Css {
            selector: "reddit-search-large >>> textarea".to_string(),
        });
        assert!(expression.contains("__keresResolveAll"), "{expression}");
        assert!(expression.contains("shadowRoot"), "{expression}");
    }

    #[test]
    fn semantic_locators_search_open_shadow_roots() {
        let expression = locator_find_expression(&Locator::Role {
            role: "textbox".to_string(),
            name: Some("Search Reddit".to_string()),
        });
        assert!(expression.contains("__keresDeepAll"), "{expression}");
    }

    #[test]
    fn fill_descends_into_a_shadow_host_and_emits_composed_events() {
        let expression = fill_expression();
        assert!(expression.contains("__keresEditable(seed)"), "{expression}");
        assert!(expression.contains("composed: true"), "{expression}");
        // A hidden light-DOM decoy must never win over the visible shadow
        // control; hydrate/visibility wait replaces the immediate fill.
        assert!(expression.contains("__keresVisible(field)"), "{expression}");
        assert!(expression.contains("Promise"), "{expression}");
        // Custom-element hosts wait for their shadow control rather than
        // filling a pre-upgrade light-DOM input (Reddit's exact failure).
        assert!(expression.contains("__keresShadowField"), "{expression}");
        assert!(expression.contains("waitingHost"), "{expression}");
        assert!(expression.contains("hostControl"), "{expression}");
    }

    #[test]
    fn css_path_expression_chains_shadow_hosts() {
        let expression = css_path_expression();
        assert!(expression.contains("__keresCssPath"), "{expression}");
        assert!(
            expression.contains("shadowRoot") || expression.contains("root.host"),
            "{expression}"
        );
    }

    #[test]
    fn snapshot_traverses_shadow_roots() {
        let expression = snapshot_expression(&SnapshotLimits::default());
        assert!(expression.contains("childrenOf"), "{expression}");
        assert!(expression.contains("shadowRoot"), "{expression}");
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
        assert!(
            expression.contains("setter.set.call(field, value)"),
            "{expression}"
        );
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
