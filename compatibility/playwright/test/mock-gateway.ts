import { createServer, type Server, type Socket } from "node:net";
import { createHash } from "node:crypto";

/**
 * A minimal in-process RFC 6455 WebSocket server used by wire-level tests.
 * Speaks exactly the Automation Gateway protocol: upgrade handshake,
 * first-frame auth, correlated responses, event frames.
 *
 * Hand-rolled on Node built-ins to keep the package dependency-free — the
 * same posture as the production Rust transport.
 */

const GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

export class MockGateway {
  private readonly server: Server;
  private client?: Socket;
  private buffer = Buffer.alloc(0);
  private readonly portPromise: Promise<number>;

  /** Validates the auth frame's token; defaults to accepting "secret". */
  expectedToken = "secret";
  /** When true, the first-frame auth is answered with ok:false. */
  rejectAuth = false;
  /** Ordered log of what crossed the wire: "auth" / "request:<method>". */
  readonly seenOrder: string[] = [];

  constructor(private readonly onMessage: (message: Record<string, unknown>) => void) {
    this.server = createServer((socket) => this.onConnection(socket));
    this.portPromise = new Promise((resolve) => {
      this.server.listen(0, "127.0.0.1", () => {
        const address = this.server.address();
        resolve(typeof address === "object" && address ? address.port : 0);
      });
    });
  }

  async start(): Promise<number> {
    return this.portPromise;
  }

  /** Pushes an event frame to the connected client. */
  send(frame: Record<string, unknown>): void {
    if (!this.client) throw new Error("no client connected");
    this.client.write(encodeServerFrame(Buffer.from(JSON.stringify(frame))));
  }

  async close(): Promise<void> {
    this.client?.destroy();
    await new Promise<void>((resolve) => this.server.close(() => resolve()));
  }

  // --- internals ------------------------------------------------------------

  private onConnection(socket: Socket): void {
    let handshakeDone = false;
    socket.on("data", (chunk: Buffer) => {
      if (handshakeDone) {
        this.buffer = Buffer.concat([this.buffer, chunk]);
        this.drainFrames();
        return;
      }
      this.buffer = Buffer.concat([this.buffer, chunk]);
      const headerEnd = this.buffer.indexOf("\r\n\r\n");
      if (headerEnd === -1) return;
      const headerText = this.buffer.subarray(0, headerEnd).toString("utf8");
      const key = headerText
        .split("\r\n")
        .find((line) => line.toLowerCase().startsWith("sec-websocket-key:"))
        ?.split(":")[1]
        ?.trim();
      if (!key) {
        socket.destroy();
        return;
      }
      const accept = createHash("sha1")
        .update(key + GUID)
        .digest("base64");
      socket.write(
        "HTTP/1.1 101 Switching Protocols\r\n" +
          "Upgrade: websocket\r\n" +
          "Connection: Upgrade\r\n" +
          `Sec-WebSocket-Accept: ${accept}\r\n\r\n`,
      );
      handshakeDone = true;
      this.client = socket;
      this.buffer = this.buffer.subarray(headerEnd + 4);
      this.drainFrames();
    });
    socket.on("error", () => {
      /* tests tear sockets down abruptly; ignore */
    });
  }

  private drainFrames(): void {
    for (;;) {
      const frame = decodeClientFrame(this.buffer);
      if (!frame) break;
      this.buffer = this.buffer.subarray(frame.consumed);
      switch (frame.opcode) {
        case 0x1: {
          const message = JSON.parse(frame.payload.toString("utf8")) as Record<string, unknown>;
          if (message["type"] === "auth" && typeof message["token"] === "string") {
            this.seenOrder.push("auth");
            const ok = !this.rejectAuth && message["token"] === this.expectedToken;
            this.send({
              type: "response",
              id: "@auth",
              ok,
              ...(ok
                ? { result: { authenticated: true } }
                : {
                    error: {
                      code: "GATEWAY_PERMISSION_DENIED",
                      message: "invalid token",
                      category: "GATEWAY",
                    },
                  }),
            });
          } else {
            this.seenOrder.push(`request:${String(message["method"])}`);
            this.onMessage(message);
          }
          break;
        }
        case 0x8:
          this.client?.write(encodeServerFrame(Buffer.from(""), 0x8));
          break;
        case 0x9:
          this.client?.write(encodeServerFrame(frame.payload, 0xa));
          break;
        default:
          break;
      }
    }
  }
}

/** Decodes one masked client frame; returns null when more bytes are needed. */
function decodeClientFrame(
  buffer: Buffer,
): { opcode: number; payload: Buffer; consumed: number } | null {
  if (buffer.length < 2) return null;
  const opcode = buffer[0] & 0x0f;
  const masked = (buffer[1] & 0x80) !== 0;
  let length = buffer[1] & 0x7f;
  let offset = 2;
  if (length === 126) {
    if (buffer.length < offset + 2) return null;
    length = buffer.readUInt16BE(offset);
    offset += 2;
  } else if (length === 127) {
    if (buffer.length < offset + 8) return null;
    const big = buffer.readBigUInt64BE(offset);
    if (big > BigInt(Number.MAX_SAFE_INTEGER)) return null;
    length = Number(big);
    offset += 8;
  }
  const maskLength = masked ? 4 : 0;
  if (buffer.length < offset + maskLength + length) return null;
  const mask = buffer.subarray(offset, offset + maskLength);
  const payload = Buffer.from(buffer.subarray(offset + maskLength, offset + maskLength + length));
  if (masked) {
    for (let index = 0; index < payload.length; index++) {
      payload[index] ^= mask[index % 4];
    }
  }
  return { opcode, payload, consumed: offset + maskLength + length };
}

function encodeServerFrame(payload: Buffer, opcode = 0x1): Buffer {
  const length = payload.length;
  let header: Buffer;
  if (length < 126) {
    header = Buffer.from([0x80 | opcode, length]);
  } else if (length < 65536) {
    header = Buffer.alloc(4);
    header[0] = 0x80 | opcode;
    header[1] = 126;
    header.writeUInt16BE(length, 2);
  } else {
    header = Buffer.alloc(10);
    header[0] = 0x80 | opcode;
    header[1] = 127;
    header.writeBigUInt64BE(BigInt(length), 2);
  }
  return Buffer.concat([header, payload]);
}
