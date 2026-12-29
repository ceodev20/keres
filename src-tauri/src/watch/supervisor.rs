//! In-page watcher and target picker scripts.

use serde::Serialize;

use crate::watch::model::{WatchField, WatchFilter, WatchTrigger};

const SUPERVISOR_JS: &str = include_str!("supervisor.js");

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RuleConfig {
    id: String,
    selector: String,
    event: String,
    attribute: String,
    item_key_attribute: String,
    frame_selector: Option<String>,
    item_selector: Option<String>,
    list_edge: String,
    ignore_scroll_ms: u64,
    cooldown_ms: u64,
    filter: Option<RuleFilter>,
    fields: Vec<WatchField>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RuleFilter {
    contains: Option<String>,
    regex: Option<String>,
    case_sensitive: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallConfig {
    rules: Vec<RuleConfig>,
}

fn filter_for(filter: Option<&WatchFilter>) -> Option<RuleFilter> {
    filter.map(|filter| RuleFilter {
        contains: filter.contains.clone(),
        regex: filter.regex.clone(),
        case_sensitive: filter.case_sensitive,
    })
}

#[cfg(test)]
pub fn install_script(task_id: &str, watch: &WatchTrigger) -> String {
    install_script_many(task_id, std::slice::from_ref(watch))
}

pub fn install_script_many(task_id: &str, watches: &[WatchTrigger]) -> String {
    let rules: Vec<RuleConfig> = watches
        .iter()
        .map(|watch| {
            let watcher_id = crate::watch::model::watcher_id_for(task_id, watch);
            RuleConfig {
                id: watcher_id,
                selector: watch.target.selector.trim().to_string(),
                event: watch.event.as_str().to_string(),
                attribute: watch.attribute.trim().to_string(),
                item_key_attribute: watch.item_key_attribute.trim().to_string(),
                frame_selector: None,
                item_selector: watch
                    .item_selector
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string),
                list_edge: match watch.list_edge {
                    crate::watch::model::WatchListEdge::Any => "any",
                    crate::watch::model::WatchListEdge::Top => "top",
                    crate::watch::model::WatchListEdge::Bottom => "bottom",
                }
                .to_string(),
                ignore_scroll_ms: watch.ignore_scroll_ms,
                cooldown_ms: watch.cooldown_ms,
                filter: filter_for(watch.filter.as_ref()),
                fields: watch.fields.clone(),
            }
        })
        .collect();
    let config = InstallConfig { rules };
    let json = serde_json::to_string(&config).unwrap_or_else(|_| "{\"rules\":[]}".to_string());
    format!(
        "(function(){{try{{{supervisor}; if(!window.__keresWatch) return {{ok:false,error:'supervisor missing'}}; return window.__keresWatch.install({json});}}catch(e){{return {{ok:false,error:String(e)}};}}}})()",
        supervisor = SUPERVISOR_JS,
        json = json
    )
}

const OUTLINE_SCRIPT: &str = r##"(() => {
  const MAX = 120;
  const nodes = [];
  const seen = new Set();
  let nextId = 0;
  const pageMode = (window.__NEXT_DATA__ || window.__NUXT__ || window.__remixContext || document.querySelector("[data-reactroot],#__next,#__nuxt,#root,#app,[ng-version],[data-v-app]") ? "spa" : "static");

  const esc = (value) => { try { return CSS.escape(value); } catch (_) { return String(value).replace(/[^a-zA-Z0-9_-]/g, "\\\\$&"); } };
  const clean = (value) => String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  const textOf = (el) => clean(el && (el.innerText || el.textContent) || "").slice(0, 90);
  const path = (el) => {
    const parts = [];
    let cur = el;
    let depth = 0;
    while (cur && cur.nodeType === 1 && cur !== document.documentElement && depth < 10) {
      let sel = cur.tagName.toLowerCase();
      if (cur.id) {
        const idSel = "#" + esc(cur.id);
        try { if (document.querySelectorAll(idSel).length === 1) { parts.unshift(idSel); break; } } catch (_) {}
      }
      if (cur.classList && cur.classList.length) {
        sel += "." + Array.from(cur.classList).slice(0, 2).map(esc).join(".");
      }
      const parent = cur.parentElement;
      if (parent) {
        const sibs = Array.from(parent.children).filter((child) => child.tagName === cur.tagName);
        if (sibs.length > 1) sel += ":nth-of-type(" + (sibs.indexOf(cur) + 1) + ")";
      }
      parts.unshift(sel);
      cur = cur.parentElement;
      depth += 1;
    }
    return parts.join(" > ") || "html";
  };
  const itemSelectorOf = (el) => {
    const tag = (el.tagName || "").toLowerCase();
    if (tag === "ul" || tag === "ol") return ":scope > li";
    if (tag === "table") return ":scope > tbody > tr, :scope > tr";
    let children = [];
    try { children = Array.from(el.children || []); } catch (_) { return null; }
    if (children.length < 2) return null;
    const counts = new Map();
    for (const child of children) {
      const ctag = (child.tagName || "").toLowerCase();
      if (!ctag) continue;
      const classes = Array.from(child.classList || []).filter((name) => name && name.length < 40).slice(0, 2);
      const key = ctag + (classes.length ? "." + classes.map((name) => esc(name)).join(".") : "");
      counts.set(key, (counts.get(key) || 0) + 1);
    }
    let best = "";
    let bestCount = 0;
    for (const [key, count] of counts.entries()) {
      if (count > bestCount) { best = key; bestCount = count; }
    }
    return best && bestCount >= 2 ? ":scope > " + best : null;
  };
  const itemInfoOf = (el) => {
    const itemSelector = itemSelectorOf(el);
    const keyAttribute = (sample) => {
      if (!sample) return "href";
      for (const attr of ["data-id", "data-testid", "data-test-id", "href", "title"]) {
        if (sample.getAttribute && sample.getAttribute(attr)) return attr;
      }
      return "href";
    };
    let items = [];
    try {
      if (itemSelector) {
        const plain = itemSelector.replace(/:scope\\s*>\\s*/g, "");
        items = Array.from(el.children || []).filter((child) => {
          try { return child.matches(plain); } catch (_) { return false; }
        });
      } else {
        items = Array.from(el.children || []);
      }
    } catch (_) {}
    const sample = items[0] || null;
    return {
      itemCount: items.length,
      itemSelector,
      itemTag: sample ? sample.tagName.toLowerCase() : "",
      keyAttribute: keyAttribute(sample),
      sampleKey: sample ? ((sample.getAttribute && (sample.getAttribute("href") || sample.getAttribute("data-id") || sample.getAttribute("title"))) || (sample.innerText || sample.textContent || "").trim().slice(0, 160)) : "",
      samples: items.slice(0, 3).map((item) => ((item.innerText || item.textContent || "")).replace(/\\s+/g, " ").trim().slice(0, 100))
    };
  };
  const headingOf = (el) => {
    try {
      const heading = el.querySelector("h1,h2,h3,h4,h5,h6,[role=heading]");
      return clean(heading && (heading.innerText || heading.textContent) || "").slice(0, 70);
    } catch (_) { return ""; }
  };
  const roleOf = (el) => {
    const explicit = el.getAttribute && el.getAttribute("role");
    if (explicit) return explicit;
    const tag = (el.tagName || "").toLowerCase();
    if (tag === "nav") return "navigation";
    if (tag === "main") return "main";
    if (tag === "form") return "form";
    if (tag === "table") return "table";
    if (tag === "ul" || tag === "ol") return "list";
    return "";
  };
  const isList = (el) => {
    const tag = (el.tagName || "").toLowerCase();
    const role = roleOf(el);
    return tag === "ul" || tag === "ol" || tag === "table" || ["list", "feed", "grid", "table"].includes(role);
  };
  const itemCountOf = (el) => {
    try {
      if ((el.tagName || "").toLowerCase() === "table") {
        return el.querySelectorAll(":scope > tbody > tr, :scope > tr").length;
      }
      return (el.children || []).length;
    } catch (_) { return 0; }
  };
  const repeatedItemSelectorOf = (el) => {
    let children = [];
    try { children = Array.from(el.children || []); } catch (_) { return null; }
    if (children.length < 2) return null;
    const counts = new Map();
    for (const child of children) {
      const tag = (child.tagName || "").toLowerCase();
      if (!tag) continue;
      const classes = Array.from(child.classList || []).filter((name) => name && name.length < 40).slice(0, 2);
      const key = tag + (classes.length ? "." + classes.map((name) => esc(name)).join(".") : "");
      counts.set(key, (counts.get(key) || 0) + 1);
    }
    let best = "";
    let bestCount = 0;
    for (const [key, count] of counts.entries()) {
      if (count > bestCount) { best = key; bestCount = count; }
    }
    return best && bestCount >= 2 ? ":scope > " + best : null;
  };
  const stabilityOf = (el) => {
    if (el.getAttribute && (el.getAttribute("data-testid") || el.getAttribute("data-test-id") || el.id)) return "stable";
    if (el.getAttribute && el.getAttribute("aria-label")) return "stable";
    if (el.classList && el.classList.length) return "good";
    return "fragile";
  };
  const labelOf = (el) => {
    const tag = (el.tagName || "").toLowerCase();
    const role = roleOf(el);
    const aria = el.getAttribute && clean(el.getAttribute("aria-label"));
    const heading = headingOf(el);
    const title = el.getAttribute && (el.getAttribute("title") || el.getAttribute("placeholder"));
    if (aria) return aria.slice(0, 70);
    if (tag === "table") return "Table";
    if (tag === "ul" || tag === "ol" || role === "list") return "List";
    if (role === "feed") return "Feed";
    if (role === "grid") return "Grid";
    if (tag === "nav") return "Navigation";
    if (tag === "main") return "Main content";
    if (tag === "form") return "Form";
    if (role === "dialog") return "Dialog";
    if (tag === "li" || tag === "tr" || tag === "article" || role === "listitem") {
      const parent = el.closest ? el.closest("ul,ol,table,[role=list],[role=feed],[role=grid]") : null;
      const parentLabel = parent ? labelOf(parent) : "";
      return parentLabel ? parentLabel + " item" : "Item";
    }
    if (heading) return heading;
    if (title) return clean(title).slice(0, 70);
    return tag ? tag.charAt(0).toUpperCase() + tag.slice(1) : "Section";
  };
  const add = (el, score) => {
    if (!el || el.nodeType !== 1 || nodes.length >= MAX) return;
    if (el === document.documentElement || el === document.body) return;
    const selector = path(el);
    if (!selector || seen.has(selector)) return;
    seen.add(selector);
    const itemSelector = itemSelectorOf(el);
    const list = isList(el) || Boolean(itemSelector);
    let count = 0;
    if (list) {
      count = itemCountOf(el);
      if (!count && itemSelector) {
        try {
          count = Array.from(el.children || []).filter((child) => {
            try { return child.matches(itemSelector.replace(/:scope\\s*>\\s*/g, "")); } catch (_) { return false; }
          }).length;
        } catch (_) {}
      }
    }
    const label = labelOf(el);
    const tag = (el.tagName || "").toLowerCase();
    const role = roleOf(el);
    let depth = 0;
    let parentEl = el.parentElement;
    while (parentEl && parentEl !== document.body && depth < 6) { depth += 1; parentEl = parentEl.parentElement; }
    const description = list
      ? count + " item" + (count === 1 ? "" : "s") + " · updates here"
      : (role ? role + " area" : "Page area");
    nodes.push({
      id: "outline_" + (++nextId),
      label,
      description,
      selector,
      itemSelector,
      itemCount: count,
      stability: stabilityOf(el),
      role,
      tag,
      sample: textOf(el),
      depth,
      suggested: false,
      _score: score + (list ? Math.min(30, count) : 0)
    });
  };
  const roots = document.querySelectorAll("header,nav,main,aside,footer,section,form,[role=dialog],[role=main],[role=navigation],[role=search],[aria-label]");
  for (let i = 0; i < roots.length; i += 1) add(roots[i], 5);
  const lists = document.querySelectorAll("ul,ol,table,[role=list],[role=feed],[role=grid],[role=table]");
  for (let i = 0; i < lists.length; i += 1) add(lists[i], 20);
  const rows = document.querySelectorAll("article,li,tr,[role=listitem]");
  for (let i = 0; i < rows.length && nodes.length < 70; i += 1) add(rows[i], 8);
  const discs = document.querySelectorAll("button[aria-label],input[placeholder],[role=button][aria-label]");
  for (let i = 0; i < discs.length && nodes.length < 40; i += 1) add(discs[i], 1);
  const ranked = nodes.slice().sort((a, b) => b._score - a._score).slice(0, 5);
  const suggested = new Set(ranked.map((node) => node.id));
  for (const node of nodes) {
    node.suggested = suggested.has(node.id);
    delete node._score;
  }
  return JSON.stringify({
    pageUrl: location.href,
    pageTitle: document.title || "",
    pageMode: pageMode,
    suggestions: ranked.map((node) => node.id),
    nodes
  });
})()"##;

