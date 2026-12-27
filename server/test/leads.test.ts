import { describe, expect, it, vi } from "vitest";

import { handleLeadCreate, MemoryLeadStore, validateLeadInput } from "../src/leads.js";
import type { Env } from "../src/types.js";

function request(body: unknown): Request {
  return new Request("https://api.keresruntime.com/v1/leads", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(body),
  });
}

describe("lead capture", () => {
  it("validates and normalizes the build request", () => {
    const lead = validateLeadInput({
      task: "  Check supplier stock every morning  ",
      site: "supplier.example",
      freq: "hourly",
      email: "  Owner@Example.com ",
    });
    expect(lead.task).toBe("Check supplier stock every morning");
    expect(lead.frequency).toBe("hourly");
    expect(lead.email).toBe("owner@example.com");
  });

  it("saves before sending and records the alert result", async () => {
    const store = new MemoryLeadStore();
    const sent: unknown[] = [];
    const env = {
      LEAD_EMAIL: {
        send: vi.fn(async (message: unknown) => {
          sent.push(message);
          return { messageId: "m1" };
        }),
      },
    } as unknown as Env;
    const response = await handleLeadCreate(
      request({ task: "Download my invoices", email: "owner@example.com", freq: "daily" }),
      env,
      store,
      () => 1_800_000_000_000,
    );
    expect(response.status).toBe(201);
    const body = (await response.json()) as { requestId: string; emailAlertStatus: string };
    expect(body.emailAlertStatus).toBe("sent");
    expect(sent).toHaveLength(1);
    const stored = await store.list({});
    expect(stored).toHaveLength(1);
    expect(stored[0].emailAlertStatus).toBe("sent");
    expect(stored[0].task).toBe("Download my invoices");
  });

  it("keeps the lead when email delivery fails", async () => {
    const store = new MemoryLeadStore();
    const env = {
      LEAD_EMAIL: {
        send: vi.fn(async () => {
          throw new Error("sender not verified");
        }),
      },
    } as unknown as Env;
    const response = await handleLeadCreate(
      request({ task: "Check prices", email: "owner@example.com" }),
      env,
      store,
    );
    expect(response.status).toBe(201);
    const stored = await store.list({});
    expect(stored).toHaveLength(1);
    expect(stored[0].emailAlertStatus).toBe("failed");
    expect(stored[0].emailAlertError).toContain("sender not verified");
  });

  it("rejects bad email and silently absorbs honeypot submissions", async () => {
    const store = new MemoryLeadStore();
    const env = {} as Env;
    const bad = await handleLeadCreate(
      request({ task: "Check prices", email: "not-an-email" }),
      env,
      store,
    );
    expect(bad.status).toBe(400);
    expect(await store.list({})).toHaveLength(0);
    const bot = await handleLeadCreate(
      request({ task: "Check prices", email: "owner@example.com", website: "spam.example" }),
      env,
      store,
    );
    expect(bot.status).toBe(201);
    expect(await store.list({})).toHaveLength(0);
  });
});
