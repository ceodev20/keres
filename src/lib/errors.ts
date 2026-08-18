import type { KeresErrorDto } from "../types";

function isKeresErrorDto(value: unknown): value is KeresErrorDto {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as KeresErrorDto).code === "string" &&
    typeof (value as KeresErrorDto).message === "string"
  );
}

export function toKeresError(error: unknown): KeresErrorDto {
  if (isKeresErrorDto(error)) {
    return error;
  }
  if (error instanceof Error) {
    return {
      code: "IPC_UNEXPECTED",
      category: "IPC",
      message: error.message,
      context: null,
      recoverable: false,
    };
  }
  return {
    code: "IPC_UNEXPECTED",
    category: "IPC",
    message: String(error),
    context: null,
    recoverable: false,
  };
}
