import { resolveEndpoint, resolveToken } from "./connect.js";
import { GatewayConnection } from "./wsclient.js";

export interface SdkOptions {
  endpoint?: string;
  token?: string;
  timeoutMs?: number;
}

export async function keresRequest<T = unknown>(
  method: string,
  params: Record<string, unknown> = {},
  options: SdkOptions = {},
): Promise<T> {
  const endpoint = resolveEndpoint(options.endpoint);
  const token = resolveToken(options.token);
  const timeout = options.timeoutMs ?? 15_000;
  const connection = await GatewayConnection.connect(endpoint, token, timeout);
  try {
    return (await connection.request<T>(method, params, timeout)) as T;
  } finally {
    await connection.close().catch(() => {});
  }
}