pub fn outline_script() -> &'static str {
    OUTLINE_SCRIPT
}

pub fn healthy_script() -> &'static str {
    "(function(){try{return !!window.__keresWatch;}catch(e){return false;}})()"
}

pub fn drain_script() -> &'static str {
    "(function(){try{var w=window.__keresWatch;return w?w.drain():[];}catch(e){return [];}})()"
}

pub fn snapshot_script() -> &'static str {
    "(function(){try{var w=window.__keresWatch;return w?JSON.stringify(w.snapshot()):'null';}catch(e){return 'null';}})()"
}

pub fn pause_script() -> &'static str {
    "(function(){try{var w=window.__keresWatch;return w?w.pause():false;}catch(e){return false;}})()"
}

pub fn resume_script() -> &'static str {
    "(function(){try{var w=window.__keresWatch;return w?w.resume():false;}catch(e){return false;}})()"
}

pub fn shutdown_script() -> &'static str {
    "(function(){try{var w=window.__keresWatch;return w?w.shutdown():true;}catch(e){return true;}})()"
}

#[allow(dead_code)]
pub fn test_script(task_id: &str, watch: &WatchTrigger) -> String {
    let id = crate::watch::model::watcher_id_for(task_id, watch);
    format!(
        "(function(){{try{{var w=window.__keresWatch;return w?w.test({}):false;}}catch(e){{return false;}}}})()",
        serde_json::to_string(&id).unwrap_or_else(|_| "\"\"".to_string())
    )
}

