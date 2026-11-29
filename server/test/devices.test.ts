// Unit tests for the device trust registry (ADR-040, D8: approval retired).
// Hermetic: the in-memory implementation only, no HTTP, no Supabase.

import { describe, expect, it } from "vitest";
import { deviceAlerts, MemoryDeviceRegistry } from "../src/devices.js";

const NOW = 1_000_000;

function input(deviceId: string, client = "desktop") {
  return {
    deviceId,
    name: "Laptop",
    platform: "windows/x86_64",
    client,
    appVersion: "0.1.1",
    installId: "",
  };
}

describe("MemoryDeviceRegistry", () => {
  it("auto-activates every email-proofed device â€” no approval queue", async () => {
    const reg = new MemoryDeviceRegistry();
    const first = await reg.register("acct_1", input("dev_a"), NOW);
    expect(first.status).toBe("active");
    const second = await reg.register("acct_1", input("dev_b", "cli"), NOW);
    expect(second.status).toBe("active");
    expect(second.approvedByDevice).toBe("dev_b");
    // Separate accounts are independent worlds.
    const other = await reg.register("acct_2", input("dev_b"), NOW);
    expect(other.status).toBe("active");
  });

  it("re-registration refreshes descriptors but never escalates standing", async () => {
    const reg = new MemoryDeviceRegistry();
    await reg.register("acct_1", input("dev_a"), NOW);
    await reg.register("acct_1", input("dev_b"), NOW);
    const again = await reg.register(
      "acct_1",
      {
        deviceId: "dev_b",
        name: "Renamed",
        platform: "linux/x86_64",
        client: "cli",
        appVersion: "",
        installId: "",
      },
      NOW + 1,
    );
    expect(again.status).toBe("active");
    expect(again.name).toBe("Renamed");
    expect(again.client).toBe("cli");
    await reg.revoke("acct_1", "dev_b", NOW + 2);
    const afterRevoke = await reg.register("acct_1", input("dev_b"), NOW + 3);
    expect(afterRevoke.status).toBe("revoked");
  });

  it("approval on active devices is a no-op; deny still revokes", async () => {
    const reg = new MemoryDeviceRegistry();
    await reg.register("acct_1", input("dev_a"), NOW);
    await reg.register("acct_1", input("dev_b"), NOW);
    // Everyone is already active: approving changes nothing.
    const selfApprove = await reg.approve("acct_1", "dev_b", "dev_b", true, NOW);
    expect(selfApprove.ok).toBe(true);
    // Unknown target is a 404-shaped outcome, not approval.
    const unknown = await reg.approve("acct_1", "dev_ghost", "dev_a", true, NOW);
    expect(unknown).toEqual({ ok: false, reason: "unknown-device" });
    // Owner approve on an active device: still ok, still active.
    const approved = await reg.approve("acct_1", "dev_b", "dev_a", true, NOW);
    expect(approved.ok).toBe(true);
    if (approved.ok) expect(approved.device.status).toBe("active");
    // Deny cuts the device off while keeping the audit row.
    const denied = await reg.approve("acct_1", "dev_b", "dev_a", false, NOW + 1);
    expect(denied.ok).toBe(true);
    if (denied.ok) {
      expect(denied.device.status).toBe("revoked");
      expect(denied.device.revoked).toBe(true);
    }
    expect(reg.audit.map((e) => e.event)).toEqual([
      "device.auto_approved",
      "device.auto_approved",
      "device.approved",
      "device.denied",
    ]);
  });

  it("heartbeat records presence and country, nothing more", async () => {
    const reg = new MemoryDeviceRegistry();
    await reg.register("acct_1", input("dev_a"), NOW);
    await reg.heartbeat("acct_1", "dev_a", "DE", NOW + 5_000);
    const row = (await reg.get("acct_1", "dev_a"))!;
    expect(row.lastSeenMs).toBe(NOW + 5_000);
    expect(row.lastCountry).toBe("DE");
    expect(row.appVersion).toBe("0.1.1");
    expect(Object.keys(row)).not.toContain("ip");
  });

  it("counts completed sign-ins exactly once per poll", async () => {
    const reg = new MemoryDeviceRegistry();
    await reg.register("acct_1", input("dev_a"), NOW);
    expect((await reg.get("acct_1", "dev_a"))!.signInCount).toBe(0);
    await reg.noteSignIn("acct_1", "dev_a", "US", NOW + 1_000);
    await reg.noteSignIn("acct_1", "dev_a", "US", NOW + 2_000);
    const row = (await reg.get("acct_1", "dev_a"))!;
    expect(row.signInCount).toBe(2);
    expect(row.lastSeenMs).toBe(NOW + 2_000);
  });

  it("computes geo-spread alerts without auto-banning", async () => {
    const reg = new MemoryDeviceRegistry();
    await reg.register("acct_1", input("dev_a"), NOW);
    await reg.register("acct_1", input("dev_b"), NOW);
    await reg.register("acct_1", input("dev_c"), NOW);
    await reg.approve("acct_1", "dev_b", "dev_a", true, NOW);
    await reg.approve("acct_1", "dev_c", "dev_a", true, NOW);
    await reg.heartbeat("acct_1", "dev_a", "US", NOW);
    await reg.heartbeat("acct_1", "dev_b", "DE", NOW);
    await reg.heartbeat("acct_1", "dev_c", "JP", NOW);
    expect(deviceAlerts(await reg.list("acct_1"), NOW)).toEqual(["geo-spread"]);
    // Stale heartbeats age out of the signal (8 days later: quiet).
    expect(deviceAlerts(await reg.list("acct_1"), NOW + 8 * 24 * 60 * 60 * 1000)).toEqual([]);
  });
});
