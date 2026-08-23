import {
  ConnectionError,
  KeresError,
  PermissionDeniedError,
  TargetClosedError,
  TimeoutError,
  fromGatewayError,
  type KeresErrorShape,
} from "./errors.js";

export type EventChannel = "automation" | "session";

export type EventHandler = (channel: EventChannel, payload: unknown) => void;

export interface GatewayFrame {
  type: "response" | "event";
  id?: string;
  ok?: boolean;
  result?: unknown;
  error?: KeresErrorShape;
  channel?: EventChannel;
  payload?: unknown;
}

interface Pending {
  resolve: (value: unknown) => void;
  reject: (error: KeresError) => void;
  timer: ReturnType<typeof setTimeout>;
}

/**
 * The surface Page/Browser consume from the wire layer. `GatewayConnection`
 * is the production implementation; tests inject fakes.
 */
export interface AutomationTransport {
  request<T = unknown>(
    method: string,
    params?: Record<string, unknown>,
    timeoutMs?: number,
  ): Promise<T>;
  onEvent(handler: EventHandler): () => void;
  close(timeoutMs?: number): Promise<void>;
}

const AUTH_CORRELATION_ID = "@auth";

/**
 * A single connection to the Keres Automation Gateway.
 *
 * Uses Node's built-in WHATWG `WebSocket` (no dependencies). Because browser
 * WebSocket APIs cannot set an Authorization header, the bearer token is sent
 * as the first frame; the gateway rejects anything else until authentication
 * succeeds. The token never appears in URLs or logs.
 */
export class GatewayConnection implements AutomationTransport {
  private readonly socket: WebSocket;
  private readonly pending = new Map<string, Pending>();
  private readonly handlers = new Set<EventHandler>();
  private nextRequestId = 1;
  private closedByUs = false;
  private closedResolver: (() => void) | undefined;

  private constructor(socket: WebSocket) {
    this.socket = socket;
    this.socket.addEventListener("message", (event) => {
      this.onFrame(String(event.data));
    });
    this.socket.addEventListener("close", () => {
      this.failAllPending(
        new TargetClosedError({
          code: "GATEWAY_CONNECTION_CLOSED",
          message: "the gateway connection closed",
        }),
      );
      const resolver = this.closedResolver;
      this.closedResolver = undefined;
      resolver?.();
    });
    this.socket.addEventListener("error", () => {
      // The close event always follows; nothing to do here beyond avoiding
      // an unhandled error event.
    });
  }

