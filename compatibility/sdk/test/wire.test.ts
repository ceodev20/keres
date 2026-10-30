import { afterEach, describe, expect, it } from "vitest";

import { GatewayConnection } from "../src/wsclient.js";
import { MockGateway } from "./mock-gateway.js";

let gateway: MockGateway;

afterEach(async () => {
  await gateway?.close();
});

describe("wire protocol against a real RFC6455 server", () => {
  it("authenticates via the first frame and correlates requests", async () => {
    gateway = new MockGateway((message) => {
      if (message["method"] === "connection.info") {
        gateway.send({
          type: "response",
          id: message["id"],
          ok: true,
          result: { serverName: "keres-gateway", preset: "browse_and_interact" },
        });
      }
    });
    const port = await gateway.start();

    const connection = await GatewayConnection.connect(`ws://127.0.0.1:${port}/gateway`, "secret");
    const result = await connection.request<Record<string, unknown>>("connection.info", {});
    expect(result["serverName"]).toBe("keres-gateway");
    // The auth frame crossed before the first request.
    expect(gateway.seenOrder).toEqual(["auth", "request:connection.info"]);
    await connection.close();
  });

  it("pushes event frames to onEvent subscribers", async () => {
    gateway = new MockGateway(() => {});
    const port = await gateway.start();
    const connection = await GatewayConnection.connect(`ws://127.0.0.1:${port}/gateway`, "secret");

    const events: Array<{ channel: string; payload: unknown }> = [];
    const unsubscribe = connection.onEvent((channel, payload) => {
      events.push({ channel, payload });
    });
    gateway.send({
      type: "event",
      channel: "automation",
      payload: { type: "NAVIGATION_COMPLETED", pageId: "p1" },
    });
    await new Promise((resolve) => setTimeout(resolve, 100));
    unsubscribe();
    gateway.send({
      type: "event",
      channel: "automation",
      payload: { type: "AFTER_UNSUBSCRIBE" },
    });
    await new Promise((resolve) => setTimeout(resolve, 100));

    expect(events).toEqual([
      {
        channel: "automation",
        payload: { type: "NAVIGATION_COMPLETED", pageId: "p1" },
      },
    ]);
    await connection.close();
  });

  it("rejects wrong tokens with PermissionDeniedError", async () => {
    gateway = new MockGateway(() => {});
    gateway.rejectAuth = true;
    const port = await gateway.start();
    await expect(
      GatewayConnection.connect(`ws://127.0.0.1:${port}/gateway`, "secret"),
    ).rejects.toMatchObject({ name: "PermissionDeniedError" });
  });

  it("times out when the server never answers", async () => {
    gateway = new MockGateway(() => {});
    const port = await gateway.start();
    const connection = await GatewayConnection.connect(`ws://127.0.0.1:${port}/gateway`, "secret");
    await expect(connection.request("never.answered", {}, 150)).rejects.toMatchObject({
      name: "TimeoutError",
    });
    await connection.close();
  });
});