const PICKER_ENTER: &str = r##"(() => {
  if (window.__keresWatchPickActive) return "already";
  window.__keresWatchPickActive = true;
  window.__keresWatchPickResult = null;
  const pageMode = (window.__NEXT_DATA__ || window.__NUXT__ || window.__remixContext || document.querySelector("[data-reactroot],#__next,#__nuxt,#root,#app,[ng-version],[data-v-app]") ? "spa" : "static");

  const style = document.createElement("style");
  style.id = "__keres_watch_pick_style";
  style.textContent = "*{cursor:crosshair !important} [data-keres-watch-pick]{outline:2px solid #9b666f !important;outline-offset:2px;background:rgba(155,102,111,.12) !important}";
  document.documentElement.appendChild(style);
  let last = null;
  const esc = (value) => { try { return CSS.escape(value); } catch (_) { return String(value).replace(/[^a-zA-Z0-9_-]/g, "\\$&"); } };
  const path = (el) => {
    const parts = [];
    let cur = el;
    let depth = 0;
    while (cur && cur.nodeType === 1 && cur !== document.documentElement && depth < 10) {
      let sel = cur.tagName.toLowerCase();
      if (cur.id) {
        const idSel = "#" + esc(cur.id);
        try { if (document.querySelectorAll(idSel).length === 1) { parts.unshift(idSel); break; } } catch (_) {}
      }
      if (cur.classList && cur.classList.length) sel += "." + Array.from(cur.classList).slice(0, 2).map(esc).join(".");
      const parent = cur.parentElement;
      if (parent) {
        const siblings = Array.from(parent.children).filter((c) => c.tagName === cur.tagName);
        if (siblings.length > 1) sel += ":nth-of-type(" + (siblings.indexOf(cur) + 1) + ")";
      }
      parts.unshift(sel);
      cur = cur.parentElement;
      depth++;
    }
    return parts.join(" > ") || "html";
  };
  const itemSelectorOf = (el) => {
    const tag = (el.tagName || "").toLowerCase();
    if (tag === "ul" || tag === "ol") return ":scope > li";
    if (tag === "table") return ":scope > tbody > tr, :scope > tr";
    let children = [];
    try { children = Array.from(el.children || []); } catch (_) { return null; }
    if (children.length < 2) return null;
    const counts = new Map();
    for (const child of children) {
      const ctag = (child.tagName || "").toLowerCase();
      if (!ctag) continue;
      const classes = Array.from(child.classList || []).filter((name) => name && name.length < 40).slice(0, 2);
      const key = ctag + (classes.length ? "." + classes.map((name) => esc(name)).join(".") : "");
      counts.set(key, (counts.get(key) || 0) + 1);
    }
    let best = "";
    let bestCount = 0;
    for (const [key, count] of counts.entries()) {
      if (count > bestCount) { best = key; bestCount = count; }
    }
    return best && bestCount >= 2 ? ":scope > " + best : null;
  };
  const itemsFor = (el, itemSelector) => {
    if (!itemSelector) {
      try { return Array.from(el.children || []); } catch (_) { return []; }
    }
    if (itemSelector.indexOf("tbody") >= 0) {
      try { return Array.from(el.querySelectorAll(":scope > tr, :scope > tbody > tr")); } catch (_) {}
    }
    let items = [];
    try { items = Array.from(el.children || []); } catch (_) { return []; }
    const plain = itemSelector.replace(/:scope\s*>\s*/g, "");
    return items.filter((child) => {
      try { return child.matches(plain); } catch (_) { return false; }
    });
  };
  const targetScore = (el, depth) => {
    if (!el || el.nodeType !== 1 || el === document.body || el === document.documentElement) return null;
    const itemSelector = itemSelectorOf(el);
    if (!itemSelector) return null;
    const items = itemsFor(el, itemSelector);
    if (items.length < 2) return null;
    const tag = (el.tagName || "").toLowerCase();
    const role = (el.getAttribute && el.getAttribute("role") || "").toLowerCase();
    let score = items.length * 10 - depth;
    if (tag === "ul" || tag === "ol" || tag === "tbody" || tag === "table") score += 25;
    if (["list", "feed", "grid", "table", "listbox", "menu"].includes(role)) score += 25;
    return { container: el, itemSelector, items, score };
  };
  const inferTarget = (start) => {
    let best = null;
    let cur = start;
    for (let depth = 0; cur && cur.nodeType === 1 && cur !== document.documentElement && depth < 5; depth++) {
      const candidate = targetScore(cur, depth);
      if (candidate && (!best || candidate.score > best.score)) best = candidate;
      cur = cur.parentElement;
    }
    return best || { container: start, itemSelector: null, items: [] };
  };
  const itemInfoOf = (target) => {
    const itemSelector = target.itemSelector;
    const items = target.items || [];
    const linkOf = (sample) => {
      if (!sample) return null;
      try {
        if (sample.tagName === "A" && sample.getAttribute("href")) return sample;
        return sample.querySelector ? sample.querySelector("a[href]") : null;
      } catch (_) {
        return null;
      }
    };
    const keyAttribute = (sample) => {
      if (!sample) return "href";
      for (const attr of ["data-id", "data-testid", "data-test-id", "href", "title"]) {
        if (sample.getAttribute && sample.getAttribute(attr)) return attr;
      }
      return linkOf(sample) ? "href" : "href";
    };
    const sample = items[0] || null;
    const link = linkOf(sample);
    return {
      itemCount: items.length,
      itemSelector,
      itemTag: sample ? sample.tagName.toLowerCase() : "",
      keyAttribute: keyAttribute(sample),
      sampleKey: sample ? ((sample.getAttribute && (sample.getAttribute("href") || sample.getAttribute("data-id") || sample.getAttribute("title"))) || (link && (link.getAttribute("href") || link.href)) || (sample.innerText || sample.textContent || "").trim().slice(0, 160)) : "",
      samples: items.slice(0, 3).map((item) => ((item.innerText || item.textContent || "")).replace(/\s+/g, " ").trim().slice(0, 100))
    };
  };
  const nameOf = (el) => el.getAttribute("aria-label") || el.getAttribute("name") || el.getAttribute("placeholder") || el.getAttribute("alt") || el.getAttribute("title") || null;
  const roleOf = (el) => {
    const tag = el.tagName.toLowerCase();
    if (el.getAttribute("role")) return el.getAttribute("role");
    if (tag === "a") return "link";
    if (tag === "button") return "button";
    if (tag === "input") return "textbox";
    return null;
  };
  const cleanup = () => {
    try { document.removeEventListener("mousemove", move, true); } catch (_) {}
    try { document.removeEventListener("click", click, true); } catch (_) {}
    try { document.removeEventListener("keydown", key, true); } catch (_) {}
    try { style.remove(); } catch (_) {}
    if (last) { try { last.removeAttribute("data-keres-watch-pick"); } catch (_) {} }
    window.__keresWatchPickActive = false;
  };
  function move(e) {
    const el = e.target;
    if (!el || el.nodeType !== 1 || el === document.documentElement || el === document.body) return;
    if (last && last !== el) last.removeAttribute("data-keres-watch-pick");
    last = el;
    try { el.setAttribute("data-keres-watch-pick", "1"); } catch (_) {}
  }
  function click(e) {
    try { e.preventDefault(); e.stopPropagation(); } catch (_) {}
    const el = e.target;
    if (!el || el.nodeType !== 1) return;
    const anchor = el.closest ? el.closest("a[href]") : null;
    const target = inferTarget(el);
    const container = target.container || el;
    let itemInfo = {};
    try { itemInfo = itemInfoOf(target); } catch (_) {}
    window.__keresWatchPickResult = {
      selector: path(container),
      tag: container.tagName.toLowerCase(),
      text: ((container.innerText || container.textContent) || "").trim().slice(0, 300),
      role: roleOf(container),
      name: nameOf(container),
      href: anchor ? (anchor.href || anchor.getAttribute("href") || null) : null,
      pageUrl: location.href,
      pageMode: pageMode,
      ...itemInfo
    };
    cleanup();
  }
  function key(e) {
    if (e.key === "Escape" || e.key === "Esc") {
      window.__keresWatchPickResult = { cancelled: true };
      cleanup();
    }
  }
  document.addEventListener("mousemove", move, true);
  document.addEventListener("click", click, true);
  document.addEventListener("keydown", key, true);
  return "picking";
})()"##;

