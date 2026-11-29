/**
 * The Free vs Pro contract (ADR-038, trial in ADR-039). Single source of
 * truth for pricing surfaces — Settings, upgrade prompts, and docs render
 * from here so they cannot drift. Mirrors `opencode_input.txt`.
 */
export const PRO_PRICE = "$29/mo";
export const CLOUD_COMPUTE_ADDON_PRICE = "$9.99/mo";
export const CLOUD_STORAGE_ADDON_PRICE = "$4.99/mo";

export interface PricingRow {
  feature: string;
  free: string;
  pro: string;
}

export const PRICING_ROWS: PricingRow[] = [
  { feature: "Browser profiles", free: "3", pro: "Unlimited" },
  { feature: "Devices", free: "2", pro: "Unlimited" },
  { feature: "Everyday browsers", free: "Yes", pro: "Yes" },
  { feature: "Camoufox (hardened browser)", free: "—", pro: "Yes" },
  { feature: "App integrations (Gmail, Slack…)", free: "10 actions/mo", pro: "Unlimited" },
  { feature: "Local backups", free: "3", pro: "Unlimited" },
  { feature: "Run schedules in the Cloud", free: "—", pro: "Yes" },
  { feature: "Cloud storage", free: "—", pro: "Yes" },
  { feature: "Priority support", free: "—", pro: "Yes" },
];

/** The paywalled surfaces, in plain user language. */
export const PRO_FEATURES = [
  "Unlimited profiles and devices",
  "Camoufox hardened browser",
  "Unlimited app actions",
  "Run tasks in the Cloud",
  "Unlimited backups",
] as const;
