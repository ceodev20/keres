/**
 * Pricing v2 contract. Single source of truth for the account table and
 * upgrade prompts. The billing catalog on the backend is authoritative; this
 * mirror exists so the desktop can render without a round-trip.
 */
export const PLUS_PRICE = "$19/mo";
export const PRO_PRICE = "$49/mo";

export interface PricingRow {
  feature: string;
  guest?: string;
  free: string;
  plus: string;
  pro: string;
}

export const PRICING_ROWS: PricingRow[] = [
  { feature: "Browser profiles", guest: "2", free: "3", plus: "Unlimited", pro: "Unlimited" },
  { feature: "Devices", guest: "1", free: "2", plus: "Unlimited", pro: "Unlimited" },
  { feature: "Workspaces", guest: "Local", free: "1", plus: "5", pro: "Unlimited" },
  { feature: "Free AI credits", guest: "—", free: "2,000/mo", plus: "—", pro: "—" },
  { feature: "Monthly credits", guest: "—", free: "—", plus: "10,000", pro: "50,000" },
  {
    feature: "Always-On workspaces",
    guest: "—",
    free: "—",
    plus: "$19/mo add-on",
    pro: "1 included",
  },
  { feature: "Bring your own server", guest: "—", free: "—", plus: "Free", pro: "Free" },
  { feature: "Camoufox (hardened browser)", guest: "—", free: "—", plus: "Yes", pro: "Yes" },
  {
    feature: "App integrations (Gmail, Slack…)",
    guest: "Own key",
    free: "10/mo",
    plus: "In credits",
    pro: "In credits",
  },
  { feature: "Local backups", guest: "—", free: "3", plus: "Unlimited", pro: "Unlimited" },
  { feature: "Priority support", guest: "—", free: "—", plus: "Yes", pro: "Yes" },
];

/** The paywalled surfaces, in plain user language (Plus unlocks them). */
export const PLUS_FEATURES = [
  "Unlimited profiles and devices",
  "10,000 monthly credits for cloud, AI and app actions",
  "Camoufox hardened browser",
  "Run tasks in the Cloud",
  "Unlimited backups",
  "Bring your own AI key, Composio key or server",
] as const;
