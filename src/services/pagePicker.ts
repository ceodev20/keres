import { runAutomationSoon } from "./automation";

export type PickedElement = {
  selector: string;
  tag: string;
  text: string;
  role: string | null;
  name: string | null;
  href: string | null;
  html?: string;
  attrs?: Record<string, string>;
  pageUrl?: string;
};

const PICKER_ENTER = `(() => {
  if (window.__keresPickActive) return "already";
  window.__keresPickActive = true;
  window.__keresPickResult = null;
  const style = document.createElement("style");
  style.id = "__keres_pick_style";
  style.textContent = "*{cursor:crosshair !important} [data-keres-pick-hover]{outline:2px solid #7c3aed !important;outline-offset:2px;background:rgba(124,58,237,.12) !important}";
  document.documentElement.appendChild(style);
  let last = null;
  const esc = (value) => { try { return CSS.escape(value); } catch (_) { return String(value).replace(/[^a-zA-Z0-9_-]/g, "\\\\$&"); } };
  const path = (el) => {
    const parts = []; let cur = el; let depth = 0;
    while (cur && cur.nodeType === 1 && cur !== document.documentElement && depth < 8) {
      let sel = cur.tagName.toLowerCase();
      if (cur.id) { const idSel = "#" + esc(cur.id); try { if (document.querySelectorAll(idSel).length === 1) { parts.unshift(idSel); break; } } catch (_) {} }
      if (cur.classList && cur.classList.length) sel += "." + Array.from(cur.classList).slice(0, 2).map(esc).join(".");
      const parent = cur.parentElement;
      if (parent) { const sibs = Array.from(parent.children).filter((c) => c.tagName === cur.tagName); if (sibs.length > 1) sel += ":nth-of-type(" + (sibs.indexOf(cur) + 1) + ")"; }
      parts.unshift(sel); cur = cur.parentElement; depth++;
    }
    return parts.join(" > ") || "html";
  };
  const nameOf = (el) => el.getAttribute("aria-label") || el.getAttribute("name") || el.getAttribute("placeholder") || el.getAttribute("alt") || el.getAttribute("title") || null;
  const roleOf = (el) => { const t = el.tagName.toLowerCase(); if (el.getAttribute("role")) return el.getAttribute("role"); if (t === "a") return "link"; if (t === "button") return "button"; if (t === "input") { const ty = (el.getAttribute("type") || "").toLowerCase(); return ty === "checkbox" ? "checkbox" : ty === "radio" ? "radio" : "textbox"; } return null; };
  const cleanup = () => { try { document.removeEventListener("mousemove", move, true); } catch (_) {} try { document.removeEventListener("click", click, true); } catch (_) {} try { document.removeEventListener("keydown", key, true); } catch (_) {} try { style.remove(); } catch (_) {} if (last) { try { last.removeAttribute("data-keres-pick-hover"); } catch (_) {} } window.__keresPickActive = false; };
  function move(e) { const el = e.target; if (!el || el.nodeType !== 1 || el === document.documentElement || el === document.body) return; if (last && last !== el) last.removeAttribute("data-keres-pick-hover"); last = el; try { el.setAttribute("data-keres-pick-hover", "1"); } catch (_) {} }
  function click(e) { try { e.preventDefault(); e.stopPropagation(); } catch (_) {} const el = e.target; if (!el || el.nodeType !== 1) return; const anchor = el.closest ? el.closest("a[href]") : null; window.__keresPickResult = { selector: path(el), tag: el.tagName.toLowerCase(), text: ((el.innerText || el.textContent) || "").trim().slice(0, 300), role: roleOf(el), name: nameOf(el), href: anchor ? (anchor.href || anchor.getAttribute("href") || null) : null, html: (el.outerHTML || "").slice(0, 16000), attrs: Array.from(el.attributes || []).reduce((a, x) => { a[x.name] = x.value; return a; }, {}), pageUrl: location.href }; cleanup(); }
  function key(e) { if (e.key === "Escape" || e.key === "Esc") { window.__keresPickResult = { cancelled: true }; cleanup(); } }
  document.addEventListener("mousemove", move, true);
  document.addEventListener("click", click, true);
  document.addEventListener("keydown", key, true);
  return "picking";
})()`;

const PICKER_EXIT = `(() => { window.__keresPickActive = false; window.__keresPickResult = null; try { const style = document.getElementById("__keres_pick_style"); if (style) style.remove(); } catch (_) {} try { document.querySelectorAll("[data-keres-pick-hover]").forEach((el) => el.removeAttribute("data-keres-pick-hover")); } catch (_) {} return "stopped"; })()`;

