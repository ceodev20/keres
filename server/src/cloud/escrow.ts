// Server-side escrow for cloud bundle keys (ADR-061, Mode E).
//
// This is deliberately not zero-knowledge: the user explicitly opts into
// escrow so a runner can unlock an unattended scheduled run. The key is
// wrapped with a Worker secret and only returned to an authenticated machine
// that owns the bundle.

import type { CloudKeyEnvelope } from "./model.js";

function b64ToBytes(text: string): Uint8Array {
  const binary = atob(text);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function bytesToB64(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary);
}

async function importEscrowKey(secretB64: string): Promise<CryptoKey> {
  const bytes = b64ToBytes(secretB64);
  if (bytes.length !== 32) throw new Error("CLOUD_ESCROW_KEY must be 32 bytes");
  return crypto.subtle.importKey("raw", bytes, "AES-GCM", false, ["encrypt", "decrypt"]);
}

export async function wrapDataKey(
  escrowKeyB64: string,
  dataKeyB64: string,
  nowMs: number,
): Promise<CloudKeyEnvelope> {
  const key = await importEscrowKey(escrowKeyB64);
  const iv = new Uint8Array(12);
  crypto.getRandomValues(iv);
  const ciphertext = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv },
    key,
    b64ToBytes(dataKeyB64),
  );
  return {
    mode: "escrow",
    kdf: {
      algorithm: "server-aes-gcm",
      mCostKib: 0,
      tCost: 0,
      pCost: 0,
      saltB64: "",
    },
    nonceB64: bytesToB64(iv),
    wrappedKeyB64: bytesToB64(new Uint8Array(ciphertext)),
    createdAtMs: nowMs,
    revokedAtMs: null,
  };
}

export async function unwrapDataKey(
  escrowKeyB64: string,
  envelope: CloudKeyEnvelope,
): Promise<string> {
  if (envelope.mode !== "escrow" || envelope.kdf.algorithm !== "server-aes-gcm") {
    throw new Error("bundle is not in escrow mode");
  }
  const key = await importEscrowKey(escrowKeyB64);
  const plaintext = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv: b64ToBytes(envelope.nonceB64) },
    key,
    b64ToBytes(envelope.wrappedKeyB64),
  );
  return bytesToB64(new Uint8Array(plaintext));
}

export function deviceEnvelope(nowMs: number): CloudKeyEnvelope {
  return {
    mode: "device",
    kdf: {
      algorithm: "device",
      mCostKib: 0,
      tCost: 0,
      pCost: 0,
      saltB64: "",
    },
    nonceB64: "",
    wrappedKeyB64: "",
    createdAtMs: nowMs,
    revokedAtMs: null,
  };
}
