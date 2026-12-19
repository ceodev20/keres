//! Human capture — injected JS that observes real user interactions in the page.

/// The script injected via `AutomationOperation::Evaluate`.
pub fn capture_script() -> String {
    r##"
(() => {
  const VERSION = "7";
  if (window.__keresHumanCaptureInstalled && window.__keresCaptureScriptVersion === VERSION) {
    // A stale tab may still have the pre-pill capture script installed. The
    // overlay installer is a hoisted function declaration, so call it even on
    // the already-installed path; otherwise clear/stop leaves the pill gone
    // forever until a full page reload.
    try { installKeresOverlay(); } catch (_) {}
    return "already installed";
  }
  // Replace an older overlay; its Step button must never open the old modal.
  try {
    const stale = document.getElementById("__keres_recorder_host");
    if (stale && stale.parentNode) stale.parentNode.removeChild(stale);
  } catch (_) {}
  window.__keresHumanCaptureInstalled = true;
  window.__keresCaptureScriptVersion = VERSION;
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
  // Navigation can tear down this document before the next 700 ms drain.
  // `pagehide` is the last reliable point to mirror the queue for same-origin
  // navigations (cross-origin navigations fall back to a URL-change Navigate
  // step in Keres, never to leaking capture data through window.name).
  window.addEventListener("pagehide", persistQueue, true);

  // Engine-neutral CSS escaping: BiDi/Gecko and CDP/Chromium both support CSS.escape,
  // but provide a tiny fallback so Camoufox-hardened or older contexts never throw.
  function kerasCssEscape(s) {
    try {
      if (window.CSS && typeof CSS.escape === "function") return CSS.escape(s);
    } catch (_) {}
    return String(s).replace(/[^a-zA-Z0-9_\-]/g, function(ch) { return "\\" + ch; });
  }
  // Path within ONE selector scope (document or a shadow root). Hooks are
  // only trusted when unique inside that root.
  function cssPathInRoot(el) {
    let root;
    try { root = el.getRootNode ? el.getRootNode() : document; } catch (_) { root = document; }
    const stop = root.nodeType === 9 ? root.documentElement : root;
    const parts = [];
    let cur = el;
    let depth = 0;
    while (cur && cur.nodeType === 1 && cur !== stop && depth < 8) {
      let sel = cur.tagName.toLowerCase();
      if (cur.id && root.querySelectorAll) {
        const idSel = "#" + kerasCssEscape(cur.id);
        try { if (root.querySelectorAll(idSel).length === 1) { parts.unshift(idSel); break; } } catch (_) {}
      }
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
    if (!parts.length) return root.nodeType === 9 ? "html" : "";
    return parts.join(" > ");
  }
  // Shadow roots are separate selector scopes. Chain the host path with the
  // inner path through `>>>`: replay's finder resolves the same element again
  // instead of stopping at the custom-element host the event was retargeted to.
  function cssPath(el) {
    if (!el || el.nodeType !== 1) return null;
    let root;
    try { root = el.getRootNode ? el.getRootNode() : null; } catch (_) { root = null; }
    const inner = cssPathInRoot(el);
    if (root && root.host) {
      const outer = cssPath(root.host);
      return (outer ? outer + " >>> " : "") + inner;
    }
    return inner || "html";
  }
  // Events crossing a shadow boundary are retargeted: a listener on document
  // sees the custom-element HOST, not the textarea/button the user touched.
  // composedPath()[0] is the real inner element.
  function realTarget(e) {
    try {
      const path = (e.composedPath && e.composedPath()) || [];
      for (const node of path) {
        if (node && node.nodeType === 1) return node;
      }
    } catch (_) {}
    return e.target;
  }
  // The pill/composer lives in a shadow root. `closest()` cannot cross that
  // boundary, so checking only the retargeted host leaks every inner click and
  // keystroke into the recording. Check the composed path and the node's own
  // root host instead.
  function isKeresUiNode(el) {
    if (!el) return false;
    try {
      if (el.id === "__keres_recorder_host") return true;
      const root = el.getRootNode ? el.getRootNode() : null;
      if (root && root.host && root.host.id === "__keres_recorder_host") return true;
      if (el.closest && el.closest("#__keres_recorder_host")) return true;
    } catch (_) {}
    return false;
  }
  function inKeresUi(e) {
    try {
      const path = (e && e.composedPath && e.composedPath()) || [];
      if (path.some((node) => node && node.id === "__keres_recorder_host")) return true;
      return isKeresUiNode(realTarget(e));
    } catch (_) {}
    return false;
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
      if (el.id && el.getRootNode) {
        const scope = el.getRootNode();
        const query = scope && scope.querySelector ? scope : document;
        const lab = query.querySelector('label[for="' + String(el.id).replace(/"/g, "") + '"]');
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
      if (window.__keresPickActive) return;
      if (window.__keresSuppressCapture || window.__keresIfBuilding) return;
      if (isKeresUiNode(el)) return;
      const entry = {
        id: "ev_" + Date.now() + "_" + Math.random().toString(36).slice(2, 10),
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
    if (inKeresUi(e)) return;
    const raw = realTarget(e);
    const el = (raw && raw.closest) ? raw.closest('a, button, [role="button"], input, [onclick]') : null;
    const target = el || raw;
    const href = target && target.tagName === "A" ? (target.href || target.getAttribute("href") || null) : null;
    // Also capture href from closest anchor even if click was on child
    const anchor = raw && raw.closest ? raw.closest('a[href]') : null;
    const finalHref = href || (anchor ? (anchor.href || anchor.getAttribute("href") || null) : null);
    const linkTarget = anchor ? (anchor.getAttribute("target") || null) : null;
    const modifiers = [
      e.ctrlKey ? "ctrl" : null,
      e.metaKey ? "meta" : null,
      e.shiftKey ? "shift" : null,
      e.altKey ? "alt" : null,
    ].filter(Boolean).join("+");
    push("click", target, { href: finalHref, target: linkTarget || null, modifiers: modifiers || null });
  }, true);

  document.addEventListener("dblclick", (e) => {
    if (inKeresUi(e)) return;
    push("doubleClick", realTarget(e), {});
  }, true);

  document.addEventListener("input", (e) => {
    if (inKeresUi(e)) return;
    const el = realTarget(e);
    if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable)) {
      push("fill", el, { value: el.value !== undefined ? el.value : (el.innerText || "") });
    }
  }, true);

  document.addEventListener("change", (e) => {
    if (inKeresUi(e)) return;
    const el = realTarget(e);
    if (el && el.tagName === "SELECT") {
      push("select", el, { value: el.value });
    }
  }, true);

  document.addEventListener("keydown", (e) => {
    if (inKeresUi(e)) return;
    const keys = ["Enter","Tab","Escape","Backspace","Delete","ArrowUp","ArrowDown","ArrowLeft","ArrowRight"];
    if (keys.includes(e.key) || (e.ctrlKey || e.metaKey)) {
      let combo = "";
      if (e.ctrlKey) combo += "Ctrl+";
      if (e.metaKey) combo += "Meta+";
      if (e.shiftKey) combo += "Shift+";
      if (e.altKey) combo += "Alt+";
      combo += e.key;
      push("press", realTarget(e), { key: combo });
    }
  }, true);

  let scrollTimer = null;
  document.addEventListener("scroll", (e) => {
    if (inKeresUi(e)) return;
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

  // In-page floating recorder pill (ADR-074 UX). Commands are drained to
  // Keres; the host is excluded from capture so clicking it never becomes a
  // step. It is re-created on every navigation with the capture script.
  function installKeresOverlay() {
    try {
      if (window.__keresOverlayInstalled) {
        if (window.__keresOverlayUpdate) window.__keresOverlayUpdate();
        return;
      }
      if (!document.documentElement) return;
      window.__keresOverlayInstalled = true;
      const host = document.createElement("div");
      host.id = "__keres_recorder_host";
      host.style.cssText = "position:fixed;right:16px;bottom:16px;z-index:2147483647;";
      const POS_KEY = "__keres_pill_pos_v1";
      try {
        const saved = JSON.parse(localStorage.getItem(POS_KEY) || "null");
        if (saved && Number.isFinite(saved.x) && Number.isFinite(saved.y)) {
          host.style.left = Math.max(8, saved.x) + "px";
          host.style.top = Math.max(8, saved.y) + "px";
          host.style.right = "auto";
          host.style.bottom = "auto";
        }
      } catch (_) {}
      const root = host.attachShadow ? host.attachShadow({ mode: "open" }) : host;
      const wrap = document.createElement("div");
      wrap.style.cssText = "display:flex;align-items:center;gap:8px;background:#17162b;color:#fff;border:1px solid rgba(255,255,255,.16);border-radius:999px;padding:7px 9px;box-shadow:0 8px 28px rgba(0,0,0,.35);font:12px/1.2 system-ui,-apple-system,Segoe UI,sans-serif;";
      const dot = document.createElement("span");
      dot.style.cssText = "width:8px;height:8px;border-radius:999px;background:#bd7f8b;box-shadow:0 0 0 3px rgba(189,127,139,.18);";
      const label = document.createElement("span");
      label.id = "keres-pill-drag";
      label.style.cssText = "font-weight:600;white-space:nowrap;cursor:grab;user-select:none;touch-action:none;";
      label.title = "Drag to move Keres";
      let dragState = null;
      const clampHost = () => {
        const rect = host.getBoundingClientRect();
        const maxX = Math.max(8, window.innerWidth - rect.width - 8);
        const maxY = Math.max(8, window.innerHeight - rect.height - 8);
        const x = Math.min(maxX, Math.max(8, rect.left));
        const y = Math.min(maxY, Math.max(8, rect.top));
        host.style.left = x + "px";
        host.style.top = y + "px";
        host.style.right = "auto";
        host.style.bottom = "auto";
        return { x, y };
      };
      const savePosition = () => {
        const rect = host.getBoundingClientRect();
        try { localStorage.setItem(POS_KEY, JSON.stringify({ x: rect.left, y: rect.top })); } catch (_) {}
      };
      const endDrag = (e) => {
        if (!dragState) return;
        dragState = null;
        label.style.cursor = "grab";
        try { label.releasePointerCapture(e.pointerId); } catch (_) {}
        document.removeEventListener("pointermove", moveDrag, true);
        document.removeEventListener("pointerup", endDrag, true);
        document.removeEventListener("pointercancel", endDrag, true);
        clampHost();
        savePosition();
      };
      const moveDrag = (e) => {
        if (!dragState) return;
        e.preventDefault(); e.stopPropagation();
        host.style.left = Math.max(4, e.clientX - dragState.dx) + "px";
        host.style.top = Math.max(4, e.clientY - dragState.dy) + "px";
        host.style.right = "auto";
        host.style.bottom = "auto";
        clampHost();
      };
      label.addEventListener("pointerdown", (e) => {
        if (e.button !== 0) return;
        const rect = host.getBoundingClientRect();
        dragState = { dx: e.clientX - rect.left, dy: e.clientY - rect.top };
        label.style.cursor = "grabbing";
        e.preventDefault(); e.stopPropagation();
        try { label.setPointerCapture(e.pointerId); } catch (_) {}
        document.addEventListener("pointermove", moveDrag, true);
        document.addEventListener("pointerup", endDrag, true);
        document.addEventListener("pointercancel", endDrag, true);
      });
      window.addEventListener("resize", clampHost);
      const button = (text, action) => {
        const b = document.createElement("button");
        b.type = "button";
        b.style.cssText = "cursor:pointer;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.08);color:#fff;border-radius:999px;padding:4px 8px;font:inherit;";
        b.textContent = text;
        b.id = "keres-pill-" + action;
        b.setAttribute("data-keres-action", action);
        b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); });
        b.addEventListener("mousedown", (e) => { e.preventDefault(); e.stopPropagation(); });
        return b;
      };
      const add = button("Add step", "add");
      const alert = button("Alert me", "alert");
      const pause = button("Pause", "pause");
      const done = button("Finish", "done");
      const queue = (type) => {
        window.__keresRecorderCommands = window.__keresRecorderCommands || [];
        window.__keresRecorderCommands.push({
          id: type + "_" + Date.now() + "_" + Math.random().toString(36).slice(2, 8),
          type: type,
          ts: Date.now()
        });
      };
      const update = () => {
        const paused = !!window.__keresHumanPaused;
        const state = window.__keresRecorderState || {};
        const steps = Number(state.steps);
        const suffix = Number.isFinite(steps) && steps > 0 ? " / " + steps + " step" + (steps === 1 ? "" : "s") : "";
        label.textContent = (paused ? "Keres - Paused" : "Keres - Capturing") + suffix;
        dot.style.background = paused ? "#8a88a6" : "#bd7f8b";
        pause.textContent = paused ? "Resume" : "Pause";
      };
      add.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        toggleComposer();
      });
      alert.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        if (composer.style.display === "block") composer.style.display = "none";
        toggleAlertPanel();
      });
      pause.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        const paused = !window.__keresHumanPaused;
        window.__keresHumanPaused = paused;
        if (paused) {
          window.__keresHumanEvents = [];
          try { sessionStorage.removeItem("__keres_hrec_queue__"); } catch (_) {}
        }
        update();
        queue(paused ? "pause" : "resume");
      });
      done.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        if (done.disabled) return;
        done.disabled = true;
        queue("finish");
        label.textContent = "Keres - Saved, return to Keres";
        // The command is already queued; remove the overlay so users never
        // stare at a perpetual "Finishing" pill if the host page is wedged.
        try {
          setTimeout(function () {
            try { if (host.parentNode) host.parentNode.removeChild(host); } catch (_) {}
          }, 700);
        } catch (_) {}
      });
      const composer = document.createElement("div");
      composer.id = "keres-composer";
      composer.style.cssText = "display:none;width:320px;margin-bottom:8px;background:#17162b;color:#fff;border:1px solid rgba(255,255,255,.16);border-radius:16px;box-shadow:0 12px 36px rgba(0,0,0,.4);font:12px/1.35 system-ui,-apple-system,Segoe UI,sans-serif;overflow:hidden;";
      const composerHead = document.createElement("div");
      composerHead.style.cssText = "display:flex;align-items:center;gap:8px;padding:10px 12px;border-bottom:1px solid rgba(255,255,255,.1);";
      const composerTitle = document.createElement("span");
      composerTitle.textContent = "Add a step";
      composerTitle.style.cssText = "font-weight:600;flex:1;";
      const collapse = document.createElement("button");
      collapse.type = "button";
      collapse.textContent = "-";
      collapse.title = "Collapse";
      collapse.style.cssText = "cursor:pointer;border:0;background:transparent;color:#cfcbe8;font:inherit;padding:2px 4px;";
      const closeComposer = document.createElement("button");
      closeComposer.type = "button";
      closeComposer.textContent = "x";
      closeComposer.title = "Close";
      closeComposer.style.cssText = "cursor:pointer;border:0;background:transparent;color:#cfcbe8;font:inherit;padding:2px 4px;";
      composerHead.appendChild(composerTitle);
      composerHead.appendChild(collapse);
      composerHead.appendChild(closeComposer);
      const composerBody = document.createElement("div");
      composerBody.style.cssText = "padding:10px 12px;display:flex;flex-direction:column;gap:8px;";
      const composerPrompt = document.createElement("textarea");
      composerPrompt.rows = 3;
      composerPrompt.placeholder = "Wait for the invoice email, then open its payment link.";
      composerPrompt.style.cssText = "width:100%;box-sizing:border-box;resize:vertical;border:1px solid rgba(255,255,255,.16);border-radius:10px;background:rgba(255,255,255,.06);color:#fff;padding:8px;font:inherit;";
      const composerScope = document.createElement("select");
      composerScope.style.cssText = "border:1px solid rgba(255,255,255,.16);border-radius:10px;background:#22213a;color:#fff;padding:6px;font:inherit;";
      for (const [value, text] of [["page", "Whole page"], ["element", "Element"], ["none", "No page"]]) {
        const option = document.createElement("option");
        option.value = value;
        option.textContent = text;
        composerScope.appendChild(option);
      }
      const composerAiLabel = document.createElement("label");
      composerAiLabel.style.cssText = "display:flex;align-items:center;gap:6px;color:#cfcbe8;font-size:11px;cursor:pointer;";
      const composerAiEveryRun = document.createElement("input");
      composerAiEveryRun.type = "checkbox";
      composerAiLabel.appendChild(composerAiEveryRun);
      const composerAiText = document.createElement("span");
      composerAiText.textContent = "Use AI on every run";
      composerAiText.title = "Off keeps the free proved step; on calls the model each replay.";
      composerAiLabel.appendChild(composerAiText);
      const composerSelector = document.createElement("input");
      composerSelector.type = "text";
      composerSelector.placeholder = "Element selector (optional)";
      composerSelector.style.cssText = "border:1px solid rgba(255,255,255,.16);border-radius:10px;background:rgba(255,255,255,.06);color:#fff;padding:6px 8px;font:inherit;display:none;";
      const composerPick = document.createElement("button");
      composerPick.type = "button";
      composerPick.textContent = "Pick element";
      composerPick.title = "Pick the element Keres should use";
      composerPick.style.cssText = "display:none;cursor:pointer;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.08);color:#fff;border-radius:10px;padding:6px 8px;font:inherit;";
      const composerTarget = document.createElement("div");
      composerTarget.style.cssText = "display:none;border:1px solid rgba(255,255,255,.12);border-radius:10px;background:rgba(255,255,255,.05);padding:6px 8px;color:#e9e6ff;font-size:10px;line-height:1.35;word-break:break-word;";
      let composerTargetSnapshot = null;
      const composerGenerate = document.createElement("button");
      composerGenerate.type = "button";
      composerGenerate.textContent = "Generate";
      composerGenerate.style.cssText = "cursor:pointer;border:1px solid rgba(255,255,255,.18);background:#8f5f6a;color:#fff;border-radius:10px;padding:7px 10px;font:inherit;font-weight:600;";
      const composerStatus = document.createElement("div");
      composerStatus.style.cssText = "min-height:15px;color:#cfcbe8;font-size:11px;";
      let composerProgressTimer = null;
      const stopComposerProgress = () => {
        if (composerProgressTimer) {
          clearInterval(composerProgressTimer);
          composerProgressTimer = null;
        }
      };
      let composerCancelled = false;
      const startComposerProgress = (label) => {
        stopComposerProgress();
        const startedAt = Date.now();
        composerProgressTimer = setInterval(function () {
          const seconds = Math.max(1, Math.round((Date.now() - startedAt) / 1000));
          composerStatus.textContent = label + " (" + seconds + "s)";
          if (seconds >= 120) {
            stopComposerProgress();
            composerCancelled = true;
            composerStatus.textContent = "This is taking too long. Stop or describe it again.";
            setComposerMode("compose");
          }
        }, 1000);
      };
      const composerChat = document.createElement("div");
      composerChat.style.cssText = "display:none;max-height:150px;overflow:auto;border:1px solid rgba(255,255,255,.12);border-radius:10px;background:rgba(255,255,255,.04);padding:7px;font-size:10px;line-height:1.35;";
      const composerPreview = document.createElement("div");
      composerPreview.style.cssText = "display:none;max-height:110px;overflow:auto;white-space:pre-wrap;border:1px solid rgba(255,255,255,.12);border-radius:10px;background:rgba(255,255,255,.05);padding:7px;color:#e9e6ff;font-size:11px;";
      const composerRefine = document.createElement("input");
      composerRefine.type = "text";
      composerRefine.placeholder = "Tell Keres what to change...";
      composerRefine.style.cssText = "display:none;border:1px solid rgba(255,255,255,.16);border-radius:10px;background:rgba(255,255,255,.06);color:#fff;padding:6px 8px;font:inherit;";
      composerRefine.addEventListener("keydown", function (e) {
        if (e.key === "Enter") {
          e.preventDefault(); e.stopPropagation();
          composerRefineBtn.click();
        }
      });
      const composerRefineBtn = document.createElement("button");
      composerRefineBtn.type = "button";
      composerRefineBtn.textContent = "Refine";
      composerRefineBtn.style.cssText = "display:none;cursor:pointer;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.08);color:#fff;border-radius:10px;padding:6px 8px;font:inherit;";
      const composerAdd = document.createElement("button");
      composerAdd.type = "button";
      composerAdd.textContent = "Add step";
      composerAdd.style.cssText = "display:none;cursor:pointer;border:1px solid rgba(255,255,255,.18);background:#8f5f6a;color:#fff;border-radius:10px;padding:7px 10px;font:inherit;font-weight:600;";
      const composerStop = document.createElement("button");
      composerStop.type = "button";
      composerStop.textContent = "Stop";
      composerStop.title = "Stop waiting without adding the step";
      composerStop.style.cssText = "display:none;cursor:pointer;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.08);color:#fff;border-radius:10px;padding:6px 9px;font:inherit;";
      const composerUndo = document.createElement("button");
      composerUndo.type = "button";
      composerUndo.textContent = "Undo";
      composerUndo.title = "Go back to the previous preview";
      composerUndo.style.cssText = "display:none;cursor:pointer;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.08);color:#fff;border-radius:10px;padding:7px 10px;font:inherit;";
      const composerEdit = document.createElement("button");
      composerEdit.type = "button";
      composerEdit.textContent = "Edit request";
      composerEdit.title = "Change what you asked Keres to do";
      composerEdit.style.cssText = "display:none;cursor:pointer;border:0;background:transparent;color:#cfcbe8;font:inherit;text-decoration:underline;padding:4px 0;";
      let composerRequestId = null;
      let composerCanUndo = false;
      let composerMode = "compose";
      const setComposerMode = (mode) => {
        composerMode = mode;
        const composing = mode === "compose" || mode === "picking";
        const preview = mode === "preview";
        composerPrompt.style.display = composing ? "block" : "none";
        composerScope.style.display = composing ? "block" : "none";
        composerAiLabel.style.display = composing ? "flex" : "none";
        composerGenerate.style.display = composing ? "inline-block" : "none";
        const elementScope = composing && composerScope.value === "element";
        composerSelector.style.display = elementScope ? "block" : "none";
        composerPick.style.display = elementScope ? "inline-block" : "none";
        composerTarget.style.display = elementScope && composerTargetSnapshot ? "block" : "none";
        composerPreview.style.display = preview ? "block" : "none";
        composerChat.style.display = "none";
        composerRefine.style.display = preview ? "block" : "none";
        composerRefineBtn.style.display = preview ? "inline-block" : "none";
        composerAdd.style.display = preview ? "inline-block" : "none";
        composerAdd.disabled = !preview;
        composerStop.style.display = mode === "working" ? "inline-block" : "none";
        composerUndo.style.display = preview && composerCanUndo ? "inline-block" : "none";
        composerEdit.style.display = preview ? "inline-block" : "none";
        if (composing) {
          composerGenerate.disabled = false;
          composerGenerate.textContent = "Generate";
        }
      };
      composerScope.addEventListener("change", function () {
        const isElement = composerScope.value === "element";
        if (composerMode === "compose" || composerMode === "picking") {
          composerSelector.style.display = isElement ? "block" : "none";
          composerPick.style.display = isElement ? "inline-block" : "none";
        }
        if (!isElement) {
          composerTarget.style.display = "none";
          composerTargetSnapshot = null;
        }
      });
      collapse.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        const hidden = composerBody.style.display === "none";
        composerBody.style.display = hidden ? "flex" : "none";
        collapse.textContent = hidden ? "+" : "-";
        collapse.title = hidden ? "Collapse" : "Expand";
      });
      closeComposer.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        composer.style.display = "none";
      });
      composerPick.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        composerStatus.textContent = "Click the element in the page...";
        composerPick.disabled = true;
        window.__keresRecorderCommands = window.__keresRecorderCommands || [];
        window.__keresRecorderCommands.push({
          id: "pick_" + Date.now() + "_" + Math.random().toString(36).slice(2, 8),
          type: "pick_element",
          ts: Date.now()
        });
      });
      composerGenerate.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        const prompt = (composerPrompt.value || "").trim();
        if (!prompt) { composerPrompt.focus(); return; }
        composerStatus.textContent = "Keres is trying this live...";
        startComposerProgress("Keres is trying this live...");
        composerPreview.textContent = "";
        setComposerMode("working");
        composerCancelled = false;
        composerRequestId = "compose_" + Date.now() + "_" + Math.random().toString(36).slice(2, 8);
        window.__keresRecorderCommands = window.__keresRecorderCommands || [];
        window.__keresRecorderCommands.push({
          id: composerRequestId,
          type: "compose_step",
          prompt: prompt,
          scope: composerScope.value,
          selector: (composerSelector.value || "").trim() || null,
          targetSnapshot: composerTargetSnapshot,
          aiEveryRun: !!composerAiEveryRun.checked,
          ts: Date.now()
        });
      });
      window.__keresComposerUpdate = function (state) {
        try {
          if (!state) return;
          if (composerCancelled && state.status !== "added") return;
          const working = state.status === "working";
          if (!working) stopComposerProgress();
          composerStatus.textContent = state.message || "";
          if (state.requestId) composerRequestId = state.requestId;
          if (state.target) {
            composerTargetSnapshot = state.target;
            composerPick.disabled = false;
            const selector = String(state.target.selector || "");
            if (selector) composerSelector.value = selector;
            const picked = String(state.target.text || "").trim();
            composerTarget.textContent = "Using: " + (picked || "the selected element");
            composerTarget.style.display = "block";
            composerScope.value = "element";
            composerSelector.style.display = "block";
            composerPick.style.display = "inline-block";
          }
          if (state.status === "pick_error") {
            composerPick.disabled = false;
          }
          if (working) {
            setComposerMode("working");
            return;
          }
          if (state.status === "ready" && state.canAdd) {
            composerCanUndo = !!state.canUndo;
            if (state.previewText) composerPreview.textContent = String(state.previewText);
            setComposerMode("preview");
            composerUndo.disabled = false;
            return;
          }
          if (state.status === "idle") {
            composerCanUndo = false;
            composerPreview.textContent = "";
            setComposerMode("compose");
            composerStatus.textContent = state.message || "You can edit the request and generate again.";
            return;
          }
          if (state.status === "added") {
            composerPrompt.value = "";
            composerAiEveryRun.checked = false;
            composerTargetSnapshot = null;
            composerTarget.textContent = "";
            composerPreview.textContent = "";
            composerCanUndo = false;
            setComposerMode("compose");
            composerStatus.textContent = state.message || "Step added. You can add another.";
            return;
          }
          // compose, picking, picked, or error: the request form stays visible.
          setComposerMode(state.status === "picking" ? "picking" : "compose");
          if (state.status === "picking") composerPick.disabled = true;
        } catch (_) {}
      };
      composerRefineBtn.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        const message = (composerRefine.value || "").trim();
        if (!message || !composerRequestId) return;
        composerStatus.textContent = "Refining...";
        window.__keresRecorderCommands = window.__keresRecorderCommands || [];
        window.__keresRecorderCommands.push({
          id: "refine_" + Date.now(),
          type: "refine_compose_step",
          requestId: composerRequestId,
          message: message,
          ts: Date.now()
        });
      });
      composerEdit.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        composerPreview.textContent = "";
        setComposerMode("compose");
        composerStatus.textContent = "Edit the request, then Generate.";
        try { composerPrompt.focus(); } catch (_) {}
      });
      composerAdd.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        if (!composerRequestId || composerAdd.disabled) return;
        composerAdd.disabled = true;
        window.__keresRecorderCommands = window.__keresRecorderCommands || [];
        window.__keresRecorderCommands.push({
          id: "add_" + Date.now(),
          type: "add_composed_step",
          requestId: composerRequestId,
          ts: Date.now()
        });
      });
      composerStop.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        composerCancelled = true;
        stopComposerProgress();
        composerStatus.textContent = "Stopped. Edit the request or try again.";
        setComposerMode("compose");
      });
      composerBody.appendChild(composerPrompt);
      composerBody.appendChild(composerScope);
      composerBody.appendChild(composerAiLabel);
      composerBody.appendChild(composerSelector);
      composerBody.appendChild(composerPick);
      composerBody.appendChild(composerTarget);
      composerBody.appendChild(composerChat);
      composerBody.appendChild(composerPreview);
      composerUndo.addEventListener("click", function (e) {
        e.preventDefault(); e.stopPropagation();
        if (!composerRequestId || composerUndo.disabled) return;
        composerUndo.disabled = true;
        window.__keresRecorderCommands = window.__keresRecorderCommands || [];
        window.__keresRecorderCommands.push({
          id: "undo_" + Date.now(),
          type: "undo_compose_step",
          requestId: composerRequestId,
          ts: Date.now()
        });
      });
      composerBody.appendChild(composerRefine);
      composerBody.appendChild(composerRefineBtn);
      composerBody.appendChild(composerGenerate);
      composerBody.appendChild(composerStop);
      composerBody.appendChild(composerAdd);
      composerBody.appendChild(composerUndo);
      composerBody.appendChild(composerEdit);
      composerBody.appendChild(composerStatus);
      composer.appendChild(composerHead);
      composer.appendChild(composerBody);
      const alertPanel = document.createElement("div");
      alertPanel.id = "keres-alert-panel";
      alertPanel.style.cssText = "display:none;width:340px;margin-bottom:8px;background:#17162b;color:#fff;border:1px solid rgba(255,255,255,.16);border-radius:16px;box-shadow:0 12px 36px rgba(0,0,0,.4);font:12px/1.35 system-ui,-apple-system,Segoe UI,sans-serif;overflow:hidden;";
      const alertHead = document.createElement("div");
      alertHead.style.cssText = "display:flex;align-items:center;gap:8px;padding:10px 12px;border-bottom:1px solid rgba(255,255,255,.1);";
      const alertHeadTitle = document.createElement("span");
      alertHeadTitle.textContent = "Send an alert";
      alertHeadTitle.style.cssText = "font-weight:600;flex:1;";
      const alertClose = document.createElement("button");
      alertClose.type = "button";
      alertClose.textContent = "x";
      alertClose.title = "Close";
      alertClose.style.cssText = "cursor:pointer;border:0;background:transparent;color:#cfcbe8;font:inherit;padding:2px 4px;";
      alertHead.appendChild(alertHeadTitle);
      alertHead.appendChild(alertClose);
      const alertBody = document.createElement("div");
      alertBody.style.cssText = "padding:10px 12px;display:flex;flex-direction:column;gap:8px;";
      const alertTitle = document.createElement("input");
      alertTitle.type = "text";
      alertTitle.value = "Keres alert";
      alertTitle.placeholder = "Alert title";
      alertTitle.style.cssText = "border:1px solid rgba(255,255,255,.16);border-radius:10px;background:rgba(255,255,255,.06);color:#fff;padding:7px 8px;font:inherit;";
      const alertMessage = document.createElement("textarea");
      alertMessage.rows = 3;
      alertMessage.value = "Checkpoint reached in this workflow.";
      alertMessage.placeholder = "What should the alert say?";
      alertMessage.style.cssText = "width:100%;box-sizing:border-box;resize:vertical;border:1px solid rgba(255,255,255,.16);border-radius:10px;background:rgba(255,255,255,.06);color:#fff;padding:8px;font:inherit;";
      const alertValueRow = document.createElement("div");
      alertValueRow.style.cssText = "display:flex;gap:6px;align-items:center;";
      const alertValueName = document.createElement("input");
      alertValueName.type = "text";
      alertValueName.placeholder = "Variable name (e.g. email)";
      alertValueName.style.cssText = "min-width:0;flex:1;border:1px solid rgba(255,255,255,.16);border-radius:10px;background:rgba(255,255,255,.06);color:#fff;padding:6px 8px;font:inherit;";
      const alertPickValue = document.createElement("button");
      alertPickValue.type = "button";
      alertPickValue.textContent = "Pick value";
      alertPickValue.style.cssText = "cursor:pointer;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.08);color:#fff;border-radius:10px;padding:6px 8px;font:inherit;white-space:nowrap;";
      alertValueRow.appendChild(alertValueName);
      alertValueRow.appendChild(alertPickValue);
      const alertValuesBox = document.createElement("div");
      alertValuesBox.style.cssText = "display:flex;flex-wrap:wrap;gap:4px;";
      const alertStopLabel = document.createElement("label");
      alertStopLabel.style.cssText = "display:flex;align-items:center;gap:6px;color:#cfcbe8;font-size:10px;cursor:pointer;";
      const alertStopFailure = document.createElement("input");
      alertStopFailure.type = "checkbox";
      alertStopLabel.appendChild(alertStopFailure);
      const alertStopText = document.createElement("span");
      alertStopText.textContent = "Stop the workflow if this alert cannot be delivered";
      alertStopLabel.appendChild(alertStopText);
      const alertTest = document.createElement("button");
      alertTest.type = "button";
      alertTest.textContent = "Send test";
      alertTest.style.cssText = "align-self:flex-start;cursor:pointer;border:1px solid rgba(255,255,255,.18);background:rgba(255,255,255,.08);color:#fff;border-radius:10px;padding:6px 9px;font:inherit;";
      const alertTokens = document.createElement("div");
      alertTokens.style.cssText = "display:flex;flex-wrap:wrap;gap:5px;";
      const alertChannels = document.createElement("div");
      alertChannels.style.cssText = "display:flex;flex-direction:column;gap:4px;max-height:100px;overflow:auto;";
      const alertRemoteLabel = document.createElement("label");
      alertRemoteLabel.style.cssText = "display:flex;align-items:center;gap:6px;color:#cfcbe8;font-size:11px;cursor:pointer;";
      const alertRemote = document.createElement("input");
      alertRemote.type = "checkbox";
      alertRemote.checked = true;
      alertRemoteLabel.appendChild(alertRemote);
      const alertRemoteText = document.createElement("span");
      alertRemoteText.textContent = "Notify me in Keres";
      alertRemoteLabel.appendChild(alertRemoteText);
      const alertStatus = document.createElement("div");
      alertStatus.style.cssText = "min-height:14px;color:#cfcbe8;font-size:10px;";
      const alertAdd = document.createElement("button");
      alertAdd.type = "button";
      alertAdd.textContent = "Add alert";
      alertAdd.style.cssText = "align-self:flex-start;cursor:pointer;border:1px solid rgba(255,255,255,.18);background:#8f5f6a;color:#fff;border-radius:10px;padding:6px 10px;font:inherit;font-weight:600;";
      alertBody.appendChild(alertTitle);
      alertBody.appendChild(alertMessage);
      alertBody.appendChild(alertTokens);
      alertBody.appendChild(alertValueRow);
      alertBody.appendChild(alertValuesBox);
      alertBody.appendChild(alertChannels);
      alertBody.appendChild(alertStopLabel);
      alertBody.appendChild(alertTest);
      alertBody.appendChild(alertRemoteLabel);
      alertBody.appendChild(alertAdd);
      alertBody.appendChild(alertStatus);
      alertPanel.appendChild(alertHead);
      alertPanel.appendChild(alertBody);
      let alertValuesState = [];
      let alertPickActive = false;
      let alertPickCleanup = null;
      window.__keresAlertUpdate = function (state) {
        try {
          if (state && state.message) alertStatus.textContent = state.message;
        } catch (_) {}
      };
      function renderAlertValues() {
        alertValuesBox.textContent = "";
        for (const value of alertValuesState) {
          const chip = document.createElement("span");
          chip.style.cssText = "display:inline-flex;align-items:center;gap:4px;border:1px solid rgba(255,255,255,.14);background:rgba(255,255,255,.06);border-radius:999px;padding:3px 7px;font-size:10px;color:#e9e6ff;";
          chip.textContent = "{{{" + value.name + "}}}";
          chip.title = value.label || value.selector;
          const remove = document.createElement("button");
          remove.type = "button";
          remove.textContent = "x";
          remove.style.cssText = "border:0;background:transparent;color:#cfcbe8;cursor:pointer;font:inherit;padding:0 2px;";
          remove.addEventListener("click", (e) => {
            e.preventDefault(); e.stopPropagation();
            alertValuesState = alertValuesState.filter((item) => item.name !== value.name);
            renderAlertValues();
          });
          chip.appendChild(remove);
          alertValuesBox.appendChild(chip);
        }
        alertValuesBox.style.display = alertValuesState.length ? "flex" : "none";
      }
      function startAlertPick() {
        if (alertPickActive) return;
        alertPickActive = true;
        alertPickValue.disabled = true;
        alertStatus.textContent = "Click the value on the page...";
        const style = document.createElement("style");
        style.id = "__keres_alert_pick_style";
        style.textContent = "*{cursor:crosshair !important} [data-keres-alert-pick]{outline:2px solid #9b666f !important;outline-offset:2px;background:rgba(155,102,111,.12) !important}";
        document.documentElement.appendChild(style);
        let last = null;
        const cleanup = () => {
          alertPickActive = false;
          alertPickValue.disabled = false;
          try { document.removeEventListener("mousemove", move, true); } catch (_) {}
          try { document.removeEventListener("click", click, true); } catch (_) {}
          try { document.removeEventListener("keydown", key, true); } catch (_) {}
          try { style.remove(); } catch (_) {}
          if (last) { try { last.removeAttribute("data-keres-alert-pick"); } catch (_) {} }
          alertPickCleanup = null;
        };
        function move(e) {
          if (inKeresUi(e)) return;
          const el = realTarget(e);
          if (!el || el.nodeType !== 1 || el === document.documentElement || el === document.body) return;
          if (last && last !== el) last.removeAttribute("data-keres-alert-pick");
          last = el;
          try { el.setAttribute("data-keres-alert-pick", "1"); } catch (_) {}
        }
        function click(e) {
          if (inKeresUi(e)) return;
          try { e.preventDefault(); e.stopPropagation(); } catch (_) {}
          const el = realTarget(e);
          if (!el || el.nodeType !== 1) { cleanup(); return; }
          const selector = cssPath(el);
          if (!selector) { cleanup(); alertStatus.textContent = "Could not read that value."; return; }
          const text = ((el.innerText || el.textContent || el.value) || "").trim();
          const base = (alertValueName.value || text || el.tagName || "value")
            .toLowerCase()
            .replace(/[^a-z0-9]+/g, "_")
            .replace(/^_+|_+$/g, "")
            .slice(0, 28) || "value";
          let name = base;
          let suffix = 2;
          while (alertValuesState.some((item) => item.name === name)) name = base + "_" + (suffix++);
          alertValuesState.push({
            name,
            label: text.slice(0, 60) || name,
            selector,
            attribute: el.tagName === "A" ? "href" : el.tagName === "INPUT" || el.tagName === "TEXTAREA" ? "value" : "text"
          });
          alertValueName.value = "";
          alertMessage.value = (alertMessage.value || "") + (alertMessage.value ? " " : "") + "{{{" + name + "}}}";
          renderAlertValues();
          alertStatus.textContent = "Value added: " + name;
          cleanup();
        }
        function key(e) {
          if (e.key === "Escape" || e.key === "Esc") { cleanup(); alertStatus.textContent = "Value pick cancelled."; }
        }
        document.addEventListener("mousemove", move, true);
        document.addEventListener("click", click, true);
        document.addEventListener("keydown", key, true);
        alertPickCleanup = cleanup;
      }
      alertPickValue.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        startAlertPick();
      });
      window.__keresAlertResetPick = function () {
        try { if (alertPickCleanup) alertPickCleanup(); } catch (_) {}
      };
      renderAlertValues();
      let alertChannelsState = [];
      function renderAlertDynamic() {
        const state = window.__keresRecorderState || {};
        const tokens = Array.isArray(state.tokens) ? state.tokens : [];
        const channels = Array.isArray(state.channels) ? state.channels : [];
        const tokenKey = JSON.stringify(tokens.map((t) => t.token));
        if (alertTokens.getAttribute("data-key") !== tokenKey) {
          alertTokens.setAttribute("data-key", tokenKey);
          alertTokens.textContent = "";
          for (const token of tokens) {
            if (!token || !token.token) continue;
            const chip = document.createElement("button");
            chip.type = "button";
            chip.textContent = "+ " + (token.label || token.token);
            chip.title = token.description || token.token;
            chip.style.cssText = "cursor:pointer;border:1px solid rgba(255,255,255,.16);background:rgba(255,255,255,.07);color:#cfcbe8;border-radius:999px;padding:3px 7px;font:inherit;font-size:10px;";
            chip.addEventListener("click", (e) => {
              e.preventDefault(); e.stopPropagation();
              alertMessage.value = (alertMessage.value || "") + token.token;
            });
            alertTokens.appendChild(chip);
          }
        }
        const channelKey = JSON.stringify(channels.map((c) => c.connectedAccountId + "|" + c.toolSlug));
        if (alertChannels.getAttribute("data-key") !== channelKey) {
          alertChannels.setAttribute("data-key", channelKey);
          alertChannels.textContent = "";
          alertChannelsState = channels;
          for (const channel of channels) {
            if (!channel || !channel.toolSlug) continue;
            const label = document.createElement("label");
            label.style.cssText = "display:flex;align-items:center;gap:6px;color:#cfcbe8;font-size:10px;cursor:pointer;";
            const box = document.createElement("input");
            box.type = "checkbox";
            box.dataset.toolSlug = channel.toolSlug;
            box.dataset.accountId = channel.connectedAccountId || "";
            label.appendChild(box);
            const text = document.createElement("span");
            text.textContent = channel.toolkit || channel.toolSlug;
            label.appendChild(text);
            alertChannels.appendChild(label);
          }
        }
      }
      function placeAlertPanel() {
        try {
          const rect = host.getBoundingClientRect();
          if (rect.top < window.innerHeight / 2) root.appendChild(alertPanel);
          else root.insertBefore(alertPanel, wrap);
        } catch (_) {}
      }
      function toggleAlertPanel() {
        alertPanel.style.display = alertPanel.style.display === "block" ? "none" : "block";
        if (alertPanel.style.display === "block") {
          placeAlertPanel();
          renderAlertDynamic();
          try { alertTitle.focus(); } catch (_) {}
        }
      }
      alertClose.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        alertPanel.style.display = "none";
      });
      function selectedAlertChannels() {
        const selected = [];
        alertChannels.querySelectorAll("input[type=checkbox]").forEach((box) => {
          if (!box.checked) return;
          const match = alertChannelsState.find(
            (channel) =>
              channel.toolSlug === box.dataset.toolSlug &&
              (channel.connectedAccountId || "") === (box.dataset.accountId || ""),
          );
          if (match) selected.push(match);
        });
        return selected;
      }
      alertTest.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        const message = (alertMessage.value || "").trim();
        if (!message) { alertStatus.textContent = "Write a message first."; return; }
        const selected = selectedAlertChannels();
        if (!alertRemote.checked && selected.length === 0) {
          alertStatus.textContent = "Choose Keres or an app destination.";
          return;
        }
        alertStatus.textContent = "Sending test...";
        window.__keresRecorderCommands = window.__keresRecorderCommands || [];
        window.__keresRecorderCommands.push({
          id: "test_alert_" + Date.now(),
          type: "test_alert_from_page",
          title: (alertTitle.value || "").trim(),
          message,
          remote: !!alertRemote.checked,
          channels: selected,
          stopOnFailure: !!alertStopFailure.checked,
          ts: Date.now()
        });
      });
      alertAdd.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        const message = (alertMessage.value || "").trim();
        if (!message) {
          alertStatus.textContent = "Write a message first.";
          return;
        }
        const selected = selectedAlertChannels();
        if (!alertRemote.checked && selected.length === 0) {
          alertStatus.textContent = "Choose Keres or an app destination.";
          return;
        }
        window.__keresRecorderCommands = window.__keresRecorderCommands || [];
        window.__keresRecorderCommands.push({
          id: "alert_" + Date.now() + "_" + Math.random().toString(36).slice(2, 8),
          type: "add_alert_from_page",
          title: (alertTitle.value || "").trim(),
          message: message,
          remote: !!alertRemote.checked,
          channels: selected,
          values: alertValuesState,
          stopOnFailure: !!alertStopFailure.checked,
          ts: Date.now()
        });
        alertStatus.textContent = "Alert added.";
        alertPanel.style.display = "none";
      });
      function placeComposer() {
        try {
          const rect = host.getBoundingClientRect();
          if (rect.top < window.innerHeight / 2) root.appendChild(composer);
          else root.insertBefore(composer, wrap);
        } catch (_) {}
      }
      function toggleComposer() {
        composer.style.display = composer.style.display === "block" ? "none" : "block";
        if (composer.style.display === "block") {
          alertPanel.style.display = "none";
          placeComposer();
          composerBody.style.display = "flex";
          collapse.textContent = "-";
          try { composerPrompt.focus(); } catch (_) {}
        }
      }
      wrap.appendChild(dot);
      wrap.appendChild(label);
      wrap.appendChild(add);
      wrap.appendChild(alert);
      wrap.appendChild(pause);
      wrap.appendChild(done);
      root.appendChild(wrap);
      root.insertBefore(composer, wrap);
      root.insertBefore(alertPanel, wrap);
      document.documentElement.appendChild(host);
      window.__keresOverlayUpdate = function () {
        update();
        renderAlertDynamic();
      };
      update();
      renderAlertDynamic();
    } catch (_) {}
  }
  installKeresOverlay();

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
  try { if (window.__keresOverlayUpdate) window.__keresOverlayUpdate(); } catch (_) {}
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
  try { if (window.__keresOverlayUpdate) window.__keresOverlayUpdate(); } catch (_) {}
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
  try {
    const host = document.getElementById("__keres_recorder_host");
    if (host && host.parentNode) host.parentNode.removeChild(host);
  } catch (_) {}
  window.__keresHumanCaptureInstalled = false;
  window.__keresCaptureScriptVersion = null;
  window.__keresOverlayInstalled = false;
  window.__keresOverlayUpdate = null;
  window.__keresRecorderCommands = [];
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
  const commands = window.__keresRecorderCommands || [];
  window.__keresRecorderCommands = [];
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
  return JSON.stringify({ events: out, commands: commands, visible: visible, url: url, title: title });
})();
"##
    .to_string()
}