  /** Opens the connection and performs first-frame authentication. */
  static connect(url: string, token: string, timeoutMs = 15_000): Promise<GatewayConnection> {
    return new Promise((resolve, reject) => {
      let settled = false;
      let socket: WebSocket;
      try {
        socket = new WebSocket(url);
      } catch (error) {
        reject(new ConnectionError(`invalid gateway URL: ${String(error)}`));
        return;
      }
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        try {
          socket.close();
        } catch {
          /* already gone */
        }
        reject(
          new TimeoutError({
            code: "CLIENT_CONNECT_TIMEOUT",
            message: `timed out connecting to ${url}`,
          }),
        );
      }, timeoutMs);

      socket.addEventListener("open", () => {
        socket.send(
          JSON.stringify({ type: "auth", token } satisfies { type: "auth"; token: string }),
        );
      });
      socket.addEventListener("message", (event) => {
        if (settled) return;
        let frame: GatewayFrame;
        try {
          frame = JSON.parse(String(event.data)) as GatewayFrame;
        } catch {
          return;
        }
        if (frame.type === "response" && frame.id === AUTH_CORRELATION_ID) {
          settled = true;
          clearTimeout(timer);
          if (frame.ok) {
            resolve(new GatewayConnection(socket));
          } else {
            try {
              socket.close();
            } catch {
              /* already gone */
            }
            reject(
              new PermissionDeniedError(
                frame.error ?? {
                  code: "GATEWAY_PERMISSION_DENIED",
                  message: "authentication rejected",
                  category: "GATEWAY",
                },
              ),
            );
          }
        }
      });
      socket.addEventListener("close", () => {
        if (!settled) {
          settled = true;
          clearTimeout(timer);
          reject(new ConnectionError("connection closed before authentication"));
        }
      });
      socket.addEventListener("error", () => {
        if (!settled) {
          settled = true;
          clearTimeout(timer);
          reject(new ConnectionError("connection failed"));
        }
      });
    });
  }

  /** Subscribes to automation/session events. Returns an unsubscribe fn. */
  onEvent(handler: EventHandler): () => void {
    this.handlers.add(handler);
    return () => this.handlers.delete(handler);
  }

  /** Sends a request and awaits its correlated response. */
  request<T = unknown>(
    method: string,
    params: Record<string, unknown> = {},
    timeoutMs = 30_000,
  ): Promise<T> {
    const id = `req_${this.nextRequestId++}`;
    const payload = JSON.stringify({ type: "request", id, method, params });
    return new Promise<T>((resolve, reject) => {
      if (this.closedByUs || this.socket.readyState !== WebSocket.OPEN) {
        reject(
          new TargetClosedError({
            code: "GATEWAY_CONNECTION_CLOSED",
            message: "the gateway connection is not open",
          }),
        );
        return;
      }
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(
          new TimeoutError({
            code: "CLIENT_REQUEST_TIMEOUT",
            message: `'${method}' timed out after ${timeoutMs}ms`,
          }),
        );
      }, timeoutMs);
      this.pending.set(id, {
        resolve: resolve as (value: unknown) => void,
        reject,
        timer,
      });
      try {
        this.socket.send(payload);
      } catch (error) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(
          new TargetClosedError({
            code: "GATEWAY_CONNECTION_CLOSED",
            message: `send failed: ${String(error)}`,
          }),
        );
      }
    });
  }

  /** Best-effort cooperative cancellation of a running action. */
  cancel(actionId: string): void {
    if (this.socket.readyState === WebSocket.OPEN) {
      this.socket.send(
        JSON.stringify({ type: "cancel", actionId } satisfies { type: "cancel"; actionId: string }),
      );
    }
  }

  /** Closes the connection. Sessions and profiles stay alive server-side. */
  async close(timeoutMs = 2_000): Promise<void> {
    if (this.socket.readyState === WebSocket.CLOSED) return;
    this.closedByUs = true;
    const done = new Promise<void>((resolve) => {
      this.closedResolver = resolve;
    });
    try {
      this.socket.close(1000, "client disconnect");
    } catch {
      /* already closing */
    }
    await Promise.race([done, new Promise<void>((resolve) => setTimeout(resolve, timeoutMs))]);
    try {
      // WHATWG WebSocket has no terminate(); force GC-friendly teardown.
      this.socket.close();
    } catch {
      /* already closed */
    }
  }

  private onFrame(data: string): void {
    let frame: GatewayFrame;
    try {
      frame = JSON.parse(data) as GatewayFrame;
    } catch {
      return;
    }
    if (frame.type === "event") {
      for (const handler of this.handlers) {
        handler(frame.channel ?? "automation", frame.payload);
      }
      return;
    }
    if (frame.type === "response" && typeof frame.id === "string") {
      const entry = this.pending.get(frame.id);
      if (!entry) return;
      this.pending.delete(frame.id);
      clearTimeout(entry.timer);
      if (frame.ok) {
        entry.resolve(frame.result);
      } else {
        entry.reject(
          fromGatewayError(
            frame.error ?? {
              code: "GATEWAY_UNKNOWN_ERROR",
              message: "the gateway returned an unstructured error",
            },
          ),
        );
      }
    }
  }

  private failAllPending(error: KeresError): void {
    for (const [, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(error);
    }
    this.pending.clear();
  }
}
