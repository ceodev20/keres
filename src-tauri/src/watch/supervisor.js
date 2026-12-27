(function () {
  "use strict";
  if (window.__keresWatch && window.__keresWatch.version === 2) return;
  var VERSION = 2;
  var MAX_QUEUE = 200;
  var state = {
    version: VERSION,
    rules: {},
    queue: [],
    paused: false,
    installedAt: Date.now(),
    lastError: "",
    sweep: null,
    scrollBound: false,
  };

  function hashText(str) {
    var h = 2166136261;
    var text = String(str == null ? "" : str);
    for (var i = 0; i < text.length; i++) {
      h ^= text.charCodeAt(i);
      h = Math.imul(h, 16777619);
    }
    return (h >>> 0).toString(16);
  }

  function textOf(el) {
    if (!el) return "";
    try {
      var value = el.innerText;
      if (value == null || value === "") value = el.textContent;
      return String(value == null ? "" : value).trim();
    } catch (_) {
      return "";
    }
  }

  // Resolve `host >>> inner` paths inside one document or shadow root.
  function resolveAll(scope, selector) {
    var nodes = [scope || document];
    var parts = String(selector == null ? "" : selector).split(">>>");
    for (var i = 0; i < parts.length; i++) {
      var part = parts[i].trim();
      if (!part) continue;
      var next = [];
      for (var n = 0; n < nodes.length; n++) {
        var node = nodes[n];
        if (!node) continue;
        var host = i === 0 ? node : node.shadowRoot;
        if (!host) continue;
        try {
          next = next.concat(Array.from(host.querySelectorAll(part)));
        } catch (_) {}
      }
      nodes = next;
      if (!nodes.length) return [];
    }
    return nodes;
  }

  // Same-origin frame document when the watch target recorded a frame.
  // Cross-origin frames return null and the rule retries later.
  function frameDoc(rule) {
    var frameSel = rule && rule.frameSelector;
    if (!frameSel) return document;
    var frame = resolveAll(document, frameSel)[0];
    if (!frame) return null;
    try {
      return frame.contentDocument || null;
    } catch (_) {
      return null;
    }
  }

  function deepAll(root, selector) {
    var out = [];
    var walk = function (node) {
      if (!node) return;
      try {
        out = out.concat(Array.from(node.querySelectorAll(selector)));
      } catch (_) {}
      var hosts = [];
      try {
        hosts = Array.from(node.querySelectorAll("*"));
      } catch (_) {}
      for (var i = 0; i < hosts.length; i++) {
        if (hosts[i].shadowRoot) walk(hosts[i].shadowRoot);
      }
    };
    walk(root || document);
    return out;
  }

  function itemsFor(rule, container) {
    if (!container) return [];
    if (rule.itemSelector) return deepAll(container, rule.itemSelector);
    try {
      return Array.from(container.children || []);
    } catch (_) {
      return [];
    }
  }

  function queryFor(rule, selector) {
    try {
      var doc = frameDoc(rule);
      if (!doc) return null;
      return resolveAll(doc, selector)[0] || null;
    } catch (_) {
      return null;
    }
  }

  function isVisible(el) {
    if (!el || el.nodeType !== 1) return false;
    try {
      if (!el.isConnected) return false;
      var rect = el.getBoundingClientRect();
      if (rect && (rect.width > 0 || rect.height > 0)) return true;
      return !!(el.getClientRects && el.getClientRects().length);
    } catch (_) {
      return false;
    }
  }

  function keyFor(el, attribute) {
    if (!el || el.nodeType !== 1) return "";
    var attr = attribute || "href";
    var value = "";
    try {
      value = el.getAttribute(attr) || "";
    } catch (_) {}
    if (!value) {
      try {
        var link = el.querySelector ? el.querySelector("a[href]") : null;
        if (link) value = link.getAttribute("href") || "";
      } catch (_) {}
    }
    if (!value) {
      try {
        value =
          el.getAttribute("data-id") ||
          el.getAttribute("data-testid") ||
          el.getAttribute("data-test-id") ||
          el.getAttribute("title") ||
          "";
      } catch (_) {}
    }
    if (!value) value = textOf(el).slice(0, 200);
    return String(value);
  }

  function hrefFor(el) {
    if (!el || el.nodeType !== 1) return "";
    try {
      var link = el.tagName === "A" ? el : el.querySelector ? el.querySelector("a[href]") : null;
      if (!link) return "";
      return String(link.href || link.getAttribute("href") || "");
    } catch (_) {
      return "";
    }
  }

  function filterMatch(rule, text) {
    var filter = rule.filter || {};
    if (filter.contains) {
      var needle = String(filter.contains);
      var haystack = filter.caseSensitive ? text : text.toLowerCase();
      var probe = filter.caseSensitive ? needle : needle.toLowerCase();
      if (haystack.indexOf(probe) < 0) return null;
    }
    if (filter.regex) {
      try {
        var re = new RegExp(filter.regex, filter.caseSensitive ? "" : "i");
        var match = re.exec(text);
        if (!match) return null;
        return match[1] || match[0] || "";
      } catch (_) {
        return null;
      }
    }
    return filter.contains ? String(filter.contains) : "";
  }

  function fieldValue(item, field) {
    if (!item || !field || !field.selector) return "";
    var nodes = resolveAll(item, String(field.selector));
    if (!nodes.length && item.querySelector) {
      try {
        nodes = Array.from(item.querySelectorAll(String(field.selector)));
      } catch (_) {}
    }
    var el = nodes[0];
    if (!el) return "";
    var attr = String(field.attribute || "text").toLowerCase();
    try {
      if (attr === "text") return textOf(el).slice(0, 2000);
      if (attr === "href") {
        var link = el.tagName === "A" ? el : el.querySelector ? el.querySelector("a[href]") : null;
        return String((link && (link.href || link.getAttribute("href"))) || "").slice(0, 2000);
      }
      if (attr === "value") return String(el.value || "").slice(0, 2000);
      return String(el.getAttribute(attr) || "").slice(0, 2000);
    } catch (_) {
      return "";
    }
  }

  function pageFieldValue(field) {
    if (!field || !field.selector) return "";
    var nodes = resolveAll(document, String(field.selector));
    var el = nodes[0];
    if (!el) return "";
    var attr = String(field.attribute || "text").toLowerCase();
    try {
      if (attr === "text") return textOf(el).slice(0, 2000);
      if (attr === "href") {
        var link = el.tagName === "A" ? el : el.querySelector ? el.querySelector("a[href]") : null;
        return String((link && (link.href || link.getAttribute("href"))) || "").slice(0, 2000);
      }
      if (attr === "value") return String(el.value || "").slice(0, 2000);
      return String(el.getAttribute(attr) || "").slice(0, 2000);
    } catch (_) {
      return "";
    }
  }

  function fieldsFor(rule, item) {
    var out = { item: {}, page: {} };
    if (!rule.fields || !rule.fields.length) return out;
    for (var i = 0; i < rule.fields.length; i++) {
      var field = rule.fields[i];
      if (!field || !field.name) continue;
      if (String(field.scope || "item") === "page") {
        out.page[String(field.name)] = pageFieldValue(field);
      } else if (item) {
        out.item[String(field.name)] = fieldValue(item, field);
      }
    }
    return out;
  }

  function emit(rule, type, key, text, matchGroup, href, item) {
    if (state.paused) return;
    var now = Date.now();
    if (rule.lastEmitAt && now - rule.lastEmitAt < rule.cooldownMs) return;
    rule.lastEmitAt = now;
    var fieldData = fieldsFor(rule, item);
    state.queue.push({
      watcherId: rule.id,
      event: type,
      key: String(key || "").slice(0, 200),
      text: String(text || "").slice(0, 2000),
      matchGroup: String(matchGroup || "").slice(0, 500),
      href: String(href || "").slice(0, 2000),
      url: String(location.href || ""),
      title: String(document.title || "").slice(0, 200),
      tsMs: now,
      fields: fieldData.item,
      pageFields: fieldData.page,
    });
    if (state.queue.length > MAX_QUEUE) {
      state.queue.splice(0, state.queue.length - MAX_QUEUE);
    }
  }

  function debounce(rule, fn, ms) {
    try {
      if (rule.timer) clearTimeout(rule.timer);
      rule.timer = setTimeout(fn, ms);
    } catch (_) {}
  }

  function observeTarget(rule, el) {
    if (rule.observer) {
      try {
        rule.observer.disconnect();
      } catch (_) {}
      rule.observer = null;
    }
    if (rule.retryTimer) {
      try {
        clearInterval(rule.retryTimer);
      } catch (_) {}
      rule.retryTimer = null;
    }
    if (rule.pollTimer) {
      try {
        clearInterval(rule.pollTimer);
      } catch (_) {}
      rule.pollTimer = null;
    }

    if (rule.event === "element_appeared" || rule.event === "element_hidden") {
      rule.target = null;
      rule.lastVisible = isVisible(el);
      var doc = frameDoc(rule);
      var root = doc && doc.documentElement;
      if (!root) return false;
      rule.observer = new MutationObserver(function () {
        debounce(
          rule,
          function () {
            var target = queryFor(rule, rule.selector);
            var nowVisible = isVisible(target);
            if (nowVisible === rule.lastVisible) return;
            rule.lastVisible = nowVisible;
            if (rule.event === "element_appeared" && nowVisible) {
              emit(
                rule,
                rule.event,
                keyFor(target, rule.itemKeyAttribute),
                textOf(target),
                "",
                hrefFor(target),
                target,
              );
            } else if (rule.event === "element_hidden" && !nowVisible) {
              emit(rule, rule.event, rule.selector, textOf(target), "", hrefFor(target), target);
            }
          },
          250,
        );
      });
      rule.observer.observe(root, { childList: true, subtree: true });
      return true;
    }

    if (!el) return false;
    rule.target = el;

    if (rule.event === "child_added" || rule.event === "child_removed") {
      rule.seen = rule.seen || {};
      try {
        var children = itemsFor(rule, el);
        for (var i = 0; i < children.length; i++) {
          rule.seen[keyFor(children[i], rule.itemKeyAttribute)] = true;
        }
      } catch (_) {}
      // Normalize each mutation to the item the user actually watches. A
      // parent area should never alert for an inner span, label, or wrapper.
      function itemFromNode(node, removed) {
        if (!node || node.nodeType !== 1) return null;
        if (!rule.itemSelector) {
          return removed || node.parentNode === el ? node : null;
        }
        var selector = String(rule.itemSelector).replace(/:scope\s*>\s*/g, "");
        try {
          if (node.matches && node.matches(selector)) return node;
        } catch (_) {}
        try {
          var nested = node.querySelector ? node.querySelector(selector) : null;
          if (nested) return nested;
        } catch (_) {}
        try {
          var closest = node.closest ? node.closest(selector) : null;
          if (closest) return closest;
        } catch (_) {}
        return null;
      }
      rule.observer = new MutationObserver(function (records) {
        for (var r = 0; r < records.length; r++) {
          var record = records[r];
          var nodes = rule.event === "child_added" ? record.addedNodes : record.removedNodes;
          var list = nodes || [];
          for (var a = 0; a < list.length; a++) {
            var item = itemFromNode(list[a], rule.event === "child_removed");
            if (!item) continue;
            var key = keyFor(item, rule.itemKeyAttribute);
            if (!key) continue;
            if (rule.event === "child_added") {
              if (rule.seen[key]) continue;
              rule.seen[key] = true;
            } else if (rule.seen[key]) {
              delete rule.seen[key];
            }
            emit(rule, rule.event, key, textOf(item), "", hrefFor(item), item);
          }
        }
      });
      rule.observer.observe(el, { childList: true, subtree: true });
      // Virtualized lists replace/recycle children without a reliable
      // childList event shape. Poll the stable keys as a second path; the
      // shared seen set makes this harmless for ordinary lists.
      if (rule.event === "child_added") {
        rule.pollTimer = setInterval(function () {
          if (!window.__keresWatch || state.paused) return;
          var container = queryFor(rule, rule.selector);
          if (!container) return;
          var kids = itemsFor(rule, container);
          if (rule.scrollUntil && Date.now() < rule.scrollUntil) {
            for (var s = 0; s < kids.length; s++) {
              var sk = keyFor(kids[s], rule.itemKeyAttribute);
              if (sk) rule.seen[sk] = true;
            }
            return;
          }
          var edge = rule.listEdge || "any";
          if (edge === "top") {
            var saw = false;
            for (var t = 0; t < kids.length; t++) {
              var tk = keyFor(kids[t], rule.itemKeyAttribute);
              if (!tk) continue;
              if (!saw && !rule.seen[tk]) {
                emit(rule, "child_added", tk, textOf(kids[t]), "", hrefFor(kids[t]), kids[t]);
              } else {
                saw = true;
              }
              rule.seen[tk] = true;
            }
          } else if (edge === "bottom") {
            var sawBottom = false;
            for (var b = kids.length - 1; b >= 0; b--) {
              var bk = keyFor(kids[b], rule.itemKeyAttribute);
              if (!bk) continue;
              if (!sawBottom && !rule.seen[bk]) {
                emit(rule, "child_added", bk, textOf(kids[b]), "", hrefFor(kids[b]), kids[b]);
              } else {
                sawBottom = true;
              }
              rule.seen[bk] = true;
            }
          } else {
            for (var k = 0; k < kids.length; k++) {
              var key = keyFor(kids[k], rule.itemKeyAttribute);
              if (!key || rule.seen[key]) continue;
              rule.seen[key] = true;
              emit(rule, "child_added", key, textOf(kids[k]), "", hrefFor(kids[k]), kids[k]);
            }
          }
        }, 500);
      }
      return true;
    }

    if (rule.event === "attribute_changed") {
      var attr = rule.attribute || "class";
      rule.lastAttribute = el.getAttribute(attr) || "";
      rule.observer = new MutationObserver(function () {
        debounce(
          rule,
          function () {
            var current = queryFor(rule, rule.selector);
            if (!current) return;
            var value = current.getAttribute(attr) || "";
            if (value === rule.lastAttribute) return;
            rule.lastAttribute = value;
            emit(rule, rule.event, value, textOf(current), value, hrefFor(current));
          },
          150,
        );
      });
      rule.observer.observe(el, { attributes: true, attributeFilter: [attr] });
      return true;
    }

    rule.lastHash = hashText(textOf(el));
    rule.observer = new MutationObserver(function () {
      debounce(
        rule,
        function () {
          var current = queryFor(rule, rule.selector);
          if (!current) return;
          var text = textOf(current);
          var nextHash = hashText(text);
          if (nextHash === rule.lastHash) return;
          rule.lastHash = nextHash;
          var matched = filterMatch(rule, text);
          if (matched === null) return;
          emit(
            rule,
            rule.event,
            keyFor(current, rule.itemKeyAttribute) || nextHash,
            text,
            matched,
            hrefFor(current),
          );
        },
        400,
      );
    });
    rule.observer.observe(el, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    return true;
  }

  function attach(rule) {
    var el = queryFor(rule, rule.selector);
    var attached = observeTarget(rule, el);
    if (!attached && !rule.retryTimer) {
      rule.retryTimer = setInterval(function () {
        if (!window.__keresWatch) return;
        var found = queryFor(rule, rule.selector);
        if (!found) return;
        try {
          clearInterval(rule.retryTimer);
        } catch (_) {}
        rule.retryTimer = null;
        observeTarget(rule, found);
      }, 500);
    }
  }

  function rebaseline() {
    for (var id in state.rules) {
      if (!Object.prototype.hasOwnProperty.call(state.rules, id)) continue;
      var rule = state.rules[id];
      var el = queryFor(rule, rule.selector);
      if (rule.event === "element_appeared" || rule.event === "element_hidden") {
        rule.lastVisible = isVisible(el);
      } else if (rule.event === "child_added" || rule.event === "child_removed") {
        rule.seen = {};
        try {
          var children = itemsFor(rule, el);
          for (var i = 0; i < children.length; i++) {
            rule.seen[keyFor(children[i], rule.itemKeyAttribute)] = true;
          }
        } catch (_) {}
      } else if (rule.event === "attribute_changed") {
        try {
          rule.lastAttribute = el ? el.getAttribute(rule.attribute || "class") || "" : "";
        } catch (_) {
          rule.lastAttribute = "";
        }
      } else if (el) {
        rule.lastHash = hashText(textOf(el));
      }
      rule.lastEmitAt = 0;
    }
  }

  function shutdown() {
    for (var id in state.rules) {
      if (!Object.prototype.hasOwnProperty.call(state.rules, id)) continue;
      var rule = state.rules[id];
      try {
        if (rule.observer) rule.observer.disconnect();
      } catch (_) {}
      try {
        if (rule.retryTimer) clearInterval(rule.retryTimer);
      } catch (_) {}
      try {
        if (rule.pollTimer) clearInterval(rule.pollTimer);
      } catch (_) {}
      try {
        if (rule.timer) clearTimeout(rule.timer);
      } catch (_) {}
    }
    if (state.sweep) {
      try {
        clearInterval(state.sweep);
      } catch (_) {}
      state.sweep = null;
    }
    state.rules = {};
    state.queue = [];
  }

  window.__keresWatch = {
    version: VERSION,
    install: function (config) {
      shutdown();
      if (!state.scrollBound) {
        state.scrollBound = true;
        document.addEventListener(
          "scroll",
          function () {
            for (var sid in state.rules) {
              if (!Object.prototype.hasOwnProperty.call(state.rules, sid)) continue;
              var sr = state.rules[sid];
              if (sr.ignoreScrollMs > 0) sr.scrollUntil = Date.now() + sr.ignoreScrollMs;
            }
          },
          true,
        );
      }
      state.paused = false;
      state.installedAt = Date.now();
      var rules = (config && config.rules) || [];
      for (var i = 0; i < rules.length; i++) {
        var rule = rules[i];
        if (!rule || !rule.id || !rule.selector || !rule.event) continue;
        rule.cooldownMs = Number(rule.cooldownMs) || 1500;
        rule.attribute = rule.attribute || "class";
        rule.itemKeyAttribute = rule.itemKeyAttribute || "href";
        rule.ignoreScrollMs = Number(rule.ignoreScrollMs) || 0;
        rule.listEdge = rule.listEdge || "any";
        rule.itemSelector = rule.itemSelector || null;
        rule.seen = {};
        rule.lastHash = "";
        rule.lastAttribute = "";
        rule.lastVisible = false;
        rule.lastEmitAt = 0;
        state.rules[rule.id] = rule;
      }
      for (var id in state.rules) {
        if (!Object.prototype.hasOwnProperty.call(state.rules, id)) continue;
        attach(state.rules[id]);
      }
      if (!state.sweep) {
        state.sweep = setInterval(function () {
          if (!window.__keresWatch) return;
          for (var ruleId in state.rules) {
            if (!Object.prototype.hasOwnProperty.call(state.rules, ruleId)) continue;
            var active = state.rules[ruleId];
            if (active.event === "element_appeared" || active.event === "element_hidden") continue;
            var el = queryFor(active, active.selector);
            var connected = active.target && active.target.isConnected;
            if (el && active.observer && connected) continue;
            if (el) attach(active);
          }
        }, 2000);
      }
      return { ok: true, version: VERSION, rules: Object.keys(state.rules).length };
    },
    snapshot: function () {
      var out = {};
      for (var id in state.rules) {
        if (!Object.prototype.hasOwnProperty.call(state.rules, id)) continue;
        var rule = state.rules[id];
        var el = queryFor(rule, rule.selector);
        var items = [];
        try {
          var nodes = itemsFor(rule, el);
          for (var i = 0; i < nodes.length && i < 500; i++) {
            items.push({
              key: keyFor(nodes[i], rule.itemKeyAttribute),
              text: textOf(nodes[i]).slice(0, 2000),
              href: hrefFor(nodes[i]).slice(0, 2000),
              fields: fieldsFor(rule, nodes[i]).item,
            });
          }
        } catch (_) {}
        out[rule.id] = {
          items: items,
          pageFields: fieldsFor(rule, null).page,
          text: el ? textOf(el).slice(0, 2000) : "",
          visible: isVisible(el),
          found: !!el,
        };
      }
      return out;
    },
    drain: function () {
      var out = state.queue.slice(0);
      state.queue.length = 0;
      return out;
    },
    pause: function () {
      state.paused = true;
      return true;
    },
    resume: function () {
      state.paused = false;
      rebaseline();
      return true;
    },
    rebaseline: function () {
      rebaseline();
      return true;
    },
    test: function (id) {
      var rule = state.rules[id];
      if (!rule) return false;
      var wasPaused = state.paused;
      state.paused = false;
      emit(rule, rule.event, "test", "Keres watch test", "test");
      state.paused = wasPaused;
      return true;
    },
    shutdown: function () {
      shutdown();
      try {
        delete window.__keresWatch;
      } catch (_) {
        window.__keresWatch = null;
      }
      return true;
    },
  };
})();
