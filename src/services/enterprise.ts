import { invoke } from "@tauri-apps/api/core";

import type { AuditPage, AuditQuery, EnterpriseStatus } from "../types";

export function getEnterpriseStatus(): Promise<EnterpriseStatus> {
  return invoke("enterprise_status");
}

export function queryAuditLog(query?: AuditQuery): Promise<AuditPage> {
  return invoke("enterprise_audit_query", { query: query ?? null });
}
