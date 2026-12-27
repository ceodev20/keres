// Tenancy foundation contract tests (Stage 32A). Hermetic: memory store,
// injected clock, header-selected account, no network.

import { describe, expect, it } from "vitest";
import { createApp } from "../src/index.js";
import {
  availabilityState,
  type Workspace,
  type WorkspaceAvailability,
} from "../src/tenancy/model.js";
import { MemoryTenancyStore } from "../src/tenancy/store.js";

function harness(start = 1_000_000) {
  let now = start;
  const store = new MemoryTenancyStore();
  const app = createApp({
    tenancy: store,
    tenancySession: async (req) => req.headers.get("x-account"),
    now: () => now,
  });
  const call = (req: Request) => app(req, {});
  const as = (accountId: string) => ({
    "x-account": accountId,
    "content-type": "application/json",
  });
  return {
    store,
    call,
    as,
    advance: (ms: number) => {
      now += ms;
    },
    now: () => now,
  };
}

async function jsonOf<T>(res: Response): Promise<T> {
  return (await res.json()) as T;
}

describe("tenancy bootstrap", () => {
  it("provisions one personal org and workspace, idempotently", async () => {
    const h = harness();
    const first = await h.call(new Request("https://backend/v1/orgs", { headers: h.as("acct_1") }));
    expect(first.status).toBe(200);
    const body = await jsonOf<{
      organizations: Array<{
        org: { orgId: string; name: string };
        role: string;
        workspaces: Array<{ workspaceId: string; personal: boolean }>;
      }>;
    }>(first);
    expect(body.organizations).toHaveLength(1);
    expect(body.organizations[0].role).toBe("owner");
    expect(body.organizations[0].org.orgId).toBe("org_personal_acct_1");
    expect(body.organizations[0].workspaces[0].personal).toBe(true);

    const second = await h.call(
      new Request("https://backend/v1/orgs", { headers: h.as("acct_1") }),
    );
    const again = await jsonOf<{ organizations: unknown[] }>(second);
    expect(again.organizations).toHaveLength(1);
  });

  it("requires authentication", async () => {
    const h = harness();
    const res = await h.call(new Request("https://backend/v1/orgs"));
    expect(res.status).toBe(401);
  });
});

describe("organization and workspace lifecycle", () => {
  it("creates an agency org with a default workspace and audit trail", async () => {
    const h = harness();
    const created = await h.call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({ name: "Acme Agency" }),
      }),
    );
    expect(created.status).toBe(201);
    const body = await jsonOf<{
      org: { orgId: string; name: string; plan: string };
      role: string;
      workspaces: Array<{ workspaceId: string; role: string }>;
    }>(created);
    expect(body.org.name).toBe("Acme Agency");
    expect(body.role).toBe("owner");
    expect(body.workspaces).toHaveLength(1);
    expect(body.workspaces[0].role).toBe("owner");

    const audit = await h.call(
      new Request(`https://backend/v1/orgs/${body.org.orgId}/audit`, {
        headers: h.as("owner_1"),
      }),
    );
    const events = await jsonOf<{ events: Array<{ action: string }> }>(audit);
    expect(events.events.some((event) => event.action === "organization.created")).toBe(true);
  });

  it("creates a client workspace and lists it for the owner", async () => {
    const h = harness();
    const created = await h.call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({ name: "Acme" }),
      }),
    );
    const org = await jsonOf<{ org: { orgId: string } }>(created);
    const workspace = await h.call(
      new Request(`https://backend/v1/orgs/${org.org.orgId}/workspaces`, {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({ name: "Client A" }),
      }),
    );
    expect(workspace.status).toBe(201);
    const ws = await jsonOf<{ workspaceId: string; name: string }>(workspace);
    expect(ws.name).toBe("Client A");

    const view = await h.call(
      new Request(`https://backend/v1/orgs/${org.org.orgId}`, { headers: h.as("owner_1") }),
    );
    const body = await jsonOf<{ workspaces: Array<{ name: string }> }>(view);
    expect(body.workspaces.map((entry) => entry.name)).toContain("Client A");
  });
});

