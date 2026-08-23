/**
 * Typed errors for the @keres/playwright client.
 *
 * Error names follow Playwright conventions (TimeoutError, ...) so existing
 * `try/catch` code keeps working, while every error carries the original
 * structured Keres code under `code` for precise handling.
 */

export interface KeresErrorShape {
  code: string;
  message: string;
  category?: string;
  recoverable?: boolean;
}

export class KeresError extends Error {
  readonly code: string;
  readonly category?: string;
  readonly recoverable: boolean;

  constructor(shape: KeresErrorShape) {
    super(shape.message);
    this.name = "KeresError";
    this.code = shape.code;
    this.category = shape.category;
    this.recoverable = shape.recoverable ?? true;
  }
}

export class ConnectionError extends KeresError {
  constructor(message: string) {
    super({ code: "GATEWAY_CONNECTION_FAILED", message, category: "GATEWAY" });
    this.name = "ConnectionError";
  }
}

export class TimeoutError extends KeresError {
  constructor(shape: KeresErrorShape) {
    super(shape);
    this.name = "TimeoutError";
  }
}

export class UnsupportedCapabilityError extends KeresError {
  constructor(
    shape: KeresErrorShape,
    readonly engine?: string,
  ) {
    super(shape);
    this.name = "UnsupportedCapabilityError";
  }
}

export class PermissionDeniedError extends KeresError {
  constructor(shape: KeresErrorShape) {
    super(shape);
    this.name = "PermissionDeniedError";
  }
}

export class TargetClosedError extends KeresError {
  constructor(shape: KeresErrorShape) {
    super(shape);
    this.name = "TargetClosedError";
  }
}

export class ProfileError extends KeresError {
  constructor(shape: KeresErrorShape) {
    super(shape);
    this.name = "ProfileError";
  }
}

export class ServerBusyError extends KeresError {
  constructor(shape: KeresErrorShape) {
    super(shape);
    this.name = "ServerBusyError";
  }
}

const CAPABILITY_CODES = new Set([
  "CAPABILITY_UNSUPPORTED",
  "ENGINE_FEATURE_UNSUPPORTED",
  "ENGINE_PROTOCOL_UNSUPPORTED",
  "ENGINE_VARIANT_UNAVAILABLE",
]);

const PROFILE_CODES = new Set([
  "PROFILE_NOT_FOUND",
  "PROFILE_ACTIVE",
  "PROFILE_LOCKED",
  "PROFILE_DATA_MISSING",
  "PROFILE_DATA_CORRUPTED",
  "INVALID_PROFILE",
]);

const TARGET_CLOSED_CODES = new Set([
  "SESSION_CLOSED",
  "SESSION_NOT_READY",
  "SESSION_INTERRUPTED",
  "PAGE_CLOSED",
  "PAGE_NOT_FOUND",
]);

/** Maps a structured gateway error onto the typed surface above. */
export function fromGatewayError(error: KeresErrorShape): KeresError {
  const { code } = error;
  if (code.endsWith("_TIMEOUT")) return new TimeoutError(error);
  if (CAPABILITY_CODES.has(code)) return new UnsupportedCapabilityError(error);
  if (code === "GATEWAY_PERMISSION_DENIED" || code === "SESSION_PERMISSION_DENIED") {
    return new PermissionDeniedError(error);
  }
  if (code === "GATEWAY_SERVER_BUSY") return new ServerBusyError(error);
  if (PROFILE_CODES.has(code)) return new ProfileError(error);
  if (TARGET_CLOSED_CODES.has(code)) return new TargetClosedError(error);
  return new KeresError(error);
}
