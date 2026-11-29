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
    await runAutomationSoon(sessionId, { type: "evaluate", pageId, script: PICKER_EXIT }, 5_000).catch(
      () => undefined,
    );
  }
}