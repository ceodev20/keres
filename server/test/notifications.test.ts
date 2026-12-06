// Operator broadcast tests (Stage 31). Hermetic: memory broadcast store,
// injected clock, admin key in env. No network, no secrets.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import { createMemoryBroadcastStore } from "../src/notifications.js";
import { createMemoryLinkStore } from "../src/store.js";

const NOW = 1_000_000;
const ADMIN_KEY = "adm_test_key_0123456789abcdef";
const ENV = { ADMIN_API_KEY: ADMIN_KEY };

function testWorld() {
  const broadcasts = createMemoryBroadcastStore();
  const app = createApp({ links: createMemoryLinkStore(), now: () => NOW, broadcasts });
  const call = (req: Request) => app(req, { ...ENV });
  const adminHeaders = { "x-admin-key": ADMIN_KEY, "content-type": "application/json" };
  return { broadcasts, call, adminHeaders };
}

const post = (path: string, body: unknown, headers: Record<string, string>) =>
  new Request(`https://test${path}`, { method: "POST", headers, body: JSON.stringify(body) });

describe("operator broadcasts", () => {
  it("serves an empty public feed to anyone", async () => {
    const { call } = testWorld();
    const res = await call(new Request("https://test/v1/notifications"));
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ notifications: [] });
  });

  it("creates with the operator key and serves newest-first", async () => {
    const { call, adminHeaders } = testWorld();
    const first = await call(
      post(
        "/v1/admin/notifications",
        { title: "Old", body: "first", priority: "low" },
        adminHeaders,
      ),
    );
    expect(first.status).toBe(201);
    const second = await call(
      post(
        "/v1/admin/notifications",
        { title: "New", body: "second", priority: "high", link: "https://example.test/notes" },
        adminHeaders,
      ),
    );
    expect(second.status).toBe(201);
    const feed = await call(new Request("https://test/v1/notifications"));
    const body = (await feed.json()) as {
      notifications: Array<{ title: string; priority: string }>;
    };
    expect(body.notifications.map((item) => item.title)).toEqual(["New", "Old"]);
    expect(body.notifications[0].priority).toBe("high");
  });

  it("refuses creation without the operator key", async () => {
    const { call } = testWorld();
    const res = await call(
      post(
        "/v1/admin/notifications",
        { title: "X", body: "Y" },
        { "content-type": "application/json" },
      ),
    );
    expect(res.status).toBe(403);
  });

  it("validates title, body, priority, link, and visibility window", async () => {
    const { call, adminHeaders } = testWorld();
    const cases: Array<[unknown, string]> = [
      [{ body: "no title" }, "title"],
      [{ title: "x".repeat(121), body: "too long" }, "120"],
      [{ title: "T" }, "body"],
      [{ title: "T", body: "B", priority: "urgent" }, "Priority"],
      [{ title: "T", body: "B", link: "http://evil.test" }, "https"],
      [{ title: "T", body: "B", ttlDays: 0 }, "1–90"],
      [{ title: "T", body: "B", ttlDays: 91 }, "1–90"],
    ];
    for (const [payload, fragment] of cases) {
      const res = await call(post("/v1/admin/notifications", payload, adminHeaders));
      expect(res.status).toBe(400);
      expect(((await res.json()) as { message: string }).message).toContain(fragment);
    }
  });

  it("hides expired broadcasts from the feed", async () => {
    const { broadcasts } = testWorld();
    await broadcasts.create({
      title: "Gone",
      body: "old",
      priority: "normal",
      audiences: [],
      accountIds: [],
      link: null,
      ttlMs: -1,
      nowMs: NOW,
    });
    await broadcasts.create({
      title: "Live",
      body: "new",
      priority: "normal",
      audiences: [],
      accountIds: [],
      link: null,
      ttlMs: 3_600_000,
      nowMs: NOW,
    });
    // A later clock prunes the expired one.
    const later = createApp({
      links: createMemoryLinkStore(),
      now: () => NOW + 60_000,
      broadcasts,
    });
    const res = await later(new Request("https://test/v1/notifications"), { ...ENV });
    const body = (await res.json()) as { notifications: Array<{ title: string }> };
    expect(body.notifications.map((item) => item.title)).toEqual(["Live"]);
  });

  it("deletes with the operator key and 404s unknown ids", async () => {
    const { call, adminHeaders } = testWorld();
    const created = await call(
      post("/v1/admin/notifications", { title: "Bye", body: "soon" }, adminHeaders),
    );
    const id = ((await created.json()) as { notification: { id: string } }).notification.id;
    const del = await call(
      new Request(`https://test/v1/admin/notifications/${id}`, {
        method: "DELETE",
        headers: { "x-admin-key": ADMIN_KEY },
      }),
    );
    expect(del.status).toBe(200);
    const feed = await call(new Request("https://test/v1/notifications"));
    expect(((await feed.json()) as { notifications: unknown[] }).notifications).toEqual([]);
    const missing = await call(
      new Request("https://test/v1/admin/notifications/bc_missing_AAAAAAAAAAAA", {
        method: "DELETE",
        headers: { "x-admin-key": ADMIN_KEY },
      }),
    );
    expect(missing.status).toBe(404);
  });

  it("targets audience slices with checkboxes: empty means everyone", async () => {
    const { call, adminHeaders } = testWorld();
    const send = (title: string, audiences: string[]) =>
      call(
        post("/v1/admin/notifications", { title, body: `${title} body`, audiences }, adminHeaders),
      );
    expect(await (await send("Everyone", [])).json()).toMatchObject({
      notification: { title: "Everyone" },
    });
    expect((await send("Pros", ["pro"])).status).toBe(201);
    expect((await send("FreeAnon", ["free", "anonymous"])).status).toBe(201);
    // Junk entries are ignored, unknown slices never stored.
    expect((await send("Mix", ["pro", "bogus", "pro"])).status).toBe(201);

    const titles = async (query: string) => {
      const res = await call(new Request(`https://test/v1/notifications${query}`));
      const body = (await res.json()) as { notifications: Array<{ title: string }> };
      return body.notifications.map((item) => item.title).sort();
    };
    // Untargeted + matching slice only.
    expect(await titles("?audience=pro")).toEqual(["Everyone", "Mix", "Pros"]);
    expect(await titles("?audience=free")).toEqual(["Everyone", "FreeAnon"]);
    expect(await titles("?audience=anonymous")).toEqual(["Everyone", "FreeAnon"]);
    // Undeclared (old apps, the admin console's own list, curl) sees
    // everything; the desktop always declares its slice.
    expect(await titles("")).toEqual(["Everyone", "FreeAnon", "Mix", "Pros"]);
  });

  it("guards the admin list and redirects the legacy console", async () => {
    const { call } = testWorld();
    // The operator list route exists now: no key = 403, key = 200 (empty).
    const nope = await call(new Request("https://test/v1/admin/notifications"));
    expect(nope.status).toBe(403);
    const listed = await call(
      new Request("https://test/v1/admin/notifications", { headers: { "x-admin-key": ADMIN_KEY } }),
    );
    expect(listed.status).toBe(200);
    expect(await listed.json()).toEqual({ notifications: [] });
    const page = await call(new Request("https://test/admin"));
    expect(page.status).toBe(302);
    expect(page.headers.get("location")).toBe("https://app.keresruntime.com/admin");
  });
});