const PICKER_POLL: &str = "(() => { try { return JSON.stringify(window.__keresWatchPickResult || null); } catch (_) { return 'null'; } })()";

const PICKER_CANCEL: &str = r##"(() => {
  window.__keresWatchPickActive = false;
  window.__keresWatchPickResult = { cancelled: true };
  try { const style = document.getElementById("__keres_watch_pick_style"); if (style) style.remove(); } catch (_) {}
  try { document.querySelectorAll("[data-keres-watch-pick]").forEach((el) => el.removeAttribute("data-keres-watch-pick")); } catch (_) {}
  return "stopped";
})()"##;

pub fn field_picker_enter(container: &str, item_selector: Option<&str>) -> String {
    let container = serde_json::to_string(container).unwrap_or_else(|_| "\"\"".to_string());
    let item = item_selector
        .map(|value| serde_json::to_string(value).unwrap_or_else(|_| "null".to_string()))
        .unwrap_or_else(|| "null".to_string());
    format!(
        r##"(() => {{
  const container = document.querySelector({container});
  if (!container) return JSON.stringify({{ error: "container_not_found" }});
  const itemSelector = {item};
  let root = container;
  if (itemSelector) {{
    try {{ root = container.querySelector(itemSelector) || container; }} catch (_) {{ root = container; }}
  }}
  if (window.__keresFieldPickActive) return "already";
  window.__keresFieldPickActive = true;
  window.__keresFieldPickResult = null;
  const style = document.createElement("style");
  style.id = "__keres_field_pick_style";
  style.textContent = "*{{cursor:crosshair !important}} [data-keres-field-pick]{{outline:2px solid #9b666f !important;outline-offset:2px;background:rgba(155,102,111,.12) !important}}";
  document.documentElement.appendChild(style);
  let last = null;
  const esc = (value) => {{ try {{ return CSS.escape(value); }} catch (_) {{ return String(value).replace(/[^a-zA-Z0-9_-]/g, "\\\\$&"); }} }};
  const path = (el) => {{
    const parts = [];
    let cur = el;
    let depth = 0;
    while (cur && cur.nodeType === 1 && cur !== root && cur !== document.documentElement && depth < 10) {{
      let sel = cur.tagName.toLowerCase();
      if (cur.id) {{
        const idSel = "#" + esc(cur.id);
        try {{ if (root.querySelectorAll(idSel).length === 1) {{ parts.unshift(idSel); break; }} }} catch (_) {{}}
      }}
      if (cur.classList && cur.classList.length) sel += "." + Array.from(cur.classList).slice(0, 2).map(esc).join(".");
      const parent = cur.parentElement;
      if (parent) {{
        const sibs = Array.from(parent.children).filter((child) => child.tagName === cur.tagName);
        if (sibs.length > 1) sel += ":nth-of-type(" + (sibs.indexOf(cur) + 1) + ")";
      }}
      parts.unshift(sel);
      cur = cur.parentElement;
      depth += 1;
    }}
    return parts.join(" > ") || "html";
  }};
  const cleanup = () => {{
    try {{ document.removeEventListener("mousemove", move, true); }} catch (_) {{}}
    try {{ document.removeEventListener("click", click, true); }} catch (_) {{}}
    try {{ document.removeEventListener("keydown", key, true); }} catch (_) {{}}
    try {{ style.remove(); }} catch (_) {{}}
    if (last) {{ try {{ last.removeAttribute("data-keres-field-pick"); }} catch (_) {{}} }}
    window.__keresFieldPickActive = false;
  }};
  function move(e) {{
    const el = e.target;
    if (!el || el.nodeType !== 1 || el === document.documentElement || el === document.body) return;
    if (last && last !== el) last.removeAttribute("data-keres-field-pick");
    last = el;
    try {{ el.setAttribute("data-keres-field-pick", "1"); }} catch (_) {{}}
  }}
  function click(e) {{
    try {{ e.preventDefault(); e.stopPropagation(); }} catch (_) {{}}
    const el = e.target;
    if (!el || el.nodeType !== 1) return;
    const tag = el.tagName.toLowerCase();
    const attribute = tag === "a" && el.getAttribute("href") ? "href" : tag === "input" || tag === "textarea" ? "value" : "text";
    window.__keresFieldPickResult = {{
      selector: path(el),
      tag,
      text: ((el.innerText || el.textContent || el.value) || "").trim().slice(0, 300),
      attribute,
      pageUrl: location.href
    }};
    cleanup();
  }}
  function key(e) {{
    if (e.key === "Escape" || e.key === "Esc") {{
      window.__keresFieldPickResult = {{ cancelled: true }};
      cleanup();
    }}
  }}
  document.addEventListener("mousemove", move, true);
  document.addEventListener("click", click, true);
  document.addEventListener("keydown", key, true);
  return "picking";
}})()"##
    )
}

