import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it } from "vitest";

const source = readFileSync(resolve(process.cwd(), "src-tauri/src/watch/supervisor.js"), "utf8");

interface WatchEventShape {
  event: string;
  key: string;
  text: string;
  matchGroup: string;
  href?: string;
  pageFields?: Record<string, string>;
}

interface WatchHandle {
  install(config: unknown): unknown;
  drain(): WatchEventShape[];
  pause(): void;
  resume(): void;
  test(id: string): boolean;
  snapshot(): Record<
    string,
    {
      items: Array<{ key: string; text: string; href: string; fields: Record<string, string> }>;
      text: string;
      visible: boolean;
      found: boolean;
    }
  >;
  shutdown(): void;
}

function loadSupervisor(): WatchHandle {
  new Function(source)();
  return (window as unknown as { __keresWatch: WatchHandle }).__keresWatch;
}

function wait(ms: number): Promise<void> {
  return new Promise((resolveWait) => window.setTimeout(resolveWait, ms));
}

function watchOutlineScript(): string {
  const rust = readFileSync(resolve(process.cwd(), "src-tauri/src/watch/supervisor.rs"), "utf8");
  const start = rust.indexOf("const OUTLINE_SCRIPT");
  const open = rust.indexOf('r##"', start) + 4;
  const close = rust.indexOf('"##;', open);
  return rust.slice(open, close);
}

function watchPickerScript(): string {
  const rust = readFileSync(resolve(process.cwd(), "src-tauri/src/watch/supervisor.rs"), "utf8");
  const start = rust.indexOf("const PICKER_ENTER");
  const open = rust.indexOf('r##"', start) + 4;
  const close = rust.indexOf('"##;', open);
  return rust.slice(open, close);
}