const CONTAINER_PICKER_ENTER = `(() => {
  if (window.__keresContainerPickActive) return "already";
  window.__keresContainerPickActive = true;
  window.__keresContainerPickResult = null;
  const pageMode = (window.__NEXT_DATA__ || window.__NUXT__ || window.__remixContext || document.querySelector("[data-reactroot],#__next,#__nuxt,#root,#app,[ng-version],[data-v-app]") ? "spa" : "static");

  const style = document.createElement("style");
  style.id = "__keres_container_pick_style";
  style.textContent = "*{cursor:crosshair !important} [data-keres-container-pick]{outline:2px dashed #7c3aed !important;outline-offset:3px;background:rgba(124,58,237,.10) !important}";
  document.documentElement.appendChild(style);
  let last = null;
  const esc = (value) => { try { return CSS.escape(value); } catch (_) { return String(value).replace(/[^a-zA-Z0-9_-]/g, "\\\\$&"); } };
  const path = (el) => {
    const parts = []; let cur = el; let depth = 0;
    while (cur && cur.nodeType === 1 && cur !== document.documentElement && depth < 10) {
      let sel = cur.tagName.toLowerCase();
      if (cur.id) { const idSel = "#" + esc(cur.id); try { if (document.querySelectorAll(idSel).length === 1) { parts.unshift(idSel); break; } } catch (_) {} }
      if (cur.classList && cur.classList.length) sel += "." + Array.from(cur.classList).slice(0, 2).map(esc).join(".");
      const parent = cur.parentElement;
      if (parent) { const sibs = Array.from(parent.children).filter((c) => c.tagName === cur.tagName); if (sibs.length > 1) sel += ":nth-of-type(" + (sibs.indexOf(cur) + 1) + ")"; }
      parts.unshift(sel); cur = cur.parentElement; depth++;
    }
    return parts.join(" > ") || "html";
  };
  const keyOf = (el) => {
    if (!el || el.nodeType !== 1) return { attr: "", value: "" };
    const attrs = ["data-testid", "data-test-id", "data-id", "data-item-id", "href", "id", "title"];
    for (const attr of attrs) {
      const value = el.getAttribute ? (el.getAttribute(attr) || "") : "";
      if (value) return { attr, value };
    }
    const link = el.querySelector ? el.querySelector("a[href]") : null;
    if (link) return { attr: "href", value: link.getAttribute("href") || "" };
    return { attr: "text", value: ((el.innerText || el.textContent) || "").trim().slice(0, 200) };
  };
  const cleanup = () => {
    try { document.removeEventListener("mousemove", move, true); } catch (_) {}
    try { document.removeEventListener("click", click, true); } catch (_) {}
    try { document.removeEventListener("keydown", key, true); } catch (_) {}
    try { style.remove(); } catch (_) {}
    if (last) { try { last.removeAttribute("data-keres-container-pick"); } catch (_) {} }
    window.__keresContainerPickActive = false;
  };
  function move(e) {
    const el = e.target;
    if (!el || el.nodeType !== 1 || el === document.documentElement || el === document.body) return;
    if (last && last !== el) last.removeAttribute("data-keres-container-pick");
    last = el;
    try { el.setAttribute("data-keres-container-pick", "1"); } catch (_) {}
  }
  function itemSelectorOf(el) {
    const tag = (el.tagName || "").toLowerCase();
    if (tag === "ul" || tag === "ol") return ":scope > li";
    if (tag === "table") return ":scope > tbody > tr, :scope > tr";
    const children = Array.from(el.children || []);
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
  }
  function itemsFor(el, itemSelector) {
    if (!itemSelector) {
      try { return Array.from(el.children || []); } catch (_) { return []; }
    }
    if (itemSelector.indexOf("tbody") >= 0) {
      try { return Array.from(el.querySelectorAll(":scope > tr, :scope > tbody > tr")); } catch (_) {}
    }
    let items = [];
    try { items = Array.from(el.children || []); } catch (_) { return []; }
    const plain = itemSelector.replace(/:scope\\s*>\\s*/g, "");
    return items.filter((child) => { try { return child.matches(plain); } catch (_) { return false; } });
  }
  function targetScore(el, depth) {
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
  }
  function inferTarget(start) {
    let best = null;
    let cur = start;
    for (let depth = 0; cur && cur.nodeType === 1 && cur !== document.documentElement && depth < 5; depth++) {
      const candidate = targetScore(cur, depth);
      if (candidate && (!best || candidate.score > best.score)) best = candidate;
      cur = cur.parentElement;
    }
    return best || { container: start, itemSelector: null, items: [] };
  }
  function click(e) {
    try { e.preventDefault(); e.stopPropagation(); } catch (_) {}
    const el = e.target;
    if (!el || el.nodeType !== 1) return;
    const target = inferTarget(el);
    const container = target.container || el;
    const children = target.items || [];
    const sample = children[0] || null;
    const key = keyOf(sample);
    window.__keresContainerPickResult = {
      selector: path(container),
      text: ((container.innerText || container.textContent) || "").trim().slice(0, 200),
      itemCount: children.length,
      itemTag: sample ? sample.tagName.toLowerCase() : "",
      keyAttribute: key.attr || "href",
      sampleKey: key.value.slice(0, 200),
      itemSelector: target.itemSelector,
      samples: children.slice(0, 3).map((item) => ((item.innerText || item.textContent) || "").replace(/\\s+/g, " ").trim().slice(0, 100)),
      pageUrl: location.href,
      pageMode: pageMode
    };
    cleanup();
  }
  function key(e) {
    if (e.key === "Escape" || e.key === "Esc") {
      window.__keresContainerPickResult = { cancelled: true };
      cleanup();
    }
  }
  document.addEventListener("mousemove", move, true);
  document.addEventListener("click", click, true);
  document.addEventListener("keydown", key, true);
  return "picking";
})()`;

