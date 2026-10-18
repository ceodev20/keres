/**
 * The Free vs Pro contract (ADR-038, trial in ADR-039). Single source of
 * truth for pricing surfaces — Settings, upgrade prompts, and docs render
 * from here so they cannot drift. Mirrors `opencode_input.txt`.
 */
export const PRO_PRICE = "$29/mo";

export interface PricingRow {
  feature: string;
  free: string;
  pro: string;
}

export const PRICING_ROWS: PricingRow[] = [
  { feature: "Browser profiles", free: "3", pro: "Unlimited" },
  { feature: "Devices", free: "2", pro: "Unlimited" },
  { feature: "Desktop app", free: "Yes", pro: "Yes" },
  { feature: "CLI", free: "Yes", pro: "Yes" },
  { feature: "Automation API", free: "Yes", pro: "Yes" },
  { feature: "MCP server", free: "Yes", pro: "Yes" },
  { feature: "Playwright adapter", free: "Yes", pro: "Yes" },
  { feature: "Agents, tasks, scheduler", free: "Yes", pro: "Yes" },
  { feature: "Agent memory", free: "Yes", pro: "Yes" },
  { feature: "Permission engine + review", free: "Yes", pro: "Yes" },
  { feature: "Local backup", free: "Yes", pro: "Yes" },
  { feature: "Chromium engine", free: "Yes", pro: "Yes" },
  { feature: "Gecko engine", free: "Yes", pro: "Yes" },
  { feature: "Camoufox hardening", free: "—", pro: "Yes" },
  { feature: "App integrations", free: "10 runs/mo", pro: "Unlimited" },
  { feature: "Cross-device sync", free: "—", pro: "Yes" },
  { feature: "Priority support", free: "—", pro: "Yes" },
];

/** The three paywalled surfaces, in plain user language. */
export const PRO_FEATURES = [
  "Camoufox hardened browser",
  "App integrations",
  "Cross-device sync",
] as const;
