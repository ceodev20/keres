// Display mirror of server/src/cloud/packs.ts. Billing is authoritative on the
// backend; these values drive copy and setup choices only.
//
// Machine size changes speed and credit burn, not the plan's credit balance.
// Persistent user storage is R2 Cloud Files and is independent of the machine.
export type CloudPack = "efficient" | "balanced" | "power";

export interface CloudPackView {
  key: CloudPack;
  label: string;
  machine: string;
  cpus: number;
  memoryMb: number;
  /** Multiplier applied to the baseline compute credit rate. */
  creditWeight: number;
  creditsPerHour: number;
  bestFor: string;
}

/** 1 credit/minute at Balanced (2 GB); sized machines burn proportionally. */
export const BASE_COMPUTE_CREDITS_PER_MINUTE = 1;
export const PLAN_CLOUD_FILES_GB = 10;
export const PLAN_CREDITS: Record<string, number> = {
  plan_plus: 10_000,
  plan_pro: 50_000,
};

export const CLOUD_PACKS: CloudPackView[] = [
  {
    key: "efficient",
    label: "Efficient",
    machine: "1 shared vCPU · 1 GB RAM",
    cpus: 1,
    memoryMb: 1024,
    creditWeight: 0.5,
    creditsPerHour: BASE_COMPUTE_CREDITS_PER_MINUTE * 60 * 0.5,
    bestFor: "Long, lightweight schedules",
  },
  {
    key: "balanced",
    label: "Balanced",
    machine: "1 shared vCPU · 2 GB RAM",
    cpus: 1,
    memoryMb: 2048,
    creditWeight: 1,
    creditsPerHour: BASE_COMPUTE_CREDITS_PER_MINUTE * 60,
    bestFor: "Everyday Chromium and Camoufox work",
  },
  {
    key: "power",
    label: "Power",
    machine: "2 shared vCPU · 4 GB RAM",
    cpus: 2,
    memoryMb: 4096,
    creditWeight: 2,
    creditsPerHour: BASE_COMPUTE_CREDITS_PER_MINUTE * 60 * 2,
    bestFor: "Heavy pages and the fastest runs",
  },
];

export function packForSize(size: string): CloudPackView {
  if (size === "light") return CLOUD_PACKS[0];
  if (size === "heavy") return CLOUD_PACKS[2];
  return CLOUD_PACKS[1];
}

export function creditsPerHourForSize(size: string): number {
  return packForSize(size).creditsPerHour;
}

export function hoursForCredits(credits: number, creditsPerHour: number): number {
  if (!Number.isFinite(credits) || credits <= 0 || creditsPerHour <= 0) return 0;
  return credits / creditsPerHour;
}
/** User-facing credit display. Usage is always shown in credits, never dollars. */
export function formatCredits(credits: number): string {
  return Math.max(0, Math.round(credits)).toLocaleString();
}

/** Legacy dollar-equivalent formatter retained for internal/admin displays only. */
export function creditMoney(credits: number): string {
  const cents = Math.max(0, credits) * 0.1;
  if (cents >= 100) return `$${(cents / 100).toFixed(2)}`;
  if (cents >= 10) return `${Math.round(cents)}c`;
  return `${cents.toFixed(1)}c`;
}
