import { describe, expect, it } from "vitest";

import { toKeresError } from "./errors";
import type { KeresErrorDto } from "../types";

describe("toKeresError", () => {
  it("passes through structured Keres errors", () => {
    const error: KeresErrorDto = {
      code: "IPC_INVALID_ARGUMENT",
      category: "IPC",
      message: "language must not be empty",
      context: null,
      recoverable: true,
    };
    expect(toKeresError(error)).toEqual(error);
  });

  it("maps Error instances to IPC_UNEXPECTED", () => {
    const error = toKeresError(new Error("boom"));
    expect(error.code).toBe("IPC_UNEXPECTED");
    expect(error.message).toBe("boom");
    expect(error.recoverable).toBe(false);
  });

  it("maps arbitrary values to IPC_UNEXPECTED", () => {
    const error = toKeresError("string failure");
    expect(error.code).toBe("IPC_UNEXPECTED");
    expect(error.category).toBe("IPC");
    expect(error.message).toBe("string failure");
  });

  it("handles null input", () => {
    const error = toKeresError(null);
    expect(error.code).toBe("IPC_UNEXPECTED");
  });
});