describe("watch supervisor", () => {
  afterEach(() => {
    (window as unknown as { __keresWatch?: WatchHandle }).__keresWatch?.shutdown?.();
    document.body.innerHTML = "";
  });

  it("baselines on install and emits a changed text once", async () => {
    document.body.innerHTML = '<div id="list">hello</div>';
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w1",
          selector: "#list",
          event: "text_changed",
          cooldownMs: 300,
          itemKeyAttribute: "href",
        },
      ],
    });

    await wait(50);
    expect(watch.drain()).toHaveLength(0);

    document.getElementById("list")!.textContent = "hello world";
    await wait(550);
    const events = watch.drain();
    expect(events).toHaveLength(1);
    expect(events[0].event).toBe("text_changed");
    expect(events[0].text).toBe("hello world");
  });

  it("deduplicates child items by key", async () => {
    document.body.innerHTML = '<div id="list"></div>';
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w2",
          selector: "#list",
          event: "child_added",
          cooldownMs: 300,
          itemKeyAttribute: "href",
        },
      ],
    });

    const first = document.createElement("a");
    first.href = "https://example.com/one";
    first.textContent = "One";
    document.getElementById("list")!.appendChild(first);
    await wait(50);
    expect(watch.drain()).toHaveLength(1);

    const copy = document.createElement("a");
    copy.href = "https://example.com/one";
    copy.textContent = "One";
    document.getElementById("list")!.appendChild(copy);
    await wait(50);
    expect(watch.drain()).toHaveLength(0);

    await wait(350);
    const second = document.createElement("a");
    second.href = "https://example.com/two";
    second.textContent = "Two";
    document.getElementById("list")!.appendChild(second);
    await wait(50);
    const events = watch.drain();
    expect(events).toHaveLength(1);
    expect(events[0].key).toBe("https://example.com/two");
  });

  it("pauses, resumes, and rebaselines without replaying old changes", async () => {
    document.body.innerHTML = '<div id="list">one</div>';
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w3",
          selector: "#list",
          event: "text_changed",
          cooldownMs: 300,
        },
      ],
    });

    watch.pause();
    document.getElementById("list")!.textContent = "two";
    await wait(550);
    expect(watch.drain()).toHaveLength(0);

    watch.resume();
    document.getElementById("list")!.textContent = "three";
    await wait(550);
    const events = watch.drain();
    expect(events).toHaveLength(1);
    expect(events[0].text).toBe("three");
  });

  it("test emits a synthetic event without a page change", async () => {
    document.body.innerHTML = '<div id="list">one</div>';
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w4",
          selector: "#list",
          event: "text_changed",
          cooldownMs: 300,
        },
      ],
    });
    expect(watch.test("w4")).toBe(true);
    const events = watch.drain();
    expect(events).toHaveLength(1);
    expect(events[0].matchGroup).toBe("test");
  });
  it("watches a shadow-root container and reports the item href", async () => {
    const host = document.createElement("div");
    host.id = "shadow-host";
    const root = host.attachShadow({ mode: "open" });
    root.innerHTML = '<div id="list"></div>';
    document.body.appendChild(host);
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w5",
          selector: "#shadow-host >>> #list",
          event: "child_added",
          cooldownMs: 100,
          itemKeyAttribute: "href",
        },
      ],
    });
    const item = document.createElement("a");
    item.href = "https://example.com/shadow";
    item.textContent = "Shadow";
    root.getElementById("list")!.appendChild(item);
    await wait(60);
    const events = watch.drain();
    expect(events).toHaveLength(1);
    expect(events[0].href).toBe("https://example.com/shadow");
  });

  it("watches a same-origin iframe target", async () => {
    const frame = document.createElement("iframe");
    frame.id = "frame";
    document.body.appendChild(frame);
    const doc = frame.contentDocument!;
    doc.body.innerHTML = '<div id="list"></div>';
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w6",
          selector: "#list",
          frameSelector: "#frame",
          event: "child_added",
          cooldownMs: 100,
          itemKeyAttribute: "href",
        },
      ],
    });
    const item = doc.createElement("a");
    item.href = "https://example.com/frame";
    item.textContent = "Frame";
    doc.getElementById("list")!.appendChild(item);
    await wait(60);
    const events = watch.drain();
    expect(events).toHaveLength(1);
    expect(events[0].href).toBe("https://example.com/frame");
  });

  it("snapshots item keys and captured fields for reload diffing", () => {
    document.body.innerHTML = `<ul id="feed"><li data-id="one">First <a href="/one">Open</a></li></ul>`;
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w8",
          selector: "#feed",
          itemSelector: ":scope > li",
          event: "child_added",
          cooldownMs: 100,
          itemKeyAttribute: "data-id",
          fields: [{ name: "link", selector: "a", attribute: "href" }],
        },
      ],
    });
    const snapshot = watch.snapshot();
    expect(snapshot.w8.items).toHaveLength(1);
    expect(snapshot.w8.items[0].key).toBe("one");
    expect(snapshot.w8.items[0].fields.link).toContain("/one");
  });
  it("detects direct anchor additions like Nairaland featured topics", async () => {
    document.body.innerHTML =
      '<table><tr><td class="featured"><a href="/one">First</a><a href="/two">Second</a></td></tr></table>';
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "nairaland",
          selector: "td.featured",
          itemSelector: ":scope > a",
          event: "child_added",
          cooldownMs: 100,
          itemKeyAttribute: "href",
        },
      ],
    });
    const before = watch.snapshot();
    expect(before.nairaland.found).toBe(true);
    expect(before.nairaland.items.map((item) => item.key)).toEqual(["/one", "/two"]);

    const item = document.createElement("a");
    item.setAttribute("href", "/three");
    item.textContent = "Third";
    document.querySelector("td.featured")!.prepend(item);
    await wait(600);
    const events = watch.drain();
    expect(events.some((event) => event.key === "/three")).toBe(true);
  });

  it("normalizes nested item additions and ignores inner spans", async () => {
    document.body.innerHTML = '<ul id="comments"></ul>';
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w7",
          selector: "#comments",
          itemSelector: ":scope > li",
          event: "child_added",
          cooldownMs: 100,
          itemKeyAttribute: "data-id",
        },
      ],
    });

    const wrapper = document.createElement("div");
    wrapper.innerHTML = '<li data-id="comment-1"><span>New comment</span></li>';
    document.getElementById("comments")!.appendChild(wrapper);
    await wait(80);
    let events = watch.drain();
    expect(events).toHaveLength(1);
    expect(events[0].key).toBe("comment-1");
    expect(events[0].text).toContain("New comment");

    const inner = document.createElement("span");
    inner.textContent = "edited span";
    wrapper.querySelector("li")!.appendChild(inner);
    await wait(80);
    events = watch.drain();
    expect(events).toHaveLength(0);
  });

  it("outline script reads list areas without duplicate declarations", () => {
    document.body.innerHTML =
      '<main><ul id="feed"><li>One</li><li>Two</li><li>Three</li></ul></main>';
    const raw = new Function(`return ${watchOutlineScript()}`)() as string;
    const outline = JSON.parse(raw) as { nodes: Array<{ selector: string; itemCount: number }> };
    const feed = outline.nodes.find((node) => node.selector === "#feed");
    expect(feed?.itemCount).toBe(3);
  });

  it("emits page-scoped custom values as plain tokens", async () => {
    document.body.innerHTML =
      '<h1 id="title">Front page</h1><div id="feed"><article>One</article></div>';
    const watch = loadSupervisor();
    watch.install({
      rules: [
        {
          id: "w9",
          selector: "#feed",
          event: "text_changed",
          cooldownMs: 100,
          fields: [{ name: "headline", selector: "#title", attribute: "text", scope: "page" }],
        },
      ],
    });
    document.getElementById("feed")!.textContent = "Changed";
    await wait(550);
    const events = watch.drain();
    expect(events[0].pageFields?.headline).toBe("Front page");
  });

  it("picking one item infers the repeated list as the thing to watch", () => {
    document.body.innerHTML =
      '<ul id="news"><li><a href="/one">One</a></li><li><a href="/two">Two</a></li><li><a href="/three">Three</a></li></ul>';
    new Function(watchPickerScript())();
    document
      .querySelector("a")!
      .dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    const result = (
      window as unknown as {
        __keresWatchPickResult?: {
          selector: string;
          itemSelector?: string | null;
          itemCount?: number;
          sampleKey?: string;
        };
      }
    ).__keresWatchPickResult;
    expect(result?.selector).toBe("#news");
    expect(result?.itemSelector).toBe(":scope > li");
    expect(result?.itemCount).toBe(3);
    expect(result?.sampleKey).toContain("/one");
  });

  it("picking a single changing element uses text-change intent", () => {
    document.body.innerHTML = '<div id="status">Ready</div>';
    new Function(watchPickerScript())();
    document
      .getElementById("status")!
      .dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    const result = (
      window as unknown as {
        __keresWatchPickResult?: {
          selector: string;
          itemSelector?: string | null;
          itemCount?: number;
        };
      }
    ).__keresWatchPickResult;
    expect(result?.selector).toBe("#status");
    expect(result?.itemSelector ?? null).toBeNull();
    expect(result?.itemCount).toBe(0);
  });
});