pub fn extract_preview_script(selector: &str, attribute: &str) -> String {
    format!(
        r##"
(() => {{
  {helpers}
  const el = __keresResolveEl({:?});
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
        selector,
        attribute,
        helpers = crate::engines::protocol::js::shadow_query_helpers()
    )
}

pub fn highlight_script(selector: &str) -> String {
    format!(
        r##"
(() => {{
  {helpers}
  const prev = __keresDeepAll(document, "[data-keres-highlight]")[0];
  if (prev) {{ prev.removeAttribute("data-keres-highlight"); prev.style.outline=""; }}
  const el = __keresResolveEl({:?});
  if (!el) return "not found";
  el.setAttribute("data-keres-highlight","1");
  el.style.outline="2px solid #7c3aed";
  el.scrollIntoView({{ block:"center", behavior:"smooth" }});
  setTimeout(()=>{{ el.style.outline=""; el.removeAttribute("data-keres-highlight"); }}, 1800);
  return "highlighted";
}})();
"##,
        selector,
        helpers = crate::engines::protocol::js::shadow_query_helpers()
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_drops_events_while_paused() {
        // Pausing only stops the drain poll - without the in-page guard,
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
        assert!(!script.contains("push(\"navigate\"")); // Clicks (the only navigation driver) still capture.
        assert!(script.contains("\"click\""));
    }

    #[test]
    fn capture_resolves_shadow_targets_through_composed_path() {
        // Shadow-boundary events are retargeted to the custom-element host;
        // composedPath()[0] is the real textarea/button the user touched.
        let script = capture_script();
        assert!(script.contains("composedPath"), "{script}");
        assert!(script.contains("realTarget"), "{script}");
        // Shadow boundaries become `host >>> inner` path segments.
        assert!(script.contains(">>>"), "{script}");
        assert!(script.contains("getRootNode"), "{script}");
    }

    #[test]
    fn extract_and_highlight_pierce_shadow_selectors() {
        let extract = extract_preview_script("host >>> input", "value");
        assert!(extract.contains("__keresResolveEl"), "{extract}");
        let highlight = highlight_script("host >>> input");
        assert!(highlight.contains("__keresResolveEl"), "{highlight}");
        assert!(highlight.contains("__keresDeepAll"), "{highlight}");
    }

    #[test]
    fn pause_resume_clear_scripts_manage_the_flag_and_queue() {
        let pause = pause_script();
        assert!(pause.contains("__keresHumanPaused = true"));
        assert!(pause.contains("__keresHumanEvents = []"));
        assert!(pause.contains("__keresOverlayUpdate"));
        let resume = resume_script();
        assert!(resume.contains("__keresHumanPaused = false"));
        assert!(resume.contains("__keresHumanEvents = []"));
        assert!(resume.contains("__keresOverlayUpdate"));
        let clear = clear_capture_script();
        assert!(clear.contains("__keresHumanEvents = []"));
        assert!(clear.contains("__keresHumanPaused = false"));
        assert!(clear.contains("__keresSuppressCapture = false"));
        assert!(clear.contains("__keres_hrec_queue__"));
        assert!(clear.contains("__keres_recorder_host"));
    }

    #[test]
    fn capture_installs_the_in_page_pill_and_excludes_its_clicks() {
        let script = capture_script();
        assert!(script.contains("__keres_recorder_host"));
        assert!(script.contains("Keres - Capturing"));
        assert!(script.contains("label.textContent = (paused ?"));
        assert!(script.contains("Add step"));
        assert!(script.contains("toggleComposer()"));
        assert!(script.contains("Alert me"));
        assert!(script.contains("alert_step"));
        assert!(script.contains("wrap.appendChild(alert)"));
        assert!(script.contains("composerEdit"));
        assert!(script.contains("__keresRecorderCommands"));
        assert!(script.contains("el.closest(\"#__keres_recorder_host\")"));
        assert!(script.contains("Pick element"));
        assert!(script.contains("inKeresUi"));
        assert!(script.contains("composerChat"));
        assert!(script.contains("composerProgressTimer"));
        assert!(script.contains("composerStop"));
        assert!(script.contains("keres-alert-panel"));
        assert!(script.contains("add_alert_from_page"));
        assert!(script.contains("toggleAlertPanel"));
        assert!(script.contains("composerAdd.disabled"));
        assert!(script.contains("composerUndo"));
        assert!(script.contains("undo_compose_step"));
        assert!(script.contains("setComposerMode(\"preview\")"));
        assert!(script.contains("composerGenerate.style.display = composing"));
        assert!(script.contains("Use AI on every run"));
        assert!(script.contains("aiEveryRun"));
        assert!(script.contains("ev_"));
        assert!(script.contains("pointerdown"));
        assert!(script.contains("__keres_pill_pos_v1"));
        assert!(script.contains("pick_element"));
        assert!(script.contains("targetSnapshot"));
        assert!(script.contains("Keres - Saved"));
        assert!(script.contains("done.disabled = true"));
    }

    #[test]
    fn capture_mirrors_clicks_on_pagehide_and_keeps_link_metadata() {
        let script = capture_script();
        assert!(script.contains("addEventListener(\"pagehide\", persistQueue"));
        assert!(script.contains("linkTarget"));
        assert!(script.contains("modifiers"));
    }

    #[test]
    fn capture_reinstalls_the_pill_on_stale_tabs_and_after_clear() {
        let script = capture_script();
        // The already-installed path must call the overlay installer before
        // returning; otherwise clear/stop leaves the pill gone forever.
        assert!(script.contains("try { installKeresOverlay(); } catch (_) {}"));
        assert!(script.contains("window.__keresOverlayInstalled"));
        assert!(script.contains("const VERSION = \"7\""));
        assert!(script.contains("__keresCaptureScriptVersion === VERSION"));
        assert!(clear_capture_script().contains("__keresOverlayInstalled = false"));
    }

    #[test]
    fn drain_returns_and_clears_overlay_commands() {
        let drain = drain_script();
        assert!(drain.contains("__keresRecorderCommands"));
        assert!(drain.contains("commands: commands"));
        assert!(drain.contains("window.__keresRecorderCommands = []"));
    }
}