pub fn field_picker_poll() -> &'static str {
    "(() => { try { return JSON.stringify(window.__keresFieldPickResult || null); } catch (_) { return 'null'; } })()"
}

pub fn field_picker_cancel() -> &'static str {
    r##"(() => {
  window.__keresFieldPickActive = false;
  window.__keresFieldPickResult = { cancelled: true };
  try { const style = document.getElementById("__keres_field_pick_style"); if (style) style.remove(); } catch (_) {}
  try { document.querySelectorAll("[data-keres-field-pick]").forEach((el) => el.removeAttribute("data-keres-field-pick")); } catch (_) {}
  return "stopped";
})()"##
}
pub fn picker_enter() -> &'static str {
    PICKER_ENTER
}

pub fn picker_poll() -> &'static str {
    PICKER_POLL
}

pub fn picker_cancel() -> &'static str {
    PICKER_CANCEL
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::model::{WatchEventKind, WatchHealth, WatchOpenMode, WatchTarget};

    fn trigger(id: &str, selector: &str) -> WatchTrigger {
        WatchTrigger {
            watcher_id: id.into(),
            profile_id: "profile_1".into(),
            page_url: "https://example.com/feed".into(),
            target: WatchTarget {
                selector: selector.into(),
                locator: None,
                frame_selector: None,
            },
            event: WatchEventKind::ChildAdded,
            filter: None,
            cooldown_ms: 1_500,
            alert_include_text: true,
            health: WatchHealth::default(),
            attribute: "class".into(),
            item_key_attribute: "href".into(),
            open_mode: WatchOpenMode::SameTab,
            item_selector: None,
            list_edge: crate::watch::model::WatchListEdge::Any,
            ignore_scroll_ms: 0,
            fields: Vec::new(),
        }
    }

    #[test]
    fn outline_script_describes_areas_without_raw_selector_ui() {
        let script = outline_script();
        assert!(script.contains("suggestions"));
        assert!(script.contains("label"));
        assert!(script.contains("description"));
        assert!(script.contains("itemSelector"));
        assert!(script.contains("stability"));
        assert!(script.contains("itemCount"));
    }

    #[test]
    fn install_script_carries_every_watch_rule() {
        let script = install_script_many("task_1", &[trigger("one", "#a"), trigger("two", "#b")]);
        assert!(script.contains("\"id\":\"one\""));
        assert!(script.contains("\"id\":\"two\""));
        assert!(script.contains("\"selector\":\"#a\""));
        assert!(script.contains("\"selector\":\"#b\""));
    }

    #[test]
    fn snapshot_script_returns_bounded_items_for_reload_diffing() {
        let script = snapshot_script();
        assert!(script.contains("snapshot"));
        let js = include_str!("supervisor.js");
        assert!(js.contains("snapshot: function"));
        assert!(js.contains("items.push"));
        assert!(js.contains("fieldsFor"));
    }
}