describe("tenant isolation and RBAC", () => {
  async function seed(h: ReturnType<typeof harness>) {
    const created = await h.call(
      new Request("https://backend/v1/orgs", {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({ name: "Agency" }),
      }),
    );
    const body = await jsonOf<{
      org: { orgId: string };
      workspaces: Array<{ workspaceId: string }>;
    }>(created);
    const clientA = await h.call(
      new Request(`https://backend/v1/orgs/${body.org.orgId}/workspaces`, {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({ name: "Client A" }),
      }),
    );
    const clientB = await h.call(
      new Request(`https://backend/v1/orgs/${body.org.orgId}/workspaces`, {
        method: "POST",
        headers: h.as("owner_1"),
        body: JSON.stringify({ name: "Client B" }),
      }),
    );
    return {
      orgId: body.org.orgId,
      workspaceA: (await jsonOf<{ workspaceId: string }>(clientA)).workspaceId,
      workspaceB: (await jsonOf<{ workspaceId: string }>(clientB)).workspaceId,
    };
  }

  it("denies another tenant's organization and workspace", async () => {
    const h = harness();
    const seedIds = await seed(h);
    const org = await h.call(
      new Request(`https://backend/v1/orgs/${seedIds.orgId}`, { headers: h.as("outsider") }),
    );
    expect(org.status).toBe(403);
    const workspace = await h.call(
      new Request(`https://backend/v1/orgs/${seedIds.orgId}/workspaces/${seedIds.workspaceA}`, {
        headers: h.as("outsider"),
      }),
    );
    expect(workspace.status).toBe(403);
  });

  it("limits an operator to assigned workspaces", async () => {
    const h = harness();
    const ids = await seed(h);
    await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/members/operator_1`, {
        method: "PUT",
        headers: h.as("owner_1"),
        body: JSON.stringify({ role: "operator" }),
      }),
    );
    await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceA}/members/operator_1`,
        {
          method: "PUT",
          headers: h.as("owner_1"),
          body: JSON.stringify({ role: "operator" }),
        },
      ),
    );

    const view = await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}`, { headers: h.as("operator_1") }),
    );
    expect(view.status).toBe(200);
    const body = await jsonOf<{ workspaces: Array<{ workspaceId: string }> }>(view);
    expect(body.workspaces.map((entry) => entry.workspaceId)).toEqual([ids.workspaceA]);

    const denied = await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceB}`, {
        headers: h.as("operator_1"),
      }),
    );
    expect(denied.status).toBe(403);
  });

  it("does not let a workspace grant exceed the organization role", async () => {
    const h = harness();
    const ids = await seed(h);
    await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/members/viewer_1`, {
        method: "PUT",
        headers: h.as("owner_1"),
        body: JSON.stringify({ role: "viewer" }),
      }),
    );
    const grant = await h.call(
      new Request(
        `https://backend/v1/orgs/${ids.orgId}/workspaces/${ids.workspaceA}/members/viewer_1`,
        {
          method: "PUT",
          headers: h.as("owner_1"),
          body: JSON.stringify({ role: "operator" }),
        },
      ),
    );
    expect(grant.status).toBe(200);
    const body = await jsonOf<{ role: string }>(grant);
    expect(body.role).toBe("viewer");
  });

  it("refuses to remove the last owner", async () => {
    const h = harness();
    const ids = await seed(h);
    const res = await h.call(
      new Request(`https://backend/v1/orgs/${ids.orgId}/members/owner_1`, {
        method: "DELETE",
        headers: h.as("owner_1"),
      }),
    );
    expect(res.status).toBe(409);
    const body = await jsonOf<{ code: string }>(res);
    expect(body.code).toBe("TENANCY_LAST_OWNER");
  });
});

describe("workspace availability", () => {
  const base: Workspace = {
    workspaceId: "ws_1",
    orgId: "org_1",
    name: "Client",
    createdBy: "acct_1",
    status: "active",
    settings: {},
    createdAtMs: 0,
    updatedAtMs: 0,
  };

  function withAvailability(availability: WorkspaceAvailability): Workspace {
    return { ...base, settings: { availability } };
  }

  it("blocks clients and execution independently during a manual pause", () => {
    const workspace = withAvailability({
      mode: "paused",
      timezone: "UTC",
      windows: [],
      pauseClientAccess: true,
      pauseExecution: false,
      pausedUntilMs: 0,
      reason: "billing",
    });
    const state = availabilityState(workspace, 1_000);
    expect(state.clientBlocked).toBe(true);
    expect(state.executionBlocked).toBe(false);
  });

  it("blocks inside a scheduled window", () => {
    const workspace = withAvailability({
      mode: "scheduled",
      timezone: "UTC",
      windows: [{ days: [1], startMinute: 0, endMinute: 1439 }],
      pauseClientAccess: true,
      pauseExecution: true,
      pausedUntilMs: 0,
      reason: "",
    });
    const mondayNoon = Date.UTC(2026, 10, 30, 12, 0, 0);
    const state = availabilityState(workspace, mondayNoon);
    expect(state.clientBlocked).toBe(true);
    expect(state.executionBlocked).toBe(true);
  });

  it("returns to normal outside the window", () => {
    const workspace = withAvailability({
      mode: "scheduled",
      timezone: "UTC",
      windows: [{ days: [1], startMinute: 0, endMinute: 60 }],
      pauseClientAccess: true,
      pauseExecution: true,
      pausedUntilMs: 0,
      reason: "",
    });
    const mondayNoon = Date.UTC(2026, 10, 30, 12, 0, 0);
    const state = availabilityState(workspace, mondayNoon);
    expect(state.clientBlocked).toBe(false);
    expect(state.executionBlocked).toBe(false);
  });
});
