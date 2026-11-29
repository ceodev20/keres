// Escrow key wrapping (ADR-061): deterministic round trip and tamper
// rejection. No network, no secrets.

import { describe, expect, it } from "vitest";
import { deviceEnvelope, unwrapDataKey, wrapDataKey } from "../src/cloud/escrow.js";

const escrowKey = Buffer.alloc(32, 7).toString("base64");
const dataKey = Buffer.alloc(32, 9).toString("base64");

describe("cloud escrow", () => {
  it("wraps and unwraps a data key", async () => {
    const envelope = await wrapDataKey(escrowKey, dataKey, 1_000);
    expect(envelope.mode).toBe("escrow");
    expect(envelope.kdf.algorithm).toBe("server-aes-gcm");
    expect(await unwrapDataKey(escrowKey, envelope)).toBe(dataKey);
  });

  it("rejects a different escrow key", async () => {
    const envelope = await wrapDataKey(escrowKey, dataKey, 1_000);
    await expect(
      unwrapDataKey(Buffer.alloc(32, 8).toString("base64"), envelope),
    ).rejects.toBeTruthy();
  });

  it("rejects a tampered wrapped key", async () => {
    const envelope = await wrapDataKey(escrowKey, dataKey, 1_000);
    const bytes = Buffer.from(envelope.wrappedKeyB64, "base64");
    bytes[0] ^= 1;
    await expect(
      unwrapDataKey(escrowKey, { ...envelope, wrappedKeyB64: bytes.toString("base64") }),
    ).rejects.toBeTruthy();
  });

  it("device envelopes carry no server-wrapped key", () => {
    const envelope = deviceEnvelope(1_000);
    expect(envelope.mode).toBe("device");
    expect(envelope.wrappedKeyB64).toBe("");
  });
});