const CONTAINER_PICKER_EXIT = `(() => { window.__keresContainerPickActive = false; window.__keresContainerPickResult = null; try { const style = document.getElementById("__keres_container_pick_style"); if (style) style.remove(); } catch (_) {} try { document.querySelectorAll("[data-keres-container-pick]").forEach((el) => el.removeAttribute("data-keres-container-pick")); } catch (_) {} return "stopped"; })()`;

export type PickedContainer = {
  selector: string;
  text: string;
  itemCount: number;
  itemTag: string;
  keyAttribute: string;
  sampleKey: string;
  pageUrl?: string;
  pageMode?: "spa" | "static" | string;
  itemSelector?: string | null;
  samples?: string[];
};

export async function pickContainer(
  sessionId: string,
  pageId: string,
  timeoutMs = 60_000,
): Promise<PickedContainer | null> {
  await runAutomationSoon(
    sessionId,
    { type: "evaluate", pageId, script: CONTAINER_PICKER_ENTER },
    10_000,
  );
  const deadline = Date.now() + timeoutMs;
  try {
    while (Date.now() < deadline) {
      await new Promise((resolve) => window.setTimeout(resolve, 250));
      const result = await runAutomationSoon(
        sessionId,
        {
          type: "evaluate",
          pageId,
          script: "(() => JSON.stringify(window.__keresContainerPickResult || null))()",
        },
        5_000,
      );
      const raw = result?.data;
      if (typeof raw !== "string" || !raw || raw === "null") continue;
      const value = JSON.parse(raw) as Partial<PickedContainer> & { cancelled?: boolean };
      if (value.cancelled) return null;
      if (value.selector) {
        return {
          selector: value.selector,
          text: value.text ?? "",
          itemCount: value.itemCount ?? 0,
          itemTag: value.itemTag ?? "",
          keyAttribute: value.keyAttribute || "href",
          sampleKey: value.sampleKey ?? "",
          pageUrl: value.pageUrl ?? undefined,
          pageMode: (value.pageMode as "spa" | "static" | undefined) ?? undefined,
          itemSelector: value.itemSelector ?? null,
          samples: value.samples ?? [],
        };
      }
    }
    return null;
  } finally {
    await runAutomationSoon(
      sessionId,
      { type: "evaluate", pageId, script: CONTAINER_PICKER_EXIT },
      5_000,
    ).catch(() => undefined);
  }
}

export async function pickElement(
  sessionId: string,
  pageId: string,
  timeoutMs = 60_000,
): Promise<PickedElement | null> {
  await runAutomationSoon(sessionId, { type: "evaluate", pageId, script: PICKER_ENTER }, 10_000);
  const deadline = Date.now() + timeoutMs;
  try {
    while (Date.now() < deadline) {
      await new Promise((resolve) => window.setTimeout(resolve, 250));
      const result = await runAutomationSoon(
        sessionId,
        {
          type: "evaluate",
          pageId,
          script: "(() => JSON.stringify(window.__keresPickResult || null))()",
        },
        5_000,
      );
      const raw = result?.data;
      if (typeof raw !== "string" || !raw || raw === "null") continue;
      const value = JSON.parse(raw) as Partial<PickedElement> & { cancelled?: boolean };
      if (value.cancelled) return null;
      if (value.selector) {
        return {
          selector: value.selector,
          tag: value.tag ?? "",
          text: value.text ?? "",
          role: value.role ?? null,
          name: value.name ?? null,
          href: value.href ?? null,
          html: value.html ?? undefined,
          attrs: value.attrs ?? undefined,
          pageUrl: value.pageUrl ?? undefined,
        };
      }
    }
    return null;
  } finally {
    await runAutomationSoon(
      sessionId,
      { type: "evaluate", pageId, script: PICKER_EXIT },
      5_000,
    ).catch(() => undefined);
  }
}
