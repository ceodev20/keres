/**
 * Manual probe: runs the Playwright surface one call at a time and prints
 * what each one returns. Used to find which call breaks against a live
 * gateway (the vitest live test only reports the first failure).
 *
 *   KERES_GATEWAY_ENDPOINT=... KERES_GATEWAY_TOKEN=... KERES_TEST_PROFILE_ID=... \
 *     node scripts/probe-playwright.mjs
 */
import { createServer } from "node:http";
import { keres } from "@keres/playwright";

const FIXTURE = `<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Keres Fixture</title></head>
<body>
  <h1>Product list</h1>
  <nav><a href="/">Home</a> <a href="/about">About</a></nav>
  <main>
    <article data-testid="item-1" class="card">
      <h2>Widget</h2>
      <p class="price">$42.00</p>
      <a class="detail" href="/items/widget">Details</a>
    </article>
    <article data-testid="item-2" class="card">
      <h2>Gadget</h2>
      <p class="price">$19.50</p>
      <a class="detail" href="/items/gadget">Details</a>
    </article>
    <form id="signup" action="/submitted" method="get">
      <label for="email">Email address</label>
      <input id="email" name="email" type="email" placeholder="you@example.com" required>
      <label for="plan">Plan</label>
      <select id="plan" name="plan">
        <option value="free">Free</option>
        <option value="pro">Pro</option>
      </select>
      <label for="terms">I accept the terms</label>
      <input id="terms" name="terms" type="checkbox">
      <button type="submit" name="action" value="signup">Sign up</button>
    </form>
    <iframe id="frame" src="/frame.html" title="Inner frame"></iframe>
  </main>
  <script>document.cookie = "fixture=ok; path=/";</script>
</body>
</html>`;

const FRAME_FIXTURE = `<!doctype html>
<html><body><p id="inside">Inside the frame</p><a id="frame-link" href="/from-frame">Frame link</a></body></html>`;

const server = createServer((request, response) => {
  if (request.url === "/frame.html") {
    response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    response.end(FRAME_FIXTURE);
    return;
  }
  response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
  response.end(FIXTURE);
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const baseUrl = `http://127.0.0.1:${server.address().port}`;

const step = async (name, fn) => {
  try {
    const value = await fn();
    console.log(`OK   ${name} -> ${JSON.stringify(value)?.slice(0, 120)}`);
    return value;
  } catch (error) {
    console.log(`FAIL ${name} -> ${error.message}`);
    return undefined;
  }
};

const browser = await keres.connect({ profile: process.env.KERES_TEST_PROFILE_ID });
const page = await browser.newPage();
try {
  await step("goto", () => page.goto(baseUrl, { waitUntil: "domcontentloaded" }));
  await step("title", () => page.title());
  await step("getByRole heading visible", () =>
    page.getByRole("heading", { name: "Product list" }).isVisible(),
  );
  await step("getByRole heading text", () =>
    page.getByRole("heading", { name: "Product list" }).textContent(),
  );
  await step("getByText visible", () => page.getByText("Widget").isVisible());
  await step("getByTestId visible", () => page.getByTestId("item-1").isVisible());
  await step("getByLabel visible", () => page.getByLabel("Email address").isVisible());
  await step("getByPlaceholder visible", () =>
    page.getByPlaceholder("you@example.com").isVisible(),
  );
  await step("css textContent", () => page.locator(".price").textContent());
  const email = page.getByLabel("Email address");
  await step("fill", () => email.fill("dev@keres.test"));
  await step("getAttribute value", () => email.getAttribute("value"));
  await step("getProperty value", () => email.getProperty("value"));
  await step("selectOption", () => page.locator("#plan").selectOption("pro"));
  await step("getProperty select value", () => page.locator("#plan").getProperty("value"));
  const terms = page.locator("#terms");
  await step("check", () => terms.check());
  await step("isChecked", () => terms.isChecked());
  await step("uncheck", () => terms.uncheck());
  await step("evaluate", () => page.evaluate("document.title"));
  await step("waitForSelector", () =>
    page.waitForSelector({ type: "css", selector: "article" }, { timeoutMs: 5000 }),
  );
  await step("install click recorder", () =>
    page.evaluate(
      "window.__clicks=[];document.addEventListener('click',e=>window.__clicks.push(e.target.tagName+':'+(e.target.textContent||'').trim()),true);'ok'",
    ),
  );
  await step("button geometry", () =>
    page.evaluate(
      "JSON.stringify({rect: document.querySelector('button').getBoundingClientRect(), w: innerWidth, h: innerHeight, scrollY})",
    ),
  );
  await step("what is at the button center", () =>
    page.evaluate(
      "(()=>{const r=document.querySelector('button').getBoundingClientRect();const el=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return el?el.tagName+':'+(el.textContent||'').trim():'none'})()",
    ),
  );
  await step("active element in the main frame", () =>
    page.evaluate("document.activeElement ? document.activeElement.tagName : 'none'"),
  );
  await step("focused frame", () => page.evaluate("String(document.hasFocus())"));
  await step("keres selector for the button", async () => {
    const snapshot = await page.snapshot({ maxElements: 200 });
    const found = [];
    const visit = (nodes) => {
      for (const node of nodes ?? []) {
        if (node.tag === "button") {
          found.push({ text: node.text, selector: node.selector });
        }
        visit(node.children);
      }
    };
    visit(snapshot.elements);
    return found;
  });
  await step("click Sign up", () =>
    page.getByRole("button", { name: "Sign up" }).click({ timeoutMs: 10000 }),
  );
  await step("clicks seen by the page", () => page.evaluate("JSON.stringify(window.__clicks)"));
  await step("form validity", () =>
    page.evaluate("String(document.querySelector('form').checkValidity())"),
  );
  await step("url after click", () => page.url());
  await step("waitForURL regexp", () => page.waitForURL(/submitted/, { timeoutMs: 10000 }));
  await step("url after wait", () => page.url());
  await step("cookies", async () => (await page.cookies()).length);
  await step("storageState", async () => Object.keys(await page.storageState()));
  await step("network requests", async () => (await page.listNetworkRequests()).length);
  await step("screenshot", async () => (await page.screenshot({ format: "png" })).length);
  await step("snapshot", async () => (await page.snapshot({ maxElements: 50 })).elements.length);
  await step("capabilities", async () => (await browser.capabilities()).length);
} finally {
  await browser.close();
  // Linger so a raw CDP probe can attach to the SAME live page.
  if (process.env.PROBE_LINGER_MS) {
    await new Promise((resolve) => setTimeout(resolve, Number(process.env.PROBE_LINGER_MS)));
  }
  server.close();
}
